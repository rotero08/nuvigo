//! Texts the way JavaScript sees them. It searches in these dictionaries, and has made them before.

use crate::units;
use alloc::borrow::Cow;
use alloc::string::String;

/// What `\s` finds.
pub fn space(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

pub fn trim(text: &str) -> &str {
    text.trim_matches(space)
}

/// The beginning, `most` units long. No character is cut in two.
pub fn first(text: &str, most: usize) -> &str {
    if text.len() <= most {
        return text;
    }
    let mut left = most;
    for (at, c) in text.char_indices() {
        match left.checked_sub(c.len_utf16()) {
            Some(rest) => left = rest,
            None => return &text[..at],
        }
    }
    text
}

pub fn longer(text: &str, than: usize) -> bool {
    text.len() > than && units(text.as_bytes()) > than
}

/// Text with every space as the same one, and only one of them in a row.
pub fn even(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split(space).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// Whether it would break a line of the small dictionary.
pub fn odd(text: &str) -> bool {
    text.bytes().any(|c| matches!(c, b'\t' | b'\n' | b'|'))
}

pub fn is_hiragana(c: char) -> bool {
    matches!(c, 'ぁ'..='ゖ')
}

pub fn is_kana(c: char) -> bool {
    matches!(c, 'ぁ'..='ゖ' | 'ァ'..='ヺ')
}

pub fn is_ideograph(c: char) -> bool {
    matches!(c, '㐀'..='鿿')
}

/// Katakana as hiragana, as words are looked up by how they sound.
pub fn hiragana(text: &str) -> Cow<'_, str> {
    if !text.contains(|c| matches!(c, 'ァ'..='ヶ')) {
        return text.into();
    }
    text.chars().map(|c| if matches!(c, 'ァ'..='ヶ') { char::from_u32(c as u32 - 0x60).unwrap_or(c) } else { c }).collect::<String>().into()
}

/// A byte so that texts are in the order of JavaScript, which compares units: what needs two of them comes before the
/// last ones that need only one. All these bytes begin a character, so nothing else has them.
#[inline]
fn place(byte: u8) -> u8 {
    match byte {
        0xf0.. => byte - 2,
        0xee.. => byte + 5,
        _ => byte,
    }
}

/// The first 16 bytes as a number that is in the same order.
#[inline]
pub fn start(text: &[u8]) -> u128 {
    let mut out = [0; 16];
    for (to, from) in out.iter_mut().zip(text) {
        *to = place(*from);
    }
    u128::from_be_bytes(out)
}

pub fn compare(a: &[u8], b: &[u8]) -> core::cmp::Ordering {
    match a.iter().zip(b).find(|(a, b)| a != b) {
        Some((a, b)) => place(*a).cmp(&place(*b)),
        None => a.len().cmp(&b.len()),
    }
}

/// A whole number at the end of a line.
pub fn push_number(out: &mut alloc::vec::Vec<u8>, number: u64) {
    let mut digits = [0; 20];
    let mut at = digits.len();
    let mut left = number;
    loop {
        at -= 1;
        digits[at] = b'0' + (left % 10) as u8;
        left /= 10;
        if left == 0 {
            break out.extend_from_slice(&digits[at..]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    #[test]
    fn cut_by_units() {
        assert_eq!(first("食べる", 2), "食べ");
        assert_eq!(first("𠮟る", 1), "");
        assert_eq!(first("𠮟る", 2), "𠮟");
        assert_eq!(first("ab", 9), "ab");
        assert!(longer("食べる", 2) && !longer("食べる", 3) && longer("𠮟", 1));
        assert_eq!(even("\u{3000} a \n\n b\u{a0}"), "a b");
    }

    #[test]
    fn the_order_of_javascript() {
        let mut all = ["豈", "𠮟", "a", "", "食べ", "食べる", "ｱ", "ab", "\u{e000}", "😀", "é", "食", "食べるる人の長い見出し語", "食べるる人の長い見出し"];
        let mut other = all;
        all.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        other.sort_by(|a, b| start(a.as_bytes()).cmp(&start(b.as_bytes())).then_with(|| compare(a.as_bytes(), b.as_bytes())));
        assert_eq!(all, other);
    }

    #[test]
    fn sounds() {
        assert_eq!(hiragana("タベルヴヶー"), "たべるゔゖー");
        assert_eq!(hiragana("食べる"), "食べる");
        let mut out = Vec::new();
        for number in [0, 7, 1234567890123] {
            push_number(&mut out, number);
        }
        assert_eq!(out, b"071234567890123");
    }
}
