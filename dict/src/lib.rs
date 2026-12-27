//! Reads Yomitan dictionaries fast. Computers use it directly, and the pages for TVs and phones as WebAssembly.
//!
//! An archive has hundreds of megabytes of JSON, most of it definitions. Nothing here builds a tree of all that: rows are
//! cut into their fields where they are, and only what is needed is read further.

pub mod json;
pub mod zip;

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
}
