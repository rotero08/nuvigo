//! Reads Yomitan dictionaries fast. Computers use it directly, and the pages for TVs and phones as WebAssembly.
//!
//! An archive has hundreds of megabytes of JSON, most of it definitions. Nothing here builds a tree of all that: rows are
//! cut into their fields where they are, and only what is needed is read further.

#![cfg_attr(target_os = "none", no_std)]

extern crate alloc;

pub mod deflate;
pub mod json;
pub mod small;
pub mod table;
#[cfg(target_family = "wasm")]
mod wasm;
pub mod zip;

/// How long a text is for JavaScript, which counts in UTF-16.
pub fn units(text: &[u8]) -> usize {
    // Each character has one byte that begins it. Those that need four are two units.
    let (parts, rest) = text.as_chunks::<8>();
    let mut out: usize = rest.iter().map(|&b| (b as i8 >= -0x40) as usize + (b >= 0xf0) as usize).sum();
    const HIGH: u64 = 0x8080_8080_8080_8080;
    for part in parts {
        // Eight at once: a byte goes on when its first two bits are 10, and begins four when they are 1111.
        let part = u64::from_le_bytes(*part);
        out += 8 - (part & !(part << 1) & HIGH).count_ones() as usize + (part & (part << 1) & (part << 2) & (part << 3) & HIGH).count_ones() as usize;
    }
    out
}

/// Two numbers from a text in one: the place in an index comes from the high bits, the rest tells texts apart. Files
/// depend on it, so it stays as it is.
pub fn hash(text: &[u8]) -> u64 {
    const A: u64 = 0x9e37_79b9_7f4a_7c15;
    const B: u64 = 0xd6e8_feb8_6659_fd93;
    fn fold(a: u64, b: u64) -> u64 {
        let wide = a as u128 * b as u128;
        wide as u64 ^ (wide >> 64) as u64
    }
    let mut out = A ^ text.len() as u64;
    let (parts, rest) = text.as_chunks();
    for part in parts {
        out = fold(out ^ u64::from_le_bytes(*part), B);
    }
    if !rest.is_empty() {
        let mut last = [0; 8];
        last[..rest.len()].copy_from_slice(rest);
        out = fold(out ^ u64::from_le_bytes(last), B);
    }
    fold(out, A)
}

#[cfg(test)]
mod tests {
    /// Files on computers have these numbers in them.
    #[test]
    fn the_numbers_stay() {
        let all = ["", "a", "食べる", "a longer text than eight"].map(|text| super::hash(text.as_bytes()));
        assert_eq!(all, [13730537811256138321, 9532638821721961711, 12058005970433735749, 12415359846746005235]);
    }

    #[test]
    fn as_long_as_in_javascript() {
        let text = "a食べ𠮟é\u{7f}\u{80}\u{7ff}\u{800}\u{ffff}\u{10000}\u{10ffff}z";
        for (from, _) in text.char_indices() {
            for (to, _) in text.char_indices().filter(|(to, _)| *to >= from) {
                assert_eq!(super::units(&text.as_bytes()[from..to]), text[from..to].encode_utf16().count());
            }
        }
    }
}
