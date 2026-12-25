//! Looks up the words that start at a point of a sentence.

use super::deinflect::Form;
use super::language::{self, Language};
use super::glossary::{self, Media};
use super::store::Dictionary;
use super::text;
use crate::config::Config;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

#[derive(Default)]
pub struct Library {
    dictionaries: RwLock<Vec<Arc<Dictionary>>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Tag {
    pub name: String,
    pub category: String,
    pub notes: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub value: Option<String>,
    #[serde(skip)]
    pub order: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Definition {
    /// Name of the dictionary file, and the row in it: enough to find the definition again.
    pub dictionary: String,
    pub id: i64,
    pub title: String,
    pub tags: Vec<Tag>,
    pub rules: String,
    pub score: f64,
    pub collapsed: bool,
    /// Ticked by default for cards.
    pub on_card: bool,
    pub html: Vec<String>,
    #[serde(skip)]
    pub glossary: Value,
}

#[derive(Clone, Debug, Serialize)]
pub struct Frequency {
    pub title: String,
    pub text: String,
    #[serde(skip)]
    pub value: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Accent {
    pub position: usize,
    pub nasal: Vec<usize>,
    pub devoice: Vec<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Pitch {
    pub title: String,
    pub mora: Vec<String>,
    pub accents: Vec<Accent>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Term {
    pub expression: String,
    pub reading: String,
    /// Where in the line it begins, and how many characters of the line it covers. Line breaks are not counted.
    pub start: usize,
    pub length: usize,
    pub conjugation: Vec<String>,
    pub tags: Vec<Tag>,
    pub frequencies: Vec<Frequency>,
    pub pitches: Vec<Pitch>,
    pub definitions: Vec<Definition>,
}

#[derive(Clone, Debug, Serialize)]
pub struct KanjiEntry {
    pub title: String,
    pub dictionary: String,
    pub onyomi: Vec<String>,
    pub kunyomi: Vec<String>,
    pub tags: Vec<Tag>,
    pub meanings: Vec<String>,
    pub stats: Vec<Tag>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Kanji {
    pub character: String,
    pub frequencies: Vec<Frequency>,
    pub entries: Vec<KanjiEntry>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Found {
    pub terms: Vec<Term>,
    pub kanji: Option<Kanji>,
}

struct Row {
    id: i64,
    expression: String,
    reading: String,
    tags: String,
    rules: String,
    score: f64,
    glossary: Vec<u8>,
    term_tags: String,
}

/// A piece of the line. The longest one is shown first, and `weight` is its length for that.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    start: usize,
    length: usize,
    weight: usize,
}

/// How a dictionary text can be reached from the subtitle.
struct Path {
    place: Place,
    form: Form,
    /// What dictionaries say about it when they have the form itself and point to the word: "past" for ging.
    said: Vec<String>,
}

impl Path {
    fn steps(&self) -> usize {
        self.form.steps() + self.said.len()
    }
}

/// Words that follow the first one of a phrase.
struct Rest {
    place: Place,
    first: Place,
    text: String,
}

struct Match {
    place: Place,
    steps: usize,
    conjugation: Vec<String>,
}

struct Links<'a>(&'a str, &'a str);

impl Media for Links<'_> {
    fn source(&mut self, path: &str) -> Option<String> {
        Some(format!("{}/media/{}/{}", self.0, self.1, percent_encoding::utf8_percent_encode(path, PATH)))
    }
}

const PATH: &percent_encoding::AsciiSet = &percent_encoding::CONTROLS.add(b' ').add(b'"').add(b'#').add(b'<').add(b'>').add(b'?').add(b'`').add(b'%');

impl Library {
    pub fn replace(&self, dictionaries: Vec<Dictionary>) {
        *self.dictionaries.write().unwrap() = dictionaries.into_iter().map(Arc::new).collect();
    }

    pub fn forget(&self, title: &str) {
        self.dictionaries.write().unwrap().retain(|d| d.title() != title);
    }

    pub fn all(&self) -> Vec<Arc<Dictionary>> {
        self.dictionaries.read().unwrap().clone()
    }

    pub fn by_key(&self, key: &str) -> Option<Arc<Dictionary>> {
        self.dictionaries.read().unwrap().iter().find(|d| d.key() == key).cloned()
    }

    /// The enabled ones for the language that is learned, in the order of the config file.
    pub fn in_order(&self, config: &Config) -> Vec<Arc<Dictionary>> {
        use super::store::matches;
        let c = &config.dictionaries;
        let mut list = self.all();
        list.retain(|d| d.is_for(config.search.language) && !c.disabled.iter().any(|n| matches(d.title(), n)));
        // An exact title comes before one that only starts the same.
        list.sort_by_key(|d| c.order.iter().position(|n| n == d.title()).or_else(|| c.order.iter().position(|n| matches(d.title(), n))).unwrap_or(usize::MAX));
        list
    }

    /// `text` starts with the word.
    pub fn search(&self, text: &str, config: &Config, base: &str) -> Result<Found> {
        let start = text.chars().position(|c| !config.search.language.spaced() || c.is_alphanumeric()).unwrap_or(0);
        self.search_at(text, start, config, base)
    }

    /// The words at one character of a line. `base` is where the popup can fetch pictures.
    pub fn search_at(&self, line: &str, at: usize, config: &Config, base: &str) -> Result<Found> {
        let language = config.search.language;
        let dictionaries = self.in_order(config);
        let line: Vec<char> = line.chars().collect();
        if at >= line.len() || dictionaries.is_empty() {
            return Ok(Found::default());
        }
        let deinflector = language.rules();
        let mut texts: HashMap<String, Vec<usize>> = HashMap::new();
        let mut paths: Vec<Path> = Vec::new();
        let mut lesser = HashSet::new(); // forms that were only reached from another form
        let mut rests: Vec<Rest> = Vec::new();
        let mut sentence_start = false;
        if language.spaced() {
            sentence_start = pieces(&line, at, language, &mut paths, &mut rests);
        } else {
            let chars: Vec<char> = line[at..].iter().copied().filter(|c| *c != '\n').take(config.search.max_length.clamp(1, 100)).collect();
            for length in (1..=chars.len()).rev() {
                let piece: String = chars[..length].iter().collect();
                if piece.trim().chars().count() != length {
                    continue;
                }
                let place = Place { start: at, length, weight: length };
                for variant in language.variants(&piece) {
                    paths.extend(deinflector.deinflect(&variant).into_iter().map(|form| Path { place, form, said: Vec::new() }));
                }
            }
        }

        // Dictionaries for languages with many irregular words have their forms too, which point to the word: ging to
        // gehen. Those words are looked up after that, in every dictionary, and so are phrases that begin with them.
        let mut rows: Vec<Vec<Row>> = dictionaries.iter().map(|_| Vec::new()).collect();
        let mut done = 0;
        for _ in 0..3 {
            let mut wanted: Vec<&str> = Vec::new();
            for (i, path) in paths.iter().enumerate().skip(done) {
                match texts.get_mut(&path.form.text) {
                    Some(all) => all.push(i),
                    None => {
                        texts.insert(path.form.text.clone(), vec![i]);
                        wanted.push(&path.form.text);
                    }
                }
            }
            done = paths.len();
            wanted.sort_unstable();
            if wanted.is_empty() {
                break;
            }
            let new = across(&dictionaries, |d| if d.info.terms == 0 { Ok(Vec::new()) } else { d.with(|c| find_rows(c, &wanted)) });
            let mut more = Vec::new();
            if language != Language::Japanese {
                for (d, rows) in dictionaries.iter().zip(&new) {
                    follow(d, rows, &texts, &paths, &rests, language, &mut more, &mut lesser);
                }
            }
            for (all, new) in rows.iter_mut().zip(new) {
                let known: HashSet<i64> = all.iter().map(|r| r.id).collect();
                all.extend(new.into_iter().filter(|r| !known.contains(&r.id)));
            }
            paths.extend(more);
        }
        let reached = |key: &str| texts.get(key).into_iter().flatten().map(|&i| &paths[i]);

        // Which words are reached with their word class confirmed by some dictionary.
        let classes = |row: &Row| deinflector.conditions_of(&row.rules);
        let mut confirmed: HashSet<(&str, &str, &str)> = HashSet::new();
        for row in rows.iter().flatten() {
            let class = classes(row);
            for key in [&row.expression, &row.reading] {
                for path in reached(key) {
                    if path.form.conditions & class != 0 {
                        confirmed.insert((&row.expression, reading_of(row), key));
                    }
                }
            }
        }

        let mut words: HashMap<(String, String), (Match, Vec<(usize, Row)>)> = HashMap::new();
        let mut order: Vec<(String, String)> = Vec::new();
        for (d, row) in rows.iter().enumerate().flat_map(|(d, rows)| rows.iter().map(move |r| (d, r))) {
            let class = classes(row);
            let mut best: Option<Match> = None;
            for key in [&row.expression, &row.reading] {
                for path in reached(key) {
                    // Dictionaries without word classes cannot reject a wrong conjugation themselves,
                    // so another dictionary has to know the word, or none of its entries has a class.
                    let fits = path.form.conditions == 0
                        || path.form.conditions & class != 0
                        || (class == 0
                            && row.rules.is_empty()
                            && (confirmed.contains(&(&row.expression, reading_of(row), key)) || !dictionaries[d].info.has_rules));
                    let steps = path.steps() + (!path.said.is_empty() && lesser.contains(key.as_str())) as usize;
                    let better = best.as_ref().is_none_or(|b| (path.place.weight, Reverse(steps)) > (b.place.weight, Reverse(b.steps)));
                    if fits && better {
                        let rules = deinflector.explain(&path.form).into_iter().map(String::from);
                        best = Some(Match { place: path.place, steps, conjugation: path.said.iter().cloned().chain(rules).collect() });
                    }
                }
            }
            let Some(found) = best else { continue };
            let key = (row.expression.clone(), reading_of(row).to_string());
            let entry = words.entry(key.clone()).or_insert_with(|| {
                order.push(key);
                (Match { place: Place { start: at, length: 0, weight: 0 }, steps: usize::MAX, conjugation: Vec::new() }, Vec::new())
            });
            if (found.place.weight, Reverse(found.steps)) > (entry.0.place.weight, Reverse(entry.0.steps)) {
                entry.0 = found;
            }
            entry.1.push((d, row.copy()));
        }

        // A dictionary that repeats a kana-only entry for a word written with kanji is folded into it.
        struct Candidate {
            term: Term,
            weight: usize,
            steps: usize,
            score: f64,
            exact: bool,
            /// A preposition, an article and the like.
            small: bool,
            /// It is so much more usual than the word that is written like this that it is meant: "est" is être.
            ahead: bool,
            /// How much is said about it. In dictionaries without frequencies, usual words have the long entries.
            size: usize,
        }
        let mut terms: Vec<Candidate> = Vec::new();
        for key in order {
            let Some((found, rows)) = words.remove(&key) else { continue };
            let (expression, reading) = key;
            let Place { start, length, weight } = found.place;
            let matched: String = line[start..].iter().filter(|c| **c != '\n').take(length).collect();
            let score = rows.iter().map(|(_, r)| r.score).fold(f64::MIN, f64::max);
            let old = |r: &Row| r.tags.split(' ').any(|t| matches!(t, "obs" | "arch" | "dated" | "rare"));
            let size = match language {
                Language::Japanese => 0,
                Language::Chinese => rows.iter().map(|(d, r)| meanings(&dictionaries[*d], r, &expression, &reading)).sum(),
                _ => rows.iter().map(|(_, r)| r.glossary.len() / if old(r) { 4 } else { 1 }).sum(),
            };
            let small = language.spaced() && rows.iter().any(|(_, r)| r.tags.split(' ').any(|t| matches!(t, "prep" | "pron" | "artic" | "article" | "det" | "conj" | "ptcl")));
            let exact = expression == matched
                || match language {
                    // The first word of a sentence has a capital whatever it is.
                    _ if language.spaced() => found.steps == 0 && sentence_start,
                    _ => found.steps > 0 && matched.starts_with(expression.chars().next().unwrap_or(' ')),
                };
            let term = Term {
                reading: if reading == expression { String::new() } else { reading },
                start,
                length,
                conjugation: found.conjugation,
                tags: Vec::new(),
                frequencies: Vec::new(),
                pitches: Vec::new(),
                definitions: rows
                    .into_iter()
                    .map(|(d, r)| Definition {
                        dictionary: dictionaries[d].key().into(),
                        id: r.id,
                        title: dictionaries[d].title().into(),
                        tags: tag_names(&r.tags),
                        rules: r.rules,
                        score: r.score,
                        collapsed: false,
                        on_card: true,
                        html: Vec::new(),
                        glossary: dictionaries[d].unpack(&r.glossary).unwrap_or(Value::Null),
                    })
                    .collect(),
                expression,
            };
            // "habe" is hardly the noun Habe.
            let capital = language.spaced() && term.expression.starts_with(char::is_uppercase) && matched.starts_with(char::is_lowercase);
            terms.push(Candidate { term, weight, steps: found.steps + if capital { 2 } else { 0 }, score, exact, small, ahead: false, size });
        }
        if language.spaced() {
            // In the middle of a German sentence, a capital says that it is the noun.
            let noun = language == Language::German && !sentence_start;
            let says = |t: &Candidate| t.term.definitions.iter().any(|d| !d.glossary.as_array().is_some_and(|g| g.iter().all(Value::is_array)));
            let written: Vec<(usize, usize, bool)> =
                terms.iter().filter(|t| t.steps == 0 && says(t) && !(noun && t.term.expression.starts_with(char::is_uppercase))).map(|t| (t.weight, t.size, t.small)).collect();
            for t in terms.iter_mut().filter(|t| t.steps == 1) {
                let mut rivals = written.iter().filter(|w| w.0 == t.weight).peekable();
                t.ahead = rivals.peek().is_some() && rivals.all(|w| !w.2 && t.size * 10 > w.1 * 24);
            }
        }

        let frequency_name = config.dictionaries.sort_by_frequency.trim();
        self.add_frequencies(&mut terms.iter_mut().map(|t| &mut t.term).collect::<Vec<_>>(), &dictionaries)?;
        let ranked_by = match frequency_name {
            "" => None,
            // The first frequency dictionary where a smaller number means a more common word.
            "auto" => dictionaries.iter().find(|d| {
                d.info.meta > 0 && d.info.frequency_mode != "occurrence-based" && terms.iter().any(|t| t.term.frequencies.iter().any(|f| f.title == d.title()))
            }),
            name => dictionaries.iter().find(|d| super::store::matches(d.title(), name)),
        }
        .map(|d| (d.title(), d.info.frequency_mode == "occurrence-based"));
        let rank = |t: &Term| -> f64 {
            let Some((title, more_is_common)) = ranked_by else { return 0.0 };
            // Numbers marked with ㋕ are about the word written in kana.
            let kana = !t.expression.chars().any(text::is_kanji);
            let own = |f: &&Frequency| f.title == title && (kana || !f.text.contains('㋕'));
            match t.frequencies.iter().find(own).and_then(|f| f.value) {
                Some(n) if more_is_common => -n,
                Some(n) => n,
                None => f64::MAX,
            }
        };
        terms.sort_by(|a, b| {
            b.weight
                .cmp(&a.weight)
                .then(b.ahead.cmp(&a.ahead))
                .then(b.exact.cmp(&a.exact))
                .then(a.steps.cmp(&b.steps))
                // At the start of a sentence "Ich" is the pronoun, and not the noun.
                .then((sentence_start && b.small).cmp(&(sentence_start && a.small)))
                .then(a.term.length.cmp(&b.term.length))
                .then(rank(&a.term).total_cmp(&rank(&b.term)))
                .then(b.score.total_cmp(&a.score))
                .then(b.size.cmp(&a.size))
                .then(b.term.expression.chars().count().cmp(&a.term.expression.chars().count()))
        });
        let mut terms: Vec<Term> = terms.into_iter().map(|t| t.term).collect();
        // Entries that only have pointers to other entries say nothing.
        for term in &mut terms {
            term.definitions.retain(|d| d.glossary.as_array().is_some_and(|items| items.iter().any(|i| !i.is_array())));
        }
        terms.retain(|t| !t.definitions.is_empty());
        terms.truncate(config.search.max_results.clamp(1, 200));

        self.describe(&mut terms, config, &dictionaries, base)?;
        let kanji = match line[at] {
            c if config.search.kanji && text::is_kanji(c) => self.kanji(c, &dictionaries)?,
            _ => None,
        };
        Ok(Found { terms, kanji })
    }

    /// Definitions as HTML, names of the tags, folding.
    fn describe(&self, terms: &mut [Term], config: &Config, dictionaries: &[Arc<Dictionary>], base: &str) -> Result<()> {
        use super::store::matches;
        let c = &config.dictionaries;
        for term in terms {
            let mut term_tags: Vec<Tag> = Vec::new();
            for definition in &mut term.definitions {
                let Some(d) = dictionaries.iter().find(|d| d.key() == definition.dictionary) else { continue };
                d.with(|db| {
                    for tag in &mut definition.tags {
                        fill_tag(db, tag)?;
                    }
                    let own: String = db.prepare_cached("SELECT term_tags FROM term WHERE id = ?")?.query_row([definition.id], |r| r.get(0))?;
                    for mut tag in tag_names(&own) {
                        fill_tag(db, &mut tag)?;
                        if !term_tags.iter().any(|t| t.name == tag.name) {
                            term_tags.push(tag);
                        }
                    }
                    Ok(())
                })?;
                definition.tags.sort_by(|a, b| a.order.total_cmp(&b.order));
                definition.collapsed = c.collapsed.iter().any(|n| matches(d.title(), n));
                definition.on_card = !c.not_on_cards.iter().any(|n| matches(d.title(), n));
                definition.html = glossary::render(&definition.glossary, &mut Links(base, d.key()));
            }
            term_tags.sort_by(|a, b| a.order.total_cmp(&b.order));
            term.tags = term_tags;
        }
        Ok(())
    }

    /// Frequencies and pitch accents for these words.
    fn add_frequencies(&self, terms: &mut [&mut Term], dictionaries: &[Arc<Dictionary>]) -> Result<()> {
        let mut wanted: Vec<String> = terms.iter().map(|t| t.expression.clone()).collect();
        wanted.sort_unstable();
        wanted.dedup();
        let found = across(dictionaries, |d| {
            if d.info.meta == 0 {
                return Ok(Vec::new());
            }
            d.with(|c| {
                let mut statement = c.prepare_cached("SELECT mode, data FROM term_meta WHERE expression = ? ORDER BY id")?;
                let mut out: Vec<(String, String, Value)> = Vec::new();
                for word in &wanted {
                    for row in statement.query_map([word], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
                        let (mode, data) = row?;
                        out.push((word.clone(), mode, serde_json::from_str(&data).unwrap_or(Value::Null)));
                    }
                }
                Ok(out)
            })
        });
        for term in terms {
            let reading = if term.reading.is_empty() { term.expression.clone() } else { term.reading.clone() };
            for (d, rows) in dictionaries.iter().zip(&found) {
                let title = d.title();
                let mut accents: Vec<Accent> = Vec::new();
                for (_, mode, data) in rows.iter().filter(|r| r.0 == term.expression) {
                    let own = data.get("reading").and_then(Value::as_str);
                    if own.is_some_and(|r| !r.is_empty() && text::hiragana(r) != text::hiragana(&reading)) {
                        continue;
                    }
                    match mode.as_str() {
                        "freq" => {
                            let value = if own.is_some() { data.get("frequency").unwrap_or(&Value::Null) } else { data };
                            if let Some((text, value)) = frequency(value)
                                && !term.frequencies.iter().any(|f| f.title == title && f.text == text)
                            {
                                term.frequencies.push(Frequency { title: title.into(), text, value });
                            }
                        }
                        "pitch" => {
                            for p in data.get("pitches").and_then(Value::as_array).into_iter().flatten() {
                                let Some(position) = downstep(&p["position"]) else { continue };
                                if !accents.iter().any(|a| a.position == position) {
                                    accents.push(Accent { position, nasal: numbers(&p["nasal"]), devoice: numbers(&p["devoice"]) });
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if !accents.is_empty() {
                    term.pitches.push(Pitch { title: title.into(), mora: text::mora(&reading), accents });
                }
            }
        }
        Ok(())
    }

    pub fn kanji(&self, character: char, dictionaries: &[Arc<Dictionary>]) -> Result<Option<Kanji>> {
        let character = character.to_string();
        let mut out = Kanji { character: character.clone(), frequencies: Vec::new(), entries: Vec::new() };
        for d in dictionaries {
            d.with(|c| {
                if d.info.meta > 0 {
                    let mut statement = c.prepare_cached("SELECT data FROM kanji_meta WHERE character = ? AND mode = 'freq' ORDER BY id")?;
                    for data in statement.query_map([&character], |r| r.get::<_, String>(0))? {
                        if let Some((text, value)) = frequency(&serde_json::from_str(&data?).unwrap_or(Value::Null)) {
                            out.frequencies.push(Frequency { title: d.title().into(), text, value });
                        }
                    }
                }
                if d.info.kanji > 0 {
                    let mut statement = c.prepare_cached("SELECT onyomi, kunyomi, tags, meanings, stats FROM kanji WHERE character = ? ORDER BY id")?;
                    let rows = statement.query_map([&character], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?))
                    })?;
                    for row in rows {
                        let (onyomi, kunyomi, tags, meanings, stats) = row?;
                        let split = |s: &str| s.split_whitespace().map(String::from).collect();
                        let mut tags = tag_names(&tags);
                        for tag in &mut tags {
                            fill_tag(c, tag)?;
                        }
                        tags.sort_by(|a, b| a.order.total_cmp(&b.order));
                        let meanings: Vec<Value> = serde_json::from_str(&meanings).unwrap_or_default();
                        let stats: serde_json::Map<String, Value> = serde_json::from_str(&stats).unwrap_or_default();
                        let mut stats: Vec<Tag> = stats
                            .into_iter()
                            .map(|(name, value)| Tag { value: Some(value.as_str().map_or(value.to_string(), String::from)), ..named(&name) })
                            .collect();
                        for stat in &mut stats {
                            fill_tag(c, stat)?;
                        }
                        stats.sort_by(|a, b| a.order.total_cmp(&b.order));
                        out.entries.push(KanjiEntry {
                            title: d.title().into(),
                            dictionary: d.key().into(),
                            onyomi: split(&onyomi),
                            kunyomi: split(&kunyomi),
                            tags,
                            meanings: meanings.iter().map(|m| m.as_str().map_or(m.to_string(), String::from)).collect(),
                            stats,
                        });
                    }
                }
                Ok(())
            })?;
        }
        Ok((!out.entries.is_empty()).then_some(out))
    }

    /// Readings for the kanji of a sentence, from the longest words that match.
    pub fn readings(&self, sentence: &str, config: &Config) -> Result<Vec<text::Ruby>> {
        let config = {
            let mut c = config.clone();
            c.search.max_results = 1;
            c.search.max_length = 12;
            c.search.kanji = false;
            c
        };
        let chars: Vec<char> = sentence.chars().collect();
        let mut out: Vec<text::Ruby> = Vec::new();
        let plain = |c: char, out: &mut Vec<text::Ruby>| match out.last_mut() {
            Some(last) if last.reading.is_empty() => last.text.push(c),
            _ => out.push(text::Ruby { text: c.into(), reading: String::new() }),
        };
        let mut at = 0;
        let readable = !config.search.language.spaced();
        while at < chars.len() {
            if !readable || !text::is_kanji(chars[at]) {
                plain(chars[at], &mut out);
                at += 1;
                continue;
            }
            let rest: String = chars[at..].iter().collect();
            let found = self.search(&rest, &config, "")?;
            let Some(term) = found.terms.into_iter().next().filter(|t| !t.reading.is_empty()) else {
                plain(chars[at], &mut out);
                at += 1;
                continue;
            };
            // Only the parts written in kanji are taken from the word, its ending is in the sentence.
            let mut position = at;
            for ruby in text::furigana(&term.expression, &term.reading) {
                let size = ruby.text.chars().count();
                if ruby.reading.is_empty() || chars.get(position..position + size).is_none_or(|c| !c.iter().copied().eq(ruby.text.chars())) {
                    break_or_push(&chars, &mut position, size, &ruby, &mut out, &plain);
                    continue;
                }
                out.push(ruby);
                position += size;
            }
            at = position.max(at + 1);
        }
        Ok(out)
    }
}

/// Kana between two kanji parts of a word is copied from the sentence as long as it agrees.
fn break_or_push(chars: &[char], position: &mut usize, size: usize, ruby: &text::Ruby, out: &mut Vec<text::Ruby>, plain: &impl Fn(char, &mut Vec<text::Ruby>)) {
    let same = chars.get(*position..*position + size).is_some_and(|c| c.iter().copied().eq(ruby.text.chars()));
    if ruby.reading.is_empty() && same {
        for c in &chars[*position..*position + size] {
            plain(*c, out);
        }
        *position += size;
    }
}

impl Row {
    fn copy(&self) -> Row {
        Row {
            id: self.id,
            expression: String::new(),
            reading: String::new(),
            tags: self.tags.clone(),
            rules: self.rules.clone(),
            score: self.score,
            glossary: self.glossary.clone(),
            term_tags: self.term_tags.clone(),
        }
    }
}

/// The pieces of a line in a language with spaces that can be a word or a phrase, and hold the character at `at`: the
/// word itself, parts of one like l'eau, and the word with the ones after it. Says whether it begins a sentence.
fn pieces(line: &[char], at: usize, language: Language, paths: &mut Vec<Path>, rests: &mut Vec<Rest>) -> bool {
    const PHRASE: usize = 6;
    const APART: usize = 9;
    // After these a German verb has got its second part.
    const NEXT: [&str; 12] = ["und", "oder", "aber", "denn", "sondern", "als", "wie", "dass", "weil", "wenn", "ob", "zu"];
    let rules = language.rules();
    let words = language::words(line);
    let Some(own) = words.iter().position(|w| (w.start..w.end).contains(&at)) else { return false };
    let word = words[own];
    let size = |from: usize, to: usize| line[from..to].iter().filter(|c| **c != '\n').count();
    let text = |from: usize, to: usize| line[from..to].iter().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = |w: &language::Word| text(w.start, w.end).to_lowercase();
    for start in language::beginnings(line, word).into_iter().filter(|&s| s <= at) {
        let mut whole = Vec::new();
        let first = Place { start, length: size(start, word.end), weight: size(start, word.end) };
        for end in language::ends(line, start, word).into_iter().filter(|&e| e > at) {
            let length = size(start, end);
            for variant in language.variants(&text(start, end)) {
                let forms = rules.deinflect(&variant);
                if end == word.end {
                    whole.extend(forms.iter().cloned());
                }
                paths.extend(forms.into_iter().map(|form| Path { place: Place { start, length, weight: length }, form, said: Vec::new() }));
            }
        }
        let mut found = Vec::new();
        for next in own + 1..words.len().min(own + APART) {
            if words[next - 1].last {
                break;
            }
            let length = size(start, words[next].end);
            if next < own + PHRASE {
                found.push((Place { start, length, weight: length }, text(word.end, words[next].end)));
            }
            // geht … aus and pick … up. In English the small word is often about something else, so the verb comes first.
            let ends = language != Language::German || words[next].last || words.get(next + 1).is_some_and(|w| NEXT.contains(&lower(w).as_str()));
            if next > own + 1 && ends && rules.particles.contains(&lower(&words[next])) {
                let weight = if language == Language::German { length } else { first.weight };
                found.push((Place { start, length, weight }, lower(&words[next])));
            }
            if rules.between.contains(&lower(&words[next])) {
                // Only phrases can go on after it.
                if next >= own + PHRASE {
                    break;
                }
            }
        }
        for (place, rest) in found {
            for variant in language.variants(&text(start, word.end)) {
                paths.push(Path { place, form: Form::plain(format!("{variant} {rest}")), said: Vec::new() });
            }
            paths.extend(whole.iter().filter(|f| f.steps() > 0).map(|f| Path { place, form: f.with(&rest), said: Vec::new() }));
            rests.push(Rest { place, first, text: rest });
        }
    }
    own == 0 || words[own - 1].last
}

/// Adds the words that the forms in these rows point to.
fn follow(d: &Dictionary, rows: &[Row], texts: &HashMap<String, Vec<usize>>, paths: &[Path], rests: &[Rest], language: Language, more: &mut Vec<Path>, lesser: &mut HashSet<String>) {
    let points = |row: &Row| -> Option<Vec<(String, String)>> {
        let glossary = d.unpack(&row.glossary).ok()?;
        let items = glossary.as_array().filter(|items| !items.is_empty())?;
        let mut all: Vec<_> =
            items.iter().map(|i| Some((i.get(0)?.as_str()?.to_string(), i.get(1)?.get(0).and_then(Value::as_str).unwrap_or_default().to_string()))).collect::<Option<_>>()?;
        // "mangé" can be other things, but it is hardly ever said for them. The first one of a word counts.
        all.sort_by_key(|(_, how)| !how.contains("participle"));
        Some(all)
    };
    // Tables of pronouns have all persons in them, and "sie" is no form of "ich".
    let closed: HashSet<&str> =
        rows.iter().filter(|r| r.rules.split(' ').chain(r.tags.split(' ')).any(|c| matches!(c, "pron" | "article" | "artic" | "det"))).map(|r| r.expression.as_str()).collect();
    let words: HashSet<&str> = rows.iter().filter(|r| r.tags != "non-lemma").map(|r| r.expression.as_str()).collect();
    for row in rows.iter().filter(|r| (r.tags == "non-lemma" || r.rules.is_empty()) && !closed.contains(r.expression.as_str())) {
        let Some(targets) = points(row) else { continue };
        for path in texts.get(&row.expression).into_iter().flatten().map(|&i| &paths[i]) {
            // Some tables have every form point to all others: went to go, and to going, which points to go as well.
            if !path.said.is_empty() && targets.iter().any(|(t, _)| *t != path.form.text && paths.iter().any(|p| p.place == path.place && p.form.text == *t)) {
                lesser.insert(path.form.text.clone());
            }
            // Two guesses in a row are one too many. Only "children's" needs it.
            if path.form.steps() > 0 && language != Language::English {
                continue;
            }
            let mut add = |place: Place, text: String, how: &str| {
                let there = more.iter().chain(paths).any(|p| p.place == place && p.form.text == text && p.steps() <= path.steps() + 1);
                if !there {
                    let said = [how.to_string()].into_iter().chain(path.said.iter().cloned()).collect();
                    more.push(Path { place, form: path.form.pointed(text), said });
                }
            };
            for (target, how) in &targets {
                let how = match how.split(" only used in ").next().unwrap_or_default() {
                    how if how.starts_with("redirected from ") => "form",
                    how => how,
                };
                // "pick" is also said for "pick 'em", but it is a word itself.
                if (how == "alternative" || !path.said.is_empty()) && words.contains(row.expression.as_str()) {
                    continue;
                }
                add(path.place, target.clone(), how);
                for rest in rests.iter().filter(|r| r.first == path.place) {
                    add(rest.place, format!("{target} {}", rest.text), how);
                }
            }
        }
    }
}

/// How much an entry for Chinese says. A syllable without a tone is the usual particle: 了 is le before it is liǎo.
fn meanings(d: &Dictionary, row: &Row, expression: &str, reading: &str) -> usize {
    let toned = reading.chars().any(|c| "āáǎàēéěèīíǐìōóǒòūúǔùǖǘǚǜ".contains(c));
    let glossary = d.unpack(&row.glossary).unwrap_or(Value::Null).to_string();
    glossary.matches(r#""tag":"li""#).count().max(1) * if toned || expression.chars().count() > 1 { 1 } else { 4 }
}

fn reading_of(row: &Row) -> &str {
    if row.reading.is_empty() { &row.expression } else { &row.reading }
}

fn find_rows(connection: &Connection, wanted: &[&str]) -> Result<Vec<Row>> {
    let mut out: Vec<Row> = Vec::new();
    let mut seen: HashSet<i64> = HashSet::new();
    for column in ["expression", "reading"] {
        let mut statement = connection.prepare_cached(&format!(
            "SELECT id, expression, reading, tags, rules, score, glossary, term_tags FROM term WHERE {column} = ?{}",
            if column == "reading" { " AND reading != ''" } else { "" }
        ))?;
        for text in wanted {
            let mut rows = statement.query([text])?;
            while let Some(r) = rows.next()? {
                let id = r.get(0)?;
                if seen.insert(id) {
                    out.push(Row {
                        id,
                        expression: r.get(1)?,
                        reading: r.get(2)?,
                        tags: r.get(3)?,
                        rules: r.get(4)?,
                        score: r.get(5)?,
                        glossary: r.get(6)?,
                        term_tags: r.get(7)?,
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.id.cmp(&b.id)));
    Ok(out)
}

/// Runs the same question on every dictionary at once. One that fails gives nothing.
fn across<T: Send + Default>(dictionaries: &[Arc<Dictionary>], ask: impl Fn(&Dictionary) -> Result<T> + Sync) -> Vec<T> {
    let ask = &ask;
    std::thread::scope(|scope| {
        let handles: Vec<_> = dictionaries
            .iter()
            .map(|d| {
                scope.spawn(move || {
                    ask(d).unwrap_or_else(|e| {
                        crate::log!("{}: {e:#}", d.title());
                        T::default()
                    })
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap_or_default()).collect()
    })
}

fn named(name: &str) -> Tag {
    Tag { name: name.into(), category: String::new(), notes: String::new(), value: None, order: 0.0 }
}

fn tag_names(list: &str) -> Vec<Tag> {
    list.split_whitespace().map(named).collect()
}

fn fill_tag(connection: &Connection, tag: &mut Tag) -> Result<()> {
    let found = connection
        .prepare_cached("SELECT category, notes, ord FROM tag WHERE name = ?")?
        .query_row([&tag.name], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?;
    if let Some((category, notes, order)) = found {
        (tag.category, tag.notes, tag.order) = (category, notes, order);
    }
    Ok(())
}

/// The text to show and the number behind it.
fn frequency(value: &Value) -> Option<(String, Option<f64>)> {
    match value {
        Value::Number(n) => Some((n.to_string(), n.as_f64())),
        Value::String(s) => Some((s.clone(), leading_number(s))),
        Value::Object(o) => {
            let number = o.get("value").and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(leading_number)));
            let text = match o.get("displayValue") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Number(n)) => n.to_string(),
                _ => o.get("value").map(|v| v.as_str().map_or(v.to_string(), String::from))?,
            };
            Some((text, number))
        }
        _ => None,
    }
}

/// The number a frequency starts with. Stars count too: ★★★ is 60 of 100.
pub fn leading_number(text: &str) -> Option<f64> {
    let digits: String = text.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    if let Ok(n) = digits.parse() {
        return Some(n);
    }
    let stars = text.chars().count();
    (stars > 0 && stars <= 5 && text.chars().all(|c| c == '★')).then_some(stars as f64 * 20.0)
}

/// Position of the pitch drop. Newer dictionaries write the pattern out: "LHHL".
fn downstep(position: &Value) -> Option<usize> {
    if let Some(n) = position.as_u64() {
        return Some(n as usize);
    }
    let pattern: Vec<char> = position.as_str()?.chars().collect();
    Some(pattern.windows(2).position(|w| w == ['H', 'L']).map_or(0, |i| i + 1))
}

fn numbers(value: &Value) -> Vec<usize> {
    match value {
        Value::Number(n) => n.as_u64().map(|n| n as usize).into_iter().collect(),
        Value::Array(a) => a.iter().filter_map(Value::as_u64).map(|n| n as usize).collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict::{import, store};
    use std::path::Path as File;

    /// Dictionaries out of a few rows: [title, language, rows of a term bank].
    fn library(folder: &File, dictionaries: &[(&str, &str, &str)]) -> Library {
        use std::io::Write;
        std::fs::create_dir_all(folder).unwrap();
        for (title, language, rows) in dictionaries {
            let archive = folder.join("test.zip");
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
            let index = format!(r#"{{"title": "{title}", "format": 3, "revision": "1", "sourceLanguage": "{language}"}}"#);
            for (name, text) in [("index.json", index.as_str()), ("term_bank_1.json", rows)] {
                zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(text.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
            import::yomitan(&archive, folder, &|_| ()).unwrap();
        }
        let library = Library::default();
        library.replace(store::open_all(folder));
        library
    }

    /// The words that `at` in a line gives, each with the part of the line that it covers.
    fn look(library: &Library, language: Language, line: &str, at: &str) -> Vec<String> {
        let mut config = Config::default();
        config.search.language = language;
        let at = line[..line.find(at).unwrap()].chars().count();
        let found = library.search_at(line, at, &config, "").unwrap();
        let covered = |t: &Term| line.chars().skip(t.start).filter(|c| *c != '\n').take(t.length).collect::<String>();
        found.terms.iter().map(|t| format!("{} = {}", covered(t), t.expression)).collect()
    }

    #[test]
    fn words_of_every_language() {
        let folder = std::env::temp_dir().join(format!("nuvigo-languages-{}", std::process::id()));
        let library = library(
            &folder,
            &[
                (
                    "German",
                    "de",
                    r#"[["gehen", "", "v", "v", 0, ["to go"], 1, ""], ["ausgehen", "", "v", "v", 0, ["to go out"], 2, ""], ["ging", "", "non-lemma", "", 0, [["gehen", ["past"]]], 3, ""],
                        ["ging aus", "", "non-lemma", "", 0, [["ausgehen", ["past"]]], 4, ""], ["Haus", "", "n", "n", 0, ["house"], 5, ""], ["Häuser", "", "non-lemma", "", 0, [["Haus", ["plural"]]], 6, ""],
                        ["er", "", "pron", "pron", 0, ["he"], 7, ""], ["ich", "", "pron", "pron", 0, ["I"], 8, ""], ["er", "", "non-lemma", "", 0, [["ich", ["third person"]]], 9, ""], ["machen", "", "v", "v", 0, ["to make"], 10, ""],
                        ["haben", "", "v", "v", 0, ["to have"], 11, ""], ["habe", "", "non-lemma", "", 0, [["haben", ["first person"]]], 12, ""], ["Habe", "", "n", "n", 0, ["belongings"], 13, ""],
                        ["Ich", "", "n", "n", 0, ["the ego, which is what somebody is"], 14, ""]]"#,
                ),
                (
                    "French",
                    "fr",
                    r#"[["eau", "", "n", "n", 0, ["water"], 1, ""], ["l'", "", "", "article", 0, ["the"], 2, ""], ["aujourd'hui", "", "", "adv", 0, ["today"], 3, ""], ["manger", "", "", "v", 0, ["to eat"], 4, ""]]"#,
                ),
                (
                    "English",
                    "en",
                    r#"[["pick up", "", "", "v", 0, ["to lift"], 1, ""], ["pick", "", "", "v", 0, ["to choose"], 2, ""], ["mother-in-law", "", "", "n", 0, ["a relative"], 3, ""], ["law", "", "", "n", 0, ["a rule"], 4, ""],
                        ["go", "", "v", "", 0, ["to move"], 5, ""], ["going", "", "n", "", 0, ["the ground for walking, which can be good or bad"], 6, ""],
                        ["went", "", "non-lemma", "", 0, [["going", ["past"]]], 7, ""], ["went", "", "non-lemma", "", 0, [["go", ["past"]]], 8, ""], ["going", "", "non-lemma", "", 0, [["go", ["participle"]]], 9, ""]]"#,
                ),
                (
                    "Spanish",
                    "es",
                    r#"[["echar de menos", "", "", "v", 0, ["to miss"], 1, ""], ["echar", "", "", "v", 0, ["to throw"], 2, ""], ["contar", "", "", "v", 0, ["to tell"], 3, ""]]"#,
                ),
                (
                    "Chinese",
                    "zh",
                    r#"[["学习", "xuéxí", "", "", 0, ["to learn"], 1, ""], ["学", "xué", "", "", 0, ["to study"], 2, ""], ["習", "xí", "", "", 0, ["to practice"], 3, ""]]"#,
                ),
                ("Japanese", "", r#"[["学習", "がくしゅう", "n", "vs", 0, ["learning"], 1, ""], ["学", "がく", "n", "", 0, ["science"], 2, ""]]"#),
            ],
        );
        use Language::*;
        assert_eq!(look(&library, German, "Er ging gestern\nAbend aus.", "ing"), ["ging gesternAbend aus = ausgehen", "ging = gehen"]);
        assert_eq!(look(&library, German, "Er ging aus dem Haus.", "ging"), ["ging aus = ausgehen", "ging = gehen"]);
        assert_eq!(look(&library, German, "HÄUSER", "S"), ["HÄUSER = Haus"]);
        assert_eq!(look(&library, German, "Was hat er gemacht?", "gem"), ["gemacht = machen"]);
        assert_eq!(look(&library, German, "Was hat er gemacht?", "er"), ["er = er"]);
        assert_eq!(look(&library, German, "Ich habe es.", "Ich"), ["Ich = ich", "Ich = Ich"]);
        assert_eq!(look(&library, German, "Ich habe es.", "habe"), ["habe = haben", "habe = Habe"]);
        assert_eq!(look(&library, English, "They went home", "went"), ["went = go", "went = going"]);
        assert_eq!(look(&library, French, "J'ai vu l’eau.", "eau"), ["eau = eau"]);
        assert_eq!(look(&library, French, "J'ai vu l’eau.", "l"), ["l’ = l'"]);
        assert_eq!(look(&library, French, "Aujourd'hui nous mangeons", "hui"), ["Aujourd'hui = aujourd'hui"]);
        assert_eq!(look(&library, French, "Aujourd'hui nous mangeons", "ons"), ["mangeons = manger"]);
        assert_eq!(look(&library, English, "He picked the phone up.", "picked"), ["picked = pick", "picked the phone up = pick up"]);
        assert_eq!(look(&library, English, "My mother-in-law", "law"), ["mother-in-law = mother-in-law", "law = law"]);
        assert_eq!(look(&library, Spanish, "Te echo de menos", "echo"), ["echo de menos = echar de menos", "echo = echar"]);
        assert_eq!(look(&library, Spanish, "¡Cuento contigo!", "Cu"), ["Cuento = contar"]);
        assert_eq!(look(&library, Chinese, "我在学习", "学"), ["学习 = 学习", "学 = 学"]);
        assert_eq!(look(&library, Japanese, "学習する", "学"), ["学習 = 学習", "学 = 学"]);
        assert_eq!(look(&library, Chinese, "学習する", "学"), ["学 = 学"], "only what belongs to the language");
        assert!(look(&library, German, "Ja, ging", ",").is_empty());
        drop(library);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// `NUVIGO_LOOK="de|Er ging gestern aus.|ging" cargo test look_around -- --nocapture --ignored`, with the .db files of
    /// `NUVIGO_DICTIONARIES`. Several lines are possible.
    #[test]
    #[ignore = "needs dictionaries"]
    fn look_around() {
        let library = Library::default();
        library.replace(store::open_all(File::new(&std::env::var("NUVIGO_DICTIONARIES").unwrap())));
        for line in std::env::var("NUVIGO_LOOK").unwrap().lines() {
            let [code, line, at] = line.split('|').collect::<Vec<_>>()[..] else { panic!("language|line|word") };
            let start = std::time::Instant::now();
            let language = Language::of(code).unwrap();
            let found = look(&library, language, line, at);
            println!("\n{code} {line} [{at}] {:?}", start.elapsed());
            let mut config = Config::default();
            config.search.language = language;
            for (term, text) in library.search_at(line, line[..line.find(at).unwrap()].chars().count(), &config, "").unwrap().terms.iter().zip(&found).take(6) {
                println!("  {text} {} ({})", term.reading, term.conjugation.join(" « "));
            }
        }
    }
}
