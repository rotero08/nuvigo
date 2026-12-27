//! Makes the small dictionaries for TVs and phones from Yomitan archives. It runs wherever the file is: in the browser of a
//! phone or a computer that sends it to the TV, on the TV for the free ones that it downloads, and in the checks.
//!
//! A popup on a TV has to be read from the sofa without scrolling, so a dictionary is shortened to its explanations,
//! without examples and remarks. What comes out are files, each made of blocks of sorted lines that are packed with
//! deflate. The index says where a block is, so the TV reads one or two small blocks for a word:
//!
//!   k   by how a word is written or read:  key TAB word|reading|entry|classes|grade TAB ...
//!   d   the entries, the usual ones first:  spellings TAB kind|note|meaning TAB ...
//!   n   names:         spelling TAB readings|kind TAB ...
//!   f   frequency:     spelling TAB reading|number|number for kana TAB ...   and c, the same for common words only
//!   p   accents:       spelling TAB reading|positions TAB ...
//!   known   a Bloom filter: it says without reading a block that a word does not exist
//!
//! The index says which language the words are of (`of`). Those of other languages than Japanese have more in k: the
//! class of a word is one of LATIN, its grade says how much the dictionary has about it, which is much for usual words,
//! and a form that only points to its word is =NUMBER+REST|how. Such a word begins with so many letters of the form and
//! ends with the rest, and `how` is a place in the list `hows` of the index: "ging" has =1+ehen|5.
//!
//! The work is made for several workers. Each takes the next bank of the archive and makes a part of it, which has its
//! lines written and sorted already. Two put the parts together, one the lines and one what the entries say, and what
//! comes out is packed by all of them again. convert.js gives out the work.

mod entry;
mod foreign;
mod lists;
mod merge;
mod part;
#[cfg(test)]
mod tests;
mod text;
mod words;

pub use merge::{Blocks, Job, Merger};

use crate::deflate::Packer;
use crate::json::{Rows, Tape, text as text_of};
use alloc::string::String;
use alloc::vec::Vec;
use anyhow::{Result, bail};
use part::Part;
pub use part::Pieces;

/// What a dictionary has.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Japanese words.
    Words,
    /// Words of another language.
    Foreign { chinese: bool },
    Names,
    /// How often words are used. Some count, and others give ranks, where the first one is the best.
    Frequency { highest: bool },
    Pitch,
}

impl Kind {
    pub const ALL: [Self; 7] = [Self::Words, Self::Foreign { chinese: false }, Self::Foreign { chinese: true }, Self::Names, Self::Frequency { highest: false }, Self::Frequency { highest: true }, Self::Pitch];

    /// What a bank becomes. The parts are put together by a `Merger`, or by two.
    pub fn part(self, bank: &[u8]) -> Result<Pieces> {
        let rows = Rows::new(bank)?;
        let mut part = Part::default();
        match self {
            Self::Words => words::read(rows, &mut part)?,
            Self::Foreign { chinese } => foreign::read(rows, chinese, &mut part)?,
            Self::Names => lists::names(rows, &mut part)?,
            Self::Frequency { .. } => lists::frequency(rows, &mut part)?,
            Self::Pitch => lists::pitch(rows, &mut part)?,
        }
        Ok(part.finish())
    }
}

/// What the beginning of the first bank says about a dictionary that does not say it itself.
#[derive(Default, Debug, PartialEq)]
pub struct Look {
    /// The language of its words, or nothing when a list of words in letters can be for any.
    pub language: &'static str,
    /// Whether it lists "freq" or "pitch".
    pub lists: String,
}

pub fn look(bank: &[u8]) -> Result<Look> {
    let mut rows = Rows::new(bank)?;
    let (mut fields, mut tape) = (Vec::new(), Tape::default());
    let (mut ideographs, mut chinese) = (false, false);
    let mut out = Look::default();
    for i in 0..2000 {
        if !rows.next(&mut fields)? {
            break;
        }
        let Some(word) = fields.first() else { continue };
        let mut all = text_of(word).into_owned();
        if let Some(second) = fields.get(1) {
            if i == 0 {
                out.lists = text_of(second).into_owned();
            }
            all.push_str(&text_of(second));
        }
        if let Some(data) = fields.get(2)
            && data.first() == Some(&b'{')
            && let Some(reading) = tape.read(data).and_then(|d| d.get("reading")?.text())
        {
            all.push_str(&reading);
        }
        if all.contains(text::is_kana) {
            out.language = "ja";
            return Ok(out);
        }
        if all.contains(text::is_ideograph) {
            ideographs = true;
            chinese |= is_pinyin(&all);
        }
    }
    out.language = if chinese { "zh" } else if ideographs { "ja" } else { "" };
    Ok(out)
}

const TONES: &str = "āáǎàēéěèīíǐìōóǒòūúǔùǖǘǚǜ";

/// Whether something in it has a tone: hǎo, or hao3.
fn is_pinyin(text: &str) -> bool {
    let tone = |c: char| c == 'ü' || c == 'Ü' || c.to_lowercase().next().is_some_and(|c| TONES.contains(c));
    let word = |c: Option<&u8>| c.is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_');
    text.contains(tone) || text.as_bytes().windows(2).enumerate().any(|(i, w)| w[0].is_ascii_alphabetic() && matches!(w[1], b'1'..=b'5') && !word(text.as_bytes().get(i + 2)))
}

/// Cuts a list of blocks and packs each on its own. For each there is its size and the size of its first key, and then
/// come all keys, and then all blocks.
pub fn pack(blocks: &[u8], packer: &mut Packer) -> Result<Vec<u8>> {
    let Some((sizes, mut data)) = Blocks::read(blocks) else { bail!("these are no blocks") };
    let (mut head, mut keys, mut packed) = (Vec::new(), Vec::new(), Vec::new());
    head.extend((sizes.len() as u32).to_le_bytes());
    for size in sizes {
        let Some((block, rest)) = data.split_at_checked(size as usize) else { bail!("a block is not complete") };
        data = rest;
        let key = &block[..memchr::memchr(b'\t', block).unwrap_or(0)];
        let before = packed.len();
        packer.pack(block, &mut packed);
        head.extend(((packed.len() - before) as u32).to_le_bytes());
        head.extend((key.len() as u32).to_le_bytes());
        keys.extend(key);
    }
    head.append(&mut keys);
    head.append(&mut packed);
    Ok(head)
}
