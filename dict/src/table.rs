//! Finds things by a text, for as long as the program runs. It keeps only numbers: what they stand for is wherever
//! whoever asks has it, so nothing is copied.

use alloc::vec;
use alloc::vec::Vec;

/// A number from a text, which is fast in WebAssembly. Unlike with `crate::hash`, texts that are much alike can have the
/// same one, so they have to be compared as well.
#[inline]
pub fn mix(text: &[u8]) -> u64 {
    const BY: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut out = text.len() as u64;
    let (parts, rest) = text.as_chunks();
    for part in parts {
        out = (out.rotate_left(23) ^ u64::from_le_bytes(*part)).wrapping_mul(BY);
    }
    if !rest.is_empty() {
        let mut last = [0; 8];
        last[..rest.len()].copy_from_slice(rest);
        out = (out.rotate_left(23) ^ u64::from_le_bytes(last)).wrapping_mul(BY);
    }
    out = (out ^ (out >> 32)).wrapping_mul(BY);
    out ^ (out >> 29)
}

#[derive(Default)]
pub struct Table {
    /// Half of the number from the text, and what was added for it with one more. 0 is an empty place.
    slots: Vec<(u32, u32)>,
    used: usize,
}

impl Table {
    /// What was added for this text. `same` says whether something found is really it.
    #[inline]
    pub fn find(&self, hash: u64, same: impl Fn(u32) -> bool) -> Option<u32> {
        let last = self.slots.len().checked_sub(1)?;
        let mark = (hash >> 32) as u32;
        let mut at = mark as usize & last;
        loop {
            match self.slots[at] {
                (_, 0) => return None,
                (own, value) if own == mark && same(value - 1) => return Some(value - 1),
                _ => at = (at + 1) & last,
            }
        }
    }

    /// For a text that is not in it yet.
    pub fn add(&mut self, hash: u64, value: u32) {
        if self.used * 2 >= self.slots.len() {
            let more = vec![(0, 0); (self.slots.len() * 2).max(64)];
            for (mark, value) in core::mem::replace(&mut self.slots, more) {
                if value != 0 {
                    self.put(mark, value);
                }
            }
        }
        self.used += 1;
        self.put((hash >> 32) as u32, value + 1);
    }

    fn put(&mut self, mark: u32, value: u32) {
        let last = self.slots.len() - 1;
        let mut at = mark as usize & last;
        while self.slots[at].1 != 0 {
            at = (at + 1) & last;
        }
        self.slots[at] = (mark, value);
    }

    pub fn clear(&mut self) {
        self.slots.fill((0, 0));
        self.used = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_found_again() {
        let texts: Vec<_> = (0..5000).map(|i| alloc::format!("{i}食べる{}", i % 7)).collect();
        let mut table = Table::default();
        for (i, text) in texts.iter().enumerate() {
            let same = |other: u32| texts[other as usize] == *text;
            assert_eq!(table.find(mix(text.as_bytes()), same), None);
            table.add(mix(text.as_bytes()), i as u32);
        }
        for (i, text) in texts.iter().enumerate() {
            assert_eq!(table.find(mix(text.as_bytes()), |other| texts[other as usize] == *text), Some(i as u32));
        }
        table.clear();
        assert_eq!(table.find(mix(b"0"), |_| true), None);
    }
}
