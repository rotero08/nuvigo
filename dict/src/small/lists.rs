//! Dictionaries that say one thing about each word: names, how often it is used, and its accent.

use super::entry::{like, text_of};
use super::merge::{Merge, about};
use super::part::{Head, Order, Part};
use super::text::{hiragana, odd, push_number, trim};
use crate::json::{Rows, Tape, Value, text};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use anyhow::Result;

/// How many words the short list of common ones has at most, which the TV keeps in its memory.
const COMMON: u64 = 30000;
const NAMES: [(&str, &str); 18] = [
    ("surname", "surname"), ("fem", "female name"), ("masc", "male name"), ("given", "given name"), ("place", "place"), ("person", "person"),
    ("station", "station"), ("company", "company"), ("organization", "organization"), ("product", "product"), ("work", "title of a work"),
    ("char", "character"), ("unclass", "name"), ("myth", "myth"), ("group", "group"), ("serv", "service"), ("ship", "ship"), ("obj", "thing"),
];

/// A cell is what is said about a name.
pub fn names(mut rows: Rows<'_>, part: &mut Part) -> Result<()> {
    let (mut fields, mut tape) = (Vec::new(), Tape::default());
    while rows.next(&mut fields)? {
        let field = |i: usize| fields.get(i).copied().unwrap_or_default();
        let expression = text(field(0));
        let Some(glossary) = tape.read(field(5)) else { continue };
        if odd(&expression) {
            continue;
        }
        let mut line = String::new();
        for (i, node) in like(glossary).into_iter().take(3).enumerate() {
            line.push_str(if i > 0 { ", " } else { "" });
            text_of(node, &mut line);
        }
        line.push('|');
        line.push_str(text(field(2)).split(' ').find_map(|t| NAMES.iter().find(|(tag, _)| *tag == t)).map_or("name", |(_, kind)| kind));
        part.cell(expression.as_bytes(), &[line.replace(['\t', '\n'], " ").as_bytes()], &[], 0, 0);
    }
    Ok(())
}

pub struct Names;

impl Merge for Names {
    fn line(&self, _: usize, order: &Order, cells: &[Head], out: &mut Vec<u8>) -> usize {
        let mut said: Vec<&[u8]> = Vec::new();
        for head in cells {
            let line = order.cell(head).0.before;
            if said.len() < 3 && !said.contains(&line) {
                if !said.is_empty() {
                    out.push(b'\t');
                }
                out.extend_from_slice(line);
                said.push(line);
            }
        }
        1
    }

    fn about(&self, lines: usize) -> String {
        about("names", lines, r#","language":"names""#)
    }
}

// ---- How often a word is used ----

/// A number as JavaScript reads it from a text.
fn number_in(text: &str) -> Option<f64> {
    let text = trim(text);
    if text.is_empty() { Some(0.0) } else { text.parse().ok() }
}

/// A cell is the reading, which is empty when it is the word itself, and the number. Its mark says whether that is for
/// writing the word in kana.
pub fn frequency(mut rows: Rows<'_>, part: &mut Part) -> Result<()> {
    let (mut fields, mut tape) = (Vec::new(), Tape::default());
    while rows.next(&mut fields)? {
        let field = |i: usize| fields.get(i).copied().unwrap_or_default();
        let expression = text(field(0));
        if text(field(1)) != "freq" || odd(&expression) {
            continue;
        }
        let Some(data) = tape.read(field(2)) else { continue };
        let value = data.get("frequency").unwrap_or(data);
        let said = |value: Value<'_>| value.text().map(|text| text.contains('㋕'));
        let (number, kana) = if value.is_object() {
            let own = value.get("value");
            let number = own.and_then(|own| own.number().or_else(|| number_in(&own.text()?)));
            (number, value.get("displayValue").filter(|v| !v.is_null()).or(own).and_then(said))
        } else if let Some(text) = value.text() {
            // The first number in it.
            let from = text.trim_start_matches(|c: char| !c.is_ascii_digit());
            (from[..from.len() - from.trim_start_matches(|c: char| c.is_ascii_digit()).len()].parse().ok(), said(value))
        } else {
            (value.number(), None)
        };
        let Some(number) = number.filter(|n| n.is_finite()) else { continue };
        let reading = data.get("reading").and_then(Value::text).filter(|r| !r.is_empty());
        let reading = hiragana(reading.as_deref().unwrap_or(&expression));
        let reading = if reading == expression { &[] } else { reading.as_bytes() };
        part.cell(expression.as_bytes(), &[reading], &[&number.to_le_bytes()], 0, kana.unwrap_or(false) as u16);
    }
    Ok(())
}

pub struct Frequency {
    pub highest: bool,
}

impl Merge for Frequency {
    fn line(&self, list: usize, order: &Order, cells: &[Head], out: &mut Vec<u8>) -> usize {
        // By reading: the number for it, and the one for writing it in kana.
        let mut found: Vec<(&[u8], [i64; 2])> = Vec::new();
        for head in cells {
            let (cell, _) = order.cell(head);
            let reading = cell.before;
            let number = f64::from_le_bytes(*cell.after.first_chunk().expect("eight bytes"));
            let at = found.iter().position(|(own, _)| *own == reading).unwrap_or_else(|| {
                found.push((reading, [0, 0]));
                found.len() - 1
            });
            let slot = &mut found[at].1[cell.mark as usize];
            if *slot == 0 || (if self.highest { number > *slot as f64 } else { number < *slot as f64 }) {
                *slot = number as i64;
            }
        }
        if list > 0 {
            let common = |n: i64| n != 0 && n <= COMMON as i64;
            found.retain(|(_, numbers)| numbers.iter().any(|n| common(*n)));
        }
        for (i, (reading, numbers)) in found.iter().enumerate() {
            if i > 0 {
                out.push(b'\t');
            }
            out.extend_from_slice(reading);
            let last = numbers.iter().rposition(|n| *n != 0).map_or(0, |at| at + 1);
            for number in &numbers[..last] {
                out.push(b'|');
                if *number < 0 {
                    out.push(b'-');
                }
                if *number != 0 {
                    push_number(out, number.unsigned_abs());
                }
            }
        }
        found.len()
    }

    fn about(&self, lines: usize) -> String {
        about("frequency", lines, &format!(r#","highest":{}"#, self.highest))
    }
}

// ---- Accents ----

/// A cell is the reading, which is empty when it is the word itself, and the places where the voice falls.
pub fn pitch(mut rows: Rows<'_>, part: &mut Part) -> Result<()> {
    let (mut fields, mut tape) = (Vec::new(), Tape::default());
    while rows.next(&mut fields)? {
        let field = |i: usize| fields.get(i).copied().unwrap_or_default();
        let expression = text(field(0));
        if text(field(1)) != "pitch" || odd(&expression) {
            continue;
        }
        let Some(data) = tape.read(field(2)) else { continue };
        let reading = data.get("reading").and_then(Value::text).filter(|r| !r.is_empty());
        let reading = hiragana(reading.as_deref().unwrap_or(&expression));
        let mut places = String::new();
        for place in data.get("pitches").into_iter().flat_map(Value::items) {
            // A newer way to say it is by letters, which is left out.
            if let Some(number) = place.get("position").and_then(Value::number)
                && number as i64 as f64 == number
            {
                places.push_str(if places.is_empty() { "" } else { " " });
                places.push_str(&format!("{}", number as i64));
            }
        }
        let reading = if reading == expression { &[] } else { reading.as_bytes() };
        part.cell(expression.as_bytes(), &[reading], &[places.as_bytes()], 0, 0);
    }
    Ok(())
}

pub struct Pitch;

impl Merge for Pitch {
    fn line(&self, _: usize, order: &Order, cells: &[Head], out: &mut Vec<u8>) -> usize {
        let mut found: Vec<(&[u8], Vec<&[u8]>)> = Vec::new();
        for head in cells {
            let (cell, _) = order.cell(head);
            let (reading, places) = (cell.before, cell.after);
            let at = found.iter().position(|(own, _)| *own == reading).unwrap_or_else(|| {
                found.push((reading, Vec::new()));
                found.len() - 1
            });
            for place in places.split(|c| *c == b' ').filter(|p| !p.is_empty()) {
                if !found[at].1.contains(&place) {
                    found[at].1.push(place);
                }
            }
        }
        found.retain(|(_, places)| !places.is_empty());
        for (i, (reading, places)) in found.iter().enumerate() {
            if i > 0 {
                out.push(b'\t');
            }
            out.extend_from_slice(reading);
            for (i, place) in places.iter().enumerate() {
                out.push(if i > 0 { b' ' } else { b'|' });
                out.extend_from_slice(place);
            }
        }
        !found.is_empty() as usize
    }

    fn about(&self, lines: usize) -> String {
        about("pitch", lines, "")
    }
}
