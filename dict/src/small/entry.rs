//! What an entry says, in few words. Yomitan's entries are pages with styles, examples, tables and links, and a popup on
//! a TV has to be read from the sofa.

use super::text::{even, first, is_hiragana, is_kana, longer, space, trim};
use crate::json::{Key, Value};
use crate::units;
use alloc::borrow::Cow;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// The parts of an entry. Some have a single one that is not in a list.
pub fn like(glossary: Value<'_>) -> Vec<Value<'_>> {
    if glossary.is_list() { glossary.items().collect() } else { [glossary].into() }
}

/// What is known about an element of the page.
struct Element<'a> {
    tag: Option<Value<'a>>,
    data: Option<Value<'a>>,
    content: Option<Value<'a>>,
}

impl<'a> Element<'a> {
    #[inline]
    fn of(node: Value<'a>) -> Self {
        let mut out = Self { tag: None, data: None, content: None };
        for (key, value) in node.fields() {
            let to = match key {
                Key::Content => &mut out.content,
                Key::Data => &mut out.data,
                Key::Tag => &mut out.tag,
                _ => continue,
            };
            *to = Some(value).filter(|v| !v.is_null());
        }
        out
    }

    #[inline]
    fn data(&self, key: Key) -> Option<Value<'a>> {
        self.data?.fields().filter(|(own, _)| *own == key).last().map(|(_, value)| value).filter(|v| !v.is_null())
    }

    fn is(&self, tags: &[&str]) -> bool {
        self.tag.is_some_and(|tag| one_of(tag, tags))
    }

    /// What dictionaries in Japanese call it.
    fn name(&self) -> Option<Value<'a>> {
        self.data(Key::Name).or_else(|| self.data(Key::Pixiv))
    }
}

fn one_of(value: Value<'_>, texts: &[&str]) -> bool {
    texts.iter().any(|text| value.is(text))
}

pub fn text_of(node: Value<'_>, out: &mut String) {
    if let Some(text) = node.text() {
        out.push_str(&text);
    } else if node.is_list() {
        node.items().for_each(|item| text_of(item, out));
    } else if let Some(content) = node.get("content") {
        text_of(content, out);
    }
}

/// Every part that is marked as `wanted`, for example the list of translations.
fn parts<'a>(node: Value<'a>, wanted: &str, out: &mut Vec<Value<'a>>) {
    if node.is_list() {
        node.items().for_each(|item| parts(item, wanted, out));
    } else if node.is_object() {
        let own = Element::of(node);
        if own.data(Key::Content).is_some_and(|c| c.is(wanted)) {
            out.push(node);
        } else if let Some(content) = own.content {
            parts(content, wanted, out);
        }
    }
}

const JMDICT: [&str; 4] = ["glossary", "infoGlossary", "references", "formsTable"];

/// Whether it is made like JMdict.
fn has_marks(node: Value<'_>) -> bool {
    if node.is_list() {
        node.items().any(has_marks)
    } else if node.is_object() {
        let own = Element::of(node);
        own.data(Key::Content).is_some_and(|c| one_of(c, &JMDICT)) || own.content.is_some_and(has_marks)
    } else {
        false
    }
}

/// The list items, but not those that are in others.
fn items<'a>(node: Value<'a>, out: &mut Vec<Value<'a>>) {
    if node.is_list() {
        node.items().for_each(|item| items(item, out));
    } else if node.is_object() {
        let own = Element::of(node);
        if own.is(&["li"]) {
            out.push(node);
        } else if let Some(content) = own.content {
            items(content, out);
        }
    }
}

// ---- Translations, as JMdict has them ----

/// An example in brackets goes when the translation is long without it.
fn shorten(text: &str) -> String {
    let mut text = Cow::Borrowed(text);
    if longer(&text, 44) {
        text = Some(without_examples(&text)).filter(|t| !t.is_empty()).unwrap_or(text);
    }
    if longer(&text, 90) {
        let cut = first(&text, 88);
        text = format!("{}…", cut.rfind(' ').map_or(cut, |at| &cut[..at]).trim_end_matches([',', ';'])).into();
    }
    in_a_line(&text)
}

fn in_a_line(text: &str) -> String {
    text.chars().map(|c| match c {
        '\t' | '\n' => ' ',
        '|' => '/',
        c => c,
    }).collect()
}

fn without_examples(text: &str) -> Cow<'static, str> {
    let mut out = String::new();
    let (mut done, mut from) = (0, 0);
    while let Some(open) = text[from..].find('(').map(|at| from + at) {
        from = open + 1;
        if ["e.g.", "i.e.", "esp.", "usu.", "also", "incl."].iter().any(|b| text[from..].starts_with(b))
            && let Some(close) = text[from..].find(')')
        {
            out.push_str(text[done..open].trim_end_matches(space));
            from += close + 1;
            done = from;
        }
    }
    out.push_str(&text[done..]);
    out.into()
}

fn translations(glossary: &[Value<'_>]) -> Vec<String> {
    let mut out = Vec::new();
    let find = |wanted| {
        let mut found = Vec::new();
        glossary.iter().for_each(|g| parts(*g, wanted, &mut found));
        found
    };
    for wanted in ["glossary", "infoGlossary"] {
        for part in find(wanted) {
            let mut add = |item: Option<Value<'_>>| {
                let mut text = String::new();
                item.into_iter().for_each(|item| text_of(item, &mut text));
                out.push(trim(&text).to_string());
            };
            match part.get("content") {
                Some(list) if list.is_list() => list.items().for_each(|item| add(Some(item))),
                other => add(other),
            }
        }
        if !out.is_empty() {
            break;
        }
    }
    if out.is_empty() && find("formsTable").is_empty() {
        // An entry that only sends the reader to another one.
        let mut text = String::new();
        find("references").into_iter().take(1).for_each(|see| text_of(see, &mut text));
        let japanese = |c| matches!(c, '\u{3040}'..='\u{30ff}' | '㐀'..='鿿' | '々');
        match text.split(|c| !japanese(c)).find(|link| !link.is_empty()) {
            Some(link) => out.push(format!("→ {link}")),
            None => out.extend(glossary.iter().filter_map(|g| g.text()).map(Cow::into_owned)),
        }
    }
    out.iter().filter(|text| !text.is_empty()).map(|text| shorten(text)).collect()
}

// ---- Explanations in Japanese, and everything else that is not made like JMdict ----

const SKIP: [&str; 11] = ["ルビG", "ルビ", "用例G", "用例", "言換M", "同意語M", "表外字マーク", "footer", "parent-link", "read-more-link", "series"];
const SENSE: [&str; 2] = ["語義", "語義G"];
const EXPLAINS: [&str; 4] = ["語釈", "definition", "意味", "summary"];

/// The text without examples and without small readings.
fn plain(node: Value<'_>, out: &mut String) {
    if let Some(text) = node.text() {
        out.push_str(&text);
    } else if node.is_list() {
        node.items().for_each(|item| plain(item, out));
    } else if node.is_object() {
        let own = Element::of(node);
        if own.is(&["br"]) {
            out.push('\n');
        } else if !own.is(&["rt", "rp"]) && !own.name().is_some_and(|name| one_of(name, &SKIP))
            && let Some(content) = own.content
        {
            plain(content, out);
        }
    }
}

fn plainly(node: Value<'_>) -> String {
    let mut out = String::new();
    plain(node, &mut out);
    out
}

/// The explanations of an entry whose parts have names, each with what it refers to.
fn marked(node: Value<'_>, out: &mut Vec<(String, String)>) {
    if node.is_list() {
        return node.items().for_each(|item| marked(item, out));
    }
    if !node.is_object() {
        return;
    }
    let own = Element::of(node);
    let named = |names: &[&str]| own.name().is_some_and(|name| one_of(name, names));
    let (text, refers) = out.last_mut().expect("it begins with one");
    if named(&EXPLAINS) {
        plain(node, text);
    } else if named(&["参照G"]) {
        if refers.is_empty() {
            plain(node, refers);
        }
    } else if named(&["definitions"]) {
        let mut found = Vec::new();
        items(node, &mut found);
        if found.is_empty() {
            found.extend(own.content.filter(|c| c.is_list()).into_iter().flat_map(Value::items).skip(1));
        }
        out.extend(found.into_iter().map(plainly).filter(|text| !text.is_empty()).map(|text| (text, String::new())));
    } else if !named(&SKIP) {
        if named(&SENSE) {
            out.push(Default::default());
        }
        own.content.into_iter().for_each(|content| marked(content, out));
    }
}

fn is_number(c: char) -> bool {
    matches!(c, '①'..='⑳' | '㉑'..='㉟' | '❶'..='❿' | '㊀'..='㊉' | '㋐'..='㋾')
}

/// The line without the numbers that it begins with, if it does.
fn after_numbers(line: &str) -> Option<&str> {
    let mut rest = line;
    while rest.starts_with(is_number) {
        rest = rest.trim_start_matches(is_number).trim_start_matches(space);
    }
    (rest.len() < line.len()).then_some(rest)
}

/// Whether what comes from here on is a remark.
fn is_remark(line: &str) -> bool {
    match line.strip_prefix('[') {
        Some(kind) => ["補説", "用法", "類語", "派生", "下接", "可能"].iter().any(|k| kind.starts_with(k)),
        None => ["類義語", "参考", "➜", "◆", "◇"].iter().any(|k| line.starts_with(k)),
    }
}

/// Whether the first line only shows the word again.
fn is_title(line: &str) -> bool {
    line.strip_suffix('】').is_some_and(|l| l.contains('【')) || line.chars().all(|c| is_kana(c) || matches!(c, 'ー' | '・' | '‐' | '／' | ' '))
}

/// Whether it is an example with its source: 「…」〈…〉
fn is_quote(line: &str) -> bool {
    let Some(inner) = line.strip_suffix('〉') else { return false };
    let from = inner.rfind('〉').map_or(0, |at| at + '〉'.len_utf8());
    let Some(open) = inner[from..].find('〈') else { return false };
    let before = &inner[..from + open];
    !before.strip_suffix('」').unwrap_or(before).contains('」')
}

/// The line without what is said about the kind of word: ［名］《「…」の意》(スル)
fn after_kinds(line: &str) -> &str {
    let mut rest = line;
    loop {
        let next = if let Some(inner) = rest.strip_prefix('［') {
            inner.split_once('］').map(|(_, rest)| rest)
        } else if let Some(inner) = rest.strip_prefix('《') {
            inner.split_once('》').map(|(_, rest)| rest)
        } else if let Some(inner) = rest.strip_prefix('(') {
            inner.strip_prefix("スル)").or_else(|| inner.strip_prefix("形動")?.split_once(')').map(|(_, rest)| rest))
        } else {
            None
        };
        match next {
            Some(next) => rest = next,
            None if rest.len() < line.len() => return rest.trim_start_matches(space),
            None => return line,
        }
    }
}

/// The explanations of an entry that is only text: numbered, with examples in 「」 and remarks at the end.
fn written(text: &str) -> Vec<String> {
    let mut out = Vec::from([String::new()]);
    for (i, line) in text.split('\n').enumerate() {
        let line = trim(line);
        if is_remark(line) {
            break;
        }
        if line.is_empty() || (i == 0 && text.contains('\n') && is_title(line)) || is_quote(line) {
            continue;
        }
        let mut line = after_kinds(line);
        if let Some(rest) = after_numbers(line) {
            out.push(String::new());
            line = rest;
        }
        let last = out.last_mut().expect("it begins with one");
        if !line.starts_with('「') || last.is_empty() {
            last.push_str(line);
        }
    }
    // What stands before the first number is about the form of the word.
    if out.len() > 1 {
        out.remove(0);
    }
    out
}

/// Small readings in brackets: 食(た)べる
fn without_readings(text: &str) -> String {
    const THIN: char = '\u{2009}';
    let mut out = String::with_capacity(text.len());
    let (mut done, mut from) = (0, 0);
    while let Some(open) = text[from..].find('(').map(|at| from + at) {
        from = open + 1;
        let rest = text[from..].trim_start_matches(|c| is_kana(c) || matches!(c, 'ー' | '・'));
        if rest.len() < text.len() - from && rest.starts_with(')') {
            let before = &text[done..open];
            out.push_str(before.strip_suffix(THIN).unwrap_or(before));
            let rest = &rest[1..];
            from = text.len() - rest.strip_prefix(THIN).unwrap_or(rest).len();
            done = from;
        }
    }
    out.push_str(&text[done..]);
    out
}

/// Examples in which a line stands for the word: 「―を食べる」
fn without_examples_in_quotes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut done, mut from) = (0, 0);
    while let Some(open) = text[from..].find('「').map(|at| from + at) {
        let inner = open + '「'.len_utf8();
        let Some(close) = text[inner..].find('」').map(|at| inner + at) else { break };
        from = inner;
        if text[inner..close].contains(['―', '━']) {
            out.push_str(&text[done..open]);
            let rest = &text[close + '」'.len_utf8()..];
            from = text.len() - rest.strip_prefix(['・', '／']).unwrap_or(rest).len();
            done = from;
        }
    }
    out.push_str(&text[done..]);
    out
}

/// The first sentence, and the second one when both are short.
fn tidy(text: &str) -> String {
    let text = without_readings(text);
    let text: String = text.chars().filter(|c| !matches!(c, '△' | '▽' | '▼' | '︿' | '×')).map(|c| match c {
        '|' => '／',
        c if space(c) => ' ',
        c => c,
    }).collect();
    let mut text = trim(&text);
    // What it points to after its end.
    let mut before = ' ';
    for (at, c) in text.char_indices() {
        if matches!(before, '。' | '）') && matches!(c, '⇔' | '↔' | '→' | '⇨' | '☞') {
            text = &text[..at];
            break;
        }
        before = c;
    }
    let text = without_examples_in_quotes(text);
    if text.starts_with('「') && text.ends_with('」') && text.matches('「').count() == 1 {
        return String::new();
    }
    let (one, rest) = sentence(&text);
    let (two, _) = sentence(rest);
    let mut out = String::from(one);
    if units(one.as_bytes()) + units(two.as_bytes()) <= 56 {
        out.push_str(two);
    }
    let mut out = trim(&out).to_string();
    let most = if out.contains(is_hiragana) { 96 } else { 160 };
    if longer(&out, most) {
        let start = first(&out, most - 1);
        let cut = ['、', '）', ' '].into_iter().filter_map(|c| start.rfind(c)).max().map_or(0, |at| units(&start.as_bytes()[..at]));
        out = format!("{}…", first(&out, if cut > 40 { cut } else { most - 2 }).trim_end_matches('、'));
    }
    if out.matches('。').count() == 1 && out.ends_with('。') {
        out.truncate(out.len() - '。'.len_utf8());
    }
    out
}

/// The first sentence with what closes it, and the rest.
fn sentence(text: &str) -> (&str, &str) {
    let text = text.trim_start_matches('。');
    let end = text.find('。').map_or(text.len(), |at| at + '。'.len_utf8());
    let rest = text[end..].trim_start_matches(['」', '）', '〕']);
    (&text[..text.len() - rest.len()], rest)
}

fn explanations(glossary: &[Value<'_>]) -> Vec<String> {
    let mut found = Vec::from([Default::default()]);
    glossary.iter().for_each(|g| marked(*g, &mut found));
    let mut out: Vec<_> = found.iter().map(|(text, refers)| Some(tidy(text)).filter(|t| !t.is_empty()).unwrap_or_else(|| tidy(refers).replace('⇨', "→"))).collect();
    if out.iter().all(String::is_empty) {
        // A list of idioms explains nothing.
        let links = glossary.iter().filter(|g| g.get("content").and_then(|c| c.get("tag")).is_some_and(|tag| tag.is("a"))).count();
        if links < 2 {
            let text = glossary.iter().map(|g| plainly(*g)).collect::<Vec<_>>().join("\n");
            out = written(&text).iter().map(|text| tidy(text)).collect();
        }
    }
    let mut seen: Vec<String> = Vec::new();
    for text in out {
        if !text.is_empty() && !text.contains("を参照") && !seen.contains(&text) {
            seen.push(text);
        }
    }
    seen
}

// ---- One sense of a Japanese word ----

/// What one row says.
#[derive(Default)]
pub struct Sense {
    /// How it stands in the line of its entry. Nothing when there is nothing to say.
    pub text: String,
    /// Whether the text has a place for the kind of word before it. Explanations have it in them already.
    pub kinds: bool,
    /// Whether it is explained in Japanese.
    pub japanese: bool,
}

impl Sense {
    pub fn of(glossary: Value<'_>) -> Self {
        let like = like(glossary);
        let jmdict = like.iter().any(|g| has_marks(*g));
        let simple = like.len() > 1 && like.iter().all(|g| g.text().is_some());
        let kinds = jmdict || simple;
        let all = if kinds { translations(&like) } else { explanations(&like) };
        let japanese = |text: &String| {
            let letters = text.as_bytes().windows(3).any(|w| w.iter().all(u8::is_ascii_alphabetic));
            !letters && text.chars().zip(text.chars().skip(1)).any(|(a, b)| is_hiragana(a) && is_hiragana(b))
        };
        let mut text = String::new();
        for (i, one) in all.iter().take(if kinds { 6 } else { 8 }).enumerate() {
            text.push_str(match (kinds, i) {
                (true, 0) => "",
                (true, _) => "; ",
                (false, 0) => "||",
                (false, _) => "\t||",
            });
            text.push_str(one);
        }
        Self { text, kinds, japanese: all.iter().any(japanese) }
    }
}

// ---- Entries of other languages ----

const ASIDE: [&str; 6] = ["tags", "preamble", "backlink", "extra-info", "example", "details"];

/// The text without examples, grammar and small readings.
fn bare(node: Value<'_>, out: &mut String) {
    if let Some(text) = node.text() {
        out.push_str(&text);
    } else if node.is_list() {
        node.items().for_each(|item| bare(item, out));
    } else if node.is_object() {
        let own = Element::of(node);
        if own.is(&["br"]) {
            return out.push('\n');
        }
        let aside = own.data(Key::Content).and_then(Value::text).is_some_and(|c| ASIDE.iter().any(|a| c.starts_with(a)));
        let head = own.data(Key::Cccedict).is_some_and(|c| one_of(c, &["headword", "alt-pronunciation"]));
        if !own.is(&["rt", "rp"]) && !aside && !head
            && let Some(content) = own.content
        {
            bare(content, out);
        }
    }
}

pub fn meanings(glossary: &[Value<'_>]) -> Vec<String> {
    let (mut lists, mut all) = (Vec::new(), Vec::new());
    glossary.iter().for_each(|g| parts(*g, "glosses", &mut lists));
    (if lists.is_empty() { glossary } else { &lists }).iter().for_each(|node| items(*node, &mut all));
    let text = |node| {
        let mut out = String::new();
        bare(node, &mut out);
        out
    };
    let mut out: Vec<String> = Vec::new();
    let mut add = |text: &str| {
        let text = even(text);
        if !text.is_empty() && !out.contains(&text) {
            out.push(text);
        }
    };
    if all.is_empty() {
        for node in glossary {
            let only = node.get("type").filter(|t| t.is("text")).map(|_| node.get("text"));
            only.unwrap_or(Some(*node)).map(text).unwrap_or_default().split('\n').for_each(&mut add);
        }
    } else {
        all.into_iter().map(text).for_each(|text| add(&text));
    }
    for text in &mut out {
        if longer(text, 120) {
            let cut = first(text, 118);
            *text = format!("{}…", cut.rfind(' ').map_or(cut, |at| &cut[..at]).trim_end_matches([',', ';', ':']));
        }
        if text.contains('|') {
            *text = text.replace('|', "/");
        }
    }
    out
}
