//! Reads subtitle files: SubRip, WebVTT and Advanced SubStation Alpha. mpv lists the lines of a
//! subtitle since version 0.42. For older ones this reads the file that mpv was given.

use anyhow::{Context, Result, bail};
use std::time::Duration;

/// Start and end in seconds, and the text without formatting.
pub type Lines = Vec<(f64, f64, String)>;

/// `place` is what mpv calls the track's file: a path or an address.
pub async fn read(http: &reqwest::Client, place: &str) -> Result<Lines> {
    let data = if place.starts_with("http://") || place.starts_with("https://") {
        let answer = http.get(place).timeout(Duration::from_secs(20)).send().await?.error_for_status()?;
        answer.bytes().await?.to_vec()
    } else {
        tokio::fs::read(place.strip_prefix("file://").unwrap_or(place)).await?
    };
    parse(&decode(&data)?)
}

fn decode(data: &[u8]) -> Result<String> {
    let wide = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|b| read(*b)).collect();
        String::from_utf16(&units).context("the subtitle is not readable text")
    };
    match data {
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] | rest => String::from_utf8(rest.to_vec()).context("the subtitle has an old text encoding"),
    }
}

pub fn parse(text: &str) -> Result<Lines> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = if text.lines().any(|l| l.trim() == "[Events]") { substation(&text) } else { subrip(&text) };
    lines.retain(|l| !l.2.trim().is_empty());
    if lines.is_empty() {
        bail!("the subtitle has no lines, or a format that is not known");
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(lines)
}

/// Hours, minutes and seconds. Hours can be missing, and the fraction starts with a comma or a point.
fn time(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").split(':').try_fold(0.0, |all, part| Some(all * 60.0 + part.trim().parse::<f64>().ok()?))
}

/// SubRip and WebVTT: a line with two times, then the text up to an empty line.
fn subrip(text: &str) -> Lines {
    let web = text.trim_start().starts_with("WEBVTT");
    let mut out = Lines::new();
    let mut rows = text.lines();
    while let Some(row) = rows.next() {
        let Some((start, rest)) = row.split_once("-->") else { continue };
        // WebVTT has settings after the second time.
        let (Some(start), Some(end)) = (time(start), rest.split_whitespace().next().and_then(time)) else {
            continue;
        };
        let body: Vec<&str> = rows.by_ref().take_while(|r| !r.trim().is_empty()).collect();
        let mut body = without_tags(&without_overrides(&body.join("\n")));
        if web {
            for (code, sign) in [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&lrm;", ""), ("&rlm;", ""), ("&amp;", "&")] {
                body = body.replace(code, sign);
            }
        }
        out.push((start, end, body));
    }
    out
}

/// The `Format:` row of the events tells which column is what. The text is the last one and may have commas.
fn substation(text: &str) -> Lines {
    let mut out = Lines::new();
    let (mut columns, mut inside) = (Vec::new(), false);
    for row in text.lines().map(str::trim) {
        if row.starts_with('[') {
            inside = row == "[Events]";
        } else if let (true, Some(names)) = (inside, row.strip_prefix("Format:")) {
            columns = names.split(',').map(|n| n.trim().to_lowercase()).collect();
        } else if let (true, Some(event)) = (inside, row.strip_prefix("Dialogue:")) {
            let values: Vec<&str> = event.splitn(columns.len().max(1), ',').collect();
            let value = |name: &str| columns.iter().position(|c| c == name).and_then(|i| values.get(i));
            if let (Some(start), Some(end), Some(text)) = (value("start").and_then(|t| time(t)), value("end").and_then(|t| time(t)), value("text")) {
                out.push((start, end, without_overrides(text).replace("\\N", "\n").replace("\\n", " ").replace("\\h", " ")));
            }
        }
    }
    out
}

/// Cuts `{\...}` out, and the shapes that some of them draw.
fn without_overrides(text: &str) -> String {
    let (mut out, mut rest, mut draws) = (String::new(), text, false);
    while let Some((before, (block, after))) = rest.split_once('{').and_then(|(b, r)| Some((b, r.split_once('}')?))) {
        if !draws {
            out.push_str(before);
        }
        if !block.starts_with('\\') && !block.is_empty() {
            // Only text in brackets.
            out.push_str(&format!("{{{block}}}"));
        }
        for tag in block.split('\\') {
            if let Some(Ok(scale)) = tag.strip_prefix('p').map(|n| n.trim().parse::<u32>()) {
                draws = scale > 0;
            }
        }
        rest = after;
    }
    if !draws {
        out.push_str(rest);
    }
    out
}

/// Cuts `<i>` and the like out. A lone `<` stays.
fn without_tags(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(at) = rest.find('<') {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let is_tag = from[1..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '/');
        match from.find('>') {
            Some(end) if is_tag => rest = &from[end + 1..],
            _ => {
                out.push('<');
                rest = &from[1..];
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: f64, end: f64, text: &str) -> (f64, f64, String) {
        (start, end, text.into())
    }

    #[test]
    fn subrip_files() {
        let text = "\u{FEFF}1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>昨日は</i>\r\n{\\an8}友達と\r\n\r\n2\r\n01:02:03,040 --> 01:02:04,000\r\n3 < 4 {x}\r\n\r\n3\r\n00:00:09,000 --> 00:00:10,000\r\n\r\n";
        let lines = parse(&decode(text.as_bytes()).unwrap()).unwrap();
        assert_eq!(lines, [line(1.5, 3.0, "昨日は\n友達と"), line(3723.04, 3724.0, "3 < 4 {x}")]);
        let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain(text[3..].encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(parse(&decode(&wide).unwrap()).unwrap(), lines);
    }

    #[test]
    fn webvtt_files() {
        let text = "WEBVTT - some title\n\nNOTE x\n\nfirst\n00:01.000 --> 00:02.500 line:90% align:center\n<c.yellow>R&amp;D</c>\n<00:01.500>二\n";
        assert_eq!(parse(text).unwrap(), [line(1.0, 2.5, "R&D\n二")]);
    }

    #[test]
    fn substation_files() {
        let text = "[Script Info]\nTitle: x\n[V4+ Styles]\nFormat: Name, Fontname\n[Events]\nFormat: Layer, Start, End, Style, Text\n\
                    Dialogue: 0,0:00:05.00,0:00:06.10,Default,{\\an8\\pos(1,2)}食べる、{\\i1}ね\\Nはい, そう\n\
                    Comment: 0,0:00:01.00,0:00:02.00,Default,no\nDialogue: 0,0:00:02.00,0:00:03.00,Default,{\\p1}m 0 0 l 1 1{\\p0}\n";
        assert_eq!(parse(text).unwrap(), [line(5.0, 6.1, "食べる、ね\nはい, そう")]);
        assert!(parse("just text").is_err());
        assert!(decode(b"\x83\x6e").is_err());
    }
}
