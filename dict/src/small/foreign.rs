//! Words of any other language than Japanese. Each entry is one kind of word: "walk" the verb and "walk" the noun. Forms
//! of a word are entries that only point to it.

use super::entry::{like, meanings};
use super::merge::{Job, Merge, about, quoted, ranked};
use super::part::{Head, LATER, Order, Part, Tables};
use super::text::{odd, push_number};
use super::words::{CHANGES, SMALL};
use crate::json::{Rows, Tape, Value, text};
use crate::table::{Table, mix};
use alloc::borrow::{Cow, ToOwned};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use anyhow::{Result, bail};
use memchr::memmem;

const LATIN: [(&str, u32); 4] = [("v", 1), ("n", 2), ("adj", 4), ("adv", 8)];
const TYPES: [(&str, &str); 22] = [
    ("v", "verb"), ("n", "noun"), ("adj", "adjective"), ("adv", "adverb"), ("name", "name"), ("pron", "pronoun"), ("prep", "preposition"), ("prep-phrase", "phrase"), ("conj", "conjunction"),
    ("intj", "exclamation"), ("num", "number"), ("phrase", "phrase"), ("prov", "proverb"), ("artic", "article"), ("det", "determiner"), ("ptcl", "particle"), ("postp", "postposition"),
    ("contr", "short form"), ("pref", "prefix"), ("suf", "suffix"), ("char", "letter"), ("symb", "symbol"),
];
/// What the remote passes over. Every line is full of them.
const TINY: [&str; 10] = ["artic", "det", "pron", "prep", "postp", "conj", "contr", "ptcl", "symb", "punct"];
const TINY_CHINESE: &str = "的了吗嗎呢吧啊着著过過地得么麼嘛呀哦啦个個们們和与與在是";
const GENDERS: [(&str, &str); 4] = [("masc", "masculine"), ("fem", "feminine"), ("neut", "neuter"), ("pl-only", "plural")];
const REMARKS: [(&str, &str); 13] = [
    ("inf", "casual"), ("col", "casual"), ("sl", "slang"), ("net", "net slang"), ("vulg", "vulgar"), ("derog", "insulting"), ("offens", "insulting"), ("formal", "formal"), ("ltrry", "literary"),
    ("poet", "poetic"), ("humor", "joking"), ("euph", "euphemism"), ("child", "child's word"),
];
const GONE: [&str; 5] = ["obs", "arch", "dated", "hist", "rare"];
const TONES: &str = "āáǎàēéěèīíǐìōóǒòūúǔùǖǘǚǜ";
const SIMPLIFIED: &str = "Simplified-Chinese";

fn find(list: &[(&str, &'static str)], tag: &str) -> Option<&'static str> {
    list.iter().find(|(name, _)| *name == tag).map(|(_, said)| *said)
}

/// "gerund of dar combined with lo", and in simple English "The plural form of walk; more than one walk." An entry with
/// nothing else only names its word. Returns the word, and what the form is.
fn named(meaning: &str) -> Option<(&str, Cow<'_, str>)> {
    combined(meaning).or_else(|| simply(meaning))
}

fn combined(meaning: &str) -> Option<(&str, Cow<'_, str>)> {
    memmem::rfind_iter(meaning.as_bytes(), " of ").find_map(|at| {
        let (word, rest) = meaning[at + 4..].split_once(' ')?;
        let rest = rest.strip_prefix("combined with ")?;
        (at > 0 && !word.is_empty() && !rest.is_empty()).then(|| (word, format!("{} + {rest}", &meaning[..at]).into()))
    })
}

fn simply(meaning: &str) -> Option<(&str, Cow<'_, str>)> {
    let form = meaning.strip_prefix("The ")?;
    let begins = ["simple ", "past", "present", "third-person", "plural"].iter().find(|b| form.starts_with(**b))?.len();
    let end = begins + form[begins..].bytes().take_while(|c| matches!(c, b'a'..=b'z' | b' ' | b'-')).count();
    (begins..=end).rev().find_map(|at| {
        let rest = form.get(at..)?.strip_prefix(" of ")?;
        let word = &rest[..rest.find([' ', '.', ';', ',']).unwrap_or(rest.len())];
        (!word.is_empty()).then(|| (word, form[..at].into()))
    })
}

/// What a form is, without what nobody needs, and "singular/singular" only once.
fn said_how(how: &str) -> String {
    let cut = if how.starts_with("redirected from ") { Some(0) } else { how.find(" only used in ") };
    let how = cut.map_or(how, |at| &how[..at]);
    let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    let mut out = String::new();
    let (mut done, mut from) = (0, 0);
    while let Some(slash) = how[from..].find('/').map(|at| from + at) {
        let before = how[done..slash].trim_end_matches(|c: char| c.is_ascii_lowercase());
        let own = &how[done + before.len()..slash];
        from = slash + 1;
        if !own.is_empty() && !word(before.chars().next_back()) && how[from..].strip_prefix(own).is_some_and(|rest| !word(rest.chars().next())) {
            out.push_str(&how[done..slash]);
            from += own.len();
            done = from;
        }
    }
    out.push_str(&how[done..]);
    out
}

/// The first text of a value, or of the list that it is.
fn first_text(how: Option<Value<'_>>) -> String {
    how.and_then(|how| if how.is_list() { how.items().next() } else { Some(how) }).and_then(Value::text).map(Cow::into_owned).unwrap_or_default()
}

// The tables of a part.
const HOWS: usize = 0; // what a form is, as a text
const ENTRIES: usize = 1; // size, and where it is said and how long that is
const COUNTS: usize = 2; // forms, and whether a word changes its form
const WORDS: usize = 3; // for Chinese every entry again, which is found by its word: expression, and both texts of its cell

/// How a form and its word are different: =NUMBER+REST
fn pointer(form: &str, word: &str) -> String {
    let (mut same, mut at) = (0, 0);
    for (a, b) in form.chars().zip(word.chars()) {
        if a != b {
            break;
        }
        same += a.len_utf16();
        at += a.len_utf8();
    }
    format!("={same}+{}", &word[at..])
}

/// A cell is what a form points to, and its number is for `how`. Or it is an entry, |reading|ENTRY|classes|grade, and
/// comes after those.
pub fn read(mut rows: Rows<'_>, chinese: bool, part: &mut Part) -> Result<()> {
    let (mut fields, mut tape) = (Vec::new(), Tape::default());
    let mut hows: Vec<String> = Vec::new();
    let mut by_how = Table::default();
    let (mut entries, mut forms, mut changes) = (0, 0, false);
    while rows.next(&mut fields)? {
        let field = |i: usize| fields.get(i).copied().unwrap_or_default();
        let (expression, reading) = (text(field(0)), text(field(1)));
        if expression.is_empty() || odd(&expression) || odd(&reading) {
            continue;
        }
        let Some(glossary) = tape.read(field(5)) else { continue };
        let like = like(glossary);
        if like.is_empty() {
            continue;
        }
        let mut texts = if like.iter().all(|g| g.is_list()) { Vec::new() } else { meanings(&like) };
        let count = texts.len();
        texts.truncate(8);
        let points: Option<Vec<(Cow<'_, str>, String)>> = if texts.is_empty() {
            // Yomitan's own way: [word, [how]]
            Some(like.iter().filter(|g| g.is_list()).filter_map(|g| {
                let mut items = g.items();
                Some((items.next()?.text()?, first_text(items.next())))
            }).collect())
        } else {
            texts.iter().map(|text| named(text).map(|(word, how)| (word.to_owned().into(), how.into_owned()))).collect()
        };
        if let Some(points) = points {
            // "mangé" can be other things, but it is hardly ever said for them.
            let mut seen: Vec<&str> = Vec::new();
            for participle in [true, false] {
                for (word, how) in points.iter().filter(|(_, how)| how.contains("participle") == participle) {
                    if odd(word) || *word == expression || seen.contains(&word.as_ref()) {
                        continue;
                    }
                    seen.push(word);
                    let how = said_how(how);
                    let hash = mix(how.as_bytes());
                    let how = by_how.find(hash, |i| hows[i as usize] == how).unwrap_or_else(|| {
                        by_how.add(hash, hows.len() as u32);
                        let [at, length] = part.text(how.as_bytes());
                        part.row(HOWS, &[at, length]);
                        hows.push(how);
                        hows.len() as u32 - 1
                    });
                    let to = if chinese { Cow::from(word.as_ref()) } else { pointer(&expression, word).into() };
                    part.cell(expression.as_bytes(), &[to.as_bytes()], &[], how, 0);
                    forms += 1;
                }
            }
            continue;
        }
        let (tags, rules) = (text(field(2)), text(field(3)));
        let tags: Vec<_> = tags.split(' ').filter(|t| !t.is_empty()).collect();
        let types = || tags.iter().copied().filter(|t| find(&TYPES, t).is_some()).chain(rules.split(' '));
        let old = tags.iter().any(|t| GONE.contains(t));
        let mut first = types().find_map(|t| find(&TYPES, t)).unwrap_or_default().to_string();
        if first == "noun" {
            let genders: Vec<_> = GENDERS.iter().filter(|(tag, _)| tags.contains(tag)).map(|(_, said)| *said).collect();
            if !genders.is_empty() {
                first = format!("noun, {}", genders.join("/"));
            }
        }
        let mut notes: Vec<&str> = Vec::new();
        for note in old.then_some("old").into_iter().chain(tags.iter().filter_map(|t| find(&REMARKS, t))) {
            if notes.len() < 2 && !notes.contains(&note) {
                notes.push(note);
            }
        }
        let mut said = format!("{first}|{}|", notes.join(", "));
        for (i, text) in texts.iter().enumerate() {
            said.push_str(if i > 0 { "\t||" } else { "" });
            said.push_str(text);
        }
        let mut classes = types().filter_map(|t| LATIN.iter().find(|(name, _)| *name == t)).fold(0, |all, (_, class)| all | class);
        let mut character = expression.chars();
        let single = character.next().filter(|_| character.next().is_none());
        if types().any(|t| TINY.contains(&t)) || (chinese && single.is_some_and(|c| TINY_CHINESE.contains(c))) {
            classes |= SMALL;
        }
        // What a dictionary has much to say about is a usual word. All in quarters, as an old one counts for so much.
        let size = if chinese {
            // In Chinese a syllable without a tone is the usual particle: 了 is le before it is liǎo.
            count * 100 * if single.is_none_or(|c| c.len_utf16() > 1) || reading.contains(|c| TONES.contains(c)) { 4 } else { 16 }
        } else {
            (glossary.written() + if glossary.is_list() { 0 } else { 2 }) * if old { 1 } else { 4 }
        };
        let at = part.said.len() as u32;
        for text in [&*expression, "\t", &said] {
            part.said.extend_from_slice(text.as_bytes());
        }
        part.row(ENTRIES, &[size as u32, at, part.said.len() as u32 - at]);
        changes |= classes & CHANGES != 0;
        let before = format!("|{}|", if reading == expression { "" } else { &*reading });
        let mut after = Vec::from(*b"|");
        if classes != 0 {
            push_number(&mut after, classes as u64);
        }
        after.push(b'|');
        push_number(&mut after, ((size as u32 as u64 + 100) / 200).max(1));
        part.cell(expression.as_bytes(), &[before.as_bytes()], &[&after], entries, LATER);
        entries += 1;
        if chinese {
            let ([a, b], [c, d], [e, f]) = (part.text(expression.as_bytes()), part.text(before.as_bytes()), part.text(&after));
            part.row(WORDS, &[a, b, c, d, e, f]);
        }
    }
    part.row(COUNTS, &[forms, changes as u32]);
    Ok(())
}

// ---- All parts together ----

/// An entry of a Chinese dictionary, with its cell.
struct Word {
    expression: Vec<u8>,
    before: Vec<u8>,
    after: Vec<u8>,
    /// The next one of the same word, or NOTHING.
    next: u32,
}

const NOTHING: u32 = u32::MAX;

#[derive(Default)]
pub struct Foreign {
    chinese: bool,
    /// What forms are, and for each of those in a part which one it is.
    hows: Vec<Vec<u8>>,
    by_how: Table,
    how: Vec<u32>,
    /// Where those and the entries of each part begin.
    bases: Vec<[u32; 2]>,
    /// How much is said about each entry, in which part, where and how long.
    sizes: Vec<u32>,
    places: Vec<[u32; 3]>,
    said: Vec<Vec<u8>>,
    forms: usize,
    rules: bool,
    /// The entries, the usual ones first, and the place of each there.
    ranked: Vec<u32>,
    number: Vec<u32>,
    /// For Chinese: which entry is the first one of a word.
    by_word: Table,
    words: Vec<Word>,
}

impl Merge for Foreign {
    fn take(&mut self, tables: &Tables<'_>, said: Vec<u8>) -> Result<()> {
        let part = self.said.len() as u32;
        self.bases.push([self.how.len() as u32, self.sizes.len() as u32]);
        for [at, length] in tables.rows(HOWS) {
            let how = tables.text(at, length);
            let hash = mix(how);
            let known = self.by_how.find(hash, |i| self.hows[i as usize] == how).unwrap_or_else(|| {
                self.by_how.add(hash, self.hows.len() as u32);
                self.hows.push(how.to_vec());
                self.hows.len() as u32 - 1
            });
            self.how.push(known);
        }
        for [size, at, length] in tables.rows(ENTRIES) {
            self.sizes.push(size);
            self.places.push([part, at, length]);
        }
        for [forms, rules] in tables.rows(COUNTS) {
            self.forms += forms as usize;
            self.rules |= rules != 0;
        }
        for [a, b, c, d, e, f] in tables.rows(WORDS) {
            let word = Word { expression: tables.text(a, b).to_vec(), before: tables.text(c, d).to_vec(), after: tables.text(e, f).to_vec(), next: NOTHING };
            let own = self.words.len() as u32;
            match self.of(&word.expression).last() {
                Some(last) => self.words[last].next = own,
                None => self.by_word.add(mix(&word.expression), own),
            }
            self.words.push(word);
        }
        self.said.push(said);
        Ok(())
    }

    fn finish(&mut self, _: Job, _: &mut Part) -> Result<()> {
        if self.sizes.is_empty() {
            bail!("it has no entries that fit on a TV");
        }
        (self.ranked, self.number) = ranked(self.sizes.iter().map(|size| *size as f64));
        Ok(())
    }

    fn line(&self, _: usize, order: &Order, cells: &[Head], out: &mut Vec<u8>) -> usize {
        let from = out.len();
        let separate = |out: &mut Vec<u8>| {
            if out.len() > from {
                out.push(b'\t');
            }
        };
        let number = |entry: u32| self.number[entry as usize] as u64;
        let mut points = Vec::new();
        for (cell, part) in cells.iter().map(|head| order.cell(head)) {
            let [hows, entries] = self.bases[part];
            if cell.mark & LATER != 0 {
                separate(out);
                out.extend_from_slice(cell.before);
                push_number(out, number(entries + cell.entry));
                out.extend_from_slice(cell.after);
            } else {
                let how = self.how[(hows + cell.entry) as usize];
                if self.chinese {
                    points.push((cell.before, self.hows[how as usize] == SIMPLIFIED.as_bytes()));
                    continue;
                }
                separate(out);
                out.extend_from_slice(cell.before);
                if how > 0 {
                    out.push(b'|');
                    push_number(out, how as u64);
                }
            }
        }
        if out.len() == from {
            // Simplified and traditional characters are two ways to write a word, and not a form of it.
            let mut entries: Vec<usize> = Vec::new();
            let best = points.iter().any(|(_, simple)| *simple);
            for (word, _) in points.iter().filter(|(_, simple)| !best || *simple) {
                for entry in self.of(word) {
                    if entries.len() < 6 && !entries.contains(&entry) {
                        entries.push(entry);
                    }
                }
            }
            for entry in entries {
                separate(out);
                out.extend_from_slice(&self.words[entry].before);
                push_number(out, number(entry as u32));
                out.extend_from_slice(&self.words[entry].after);
            }
        }
        (out.len() > from) as usize
    }

    fn entries(&self) -> usize {
        self.sizes.len()
    }

    fn describe(&self, rank: usize, out: &mut Vec<u8>) {
        let [part, at, length] = self.places[self.ranked[rank] as usize].map(|n| n as usize);
        out.extend_from_slice(&self.said[part][at..at + length]);
    }

    fn about(&self, _: usize) -> String {
        let hows: Vec<_> = self.hows.iter().map(|how| quoted(how)).collect();
        about("words", self.sizes.len(), &format!(r#","forms":{},"language":"","tagged":false,"rules":{},"hows":[{}]"#, self.forms, self.rules, hows.join(",")))
    }
}

impl Foreign {
    pub fn new(chinese: bool) -> Self {
        Self { chinese, ..Self::default() }
    }

    /// The entries of a Chinese word.
    fn of(&self, word: &[u8]) -> impl Iterator<Item = usize> {
        let first = self.by_word.find(mix(word), |i| self.words[i as usize].expression == word);
        core::iter::successors(first, |i| Some(self.words[*i as usize].next).filter(|i| *i != NOTHING)).map(|i| i as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_points_to_a_word() {
        let both = |text| named(text).map(|(word, how)| (word, how.into_owned()));
        assert_eq!(both("gerund of dar combined with lo"), Some(("dar", "gerund + lo".into())));
        assert_eq!(both("form of one of dar combined with me and lo"), Some(("dar", "form of one + me and lo".into())));
        assert_eq!(both("The plural form of walk; more than one walk."), Some(("walk", "plural form".into())));
        assert_eq!(both("The past tense and past participle of go."), Some(("go", "past tense and past participle".into())));
        assert_eq!(both("The end of a road"), None);
        assert_eq!(both("a kind of dog"), None);
    }

    #[test]
    fn how_it_is_said() {
        assert_eq!(said_how("singular/singular past"), "singular past");
        assert_eq!(said_how("first/third-person"), "first/third-person");
        assert_eq!(said_how("first/firsts/firsts x"), "first/firsts x");
        assert_eq!(said_how("a-b/b, c/c/c"), "a-b, c/c");
        assert_eq!(said_how("dative only used in the north"), "dative");
        assert_eq!(said_how("redirected from Haus"), "");
    }
}
