//! Finds the dictionary forms a conjugated word can come from, with Yomitan's rules.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Deserialize)]
struct RawCondition {
    id: String,
    dictionary: bool,
    sub: Vec<String>,
}

#[derive(Deserialize)]
struct RawTransform {
    name: String,
    rules: Vec<(char, String, String, Vec<String>, Vec<String>)>,
}

#[derive(Deserialize)]
struct Raw {
    conditions: Vec<RawCondition>,
    transforms: Vec<RawTransform>,
}

struct Rule {
    transform: u16,
    whole_word: bool,
    from: String,
    to: String,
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

pub struct Deinflector {
    names: Vec<String>,
    dictionary_conditions: HashMap<String, u32>,
    rules: Vec<Rule>,
    /// Rules by the last character they remove.
    by_ending: HashMap<char, Vec<u16>>,
}

pub fn shared() -> &'static Deinflector {
    static SHARED: OnceLock<Deinflector> = OnceLock::new();
    SHARED.get_or_init(|| Deinflector::new(include_str!("../../assets/deinflect/japanese.json")))
}

impl Deinflector {
    fn new(json: &str) -> Self {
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
        for (t, transform) in raw.transforms.iter().enumerate() {
            for (kind, from, to, conditions_in, conditions_out) in &transform.rules {
                let ending = from.chars().next_back().expect("rules remove something");
                by_ending.entry(ending).or_default().push(rules.len() as u16);
                rules.push(Rule {
                    transform: t as u16,
                    whole_word: *kind == 'w',
                    from: from.clone(),
                    to: to.clone(),
                    conditions_in: combine(conditions_in),
                    conditions_out: combine(conditions_out),
                });
            }
        }
        let dictionary_conditions = raw.conditions.iter().filter(|c| c.dictionary).map(|c| (c.id.clone(), flags[&c.id])).collect();
        Self { names: raw.transforms.into_iter().map(|t| t.name).collect(), dictionary_conditions, rules, by_ending }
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
            let Some(rules) = text.chars().next_back().and_then(|c| self.by_ending.get(&c)) else { continue };
            for &index in rules {
                let rule = &self.rules[index as usize];
                if conditions != 0 && conditions & rule.conditions_in == 0 {
                    continue;
                }
                let Some(stem) = text.strip_suffix(rule.from.as_str()) else { continue };
                if rule.whole_word && !stem.is_empty() {
                    continue;
                }
                let next = if rule.whole_word { rule.to.clone() } else { format!("{stem}{}", rule.to) };
                if next.is_empty() || trace.len() > 12 {
                    continue;
                }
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
    pub fn steps(&self) -> usize {
        self.trace.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reaches(from: &str, to: &str, class: &str) -> Option<String> {
        let d = shared();
        d.deinflect(from)
            .into_iter()
            .filter(|f| f.text == to && (f.conditions == 0 || f.conditions & d.conditions_of(class) != 0))
            .min_by_key(Form::steps)
            .map(|f| d.explain(&f).join(" « "))
    }

    #[test]
    fn dictionary_forms() {
        assert!(reaches("食べさせられなかった", "食べる", "v1").unwrap().contains("causative"));
        assert!(reaches("行きました", "行く", "v5").is_some());
        assert!(reaches("静かだった", "静かだった", "").is_some());
        assert!(reaches("高くなかった", "高い", "adj-i").is_some());
        assert!(reaches("来なければ", "来る", "vk").is_some());
        assert!(reaches("勉強して", "勉強する", "vs").is_some());
        assert!(reaches("食べる", "食う", "v5").is_none());
        assert!(reaches("食べた", "食べる", "v5").is_none(), "wrong word class");
    }
}
