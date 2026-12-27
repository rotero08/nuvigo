//! Cuts the rows of a bank into their fields without reading what is inside of them, and reads single values.

use anyhow::{Result, bail};
use memchr::{memchr, memchr2};
use std::borrow::Cow;

/// The rows of an array of arrays, one after the other. A field is JSON as it stands there.
pub struct Rows<'a> {
    text: &'a [u8],
    at: usize,
}

impl<'a> Rows<'a> {
    pub fn new(text: &'a [u8]) -> Result<Self> {
        let mut rows = Self { text: text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text), at: 0 };
        if rows.symbol() != b'[' {
            bail!("it is no list");
        }
        rows.at += 1;
        Ok(rows)
    }

    /// The next character that is not a space, without going past it. 0 at the end.
    #[inline]
    fn symbol(&mut self) -> u8 {
        while let Some(&c) = self.text.get(self.at) {
            if !matches!(c, b' ' | b'\n' | b'\r' | b'\t') {
                return c;
            }
            self.at += 1;
        }
        0
    }

    /// The fields of the next row, or false when there is none any more.
    pub fn next(&mut self, fields: &mut Vec<&'a [u8]>) -> Result<bool> {
        fields.clear();
        match self.symbol() {
            b']' => return Ok(false),
            b'[' => self.at += 1,
            _ => bail!("row {} is no list", self.at),
        }
        if self.symbol() == b']' {
            self.at += 1;
        } else {
            loop {
                self.symbol();
                let Some(end) = end_of(self.text, self.at) else { bail!("it ends in the middle") };
                fields.push(&self.text[self.at..end]);
                self.at = end;
                match self.symbol() {
                    b',' => self.at += 1,
                    b']' => break self.at += 1,
                    _ => bail!("a comma is missing at {}", self.at),
                }
            }
        }
        match self.symbol() {
            b',' => self.at += 1,
            b']' => {}
            _ => bail!("a comma is missing at {}", self.at),
        }
        Ok(true)
    }
}

/// Where the value that begins at `at` ends.
#[inline]
pub fn end_of(text: &[u8], at: usize) -> Option<usize> {
    match *text.get(at)? {
        b'"' => end_of_string(text, at),
        b'[' | b'{' => end_of_nested(text, at),
        // A number, or a word like null.
        _ => {
            let length = text[at..].iter().position(|c| matches!(c, b',' | b']' | b'}' | b' ' | b'\n' | b'\r' | b'\t' | b':' | b'"' | b'[' | b'{'))?;
            (length > 0).then_some(at + length)
        }
    }
}

#[inline]
fn end_of_string(text: &[u8], at: usize) -> Option<usize> {
    let mut at = at + 1;
    loop {
        at += memchr2(b'"', b'\\', text.get(at..)?)?;
        if text[at] == b'"' {
            return Some(at + 1);
        }
        at += 2;
    }
}

const STEP: usize = 64;

/// Bits for the places in a piece of text: quotes, backslashes, brackets that open, and brackets that close.
type Marks = (u64, u64, u64, u64);

#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn marks(block: &[u8; STEP]) -> Marks {
    use std::arch::x86_64::*;
    let mut out = (0, 0, 0, 0);
    // SAFETY: every x86_64 has SSE2, and each load is inside of the block.
    unsafe {
        for i in 0..4 {
            let part = _mm_loadu_si128(block.as_ptr().add(i * 16).cast());
            let is = |part, c: u8| (_mm_movemask_epi8(_mm_cmpeq_epi8(part, _mm_set1_epi8(c as i8))) as u32 as u64) << (i * 16);
            // Between [ and { is only this one bit, and the same is true for the two that close.
            let bracket = _mm_or_si128(part, _mm_set1_epi8(0x20));
            out.0 |= is(part, b'"');
            out.1 |= is(part, b'\\');
            out.2 |= is(bracket, b'{');
            out.3 |= is(bracket, b'}');
        }
    }
    out
}

#[cfg(target_arch = "aarch64")]
#[inline(always)]
fn marks(block: &[u8; STEP]) -> Marks {
    use std::arch::aarch64::*;
    const PLACES: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];
    // SAFETY: every aarch64 has NEON, and each load is inside of the block.
    unsafe {
        let parts = vld1q_u8_x4(block.as_ptr());
        let places = vld1q_u8(PLACES.as_ptr());
        let bits = |parts: [uint8x16_t; 4], c: u8| {
            let [a, b, c, d] = parts.map(|p| vandq_u8(vceqq_u8(p, vdupq_n_u8(c)), places));
            let all = vpaddq_u8(vpaddq_u8(a, b), vpaddq_u8(c, d));
            vgetq_lane_u64::<0>(vreinterpretq_u64_u8(vpaddq_u8(all, all)))
        };
        let parts = [parts.0, parts.1, parts.2, parts.3];
        let brackets = parts.map(|p| vorrq_u8(p, vdupq_n_u8(0x20)));
        (bits(parts, b'"'), bits(parts, b'\\'), bits(brackets, b'{'), bits(brackets, b'}'))
    }
}

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
use portable as marks;

/// The same with eight characters in one number, for old TVs whose WebAssembly knows nothing larger.
#[cfg_attr(any(target_arch = "x86_64", target_arch = "aarch64"), allow(dead_code))]
#[inline(always)]
fn portable(block: &[u8; STEP]) -> Marks {
    const ONES: u64 = 0x0101_0101_0101_0101;
    const LOW: u64 = 0x7f7f_7f7f_7f7f_7f7f;
    let mut out = (0, 0, 0, 0);
    for i in 0..8 {
        let part = u64::from_le_bytes(block[i * 8..i * 8 + 8].try_into().expect("8 bytes"));
        let is = |part: u64, c: u8| {
            let same = part ^ (ONES * c as u64);
            let zero = !(((same & LOW) + LOW) | same | LOW); // the high bit of every character that is c
            ((zero >> 7).wrapping_mul(0x0102_0408_1020_4080) >> 56) << (i * 8)
        };
        let bracket = part | (ONES * 0x20);
        out.0 |= is(part, b'"');
        out.1 |= is(part, b'\\');
        out.2 |= is(bracket, b'{');
        out.3 |= is(bracket, b'}');
    }
    out
}

/// Counts brackets, but not those in strings, 64 characters at a time.
fn end_of_nested(text: &[u8], start: usize) -> Option<usize> {
    let mut depth = 0u32;
    let mut inside = 0u64; // all bits when a string goes on from the part before
    let mut escaped = false; // the first character has a backslash before it
    let mut at = start;
    let mut last = [b' '; STEP];
    loop {
        let rest = text.get(at..).filter(|r| !r.is_empty())?;
        let block: &[u8; STEP] = match rest.first_chunk() {
            Some(block) => block,
            None => {
                last[..rest.len()].copy_from_slice(rest);
                &last
            }
        };
        let (mut quotes, slashes, mut opens, mut closes) = marks(block);
        if slashes != 0 || escaped {
            // Backslashes are rare, so this takes one after the other.
            let mut taken = escaped as u64;
            let mut left = slashes & !taken;
            escaped = false;
            while left != 0 {
                let place = left.trailing_zeros();
                if place == 63 {
                    escaped = true;
                    break;
                }
                taken |= 2 << place;
                left &= !(3 << place);
            }
            quotes &= !taken;
        }
        // Every quote turns all bits after it around, so that they are set inside of strings.
        let mut strings = quotes;
        for by in [1, 2, 4, 8, 16, 32] {
            strings ^= strings << by;
        }
        strings ^= inside;
        inside = ((strings as i64) >> 63) as u64;
        opens &= !strings;
        closes &= !strings;
        let closing = closes.count_ones();
        if closing < depth {
            depth = depth - closing + opens.count_ones();
        } else {
            let mut both = opens | closes;
            while both != 0 {
                let place = both.trailing_zeros();
                if opens >> place & 1 == 1 {
                    depth += 1;
                } else {
                    depth -= 1;
                    if depth == 0 {
                        return Some(at + place as usize + 1).filter(|&end| end <= text.len());
                    }
                }
                both &= both - 1;
            }
        }
        at += STEP;
    }
}

/// The text of a field that is a string, and "" for everything else.
#[inline]
pub fn text(field: &[u8]) -> Cow<'_, str> {
    let Some(inner) = field.strip_prefix(b"\"").and_then(|f| f.strip_suffix(b"\"")) else { return "".into() };
    match memchr(b'\\', inner) {
        None => String::from_utf8_lossy(inner),
        Some(first) => unescape(inner, first).into(),
    }
}

/// The same, with numbers and other values as they are written. Some lists have a number where a text belongs.
pub fn anything(field: &[u8]) -> Cow<'_, str> {
    match field.first() {
        Some(b'"') => text(field),
        _ if field == b"null" => "".into(),
        _ => String::from_utf8_lossy(field),
    }
}

pub fn number(field: &[u8]) -> Option<f64> {
    std::str::from_utf8(field).ok()?.parse().ok()
}

fn unescape(inner: &[u8], first: usize) -> String {
    let mut out = Vec::with_capacity(inner.len());
    let mut at = 0;
    let mut next = Some(first);
    while let Some(place) = next {
        out.extend_from_slice(&inner[at..at + place]);
        at += place + 2;
        let c = inner.get(at - 1).copied().unwrap_or(b'\\');
        match c {
            b'n' => out.push(b'\n'),
            b't' => out.push(b'\t'),
            b'r' => out.push(b'\r'),
            b'b' => out.push(8),
            b'f' => out.push(12),
            b'u' => {
                let unit = |at: usize| std::str::from_utf8(inner.get(at..at + 4)?).ok().and_then(|h| u32::from_str_radix(h, 16).ok());
                let mut code = unit(at);
                at = (at + 4).min(inner.len());
                // Two of them are one character outside of the first 65536.
                if let Some(high @ 0xd800..0xdc00) = code
                    && inner.get(at..at + 2) == Some(b"\\u")
                    && let Some(low @ 0xdc00..0xe000) = unit(at + 2)
                {
                    code = Some(0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00));
                    at += 6;
                }
                let c = code.and_then(char::from_u32).unwrap_or(char::REPLACEMENT_CHARACTER);
                out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
            }
            c => out.push(c),
        }
        next = memchr(b'\\', inner.get(at..).unwrap_or_default());
    }
    out.extend_from_slice(inner.get(at..).unwrap_or_default());
    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// A value with everything in it. Texts stay where they are, as long as nothing in them is escaped.
#[derive(Clone, Debug, PartialEq)]
pub enum Node<'a> {
    Null,
    Bool(bool),
    Number(f64),
    Text(Cow<'a, str>),
    List(Vec<Node<'a>>),
    Object(Vec<(Cow<'a, str>, Node<'a>)>),
}

impl<'a> Node<'a> {
    /// `None` when it is no JSON, or nested too deeply.
    pub fn read(text: &'a str) -> Option<Self> {
        let mut reader = Reader { text, at: 0 };
        let out = reader.value(128)?;
        (reader.symbol() == 0).then_some(out)
    }

    pub fn get(&self, key: &str) -> Option<&Self> {
        self.object().iter().rev().find(|(k, _)| k == key).map(|(_, value)| value)
    }

    pub fn text(&self) -> Option<&str> {
        if let Self::Text(text) = self { Some(text) } else { None }
    }

    pub fn number(&self) -> Option<f64> {
        if let Self::Number(number) = self { Some(*number) } else { None }
    }

    /// Empty for everything that is no list.
    pub fn list(&self) -> &[Self] {
        if let Self::List(items) = self { items } else { &[] }
    }

    pub fn object(&self) -> &[(Cow<'a, str>, Self)] {
        if let Self::Object(items) = self { items } else { &[] }
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    #[inline]
    fn symbol(&mut self) -> u8 {
        while let Some(&c) = self.text.as_bytes().get(self.at) {
            if !matches!(c, b' ' | b'\n' | b'\r' | b'\t') {
                return c;
            }
            self.at += 1;
        }
        0
    }

    fn value(&mut self, depth: u32) -> Option<Node<'a>> {
        let close = match self.symbol() {
            b'"' => return self.string().map(Node::Text),
            b'[' => b']',
            b'{' => b'}',
            _ => {
                let end = end_of(self.text.as_bytes(), self.at).unwrap_or(self.text.len());
                let word = &self.text[std::mem::replace(&mut self.at, end)..end];
                return match word {
                    "null" => Some(Node::Null),
                    "true" => Some(Node::Bool(true)),
                    "false" => Some(Node::Bool(false)),
                    _ => word.parse().ok().map(Node::Number),
                };
            }
        };
        let depth = depth.checked_sub(1)?;
        self.at += 1;
        let (mut list, mut object) = (Vec::new(), Vec::new());
        if self.symbol() != close {
            loop {
                if close == b']' {
                    list.push(self.value(depth)?);
                } else {
                    let key = (self.symbol() == b'"').then(|| self.string())??;
                    if self.symbol() != b':' {
                        return None;
                    }
                    self.at += 1;
                    object.push((key, self.value(depth)?));
                }
                match self.symbol() {
                    b',' => self.at += 1,
                    c if c == close => break,
                    _ => return None,
                }
            }
        }
        self.at += 1;
        Some(if close == b']' { Node::List(list) } else { Node::Object(object) })
    }

    /// The string that begins here.
    fn string(&mut self) -> Option<Cow<'a, str>> {
        let bytes = self.text.as_bytes();
        let from = self.at + 1;
        let (mut at, mut escaped) = (from, None);
        loop {
            at += memchr2(b'"', b'\\', bytes.get(at..)?)?;
            if bytes[at] == b'"' {
                break;
            }
            escaped.get_or_insert(at - from);
            at += 2;
        }
        self.at = at + 1;
        let inner = self.text.get(from..at)?;
        Some(escaped.map_or(inner.into(), |first| unescape(inner.as_bytes(), first).into()))
    }
}

/// The pieces of one value after the other, in memory that is used again. For a page that reads hundreds of megabytes, making
/// a tree of each value takes longer than everything else.
#[derive(Default)]
pub struct Tape(Vec<Piece>);

#[derive(Clone, Copy)]
struct Piece {
    shape: Shape,
    /// Where it is in the text. A string is without its quotes.
    from: u32,
    to: u32,
    /// The first piece that is not in it any more.
    after: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// A number, or a word like null.
    Word,
    Text,
    Escaped,
    List,
    /// Its keys and values take turns.
    Object,
}

impl Tape {
    /// `None` when it is no JSON, or nested too deeply.
    pub fn read<'a>(&'a mut self, text: &'a [u8]) -> Option<Value<'a>> {
        self.0.clear();
        if text.len() >= u32::MAX as usize {
            return None;
        }
        let mut open: [u32; 128] = [0; 128];
        let mut depth = 0usize;
        let mut at = 0;
        // What can come next: a value, or a key in an object that has begun or goes on.
        let mut value = true;
        loop {
            at = solid(text, at)?;
            let c = text[at];
            let inside = depth.checked_sub(1).map(|i| open[i] as usize);
            if !value {
                // Between two values.
                let own = inside?;
                match c {
                    b',' => {
                        at = solid(text, at + 1)?;
                        if self.0[own].shape == Shape::Object {
                            at = self.key(text, at)?;
                        }
                        value = true;
                        continue;
                    }
                    b']' if self.0[own].shape == Shape::List => {}
                    b'}' if self.0[own].shape == Shape::Object => {}
                    _ => return None,
                }
                at += 1;
                depth -= 1;
                let count = self.0.len() as u32;
                (self.0[own].to, self.0[own].after) = (at as u32, count);
            } else {
                let own = self.0.len() as u32;
                let mut piece = Piece { shape: Shape::Word, from: at as u32, to: 0, after: own + 1 };
                match c {
                    b'"' => {
                        let (end, escaped) = string(text, at + 1)?;
                        piece = Piece { shape: if escaped { Shape::Escaped } else { Shape::Text }, from: at as u32 + 1, to: end as u32, after: own + 1 };
                        at = end + 1;
                    }
                    b'[' | b'{' => {
                        piece.shape = if c == b'[' { Shape::List } else { Shape::Object };
                        self.0.push(piece);
                        *open.get_mut(depth)? = own;
                        depth += 1;
                        at = solid(text, at + 1)?;
                        if text[at] != c + 2 {
                            if c == b'{' {
                                at = self.key(text, at)?;
                            }
                        } else {
                            value = false;
                        }
                        continue;
                    }
                    _ => {
                        let end = end_of(text, at).unwrap_or(text.len());
                        if !(matches!(&text[at..end], b"null" | b"true" | b"false") || matches!(c, b'-' | b'0'..=b'9')) {
                            return None;
                        }
                        piece.to = end as u32;
                        at = end;
                    }
                }
                self.0.push(piece);
                value = false;
            }
            if depth == 0 {
                return solid(text, at).is_none().then_some(Value { text, pieces: &self.0, at: 0 });
            }
        }
    }

    /// The key that begins here. Returns where its value can begin.
    fn key(&mut self, text: &[u8], at: usize) -> Option<usize> {
        if text[at] != b'"' {
            return None;
        }
        let (end, escaped) = string(text, at + 1)?;
        let after = self.0.len() as u32 + 1;
        self.0.push(Piece { shape: if escaped { Shape::Escaped } else { Shape::Text }, from: at as u32 + 1, to: end as u32, after });
        let at = solid(text, end + 1)?;
        (text[at] == b':').then_some(at + 1)
    }
}

/// The next character from here on that is not a space.
#[inline]
fn solid(text: &[u8], mut at: usize) -> Option<usize> {
    while matches!(text.get(at)?, b' ' | b'\n' | b'\r' | b'\t') {
        at += 1;
    }
    Some(at)
}

/// Where the string ends whose first character is here, and whether something in it is escaped.
#[inline]
fn string(text: &[u8], from: usize) -> Option<(usize, bool)> {
    let (mut at, mut escaped) = (from, false);
    loop {
        at += memchr2(b'"', b'\\', text.get(at..)?)?;
        if text[at] == b'"' {
            return Some((at, escaped));
        }
        escaped = true;
        at += 2;
    }
}

/// A value on a tape.
#[derive(Clone, Copy)]
pub struct Value<'a> {
    text: &'a [u8],
    pieces: &'a [Piece],
    at: usize,
}

impl<'a> Value<'a> {
    fn piece(self) -> Piece {
        self.pieces[self.at]
    }

    fn raw(self) -> &'a [u8] {
        &self.text[self.piece().from as usize..self.piece().to as usize]
    }

    pub fn is_list(self) -> bool {
        self.piece().shape == Shape::List
    }

    pub fn is_object(self) -> bool {
        self.piece().shape == Shape::Object
    }

    pub fn text(self) -> Option<Cow<'a, str>> {
        match self.piece().shape {
            Shape::Text => Some(String::from_utf8_lossy(self.raw())),
            Shape::Escaped => Some(unescape(self.raw(), memchr(b'\\', self.raw())?).into()),
            _ => None,
        }
    }

    /// Whether it is this text.
    pub fn is(self, text: &str) -> bool {
        match self.piece().shape {
            Shape::Text => self.raw() == text.as_bytes(),
            Shape::Escaped => self.text().is_some_and(|own| own == text),
            _ => false,
        }
    }

    pub fn number(self) -> Option<f64> {
        if self.piece().shape == Shape::Word { number(self.raw()) } else { None }
    }

    /// What is in a list, or the keys and values of an object. Nothing for everything else.
    pub fn items(self) -> impl Iterator<Item = Value<'a>> + Clone {
        let end = self.piece().after as usize;
        let mut at = self.at + 1;
        core::iter::from_fn(move || {
            let item = Value { at, ..self };
            (at < end).then(|| {
                at = item.piece().after as usize;
                item
            })
        })
    }

    /// The last value with this key, as in browsers.
    pub fn get(self, key: &str) -> Option<Self> {
        if !self.is_object() {
            return None;
        }
        let mut items = self.items();
        let mut found = None;
        while let (Some(own), Some(value)) = (items.next(), items.next()) {
            if own.is(key) {
                found = Some(value);
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        let text = r#" [null, true, -1.5e2, "a\n\"", {"tag": "li", "content": ["x", {}], "tag": "ol"}, []] "#;
        let node = Node::read(text).unwrap();
        assert_eq!(node.list()[..4], [Node::Null, Node::Bool(true), Node::Number(-150.0), Node::Text("a\n\"".into())]);
        assert_eq!(node.list()[4].get("tag").unwrap().text(), Some("ol"), "the last one counts, as in browsers");
        assert_eq!(node.list()[4].get("content").unwrap().list(), [Node::Text("x".into()), Node::Object(Vec::new())]);
        assert_eq!(node.list()[5], Node::List(Vec::new()));
        for wrong in ["", "[", "[1", "[1,]", "{\"a\"}", "{\"a\":}", "{1:2}", "\"a", "nul", "1 2", "[1 2]"] {
            assert_eq!(Node::read(wrong), None, "{wrong}");
        }
        assert_eq!(Node::read(&"[".repeat(100_000)), None);
    }

    /// A tape says the same as a tree.
    #[test]
    fn tapes() {
        fn tree(value: Value<'_>) -> Node<'static> {
            match value.piece().shape {
                Shape::Word if value.raw() == b"null" => Node::Null,
                Shape::Word => value.number().map_or(Node::Bool(value.raw() == b"true"), Node::Number),
                Shape::Text | Shape::Escaped => Node::Text(value.text().unwrap().into_owned().into()),
                Shape::List => Node::List(value.items().map(tree).collect()),
                Shape::Object => {
                    let items: Vec<_> = value.items().collect();
                    Node::Object(items.chunks(2).map(|i| (i[0].text().unwrap().into_owned().into(), tree(i[1]))).collect())
                }
            }
        }
        let mut tape = Tape::default();
        for text in [r#" [null, true, -1.5e2, "a\n\"", {"tag": "li", "content": ["x", {}], "tag": "ol"}, []] "#, "12", " \"x\"", "[[],[[]],{\"a\":{\"b\":[1,2]}}]", "{}"] {
            assert_eq!(Some(tree(tape.read(text.as_bytes()).unwrap())), Node::read(text), "{text}");
        }
        let value = tape.read(br#"{"tag": "li", "a\tb": [1, [2, 3], 4], "tag": "ol"}"#).unwrap();
        assert!(value.get("tag").unwrap().is("ol") && value.get("content").is_none() && value.get("a\tb").unwrap().is_list());
        assert_eq!(value.get("a\tb").unwrap().items().map(|v| v.items().count()).collect::<Vec<_>>(), [0, 2, 0]);
        for wrong in ["", "[", "[1", "[1,]", "{\"a\"}", "{\"a\":}", "{\"a\":1,}", "{1:2}", "\"a", "nul", "1 2", "[1 2]", "[1}", "{\"a\":1]", "]", ",", "[,1]"] {
            assert!(tape.read(wrong.as_bytes()).is_none(), "{wrong}");
        }
        assert!(tape.read("[".repeat(100_000).as_bytes()).is_none());
    }

    fn rows(text: &str) -> Result<Vec<Vec<String>>> {
        let mut rows = Rows::new(text.as_bytes())?;
        let (mut fields, mut out) = (Vec::new(), Vec::new());
        while rows.next(&mut fields)? {
            out.push(fields.iter().map(|f| String::from_utf8_lossy(f).into_owned()).collect());
        }
        Ok(out)
    }

    #[test]
    fn rows_and_their_fields() {
        assert_eq!(rows("[]").unwrap(), Vec::<Vec<String>>::new());
        assert_eq!(rows(" [ [\"a\", 1 ,null,[\"]\", {\"x\": \"}\\\"]\"}] ] , [] ]").unwrap(), [vec!["\"a\"", "1", "null", "[\"]\", {\"x\": \"}\\\"]\"}]"], vec![]]);
        for wrong in ["", "{}", "[[1", "[[1]", "[[1 2]]", "[[\"a]]", "[1]", "[[[1]]"] {
            assert!(rows(wrong).is_err(), "{wrong}");
        }
    }

    /// Values whose strings, backslashes and brackets fall on every place of a piece of 64 characters.
    #[test]
    fn nested_values_end_where_they_should() {
        for shift in 0..140 {
            for inside in [r#"\\"#, r#"\""#, r#"\\\""#, r#"]}"#, r#"\\\\"#, "漢字", r#"\u005d"#] {
                let value = format!("[\"{}{inside}\",{{\"a\":[[],{{}}]}}]", "x".repeat(shift));
                for rest in ["", "]", ",[\"\\\"]"] {
                    let text = format!(" {value}{rest}");
                    assert_eq!(end_of(text.as_bytes(), 1), Some(1 + value.len()), "{text}");
                }
                assert_eq!(end_of(&value.as_bytes()[..value.len() - 1], 0), None);
            }
        }
    }

    #[test]
    fn marks_are_where_the_characters_are() {
        // Every character once, so that nothing counts as something else.
        let all: Vec<u8> = (0..=255).collect();
        for block in all.chunks(STEP) {
            let block: &[u8; STEP] = block.try_into().unwrap();
            let by = |f: fn(u8) -> bool| block.iter().enumerate().fold(0u64, |sum, (i, &c)| sum | (f(c) as u64) << i);
            let right = (by(|c| c == b'"'), by(|c| c == b'\\'), by(|c| c == b'[' || c == b'{'), by(|c| c == b']' || c == b'}'));
            assert_eq!((marks(block), portable(block)), (right, right));
        }
    }

    #[test]
    fn strings() {
        assert_eq!(text(r#""食べる""#.as_bytes()), "食べる");
        assert_eq!(text(br#""a\n\t\"\\\/\u98df\ud842\udfb7\ud842x""#), "a\n\t\"\\/食𠮷\u{fffd}x");
        assert_eq!(text(b"null"), "");
        assert_eq!(text(b"12"), "");
        assert_eq!((anything(b"12"), anything(b"null"), anything(b"\"12\"")), ("12".into(), "".into(), "12".into()));
        assert_eq!((number(b"-12.5"), number(b"1e3"), number(b"null")), (Some(-12.5), Some(1000.0), None));
    }
}
