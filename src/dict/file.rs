//! The file of a dictionary, made to be written by all processors at once and to be read where it is needed.
//!
//! It is one file, which the system maps into memory. A header says where its parts are:
//!
//! - **Texts**: the definitions as they were in the archive, about 32 KB at a time, packed with zstd.
//! - **Rows** of words, frequencies and accents, kanji and pictures. They are not packed, so a word is compared where it
//!   is. The place of a row is its number.
//! - **An index** for each kind of row, by the hash of its keys: a filter that says without looking further that a word
//!   is not there, which is the answer for nearly every form that is tried; then where the entries of a hash begin; then
//!   the entries, which are the rest of the hash and a row.
//!
//! All numbers have their lowest byte first. What does not fit together is treated as if it was not there.

use super::store::Info;
use anyhow::{Context, Result, bail};
use memmap2::Mmap;
use nuvigo_dict::hash;
use nuvigo_dict::json::{self, Rows};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

pub const EXTENSION: &str = "dict";
const MARK: [u8; 8] = *b"Nuvigo\x00\x01";
/// Large blocks pack faster and better, and a word needs all of its block.
const BLOCK: usize = 32 << 10;

/// What rows are about.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Term,
    /// A frequency or an accent of a word.
    Meta,
    Kanji,
    KanjiMeta,
    Picture,
}
const KINDS: usize = 5;
/// The parts after those: what is known about all, where the blocks are, and what many words have in common.
const ABOUT: usize = KINDS * 2;
const BLOCKS: usize = ABOUT + 1;
const SHARED: usize = ABOUT + 2;
const PARTS: usize = ABOUT + 3;
const HEADER: usize = 16 + PARTS * 16;

/// What is read when a dictionary is opened.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct About {
    pub info: Info,
    /// The language that its words look like, when it does not say it.
    pub looks_like: String,
    /// "freq" or "pitch", what its first row about a word is.
    pub first: String,
    /// Name, category, order and notes.
    pub tags: Vec<(String, String, f64, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    block: u32,
    offset: u32,
    pub length: u32,
}

/// A word of a dictionary, without its definitions.
#[derive(Clone, Copy, Debug)]
pub struct Term<'a> {
    pub id: u32,
    pub expression: &'a str,
    /// "" when it is the expression.
    pub reading: &'a str,
    pub tags: &'a str,
    pub rules: &'a str,
    pub term_tags: &'a str,
    pub score: f64,
    pub glossary: Place,
    /// It has more than pointers to other words.
    pub says: bool,
}

// ---- Numbers and texts in rows ----

fn put_size(out: &mut Vec<u8>, mut size: usize) {
    while size > 127 {
        out.push(size as u8 | 128);
        size >>= 7;
    }
    out.push(size as u8);
}

fn put_text(out: &mut Vec<u8>, text: &[u8]) {
    put_size(out, text.len());
    out.extend_from_slice(text);
}

/// Reads what was put there, one after the other.
struct Reading<'a>(&'a [u8]);

impl<'a> Reading<'a> {
    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (out, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(out)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(4)?.try_into().ok()?))
    }

    fn size(&mut self) -> Option<usize> {
        let (mut out, mut by) = (0, 0);
        loop {
            let byte = *self.bytes(1)?.first()?;
            out |= ((byte & 127) as usize).checked_shl(by)?;
            by += 7;
            if byte < 128 {
                return Some(out);
            }
        }
    }

    fn text(&mut self) -> Option<&'a str> {
        let size = self.size()?;
        std::str::from_utf8(self.bytes(size)?).ok()
    }
}

// ---- Writing ----

/// The rows of one kind, and the hashes that lead to them.
#[derive(Default)]
struct Draft {
    rows: Vec<u8>,
    keys: Vec<(u64, u32)>,
}

impl Draft {
    fn row(&mut self, keys: &[&[u8]]) {
        let at = self.rows.len() as u32;
        self.keys.extend(keys.iter().map(|key| (hash(key), at)));
    }
}

/// What one processor makes of one part of an archive. They are put together in order.
#[derive(Default)]
pub struct Bank {
    drafts: [Draft; KINDS],
    /// Definitions that wait until there are enough of them for a block.
    raw: Vec<u8>,
    texts: Vec<u8>,
    /// The packed and the whole size of each block.
    blocks: Vec<(u32, u32)>,
    /// Definitions that were there already. Many words have the same.
    known: HashMap<u64, Place>,
    shared: Shared,
    pub tags: Vec<(String, String, f64, String)>,
    pub info: Info,
    first: String,
    /// Some words, which show the language.
    some: Vec<String>,
}

/// Score, tags and classes, which are the same for many words.
#[derive(Default)]
struct Shared {
    all: HashMap<Vec<u8>, u32>,
    data: Vec<u8>,
}

impl Shared {
    fn place(&mut self, one: &[u8]) -> u32 {
        if let Some(&at) = self.all.get(one) {
            return at;
        }
        let at = self.data.len() as u32;
        self.data.extend_from_slice(one);
        self.all.insert(one.to_vec(), at);
        at
    }
}

/// A row of a term bank. The definitions are JSON.
#[derive(Default)]
pub struct NewTerm<'a> {
    pub expression: &'a str,
    pub reading: &'a str,
    pub tags: &'a str,
    pub rules: &'a str,
    pub score: f64,
    pub glossary: &'a [u8],
    pub term_tags: &'a str,
}

thread_local! {
    static PACKER: RefCell<Option<zstd::bulk::Compressor<'static>>> = const { RefCell::new(None) };
    static UNPACKER: RefCell<Option<zstd::bulk::Decompressor<'static>>> = const { RefCell::new(None) };
}

impl Bank {
    pub fn term(&mut self, t: &NewTerm) -> Result<()> {
        let mut shared = t.score.to_le_bytes().to_vec();
        for text in [t.tags, t.rules, t.term_tags] {
            put_text(&mut shared, text.as_bytes());
        }
        let shared = self.shared.place(&shared);
        let glossary = self.glossary(t.glossary)?;
        let reading = if t.reading == t.expression { "" } else { t.reading };
        let draft = &mut self.drafts[Kind::Term as usize];
        let keys = [t.expression.as_bytes(), reading.as_bytes()];
        draft.row(&keys[..if reading.is_empty() { 1 } else { 2 }]);
        let rows = &mut draft.rows;
        for number in [glossary.block, glossary.offset << 1 | says(t.glossary) as u32, glossary.length, shared] {
            rows.extend_from_slice(&number.to_le_bytes());
        }
        put_text(rows, t.expression.as_bytes());
        put_text(rows, reading.as_bytes());
        self.info.terms += 1;
        self.info.has_rules |= !t.rules.is_empty();
        self.info.forms += (t.tags == "non-lemma") as u64;
        if self.some.len() < 400 {
            self.some.push(format!("{} {}", t.expression, t.reading));
        }
        Ok(())
    }

    fn glossary(&mut self, text: &[u8]) -> Result<Place> {
        let own = hash(text);
        if let Some(place) = self.known.get(&own).filter(|p| p.length as usize == text.len()) {
            return Ok(*place);
        }
        let place = Place { block: self.blocks.len() as u32, offset: self.raw.len() as u32, length: text.len() as u32 };
        self.raw.extend_from_slice(text);
        self.known.insert(own, place);
        if self.raw.len() >= BLOCK {
            self.pack()?;
        }
        Ok(place)
    }

    fn pack(&mut self) -> Result<()> {
        if self.raw.is_empty() {
            return Ok(());
        }
        let from = self.texts.len();
        let room = zstd::zstd_safe::compress_bound(self.raw.len());
        self.texts.reserve(room);
        let size = PACKER.with_borrow_mut(|packer| {
            if packer.is_none() {
                *packer = Some(zstd::bulk::Compressor::new(1)?);
            }
            self.texts.resize(from + room, 0);
            packer.as_mut().expect("just made").compress_to_buffer(&self.raw, &mut self.texts[from..])
        })?;
        self.texts.truncate(from + size);
        self.blocks.push((size as u32, self.raw.len() as u32));
        self.raw.clear();
        Ok(())
    }

    /// A frequency or an accent, of a word or of a kanji. `data` is JSON.
    pub fn meta(&mut self, kind: Kind, key: &str, mode: &str, data: &[u8]) {
        let draft = &mut self.drafts[kind as usize];
        draft.row(&[key.as_bytes()]);
        for text in [key.as_bytes(), mode.as_bytes(), data] {
            put_text(&mut draft.rows, text);
        }
        self.info.meta += 1;
        if kind == Kind::Meta {
            if self.first.is_empty() {
                self.first = mode.into();
            }
            if self.some.len() < 400 {
                self.some.push(format!("{key} {}", String::from_utf8_lossy(data)));
            }
        }
    }

    /// Character, on and kun readings, tags, meanings and stats.
    pub fn kanji(&mut self, texts: [&str; 6]) {
        let draft = &mut self.drafts[Kind::Kanji as usize];
        draft.row(&[texts[0].as_bytes()]);
        for text in texts {
            put_text(&mut draft.rows, text.as_bytes());
        }
        self.info.kanji += 1;
        if self.some.len() < 400 {
            self.some.push(texts[..3].join(" "));
        }
    }
}

/// Whether a definition is more than a list of the words that this one is a form of.
fn says(glossary: &[u8]) -> bool {
    let Some(first) = glossary.strip_prefix(b"[").and_then(|g| g.iter().find(|c| !c.is_ascii_whitespace())) else { return false };
    match first {
        b']' => false,
        b'[' => {
            // Its items are rows as long as they are lists.
            let (Ok(mut rows), mut fields) = (Rows::new(glossary), Vec::new()) else { return false };
            loop {
                match rows.next(&mut fields) {
                    Ok(true) => {}
                    Ok(false) => return false,
                    Err(_) => return true,
                }
            }
        }
        _ => true,
    }
}

/// Writes one dictionary into a temporary file, which takes its final place in `finish`.
pub struct Writer {
    file: Option<BufWriter<std::fs::File>>,
    temporary: PathBuf,
    target: PathBuf,
    at: u64,
    blocks: Vec<u8>,
    shared: Shared,
    drafts: [Draft; KINDS],
    about: About,
    some: Vec<String>,
}

impl Writer {
    pub fn new(target: &Path, info: Info) -> Result<Self> {
        if info.title.trim().is_empty() {
            bail!("the dictionary has no title");
        }
        std::fs::create_dir_all(target.parent().context("it has no folder")?)?;
        // Two programs can add the same one at the same time.
        let temporary = target.with_extension(format!("{}.part", std::process::id()));
        let mut file = BufWriter::with_capacity(1 << 20, std::fs::File::create(&temporary)?);
        file.write_all(&[0; HEADER])?;
        Ok(Self {
            file: Some(file),
            temporary,
            target: target.into(),
            at: HEADER as u64,
            blocks: Vec::new(),
            shared: Shared::default(),
            drafts: Default::default(),
            about: About { info, ..About::default() },
            some: Vec::new(),
        })
    }

    pub fn title(&self) -> &str {
        &self.about.info.title
    }

    fn write(&mut self, data: &[u8]) -> Result<()> {
        self.file.as_mut().expect("open until finished").write_all(data)?;
        self.at += data.len() as u64;
        Ok(())
    }

    /// Adds what was made of the next part of the archive.
    pub fn add(&mut self, mut bank: Bank) -> Result<()> {
        bank.pack()?;
        let first = (self.blocks.len() / 16) as u32;
        let mut at = self.at;
        for (packed, whole) in &bank.blocks {
            self.blocks.extend_from_slice(&at.to_le_bytes());
            self.blocks.extend_from_slice(&packed.to_le_bytes());
            self.blocks.extend_from_slice(&whole.to_le_bytes());
            at += *packed as u64;
        }
        self.write(&bank.texts)?;
        // The blocks and what words share have other numbers in the whole file.
        let mut places = HashMap::with_capacity(bank.shared.all.len());
        for (one, at) in &bank.shared.all {
            places.insert(*at, self.shared.place(one));
        }
        let terms = &mut bank.drafts[Kind::Term as usize];
        let mut done = u32::MAX;
        for &(_, row) in &terms.keys {
            // The second key of a word comes right after the first one.
            if std::mem::replace(&mut done, row) != row {
                let head = &mut terms.rows[row as usize..row as usize + 16];
                let block = u32::from_le_bytes(head[..4].try_into()?) + first;
                head[..4].copy_from_slice(&block.to_le_bytes());
                let shared = places[&u32::from_le_bytes(head[12..].try_into()?)];
                head[12..].copy_from_slice(&shared.to_le_bytes());
            }
        }
        for (all, new) in self.drafts.iter_mut().zip(bank.drafts) {
            let from = u32::try_from(all.rows.len()).ok().filter(|_| all.rows.len() + new.rows.len() <= u32::MAX as usize).context("it is too large")?;
            all.rows.extend_from_slice(&new.rows);
            all.keys.extend(new.keys.iter().map(|&(hash, row)| (hash, row + from)));
        }
        let info = &mut self.about.info;
        info.terms += bank.info.terms;
        info.forms += bank.info.forms;
        info.meta += bank.info.meta;
        info.kanji += bank.info.kanji;
        info.has_rules |= bank.info.has_rules;
        self.about.tags.extend(bank.tags);
        if self.about.first.is_empty() {
            self.about.first = bank.first;
        }
        if self.some.len() < 400 {
            self.some.extend(bank.some);
        }
        Ok(())
    }

    /// A picture or any other file that belongs to the definitions, as it is or deflated.
    pub fn picture(&mut self, path: &str, data: &[u8], deflated: bool, size: usize) -> Result<()> {
        let at = self.at;
        let draft = &mut self.drafts[Kind::Picture as usize];
        draft.row(&[path.as_bytes()]);
        put_text(&mut draft.rows, path.as_bytes());
        for number in [at as usize, data.len(), size, deflated as usize] {
            put_size(&mut draft.rows, number);
        }
        self.write(data)
    }

    /// What it has so far.
    pub fn info(&self) -> &Info {
        &self.about.info
    }

    pub fn finish(mut self) -> Result<Info> {
        let info = &self.about.info;
        if info.terms + info.meta + info.kanji == 0 {
            bail!("\"{}\" has no entries", info.title);
        }
        if info.language.is_empty() {
            self.about.looks_like = super::store::guess(&self.some).map_or("", |l| l.code()).into();
        }
        let mut parts: Vec<(u64, u64)> = Vec::new();
        for draft in std::mem::take(&mut self.drafts) {
            for data in [draft.rows, index(draft.keys)] {
                parts.push((self.at, data.len() as u64));
                self.write(&data)?;
            }
        }
        let about = serde_json::to_vec(&self.about)?;
        for data in [about, std::mem::take(&mut self.blocks), std::mem::take(&mut self.shared.data)] {
            parts.push((self.at, data.len() as u64));
            self.write(&data)?;
        }
        let mut header = MARK.to_vec();
        header.extend_from_slice(&self.at.to_le_bytes());
        for (at, size) in parts {
            header.extend_from_slice(&at.to_le_bytes());
            header.extend_from_slice(&size.to_le_bytes());
        }
        let mut file = self.file.take().expect("open until finished").into_inner().map_err(|e| e.into_error())?;
        file.seek(SeekFrom::Start(0))?;
        file.write_all(&header)?;
        file.sync_data()?;
        drop(file);
        if let Err(problem) = std::fs::rename(&self.temporary, &self.target) {
            // Windows does not replace a file that is open. `open_all` takes the newer one of two.
            let beside = self.target.with_extension(format!("{}.{EXTENSION}", self.about.info.added));
            if !self.target.exists() || std::fs::rename(&self.temporary, beside).is_err() {
                return Err(problem.into());
            }
        }
        Ok(std::mem::take(&mut self.about.info))
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // Nothing is left of one that was not finished.
        if self.file.take().is_some() || self.temporary.exists() {
            let _ = std::fs::remove_file(&self.temporary);
        }
    }
}

// ---- The index ----

/// Eight bits for each key, one in each number of a group of eight.
const SALT: [u32; 8] = [0x47b6_137b, 0x4497_4d91, 0x8824_ad5b, 0xa2b7_289d, 0x7054_95c7, 0x2df1_424b, 0x9efc_4947, 0x5c6b_fb31];
const GROUP: usize = 32;

#[inline(always)]
fn bits(hash: u64) -> [u32; 8] {
    SALT.map(|salt| 1 << ((hash as u32).wrapping_mul(salt) >> 27))
}

#[inline(always)]
fn group(hash: u64, groups: usize) -> usize {
    (((hash >> 32) * groups as u64) >> 32) as usize
}

fn index(keys: Vec<(u64, u32)>) -> Vec<u8> {
    if keys.is_empty() {
        return Vec::new();
    }
    let depth = (keys.len() / 4).max(1).ilog2().min(28);
    let places = 1usize << depth;
    let groups = (keys.len() * 12).div_ceil(GROUP * 8);
    let (filter, starts) = (12, 12 + groups * GROUP);
    let entries = starts + (places + 1) * 4;
    let mut out = vec![0u8; entries + keys.len() * 8];
    for (at, number) in [depth, groups as u32, keys.len() as u32].into_iter().enumerate() {
        out[at * 4..at * 4 + 4].copy_from_slice(&number.to_le_bytes());
    }
    // Each processor takes the hashes that begin with the same bits. Their entries are next to each other.
    let share = depth.min(6);
    let keys = &keys;
    let sorted: Vec<Vec<(u64, u32)>> = in_order(if keys.len() < 20_000 { 1 } else { usize::MAX }, 1 << share, |part| {
        let mut own: Vec<(u64, u32)> = keys.iter().filter(|(hash, _)| (hash >> 32 >> (32 - share)) as usize == part).copied().collect();
        // In a list of forms, a word can have the same key twice.
        own.sort_unstable_by_key(|&(hash, row)| ((hash >> 32 >> (32 - depth)) as u32, hash as u32, row));
        own
    });
    let mut at = 0u32;
    let mut place = 0;
    for &(hash, row) in sorted.iter().flatten() {
        let own = (hash >> 32 >> (32 - depth)) as usize;
        while place <= own {
            out[starts + place * 4..starts + place * 4 + 4].copy_from_slice(&at.to_le_bytes());
            place += 1;
        }
        let entry = entries + at as usize * 8;
        out[entry..entry + 4].copy_from_slice(&(hash as u32).to_le_bytes());
        out[entry + 4..entry + 8].copy_from_slice(&row.to_le_bytes());
        let from = filter + group(hash, groups) * GROUP;
        for (i, bit) in bits(hash).into_iter().enumerate() {
            let lane: &mut [u8; 4] = (&mut out[from + i * 4..from + i * 4 + 4]).try_into().expect("4 bytes");
            *lane = (u32::from_le_bytes(*lane) | bit).to_le_bytes();
        }
        at += 1;
    }
    for place in place..=places {
        out[starts + place * 4..starts + place * 4 + 4].copy_from_slice(&at.to_le_bytes());
    }
    out
}

/// Does the work for 0, 1, 2 … on several processors, and gives the results in this order.
pub fn in_order<T: Send>(most: usize, count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let mut out = Vec::with_capacity(count);
    each_in_order(most, count, work, |one| {
        out.push(one);
        Ok(())
    })
    .expect("taking them does not fail");
    out
}

/// The same, and each result is taken as soon as those before it were.
pub fn each_in_order<T: Send>(most: usize, count: usize, work: impl Fn(usize) -> T + Sync, mut take: impl FnMut(T) -> Result<()>) -> Result<()> {
    // Asking for it takes longer than some of the work.
    static PROCESSORS: LazyLock<usize> = LazyLock::new(|| std::thread::available_parallelism().map_or(4, |n| n.get()));
    let threads = PROCESSORS.min(most).min(count);
    if threads < 2 {
        return (0..count).try_for_each(|i| take(work(i)));
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let (next, work) = (&next, &work);
    std::thread::scope(|scope| {
        let (send, receive) = std::sync::mpsc::sync_channel(threads * 2);
        for _ in 0..threads {
            let send = send.clone();
            scope.spawn(move || {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    // Nobody listens any more after a mistake.
                    if i >= count || send.send((i, work(i))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(send);
        let mut early = HashMap::new();
        for wanted in 0..count {
            let one = loop {
                if let Some(one) = early.remove(&wanted) {
                    break one;
                }
                let (i, one) = receive.recv().context("a part was not finished")?;
                early.insert(i, one);
            };
            take(one)?;
        }
        Ok(())
    })
}

// ---- Reading ----

pub struct Reader {
    map: Mmap,
    parts: [Range<usize>; PARTS],
    indexes: [Option<Index>; KINDS],
    /// The blocks that were read last.
    recent: Mutex<Vec<(u32, Arc<Vec<u8>>)>>,
}

#[derive(Clone, Copy)]
struct Index {
    depth: u32,
    groups: usize,
    count: usize,
    filter: usize,
    starts: usize,
    entries: usize,
}

impl Reader {
    pub fn open(path: &Path) -> Result<(Self, About)> {
        let file = std::fs::File::open(path)?;
        // SAFETY: nobody writes into a finished file. A new version takes its place as a file of its own.
        let map = unsafe { Mmap::map(&file)? };
        let mut reading = Reading(&map);
        let number = |r: &mut Reading| Some(u64::from_le_bytes(r.bytes(8)?.try_into().ok()?) as usize);
        if reading.bytes(8) != Some(&MARK) || number(&mut reading) != Some(map.len()) {
            bail!("the file is damaged");
        }
        let mut parts: [Range<usize>; PARTS] = std::array::from_fn(|_| 0..0);
        for part in &mut parts {
            let (from, size) = (number(&mut reading).unwrap_or(usize::MAX), number(&mut reading).unwrap_or(usize::MAX));
            *part = from..from.checked_add(size).filter(|&end| end <= map.len()).context("the file is damaged")?;
        }
        let about: About = serde_json::from_slice(&map[parts[ABOUT].clone()])?;
        let indexes = std::array::from_fn(|kind| Index::read(&map, parts[kind * 2 + 1].clone()));
        Ok((Self { map, parts, indexes, recent: Mutex::new(Vec::new()) }, about))
    }

    fn part(&self, part: usize) -> &[u8] {
        &self.map[self.parts[part].clone()]
    }

    /// Whether the word can be there. It is only wrong with a yes, about once in two hundred times.
    #[inline]
    pub fn may_have(&self, kind: Kind, hash: u64) -> bool {
        let Some(index) = &self.indexes[kind as usize] else { return false };
        let from = index.filter + group(hash, index.groups) * GROUP;
        let Some(lanes) = self.map.get(from..from + GROUP) else { return false };
        let mut missing = 0;
        for (lane, bit) in lanes.as_chunks().0.iter().zip(bits(hash)) {
            missing |= !u32::from_le_bytes(*lane) & bit;
        }
        missing == 0
    }

    /// Where the rows are that have this hash. Those with another key are among them, though hardly ever.
    fn places(&self, kind: Kind, hash: u64) -> impl Iterator<Item = u32> {
        let index = self.indexes[kind as usize].as_ref().filter(|_| self.may_have(kind, hash));
        let entries = index.and_then(|i| self.map.get(i.range(&self.map, hash))).unwrap_or_default();
        entries.as_chunks::<8>().0.iter().filter_map(move |entry| {
            let mut entry = Reading(entry);
            let (rest, row) = (entry.u32()?, entry.u32()?);
            (rest == hash as u32).then_some(row)
        })
    }

    fn rows(&self, kind: Kind, hash: u64) -> impl Iterator<Item = (u32, Reading<'_>)> {
        let rows = self.part(kind as usize * 2);
        self.places(kind, hash).filter_map(|row| Some((row, Reading(rows.get(row as usize..)?))))
    }

    /// Has the disk read these places at the same time. A word that was not looked up since the computer was started needs
    /// hundreds of them. One after the other, each when it is needed, they take a tenth of a second.
    fn ahead(&self, places: impl Iterator<Item = Range<usize>>) {
        let mut last = 0..0;
        let new = places.filter(|place| {
            let pages = place.start / 4096..place.end.div_ceil(4096);
            place.end <= self.map.len() && std::mem::replace(&mut last, pages.clone()) != pages
        });
        #[cfg(unix)]
        for place in new {
            let _ = self.map.advise_range(memmap2::Advice::WillNeed, place.start, place.len());
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::{Memory, Threading};
            let all: Vec<_> = new.map(|p| Memory::WIN32_MEMORY_RANGE_ENTRY { VirtualAddress: self.map[p.start..].as_ptr() as _, NumberOfBytes: p.len() }).collect();
            if !all.is_empty() {
                // SAFETY: all of them are inside of the map, and it only reads.
                unsafe { Memory::PrefetchVirtualMemory(Threading::GetCurrentProcess(), all.len(), all.as_ptr(), 0) };
            }
        }
    }

    /// The first step before many rows are read: where they are.
    pub fn expect_entries(&self, kind: Kind, hashes: &[u64]) {
        let Some(index) = &self.indexes[kind as usize] else { return };
        self.ahead(hashes.iter().filter(|&&hash| self.may_have(kind, hash)).map(|&hash| index.range(&self.map, hash)));
    }

    /// The second step: the rows.
    pub fn expect_rows(&self, kind: Kind, hashes: &[u64]) {
        let from = self.parts[kind as usize * 2].start;
        self.ahead(hashes.iter().flat_map(|&hash| self.places(kind, hash)).map(|row| from + row as usize..from + row as usize + 200));
    }

    /// Before many definitions are read.
    pub fn expect_texts(&self, places: impl Iterator<Item = Place>) {
        self.ahead(places.filter_map(|place| self.packed(place.block)).map(|(packed, _)| packed));
    }

    /// The words that are written or read like this.
    pub fn terms<'a>(&'a self, key: &str, own: u64) -> impl Iterator<Item = Term<'a>> {
        self.rows(Kind::Term, own).filter_map(|(row, _)| self.term(row)).filter(move |t| t.expression == key || t.reading == key)
    }

    pub fn term(&self, id: u32) -> Option<Term<'_>> {
        let mut row = Reading(self.part(Kind::Term as usize * 2).get(id as usize..)?);
        let (block, offset, length, shared) = (row.u32()?, row.u32()?, row.u32()?, row.u32()?);
        let (expression, reading) = (row.text()?, row.text()?);
        let mut shared = Reading(self.part(SHARED).get(shared as usize..)?);
        let score = f64::from_le_bytes(shared.bytes(8)?.try_into().ok()?);
        let [tags, rules, term_tags] = [shared.text()?, shared.text()?, shared.text()?];
        Some(Term { id, expression, reading, tags, rules, term_tags, score, glossary: Place { block, offset: offset >> 1, length }, says: offset & 1 == 1 })
    }

    /// The frequencies and accents of a word or a kanji: "freq" or "pitch", and what it is as JSON.
    pub fn meta<'a>(&'a self, kind: Kind, key: &str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.rows(kind, hash(key.as_bytes())).filter_map(move |(_, mut row)| (row.text()? == key).then(|| Some((row.text()?, row.text()?)))?)
    }

    /// On and kun readings, tags, meanings and stats.
    pub fn kanji<'a>(&'a self, character: &str) -> impl Iterator<Item = [&'a str; 5]> {
        self.rows(Kind::Kanji, hash(character.as_bytes()))
            .filter_map(move |(_, mut row)| (row.text()? == character).then(|| Some([row.text()?, row.text()?, row.text()?, row.text()?, row.text()?]))?)
    }

    pub fn picture(&self, path: &str) -> Option<Vec<u8>> {
        self.rows(Kind::Picture, hash(path.as_bytes())).find_map(|(_, mut row)| {
            if row.text()? != path {
                return None;
            }
            let (at, length, size, deflated) = (row.size()?, row.size()?, row.size()?, row.size()? == 1);
            let place = at..at.checked_add(length)?;
            self.ahead(pieces(place.clone()));
            let packed = self.map.get(place)?;
            if !deflated {
                return Some(packed.into());
            }
            let mut out = Vec::new();
            nuvigo_dict::zip::inflate(packed, size, &mut out).ok().map(|_| out)
        })
    }

    /// Definitions, as JSON.
    pub fn text(&self, place: Place) -> Option<Text> {
        let known = |recent: &[(u32, Arc<Vec<u8>>)]| recent.iter().find(|r| r.0 == place.block).map(|r| r.1.clone());
        let block = known(&self.recent.lock().unwrap());
        let block = match block {
            Some(block) => block,
            None => {
                let block = Arc::new(self.block(place.block)?);
                let mut recent = self.recent.lock().unwrap();
                if recent.len() >= 16 {
                    recent.remove(0);
                }
                recent.push((place.block, block.clone()));
                block
            }
        };
        let range = place.offset as usize..place.offset as usize + place.length as usize;
        block.get(range.clone())?;
        Some(Text { block, range })
    }

    /// Where a block is, and how long it is when it is not packed.
    fn packed(&self, number: u32) -> Option<(Range<usize>, usize)> {
        let mut about = Reading(self.part(BLOCKS).get(number as usize * 16..)?);
        let at = u64::from_le_bytes(about.bytes(8)?.try_into().ok()?) as usize;
        let (packed, whole) = (about.u32()? as usize, about.u32()? as usize);
        Some((at..at.checked_add(packed)?, whole))
    }

    fn block(&self, number: u32) -> Option<Vec<u8>> {
        let (place, whole) = self.packed(number)?;
        let packed = self.map.get(place)?;
        UNPACKER.with_borrow_mut(|unpacker| {
            if unpacker.is_none() {
                *unpacker = zstd::bulk::Decompressor::new().ok();
            }
            unpacker.as_mut()?.decompress(packed, whole).ok()
        })
    }

    /// Has everything read that is needed for any word: the filters, where the entries of a hash begin, where the blocks
    /// are, and what many words have in common.
    pub fn warm(&self) {
        let indexes = self.indexes.iter().flatten().map(|index| index.filter..index.entries);
        self.ahead(indexes.chain([self.parts[BLOCKS].clone(), self.parts[SHARED].clone()]).flat_map(pieces));
    }
}

/// The system reads no more than this at a time.
fn pieces(place: Range<usize>) -> impl Iterator<Item = Range<usize>> {
    place.clone().step_by(128 << 10).map(move |at| at..(at + (128 << 10)).min(place.end))
}

/// A piece of a block.
pub struct Text {
    block: Arc<Vec<u8>>,
    range: Range<usize>,
}

impl std::ops::Deref for Text {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.block[self.range.clone()]
    }
}

impl Index {
    /// The numbers at its beginning say how long everything is, and it has to be as long as that.
    fn read(map: &[u8], part: Range<usize>) -> Option<Self> {
        let mut head = Reading(map.get(part.clone())?);
        let (depth, groups, count) = (head.u32()?, head.u32()? as usize, head.u32()? as usize);
        let filter = part.start + 12;
        let starts = filter + groups * GROUP;
        let entries = starts + ((1usize << depth.min(31)) + 1) * 4;
        (groups > 0 && entries + count * 8 == part.end).then_some(Self { depth, groups, count, filter, starts, entries })
    }

    /// Where the entries of a hash are.
    fn range(&self, map: &[u8], hash: u64) -> Range<usize> {
        let place = (hash >> 32 >> (32 - self.depth)) as usize;
        let start = |place: usize| {
            let at = self.starts + place * 4;
            map.get(at..at + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().expect("4 bytes")) as usize).min(self.count)
        };
        let (from, to) = (start(place), start(place + 1));
        self.entries + from * 8..self.entries + to.max(from) * 8
    }
}

/// The text of a field that has to be there.
pub fn field<'a>(fields: &[&'a [u8]], at: usize) -> std::borrow::Cow<'a, str> {
    fields.get(at).map_or("".into(), |f| json::anything(f))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_of(reader: &Reader) -> Vec<String> {
        let mut out = Vec::new();
        for word in ["猫", "ねこ", "犬", "word 7", "word 49999", "nothing"] {
            for t in reader.terms(word, hash(word.as_bytes())) {
                let text = reader.text(t.glossary).map_or("?".into(), |text| String::from_utf8_lossy(&text).into_owned());
                out.push(format!("{} {} {} {} {} {} {} {text}", t.expression, t.reading, t.tags, t.rules, t.term_tags, t.score, t.says));
            }
            out.extend(reader.meta(Kind::Meta, word).map(|(mode, data)| format!("{word} {mode} {data}")));
        }
        out.extend(reader.meta(Kind::KanjiMeta, "猫").map(|(mode, data)| format!("kanji {mode} {data}")));
        out.extend(reader.kanji("猫").map(|k| k.join("|")));
        out.extend(["a.png", "b/c.svg", "d.png"].iter().filter_map(|p| reader.picture(p)).map(|p| format!("{p:?}")));
        out
    }

    /// Two parts with all there is, as two processors would make them.
    fn small(path: &Path, words: usize) -> Result<Info> {
        let mut writer = Writer::new(path, Info { title: "Test".into(), language: "ja".into(), added: 1, ..Info::default() })?;
        for part in 0..2 {
            let mut bank = Bank::default();
            if part == 0 {
                let cat = NewTerm { expression: "猫", reading: "ねこ", tags: "n", rules: "", score: 2.5, glossary: r#"["cat"]"#.as_bytes(), term_tags: "P" };
                bank.term(&cat)?;
                bank.term(&NewTerm { expression: "ねこ", glossary: r#"[["猫", ["kana"]]]"#.as_bytes(), ..NewTerm::default() })?;
                bank.meta(Kind::Meta, "猫", "freq", b"12");
                bank.meta(Kind::KanjiMeta, "猫", "freq", b"900");
                bank.kanji(["猫", "ビョウ", "ねこ", "", r#"["cat"]"#, "{}"]);
            } else {
                bank.term(&NewTerm { expression: "犬", reading: "いぬ", tags: "n", glossary: r#"["dog"]"#.as_bytes(), ..NewTerm::default() })?;
            }
            for i in (part..words).step_by(2) {
                let (word, text) = (format!("word {i}"), format!(r#"["what {i} means"]"#));
                bank.term(&NewTerm { expression: &word, reading: &word, tags: ["n", "v"][i % 2], score: i as f64, glossary: text.as_bytes(), ..NewTerm::default() })?;
            }
            writer.add(bank)?;
        }
        writer.picture("a.png", &[1, 2, 3], false, 3)?;
        // "hello", deflated.
        writer.picture("b/c.svg", &[203, 72, 205, 201, 201, 7, 0], true, 5)?;
        writer.finish()
    }

    #[test]
    fn what_is_written_can_be_found() {
        let path = std::env::temp_dir().join(format!("nuvigo-file-{}.dict", std::process::id()));
        let info = small(&path, 50_000).unwrap();
        assert_eq!((info.terms, info.forms, info.meta, info.kanji, info.has_rules), (50_003, 0, 2, 1, false));
        let (reader, about) = Reader::open(&path).unwrap();
        assert_eq!((about.info.terms, about.info.title.as_str()), (50_003, "Test"));
        assert_eq!(
            all_of(&reader),
            [
                r#"猫 ねこ n  P 2.5 true ["cat"]"#,
                "猫 freq 12",
                r#"猫 ねこ n  P 2.5 true ["cat"]"#,
                r#"ねこ     0 false [["猫", ["kana"]]]"#,
                r#"犬 いぬ n   0 true ["dog"]"#,
                r#"word 7  v   7 true ["what 7 means"]"#,
                r#"word 49999  v   49999 true ["what 49999 means"]"#,
                "kanji freq 900",
                r#"ビョウ|ねこ||["cat"]|{}"#,
                "[1, 2, 3]",
                "[104, 101, 108, 108, 111]",
            ]
        );
        let wrong = (0..100_000).filter(|i| reader.may_have(Kind::Term, hash(format!("not there {i}").as_bytes()))).count();
        assert!(wrong < 1000, "the filter said yes to {wrong} of 100000 words that are not there");
        drop(reader);
        std::fs::remove_file(path).unwrap();
    }

    /// A disk or a download can damage a file. Then words are missing, but nothing else happens.
    #[test]
    fn a_damaged_file_does_no_harm() {
        let path = std::env::temp_dir().join(format!("nuvigo-damaged-{}.dict", std::process::id()));
        small(&path, 60).unwrap();
        let whole = std::fs::read(&path).unwrap();
        for cut in [0, 7, HEADER - 1, HEADER, whole.len() / 2, whole.len() - 1] {
            std::fs::write(&path, &whole[..cut]).unwrap();
            assert!(Reader::open(&path).is_err(), "it was cut after {cut} bytes");
        }
        for at in 0..whole.len() {
            for change in [1, 0x80, 0xff] {
                let mut data = whole.clone();
                data[at] ^= change;
                // Windows does not write into a file that is mapped, so each one is new.
                std::fs::remove_file(&path).unwrap();
                std::fs::write(&path, &data).unwrap();
                if let Ok((reader, _)) = Reader::open(&path) {
                    reader.warm();
                    all_of(&reader);
                }
            }
        }
        std::fs::remove_file(path).unwrap();
    }
}
