//! Looks up the words that start at a point of a sentence.

use super::deinflect::{self, Form};
use super::glossary::{self, Media};
use super::store::Dictionary;
use super::text;
use crate::config::Config;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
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
    /// Characters of the subtitle that this word covers.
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

/// How a dictionary text can be reached from the subtitle.
struct Path<'a> {
    length: usize,
    form: &'a Form,
}

struct Match {
    length: usize,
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

    /// The enabled ones, in the order of the config file.
    pub fn in_order(&self, config: &Config) -> Vec<Arc<Dictionary>> {
        use super::store::matches;
        let c = &config.dictionaries;
        let mut list = self.all();
        list.retain(|d| !c.disabled.iter().any(|n| matches(d.title(), n)));
        // An exact title comes before one that only starts the same.
        list.sort_by_key(|d| c.order.iter().position(|n| n == d.title()).or_else(|| c.order.iter().position(|n| matches(d.title(), n))).unwrap_or(usize::MAX));
        list
    }

    /// `text` starts at the pointer. `base` is where the popup can fetch pictures.
    pub fn search(&self, text: &str, config: &Config, base: &str) -> Result<Found> {
        let dictionaries = self.in_order(config);
        let chars: Vec<char> = text.chars().take_while(|c| *c != '\n').take(config.search.max_length.clamp(1, 100)).collect();
        if chars.is_empty() || dictionaries.is_empty() {
            return Ok(Found::default());
        }

        let deinflector = deinflect::shared();
        let mut forms: Vec<(usize, Form)> = Vec::new();
        for length in (1..=chars.len()).rev() {
            let piece: String = chars[..length].iter().collect();
            if piece.trim().chars().count() != length {
                continue;
            }
            for variant in text::variants(&piece) {
                forms.extend(deinflector.deinflect(&variant).into_iter().map(|f| (length, f)));
            }
        }
        let mut paths: HashMap<&str, Vec<Path>> = HashMap::new();
        for (length, form) in &forms {
            paths.entry(&form.text).or_default().push(Path { length: *length, form });
        }
        let mut wanted: Vec<&str> = paths.keys().copied().collect();
        wanted.sort_unstable();

        let rows = across(&dictionaries, |d| if d.info.terms == 0 { Ok(Vec::new()) } else { d.with(|c| find_rows(c, &wanted)) });

        // Which words are reached with their word class confirmed by some dictionary.
        let classes = |row: &Row| deinflector.conditions_of(&row.rules);
        let mut confirmed: HashSet<(&str, &str, &str)> = HashSet::new();
        for row in rows.iter().flatten() {
            let class = classes(row);
            for key in [&row.expression, &row.reading] {
                for path in paths.get(key.as_str()).into_iter().flatten() {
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
                for path in paths.get(key.as_str()).into_iter().flatten() {
                    // Dictionaries without word classes cannot reject a wrong conjugation themselves,
                    // so another dictionary has to know the word, or none of its entries has a class.
                    let fits = path.form.conditions == 0
                        || path.form.conditions & class != 0
                        || (class == 0
                            && row.rules.is_empty()
                            && (confirmed.contains(&(&row.expression, reading_of(row), key)) || !dictionaries[d].info.has_rules));
                    let better = best.as_ref().is_none_or(|b| (path.length, std::cmp::Reverse(path.form.steps())) > (b.length, std::cmp::Reverse(b.steps)));
                    if fits && better {
                        best = Some(Match { length: path.length, steps: path.form.steps(), conjugation: Vec::new() });
                        if let Some(b) = &mut best {
                            b.conjugation = deinflector.explain(path.form).into_iter().map(String::from).collect();
                        }
                    }
                }
            }
            let Some(found) = best else { continue };
            let key = (row.expression.clone(), reading_of(row).to_string());
            let entry = words.entry(key.clone()).or_insert_with(|| {
                order.push(key);
                (Match { length: 0, steps: usize::MAX, conjugation: Vec::new() }, Vec::new())
            });
            if (found.length, std::cmp::Reverse(found.steps)) > (entry.0.length, std::cmp::Reverse(entry.0.steps)) {
                entry.0 = found;
            }
            entry.1.push((d, row.copy()));
        }

        // A dictionary that repeats a kana-only entry for a word written with kanji is folded into it.
        let mut terms: Vec<(Term, f64, bool)> = Vec::new();
        for key in order {
            let Some((found, rows)) = words.remove(&key) else { continue };
            let (expression, reading) = key;
            let matched: String = chars[..found.length].iter().collect();
            let score = rows.iter().map(|(_, r)| r.score).fold(f64::MIN, f64::max);
            let exact = expression == matched || (found.steps > 0 && matched.starts_with(expression.chars().next().unwrap_or(' ')));
            let term = Term {
                reading: if reading == expression { String::new() } else { reading },
                length: found.length,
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
            terms.push((term, score, exact));
        }

        let steps = |t: &Term| t.conjugation.len();
        let frequency_name = config.dictionaries.sort_by_frequency.trim();
        self.add_frequencies(&mut terms.iter_mut().map(|t| &mut t.0).collect::<Vec<_>>(), &dictionaries)?;
        let ranked_by = match frequency_name {
            "" => None,
            // The first frequency dictionary where a smaller number means a more common word.
            "auto" => dictionaries.iter().find(|d| {
                d.info.meta > 0 && d.info.frequency_mode != "occurrence-based" && terms.iter().any(|t| t.0.frequencies.iter().any(|f| f.title == d.title()))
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
        terms.sort_by(|(a, score_a, exact_a), (b, score_b, exact_b)| {
            b.length
                .cmp(&a.length)
                .then(exact_b.cmp(exact_a))
                .then(steps(a).cmp(&steps(b)))
                .then(rank(a).total_cmp(&rank(b)))
                .then(score_b.total_cmp(score_a))
                .then(b.expression.chars().count().cmp(&a.expression.chars().count()))
        });
        let mut terms: Vec<Term> = terms.into_iter().map(|t| t.0).collect();
        // Entries that only have pointers to other entries say nothing.
        for term in &mut terms {
            term.definitions.retain(|d| d.glossary.as_array().is_some_and(|items| items.iter().any(|i| !i.is_array())));
        }
        terms.retain(|t| !t.definitions.is_empty());
        terms.truncate(config.search.max_results.clamp(1, 200));

        self.describe(&mut terms, config, &dictionaries, base)?;
        let kanji = match chars[0] {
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
        while at < chars.len() {
            if !text::is_kanji(chars[at]) {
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
