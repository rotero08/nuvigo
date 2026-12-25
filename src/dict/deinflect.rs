//! Finds the dictionary forms a conjugated word can come from, with Yomitan's rules. `tools/update-deinflection.mjs`
//! makes the files, and says what the kinds of rules are.

use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
struct RawCondition {
    id: String,
    dictionary: bool,
    sub: Vec<String>,
}

#[derive(Deserialize)]
struct RawTransform {
    name: String,
    rules: Vec<RawRule>,
}

/// Its kind, what it takes away and what comes there, the word classes before and after, and the same for a second place.
#[derive(Deserialize)]
struct RawRule(char, String, String, Vec<String>, Vec<String>, #[serde(default)] String, #[serde(default)] String);

#[derive(Deserialize)]
struct Raw {
    conditions: Vec<RawCondition>,
    transforms: Vec<RawTransform>,
    #[serde(default)]
    particles: HashSet<String>,
    #[serde(default)]
    between: HashSet<String>,
}

struct Rule {
    transform: u16,
    kind: char,
    from: String,
    to: String,
    other_from: String,
    other_to: String,
    conditions_in: u32,
    conditions_out: u32,
}

#[derive(Clone, Debug)]
pub struct Form {
    pub text: String,
    /// The word classes this form must have. 0 is the text as it was written: anything goes.
    pub conditions: u32,
    trace: Vec<u16>,
}

#[derive(Default)]
pub struct Deinflector {
    names: Vec<String>,
    dictionary_conditions: HashMap<String, u32>,
    rules: Vec<Rule>,
    /// Rules by the last character they remove.
    by_ending: HashMap<char, Vec<u16>>,
    /// Rules about the beginning of a word.
    beginnings: Vec<u16>,
    /// Words that a verb can have further on: geht … aus.
    pub particles: HashSet<String>,
    /// Words that cannot be between the two.
    pub between: HashSet<String>,
}

impl Rule {
    fn apply(&self, text: &str) -> Option<String> {
        Some(match self.kind {
            'w' => (text == self.from).then(|| self.to.clone())?,
            'p' => format!("{}{}", self.to, text.strip_prefix(self.from.as_str())?),
            'c' => {
                let stem = text.strip_suffix(self.from.as_str())?.strip_prefix(self.other_from.as_str()).filter(|s| !s.is_empty())?;
                format!("{}{stem}{}", self.other_to, self.to)
            }
            'i' => {
                let (before, after) = text.strip_suffix(self.from.as_str())?.split_once(self.other_from.as_str())?;
                format!("{before}{}{after}{}", self.other_to, self.to)
            }
            _ => format!("{}{}", text.strip_suffix(self.from.as_str())?, self.to),
        })
    }
}

impl Deinflector {
    pub fn new(json: &str) -> Self {
        let raw: Raw = serde_json::from_str(json).expect("deinflection rules are valid");
        let mut flags: HashMap<String, u32> = HashMap::new();
        let mut next = 0;
        while flags.len() < raw.conditions.len() {
            for c in &raw.conditions {
                if flags.contains_key(&c.id) {
                    continue;
                }
                if c.sub.is_empty() {
                    flags.insert(c.id.clone(), 1 << next);
                    next += 1;
                } else if let Some(all) = c.sub.iter().map(|s| flags.get(s)).collect::<Option<Vec<_>>>() {
                    let all = all.into_iter().fold(0, |a, b| a | b);
                    flags.insert(c.id.clone(), all);
                }
            }
        }
        let combine = |names: &[String]| names.iter().fold(0, |a, n| a | flags[n]);
        let mut rules = Vec::new();
        let mut by_ending: HashMap<char, Vec<u16>> = HashMap::new();
        let mut beginnings = Vec::new();
        for (t, transform) in raw.transforms.iter().enumerate() {
            for RawRule(kind, from, to, conditions_in, conditions_out, other_from, other_to) in &transform.rules {
                if *kind == 'p' {
                    beginnings.push(rules.len() as u16);
                } else {
                    let ending = from.chars().next_back().expect("rules remove something");
                    by_ending.entry(ending).or_default().push(rules.len() as u16);
                }
                rules.push(Rule {
                    transform: t as u16,
                    kind: *kind,
                    from: from.clone(),
                    to: to.clone(),
                    other_from: other_from.clone(),
                    other_to: other_to.clone(),
                    conditions_in: combine(conditions_in),
                    conditions_out: combine(conditions_out),
                });
            }
        }
        let dictionary_conditions = raw.conditions.iter().filter(|c| c.dictionary).map(|c| (c.id.clone(), flags[&c.id])).collect();
        Self {
            names: raw.transforms.into_iter().map(|t| t.name).collect(),
            dictionary_conditions,
            rules,
            by_ending,
            beginnings,
            particles: raw.particles,
            between: raw.between,
        }
    }

    /// The word classes of a dictionary entry, from its `rules` field ("v1 vt").
    pub fn conditions_of(&self, rules: &str) -> u32 {
        rules.split_whitespace().filter_map(|r| self.dictionary_conditions.get(r)).fold(0, |a, b| a | b)
    }

    pub fn deinflect(&self, text: &str) -> Vec<Form> {
        let mut out = vec![Form { text: text.into(), conditions: 0, trace: Vec::new() }];
        let mut at = 0;
        while at < out.len() && out.len() < 4096 {
            let Form { text, conditions, trace } = out[at].clone();
            at += 1;
            let rules = text.chars().next_back().and_then(|c| self.by_ending.get(&c));
            for &index in rules.into_iter().flatten().chain(&self.beginnings) {
                let rule = &self.rules[index as usize];
                if conditions != 0 && conditions & rule.conditions_in == 0 {
                    continue;
                }
                let Some(next) = rule.apply(&text).filter(|n| !n.is_empty() && trace.len() <= 12) else { continue };
                let mut next_trace = Vec::with_capacity(trace.len() + 1);
                next_trace.push(rule.transform);
                next_trace.extend_from_slice(&trace);
                out.push(Form { text: next, conditions: rule.conditions_out, trace: next_trace });
            }
        }
        out
    }

    /// From the dictionary form outwards: causative, passive, negative, past.
    pub fn explain(&self, form: &Form) -> Vec<&str> {
        form.trace.iter().map(|&t| self.names[t as usize].as_str()).collect()
    }
}

impl Form {
    /// A word as it stands somewhere.
    pub fn plain(text: String) -> Self {
        Self { text, conditions: 0, trace: Vec::new() }
    }

    /// The word that a dictionary points to from this form.
    pub fn pointed(&self, text: String) -> Self {
        Self { text, conditions: 0, trace: self.trace.clone() }
    }

    /// The same form with more words after it.
    pub fn with(&self, rest: &str) -> Self {
        Self { text: format!("{} {rest}", self.text), ..self.clone() }
    }

    pub fn steps(&self) -> usize {
        self.trace.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::dict::language::Language::{self, *};

    fn reach(language: Language, from: &str, to: &str, class: &str) -> Option<String> {
        let d = language.rules();
        d.deinflect(from)
            .into_iter()
            .filter(|f| f.text == to && (f.conditions == 0 || f.conditions & d.conditions_of(class) != 0))
            .min_by_key(Form::steps)
            .map(|f| d.explain(&f).join(" « "))
    }

    #[test]
    fn dictionary_forms() {
        let reaches = |from, to, class| reach(Japanese, from, to, class);
        assert!(reaches("食べさせられなかった", "食べる", "v1").unwrap().contains("causative"));
        assert!(reaches("行きました", "行く", "v5").is_some());
        assert!(reaches("静かだった", "静かだった", "").is_some());
        assert!(reaches("高くなかった", "高い", "adj-i").is_some());
        assert!(reaches("来なければ", "来る", "vk").is_some());
        assert!(reaches("勉強して", "勉強する", "vs").is_some());
        assert!(reaches("食べる", "食う", "v5").is_none());
        assert!(reaches("食べた", "食べる", "v5").is_none(), "wrong word class");
    }

    #[test]
    fn forms_of_the_other_languages() {
        for (language, from, to, class) in [
            (German, "gemacht", "machen", "v"),
            (German, "aufgemacht", "aufmachen", "v"),
            (German, "aufzumachen", "aufmachen", "v"),
            (German, "unklar", "klar", "adj"),
            (English, "stopped", "stop", "v"),
            (English, "happier", "happy", "adj"),
            (English, "goin'", "go", "v"),
            (Spanish, "cuento", "contar", "v"),
            (Spanish, "canciones", "canción", "n"),
            (French, "mangeons", "manger", "v"),
            (French, "chevaux", "cheval", "n"),
        ] {
            assert!(reach(language, from, to, class).is_some(), "{from} is a form of {to}");
        }
        assert!(reach(German, "gemacht", "machen", "n").is_none());
        assert_eq!(reach(Chinese, "学习", "学习", "").unwrap(), "");
        assert!(German.rules().particles.contains("aus") && English.rules().between.contains("into"));
    }
}
