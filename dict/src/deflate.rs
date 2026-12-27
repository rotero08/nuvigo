//! Packs with deflate. It is made for thousands of small texts, where one after the other would otherwise clear large
//! tables first: here the tables stay, and the places in them count on.

use alloc::vec;
use alloc::vec::Vec;

const WINDOW: usize = 1 << 15;
const HASH: u32 = 15;
/// Shorter ones cost as much as what they stand for.
const SHORTEST: usize = 4;
const LONGEST: usize = 258;
/// A repetition of this length is taken without looking for a better one.
const NICE: usize = 32;
/// How many places are tried for one.
const TRIES: usize = 2;
/// How much goes into one block with codes of its own.
const TOKENS: usize = 1 << 15;

/// The order in which the lengths of the codes for lengths stand.
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

pub struct Packer {
    /// Where four bytes with this hash were last, as a place in everything that was packed so far.
    last: Vec<u32>,
    /// For each place in the window, where they were before that.
    earlier: Vec<u32>,
    /// Where the present text begins. What is before it does not count.
    start: usize,
    /// A byte, or LENGTH << 16 | DISTANCE.
    tokens: Vec<u32>,
}

impl Default for Packer {
    fn default() -> Self {
        Self { last: vec![0; 1 << HASH], earlier: vec![0; WINDOW], start: 1, tokens: Vec::with_capacity(TOKENS) }
    }
}

#[inline]
fn four(text: &[u8], at: usize) -> Option<u32> {
    text.get(at..)?.first_chunk().map(|bytes| u32::from_le_bytes(*bytes))
}

/// How many bytes are the same from both places on.
#[inline]
fn same(text: &[u8], before: usize, at: usize) -> usize {
    let most = (text.len() - at).min(LONGEST);
    let (a, b) = (&text[before..before + most], &text[at..at + most]);
    let ((a, rest_a), (b, rest_b)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        let other = u64::from_le_bytes(*a) ^ u64::from_le_bytes(*b);
        if other != 0 {
            return i * 8 + other.trailing_zeros() as usize / 8;
        }
    }
    a.len() * 8 + rest_a.iter().zip(rest_b).take_while(|(a, b)| a == b).count()
}

impl Packer {
    pub fn pack(&mut self, text: &[u8], out: &mut Vec<u8>) {
        if self.start + text.len() >= u32::MAX as usize - WINDOW {
            *self = Self::default();
        }
        let mut bits = Bits { out, waiting: 0, count: 0 };
        self.tokens.clear();
        let mut at = 0;
        // A repetition from the place before, which is only taken when this place has no longer one.
        let mut held: Option<(usize, usize)> = None;
        while let Some(own) = four(text, at) {
            let (length, distance) = self.repetition(text, at, own, held.map_or(SHORTEST - 1, |(length, _)| length));
            let taken = match held {
                Some((held, distance)) if length <= held => Some((at - 1, held, distance)),
                Some(_) => {
                    self.tokens.push(text[at - 1] as u32);
                    None
                }
                None => None,
            };
            let taken = taken.or((length >= NICE).then_some((at, length, distance)));
            if let Some((from, length, distance)) = taken {
                self.tokens.push((length as u32) << 16 | distance as u32);
                held = None;
                for inside in at + 1..from + length {
                    if let Some(own) = four(text, inside) {
                        self.keep(inside, own);
                    }
                }
                at = from + length;
            } else {
                held = (length >= SHORTEST).then_some((length, distance));
                if held.is_none() {
                    self.tokens.push(text[at] as u32);
                }
                at += 1;
            }
            if self.tokens.len() >= TOKENS - 2 {
                // Where a repetition waits, its first byte is not written yet.
                block(&self.tokens, false, &mut bits);
                self.tokens.clear();
            }
        }
        if let Some((length, distance)) = held {
            self.tokens.push((length as u32) << 16 | distance as u32);
            at += length - 1;
        }
        self.tokens.extend(text[at.min(text.len())..].iter().map(|byte| *byte as u32));
        block(&self.tokens, true, &mut bits);
        bits.end();
        self.start += text.len();
    }

    /// Notes the place, and returns the one before with the same hash.
    #[inline]
    fn keep(&mut self, at: usize, own: u32) -> usize {
        let place = self.start + at;
        let last = &mut self.last[(own.wrapping_mul(0x9e37_79b1) >> (32 - HASH)) as usize];
        let before = core::mem::replace(last, place as u32);
        self.earlier[place % WINDOW] = before;
        before as usize
    }

    /// The longest repetition from here on that is longer than `least`, and how far back it is.
    #[inline]
    fn repetition(&mut self, text: &[u8], at: usize, own: u32, least: usize) -> (usize, usize) {
        let place = self.start + at;
        let oldest = self.start.max(place.saturating_sub(WINDOW - 1));
        let mut before = self.keep(at, own);
        let mut best = (0, 0);
        let mut longest = least;
        for _ in 0..TRIES {
            if before < oldest || at + longest >= text.len() {
                break;
            }
            let from = before - self.start;
            // The byte that would make it longer is the one that is most often another one.
            if text[from + longest] == text[at + longest] && four(text, from) == Some(own) {
                let length = same(text, from, at);
                if length > longest {
                    longest = length;
                    best = (length, at - from);
                    if length >= NICE {
                        break;
                    }
                }
            }
            let next = self.earlier[before % WINDOW] as usize;
            if next >= before {
                break;
            }
            before = next;
        }
        best
    }
}

struct Bits<'a> {
    out: &'a mut Vec<u8>,
    waiting: u64,
    count: u32,
}

impl Bits<'_> {
    /// Up to 32 at once.
    #[inline]
    fn put(&mut self, bits: u32, count: u32) {
        self.waiting |= (bits as u64) << self.count;
        self.count += count;
        if self.count >= 32 {
            self.out.extend_from_slice(&(self.waiting as u32).to_le_bytes());
            self.waiting >>= 32;
            self.count -= 32;
        }
    }

    fn end(self) {
        self.out.extend_from_slice(&self.waiting.to_le_bytes()[..self.count.div_ceil(8) as usize]);
    }
}

/// The symbol for a length, and the bits that come after it.
#[inline]
fn length_code(length: usize) -> (usize, u32, u32) {
    let more = length as u32 - 3;
    match more {
        0..8 => (257 + more as usize, 0, 0),
        255 => (285, 0, 0),
        _ => {
            let extra = more.ilog2() - 2;
            (257 + (extra * 4 + (more >> extra)) as usize, more & ((1 << extra) - 1), extra)
        }
    }
}

#[inline]
fn distance_code(distance: usize) -> (usize, u32, u32) {
    let more = distance as u32 - 1;
    if more < 4 {
        return (more as usize, 0, 0);
    }
    let extra = more.ilog2() - 1;
    ((extra * 2 + (more >> extra)) as usize, more & ((1 << extra) - 1), extra)
}

/// Writes tokens with the codes that are the shortest for them.
fn block(tokens: &[u32], last: bool, bits: &mut Bits<'_>) {
    let (mut symbols, mut distances) = ([0u32; 286], [0u32; 30]);
    symbols[256] = 1; // the end
    for token in tokens {
        match *token >> 16 {
            0 => symbols[*token as usize] += 1,
            length => {
                symbols[length_code(length as usize).0] += 1;
                distances[distance_code(*token as usize & 0xffff).0] += 1;
            }
        }
    }
    let symbols: [Code; 286] = codes(&symbols, 15);
    let distances: [Code; 30] = codes(&distances, 15);

    // The lengths of both, with repetitions of the same one said shortly.
    let count = symbols.iter().rposition(|c| c.length > 0).map_or(257, |at| at + 1);
    let far = distances.iter().rposition(|c| c.length > 0).map_or(1, |at| at + 1);
    let mut lengths = [0; 286 + 30];
    symbols[..count].iter().chain(&distances[..far]).zip(&mut lengths).for_each(|(code, to)| *to = code.length);
    let lengths = &lengths[..count + far];
    let mut said = Vec::with_capacity(lengths.len());
    let mut at = 0;
    while at < lengths.len() {
        let own = lengths[at];
        let run = lengths[at..].iter().take_while(|length| **length == own).count();
        let (symbol, taken, extra) = match (own, run) {
            (0, 11..) => (18, run.min(138), 11),
            (0, 3..) => (17, run, 3),
            (1.., 4..) => {
                said.push((own as usize, 0));
                at += 1;
                (16, (run - 1).min(6), 3)
            }
            _ => (own as usize, 1, 1),
        };
        said.push((symbol, (taken - extra) as u32));
        at += taken;
    }
    let mut uses = [0; 19];
    said.iter().for_each(|(symbol, _)| uses[*symbol] += 1);
    let short: [Code; 19] = codes(&uses, 7);
    let shown = ORDER.iter().rposition(|symbol| short[*symbol].length > 0).map_or(4, |at| at + 1).max(4);

    bits.put(last as u32 | 2 << 1, 3);
    bits.put((count - 257) as u32 | ((far - 1) as u32) << 5 | ((shown - 4) as u32) << 10, 14);
    ORDER[..shown].iter().for_each(|symbol| bits.put(short[*symbol].length as u32, 3));
    for (symbol, more) in said {
        bits.put(short[symbol].bits as u32, short[symbol].length as u32);
        match symbol {
            16 => bits.put(more, 2),
            17 => bits.put(more, 3),
            18 => bits.put(more, 7),
            _ => {}
        }
    }
    for token in tokens {
        match *token >> 16 {
            0 => {
                let code = symbols[*token as usize & 0xff];
                bits.put(code.bits as u32, code.length as u32);
            }
            length => {
                let (symbol, more, extra) = length_code(length as usize);
                let code = symbols[symbol];
                bits.put(code.bits as u32 | more << code.length, code.length as u32 + extra);
                let (symbol, more, extra) = distance_code(*token as usize & 0xffff);
                let code = distances[symbol];
                bits.put(code.bits as u32 | more << code.length, code.length as u32 + extra);
            }
        }
    }
    bits.put(symbols[256].bits as u32, symbols[256].length as u32);
}

#[derive(Clone, Copy, Default)]
struct Code {
    /// In the order in which they are written, so the first bit is the lowest one.
    bits: u16,
    length: u8,
}

/// A code for each symbol that is used, the shorter the more it is, and none longer than `most`.
fn codes<const N: usize>(uses: &[u32; N], most: usize) -> [Code; N] {
    let mut out = [Code::default(); N];
    let mut used = [(0u32, 0u16); 286];
    let mut count = 0;
    for (symbol, uses) in uses.iter().enumerate().filter(|(_, uses)| **uses > 0) {
        used[count] = (*uses, symbol as u16);
        count += 1;
    }
    let used = &mut used[..count];
    if count < 2 {
        // One alone still needs a bit.
        used.iter().for_each(|(_, symbol)| out[*symbol as usize].length = 1);
        return out;
    }
    used.sort_unstable();
    // Two queues, both from the least used: the symbols, and what was joined. Each time the two least used are joined.
    let mut joined = [0u32; 286];
    let mut parents = [0u16; 2 * 286]; // of the symbols, and then of what was joined
    let (mut symbol, mut own) = (0, 0);
    for next in 0..count - 1 {
        let mut sum = 0;
        for _ in 0..2 {
            let from = if symbol < count && (own == next || used[symbol].0 <= joined[own]) {
                sum += used[symbol].0;
                symbol += 1;
                symbol - 1
            } else {
                sum += joined[own];
                own += 1;
                count + own - 1
            };
            parents[from] = (count + next) as u16;
        }
        joined[next] = sum;
    }
    // From the last one down, each is one longer than what it was joined to.
    let mut depths = [0u8; 2 * 286];
    let mut lengths = [0u32; 64]; // how many there are of each
    for at in (0..2 * count - 2).rev() {
        depths[at] = depths[parents[at] as usize] + 1;
        if at < count {
            lengths[(depths[at] as usize).min(most)] += 1;
        }
    }
    // Those that were too long take the places of shorter ones, until all of them fit.
    let mut full: u32 = (1..=most).map(|length| lengths[length] << (most - length)).sum();
    while full > 1 << most {
        lengths[most] -= 1;
        if let Some(shorter) = (1..most).rev().find(|length| lengths[*length] > 0) {
            lengths[shorter] -= 1;
            lengths[shorter + 1] += 2;
        }
        full -= 1;
    }
    // The most used ones get the short ones, and codes of the same length are in the order of their symbols.
    let mut symbols = used.iter().rev();
    let mut next = [0u16; 16];
    let mut code = 0;
    for length in 1..=most {
        code = (code + if length > 1 { lengths[length - 1] } else { 0 }) << 1;
        next[length] = code as u16;
        for (_, symbol) in symbols.by_ref().take(lengths[length] as usize) {
            out[*symbol as usize].length = length as u8;
        }
    }
    for code in out.iter_mut().filter(|code| code.length > 0) {
        let own = &mut next[code.length as usize];
        code.bits = own.reverse_bits() >> (16 - code.length);
        *own += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;
    use alloc::string::String;

    fn comes_back(packer: &mut Packer, text: &[u8]) -> usize {
        let mut packed = Vec::from(*b"before");
        packer.pack(text, &mut packed);
        let back = miniz_oxide::inflate::decompress_to_vec(&packed[6..]);
        assert!(back.as_deref().ok() == Some(text), "{} bytes: {:?}", text.len(), back.map(|b| b.len()));
        packed.len() - 6
    }

    #[test]
    fn everything_comes_back() {
        let mut packer = Packer::default();
        let mut random = 1u64;
        let mut next = |below: u64| {
            random = random.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
            (random >> 33) % below
        };
        for text in ["", "a", "ab", "abc", "abcd", "aaaaaaaa", "abcdabcdabcdabcd", "食べる食べる食べた"] {
            comes_back(&mut packer, text.as_bytes());
        }
        // Few and many different bytes, short and long repetitions, small and large texts.
        for round in 0..400 {
            let (kinds, longest, size) = ([1, 2, 5, 40, 256][round % 5], [1, 6, 300, 3000][round % 4], [30, 400, 9000, 70000, 300_000][round * 7 % if round < 380 { 4 } else { 5 }]);
            let mut text: Vec<u8> = Vec::new();
            while text.len() < size {
                if next(3) == 0 && !text.is_empty() {
                    let from = next(text.len() as u64) as usize;
                    let length = 1 + next(longest) as usize;
                    (from..from + length).for_each(|at| text.push(text[at]));
                } else {
                    text.push(next(kinds) as u8);
                }
            }
            comes_back(&mut packer, &text);
        }
        // Uses that make codes longer than there can be: each byte is used as much as all before it together.
        let mut text = Vec::new();
        for (byte, count) in core::iter::successors(Some((1u32, 1u32)), |(a, b)| Some((*b, a + b))).take(24).enumerate() {
            text.extend((0..count.0.min(60_000)).map(|i| if i % 2 == 0 { byte as u8 } else { 200 + (i / 2 % 50) as u8 }));
        }
        comes_back(&mut packer, &text);
    }

    #[test]
    fn it_gets_smaller() {
        let mut packer = Packer::default();
        let text: String = (0..500).map(|i| format!("食べ{i}\t食べ{i}|たべ{i}|{}|1|2\n", i * 37 % 1000)).collect();
        let own = comes_back(&mut packer, text.as_bytes());
        let other = miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 6).len();
        assert!(own < other * 21 / 20, "{} bytes become {own}, and {other} elsewhere", text.len());
        // A text finds nothing in the ones before it.
        assert_eq!(comes_back(&mut packer, text.as_bytes()), own);
    }
}
