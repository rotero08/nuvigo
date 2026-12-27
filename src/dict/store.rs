//! The dictionaries of a computer. Each one is a file of its own, so adding one cannot damage another, and removing one is
//! deleting a file.

use super::file::{EXTENSION, Place, Reader};
use super::import;
use super::language::Language;
use super::search::Tag;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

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
    pub file: Reader,
    tags: HashMap<String, Tag>,
    first: String,
    language: Option<Language>,
}

impl Dictionary {
    pub fn open(path: &Path) -> Result<Self> {
        let (file, about) = Reader::open(path)?;
        let tags = about.tags.into_iter().map(|(name, category, order, notes)| (name.clone(), Tag { name, category, notes, value: None, order }));
        Ok(Self {
            path: path.into(),
            language: Language::of(&about.info.language).or_else(|| Language::of(&about.looks_like)),
            tags: tags.collect(),
            first: about.first,
            info: about.info,
            file,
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
        self.info.meta > 0 && (!self.info.frequency_mode.is_empty() || self.first == "freq")
    }

    /// Stable short name for addresses: the file name.
    pub fn key(&self) -> &str {
        self.path.file_stem().and_then(|s| s.to_str()).unwrap_or_default()
    }

    /// What the dictionary says about one of its tags.
    pub fn tag(&self, name: &str) -> Tag {
        self.tags.get(name).cloned().unwrap_or_else(|| Tag::named(name))
    }

    /// Definitions as JSON, or nothing when the file is damaged.
    pub fn glossary(&self, place: Place) -> String {
        self.file.text(place).map_or(String::new(), |text| String::from_utf8(text.to_vec()).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
    }

    pub fn media(&self, path: &str) -> Option<Vec<u8>> {
        self.file.picture(path)
    }
}

/// Most dictionaries for Japanese do not say that they are. Kana tells, and pinyin does it for Chinese.
pub fn guess(some: &[String]) -> Option<Language> {
    let mut chinese = false;
    for text in some {
        if text.chars().any(super::text::is_kana) {
            return Some(Language::Japanese);
        }
        chinese |= text.chars().next().is_some_and(super::text::is_kanji) && text.chars().any(|c| "āáǎàēéěèīíǐìōóǒòūúǔùǚǜ".contains(c));
    }
    chinese.then_some(Language::Chinese)
}

fn files(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path());
    all.filter(|p| p.extension().is_some_and(|e| e == extension)).collect()
}

/// Every dictionary in the folder, oldest first.
pub fn open_all(folder: &Path) -> Vec<Dictionary> {
    let mut out: Vec<Dictionary> = files(folder, EXTENSION)
        .into_iter()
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

/// Versions before 0.6 had databases. They are turned into files of now, which takes less than a second for a large one, and
/// deleted. `ready` runs after each. A damaged one stays as it is, and its title is returned.
pub fn renew(folder: &Path, ready: impl Fn()) -> Vec<String> {
    let mut lost = Vec::new();
    for path in files(folder, "db") {
        let info = match import::older_info(&path) {
            Ok(info) => info,
            // Another Nuvigo was faster.
            Err(_) if !path.exists() => continue,
            Err(e) => {
                crate::log!("a dictionary of an older version cannot be read, {}: {e:#}", path.display());
                continue;
            }
        };
        // It is there already when Windows did not let the old file go, or when it was added again.
        let newer = Dictionary::open(&file_for(folder, &info.title)).is_ok_and(|d| d.info.added >= info.added);
        match if newer { Ok(()) } else { import::older(&path, folder) } {
            Ok(()) => {
                let _ = std::fs::remove_file(&path);
                ready();
            }
            Err(e) => {
                crate::log!("{} could not be taken over: {e:#}", info.title);
                lost.push(info.title);
            }
        }
    }
    lost
}

/// Whether some wait for that.
pub fn has_older(folder: &Path) -> bool {
    !files(folder, "db").is_empty()
}

/// Where a dictionary with this title is kept.
pub fn file_for(folder: &Path, title: &str) -> PathBuf {
    use sha2::Digest;
    let hash = sha2::Sha256::digest(title.as_bytes());
    folder.join(format!("{}.{EXTENSION}", hex::encode(&hash[..8])))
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
            let word = d.file.terms("猫", nuvigo_dict::hash("猫".as_bytes())).next().unwrap();
            d.glossary(word.glossary)
        };
        add("cat");
        let open = open_all(&folder);
        assert_eq!(open.iter().map(meaning).collect::<Vec<_>>(), [r#"["cat"]"#]);
        // The order is by the second in which they were added.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        add("a cat");
        assert_eq!(open_all(&folder).iter().map(meaning).collect::<Vec<_>>(), [r#"["a cat"]"#]);
        drop(open);
        assert_eq!(open_all(&folder).iter().map(meaning).collect::<Vec<_>>(), [r#"["a cat"]"#]);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2, "the archive and one dictionary");
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// What versions before 0.6 wrote.
    fn older(folder: &Path, title: &str, words: usize, packed: bool) -> PathBuf {
        use rusqlite::params;
        let path = file_for(folder, title).with_extension("db");
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE info(key TEXT PRIMARY KEY, value) WITHOUT ROWID;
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
             BEGIN;",
        )
        .unwrap();
        let texts: Vec<String> = (0..words).map(|i| format!(r#"["the meaning of word number {i}"]"#)).collect();
        let packing = packed.then(|| zstd::dict::from_samples(&texts, 4096).unwrap());
        let mut packer = packing.as_deref().map_or_else(|| zstd::bulk::Compressor::new(9), |d| zstd::bulk::Compressor::with_dictionary(9, d)).unwrap();
        for (i, text) in texts.iter().enumerate() {
            let (word, reading) = (format!("word {i}"), if i % 2 == 0 { "" } else { "read" });
            let glossary = packer.compress(text.as_bytes()).unwrap();
            db.execute("INSERT INTO term VALUES(NULL, ?, ?, 'n', 'v1', ?, ?, 'P')", params![word, reading, i as f64 / 2.0, glossary]).unwrap();
        }
        db.execute_batch(
            r#"INSERT INTO term_meta VALUES(NULL, 'word 3', 'freq', '{"value": 7}');
               INSERT INTO kanji_meta VALUES(NULL, '猫', 'freq', '900');
               INSERT INTO kanji VALUES(NULL, '猫', 'ビョウ', 'ねこ', 'jouyou', '["cat"]', '{"strokes": "11"}');
               INSERT INTO tag VALUES('n', 'partOfSpeech', -3, 'noun', 0);
               INSERT INTO media VALUES('a/b.png', x'010203');"#,
        )
        .unwrap();
        // The accents and frequencies of kanji were counted, too.
        let info = Info { title: title.into(), terms: words as u64, meta: 2, kanji: 1, added: 5, ..Info::default() };
        db.execute("INSERT INTO info VALUES('info', ?)", [serde_json::to_string(&info).unwrap()]).unwrap();
        if let Some(packing) = packing {
            db.execute("INSERT INTO info VALUES('packing', ?)", [packing]).unwrap();
        }
        db.execute_batch("COMMIT").unwrap();
        path
    }

    #[test]
    fn those_of_older_versions_are_taken_over() {
        let folder = std::env::temp_dir().join(format!("nuvigo-older-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (large, small) = (older(&folder, "Large", 20_000, true), older(&folder, "Small", 3, false));
        // Something is missing in this one, and the other is not even a database.
        let lost = older(&folder, "Lost", 3, false);
        rusqlite::Connection::open(&lost).unwrap().execute("DELETE FROM term WHERE id = 2", []).unwrap();
        let broken = folder.join("0123456789abcdef.db");
        std::fs::write(&broken, "nothing").unwrap();
        assert!(has_older(&folder) && open_all(&folder).is_empty());
        let ready = std::cell::Cell::new(0);
        assert_eq!((renew(&folder, || ready.set(ready.get() + 1)), ready.get()), (vec!["Lost".to_string()], 2));
        assert!(!large.exists() && !small.exists() && lost.exists() && broken.exists(), "only what was taken over is gone");
        let all = open_all(&folder);
        assert_eq!(all.iter().map(|d| (d.title(), d.info.terms, d.info.meta, d.info.kanji, d.info.added)).collect::<Vec<_>>(), [("Large", 20_000, 2, 1, 5), ("Small", 3, 2, 1, 5)]);
        let word = |d: &Dictionary, text: &str| {
            let found = d.file.terms(text, nuvigo_dict::hash(text.as_bytes())).next().map(|t| (t.reading.to_string(), t.tags.to_string(), t.rules.to_string(), t.score, t.term_tags.to_string(), d.glossary(t.glossary)));
            found.map(|f| format!("{f:?}")).unwrap_or_default()
        };
        assert_eq!(word(&all[0], "word 19999"), r#"("read", "n", "v1", 9999.5, "P", "[\"the meaning of word number 19999\"]")"#);
        assert_eq!(word(&all[1], "word 2"), r#"("", "n", "v1", 1.0, "P", "[\"the meaning of word number 2\"]")"#);
        for d in &all {
            use super::super::file::Kind;
            assert_eq!(d.file.meta(Kind::Meta, "word 3").collect::<Vec<_>>(), [("freq", r#"{"value": 7}"#)]);
            assert_eq!(d.file.meta(Kind::KanjiMeta, "猫").collect::<Vec<_>>(), [("freq", "900")]);
            assert_eq!(d.file.kanji("猫").collect::<Vec<_>>(), [["ビョウ", "ねこ", "jouyou", r#"["cat"]"#, r#"{"strokes": "11"}"#]]);
            assert_eq!((d.media("a/b.png"), d.tag("n").notes.as_str()), (Some(vec![1, 2, 3]), "noun"));
        }
        // The next start leaves everything as it is, until the one that was lost is added again.
        assert_eq!(renew(&folder, || panic!("nothing is left to do")), ["Lost"]);
        assert_eq!(open_all(&folder).len(), 2);
        drop(all);
        std::fs::copy(file_for(&folder, "Small"), file_for(&folder, "Lost")).unwrap();
        assert!(renew(&folder, || ()).is_empty() && !lost.exists());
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
