//! Builds dictionary files from Yomitan archives, from Memento's database, and from the files of older versions.
//!
//! An archive consists of many banks. Every processor takes the next one, unpacks it, cuts it into rows and packs their
//! definitions, all in memory, and the results are written in order.

use super::file::{self, Bank, Kind, NewTerm, Writer, each_in_order};
use super::store::{self, Info};
use anyhow::{Context, Result, bail};
use memchr::memmem;
use nuvigo_dict::json::{self, Rows};
use nuvigo_dict::zip::{Archive, File};
use regex::Regex;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Deserialize;
use serde_json::Value;
use serde_json::value::RawValue;
use std::path::Path;
use std::sync::LazyLock;

pub type Progress<'a> = &'a (dyn Fn(&str) + Sync);

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Entries that only name their word become pointers to it: dándolo, "gerund of dar combined with lo", of which there are
/// more in Spanish than of all others, and in simple English walks, "The plural form of walk; more than one walk."
fn only_a_form(glossary: &[u8]) -> Option<Vec<u8>> {
    static COMBINED: LazyLock<memmem::Finder> = LazyLock::new(|| memmem::Finder::new(" combined with "));
    static SIMPLE: LazyLock<memmem::Finder> = LazyLock::new(|| memmem::Finder::new("\"The "));
    static NAMES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#""(?:([^"\\]+) of ([^" \\]+) combined with ([^"\\]+)|The ((?:simple |past|present|third-person|plural)[a-z -]*) of ([^" .;,\\]+)[^"]*)""#).expect("the pattern is valid")
    });
    static ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""tag": ?"li""#).expect("the pattern is valid"));
    if COMBINED.find(glossary).is_none() && SIMPLE.find(glossary).is_none() {
        return None;
    }
    let text = std::str::from_utf8(glossary).ok()?;
    let words: Vec<(&str, [String; 1])> = NAMES
        .captures_iter(text)
        .map(|c| match (c.get(1), c.get(2), c.get(3)) {
            (Some(form), Some(word), Some(rest)) => (word.as_str(), [format!("{} + {}", form.as_str(), rest.as_str())]),
            _ => (c.get(5).map_or("", |w| w.as_str()), [c[4].to_string()]),
        })
        .collect();
    (!words.is_empty() && ITEM.find_iter(text).count() <= words.len()).then(|| serde_json::to_vec(&words).ok())?
}

/// Adds a word, or a pointer when it is only a form of one.
fn add_term(bank: &mut Bank, term: NewTerm) -> Result<()> {
    match only_a_form(term.glossary) {
        Some(glossary) => bank.term(&NewTerm { glossary: &glossary, tags: "non-lemma", rules: "", ..term }),
        None => bank.term(&term),
    }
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

#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Terms,
    Meta(Kind),
    Kanji,
    Tags,
}

const SORTS: [(&str, Sort); 5] = [
    ("term_bank_", Sort::Terms),
    ("term_meta_bank_", Sort::Meta(Kind::Meta)),
    ("kanji_meta_bank_", Sort::Meta(Kind::KanjiMeta)),
    ("kanji_bank_", Sort::Kanji),
    ("tag_bank_", Sort::Tags),
];

pub fn yomitan(archive: &Path, folder: &Path, progress: Progress) -> Result<Info> {
    yomitan_as(archive, folder, None, progress)
}

/// `title` is for archives whose own name says nothing to people.
pub fn yomitan_as(archive: &Path, folder: &Path, title: Option<String>, progress: Progress) -> Result<Info> {
    let source = std::fs::File::open(archive).with_context(|| format!("could not open {}", archive.display()))?;
    let zip = Archive::open(source)?;
    // Some archives keep everything inside one folder.
    let index_name = zip
        .files
        .iter()
        .map(|f| &f.name)
        .filter(|n| *n == "index.json" || n.ends_with("/index.json"))
        .min_by_key(|n| n.len())
        .context("there is no index.json inside, so this is not a Yomitan dictionary")?;
    let root = index_name.strip_suffix("index.json").unwrap_or_default();
    let read = |name: &str| zip.file(&format!("{root}{name}")).map(|f| zip.all_of(f)).transpose();
    let index = read("index.json")?.unwrap_or_default();
    let index: Index = serde_json::from_slice(index.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&index)).context("index.json")?;
    let format = index.format.unwrap_or(3);
    let styles = read("styles.css")?.map(|s| String::from_utf8_lossy(&s).into_owned()).unwrap_or_default();
    let title = title.unwrap_or(index.title);
    let info = Info {
        title: title.clone(),
        revision: index.revision.as_str().map_or_else(|| index.revision.to_string(), String::from),
        frequency_mode: index.frequency_mode,
        description: index.description,
        attribution: index.attribution,
        index_url: index.index_url,
        download_url: index.download_url,
        language: index.source_language,
        styles,
        added: now(),
        ..Info::default()
    };
    let mut writer = Writer::new(&store::file_for(folder, &title), info)?;

    let mut banks: Vec<(usize, u32, &File)> = Vec::new();
    for file in &zip.files {
        let Some(name) = file.name.strip_prefix(root).and_then(|n| n.strip_suffix(".json")) else { continue };
        let own = SORTS.iter().enumerate().find_map(|(i, (prefix, _))| Some((i, name.strip_prefix(prefix)?.parse().ok()?)));
        banks.extend(own.map(|(sort, number)| (sort, number, file)));
    }
    banks.sort_by_key(|(sort, number, _)| (*sort, *number));
    // Every processor needs room for a bank, and some archives have only one large one.
    let largest = banks.iter().map(|b| b.2.size).max().unwrap_or_default();
    let most = ((1 << 30) / (largest + 1)).max(2);
    let mut done = 0;
    let work = |i: usize| {
        let (sort, _, file) = banks[i];
        make(&zip, file, SORTS[sort].1, format).with_context(|| file.name.clone())
    };
    each_in_order(most, banks.len(), work, |bank| {
        writer.add(bank?)?;
        done += 1;
        progress(&format!("{title}: {done}/{}", banks.len()));
        Ok(())
    })?;

    let pictures: Vec<&File> = zip.files.iter().filter(|f| f.name.starts_with(root) && !f.name.ends_with(".json") && !f.name.ends_with(".css")).collect();
    let mut packed = Vec::new();
    for (i, file) in pictures.iter().enumerate() {
        if i % 500 == 0 {
            progress(&format!("{title}: pictures {}/{}", i + 1, pictures.len()));
        }
        zip.packed(file, &mut packed)?;
        writer.picture(&file.name[root.len()..], &packed, file.deflated, file.size)?;
    }
    writer.finish()
}

/// Everything about one bank that can be done without the others.
fn make(zip: &Archive<std::fs::File>, file: &File, sort: Sort, format: u32) -> Result<Bank> {
    thread_local! {
        static MEMORY: std::cell::RefCell<(Vec<u8>, Vec<u8>)> = const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
    }
    MEMORY.with_borrow_mut(|(packed, text)| {
        zip.read(file, packed, text)?;
        let mut bank = Bank::default();
        let mut rows = Rows::new(text)?;
        let mut f = Vec::new();
        while rows.next(&mut f)? {
            match sort {
                Sort::Terms if format >= 3 => {
                    let [expression, reading, tags, rules, term_tags] = [0, 1, 2, 3, 7].map(|i| file::field(&f, i));
                    let glossary = f.get(5).context("a word has no definitions")?;
                    let score = f.get(4).and_then(|s| json::number(s)).unwrap_or_default();
                    add_term(&mut bank, NewTerm { expression: &expression, reading: &reading, tags: &tags, rules: &rules, score, glossary, term_tags: &term_tags })?;
                }
                // Format 1: the definitions are the rest of the row.
                Sort::Terms if f.len() > 5 => {
                    let [expression, reading, tags, rules] = [0, 1, 2, 3].map(|i| file::field(&f, i));
                    let glossary = [b"[", f[5..].join(b",".as_slice()).as_slice(), b"]"].concat();
                    let score = json::number(f[4]).unwrap_or_default();
                    add_term(&mut bank, NewTerm { expression: &expression, reading: &reading, tags: &tags, rules: &rules, score, glossary: &glossary, term_tags: "" })?;
                }
                Sort::Meta(kind) if f.len() > 2 => bank.meta(kind, &file::field(&f, 0), &file::field(&f, 1), f[2]),
                Sort::Kanji if f.len() > 4 => {
                    let [character, on, kun, tags] = [0, 1, 2, 3].map(|i| file::field(&f, i));
                    let rest = [b"[", f[4..].join(b",".as_slice()).as_slice(), b"]"].concat();
                    let list = f[4].starts_with(b"[");
                    let meanings = String::from_utf8_lossy(if list { f[4] } else { &rest });
                    let stats = String::from_utf8_lossy(f.get(5).filter(|_| list).copied().unwrap_or(b"{}"));
                    bank.kanji([&character, &on, &kun, &tags, &meanings, &stats]);
                }
                Sort::Tags if f.len() > 3 => {
                    let order = json::number(f[2]).unwrap_or_default();
                    bank.tags.push((file::field(&f, 0).into(), file::field(&f, 1).into(), order, file::field(&f, 3).into()));
                }
                _ => {}
            }
        }
        // Memory for a very large bank does not stay.
        for memory in [packed, text] {
            memory.clear();
            memory.shrink_to(16 << 20);
        }
        Ok(bank)
    })
}

// ---- Databases ----

/// Rows are read in pieces of this many, by all processors.
const PIECE: i64 = 8192;

fn database(path: &Path) -> Result<Connection> {
    // Immutable: the file is not locked, journaled or touched in any way.
    let address = format!("file:{}?mode=ro&immutable=1", percent_encoding::utf8_percent_encode(&path.to_string_lossy().replace('\\', "/"), PATH));
    let db = Connection::open_with_flags(address, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    db.execute_batch("PRAGMA cache_size = -8192; PRAGMA mmap_size = 8589934592;")?;
    Ok(db)
}

const PATH: &percent_encoding::AsciiSet = &percent_encoding::CONTROLS.add(b' ').add(b'%').add(b'?').add(b'#');

/// Goes through a table on several processors, each with a connection of its own. `read` gets the numbers of its rows.
fn pieces<T: Send>(path: &Path, table: &str, read: impl Fn(&Connection, i64, i64) -> Result<T> + Sync, take: impl FnMut(Result<T>) -> Result<()>) -> Result<()> {
    let last: i64 = database(path)?.query_row(&format!("SELECT ifnull(max(rowid), 0) FROM {table}"), [], |r| r.get(0))?;
    let work = |i: usize| {
        let from = i as i64 * PIECE;
        read(&database(path)?, from + 1, from + PIECE)
    };
    each_in_order(usize::MAX, (last as usize).div_ceil(PIECE as usize), work, take)
}

/// What a file of versions before 0.6 says about itself.
pub fn older_info(path: &Path) -> Result<Info> {
    let info: String = database(path)?.query_row("SELECT value FROM info WHERE key = 'info'", [], |r| r.get(0))?;
    Ok(serde_json::from_str(&info)?)
}

/// Turns such a file into one of now. It stays as it is.
pub fn older(path: &Path, folder: &Path) -> Result<()> {
    let before = older_info(path)?;
    let db = database(path)?;
    let info = Info { terms: 0, forms: 0, meta: 0, kanji: 0, ..before.clone() };
    let packing: Option<Vec<u8>> = db.query_row("SELECT value FROM info WHERE key = 'packing'", [], |r| r.get(0)).optional()?;
    let packing = packing.map(|p| zstd::dict::DecoderDictionary::copy(&p));
    let mut writer = Writer::new(&store::file_for(folder, &info.title), info)?;
    let terms = |db: &Connection, from: i64, to: i64| -> Result<Bank> {
        use std::io::Read;
        let mut bank = Bank::default();
        let mut text = Vec::new();
        let mut statement = db.prepare("SELECT expression, reading, tags, rules, score, glossary, term_tags FROM term WHERE id BETWEEN ? AND ? ORDER BY id")?;
        let mut rows = statement.query([from, to])?;
        while let Some(r) = rows.next()? {
            let packed = r.get_ref(5)?.as_blob()?;
            text.clear();
            match &packing {
                Some(own) => zstd::stream::read::Decoder::with_prepared_dictionary(packed, own)?.read_to_end(&mut text)?,
                None => zstd::stream::read::Decoder::new(packed)?.read_to_end(&mut text)?,
            };
            let word = |i| r.get_ref(i).ok().and_then(|v| v.as_str().ok()).unwrap_or_default();
            bank.term(&NewTerm { expression: word(0), reading: word(1), tags: word(2), rules: word(3), score: r.get(4)?, glossary: &text, term_tags: word(6) })?;
        }
        Ok(bank)
    };
    pieces(path, "term", terms, |bank| writer.add(bank?))?;
    for (table, column, kind) in [("term_meta", "expression", Kind::Meta), ("kanji_meta", "character", Kind::KanjiMeta)] {
        let meta = |db: &Connection, from: i64, to: i64| -> Result<Bank> {
            let mut bank = Bank::default();
            let mut statement = db.prepare(&format!("SELECT {column}, mode, data FROM {table} WHERE id BETWEEN ? AND ? ORDER BY id"))?;
            let mut rows = statement.query([from, to])?;
            while let Some(r) = rows.next()? {
                bank.meta(kind, r.get_ref(0)?.as_str()?, r.get_ref(1)?.as_str()?, r.get_ref(2)?.as_str()?.as_bytes());
            }
            Ok(bank)
        };
        pieces(path, table, meta, |bank| writer.add(bank?))?;
    }
    let mut bank = Bank::default();
    let mut statement = db.prepare("SELECT character, onyomi, kunyomi, tags, meanings, stats FROM kanji ORDER BY id")?;
    let mut rows = statement.query([])?;
    while let Some(r) = rows.next()? {
        let text = |i| r.get_ref(i).ok().and_then(|v| v.as_str().ok()).unwrap_or_default();
        bank.kanji(std::array::from_fn(text));
    }
    let mut statement = db.prepare("SELECT name, category, ord, notes FROM tag")?;
    bank.tags = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
    writer.add(bank)?;
    let mut statement = db.prepare("SELECT path, data FROM media ORDER BY rowid")?;
    let mut rows = statement.query([])?;
    while let Some(r) = rows.next()? {
        let data = r.get_ref(1)?.as_blob()?;
        writer.picture(r.get_ref(0)?.as_str()?, data, false, data.len())?;
    }
    // The old file is deleted after this, so nothing may be missing.
    let now = writer.info();
    if (now.terms, now.meta, now.kanji) != (before.terms, before.meta, before.kanji) {
        bail!("{} of {} words, {} of {} frequencies and accents, {} of {} kanji", now.terms, before.terms, now.meta, before.meta, now.kanji, before.kanji);
    }
    writer.finish()?;
    Ok(())
}

// ---- Memento ----

pub struct MementoDictionary {
    pub title: String,
    pub enabled: bool,
}

/// The dictionaries of a Memento database in the order the user gave them. Only reads.
pub fn memento(path: &Path, folder: &Path, progress: Progress) -> Result<Vec<MementoDictionary>> {
    let db = database(path)?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version != 4 {
        bail!("this Memento database has format {version}, only 4 is known. Add the original .zip files instead");
    }
    let resources = path.parent().unwrap_or(Path::new(".")).join("res");
    let disabled: Vec<i64> = db.prepare("SELECT dic_id FROM dict_disabled")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let list: Vec<(i64, String, String)> = db
        .prepare("SELECT dic_id, title, revision FROM directory ORDER BY dic_id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let start = now().saturating_sub(list.len() as u64);

    let mut writers: Vec<(i64, Writer)> = Vec::new();
    for (i, (id, title, revision)) in list.iter().enumerate() {
        let styles = std::fs::read_to_string(resources.join(title).join("styles.css")).unwrap_or_default();
        let info = Info { title: title.clone(), revision: revision.clone(), styles, added: start + i as u64, ..Info::default() };
        writers.push((*id, Writer::new(&store::file_for(folder, title), info)?));
    }

    // Dictionaries were added one after another, so a piece of a table is about one of them, or two.
    type Banks = Vec<(i64, Bank)>;
    fn of(banks: &mut Banks, id: i64) -> &mut Bank {
        if banks.last().is_none_or(|b| b.0 != id) {
            banks.push((id, Bank::default()));
        }
        &mut banks.last_mut().expect("just added").1
    }
    let text = |r: &rusqlite::Row, i| -> String { r.get_ref(i).ok().and_then(|v| v.as_str().ok()).unwrap_or_default().into() };
    let mut done = 0;
    let mut take = |banks: Result<Banks>| -> Result<()> {
        for (id, bank) in banks? {
            if let Some((_, writer)) = writers.iter_mut().find(|w| w.0 == id) {
                writer.add(bank)?;
            }
        }
        done += PIECE;
        if done % (PIECE * 16) == 0 {
            progress(&format!("{done} entries"));
        }
        Ok(())
    };
    let terms = |db: &Connection, from: i64, to: i64| -> Result<Banks> {
        let mut banks = Banks::new();
        let mut statement =
            db.prepare("SELECT dic_id, expression, reading, def_tags, rules, score, glossary, term_tags FROM term_bank WHERE rowid BETWEEN ? AND ? ORDER BY rowid")?;
        let mut rows = statement.query([from, to])?;
        while let Some(r) = rows.next()? {
            let [expression, reading, tags, rules, glossary, term_tags] = [1, 2, 3, 4, 6, 7].map(|i| text(r, i));
            let glossary = if serde_json::from_str::<&RawValue>(&glossary).is_ok() { &glossary } else { "[]" };
            let score = r.get::<_, Option<f64>>(5)?.unwrap_or_default();
            let term = NewTerm { expression: &expression, reading: &reading, tags: &tags, rules: &rules, score, glossary: glossary.trim().as_bytes(), term_tags: &term_tags };
            add_term(of(&mut banks, r.get(0)?), term)?;
        }
        Ok(banks)
    };
    pieces(path, "term_bank", terms, &mut take)?;
    for (table, kind) in [("term_meta_bank", Kind::Meta), ("kanji_meta_bank", Kind::KanjiMeta)] {
        let meta = |db: &Connection, from: i64, to: i64| -> Result<Banks> {
            let mut banks = Banks::new();
            let mut statement = db.prepare(&format!("SELECT dic_id, expression, mode, type, data FROM {table} WHERE rowid BETWEEN ? AND ? ORDER BY rowid"))?;
            let mut rows = statement.query([from, to])?;
            while let Some(r) = rows.next()? {
                let data = memento_value(r.get(3)?, r.get_ref(4)?)?;
                of(&mut banks, r.get(0)?).meta(kind, &text(r, 1), &text(r, 2), data.as_bytes());
            }
            Ok(banks)
        };
        pieces(path, table, meta, &mut take)?;
    }

    progress("kanji and tags");
    let mut banks = Banks::new();
    let mut statement = db.prepare("SELECT dic_id, char, onyomi, kunyomi, tags, meanings, stats FROM kanji_bank ORDER BY dic_id, rowid")?;
    let mut rows = statement.query([])?;
    while let Some(r) = rows.next()? {
        let texts: [String; 6] = std::array::from_fn(|i| text(r, i + 1));
        of(&mut banks, r.get(0)?).kanji(std::array::from_fn(|i| texts[i].as_str()));
    }
    let mut statement = db.prepare("SELECT dic_id, name, category, ord, notes FROM tag_bank ORDER BY dic_id")?;
    let mut rows = statement.query([])?;
    while let Some(r) = rows.next()? {
        let order = r.get::<_, Option<f64>>(3)?.unwrap_or_default();
        of(&mut banks, r.get(0)?).tags.push((text(r, 1), text(r, 2), order, text(r, 4)));
    }
    take(Ok(banks))?;

    let mut out = Vec::new();
    for (id, mut writer) in writers {
        let title = writer.title().to_string();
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

fn add_folder(writer: &mut Writer, base: &Path, folder: &Path) -> Result<()> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Ok(()) };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            add_folder(writer, base, &path)?;
        } else if path.extension().is_none_or(|e| e != "css" && e != "json") {
            let name = path.strip_prefix(base)?.to_string_lossy().replace('\\', "/");
            let data = std::fs::read(&path)?;
            writer.picture(&name, &data, false, data.len())?;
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
            only_a_form(item.to_string().as_bytes()).map(|g| String::from_utf8(g).unwrap())
        };
        assert_eq!(read("gerund of dar combined with lo").unwrap(), r#"[["dar",["gerund + lo"]]]"#);
        assert_eq!(read("The plural form of walk; more than one walk.").unwrap(), r#"[["walk",["plural form"]]]"#);
        assert_eq!(read("The front of a ship."), None);
    }
}
