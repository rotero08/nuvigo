//! Puts the parts of a dictionary together, and cuts it into the blocks that a TV reads.

use super::Kind;
use super::foreign::Foreign;
use super::lists::{Frequency, Names, Pitch};
use super::part::{Head, Order, Part, Pieces, Tables};
use super::words::Words;
use crate::units;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use anyhow::{Context, Result};

/// What a merger makes. Two of them can share the work. Each needs the tables of all parts, and one of the other pieces.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Job {
    All,
    /// The sorted lines, the filter and the index.
    Lines,
    /// What the entries say.
    Entries,
}

impl Job {
    pub const ALL: [Self; 3] = [Self::All, Self::Lines, Self::Entries];
}

/// What each kind of dictionary does in its own way.
pub trait Merge {
    /// Takes the tables of the next part, and what its entries say.
    fn take(&mut self, _: &Tables<'_>, _said: Vec<u8>) -> Result<()> {
        Ok(())
    }
    /// All parts are there. Cells that belong between those of the parts can go into the given one. Then the first four
    /// bytes of each say when it comes: twice the number of the part that it comes before.
    fn finish(&mut self, _: Job, _: &mut Part) -> Result<()> {
        Ok(())
    }
    /// Writes what was found by one key into the given list. Returns how many things that are, and with 0 the line is left
    /// out.
    fn line(&self, list: usize, order: &Order, cells: &[Head], out: &mut Vec<u8>) -> usize;
    /// How many entries there are, and what is said about each, the usual ones first.
    fn entries(&self) -> usize {
        0
    }
    fn describe(&self, _rank: usize, _: &mut Vec<u8>) {}
    /// What the index says about it, as JSON. `lines` is how many things are in the first list.
    fn about(&self, lines: usize) -> String;
}

/// Lists of sorted lines: their letter, and how long a block is at least.
const BLOCK: usize = 16000;
fn lists(kind: Kind) -> &'static [(u8, usize)] {
    match kind {
        Kind::Words | Kind::Foreign { .. } => &[(b'k', BLOCK)],
        Kind::Names => &[(b'n', BLOCK)],
        // The common ones are one block, which the TV keeps in its memory.
        Kind::Frequency { highest: false } => &[(b'f', BLOCK), (b'c', usize::MAX)],
        Kind::Frequency { highest: true } => &[(b'f', BLOCK)],
        Kind::Pitch => &[(b'p', BLOCK)],
    }
}

/// How many entries are in a block of d.
const EACH: usize = 64;
/// About how much a worker gets to pack at once.
const PIECE: usize = 300_000;

/// Some finished blocks of one letter, which go to a worker that packs them.
pub struct Blocks {
    pub letter: u8,
    pub sizes: Vec<u32>,
    pub data: Vec<u8>,
}

impl Blocks {
    /// COUNT, the size of each, and all of them.
    pub fn write(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(4 + self.sizes.len() * 4 + self.data.len());
        out.extend((self.sizes.len() as u32).to_le_bytes());
        self.sizes.iter().for_each(|size| out.extend(size.to_le_bytes()));
        out.extend(self.data);
        out
    }

    /// The sizes and the rest.
    pub fn read(data: &[u8]) -> Option<(Vec<u32>, &[u8])> {
        let (count, rest) = data.split_first_chunk()?;
        let (sizes, rest) = rest.split_at_checked((u32::from_le_bytes(*count) as usize).checked_mul(4)?)?;
        Some((sizes.as_chunks().0.iter().map(|size| u32::from_le_bytes(*size)).collect(), rest))
    }
}

pub struct Merger {
    kind: Kind,
    job: Job,
    own: Box<dyn Merge>,
    order: Order,
    finished: bool,
    /// How far it is: entries, and lists that are done.
    described: usize,
    list: usize,
    /// How many things are in the first list, and the two numbers of each of its keys for the filter.
    lines: usize,
    keys: Vec<[u32; 2]>,
}

impl Merger {
    pub fn new(kind: Kind, job: Job) -> Self {
        let own: Box<dyn Merge> = match kind {
            Kind::Words => Box::new(Words::default()),
            Kind::Foreign { chinese } => Box::new(Foreign::new(chinese)),
            Kind::Names => Box::new(Names),
            Kind::Frequency { highest } => Box::new(Frequency { highest }),
            Kind::Pitch => Box::new(Pitch),
        };
        Self { kind, job, own, order: Order::default(), finished: false, described: 0, list: 0, lines: 0, keys: Vec::new() }
    }

    /// The parts come in the order of their banks. Which pieces are needed depends on the job, and others can be empty.
    pub fn take(&mut self, [tables, lines, said]: Pieces) -> Result<()> {
        self.own.take(&Tables::of(&tables).context("a part is not complete")?, said)?;
        self.order.add(lines);
        Ok(())
    }

    /// The next blocks, or nothing when that was all.
    pub fn blocks(&mut self) -> Result<Option<Blocks>> {
        let mut out = Blocks { letter: b'd', sizes: Vec::new(), data: Vec::with_capacity(PIECE + PIECE / 4) };
        if !self.finished {
            let mut more = Part::default();
            self.own.finish(self.job, &mut more)?;
            let [_, lines, _] = more.finish();
            self.order.add_between(lines);
            self.order.begin();
            self.finished = true;
        }
        while self.job != Job::Lines && self.described < self.own.entries() && out.data.len() < PIECE {
            let from = out.data.len();
            let end = (self.described + EACH).min(self.own.entries());
            for rank in self.described..end {
                if rank > self.described {
                    out.data.push(b'\n');
                }
                self.own.describe(rank, &mut out.data);
            }
            self.described = end;
            out.sizes.push((out.data.len() - from) as u32);
        }
        if !out.sizes.is_empty() {
            return Ok(Some(out));
        }
        if self.job == Job::Entries {
            return Ok(None);
        }
        let mut same = Vec::new();
        while let Some(&(letter, least)) = lists(self.kind).get(self.list) {
            out.letter = letter;
            // The filter is for what the first list has, and only these kinds have one.
            let filtered = self.list == 0 && matches!(self.kind, Kind::Words | Kind::Foreign { .. } | Kind::Names);
            let (mut from, mut size) = (0, 0);
            while size > 0 || out.data.len() < PIECE {
                let Some(first) = self.order.peek() else { break };
                same.clear();
                same.push(first);
                self.order.step();
                while let Some(next) = self.order.peek().filter(|next| self.order.is_same(&first, next)) {
                    same.push(next);
                    self.order.step();
                }
                let key = self.order.key(&first);
                let before = out.data.len();
                if size > 0 {
                    out.data.push(b'\n');
                }
                let line = out.data.len();
                out.data.extend_from_slice(key);
                out.data.push(b'\t');
                let found = self.own.line(self.list, &self.order, &same, &mut out.data);
                if found == 0 {
                    out.data.truncate(before);
                    continue;
                }
                if self.list == 0 {
                    self.lines += found;
                }
                if filtered {
                    self.keys.push(places(key));
                }
                size += units(&out.data[line..]);
                if size >= least {
                    out.sizes.push((out.data.len() - from) as u32);
                    (from, size) = (out.data.len(), 0);
                }
            }
            if size > 0 {
                out.sizes.push((out.data.len() - from) as u32);
            }
            if self.order.peek().is_none() {
                self.list += 1;
                if self.list < lists(self.kind).len() {
                    self.order.begin();
                }
            }
            if !out.sizes.is_empty() {
                return Ok(Some(out));
            }
        }
        Ok(None)
    }

    /// A Bloom filter: it says without reading a block that a word does not exist. Empty for lists that need none.
    pub fn known(&self) -> Vec<u8> {
        if self.keys.is_empty() {
            return Vec::new();
        }
        let size = (self.keys.len() * 12).max(1 << 13).next_power_of_two();
        let mut out = vec![0; size / 8];
        for [a, b] in &self.keys {
            for i in 0..4 {
                let bit = (*a as u64 + i * *b as u64) as usize & (size - 1);
                out[bit >> 3] |= 1 << (bit & 7);
            }
        }
        out
    }

    /// What the index says, when all blocks are made.
    pub fn about(&self) -> String {
        self.own.about(self.lines)
    }
}

/// Two numbers for a text, which give its places in the filter. `hash` in convert.js gives the same ones.
fn places(key: &[u8]) -> [u32; 2] {
    let (mut a, mut b) = (0x811c_9dc5u32, 0x9747_b28cu32);
    let mut add = |unit: u32| {
        a = (a ^ unit).wrapping_mul(0x0100_0193);
        b = (b ^ unit).wrapping_mul(0x5bd1_e995);
    };
    for c in core::str::from_utf8(key).unwrap_or_default().chars() {
        c.encode_utf16(&mut [0; 2]).iter().for_each(|unit| add(*unit as u32));
    }
    [a ^ (a >> 15), (b ^ (b >> 13)) | 1]
}

/// The entries from the highest number to the lowest one, and the place of each there.
pub fn ranked(scores: impl Iterator<Item = f64>) -> (Vec<u32>, Vec<u32>) {
    let mut order: Vec<(f64, u32)> = scores.enumerate().map(|(i, score)| (score, i as u32)).collect();
    order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut number = vec![0; order.len()];
    for (rank, (_, i)) in order.iter().enumerate() {
        number[*i as usize] = rank as u32;
    }
    (order.into_iter().map(|(_, i)| i).collect(), number)
}

pub fn about(kind: &str, words: usize, more: &str) -> String {
    format!(r#"{{"kind":"{kind}","words":{words}{more}}}"#)
}

/// A text as JSON.
pub fn quoted(text: &[u8]) -> String {
    let mut out = String::from("\"");
    for c in String::from_utf8_lossy(text).chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\0'..' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
