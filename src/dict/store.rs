//! Dictionaries on disk. Each one is its own SQLite file, so adding one cannot damage another,
//! removing one is deleting a file, and several can be searched at the same time.

use super::language::Language;
use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const SCHEMA: &str = "
CREATE TABLE info(key TEXT PRIMARY KEY, value) WITHOUT ROWID;
CREATE TABLE term(
    id INTEGER PRIMARY KEY, expression TEXT NOT NULL, reading TEXT NOT NULL, tags TEXT NOT NULL,
    rules TEXT NOT NULL, score REAL NOT NULL, glossary BLOB NOT NULL, term_tags TEXT NOT NULL);
CREATE TABLE term_meta(id INTEGER PRIMARY KEY, expression TEXT NOT NULL, mode TEXT NOT NULL, data TEXT NOT NULL);
CREATE TABLE kanji(
    id INTEGER PRIMARY KEY, character TEXT NOT NULL, onyomi TEXT NOT NULL, kunyomi TEXT NOT NULL,
    tags TEXT NOT NULL, meanings TEXT NOT NULL, stats TEXT NOT NULL);
CREATE TABLE kanji_meta(id INTEGER PRIMARY KEY, character TEXT NOT NULL, mode TEXT NOT NULL, data TEXT NOT NULL);
CREATE TABLE tag(name TEXT PRIMARY KEY, category TEXT NOT NULL, ord REAL NOT NULL, notes TEXT NOT NULL, score REAL NOT NULL);
CREATE TABLE media(path TEXT PRIMARY KEY, data BLOB NOT NULL);
";

pub const INDEXES: &str = "
CREATE INDEX term_expression ON term(expression);
CREATE INDEX term_reading ON term(reading) WHERE reading != '';
CREATE INDEX term_meta_expression ON term_meta(expression);
CREATE INDEX kanji_character ON kanji(character);
CREATE INDEX kanji_meta_character ON kanji_meta(character);
";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Info {
    pub title: String,
    pub revision: String,
    pub terms: u64,
    /// How many of them only say which word they are a form of.
    pub forms: u64,
    pub meta: u64,
    pub kanji: u64,
    /// "rank-based" or "occurrence-based", when the dictionary says so.
    pub frequency_mode: String,
    /// Entries tell their word class, so conjugated matches can be checked.
    pub has_rules: bool,
    pub styles: String,
    pub description: String,
    pub attribution: String,
    pub index_url: String,
    pub download_url: String,
    /// The language of its words, if it says so.
    pub language: String,
    /// Seconds since 1970, the order they are listed in.
    pub added: u64,
}

impl Info {
    /// How much is in it, in words.
    pub fn contents(&self) -> String {
        let count = [(self.terms - self.forms.min(self.terms), "words"), (self.forms, "forms of them"), (self.kanji, "kanji"), (self.meta, "frequencies and accents")];
        count.iter().filter(|c| c.0 > 0).map(|(n, what)| format!("{} {what}", thousands(*n))).collect::<Vec<_>>().join(", ")
    }
}

fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

pub struct Dictionary {
    pub path: PathBuf,
    pub info: Info,
    packing: Option<zstd::dict::DecoderDictionary<'static>>,
    connections: Mutex<Vec<Connection>>,
    language: Option<Language>,
}

impl Dictionary {
    pub fn open(path: &Path) -> Result<Self> {
        let connection = connect(path)?;
        let text: String = connection.query_row("SELECT value FROM info WHERE key = 'info'", [], |r| r.get(0))?;
        let packing: Option<Vec<u8>> = connection.query_row("SELECT value FROM info WHERE key = 'packing'", [], |r| r.get(0)).optional()?;
        let info: Info = serde_json::from_str(&text)?;
        Ok(Self {
            path: path.into(),
            language: Language::of(&info.language).or_else(|| guess(&connection)),
            info,
            packing: packing.map(|p| zstd::dict::DecoderDictionary::copy(&p)),
            connections: Mutex::new(vec![connection]),
        })
    }

    /// The language of its words, as far as that can be told.
    pub fn language(&self) -> Option<Language> {
        self.language
    }

    /// Whether it can have words of this language. One for another language that cannot be learned here has not.
    pub fn is_for(&self, language: Language) -> bool {
        self.language.map_or(self.info.language.is_empty(), |own| own == language)
    }

    pub fn title(&self) -> &str {
        &self.info.title
    }

    /// It says how common words are. What is counted with that are accents.
    pub fn has_frequencies(&self) -> bool {
        let first = || self.with(|c| Ok(c.query_row("SELECT mode FROM term_meta LIMIT 1", [], |r| r.get::<_, String>(0)).optional()?));
        self.info.meta > 0 && (!self.info.frequency_mode.is_empty() || first().is_ok_and(|mode| mode.as_deref() == Some("freq")))
    }

    /// Stable short name for addresses: the file name.
    pub fn key(&self) -> &str {
        self.path.file_stem().and_then(|s| s.to_str()).unwrap_or_default()
    }

    pub fn with<T>(&self, work: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let connection = self.connections.lock().unwrap().pop();
        let connection = match connection {
            Some(c) => c,
            None => connect(&self.path)?,
        };
        let result = work(&connection);
        self.connections.lock().unwrap().push(connection);
        result
    }

    pub fn unpack(&self, data: &[u8]) -> Result<serde_json::Value> {
        use std::io::Read;
        let mut text = Vec::with_capacity(data.len() * 6);
        match &self.packing {
            Some(dictionary) => {
                zstd::stream::read::Decoder::with_prepared_dictionary(data, dictionary)?.read_to_end(&mut text)?;
            }
            None => {
                zstd::stream::read::Decoder::new(data)?.read_to_end(&mut text)?;
            }
        }
        Ok(serde_json::from_slice(&text)?)
    }

    pub fn media(&self, path: &str) -> Result<Option<Vec<u8>>> {
        self.with(|c| Ok(c.prepare_cached("SELECT data FROM media WHERE path = ?")?.query_row([path], |r| r.get(0)).optional()?))
    }
}

/// Most dictionaries for Japanese do not say that they are. Kana tells, and pinyin does it for Chinese.
fn guess(connection: &Connection) -> Option<Language> {
    let mut chinese = false;
    for sql in [
        "SELECT expression || ' ' || reading FROM term LIMIT 400",
        "SELECT expression || ' ' || data FROM term_meta LIMIT 400",
        "SELECT character || ' ' || onyomi || ' ' || kunyomi FROM kanji LIMIT 100",
    ] {
        let mut statement = connection.prepare(sql).ok()?;
        let texts = statement.query_map([], |r| r.get::<_, String>(0)).ok()?;
        for text in texts.flatten() {
            if text.chars().any(super::text::is_kana) {
                return Some(Language::Japanese);
            }
            chinese |= text.chars().next().is_some_and(super::text::is_kanji) && text.chars().any(|c| "āáǎàēéěèīíǐìōóǒòūúǔùǚǜ".contains(c));
        }
    }
    chinese.then_some(Language::Chinese)
}

fn connect(path: &Path) -> Result<Connection> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .with_context(|| format!("could not open {}", path.display()))?;
    connection.execute_batch("PRAGMA mmap_size = 1073741824; PRAGMA query_only = 1; PRAGMA cache_size = -4096;")?;
    connection.set_prepared_statement_cache_capacity(32);
    Ok(connection)
}

/// Every dictionary in the folder, oldest first.
pub fn open_all(folder: &Path) -> Vec<Dictionary> {
    let mut out: Vec<Dictionary> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "db"))
        .filter_map(|p| match Dictionary::open(&p) {
            Ok(d) => Some(d),
            Err(e) => {
                crate::log!("skipping a dictionary that cannot be read, {}: {e:#}", p.display());
                None
            }
        })
        .collect();
    out.sort_by(|a, b| a.info.added.cmp(&b.info.added).then_with(|| a.info.title.cmp(&b.info.title)));
    let mut kept: Vec<Dictionary> = Vec::with_capacity(out.len());
    for dictionary in out {
        if let Some(older) = kept.iter().position(|k| k.info.title == dictionary.info.title) {
            // It could not be replaced while it was open. If it still is, the next start removes it.
            let path = kept.remove(older).path.clone();
            let _ = std::fs::remove_file(path);
        }
        kept.push(dictionary);
    }
    kept
}

/// Where a dictionary with this title is kept.
pub fn file_for(folder: &Path, title: &str) -> PathBuf {
    use sha2::Digest;
    let hash = sha2::Sha256::digest(title.as_bytes());
    folder.join(format!("{}.db", hex::encode(&hash[..8])))
}

/// Whether a name from the config file means this dictionary. A name without the date or
/// edition that many titles carry is enough: "JMdict" is "JMdict [2026-03-29]".
pub fn matches(title: &str, name: &str) -> bool {
    fn plain(s: &str) -> String {
        s.replace('\u{3000}', " ").to_lowercase()
    }
    let (title, name) = (plain(title), plain(name.trim()));
    if name.is_empty() {
        return false;
    }
    title == name || title.strip_prefix(&name).is_some_and(|rest| rest.trim_start().starts_with(['[', '(', '（', '［']) || rest.starts_with(' '))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict::import;

    #[test]
    fn a_newer_one_takes_the_place_of_an_open_one() {
        use std::io::Write;
        let folder = std::env::temp_dir().join(format!("nuvigo-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let archive = folder.join("test.zip");
        let add = |meaning: &str| {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
            for (name, text) in [
                ("index.json", r#"{"title": "Test", "format": 3, "revision": "1"}"#.to_string()),
                ("term_bank_1.json", format!(r#"[["猫", "ねこ", "n", "", 0, ["{meaning}"], 1, ""]]"#)),
            ] {
                zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(text.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
            import::yomitan(&archive, &folder, &|_| ()).unwrap();
        };
        let meaning = |d: &Dictionary| {
            let packed: Vec<u8> = d.with(|c| Ok(c.query_row("SELECT glossary FROM term", [], |r| r.get(0))?)).unwrap();
            d.unpack(&packed).unwrap()[0].as_str().unwrap().to_string()
        };
        add("cat");
        let open = open_all(&folder);
        assert_eq!(open.iter().map(meaning).collect::<Vec<_>>(), ["cat"]);
        // The order is by the second in which they were added.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        add("a cat");
        assert_eq!(open_all(&folder).iter().map(meaning).collect::<Vec<_>>(), ["a cat"]);
        drop(open);
        assert_eq!(open_all(&folder).iter().map(meaning).collect::<Vec<_>>(), ["a cat"]);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2, "the archive and one dictionary");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn names_in_the_config() {
        assert!(matches("JMdict [2026-03-29]", "JMdict"));
        assert!(matches("大辞林\u{3000}第四版", "大辞林"));
        assert!(matches("大辞林\u{3000}第四版", "大辞林 第四版"));
        assert!(!matches("JMnedict [2026-03-29]", "JM"));
        assert!(!matches("大辞泉", "大辞"));
        assert!(!matches("x", ""));
    }
}
