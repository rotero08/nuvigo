//! Japanese words. Rows that follow each other are the senses of one word when their numbers go up, also over the end of
//! a bank, so the first and the last word of each bank stay open for the merger.

use super::entry::Sense;
use super::merge::{Job, Merge, about, ranked};
use super::part::{Cell, Head, Order, Part, Tables};
use super::text::{hiragana, odd, push_number};
use crate::hash;
use crate::json::{self, Recent, Rows, Tape, end_of, text};
use crate::table::{Table, mix};
use alloc::borrow::Cow;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use anyhow::{Result, bail};

const CLASSES: [(&str, u32); 6] = [("v1", 1), ("v5", 2), ("vk", 4), ("vs", 8), ("vz", 16), ("adj-i", 32)];
/// Particles and the like, which the remote passes over.
pub const SMALL: u32 = 64;
/// All that change their form.
pub const CHANGES: u32 = SMALL - 1;

/// What a word is, said shortly. The order decides which ones are shown when there are many.
const KINDS: [(&str, &[&str]); 15] = [
    ("verb", &["v1", "v1-s", "v5", "vk", "vs-i", "vs-s", "vz", "vn", "vr"]),
    ("adjective", &["adj-i", "adj-ix", "adj-na", "adj-ku", "adj-shiku", "adj-t", "adj-f", "adj-nari"]),
    ("noun", &["n", "adj-no", "n-suf", "n-pref", "vs", "vs-c"]),
    ("adverb", &["adv", "adv-to"]),
    ("pronoun", &["pn"]),
    ("before nouns", &["adj-pn"]),
    ("particle", &["prt"]),
    ("auxiliary", &["aux", "aux-v", "aux-adj", "cop"]),
    ("conjunction", &["conj"]),
    ("exclamation", &["int"]),
    ("counter", &["ctr"]),
    ("number", &["num"]),
    ("suffix", &["suf"]),
    ("prefix", &["pref"]),
    ("phrase", &["exp", "id", "proverb"]),
];
const NOTES: [(&str, &str); 21] = [
    ("col", "casual"), ("sl", "slang"), ("net-sl", "net slang"), ("m-sl", "manga slang"), ("vulg", "vulgar"), ("derog", "insulting"), ("hon", "honorific"),
    ("hum", "humble"), ("pol", "polite"), ("fam", "familiar"), ("chn", "child's word"), ("joc", "joking"), ("fem", "female speech"), ("male", "male speech"),
    ("on-mim", "sound word"), ("abbr", "short form"), ("dated", "dated"), ("euph", "euphemism"), ("ksb", "Kansai"), ("yoji", "four-kanji word"), ("poet", "poetic"),
];
const OLD: [&str; 6] = ["arch", "obs", "rare", "hist", "poet", "dated"];
/// Grammar that JMdict lists as phrases. んだ alone would be a dialect word for "that's right".
const ENDINGS: [&str; 4] = ["のだ", "のです", "んだ", "んです"];
/// The same for dictionaries that do not say what a word is.
const PARTICLES: [&str; 33] = [
    "は", "が", "を", "に", "で", "と", "も", "の", "へ", "や", "か", "ね", "よ", "な", "さ", "ぞ", "ぜ", "わ", "から", "まで", "より", "だけ", "しか", "って", "だ", "です", "ます", "た", "て", "ば", "けど", "のに", "ので",
];

/// What the tags of a row say. There are few different ones, so each is read only once.
struct Tags {
    /// A table with ways to write the word, and not a sense.
    forms: bool,
    /// Which sense it is, or 0.
    number: u32,
    small: bool,
    old: bool,
    /// KIND|NOTE
    kinds: String,
}

impl Tags {
    fn of(text: &str) -> Self {
        let tags: Vec<_> = text.split(' ').filter(|t| !t.is_empty()).collect();
        let has = |tag: &str| tags.contains(&tag);
        let number = tags.first().filter(|t| t.bytes().all(|c| c.is_ascii_digit())).and_then(|t| t.parse().ok()).unwrap_or(0);
        let is = |(name, members): &(&str, &[&str])| tags.iter().any(|t| members.contains(t) || (*name == "verb" && t.starts_with("v5")));
        let mut kinds: Vec<_> = KINDS.iter().filter(|kind| is(kind)).map(|(name, _)| *name).collect();
        if kinds.first() == Some(&"verb") {
            kinds[0] = match (has("vt"), has("vi")) {
                (true, false) => "transitive verb",
                (false, true) => "intransitive verb",
                _ => "verb",
            };
            kinds.retain(|k| *k != "noun");
        } else if has("vs") {
            kinds.iter_mut().filter(|k| **k == "noun").for_each(|k| *k = "noun, する verb");
        }
        if has("exp") {
            kinds = vec!["phrase"];
        }
        let mut notes: Vec<_> = tags.iter().filter_map(|t| NOTES.iter().find(|(tag, _)| tag == t)).map(|(_, note)| *note).collect();
        if has("arch") || has("obs") {
            notes.push("old");
        }
        kinds.truncate(2);
        notes.truncate(2);
        Self {
            forms: has("forms"),
            number,
            small: ["prt", "cop", "aux", "aux-v", "aux-adj"].iter().any(|t| has(t)),
            old: OLD.iter().any(|t| has(t)),
            kinds: format!("{}|{}", kinds.join(", "), notes.join(", ")),
        }
    }
}

/// A word with its senses, while more of them can come.
struct Word<'a> {
    expression: Cow<'a, str>,
    reading: Cow<'a, str>,
    classes: u32,
    /// Whether the first sense is a particle or the like.
    small: bool,
    score: f64,
    /// Of the first sense and of the last one.
    numbers: [u32; 2],
    /// Which sense, and which tags.
    senses: Vec<[usize; 2]>,
}

// The tables of a part.
const COUNTS: usize = 0; // rows, those that are explained in Japanese, whether there are particles, and words that change
const ENTRIES: usize = 1; // the hash of what it says, score, and where it is, how long, and how many spellings it has
const OPEN: usize = 2; // the first and the last word: expression, reading, classes, small, score, numbers, how many senses
const SENSES: usize = 3; // of those: whether it is old, text
const EXPLAINS: usize = 4; // the entry of the first のだ

/// How many spellings are shown for an entry.
const SPELLINGS: usize = 8;

/// Marks the cell for んだ that no bank has, which is taken as it is.
const ADDED: u16 = 1;

fn halves(number: u64) -> [u32; 2] {
    [number as u32, (number >> 32) as u32]
}

fn whole([low, high]: [u32; 2]) -> u64 {
    low as u64 | (high as u64) << 32
}

/// Up to eight senses that say something, and old ones only when there are no others.
fn say<'a>(senses: impl Iterator<Item = (bool, &'a str)> + Clone, out: &mut String) {
    out.clear();
    let old = !senses.clone().any(|(old, text)| !old && !text.is_empty());
    for (_, text) in senses.filter(|(o, text)| !text.is_empty() && (old || !o)).take(8) {
        if !out.is_empty() {
            out.push('\t');
        }
        out.push_str(text);
    }
}

/// An entry of this part.
struct Local {
    hash: u64,
    /// From where to where it is in `texts`.
    text: [usize; 2],
    score: f64,
}

struct Reader<'a> {
    senses: Vec<Sense>,
    tags: Vec<(&'a [u8], Tags)>,
    /// What the entries of the part say so far.
    by_text: Table,
    texts: String,
    entries: Vec<Local>,
    /// How the words are written, "食べる" or "食べる/たべる", one after the other, and for each its entry and its end.
    spelled: String,
    spellings: Vec<(u32, usize)>,
    count: usize,
    tagged: bool,
    changes: bool,
    explains: Option<u32>,
    out: String,
    line: Vec<String>,
}

pub fn read(mut rows: Rows<'_>, part: &mut Part) -> Result<()> {
    let mut reader = Reader {
        senses: Vec::new(), tags: Vec::new(), by_text: Table::default(), texts: String::new(), entries: Vec::new(), spelled: String::new(), spellings: Vec::new(), count: 0, tagged: false,
        changes: false, explains: None, out: String::new(), line: Vec::new(),
    };
    let (mut fields, mut tape) = (Vec::new(), Tape::default());
    let (mut recent, mut by_tags) = (Recent::default(), Table::default());
    let mut last: Option<Word<'_>> = None;
    let mut japanese = 0;
    loop {
        // The entry is read right where it is, unless the row is left out.
        let (mut tags, mut sense) = (NONE, NONE);
        let more = rows.next_with(&mut fields, |fields, text, at| {
            if fields.len() != 5 {
                return end_of(text, at);
            }
            tags = reader.tags(fields[2], &mut by_tags);
            if reader.tags[tags].1.forms {
                return end_of(text, at);
            }
            if let Some((end, known)) = recent.find(text, at) {
                sense = known;
                return Some(end);
            }
            let end = tape.fill(text, at);
            sense = reader.senses.len();
            reader.senses.push(end.map(|_| Sense::of(tape.value(text))).unwrap_or_default());
            let end = end.or_else(|| end_of(text, at))?;
            recent.keep(&text[at..end], sense);
            Some(end)
        })?;
        if !more {
            break;
        }
        let field = |i: usize| fields.get(i).copied().unwrap_or_default();
        let expression = text(field(0));
        if tags == NONE {
            tags = reader.tags(field(2), &mut by_tags);
        }
        if expression.is_empty() || reader.tags[tags].1.forms {
            continue;
        }
        if sense == NONE {
            sense = reader.senses.len();
            reader.senses.push(tape.read(field(5)).map(Sense::of).unwrap_or_default());
        }
        japanese += reader.senses[sense].japanese as u32;
        let Tags { number, small, .. } = reader.tags[tags].1;
        let reading = Some(text(field(1))).filter(|r| !r.is_empty()).unwrap_or_else(|| expression.clone());
        let score = json::anything(field(4)).parse::<f64>().ok().filter(|s| s.is_finite()).unwrap_or(0.0);
        let more = last.as_mut().filter(|w| number > w.numbers[1] && w.expression == expression && w.reading == reading);
        let word = match more {
            Some(word) => word,
            None => {
                let new = Word { expression, reading, classes: 0, small, score, numbers: [number, 0], senses: Vec::new() };
                if let Some(word) = last.replace(new) {
                    reader.keep(word, false, part);
                }
                last.as_mut().expect("it was just put there")
            }
        };
        word.score = word.score.max(score);
        word.numbers[1] = number.max(1);
        word.senses.push([sense, tags]);
        for rule in text(field(3)).split(' ') {
            word.classes |= CLASSES.iter().find(|(name, _)| *name == rule).map_or(0, |(_, class)| *class);
        }
    }
    if let Some(word) = last {
        reader.keep(word, true, part);
    }
    part.row(COUNTS, &[reader.spellings.len() as u32, japanese, reader.tagged as u32, reader.changes as u32]);
    reader.finish(part);
    Ok(())
}

const NONE: usize = usize::MAX;

impl<'a> Reader<'a> {
    /// Which tags these are.
    fn tags(&mut self, field: &'a [u8], by_tags: &mut Table) -> usize {
        let hash = mix(field);
        if let Some(known) = by_tags.find(hash, |i| self.tags[i as usize].0 == field) {
            return known as usize;
        }
        by_tags.add(hash, self.tags.len() as u32);
        self.tags.push((field, Tags::of(&text(field))));
        self.tags.len() - 1
    }

    fn keep(&mut self, word: Word<'_>, last: bool, part: &mut Part) {
        self.count += 1;
        self.line.resize_with(word.senses.len().max(self.line.len()), String::new);
        for (line, [sense, tags]) in self.line.iter_mut().zip(&word.senses) {
            line.clear();
            let sense = &self.senses[*sense];
            if sense.kinds && !sense.text.is_empty() {
                line.push_str(&self.tags[*tags].1.kinds);
                line.push('|');
            }
            line.push_str(&sense.text);
        }
        let senses = word.senses.iter().map(|[_, tags]| self.tags[*tags].1.old).zip(self.line.iter().map(String::as_str));
        let score = halves(word.score.to_bits());
        if last || self.count == 1 {
            let ([a, b], [c, d]) = (part.text(word.expression.as_bytes()), part.text(word.reading.as_bytes()));
            part.row(OPEN, &[a, b, c, d, word.classes, word.small as u32, score[0], score[1], word.numbers[0], word.numbers[1], word.senses.len() as u32]);
            for (old, text) in senses {
                let [at, length] = part.text(text.as_bytes());
                part.row(SENSES, &[old as u32, at, length]);
            }
            return;
        }
        self.tagged |= word.small;
        if odd(&word.expression) || odd(&word.reading) {
            return;
        }
        say(senses, &mut self.out);
        if self.out.is_empty() {
            return;
        }
        let hash = hash(self.out.as_bytes());
        let entry = self.by_text.find(hash, |i| self.entries[i as usize].hash == hash).unwrap_or_else(|| {
            let from = self.texts.len();
            self.texts.push_str(&self.out);
            self.by_text.add(hash, self.entries.len() as u32);
            self.entries.push(Local { hash, text: [from, self.texts.len()], score: f64::NEG_INFINITY });
            self.entries.len() as u32 - 1
        });
        let own = &mut self.entries[entry as usize];
        own.score = own.score.max(word.score);
        if word.expression == "のだ" {
            self.explains.get_or_insert(entry);
        }
        self.changes |= word.classes & CHANGES != 0;
        spell(&mut self.spelled, &word.expression, &word.reading);
        self.spellings.push((entry, self.spelled.len()));
        cells(part, &word.expression, &word.reading, word.classes | if word.small { SMALL } else { 0 }, word.score, entry, &[]);
    }

    /// All rows are there, so all entries are too.
    fn finish(self, part: &mut Part) {
        // The first spellings of each entry, which are anywhere among the others.
        let mut places = vec![[0; 2]; self.entries.len() * SPELLINGS];
        let mut counts = vec![0; self.entries.len()];
        let mut from = 0;
        for (entry, to) in self.spellings {
            let (entry, own) = (entry as usize, core::mem::replace(&mut from, to));
            if counts[entry] < SPELLINGS {
                places[entry * SPELLINGS + counts[entry]] = [own, to];
                counts[entry] += 1;
            }
        }
        for ((entry, places), count) in self.entries.iter().zip(places.chunks(SPELLINGS)).zip(counts) {
            let [low, high] = halves(entry.hash);
            let score = halves(entry.score.to_bits());
            let [at, length] = record(&mut part.said, places[..count].iter().map(|[from, to]| &self.spelled[*from..*to]), &self.texts[entry.text[0]..entry.text[1]]);
            part.row(ENTRIES, &[low, high, score[0], score[1], at, length, count as u32]);
        }
        if let Some(entry) = self.explains {
            part.row(EXPLAINS, &[entry]);
        }
    }
}

fn spell(out: &mut String, expression: &str, reading: &str) {
    out.push_str(expression);
    if reading != expression {
        out.push('/');
        out.push_str(reading);
    }
}

/// What is said about an entry: how long each spelling is, and then the line for it. Returns where that is, and how long.
fn record<'a>(out: &mut Vec<u8>, spellings: impl Iterator<Item = &'a str> + Clone, text: &str) -> [u32; 2] {
    let at = out.len();
    spellings.clone().for_each(|spelling| out.extend_from_slice(&(spelling.len() as u32).to_le_bytes()));
    for (i, spelling) in spellings.enumerate() {
        if i > 0 {
            out.push(b',');
        }
        out.extend_from_slice(spelling.as_bytes());
    }
    out.push(b'\t');
    out.extend_from_slice(text.as_bytes());
    [at as u32, (out.len() - at) as u32]
}

/// Everything by which a word is found: how it is written, how it is read, and that in hiragana. A cell is
/// word|reading|ENTRY|classes|grade, and what is the same as the key is left out.
fn cells(part: &mut Part, expression: &str, reading: &str, classes: u32, score: f64, entry: u32, first: &[u8]) {
    let mut after = Vec::with_capacity(8);
    after.push(b'|');
    if classes != 0 {
        push_number(&mut after, classes as u64);
    }
    let grade = if score > 1_000_000.0 { b'3' } else if score > 0.0 { b'2' } else if score > -5000.0 { b'1' } else { b'0' };
    after.extend_from_slice(&[b'|', grade]);
    let other = if reading == expression { "" } else { reading };
    part.cell(expression.as_bytes(), &[first, b"|", other.as_bytes(), b"|"], &[&after], entry, 0);
    if reading != expression {
        part.cell(reading.as_bytes(), &[first, expression.as_bytes(), b"||"], &[&after], entry, 0);
        if let Cow::Owned(simple) = hiragana(reading)
            && simple != expression
        {
            part.cell(simple.as_bytes(), &[first, expression.as_bytes(), b"|", reading.as_bytes(), b"|"], &[&after], entry, 0);
        }
    }
}

// ---- All parts together ----

/// The last word of the parts so far.
struct Open {
    expression: String,
    reading: String,
    classes: u32,
    small: bool,
    score: f64,
    number: u32,
    senses: Vec<(bool, String)>,
}

/// An entry of the whole dictionary.
struct Entry {
    hash: u64,
    /// How usual it is.
    score: f64,
    /// The first and the last of its `Place`s.
    places: [u32; 2],
}

/// An entry in one part. The same one can be in others.
struct Place {
    entry: u32,
    /// The next one of the same entry, or NOTHING.
    next: u32,
    /// In which part it is said, and where.
    part: u32,
    at: u32,
    length: u32,
    spellings: u32,
}

const NOTHING: u32 = u32::MAX;

/// A word that ended at the end of a bank, so it is in no part.
struct Between {
    turn: u32,
    expression: String,
    reading: String,
    classes: u32,
    score: f64,
    place: u32,
}

#[derive(Default)]
pub struct Words {
    by_text: Table,
    entries: Vec<Entry>,
    places: Vec<Place>,
    /// Where the places of each part begin, and what its entries say. The last one is for what is in no part.
    bases: Vec<u32>,
    said: Vec<Vec<u8>>,
    own: Vec<u8>,
    between: Vec<Between>,
    open: Option<Open>,
    rows: usize,
    japanese: u32,
    tagged: bool,
    changes: bool,
    explains: Option<u32>,
    /// The entries, the usual ones first, and for each place the number that its entry has there.
    ranked: Vec<u32>,
    numbers: Vec<u32>,
}

impl Words {
    fn place(&mut self, hash: u64, score: f64, part: u32, [at, length]: [u32; 2], spellings: u32) -> u32 {
        let place = self.places.len() as u32;
        // Among half a million texts two have the same hash once in a hundred million dictionaries.
        let entry = self.by_text.find(hash, |i| self.entries[i as usize].hash == hash).unwrap_or_else(|| {
            self.by_text.add(hash, self.entries.len() as u32);
            self.entries.push(Entry { hash, score, places: [NOTHING; 2] });
            self.entries.len() as u32 - 1
        });
        let own = &mut self.entries[entry as usize];
        own.score = own.score.max(score);
        match core::mem::replace(&mut own.places[1], place) {
            NOTHING => own.places[0] = place,
            last => self.places[last as usize].next = place,
        }
        self.places.push(Place { entry, next: NOTHING, part, at, length, spellings });
        place
    }

    /// The word that was open has no more senses. The next part comes after it.
    fn close(&mut self) {
        let Some(word) = self.open.take() else { return };
        self.tagged |= word.small;
        if odd(&word.expression) || odd(&word.reading) {
            return;
        }
        let mut out = String::new();
        say(word.senses.iter().map(|(old, text)| (*old, text.as_str())), &mut out);
        if out.is_empty() {
            return;
        }
        let mut spelled = String::new();
        spell(&mut spelled, &word.expression, &word.reading);
        let own = record(&mut self.own, [spelled.as_str()].into_iter(), &out);
        let place = self.place(hash(out.as_bytes()), word.score, NOTHING, own, 1);
        if word.expression == "のだ" {
            self.explains.get_or_insert(self.places[place as usize].entry);
        }
        self.rows += 1;
        self.changes |= word.classes & CHANGES != 0;
        let classes = word.classes | if word.small { SMALL } else { 0 };
        self.between.push(Between { turn: self.said.len() as u32 * 2, expression: word.expression, reading: word.reading, classes, score: word.score, place });
    }

    /// のだ and んだ are the same, and a dictionary that does not say what words are does not say which ones are particles.
    /// Returns another place of an entry and what comes after it, when a cell needs that.
    fn grammar(&self, key: &[u8], cell: &Cell<'_>, place: usize) -> Option<(usize, Vec<u8>)> {
        let split = memchr::memchr(b'|', cell.before)?;
        let or_key = |text| if text == b"" { key } else { text };
        let (word, reading) = (or_key(&cell.before[..split]), or_key(&cell.before[split + 1..cell.before.len() - 1]));
        if !self.tagged {
            return (reading.len() <= 6 && PARTICLES.iter().any(|p| p.as_bytes() == reading)).then(|| (place, small(cell.after)));
        }
        let explains = self.explains.filter(|_| word.len() <= 9 && ENDINGS.iter().any(|e| e.as_bytes() == word))?;
        if word == "んだ".as_bytes() {
            let grade = if cell.mark == ADDED { "3" } else { "1" };
            return Some((self.entries[explains as usize].places[0] as usize, format!("|{SMALL}|{grade}").into()));
        }
        (self.places[place].entry == explains).then(|| (place, small(cell.after)))
    }
}

/// |classes|grade with one class more.
fn small(after: &[u8]) -> Vec<u8> {
    let after = core::str::from_utf8(after).unwrap_or_default();
    let (classes, grade) = after.trim_start_matches('|').split_once('|').unwrap_or(("", after.trim_start_matches('|')));
    format!("|{}|{grade}", classes.parse().unwrap_or(0) | SMALL).into()
}

impl Merge for Words {
    fn take(&mut self, tables: &Tables<'_>, said: Vec<u8>) -> Result<()> {
        let string = |at, length| String::from_utf8_lossy(tables.text(at, length)).into_owned();
        let part = self.said.len() as u32;
        for [rows, japanese, tagged, changes] in tables.rows(COUNTS) {
            self.rows += rows as usize;
            self.japanese += japanese;
            self.tagged |= tagged != 0;
            self.changes |= changes != 0;
        }
        let mut base = None;
        let mut senses = tables.rows(SENSES).map(|[old, at, length]| (old != 0, string(at, length)));
        for (i, [a, b, c, d, classes, small, low, high, first, last, count]) in tables.rows(OPEN).enumerate() {
            let senses: Vec<_> = senses.by_ref().take(count as usize).collect();
            let word = Open { expression: string(a, b), reading: string(c, d), classes, small: small != 0, score: f64::from_bits(whole([low, high])), number: last, senses };
            if i == 1 {
                self.close();
                base = Some(self.places.len() as u32);
                for [low, high, a, b, at, length, spellings] in tables.rows(ENTRIES) {
                    self.place(whole([low, high]), f64::from_bits(whole([a, b])), part, [at, length], spellings);
                }
                if let (None, Some([explains])) = (self.explains, tables.rows(EXPLAINS).next()) {
                    self.explains = Some(self.places[(self.places.len() - tables.rows::<7>(ENTRIES).len()) + explains as usize].entry);
                }
            }
            match &mut self.open {
                Some(open) if first > open.number && open.expression == word.expression && open.reading == word.reading => {
                    open.classes |= word.classes;
                    open.score = open.score.max(word.score);
                    open.number = word.number;
                    open.senses.extend(word.senses);
                }
                _ => {
                    self.close();
                    self.open = Some(word);
                }
            }
        }
        // Only a part with two words can have entries between them.
        self.bases.push(base.unwrap_or(self.places.len() as u32));
        self.said.push(said);
        Ok(())
    }

    fn finish(&mut self, _: Job, more: &mut Part) -> Result<()> {
        self.close();
        if self.rows == 0 {
            bail!("it has no entries that fit on a TV");
        }
        self.by_text = Table::default();
        let (ranked, number) = ranked(self.entries.iter().map(|entry| entry.score));
        self.numbers = self.places.iter().map(|place| number[place.entry as usize]).collect();
        self.ranked = ranked;
        self.bases.push(0);
        for word in &self.between {
            cells(more, &word.expression, &word.reading, word.classes, word.score, word.place, &word.turn.to_le_bytes());
        }
        if let Some(explains) = self.explains.filter(|_| self.tagged) {
            let last = self.said.len() as u32 * 2 + 1;
            more.cell("んだ".as_bytes(), &[&last.to_le_bytes(), b"||"], &[], self.entries[explains as usize].places[0], ADDED);
            self.rows += 1;
        }
        Ok(())
    }

    fn line(&self, _: usize, order: &Order, cells: &[Head], out: &mut Vec<u8>) -> usize {
        for (i, head) in cells.iter().enumerate() {
            let (cell, part) = order.cell(head);
            let place = (self.bases[part] + cell.entry) as usize;
            if i > 0 {
                out.push(b'\t');
            }
            out.extend_from_slice(cell.before);
            let other = self.grammar(order.key(head), &cell, place);
            let (place, after) = other.as_ref().map_or((place, cell.after), |(place, after)| (*place, after));
            push_number(out, self.numbers[place] as u64);
            out.extend_from_slice(after);
        }
        1
    }

    fn entries(&self) -> usize {
        self.entries.len()
    }

    /// What it says is there already. Only when it is in several parts, their spellings have to be put together.
    fn describe(&self, rank: usize, out: &mut Vec<u8>) {
        let record = |place: &Place| {
            let said = if place.part == NOTHING { &self.own } else { &self.said[place.part as usize] };
            let (sizes, line) = said[place.at as usize..][..place.length as usize].split_at(place.spellings as usize * 4);
            let sizes = sizes.as_chunks().0.iter().map(|size| u32::from_le_bytes(*size) as usize);
            // From where on it says something.
            let end = sizes.clone().sum::<usize>() + place.spellings as usize - 1;
            (sizes, line, end)
        };
        let first = &self.places[self.entries[self.ranked[rank] as usize].places[0] as usize];
        let (_, line, end) = record(first);
        if first.next == NOTHING {
            return out.extend_from_slice(line);
        }
        let mut left = SPELLINGS;
        for place in core::iter::successors(Some(first), |place| self.places.get(place.next as usize)) {
            let (sizes, line, _) = record(place);
            let mut at = 0;
            for size in sizes.take(left) {
                if left < SPELLINGS {
                    out.push(b',');
                }
                out.extend_from_slice(&line[at..at + size]);
                at += size + 1;
                left -= 1;
            }
        }
        out.extend_from_slice(&line[end..]);
    }

    fn about(&self, _: usize) -> String {
        let language = if self.japanese as f64 > self.rows as f64 * 0.4 { "ja" } else { "en" };
        about("words", self.entries.len(), &format!(r#","language":"{language}","tagged":{},"rules":{}"#, self.tagged, self.changes))
    }
}
