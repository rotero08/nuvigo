//! The languages that can be learned, and what is different about each one: where its words begin and end, how they
//! can be spelled, and which rules lead from a form to the word in the dictionary.

use super::deinflect::Deinflector;
use super::text;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "ja")]
    Japanese,
    #[serde(rename = "zh")]
    Chinese,
    #[serde(rename = "en")]
    English,
    #[serde(rename = "fr")]
    French,
    #[serde(rename = "de")]
    German,
    #[serde(rename = "es")]
    Spanish,
    /// Somebody only wants to watch.
    #[serde(rename = "none")]
    Nothing,
}

use Language::*;

impl Language {
    /// Those that can be learned.
    pub const ALL: [Language; 6] = [Chinese, English, French, German, Japanese, Spanish];

    pub fn code(self) -> &'static str {
        match self {
            Japanese => "ja",
            Chinese => "zh",
            English => "en",
            French => "fr",
            German => "de",
            Spanish => "es",
            Nothing => "none",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Japanese => "Japanese",
            Chinese => "Chinese",
            English => "English",
            French => "French",
            German => "German",
            Spanish => "Spanish",
            Nothing => "None",
        }
    }

    /// From a code as dictionaries write it: "de", "deu", "de-AT", "cmn".
    pub fn of(code: &str) -> Option<Self> {
        let first = code.trim().to_lowercase();
        let first = first.split(['-', '_']).next().unwrap_or_default();
        let known = |l: &Language| crate::player::same_language(first, l.code()) || (*l == Chinese && matches!(first, "cmn" | "yue" | "lzh")) || (*l == English && first == "simple");
        Self::ALL.into_iter().find(known)
    }

    /// Its words have spaces between them.
    pub fn spaced(self) -> bool {
        !matches!(self, Japanese | Chinese)
    }

    /// The word of the settings page that tries the sources of recordings.
    pub fn example(self) -> (&'static str, &'static str) {
        match self {
            Japanese => ("食べる", "たべる"),
            Chinese => ("学习", "xuéxí"),
            English => ("water", ""),
            French => ("eau", ""),
            German => ("Wasser", ""),
            Spanish => ("agua", ""),
            Nothing => ("", ""),
        }
    }

    pub fn rules(self) -> &'static Deinflector {
        static ALL: [OnceLock<Deinflector>; 7] = [const { OnceLock::new() }; 7];
        ALL[self as usize].get_or_init(|| match self {
            Japanese => Deinflector::new(include_str!("../../assets/deinflect/japanese.json")),
            Chinese | Nothing => Deinflector::default(),
            English => Deinflector::new(include_str!("../../assets/deinflect/english.json")),
            French => Deinflector::new(include_str!("../../assets/deinflect/french.json")),
            German => Deinflector::new(include_str!("../../assets/deinflect/german.json")),
            Spanish => Deinflector::new(include_str!("../../assets/deinflect/spanish.json")),
        })
    }

    /// The spellings under which a piece of text may be in a dictionary, the text itself first.
    pub fn variants(self, piece: &str) -> Vec<String> {
        match self {
            Japanese => return text::variants(piece),
            Chinese => {
                use unicode_normalization::UnicodeNormalization;
                let wide: String = piece.nfkc().collect();
                return if wide == piece { vec![wide] } else { vec![piece.into(), wide] };
            }
            _ => {}
        }
        let mut out = vec![piece.replace('’', "'")];
        let mut add = |s: String| {
            if !out.contains(&s) {
                out.push(s);
            }
        };
        let lower = piece.replace('’', "'").to_lowercase();
        add(lower.clone());
        // Nouns of German, and names after text in capitals.
        let mut letters = lower.chars();
        if let Some(first) = letters.next() {
            add(first.to_uppercase().chain(letters).collect());
        }
        if self == German {
            for known in out.clone() {
                for other in [known.replace('ß', "ss"), known.replace("ss", "ß")] {
                    if !out.contains(&other) {
                        out.push(other);
                    }
                }
            }
        }
        out
    }
}

/// A letter of a word, or what can be inside of one: l'eau, mother-in-law.
pub fn in_word(c: char) -> bool {
    c.is_alphanumeric() || is_joint(c) || matches!(c, '\u{300}'..='\u{36f}')
}

fn is_joint(c: char) -> bool {
    matches!(c, '\'' | '’' | '-' | '‑')
}

/// One word of a line: where it begins and ends, in characters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Word {
    pub start: usize,
    pub end: usize,
    /// The sentence, or a part of it, ends after this word.
    pub last: bool,
}

/// The words of a line in a language that has spaces.
pub fn words(line: &[char]) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    let mut at = 0;
    while at < line.len() {
        if !line[at].is_alphanumeric() {
            // A line break, a quote or a dash between spaces does not have to end a sentence.
            if !line[at].is_whitespace() && !is_joint(line[at]) && let Some(word) = out.last_mut() {
                word.last = true;
            }
            at += 1;
            continue;
        }
        let start = at;
        while at < line.len() && in_word(line[at]) {
            at += 1;
        }
        let mut end = at;
        // Quotes and dashes at the end are not a part of it, except for the dropped letters of l' and goin'.
        while end > start + 1 && matches!(line[end - 1], '-' | '‑') {
            end -= 1;
        }
        out.push(Word { start, end, last: false });
    }
    if let Some(word) = out.last_mut() {
        word.last = true;
    }
    out
}

/// The parts that a word can be looked up from: l'eau from l' and from eau, mother-in-law from each of its words.
pub fn beginnings(line: &[char], word: Word) -> Vec<usize> {
    let mut out = vec![word.start];
    out.extend((word.start + 1..word.end).filter(|&i| is_joint(line[i - 1]) && line[i].is_alphanumeric()));
    out
}

/// Where a word that begins at `from` can end. The whole of it comes last.
pub fn ends(line: &[char], from: usize, word: Word) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, &letter) in line.iter().enumerate().take(word.end).skip(from + 1) {
        if is_joint(letter) {
            out.push(i);
            // The apostrophe belongs to l' and to qu'.
            if matches!(letter, '\'' | '’') && i + 1 < word.end {
                out.push(i + 1);
            }
        }
    }
    out.push(word.end);
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_of_a_line() {
        let split = |text: &str| {
            let line: Vec<char> = text.chars().collect();
            words(&line).into_iter().map(|w| line[w.start..w.end].iter().collect::<String>() + if w.last { "|" } else { "" }).collect::<Vec<_>>()
        };
        assert_eq!(split("¿Qué tal, señor? – Bien."), ["Qué", "tal|", "señor|", "Bien|"]);
        assert_eq!(split("- J'ai vu\nl’eau"), ["J'ai", "vu", "l’eau|"]);
        assert_eq!(split("My mother-in-law -- goin' home"), ["My", "mother-in-law", "goin'", "home|"]);
    }

    #[test]
    fn parts_of_a_word() {
        let line: Vec<char> = "l'eau".chars().collect();
        let word = words(&line)[0];
        assert_eq!(beginnings(&line, word), [0, 2]);
        assert_eq!(ends(&line, 0, word), [1, 2, 5]);
        assert_eq!(ends(&line, 2, word), [5]);
    }

    #[test]
    fn codes() {
        for (code, language) in [("de", German), ("deu", German), ("zh-CN", Chinese), ("cmn", Chinese), ("spa", Spanish), ("en-US", English), ("jpn", Japanese)] {
            assert_eq!(Language::of(code), Some(language));
        }
        assert_eq!(Language::of("ko"), None);
        assert_eq!(Language::of(""), None);
    }

    #[test]
    fn spellings() {
        assert!(German.variants("STRASSE").contains(&"Straße".into()));
        assert!(German.variants("Ging").contains(&"ging".into()));
        assert_eq!(French.variants("l’")[0], "l'");
        assert_eq!(Chinese.variants("学习"), ["学习"]);
    }
}
