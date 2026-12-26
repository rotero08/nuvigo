//! Turns a word or kanji and the moment it was seen at into the fields of an Anki note.
//! Marker names and output are the ones that card templates for Yomitan and Memento expect.

use crate::config::{AnkiProfile, CardModel, Media as MediaSettings};
use crate::dict::glossary::{self, Media, escape};
use crate::dict::search::{Definition, Frequency, Kanji, Library, Pitch, Tag, Term, leading_number};
use crate::dict::text;
use crate::media::{ClipOptions, VideoOptions};
use crate::player::Slot;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

/// What was on screen when the word was looked up.
#[derive(Clone, Debug, Default)]
pub struct Moment {
    pub show: String,
    pub episode: String,
    /// The subtitle that the sentence is from. The other one has its translation.
    pub slot: Slot,
    pub sentence: String,
    pub sentence2: String,
    /// The part of the sentence that was looked up, in characters.
    pub at: usize,
    pub length: usize,
    /// Where the text begins that was searched, which the places of the words are counted from.
    pub from: usize,
    /// Start and end of the line, in seconds of the video.
    pub time: Option<(f64, f64)>,
    /// Lines selected in the subtitle list.
    pub context: String,
    pub context2: String,
    pub context_time: Option<(f64, f64)>,
    pub position: Option<f64>,
    pub clipboard: String,
}

pub enum Subject<'a> {
    Term {
        term: &'a Term,
        /// The definitions that were ticked.
        definitions: Vec<&'a Definition>,
        /// Put the reading where the word would be: for words normally written in kana.
        kana: bool,
        selection: &'a [String],
    },
    Kanji(&'a Kanji),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Capture {
    WordAudio,
    Clip(ClipOptions),
    Screenshot { subtitles: bool, max_width: Option<u32>, max_height: Option<u32>, keep_ratio: bool },
}

/// A picture of a dictionary that a definition on the card uses.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub name: String,
    pub dictionary: String,
    pub path: String,
}

#[derive(Default)]
pub struct Draft {
    pub fields: BTreeMap<String, String>,
    /// Things to record, in the order of their placeholders.
    pub captures: Vec<Capture>,
    pub pictures: Vec<Picture>,
    pub problems: Vec<String>,
}

/// Stands for capture number `i` in a field until the file has a name.
pub fn placeholder(i: usize) -> String {
    format!("\u{E000}{i}\u{E001}")
}

struct Marker<'a> {
    name: &'a str,
    args: HashMap<&'a str, &'a str>,
}

impl Marker<'_> {
    fn flag(&self, key: &str, default: bool) -> bool {
        self.args.get(key).map_or(default, |v| !matches!(*v, "" | "0" | "false" | "no"))
    }

    fn number<T: std::str::FromStr>(&self, key: &str) -> Option<T> {
        self.args.get(key).and_then(|v| v.parse().ok())
    }
}

/// `{name:key=value,key=value|other}`. The alternatives are tried until one gives something.
fn markers(inside: &str) -> Vec<Marker<'_>> {
    inside
        .split('|')
        .map(|part| {
            let (name, args) = part.split_once(':').unwrap_or((part, ""));
            let args = args.split(',').filter_map(|a| a.split_once('=')).map(|(k, v)| (k.trim(), v.trim())).collect();
            Marker { name: name.trim(), args }
        })
        .collect()
}

pub struct Builder<'a> {
    pub library: &'a Library,
    pub profile: &'a AnkiProfile,
    pub media: &'a MediaSettings,
    pub moment: &'a Moment,
}

impl Builder<'_> {
    pub fn build(&self, model: &CardModel, subject: &Subject) -> Draft {
        let mut draft = Draft::default();
        for (field, template) in &model.fields {
            let mut out = String::new();
            let mut rest = template.as_str();
            while let Some(open) = rest.find('{') {
                let Some(close) = rest[open..].find('}').map(|c| open + c) else { break };
                out.push_str(&rest[..open]);
                let mut known = false;
                for marker in markers(&rest[open + 1..close]) {
                    if let Some(text) = self.marker(&marker, subject, &mut draft) {
                        known = true;
                        if !text.is_empty() {
                            out.push_str(&text);
                            break;
                        }
                    }
                }
                if !known {
                    // Not one of ours: Anki sees it as it was written.
                    out.push_str(&rest[open..=close]);
                }
                rest = &rest[close + 1..];
            }
            out.push_str(rest);
            draft.fields.insert(field.clone(), out);
        }
        draft
    }

    fn lines(&self, text: &str) -> String {
        escape(text).replace('\n', &self.profile.newline)
    }

    fn capture(&self, capture: Capture, draft: &mut Draft) -> String {
        let at = draft.captures.iter().position(|c| *c == capture).unwrap_or_else(|| {
            draft.captures.push(capture);
            draft.captures.len() - 1
        });
        placeholder(at)
    }

    fn clip(&self, marker: &Marker, context: bool, video: Option<VideoOptions>, draft: &mut Draft) -> String {
        let context = context || marker.args.get("source") == Some(&"context");
        let time = if context { self.moment.context_time } else { self.moment.time };
        let Some((start, end)) = time else {
            if context && self.moment.context.is_empty() {
                return String::new();
            }
            draft.problems.push("the times of this subtitle are not known, so there is no clip".into());
            return String::new();
        };
        let loudness = marker.flag("norm", self.media.audio_normalize).then(|| marker.number("db").unwrap_or(self.media.audio_db));
        let options = ClipOptions { start: (start - self.media.audio_pad_start).max(0.0), end: end + self.media.audio_pad_end, loudness, video };
        self.capture(Capture::Clip(options), draft)
    }

    /// None for a name that is not a marker.
    fn marker(&self, marker: &Marker, subject: &Subject, draft: &mut Draft) -> Option<String> {
        let m = self.moment;
        Some(match marker.name {
            "sentence" | "subtitle" => self.lines(&m.sentence),
            "sentence-2" | "subtitle-2" => self.lines(&m.sentence2),
            "cloze-prefix" => self.lines(&m.sentence.chars().take(m.at).collect::<String>()),
            "cloze-body" => self.lines(&m.sentence.chars().skip(m.at).take(m.length).collect::<String>()),
            "cloze-suffix" => self.lines(&m.sentence.chars().skip(m.at + m.length).collect::<String>()),
            "context" => self.lines(&m.context),
            "context-2" => self.lines(&m.context2),
            "clipboard" => self.lines(&m.clipboard),
            "title" => self.lines(format!("{} {}", m.show, m.episode).trim()),
            "show" => self.lines(&m.show),
            "episode" => self.lines(&m.episode),
            "timestamp" => m.position.map(clock).unwrap_or_default(),
            "audio-media" => self.clip(marker, false, None, draft),
            "audio-context" => self.clip(marker, true, None, draft),
            "video" => {
                let video = VideoOptions { audio: marker.flag("audio", true), subtitles: marker.flag("subtitles", true) };
                self.clip(marker, false, Some(video), draft)
            }
            "screenshot" | "screenshot-video" => {
                let capture = Capture::Screenshot {
                    subtitles: marker.name == "screenshot",
                    max_width: marker.number("max-width"),
                    max_height: marker.number("max-height"),
                    keep_ratio: marker.flag("keep-ratio", true),
                };
                self.capture(capture, draft)
            }
            _ => return self.about(marker, subject, draft),
        })
    }

    fn about(&self, marker: &Marker, subject: &Subject, draft: &mut Draft) -> Option<String> {
        let frequencies = match subject {
            Subject::Term { term, .. } => &term.frequencies,
            Subject::Kanji(kanji) => &kanji.frequencies,
        };
        let whole = |n: Option<f64>, default: &str| n.map_or(default.into(), |n| format!("{}", n.floor()));
        match marker.name {
            "frequencies" => return Some(frequency_list(frequencies, marker)),
            "frequency-harmonic-rank" => return Some(whole(harmonic(frequencies), "9999999")),
            "frequency-harmonic-occurrence" => return Some(whole(harmonic(frequencies), "0")),
            "frequency-average-rank" => return Some(whole(average(frequencies), "9999999")),
            "frequency-average-occurrence" => return Some(whole(average(frequencies), "0")),
            _ => {}
        }
        match subject {
            Subject::Term { term, definitions, kana, selection } => {
                let reading = if term.reading.is_empty() { &term.expression } else { &term.reading };
                let expression = if *kana { reading } else { &term.expression };
                let ruby = || if *kana { Vec::new() } else { text::furigana(&term.expression, &term.reading) };
                Some(match marker.name {
                    "expression" => escape(expression),
                    "reading" => escape(reading),
                    "audio" => self.capture(Capture::WordAudio, draft),
                    "furigana" if *kana => escape(expression),
                    "furigana" => ruby().iter().map(ruby_html).collect(),
                    "furigana-plain" if *kana => escape(expression),
                    "furigana-plain" => plain_ruby(&ruby()),
                    "glossary" | "glossary-brief" | "glossary-compact" => {
                        let wanted: Vec<&Definition> = match marker.args.get("dict") {
                            Some(name) => definitions.iter().copied().filter(|d| crate::dict::store::matches(&d.title, name)).collect(),
                            None => definitions.clone(),
                        };
                        self.glossary(&wanted, marker.name, draft)
                    }
                    "selection" => selected(selection),
                    "tags" => tag_list(&term.tags, true),
                    "tags-brief" => tag_list(&term.tags, false),
                    "pitch" | "pitch-accents" => pitch_list("memento-pitch", &term.pitches, " style=\"padding: 2px 0px 2px 0px;\"", pitch_text),
                    "pitch-graphs" | "pitch-graph" | "pitch-accent-graphs" => {
                        pitch_list("memento-pitch-graph", &term.pitches, "", |mora, p| pitch_graph(mora.len(), p))
                    }
                    "pitch-positions" | "pitch-position" | "pitch-accent-positions" => {
                        pitch_list("memento-pitch-position", &term.pitches, "", |_, p| format!("[{p}]"))
                    }
                    "pitch-categories" | "pitch-accent-categories" => pitch_categories(term),
                    "character" | "onyomi" | "kunyomi" | "stroke-count" => String::new(),
                    _ => return None,
                })
            }
            Subject::Kanji(kanji) => {
                let join = |pick: fn(&crate::dict::search::KanjiEntry) -> &Vec<String>| {
                    let mut all: Vec<&str> = Vec::new();
                    for item in kanji.entries.iter().flat_map(&pick) {
                        if !all.contains(&item.as_str()) {
                            all.push(item);
                        }
                    }
                    escape(&all.join(", "))
                };
                Some(match marker.name {
                    "character" | "expression" => escape(&kanji.character),
                    "onyomi" => join(|e| &e.onyomi),
                    "kunyomi" => join(|e| &e.kunyomi),
                    "stroke-count" => stroke_count(kanji),
                    "glossary" | "glossary-brief" | "glossary-compact" => kanji_glossary(kanji),
                    "tags" => kanji.entries.iter().map(|e| tag_list(&e.tags, true)).collect(),
                    "tags-brief" => kanji.entries.iter().map(|e| tag_list(&e.tags, false)).collect(),
                    "reading" | "audio" | "furigana" | "furigana-plain" | "selection" => String::new(),
                    name if name.starts_with("pitch") => String::new(),
                    _ => return None,
                })
            }
        }
    }

    fn glossary(&self, definitions: &[&Definition], style: &str, draft: &mut Draft) -> String {
        if definitions.is_empty() {
            return String::new();
        }
        let mut out = String::from("<div class=\"yomitan-glossary memento-glossary\" style=\"text-align: left;\"><ol>");
        let mut styled: Vec<&str> = Vec::new();
        let mut css = String::new();
        for d in definitions {
            let mut media = CardMedia { dictionary: &d.dictionary, pictures: &mut draft.pictures };
            let items = glossary::render(&d.glossary, &mut media);
            if style == "glossary-brief" {
                for item in &items {
                    let _ = write!(out, "<li data-dictionary=\"{}\">{item}</li>", escape(&d.title));
                }
            } else {
                let names: Vec<&str> = d.tags.iter().map(|t| t.name.as_str()).chain([d.title.as_str()]).collect();
                let body = if style == "glossary-compact" {
                    items.join(" | ")
                } else if items.len() > 1 {
                    format!("<ul>{}</ul>", items.iter().map(|i| format!("<li>{i}</li>")).collect::<String>())
                } else {
                    items.concat()
                };
                let _ = write!(out, "<li data-dictionary=\"{}\"><i>({})</i> <span>{body}</span></li>", escape(&d.title), escape(&names.join(", ")));
            }
            if !styled.contains(&d.dictionary.as_str()) {
                styled.push(&d.dictionary);
                if let Some(dictionary) = self.library.by_key(&d.dictionary)
                    && !dictionary.info.styles.trim().is_empty()
                {
                    css += &scope_css(&dictionary.info.styles, &scope_of(&d.title));
                }
            }
        }
        out.push_str("</ol>");
        if out.contains("<table") {
            css += ".yomitan-glossary table{border-collapse:collapse}.yomitan-glossary th,.yomitan-glossary td{border:1px solid currentColor;padding:.25em;vertical-align:top}";
        }
        if !css.is_empty() {
            let _ = write!(out, "<style>{}</style>", css.replace("</", "<\\/"));
        }
        out.push_str("</div>");
        out
    }
}

struct CardMedia<'a> {
    dictionary: &'a str,
    pictures: &'a mut Vec<Picture>,
}

impl Media for CardMedia<'_> {
    fn source(&mut self, path: &str) -> Option<String> {
        // Anki keeps all files in one folder.
        let name: String = path.chars().map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' }).collect();
        let picture = Picture { name: format!("nuvigo_{}_{name}", self.dictionary), dictionary: self.dictionary.into(), path: path.into() };
        let name = picture.name.clone();
        if !self.pictures.contains(&picture) {
            self.pictures.push(picture);
        }
        Some(name)
    }
}

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

fn ruby_html(r: &text::Ruby) -> String {
    if r.reading.is_empty() {
        escape(&r.text)
    } else {
        format!("<ruby>{}<rt>{}</rt></ruby>", escape(&r.text), escape(&r.reading))
    }
}

/// Anki's own notation. A space tells it where the kanji start: お 母[かあ]さん.
fn plain_ruby(ruby: &[text::Ruby]) -> String {
    let mut out = String::new();
    for (i, r) in ruby.iter().enumerate() {
        if r.reading.is_empty() {
            out.push_str(&escape(&r.text));
        } else {
            if i > 0 {
                out.push(' ');
            }
            let _ = write!(out, "{}[{}]", escape(&r.text), escape(&r.reading));
        }
    }
    out
}

fn selected(parts: &[String]) -> String {
    let html = |s: &String| escape(s.trim()).replace('\n', "<br>");
    match parts {
        [] => String::new(),
        [one] => html(one),
        many => format!("<ul>{}</ul>", many.iter().map(|s| format!("<li>{}</li>", html(s))).collect::<String>()),
    }
}

fn tag_list(tags: &[Tag], notes: bool) -> String {
    if tags.is_empty() {
        return String::new();
    }
    let item = |t: &Tag| {
        if notes && !t.notes.is_empty() {
            format!("<li>{}: {}</li>", escape(&t.name), escape(&t.notes))
        } else {
            format!("<li>{}</li>", escape(&t.name))
        }
    };
    format!("<ul>{}</ul>", tags.iter().map(item).collect::<String>())
}

fn frequency_list(list: &[Frequency], marker: &Marker) -> String {
    let only_value = marker.flag("value-only", false);
    let item = |f: &Frequency| {
        let colon = if f.title.ends_with(':') { "" } else { ":" };
        if only_value {
            escape(&f.text)
        } else {
            format!("<li>{}{colon} {}</li>", escape(&f.title), escape(&f.text))
        }
    };
    let items: Vec<String> = if marker.flag("min-value", false) {
        let least = list.iter().filter_map(|f| Some((leading_number(&f.text)?, f))).min_by(|a, b| a.0.total_cmp(&b.0));
        least.map(|(_, f)| item(f)).into_iter().collect()
    } else {
        list.iter().map(item).collect()
    };
    match (items.is_empty(), only_value) {
        (true, _) => String::new(),
        (_, true) => items.join("<br>"),
        _ => format!("<ul>{}</ul>", items.concat()),
    }
}

/// The first number of each dictionary.
fn frequency_numbers(list: &[Frequency]) -> Vec<f64> {
    let mut seen: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    for f in list {
        if !seen.contains(&f.title.as_str())
            && let Some(n) = leading_number(&f.text).or(f.value)
        {
            seen.push(&f.title);
            out.push(n);
        }
    }
    out
}

fn harmonic(list: &[Frequency]) -> Option<f64> {
    let numbers = frequency_numbers(list);
    let total: f64 = numbers.iter().filter(|n| **n > 0.0).map(|n| 1.0 / n).sum();
    (total > 0.0).then(|| numbers.len() as f64 / total)
}

fn average(list: &[Frequency]) -> Option<f64> {
    let numbers = frequency_numbers(list);
    (!numbers.is_empty()).then(|| numbers.iter().sum::<f64>() / numbers.len() as f64)
}

/// One accent alone, several in a numbered list, several dictionaries in a list of those.
fn pitch_list(class: &str, pitches: &[Pitch], item: &str, show: impl Fn(&[String], usize) -> String) -> String {
    if pitches.is_empty() {
        return String::new();
    }
    let of = |p: &Pitch| {
        let accents: Vec<String> = p.accents.iter().map(|a| show(&p.mora, a.position)).collect();
        if let [one] = accents.as_slice() {
            one.clone()
        } else {
            format!("<ol>{}</ol>", accents.iter().map(|a| format!("<li{item}>{a}</li>")).collect::<String>())
        }
    };
    let body = if let [one] = pitches {
        of(one)
    } else {
        format!("<ul>{}</ul>", pitches.iter().map(|p| format!("<li><i>{}</i>{}</li>", escape(&p.title), of(p))).collect::<String>())
    };
    format!("<span class=\"{class}\">{body}</span>")
}

/// Kana with a line over the high part and a drop where the pitch falls.
fn pitch_text(mora: &[String], position: usize) -> String {
    let join = |part: &[String]| escape(&part.concat());
    let high = |part: &[String], falls: bool| {
        if part.is_empty() {
            return String::new();
        }
        let style = if falls { "border-top: solid; border-right: solid;" } else { "border-top: solid;" };
        format!("<span style=\"{style}\">{}</span>", join(part))
    };
    match position {
        0 => join(&mora[..mora.len().min(1)]) + &high(mora.get(1..).unwrap_or_default(), false),
        1 => high(&mora[..mora.len().min(1)], true) + &join(mora.get(1..).unwrap_or_default()),
        n => {
            let n = n.min(mora.len());
            join(&mora[..mora.len().min(1)]) + &high(mora.get(1..n).unwrap_or_default(), true) + &join(&mora[n..])
        }
    }
}

fn is_high(mora: usize, position: usize) -> bool {
    match position {
        0 => mora > 0,
        1 => mora == 0,
        n => mora > 0 && mora < n,
    }
}

/// The usual line of dots. The last, hollow one is the particle that follows the word.
pub fn pitch_graph(count: usize, position: usize) -> String {
    let point = |i: usize| (25 + i * 35, if is_high(i, position) { 15 } else { 40 });
    let line: Vec<String> = (0..=count).map(point).map(|(x, y)| format!("{x},{y}")).collect();
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} 55\" style=\"height:2.2em;vertical-align:middle\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"3\"><polyline points=\"{}\"/>",
        line.join(" "),
        w = count * 35 + 50
    );
    for i in 0..=count {
        let (x, y) = point(i);
        let fill = if i == count { "none" } else { "currentColor" };
        let _ = write!(out, "<circle cx=\"{x}\" cy=\"{y}\" r=\"6\" fill=\"{fill}\"/>");
    }
    out + "</svg>"
}

fn pitch_categories(term: &Term) -> String {
    let mut verb = false;
    for rule in term.definitions.iter().flat_map(|d| d.rules.split_whitespace()) {
        match rule {
            "vs" => {
                verb = false;
                break;
            }
            "v1" | "v5" | "vk" | "vz" | "adj-i" => verb = true,
            _ => {}
        }
    }
    let mut out: Vec<&str> = Vec::new();
    for pitch in &term.pitches {
        for accent in &pitch.accents {
            let name = match accent.position {
                0 => "heiban",
                n if verb && (n == 1 || n != pitch.mora.len()) => "kifuku",
                1 => "atamadaka",
                n if n == pitch.mora.len() => "odaka",
                _ => "nakadaka",
            };
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out.join(",")
}

fn stroke_count(kanji: &Kanji) -> String {
    let stats = || kanji.entries.iter().flat_map(|e| &e.stats);
    stats()
        .find(|s| s.notes.eq_ignore_ascii_case("stroke count") || matches!(s.name.as_str(), "strokes" | "画数"))
        .and_then(|s| s.value.as_deref())
        .map(escape)
        .unwrap_or_default()
}

fn kanji_glossary(kanji: &Kanji) -> String {
    let entries: String = kanji
        .entries
        .iter()
        .filter(|e| !e.meanings.is_empty())
        .map(|e| {
            let names: Vec<&str> = e.tags.iter().map(|t| t.name.as_str()).chain([e.title.as_str()]).collect();
            let meanings: String = e.meanings.iter().map(|m| format!("<li>{}</li>", escape(m))).collect();
            format!("<li><i>({})</i><ol>{meanings}</ol></li>", escape(&names.join(", ")))
        })
        .collect();
    if entries.is_empty() { entries } else { format!("<ol>{entries}</ol>") }
}

/// The selector that keeps a dictionary's style sheet to its own definitions.
pub fn scope_of(title: &str) -> String {
    format!(".yomitan-glossary [data-dictionary=\"{}\"]", title.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Puts the scope in front of every selector. Written out instead of nested, for older Anki versions.
pub fn scope_css(css: &str, scope: &str) -> String {
    let mut clean = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(open) = rest.find("/*") {
        clean.push_str(&rest[..open]);
        rest = rest[open..].find("*/").map_or("", |close| &rest[open + close + 2..]);
    }
    clean.push_str(rest);

    let mut out = String::with_capacity(clean.len() * 2);
    let bytes = clean.as_bytes();
    let mut at = 0;
    while at < clean.len() {
        let Some(open) = find(bytes, at, b"{;") else { break };
        let head = clean[at..open].trim();
        if bytes[open] == b';' {
            // @import and @charset have no place inside a page.
            at = open + 1;
            continue;
        }
        let close = closing(bytes, open);
        let body = &clean[open + 1..close];
        if head.starts_with("@media") || head.starts_with("@supports") || head.starts_with("@container") {
            let _ = write!(out, "{head}{{{}}}", scope_css(body, scope));
        } else if head.starts_with('@') {
            let _ = write!(out, "{head}{{{body}}}");
        } else if !head.is_empty() {
            let selectors: Vec<String> = split_selectors(head)
                .iter()
                .map(|s| match s.trim() {
                    ":root" | "body" | "html" => scope.to_string(),
                    s if s.contains('&') => s.replace('&', scope),
                    s => format!("{scope} {s}"),
                })
                .collect();
            let _ = write!(out, "{}{{{}}}", selectors.join(","), body.trim());
        }
        at = close + 1;
    }
    out
}

/// Finds one of these characters outside quotes.
fn find(bytes: &[u8], from: usize, wanted: &[u8]) -> Option<usize> {
    let mut quote = 0u8;
    let mut at = from;
    while at < bytes.len() {
        let b = bytes[at];
        if b == b'\\' {
            at += 2;
            continue;
        }
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
        } else if b == b'"' || b == b'\'' {
            quote = b;
        } else if wanted.contains(&b) {
            return Some(at);
        }
        at += 1;
    }
    None
}

fn closing(bytes: &[u8], open: usize) -> usize {
    let mut depth = 0;
    let mut at = open;
    while let Some(next) = find(bytes, at, b"{}") {
        depth += if bytes[next] == b'{' { 1 } else { -1 };
        if depth == 0 {
            return next;
        }
        at = next + 1;
    }
    bytes.len()
}

fn split_selectors(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let (mut out, mut start, mut at, mut depth) = (Vec::new(), 0, 0, 0i32);
    while let Some(next) = find(bytes, at, b",()[]") {
        match bytes[next] {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            _ if depth == 0 => {
                out.push(&text[start..next]);
                start = next + 1;
            }
            _ => {}
        }
        at = next + 1;
    }
    out.push(&text[start..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::dict::search::Accent;
    use serde_json::json;

    fn term() -> Term {
        let definition = |id, title: &str, glossary| Definition {
            dictionary: format!("d{id}"),
            id,
            title: title.into(),
            tags: vec![Tag { name: "v1".into(), category: String::new(), notes: "Ichidan".into(), value: None, order: 0.0 }],
            rules: "v1".into(),
            score: 0.0,
            collapsed: false,
            on_card: true,
            html: Vec::new(),
            glossary,
        };
        let frequency = |title: &str, text: &str| Frequency { title: title.into(), text: text.into(), value: leading_number(text) };
        Term {
            expression: "食べる".into(),
            reading: "たべる".into(),
            start: 0,
            length: 3,
            conjugation: vec![],
            tags: vec![],
            frequencies: vec![frequency("A", "100"), frequency("A", "7㋕"), frequency("B:", "300")],
            pitches: vec![Pitch {
                title: "P".into(),
                mora: vec!["た".into(), "べ".into(), "る".into()],
                accents: vec![Accent { position: 2, nasal: vec![], devoice: vec![] }],
            }],
            definitions: vec![
                definition(1, "JMdict [2026]", json!(["to eat", "to live on"])),
                definition(2, "大辞林", json!([{"type": "image", "path": "img/a b.png"}])),
            ],
        }
    }

    fn field(template: &str) -> (String, Draft) {
        let term = term();
        filled(template, &Subject::Term { term: &term, definitions: term.definitions.iter().collect(), kana: false, selection: &["a\nb".into()] })
    }

    fn filled(template: &str, subject: &Subject) -> (String, Draft) {
        let config = Config::default();
        let moment = Moment {
            sentence: "寿司を食べた\nよ".into(),
            sentence2: "I ate sushi & rice".into(),
            show: "Show".into(),
            episode: "S1E2".into(),
            at: 3,
            length: 3,
            time: Some((10.0, 12.0)),
            ..Moment::default()
        };
        let library = Library::default();
        let builder = Builder { library: &library, profile: config.anki_profile().unwrap(), media: &config.media, moment: &moment };
        let model = CardModel { fields: [("F".to_string(), template.to_string())].into(), ..CardModel::default() };
        let mut draft = builder.build(&model, subject);
        (draft.fields.remove("F").unwrap(), draft)
    }

    #[test]
    fn words_and_sentences() {
        assert_eq!(field("{expression}/{reading}/{furigana}").0, "食べる/たべる/<ruby>食<rt>た</rt></ruby>べる");
        assert_eq!(field("{furigana-plain}").0, "食[た]べる");
        assert_eq!(field("{cloze-prefix}<b>{cloze-body}</b>{cloze-suffix}").0, "寿司を<b>食べた</b><br>よ");
        assert_eq!(field("{sentence-2} {title} {selection}").0, "I ate sushi &amp; rice Show S1E2 a<br>b");
        assert_eq!(field("{unknown} {context|subtitle}").0, "{unknown} 寿司を食べた<br>よ");
    }

    #[test]
    fn frequencies() {
        assert_eq!(field("{frequency-harmonic-rank} {frequency-average-rank}").0, "150 200");
        assert_eq!(field("{frequencies}").0, "<ul><li>A: 100</li><li>A: 7㋕</li><li>B: 300</li></ul>");
        assert_eq!(field("{frequencies:min-value=true,value-only=true}").0, "7㋕");
    }

    #[test]
    fn pitch() {
        assert_eq!(field("{pitch-positions}").0, "<span class=\"memento-pitch-position\">[2]</span>");
        assert_eq!(field("{pitch-categories}").0, "kifuku");
        assert_eq!(field("{pitch}").0, "<span class=\"memento-pitch\">た<span style=\"border-top: solid; border-right: solid;\">べ</span>る</span>");
        assert!(field("{pitch-graphs}").0.contains("points=\"25,40 60,15 95,40 130,40\""));
    }

    #[test]
    fn captures_are_shared_and_placed() {
        let (text, draft) = field("x{audio-media}y{audio}{audio-media}{screenshot-video:max-width=640}");
        assert_eq!(text, format!("x{}y{}{}{}", placeholder(0), placeholder(1), placeholder(0), placeholder(2)));
        assert_eq!(draft.captures.len(), 3);
        assert_eq!(draft.captures[2], Capture::Screenshot { subtitles: false, max_width: Some(640), max_height: None, keep_ratio: true });
        assert!(field("{audio-context}").0.is_empty());
    }

    #[test]
    fn definitions() {
        let (text, draft) = field("{glossary}");
        assert!(
            text.contains("<li data-dictionary=\"JMdict [2026]\"><i>(v1, JMdict [2026])</i> <span><ul><li>to eat</li><li>to live on</li></ul></span></li>"),
            "{text}"
        );
        assert_eq!(draft.pictures.len(), 1);
        assert!(text.contains("src=\"nuvigo_d2_img_a_b.png\""), "{text}");
        assert!(!field("{glossary-brief:dict=JMdict}").0.contains("大辞林"));
    }

    #[test]
    fn the_settings_offer_what_there_is() {
        use crate::config::DEFAULT;
        use crate::settings::pages::markers;
        let kanji = Kanji { character: "食".into(), frequencies: Vec::new(), entries: Vec::new() };
        let list = |of: &str| -> Vec<String> { markers()[of].as_array().unwrap().iter().map(|m| m["value"].as_str().unwrap().into()).collect() };
        let (word, single) = (list("word"), list("kanji"));
        for marker in &word {
            assert_ne!(&field(marker).0, marker, "nothing takes the place of it");
        }
        for marker in &single {
            assert_ne!(&filled(marker, &Subject::Kanji(&kanji)).0, marker, "nothing takes the place of it");
        }
        // The default file explains the same ones.
        let name = regex::Regex::new(r"\{[a-z0-9-]+").unwrap();
        let explained: String = DEFAULT.lines().skip_while(|l| !l.starts_with("# Markers:")).take_while(|l| l.starts_with('#')).collect();
        let explained: Vec<String> = name.find_iter(&explained).map(|m| format!("{}}}", m.as_str())).collect();
        for marker in word.iter().chain(&single) {
            assert!(explained.contains(marker), "{marker} is not in the default file");
        }
        for marker in explained {
            assert!(word.contains(&marker) || single.contains(&marker), "{marker} is not offered");
        }
    }

    #[test]
    fn css_is_scoped() {
        let css = "/* a{} */ @import 'x'; div[data-x=\"a,b{\"], span:is(.a, .b) { color: red; } @media (width > 1px) { p { margin: 0 } }";
        assert_eq!(scope_css(css, ".S"), ".S div[data-x=\"a,b{\"],.S span:is(.a, .b){color: red;}@media (width > 1px){.S p{margin: 0}}");
    }
}
