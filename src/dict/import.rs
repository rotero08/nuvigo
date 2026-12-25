//! Builds dictionary files from Yomitan archives and from Memento's database.

use super::store::{self, INDEXES, Info, SCHEMA};
use anyhow::{Context, Result, bail};
use regex::Regex;
use rusqlite::{Connection, OpenFlags, params};
use serde::Deserialize;
use serde_json::Value;
use serde_json::value::RawValue;
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub type Progress<'a> = &'a (dyn Fn(&str) + Sync);

pub struct Term {
    pub expression: String,
    pub reading: String,
    pub tags: String,
    pub rules: String,
    pub score: f64,
    pub glossary: Box<RawValue>,
    pub term_tags: String,
}

/// Writes one dictionary into a temporary file, which takes its final place in `finish`.
struct Writer {
    connection: Option<Connection>,
    temporary: PathBuf,
    folder: PathBuf,
    info: Info,
    packing: Option<Vec<u8>>,
    trained: bool,
}

impl Writer {
    fn new(folder: &Path, info: Info) -> Result<Self> {
        if info.title.trim().is_empty() {
            bail!("the dictionary has no title");
        }
        std::fs::create_dir_all(folder)?;
        let temporary = store::file_for(folder, &info.title).with_extension("part");
        let _ = std::fs::remove_file(&temporary);
        let connection = Connection::open(&temporary)?;
        connection.execute_batch(
            "PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF; PRAGMA locking_mode = EXCLUSIVE;
             PRAGMA cache_size = -8192; PRAGMA temp_store = MEMORY; BEGIN;",
        )?;
        connection.execute_batch(SCHEMA)?;
        connection.set_prepared_statement_cache_capacity(16);
        Ok(Self { connection: Some(connection), temporary, folder: folder.into(), info, packing: None, trained: false })
    }

    fn db(&self) -> &Connection {
        self.connection.as_ref().expect("open until finished")
    }

    /// Definitions of one dictionary look alike, so they shrink a lot with a shared zstd dictionary.
    fn train(&mut self, terms: &[Term]) {
        if std::mem::replace(&mut self.trained, true) || terms.len() < 500 {
            return;
        }
        let step = (terms.len() / 4000).max(1);
        let samples: Vec<&[u8]> = terms.iter().step_by(step).map(|t| t.glossary.get().as_bytes()).map(|b| &b[..b.len().min(65536)]).collect();
        if samples.iter().map(|s| s.len()).sum::<usize>() > 100_000 {
            self.packing = zstd::dict::from_samples(&samples, 65536).ok();
        }
    }

    fn terms(&mut self, mut terms: Vec<Term>) -> Result<()> {
        if terms.is_empty() {
            return Ok(());
        }
        terms.iter_mut().for_each(only_a_form);
        self.train(&terms);
        let packing = self.packing.as_deref();
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
        let size = terms.len().div_ceil(workers);
        let packed: Vec<Vec<Vec<u8>>> = std::thread::scope(|scope| {
            let handles: Vec<_> = terms
                .chunks(size)
                .map(|chunk| {
                    scope.spawn(move || -> Result<Vec<Vec<u8>>> {
                        let mut compressor = match packing {
                            Some(d) => zstd::bulk::Compressor::with_dictionary(9, d)?,
                            None => zstd::bulk::Compressor::new(9)?,
                        };
                        chunk.iter().map(|t| Ok(compressor.compress(t.glossary.get().as_bytes())?)).collect()
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().expect("compression does not panic")).collect::<Result<_>>()
        })?;
        let mut insert = self.db().prepare_cached("INSERT INTO term(expression, reading, tags, rules, score, glossary, term_tags) VALUES(?,?,?,?,?,?,?)")?;
        let (mut rules, mut forms) = (false, 0);
        for (term, glossary) in terms.iter().zip(packed.iter().flatten()) {
            let reading = if term.reading == term.expression { "" } else { &term.reading };
            insert.execute(params![term.expression, reading, term.tags, term.rules, term.score, glossary, term.term_tags])?;
            rules |= !term.rules.is_empty();
            forms += (term.tags == "non-lemma") as u64;
        }
        drop(insert);
        self.info.terms += terms.len() as u64;
        self.info.has_rules |= rules;
        self.info.forms += forms;
        Ok(())
    }

    fn meta(&mut self, table: &str, expression: &str, mode: &str, data: &str) -> Result<()> {
        let sql = match table {
            "term_meta" => "INSERT INTO term_meta(expression, mode, data) VALUES(?,?,?)",
            _ => "INSERT INTO kanji_meta(character, mode, data) VALUES(?,?,?)",
        };
        self.db().prepare_cached(sql)?.execute([expression, mode, data])?;
        self.info.meta += 1;
        Ok(())
    }

    fn kanji(&mut self, k: [&str; 6]) -> Result<()> {
        self.db().prepare_cached("INSERT INTO kanji(character, onyomi, kunyomi, tags, meanings, stats) VALUES(?,?,?,?,?,?)")?.execute(k)?;
        self.info.kanji += 1;
        Ok(())
    }

    fn tag(&mut self, name: &str, category: &str, order: f64, notes: &str, score: f64) -> Result<()> {
        self.db()
            .prepare_cached("INSERT OR REPLACE INTO tag(name, category, ord, notes, score) VALUES(?,?,?,?,?)")?
            .execute(params![name, category, order, notes, score])?;
        Ok(())
    }

    fn media(&mut self, path: &str, data: &[u8]) -> Result<()> {
        self.db().prepare_cached("INSERT OR REPLACE INTO media(path, data) VALUES(?,?)")?.execute(params![path, data])?;
        Ok(())
    }

    fn finish(mut self) -> Result<Info> {
        if self.info.terms + self.info.meta + self.info.kanji == 0 {
            bail!("\"{}\" has no entries", self.info.title);
        }
        let connection = self.connection.take().expect("open until finished");
        // Sorting is what needs memory. Many dictionaries can be open at once, but only one is finished at a time.
        connection.execute_batch("PRAGMA cache_size = -65536;")?;
        connection.execute_batch(INDEXES)?;
        connection.execute("INSERT INTO info VALUES('info', ?)", [serde_json::to_string(&self.info)?])?;
        if let Some(packing) = &self.packing {
            connection.execute("INSERT INTO info VALUES('packing', ?)", [packing])?;
        }
        connection.execute_batch("COMMIT; ANALYZE;")?;
        connection.close().map_err(|(_, e)| e)?;
        // Windows only does this for a file that is open for writing.
        File::options().write(true).open(&self.temporary)?.sync_all()?;
        let target = store::file_for(&self.folder, &self.info.title);
        if let Err(problem) = std::fs::rename(&self.temporary, &target) {
            // Windows does not replace a file that is open. `open_all` takes the newer one of two.
            let beside = target.with_extension(format!("{}.db", self.info.added));
            if !target.exists() || std::fs::rename(&self.temporary, beside).is_err() {
                return Err(problem.into());
            }
        }
        Ok(std::mem::take(&mut self.info))
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.connection.take();
        let _ = std::fs::remove_file(&self.temporary);
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

// ---- Yomitan archives ----

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Index {
    title: String,
    revision: Value,
    #[serde(alias = "version")]
    format: Option<u32>,
    #[serde(default)]
    frequency_mode: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    attribution: String,
    #[serde(default)]
    index_url: String,
    #[serde(default)]
    download_url: String,
    #[serde(default)]
    source_language: String,
}

fn string(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// A term row with the definitions left as they are.
#[derive(Deserialize)]
struct RawTerm(
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<f64>,
    Box<RawValue>,
    #[serde(default)] serde::de::IgnoredAny,
    #[serde(default)] Option<String>,
);

/// Entries that only name their word become pointers to it: dándolo, "gerund of dar combined with lo", of which there are
/// more in Spanish than of all others, and in simple English walks, "The plural form of walk; more than one walk."
fn only_a_form(term: &mut Term) {
    static NAMES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#""(?:([^"\\]+) of ([^" \\]+) combined with ([^"\\]+)|The ((?:simple |past|present|third-person|plural)[a-z -]*) of ([^" .;,\\]+)[^"]*)""#).expect("the pattern is valid")
    });
    static ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""tag": ?"li""#).expect("the pattern is valid"));
    let text = term.glossary.get();
    if !text.contains(" combined with ") && !text.contains("\"The ") {
        return;
    }
    let words: Vec<(String, [String; 1])> = NAMES
        .captures_iter(text)
        .map(|c| match c.get(1) {
            Some(form) => (c[2].to_string(), [format!("{} + {}", form.as_str(), &c[3])]),
            None => (c[5].to_string(), [c[4].to_string()]),
        })
        .collect();
    if !words.is_empty()
        && ITEM.find_iter(text).count() <= words.len()
        && let Ok(glossary) = serde_json::value::to_raw_value(&words)
    {
        (term.glossary, term.tags, term.rules) = (glossary, "non-lemma".into(), String::new());
    }
}

fn read_terms(text: &[u8], format: u32) -> Result<Vec<Term>> {
    if format >= 3 {
        let rows: Vec<RawTerm> = serde_json::from_slice(text)?;
        return Ok(rows
            .into_iter()
            .map(|r| Term {
                expression: r.0,
                reading: r.1.unwrap_or_default(),
                tags: r.2.unwrap_or_default(),
                rules: r.3.unwrap_or_default(),
                score: r.4.unwrap_or_default(),
                glossary: r.5,
                term_tags: r.7.unwrap_or_default(),
            })
            .collect());
    }
    // Format 1: the definitions are the rest of the row.
    let rows: Vec<Vec<Value>> = serde_json::from_slice(text)?;
    rows.into_iter()
        .filter(|r| r.len() > 5)
        .map(|r| {
            Ok(Term {
                expression: string(&r[0]),
                reading: string(&r[1]),
                tags: string(&r[2]),
                rules: string(&r[3]),
                score: r[4].as_f64().unwrap_or_default(),
                glossary: serde_json::value::to_raw_value(&r[5..])?,
                term_tags: String::new(),
            })
        })
        .collect()
}

pub fn yomitan(archive: &Path, folder: &Path, progress: Progress) -> Result<Info> {
    yomitan_as(archive, folder, None, progress)
}

/// `title` is for archives whose own name says nothing to people.
pub fn yomitan_as(archive: &Path, folder: &Path, title: Option<String>, progress: Progress) -> Result<Info> {
    let file = File::open(archive).with_context(|| format!("could not open {}", archive.display()))?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).context("this is not a .zip file")?;
    let names: Vec<String> = zip.file_names().map(String::from).collect();
    // Some archives keep everything inside one folder.
    let index_name = names
        .iter()
        .filter(|n| *n == "index.json" || n.ends_with("/index.json"))
        .min_by_key(|n| n.len())
        .context("there is no index.json inside, so this is not a Yomitan dictionary")?
        .clone();
    let root = index_name.strip_suffix("index.json").unwrap_or_default().to_string();
    let index: Index = serde_json::from_slice(strip_bom(&read(&mut zip, &index_name)?)).context("index.json")?;
    let format = index.format.unwrap_or(3);
    let styles = if names.contains(&format!("{root}styles.css")) {
        String::from_utf8_lossy(&read(&mut zip, &format!("{root}styles.css"))?).into_owned()
    } else {
        String::new()
    };
    let title = title.unwrap_or(index.title);
    let mut writer = Writer::new(
        folder,
        Info {
            title: title.clone(),
            revision: string(&index.revision),
            frequency_mode: index.frequency_mode,
            description: index.description,
            attribution: index.attribution,
            index_url: index.index_url,
            download_url: index.download_url,
            language: index.source_language,
            styles,
            added: now(),
            ..Info::default()
        },
    )?;

    let bank = |prefix: &str| {
        let mut found: Vec<(u32, String)> = names
            .iter()
            .filter_map(|n| {
                let number = n.strip_prefix(&root)?.strip_prefix(prefix)?.strip_suffix(".json")?.parse().ok()?;
                Some((number, n.clone()))
            })
            .collect();
        found.sort();
        found.into_iter().map(|(_, n)| n).collect::<Vec<_>>()
    };
    let term_banks = bank("term_bank_");
    for (i, name) in term_banks.iter().enumerate() {
        progress(&format!("{title}: words {}/{}", i + 1, term_banks.len()));
        let terms = read_terms(strip_bom(&read(&mut zip, name)?), format).with_context(|| name.clone())?;
        writer.terms(terms)?;
    }
    for (prefix, table) in [("term_meta_bank_", "term_meta"), ("kanji_meta_bank_", "kanji_meta")] {
        let banks = bank(prefix);
        for (i, name) in banks.iter().enumerate() {
            progress(&format!("{title}: frequencies and accents {}/{}", i + 1, banks.len()));
            let rows: Vec<(String, String, Box<RawValue>)> = serde_json::from_slice(strip_bom(&read(&mut zip, name)?)).with_context(|| name.clone())?;
            for (expression, mode, data) in rows {
                writer.meta(table, &expression, &mode, data.get())?;
            }
        }
    }
    for name in bank("kanji_bank_") {
        progress(&format!("{title}: kanji"));
        let rows: Vec<Vec<Value>> = serde_json::from_slice(strip_bom(&read(&mut zip, &name)?)).with_context(|| name.clone())?;
        for r in rows.iter().filter(|r| r.len() >= 5) {
            let (meanings, stats) = if r[4].is_array() {
                (r[4].to_string(), r.get(5).map_or("{}".into(), Value::to_string))
            } else {
                (Value::from(r[4..].to_vec()).to_string(), "{}".into())
            };
            writer.kanji([&string(&r[0]), &string(&r[1]), &string(&r[2]), &string(&r[3]), &meanings, &stats])?;
        }
    }
    for name in bank("tag_bank_") {
        let rows: Vec<Vec<Value>> = serde_json::from_slice(strip_bom(&read(&mut zip, &name)?)).with_context(|| name.clone())?;
        for r in rows.iter().filter(|r| r.len() >= 5) {
            writer.tag(&string(&r[0]), &string(&r[1]), r[2].as_f64().unwrap_or(0.0), &string(&r[3]), r[4].as_f64().unwrap_or(0.0))?;
        }
    }
    let media: Vec<&String> = names.iter().filter(|n| n.starts_with(&root) && !n.ends_with(".json") && !n.ends_with(".css") && !n.ends_with('/')).collect();
    for (i, name) in media.iter().enumerate() {
        if i % 500 == 0 {
            progress(&format!("{title}: pictures {}/{}", i + 1, media.len()));
        }
        let data = read(&mut zip, name)?;
        writer.media(&name[root.len()..], &data)?;
    }
    progress(&format!("{title}: sorting"));
    writer.finish()
}

fn read<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, name: &str) -> Result<Vec<u8>> {
    let mut file = zip.by_name(name)?;
    let mut out = Vec::with_capacity(file.size().min(256 << 20) as usize);
    file.read_to_end(&mut out)?;
    Ok(out)
}

fn strip_bom(data: &[u8]) -> &[u8] {
    data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data)
}

// ---- Memento ----

pub struct MementoDictionary {
    pub title: String,
    pub enabled: bool,
}

/// The dictionaries of a Memento database in the order the user gave them. Only reads.
pub fn memento(database: &Path, folder: &Path, progress: Progress) -> Result<Vec<MementoDictionary>> {
    // Immutable: Memento's file is not locked, journaled or touched in any way.
    let address = format!("file:{}?mode=ro&immutable=1", percent_encoding::utf8_percent_encode(&database.to_string_lossy().replace('\\', "/"), PATH));
    let db = Connection::open_with_flags(address, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI)?;
    db.execute_batch("PRAGMA cache_size = -65536; PRAGMA mmap_size = 8589934592;")?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version != 4 {
        bail!("this Memento database has format {version}, only 4 is known. Add the original .zip files instead");
    }
    let resources = database.parent().unwrap_or(Path::new(".")).join("res");
    let disabled: Vec<i64> = db.prepare("SELECT dic_id FROM dict_disabled")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let list: Vec<(i64, String, String)> = db
        .prepare("SELECT dic_id, title, revision FROM directory ORDER BY dic_id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let start = now().saturating_sub(list.len() as u64);

    let mut writers: Vec<(i64, Writer, Vec<Term>)> = Vec::new();
    for (i, (id, title, revision)) in list.iter().enumerate() {
        let styles = std::fs::read_to_string(resources.join(title).join("styles.css")).unwrap_or_default();
        let info = Info { title: title.clone(), revision: revision.clone(), styles, added: start + i as u64, ..Info::default() };
        writers.push((*id, Writer::new(folder, info)?, Vec::new()));
    }

    // One pass over each table: dictionaries were added one after another, so their rows are together.
    let total: i64 = db.query_row("SELECT ifnull(max(rowid), 1) FROM term_bank", [], |r| r.get(0))?;
    let mut statement = db.prepare("SELECT dic_id, expression, reading, def_tags, rules, score, glossary, term_tags FROM term_bank ORDER BY rowid")?;
    let mut rows = statement.query([])?;
    let mut done = 0i64;
    while let Some(r) = rows.next()? {
        done += 1;
        if done % 50_000 == 0 {
            progress(&format!("words {} %", done * 100 / total.max(1)));
        }
        let id: i64 = r.get(0)?;
        let Some((_, writer, pending)) = writers.iter_mut().find(|w| w.0 == id) else { continue };
        let text = |i| -> rusqlite::Result<String> { Ok(r.get::<_, Option<String>>(i)?.unwrap_or_default()) };
        let glossary = text(6)?;
        let glossary = RawValue::from_string(glossary).or_else(|_| serde_json::value::to_raw_value(&Vec::<Value>::new()))?;
        pending.push(Term {
            expression: text(1)?,
            reading: text(2)?,
            tags: text(3)?,
            rules: text(4)?,
            score: r.get::<_, Option<f64>>(5)?.unwrap_or_default(),
            glossary,
            term_tags: text(7)?,
        });
        if pending.len() >= 16_384 {
            writer.terms(std::mem::take(pending))?;
        }
    }
    drop(rows);
    drop(statement);
    for (_, writer, pending) in &mut writers {
        writer.terms(std::mem::take(pending))?;
    }

    for (source, table) in [("term_meta_bank", "term_meta"), ("kanji_meta_bank", "kanji_meta")] {
        progress("frequencies and accents");
        let mut statement = db.prepare(&format!("SELECT dic_id, expression, mode, type, data FROM {source} ORDER BY rowid"))?;
        let mut rows = statement.query([])?;
        while let Some(r) = rows.next()? {
            let id: i64 = r.get(0)?;
            let Some((_, writer, _)) = writers.iter_mut().find(|w| w.0 == id) else { continue };
            let data = memento_value(r.get(3)?, r.get_ref(4)?)?;
            writer.meta(table, &r.get::<_, String>(1)?, &r.get::<_, String>(2)?, &data)?;
        }
    }

    progress("kanji and tags");
    let mut statement = db.prepare("SELECT dic_id, char, onyomi, kunyomi, tags, meanings, stats FROM kanji_bank ORDER BY rowid")?;
    let mut rows = statement.query([])?;
    while let Some(r) = rows.next()? {
        let id: i64 = r.get(0)?;
        let Some((_, writer, _)) = writers.iter_mut().find(|w| w.0 == id) else { continue };
        let mut fields: [String; 6] = Default::default();
        for (i, field) in fields.iter_mut().enumerate() {
            *field = r.get::<_, Option<String>>(i + 1)?.unwrap_or_default();
        }
        writer.kanji(std::array::from_fn(|i| fields[i].as_str()))?;
    }
    let mut statement = db.prepare("SELECT dic_id, name, category, ord, notes, score FROM tag_bank")?;
    let mut rows = statement.query([])?;
    while let Some(r) = rows.next()? {
        let id: i64 = r.get(0)?;
        let Some((_, writer, _)) = writers.iter_mut().find(|w| w.0 == id) else { continue };
        let text = |i| -> rusqlite::Result<String> { Ok(r.get::<_, Option<String>>(i)?.unwrap_or_default()) };
        let number = |i| -> rusqlite::Result<f64> { Ok(r.get::<_, Option<f64>>(i)?.unwrap_or_default()) };
        writer.tag(&text(1)?, &text(2)?, number(3)?, &text(4)?, number(5)?)?;
    }

    let mut out = Vec::new();
    for (id, mut writer, _) in writers {
        let title = writer.info.title.clone();
        progress(&format!("{title}: pictures and sorting"));
        let base = resources.join(&title);
        add_folder(&mut writer, &base, &base)?;
        match writer.finish() {
            Ok(_) => out.push(MementoDictionary { title, enabled: !disabled.contains(&id) }),
            Err(e) => crate::log!("{title}: {e:#}"),
        }
    }
    Ok(out)
}

const PATH: &percent_encoding::AsciiSet = &percent_encoding::CONTROLS.add(b' ').add(b'%').add(b'?').add(b'#');

fn add_folder(writer: &mut Writer, base: &Path, folder: &Path) -> Result<()> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Ok(()) };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            add_folder(writer, base, &path)?;
        } else if path.extension().is_none_or(|e| e != "css" && e != "json") {
            let name = path.strip_prefix(base)?.to_string_lossy().replace('\\', "/");
            writer.media(&name, &std::fs::read(&path)?)?;
        }
    }
    Ok(())
}

/// Memento keeps these as typed blobs: numbers as native bytes, the rest as text ending in a zero.
fn memento_value(kind: i64, data: rusqlite::types::ValueRef) -> Result<String> {
    let bytes = match data {
        rusqlite::types::ValueRef::Blob(b) | rusqlite::types::ValueRef::Text(b) => b,
        rusqlite::types::ValueRef::Integer(i) => return Ok(i.to_string()),
        rusqlite::types::ValueRef::Real(f) => return Ok(Value::from(f).to_string()),
        rusqlite::types::ValueRef::Null => return Ok("null".into()),
    };
    let text = || String::from_utf8_lossy(bytes.strip_suffix(&[0]).unwrap_or(bytes)).into_owned();
    Ok(match kind {
        0 => "null".into(),
        1 => match bytes.len() {
            4 => i32::from_le_bytes(bytes.try_into()?).to_string(),
            8 => i64::from_le_bytes(bytes.try_into()?).to_string(),
            _ => "null".into(),
        },
        2 => Value::from(text()).to_string(),
        3 => bytes.try_into().map(f64::from_le_bytes).map_or("null".into(), |f| Value::from(f).to_string()),
        6 => (bytes.first().is_some_and(|b| *b != 0)).to_string(),
        _ => {
            let text = text();
            if serde_json::from_str::<&RawValue>(&text).is_ok() { text } else { "null".into() }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms_that_have_an_entry() {
        let read = |text: &str| {
            let item = serde_json::json!([{"tag": "ol", "content": [{"tag": "li", "content": [text]}]}]);
            let glossary = serde_json::value::to_raw_value(&item).unwrap();
            let mut term = Term { expression: "x".into(), reading: String::new(), tags: "v".into(), rules: "v".into(), score: 0.0, glossary, term_tags: String::new() };
            only_a_form(&mut term);
            (term.tags, term.glossary.get().to_string())
        };
        assert_eq!(read("gerund of dar combined with lo"), ("non-lemma".into(), r#"[["dar",["gerund + lo"]]]"#.into()));
        assert_eq!(read("The plural form of walk; more than one walk."), ("non-lemma".into(), r#"[["walk",["plural form"]]]"#.into()));
        assert_eq!(read("The front of a ship.").0, "v");
    }
}
