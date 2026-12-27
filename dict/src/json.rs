//! Cuts the rows of a bank into their fields without reading what is inside of them, and reads single values.

use crate::units;
use alloc::borrow::Cow;
use alloc::string::String;
use alloc::vec::Vec;
use anyhow::{Result, bail};
use memchr::{memchr, memchr2};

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
        self.next_with(fields, |_, text, at| end_of_nested(text, at))
    }

    /// The same, but a field that is a list or an object is read by `nested`, which returns where it ends. It gets the
    /// fields before it. So nobody has to look for that end first.
    #[inline]
    pub fn next_with(&mut self, fields: &mut Vec<&'a [u8]>, mut nested: impl FnMut(&[&'a [u8]], &'a [u8], usize) -> Option<usize>) -> Result<bool> {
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
                let end = match self.symbol() {
                    b'[' | b'{' => nested(fields, self.text, self.at),
                    _ => end_of(self.text, self.at),
                };
                let Some(end) = end else { bail!("it ends in the middle") };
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

/// Finds values that came just before. The rows of a word often repeat an entry for each of its spellings.
pub struct Recent<'a, T> {
    last: [(&'a [u8], T); 8],
    next: usize,
}

impl<T: Copy + Default> Default for Recent<'_, T> {
    fn default() -> Self {
        Self { last: [(b"", T::default()); 8], next: 0 }
    }
}

impl<'a, T: Copy> Recent<'a, T> {
    /// What was kept for the same value, when it stands here again, and where that ends. Something that ends with its
    /// bracket cannot be the beginning of anything longer.
    #[inline]
    pub fn find(&self, text: &[u8], at: usize) -> Option<(usize, T)> {
        self.last.iter().find_map(|(own, kept)| {
            // They all begin the same way, and another one is hardly ever as long. So the end is looked at first.
            let end = own.last_chunk::<8>().zip(text.get(at..at + own.len()));
            end.filter(|(end, here)| here.ends_with(*end) && here == own).map(|_| (at + own.len(), *kept))
        })
    }

    pub fn keep(&mut self, value: &'a [u8], kept: T) {
        self.last[self.next] = (value, kept);
        self.next = (self.next + 1) % self.last.len();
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
    use core::arch::x86_64::*;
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
    use core::arch::aarch64::*;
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

/// Goes through a text 64 characters at a time, and knows what is in its strings.
#[derive(Default)]
struct Strings {
    /// All bits when a string goes on from the block before.
    inside: u64,
    /// The first character has a backslash before it.
    escaped: bool,
}

impl Strings {
    /// For the next block: the quotes that begin or end a string, all backslashes, and the brackets outside of strings.
    #[inline(always)]
    fn next(&mut self, block: &[u8; STEP]) -> Marks {
        let (mut quotes, slashes, opens, closes) = marks(block);
        if slashes != 0 || self.escaped {
            // Backslashes are rare, so this takes one after the other.
            let mut taken = self.escaped as u64;
            let mut left = slashes & !taken;
            self.escaped = false;
            while left != 0 {
                let place = left.trailing_zeros();
                if place == 63 {
                    self.escaped = true;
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
        strings ^= self.inside;
        self.inside = ((strings as i64) >> 63) as u64;
        (quotes, slashes, opens & !strings, closes & !strings)
    }
}

/// The 64 characters from here on. After the end of the text come spaces, in memory that the caller has.
#[inline(always)]
fn block<'a>(text: &'a [u8], at: usize, last: &'a mut [u8; STEP]) -> Option<&'a [u8; STEP]> {
    let rest = text.get(at..).filter(|r| !r.is_empty())?;
    Some(match rest.first_chunk() {
        Some(block) => block,
        None => {
            *last = [b' '; STEP];
            last[..rest.len()].copy_from_slice(rest);
            last
        }
    })
}

/// Counts brackets, but not those in strings.
fn end_of_nested(text: &[u8], start: usize) -> Option<usize> {
    let (mut strings, mut last) = (Strings::default(), [0; STEP]);
    let mut depth = 0u32;
    let mut at = start;
    loop {
        let (_, _, opens, closes) = strings.next(block(text, at, &mut last)?);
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
                        return Some(at + place as usize + 1);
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
    core::str::from_utf8(field).ok()?.parse().ok()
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
                let unit = |at: usize| core::str::from_utf8(inner.get(at..at + 4)?).ok().and_then(|h| u32::from_str_radix(h, 16).ok());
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
                let word = &self.text[core::mem::replace(&mut self.at, end)..end];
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
    /// When it is a key.
    key: Key,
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

/// Keys that are asked for in every part of a page, so each is compared only once.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Other,
    Tag,
    Data,
    Content,
    Name,
    Pixiv,
    Cccedict,
}

impl Key {
    #[inline]
    fn of(text: &[u8]) -> Self {
        match text {
            b"tag" => Self::Tag,
            b"data" => Self::Data,
            b"content" => Self::Content,
            b"name" => Self::Name,
            b"pixiv" => Self::Pixiv,
            b"cccedict" => Self::Cccedict,
            _ => Self::Other,
        }
    }
}

/// What can come next while a tape is read.
#[derive(Clone, Copy, PartialEq)]
enum Next {
    Value,
    /// A value, or the end of the list.
    First,
    Key,
    /// A key, or the end of the object.
    FirstKey,
    Colon,
    /// A comma, or the end of what is open.
    Comma,
}

impl Tape {
    /// A field with nothing around it. `None` when it is no JSON, or nested too deeply.
    pub fn read<'a>(&'a mut self, text: &'a [u8]) -> Option<Value<'a>> {
        let end = self.fill(text, 0)?;
        (end == text.len()).then(|| self.value(text))
    }

    /// What was read by `fill` from the same text.
    pub fn value<'a>(&'a self, text: &'a [u8]) -> Value<'a> {
        Value { text, pieces: &self.0, at: 0 }
    }

    /// Reads the value that begins here, and returns where it ends. It only looks at quotes and brackets, which are
    /// found many at a time, and at the few characters between them.
    pub fn fill(&mut self, text: &[u8], start: usize) -> Option<usize> {
        const NONE: usize = usize::MAX;
        self.0.clear();
        if text.len() >= u32::MAX as usize {
            return None;
        }
        if !matches!(text.get(start)?, b'[' | b'{') {
            if text[start] == b'"' {
                let end = end_of_string(text, start)?;
                self.string(text, start + 1, end - 1, Key::Other, true);
                return Some(end);
            }
            let end = end_of(text, start).unwrap_or(text.len());
            return self.between(text, start, end, Next::Value, false).filter(|_| self.0.len() == 1).map(|_| end);
        }
        let (mut strings, mut last) = (Strings::default(), [0; STEP]);
        let mut open = [0u32; 128];
        let (mut depth, mut object) = (0, false); // what is open, and whether the innermost one is an object
        let mut next = Next::Value;
        let mut from = start; // where the last piece ended
        let mut quote = NONE; // where the string begins that has not ended yet
        let mut slash = 0; // the place after the last backslash
        let mut at = start;
        loop {
            let (quotes, slashes, opens, closes) = strings.next(block(text, at, &mut last)?);
            let mut all = quotes | opens | closes;
            while all != 0 {
                let place = at + all.trailing_zeros() as usize;
                all &= all - 1;
                if quote != NONE {
                    let key = matches!(next, Next::Key | Next::FirstKey);
                    let name = if key { Key::of(&text[quote + 1..place]) } else { Key::Other };
                    self.string(text, quote + 1, place, name, slashes != 0 || slash > quote);
                    next = if key { Next::Colon } else { Next::Comma };
                    (from, quote) = (place + 1, NONE);
                    continue;
                }
                if place != from {
                    // Nearly always it is one comma or colon, and some write a space after it.
                    let usual = place == from + 1 || (place == from + 2 && text[from + 1] == b' ');
                    next = match (text[from], next) {
                        (b',', Next::Comma) if usual => if object { Next::Key } else { Next::Value },
                        (b':', Next::Colon) if usual => Next::Value,
                        _ => self.between(text, from, place, next, object)?,
                    };
                }
                from = place + 1;
                match text[place] {
                    b'"' if !matches!(next, Next::Colon | Next::Comma) => quote = place,
                    c @ (b'[' | b'{') if matches!(next, Next::Value | Next::First) => {
                        let own = self.0.len() as u32;
                        *open.get_mut(depth)? = own;
                        depth += 1;
                        object = c == b'{';
                        self.0.push(Piece { shape: if object { Shape::Object } else { Shape::List }, key: Key::Other, from: place as u32, to: 0, after: 0 });
                        next = if object { Next::FirstKey } else { Next::First };
                    }
                    c @ (b']' | b'}') if (c == b'}') == object && matches!(next, Next::Comma | Next::First | Next::FirstKey) => {
                        depth -= 1;
                        let count = self.0.len() as u32;
                        let own = &mut self.0[open[depth] as usize];
                        (own.to, own.after) = (from as u32, count);
                        if depth == 0 {
                            return Some(from);
                        }
                        object = self.0[open[depth - 1] as usize].shape == Shape::Object;
                        next = Next::Comma;
                    }
                    _ => return None,
                }
            }
            if slashes != 0 {
                slash = at + STEP - slashes.leading_zeros() as usize;
            }
            at += STEP;
        }
    }

    /// A string without its quotes. `slashes` says whether there can be a backslash in it.
    #[inline(always)]
    fn string(&mut self, text: &[u8], from: usize, to: usize, mut key: Key, slashes: bool) {
        let mut shape = Shape::Text;
        if slashes && let Some(first) = memchr(b'\\', &text[from..to]) {
            shape = Shape::Escaped;
            key = Key::of(unescape(&text[from..to], first).as_bytes());
        }
        let after = self.0.len() as u32 + 1;
        self.0.push(Piece { shape, key, from: from as u32, to: to as u32, after });
    }

    /// Reads what has no quotes and brackets: commas and colons, spaces, numbers, and words like null.
    fn between(&mut self, text: &[u8], mut at: usize, end: usize, mut next: Next, object: bool) -> Option<Next> {
        while at < end {
            let mut to = at + 1;
            match (text[at], next) {
                (b' ' | b'\n' | b'\r' | b'\t', _) => {}
                (b',', Next::Comma) => next = if object { Next::Key } else { Next::Value },
                (b':', Next::Colon) => next = Next::Value,
                (c, Next::Value | Next::First) => {
                    to = at + text[at..end].iter().position(|c| matches!(c, b',' | b':' | b' ' | b'\n' | b'\r' | b'\t')).unwrap_or(end - at);
                    if !matches!(c, b'-' | b'0'..=b'9') && !matches!(&text[at..to], b"null" | b"true" | b"false") {
                        return None;
                    }
                    let after = self.0.len() as u32 + 1;
                    self.0.push(Piece { shape: Shape::Word, key: Key::Other, from: at as u32, to: to as u32, after });
                    next = Next::Comma;
                }
                _ => return None,
            }
            at = to;
        }
        Some(next)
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
    #[inline]
    fn piece(self) -> Piece {
        self.pieces[self.at]
    }

    #[inline]
    fn raw(self) -> &'a [u8] {
        &self.text[self.piece().from as usize..self.piece().to as usize]
    }

    #[inline]
    pub fn is_list(self) -> bool {
        self.piece().shape == Shape::List
    }

    #[inline]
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

    /// Whether there is nothing in its place.
    #[inline]
    pub fn is_null(self) -> bool {
        self.piece().shape == Shape::Word && self.raw() == b"null"
    }

    /// Whether it is this text.
    #[inline]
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

    /// The keys and values of an object. Nothing for everything else.
    #[inline]
    pub fn fields(self) -> impl Iterator<Item = (Key, Value<'a>)> {
        let end = if self.is_object() { self.piece().after as usize } else { 0 };
        let mut at = self.at + 1;
        core::iter::from_fn(move || {
            (at < end).then(|| {
                let (key, value) = (self.pieces[at].key, Value { at: at + 1, ..self });
                at = value.piece().after as usize;
                (key, value)
            })
        })
    }

    /// How long it is when JavaScript writes it, in its own units.
    pub fn written(self) -> usize {
        let end = self.piece().after as usize;
        // Every value but this one has a comma or a colon before it, except for the first ones in their list or object.
        let mut out = end - self.at - 1;
        for (at, piece) in (self.at..end).zip(&self.pieces[self.at..end]) {
            let raw = &self.text[piece.from as usize..piece.to as usize];
            let escaped = |c| match c {
                '"' | '\\' | '\u{8}'..='\n' | '\u{c}' | '\r' => 2,
                '\0'..' ' => 6,
                c => c.len_utf16(),
            };
            out += match piece.shape {
                Shape::Text => 2 + units(raw),
                Shape::Escaped => 2 + unescape(raw, memchr(b'\\', raw).unwrap_or(0)).chars().map(escaped).sum::<usize>(),
                Shape::List | Shape::Object => 2 - (piece.after as usize > at + 1) as usize,
                Shape::Word => raw.len(),
            };
        }
        out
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
    use alloc::vec;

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
            assert_eq!(Some(tree(tape.read(text.trim().as_bytes()).unwrap())), Node::read(text), "{text}");
        }
        let value = tape.read(br#"{"tag": "li", "a\tb": [1, [2, 3], 4], "tag": "ol"}"#).unwrap();
        assert!(value.get("tag").unwrap().is("ol") && value.get("content").is_none() && value.get("a\tb").unwrap().is_list());
        assert_eq!(value.get("a\tb").unwrap().items().map(|v| v.items().count()).collect::<Vec<_>>(), [0, 2, 0]);
        for (text, written) in [("[]", 2), ("[ 1, [], {} ]", 9), (r#"{"a": [null, "x\/y"], "食": "\n\u0041\u0001"}"#, 34)] {
            assert_eq!(tape.read(text.as_bytes()).unwrap().written(), written, "{text}");
        }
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
    fn repeated_values() {
        let text = br#"["a value", 1], ["a value", 1], ["another value"], ["a value", 1, 2], ["a value", 1]"#;
        let mut recent = Recent::default();
        assert_eq!(recent.find(text, 0), None);
        recent.keep(&text[..14], 7);
        assert_eq!([16, 32, 51, 70].map(|at| recent.find(text, at)), [Some((30, 7)), None, None, Some((84, 7))]);
        assert_eq!(recent.find(&text[..29], 16), None);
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
