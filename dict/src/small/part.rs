//! What a worker hands on. It has its lines written and sorted already, so that whoever puts the parts together only has
//! to go through all of them at once, and copies.

use super::text::{compare, start};
use alloc::vec::Vec;
use core::cmp::Ordering;

/// A part while it is made.
#[derive(Default)]
pub struct Part {
    /// Rows of numbers, several tables of them, and the texts that they point to. Each kind of dictionary has its own.
    tables: Vec<Vec<u32>>,
    text: Vec<u8>,
    /// What is found by a key, in the order in which it came, and how that begins.
    cells: Vec<u8>,
    order: Vec<(u128, u32)>,
    /// What the entries say. The tables know where each is.
    pub said: Vec<u8>,
}

/// Three pieces: the tables, which everybody needs, the sorted lines, and what the entries say.
pub type Pieces = [Vec<u8>; 3];

/// What is found by a key: some text that has a place for the number of an entry, which is only known at the end.
#[derive(Clone, Copy, Default)]
pub struct Cell<'a> {
    pub before: &'a [u8],
    pub after: &'a [u8],
    /// Counts from the beginning of the part.
    pub entry: u32,
    pub mark: u16,
}

/// Those with this mark come after all others with the same key.
pub const LATER: u16 = 1 << 15;

// Before each cell: how long the key and both texts are, the mark, and the entry.
const HEAD: usize = 12;

#[inline]
fn short(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(*data[at..].first_chunk().expect("two bytes"))
}

#[inline]
fn long(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(*data[at..].first_chunk().expect("four bytes"))
}

impl Part {
    /// Keeps a text for a table, and gives the two numbers that say where it is.
    pub fn text(&mut self, text: &[u8]) -> [u32; 2] {
        let at = self.text.len() as u32;
        self.text.extend_from_slice(text);
        [at, text.len() as u32]
    }

    pub fn row(&mut self, table: usize, numbers: &[u32]) {
        if self.tables.len() <= table {
            self.tables.resize_with(table + 1, Vec::new);
        }
        self.tables[table].extend_from_slice(numbers);
    }

    /// The text of the cell comes in pieces.
    pub fn cell(&mut self, key: &[u8], before: &[&[u8]], after: &[&[u8]], entry: u32, mark: u16) {
        let sizes = [key.len(), before.iter().map(|b| b.len()).sum(), after.iter().map(|a| a.len()).sum()];
        // Nothing real is that long.
        let [Ok(a), Ok(b), Ok(c)] = sizes.map(u16::try_from) else { return };
        self.order.push((start(key), self.cells.len() as u32));
        for number in [a, b, c, mark] {
            self.cells.extend_from_slice(&number.to_le_bytes());
        }
        self.cells.extend_from_slice(&entry.to_le_bytes());
        self.cells.extend_from_slice(key);
        before.iter().chain(after).for_each(|text| self.cells.extend_from_slice(text));
    }

    pub fn finish(mut self) -> Pieces {
        let cells = &self.cells;
        let place = |at: u32| at as usize..at as usize + HEAD + [0, 2, 4].iter().map(|o| short(cells, at as usize + o) as usize).sum::<usize>();
        let key = |at: u32| &cells[at as usize + HEAD..][..short(cells, at as usize) as usize];
        let later = |at: u32| short(cells, at as usize + 6) & LATER;
        self.order.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| rest(key(a.1), key(b.1)).then(later(a.1).cmp(&later(b.1)))).then(a.1.cmp(&b.1)));
        let mut lines = Vec::with_capacity(cells.len());
        self.order.iter().for_each(|(_, at)| lines.extend_from_slice(&cells[place(*at)]));
        // COUNT, for each table its length, all numbers of the tables, and the texts.
        let numbers = self.tables.iter().map(Vec::len).sum::<usize>();
        let mut out = Vec::with_capacity(4 + (self.tables.len() + numbers) * 4 + self.text.len());
        out.extend((self.tables.len() as u32).to_le_bytes());
        for table in &self.tables {
            out.extend((table.len() as u32).to_le_bytes());
        }
        for number in self.tables.iter().flatten() {
            out.extend(number.to_le_bytes());
        }
        out.extend(self.text);
        [out, lines, self.said]
    }
}

/// Compares what `start` has not. When both are that short, nothing is left.
fn rest(a: &[u8], b: &[u8]) -> Ordering {
    if a.len() > 16 || b.len() > 16 { compare(a, b) } else { Ordering::Equal }
}

/// The tables of a part that has arrived.
pub struct Tables<'a> {
    data: &'a [u8],
    /// From where to where the numbers of each are.
    places: Vec<(usize, usize)>,
    texts: usize,
}

impl<'a> Tables<'a> {
    /// `None` when something is missing.
    pub fn of(data: &'a [u8]) -> Option<Self> {
        let number = |at: usize| data.get(at..at + 4).map(|_| long(data, at) as usize);
        let count = number(0)?;
        let mut at = 4 + count * 4;
        let mut places = Vec::new();
        for table in 0..count {
            let length = number(4 + table * 4)?;
            places.push((at, at + length * 4));
            at += length * 4;
        }
        (at <= data.len()).then_some(Self { data, places, texts: at })
    }

    /// The rows of a table, `N` numbers each. A part without anything for it does not have it.
    pub fn rows<const N: usize>(&self, table: usize) -> impl ExactSizeIterator<Item = [u32; N]> + use<'a, N> {
        let (from, to) = self.places.get(table).copied().unwrap_or_default();
        self.data[from..to].chunks_exact(N * 4).map(|row| core::array::from_fn(|i| long(row, i * 4)))
    }

    pub fn text(&self, at: u32, length: u32) -> &'a [u8] {
        &self.data[self.texts + at as usize..][..length as usize]
    }
}

/// Goes through the lines of all parts in the order of the whole dictionary. What is found by the same key comes in the
/// order of the parts.
#[derive(Default)]
pub struct Order {
    runs: Vec<Run>,
    /// The next cell of each run.
    heads: Vec<Head>,
    /// For each place of a tournament the run that lost there, and at 0 the one that has won it.
    lost: Vec<u32>,
}

struct Run {
    lines: Vec<u8>,
    at: usize,
    /// When it comes, or `None` when each of its cells says so in the first four bytes.
    turn: Option<u32>,
}

/// A cell, and where it is.
#[derive(Clone, Copy)]
pub struct Head {
    start: u128,
    /// When its run is at its end, nothing comes after this.
    turn: u32,
    run: u32,
    at: u32,
    sizes: [u16; 3],
}

const END: u32 = u32::MAX;

impl Order {
    /// The lines of a part.
    pub fn add(&mut self, lines: Vec<u8>) {
        self.runs.push(Run { turn: Some(self.runs.len() as u32), lines, at: 0 });
    }

    /// Lines that belong between those of the parts. See `Run::turn`.
    pub fn add_between(&mut self, lines: Vec<u8>) {
        self.runs.push(Run { turn: None, lines, at: 0 });
    }

    /// Goes back to the beginning.
    pub fn begin(&mut self) {
        self.runs.iter_mut().for_each(|run| run.at = 0);
        self.heads = (0..self.runs.len()).map(|run| self.head(run)).collect();
        // From the leaves on: who wins goes on, and who loses stays.
        let count = self.runs.len();
        self.lost = alloc::vec![0; count.max(1)];
        let mut winners: Vec<u32> = (0..2 * count as u32).map(|place| place.saturating_sub(count as u32)).collect();
        for place in (1..count).rev() {
            let (a, b) = (winners[2 * place], winners[2 * place + 1]);
            (winners[place], self.lost[place]) = if self.before(a, b) { (a, b) } else { (b, a) };
        }
        self.lost[0] = winners.get(1).copied().unwrap_or(0);
    }

    fn head(&mut self, number: usize) -> Head {
        let run = &mut self.runs[number];
        let Some(head) = run.lines.get(run.at..run.at + HEAD) else {
            return Head { start: u128::MAX, turn: END, run: number as u32, at: 0, sizes: [0; 3] };
        };
        let sizes = [0, 2, 4].map(|o| short(head, o));
        // Two of them in a row: first those without the mark.
        let later = (short(head, 6) & LATER != 0) as u32;
        let at = run.at + HEAD;
        let key = &run.lines[at..at + sizes[0] as usize];
        let turn = run.turn.map_or_else(|| long(&run.lines, at + sizes[0] as usize), |turn| turn * 2 + 1);
        run.at = at + sizes.iter().map(|s| *s as usize).sum::<usize>();
        Head { start: start(key), turn: turn | later << 30, run: number as u32, at: at as u32, sizes }
    }

    pub fn key(&self, head: &Head) -> &[u8] {
        &self.runs[head.run as usize].lines[head.at as usize..][..head.sizes[0] as usize]
    }

    /// The cell, and which run it is from.
    #[inline]
    pub fn cell(&self, head: &Head) -> (Cell<'_>, usize) {
        let run = &self.runs[head.run as usize];
        let at = head.at as usize;
        let [key, before, after] = head.sizes.map(|s| s as usize);
        let text = &run.lines[at + key..at + key + before + after];
        let (before, after) = text.split_at(before);
        let before = if run.turn.is_none() { &before[4..] } else { before };
        (Cell { before, after, entry: long(&run.lines, at - 4), mark: short(&run.lines, at - 6) }, head.run as usize)
    }

    #[inline]
    fn before(&self, a: u32, b: u32) -> bool {
        let (x, y) = (&self.heads[a as usize], &self.heads[b as usize]);
        if x.start != y.start {
            return x.start < y.start;
        }
        if x.turn == END || y.turn == END {
            return y.turn == END;
        }
        rest(self.key(x), self.key(y)).then(x.turn.cmp(&y.turn)).is_lt()
    }

    /// The next one.
    #[inline]
    pub fn peek(&self) -> Option<Head> {
        self.heads.get(*self.lost.first()? as usize).filter(|head| head.turn != END).copied()
    }

    #[inline]
    pub fn is_same(&self, a: &Head, b: &Head) -> bool {
        a.start == b.start && a.sizes[0] == b.sizes[0] && (a.sizes[0] <= 16 || self.key(a) == self.key(b))
    }

    #[inline]
    pub fn step(&mut self) {
        let mut own = self.lost[0];
        self.heads[own as usize] = self.head(own as usize);
        let mut place = (own as usize + self.runs.len()) / 2;
        while place > 0 {
            if self.before(self.lost[place], own) {
                core::mem::swap(&mut self.lost[place], &mut own);
            }
            place /= 2;
        }
        self.lost[0] = own;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;
    use alloc::string::{String, ToString};

    #[test]
    fn one_order_from_many() {
        for count in [0u32, 1, 2, 3, 7, 16, 40] {
            let (mut order, mut all) = (Order::default(), Vec::new());
            let mut between = Part::default();
            let word = |row: u32, i: u32| format!("{}{}", ["食べる", "𠮟", "a", "食べるる人の長い見出し語", "豈"][row as usize % 5], if row % 3 == 0 { "".to_string() } else { (row * i % 11).to_string() });
            for i in 0..count {
                // Some have nothing, some have cells that come later, and one comes between two parts.
                let mut part = Part::default();
                between.cell(word(i, 1).as_bytes(), &[&(i * 2).to_le_bytes(), b"between"], &[], i, 0);
                all.push((word(i, 1), 0, "between".to_string(), i));
                for row in 0..i * 7 % 23 {
                    let mark = if row % 4 == 3 { LATER } else { 0 };
                    part.cell(word(row, i).as_bytes(), &[b"a", row.to_string().as_bytes()], &[b"b"], row, mark);
                    all.push((word(row, i), mark, format!("a{row}"), row));
                }
                let [_, lines, _] = part.finish();
                order.add(lines);
            }
            let [_, lines, _] = between.finish();
            order.add_between(lines);
            all.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()).then(a.1.cmp(&b.1)));
            for _ in 0..2 {
                order.begin();
                let mut found = Vec::new();
                while let Some(head) = order.peek() {
                    let (cell, _) = order.cell(&head);
                    let text = |text: &[u8]| String::from_utf8(text.to_vec()).unwrap();
                    found.push((text(order.key(&head)), cell.mark, text(cell.before), cell.entry));
                    order.step();
                }
                assert_eq!(found, all, "{count}");
            }
        }
    }

    #[test]
    fn tables() {
        let mut part = Part::default();
        let [at, length] = part.text("食べる".as_bytes());
        part.row(2, &[1, at, length]);
        part.row(2, &[2, 0, 0]);
        part.row(0, &[7]);
        let [data, ..] = part.finish();
        let tables = Tables::of(&data).unwrap();
        assert_eq!(tables.rows::<1>(0).collect::<Vec<_>>(), [[7]]);
        assert_eq!(tables.rows::<3>(1).len() + tables.rows::<3>(5).len(), 0);
        let rows: Vec<_> = tables.rows(2).map(|[number, at, length]| (number, tables.text(at, length))).collect();
        assert_eq!(rows, [(1, "食べる".as_bytes()), (2, b"")]);
        assert!(Tables::of(&data[..12]).is_none() && Tables::of(b"").is_none());
    }
}
