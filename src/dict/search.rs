//! Looks up the words that start at a point of a sentence.

use super::deinflect::Form;
use super::file::{self, Kind};
use super::glossary::{self, Media};
use super::language::{self, Language};
use super::store::Dictionary;
use super::text;
use crate::config::Config;
use anyhow::Result;
use nuvigo_dict::hash;
use nuvigo_dict::json::Node;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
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
    pub id: u32,
    pub title: String,
    pub tags: Vec<Tag>,
    pub rules: String,
    pub score: f64,
    pub collapsed: bool,
    /// Ticked by default for cards.
    pub on_card: bool,
    pub html: Vec<String>,
    #[serde(skip)]
    /// As it is in the dictionary, for cards.
    pub glossary: String,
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

/// The texts that are looked for, each one once, with the paths that lead to it.
#[derive(Default)]
struct Texts {
    all: Vec<(String, u64, Vec<usize>)>,
    by_hash: HashMap<u64, usize, BuildHasherDefault<Hashed>>,
}

impl Texts {
    fn add(&mut self, text: &str, path: usize) {
        let own = hash(text.as_bytes());
        let place = *self.by_hash.entry(own).or_insert(self.all.len());
        match self.all.get_mut(place) {
            Some((_, _, paths)) => paths.push(path),
            None => self.all.push((text.into(), own, vec![path])),
        }
    }

    fn paths(&self, text: &str) -> &[usize] {
        self.by_hash.get(&hash(text.as_bytes())).map_or(&[], |&place| &self.all[place].2)
    }
}

/// For keys that are hashes already.
#[derive(Default)]
struct Hashed(u64);

impl Hasher for Hashed {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, _: &[u8]) {
        unreachable!("only for numbers")
    }

    fn write_u64(&mut self, own: u64) {
        self.0 = own;
    }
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

    /// Reads what every search needs, so that the first word does not wait for the disk.
    pub fn warm(&self) {
        for d in self.all() {
            d.file.warm();
        }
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
        let mut texts = Texts::default();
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
        let mut rows: Vec<Vec<file::Term>> = dictionaries.iter().map(|_| Vec::new()).collect();
        let mut done = 0;
        for _ in 0..3 {
            let first = texts.all.len();
            for (i, path) in paths.iter().enumerate().skip(done) {
                texts.add(&path.form.text, i);
            }
            done = paths.len();
            let wanted = &texts.all[first..];
            if wanted.is_empty() {
                break;
            }
            expect(&dictionaries, Kind::Term, &wanted.iter().map(|w| w.1).collect::<Vec<_>>());
            let new: Vec<_> = dictionaries.iter().map(|d| find_rows(d, wanted)).collect();
            let mut more = Vec::new();
            if language != Language::Japanese {
                for (d, rows) in dictionaries.iter().zip(&new) {
                    follow(d, rows, &texts, &paths, &rests, language, &mut more, &mut lesser);
                }
            }
            for (all, new) in rows.iter_mut().zip(new) {
                let known: HashSet<u32> = all.iter().map(|r| r.id).collect();
                all.extend(new.into_iter().filter(|r| !known.contains(&r.id)));
            }
            paths.extend(more);
        }
        let reached = |key: &str| texts.paths(key).iter().map(|&i| &paths[i]);

        // Which words are reached with their word class confirmed by some dictionary.
        let classes = |row: &file::Term| deinflector.conditions_of(row.rules);
        let mut confirmed: HashSet<(&str, &str, &str)> = HashSet::new();
        for row in rows.iter().flatten() {
            let class = classes(row);
            for key in [row.expression, row.reading] {
                if reached(key).any(|path| path.form.conditions & class != 0) {
                    confirmed.insert((row.expression, reading_of(row), key));
                }
            }
        }

        struct Word<'a> {
            expression: &'a str,
            reading: &'a str,
            best: Match,
            rows: Vec<(usize, file::Term<'a>)>,
        }
        let mut words: Vec<Word> = Vec::new();
        let mut known: HashMap<(&str, &str), usize> = HashMap::new();
        for (d, row) in rows.iter().enumerate().flat_map(|(d, rows)| rows.iter().map(move |r| (d, r))) {
            let class = classes(row);
            let mut best: Option<Match> = None;
            for key in [row.expression, row.reading] {
                for path in reached(key) {
                    // Dictionaries without word classes cannot reject a wrong conjugation themselves,
                    // so another dictionary has to know the word, or none of its entries has a class.
                    let fits = path.form.conditions == 0
                        || path.form.conditions & class != 0
                        || (class == 0
                            && row.rules.is_empty()
                            && (confirmed.contains(&(row.expression, reading_of(row), key)) || !dictionaries[d].info.has_rules));
                    let steps = path.steps() + (!path.said.is_empty() && lesser.contains(key)) as usize;
                    let better = best.as_ref().is_none_or(|b| (path.place.weight, Reverse(steps)) > (b.place.weight, Reverse(b.steps)));
                    if fits && better {
                        let rules = deinflector.explain(&path.form).into_iter().map(String::from);
                        best = Some(Match { place: path.place, steps, conjugation: path.said.iter().cloned().chain(rules).collect() });
                    }
                }
            }
            let Some(best) = best else { continue };
            let (expression, reading) = (row.expression, reading_of(row));
            let place = *known.entry((expression, reading)).or_insert(words.len());
            if place == words.len() {
                words.push(Word { expression, reading, best, rows: Vec::new() });
            } else if (best.place.weight, Reverse(best.steps)) > (words[place].best.place.weight, Reverse(words[place].best.steps)) {
                words[place].best = best;
            }
            words[place].rows.push((d, *row));
        }

        // A dictionary that repeats a kana-only entry for a word written with kanji is folded into it.
        struct Candidate<'a> {
            term: Term,
            rows: Vec<(usize, file::Term<'a>)>,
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
        for Word { expression, reading, best: found, rows } in words {
            let Place { start, length, weight } = found.place;
            let matched: String = line[start..].iter().filter(|c| **c != '\n').take(length).collect();
            let score = rows.iter().map(|(_, r)| r.score).fold(f64::MIN, f64::max);
            let old = |r: &file::Term| r.tags.split(' ').any(|t| matches!(t, "obs" | "arch" | "dated" | "rare"));
            let size = match language {
                Language::Japanese => 0,
                Language::Chinese => rows.iter().map(|(d, r)| meanings(&dictionaries[*d], r, expression, reading)).sum(),
                _ => rows.iter().map(|(_, r)| r.glossary.length as usize / if old(r) { 4 } else { 1 }).sum(),
            };
            let small = language.spaced() && rows.iter().any(|(_, r)| r.tags.split(' ').any(|t| matches!(t, "prep" | "pron" | "artic" | "article" | "det" | "conj" | "ptcl")));
            let exact = expression == matched
                || match language {
                    // The first word of a sentence has a capital whatever it is.
                    _ if language.spaced() => found.steps == 0 && sentence_start,
                    _ => found.steps > 0 && matched.starts_with(expression.chars().next().unwrap_or(' ')),
                };
            let term = Term {
                reading: if reading == expression { String::new() } else { reading.into() },
                expression: expression.into(),
                start,
                length,
                conjugation: found.conjugation,
                tags: Vec::new(),
                frequencies: Vec::new(),
                pitches: Vec::new(),
                definitions: Vec::new(),
            };
            // "habe" is hardly the noun Habe.
            let capital = language.spaced() && term.expression.starts_with(char::is_uppercase) && matched.starts_with(char::is_lowercase);
            terms.push(Candidate { term, rows, weight, steps: found.steps + if capital { 2 } else { 0 }, score, exact, small, ahead: false, size });
        }
        if language.spaced() {
            // In the middle of a German sentence, a capital says that it is the noun.
            let noun = language == Language::German && !sentence_start;
            let says = |t: &Candidate| t.rows.iter().any(|(_, r)| r.says);
            let written: Vec<(usize, usize, bool)> =
                terms.iter().filter(|t| t.steps == 0 && says(t) && !(noun && t.term.expression.starts_with(char::is_uppercase))).map(|t| (t.weight, t.size, t.small)).collect();
            for t in terms.iter_mut().filter(|t| t.steps == 1) {
                let mut rivals = written.iter().filter(|w| w.0 == t.weight).peekable();
                t.ahead = rivals.peek().is_some() && rivals.all(|w| !w.2 && t.size * 10 > w.1 * 24);
            }
        }

        let frequency_name = config.dictionaries.sort_by_frequency.trim();
        expect(&dictionaries, Kind::Meta, &terms.iter().map(|t| hash(t.term.expression.as_bytes())).collect::<Vec<_>>());
        for t in &mut terms {
            add_frequencies(&mut t.term, &dictionaries);
        }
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
        // Entries that only have pointers to other entries say nothing.
        for t in &mut terms {
            t.rows.retain(|(_, r)| r.says);
        }
        terms.retain(|t| !t.rows.is_empty());
        terms.truncate(config.search.max_results.clamp(1, 200));
        for (i, d) in dictionaries.iter().enumerate() {
            d.file.expect_texts(terms.iter().flat_map(|t| &t.rows).filter(|r| r.0 == i).map(|r| r.1.glossary));
        }
        let terms = file::in_order(4, terms.len(), |i| describe(terms[i].term.clone(), &terms[i].rows, config, &dictionaries, base));
        let kanji = match line[at] {
            c if config.search.kanji && text::is_kanji(c) => find_kanji(c, &dictionaries),
            _ => None,
        };
        Ok(Found { terms, kanji })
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
#[allow(clippy::too_many_arguments)]
fn follow(d: &Dictionary, rows: &[file::Term], texts: &Texts, paths: &[Path], rests: &[Rest], language: Language, more: &mut Vec<Path>, lesser: &mut HashSet<String>) {
    let points = |row: &file::Term| -> Option<Vec<(String, String)>> {
        let glossary = d.glossary(row.glossary);
        let glossary = Node::read(&glossary)?;
        let one = |item: &Node| {
            let (target, hows) = (item.list().first()?.text()?, item.list().get(1)?.list());
            Some((target.to_string(), hows.first().and_then(Node::text).unwrap_or_default().to_string()))
        };
        let mut all: Vec<_> = glossary.list().iter().map(one).collect::<Option<_>>()?;
        // "mangé" can be other things, but it is hardly ever said for them. The first one of a word counts.
        all.sort_by_key(|(_, how)| !how.contains("participle"));
        Some(all)
    };
    // Tables of pronouns have all persons in them, and "sie" is no form of "ich".
    let closed: HashSet<&str> =
        rows.iter().filter(|r| r.rules.split(' ').chain(r.tags.split(' ')).any(|c| matches!(c, "pron" | "article" | "artic" | "det"))).map(|r| r.expression).collect();
    let words: HashSet<&str> = rows.iter().filter(|r| r.tags != "non-lemma").map(|r| r.expression).collect();
    for row in rows.iter().filter(|r| !r.says && (r.tags == "non-lemma" || r.rules.is_empty()) && !closed.contains(r.expression)) {
        let Some(targets) = points(row) else { continue };
        for path in texts.paths(row.expression).iter().map(|&i| &paths[i]) {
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
                if (how == "alternative" || !path.said.is_empty()) && words.contains(row.expression) {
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
fn meanings(d: &Dictionary, row: &file::Term, expression: &str, reading: &str) -> usize {
    let toned = reading.chars().any(|c| "āáǎàēéěèīíǐìōóǒòūúǔùǖǘǚǜ".contains(c));
    fn items(node: &Node) -> usize {
        let own = (node.get("tag").and_then(Node::text) == Some("li")) as usize;
        own + node.list().iter().map(items).sum::<usize>() + node.object().iter().map(|(_, n)| items(n)).sum::<usize>()
    }
    let count = Node::read(&d.glossary(row.glossary)).map_or(0, |g| items(&g));
    count.max(1) * if toned || expression.chars().count() > 1 { 1 } else { 4 }
}

fn reading_of<'a>(row: &file::Term<'a>) -> &'a str {
    if row.reading.is_empty() { row.expression } else { row.reading }
}

/// Has the disk read what the dictionaries have for these hashes, before it is needed.
fn expect(dictionaries: &[Arc<Dictionary>], kind: Kind, hashes: &[u64]) {
    for d in dictionaries {
        d.file.expect_entries(kind, hashes);
    }
    for d in dictionaries {
        d.file.expect_rows(kind, hashes);
    }
}

/// The words of a dictionary for these texts, the ones with the best score first.
fn find_rows<'a>(d: &'a Dictionary, wanted: &[(String, u64, Vec<usize>)]) -> Vec<file::Term<'a>> {
    let mut out: Vec<file::Term> = Vec::new();
    for (text, own, _) in wanted {
        if d.file.may_have(Kind::Term, *own) {
            out.extend(d.file.terms(text, *own));
        }
    }
    // One is found twice when both its spelling and its reading are among them.
    out.sort_unstable_by_key(|t| t.id);
    out.dedup_by_key(|t| t.id);
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}

/// Adds what the dictionaries say about a word: definitions as HTML, the names of its tags, and which of them are folded.
fn describe(mut term: Term, rows: &[(usize, file::Term)], config: &Config, dictionaries: &[Arc<Dictionary>], base: &str) -> Term {
    use super::store::matches;
    let c = &config.dictionaries;
    for (d, row) in rows {
        let d = &dictionaries[*d];
        for name in row.term_tags.split_whitespace() {
            if !term.tags.iter().any(|t| t.name == name) {
                term.tags.push(d.tag(name));
            }
        }
        let mut tags: Vec<Tag> = row.tags.split_whitespace().map(|name| d.tag(name)).collect();
        tags.sort_by(|a, b| a.order.total_cmp(&b.order));
        let glossary = d.glossary(row.glossary);
        term.definitions.push(Definition {
            dictionary: d.key().into(),
            id: row.id,
            title: d.title().into(),
            tags,
            rules: row.rules.into(),
            score: row.score,
            collapsed: c.collapsed.iter().any(|n| matches(d.title(), n)),
            on_card: !c.not_on_cards.iter().any(|n| matches(d.title(), n)),
            html: glossary::render(&glossary, &mut Links(base, d.key())),
            glossary,
        });
    }
    term.tags.sort_by(|a, b| a.order.total_cmp(&b.order));
    term
}

/// Frequencies and pitch accents of a word.
fn add_frequencies(term: &mut Term, dictionaries: &[Arc<Dictionary>]) {
    let reading = text::hiragana(if term.reading.is_empty() { &term.expression } else { &term.reading });
    for d in dictionaries.iter().filter(|d| d.info.meta > 0) {
        let mut accents: Vec<Accent> = Vec::new();
        for (mode, data) in d.file.meta(Kind::Meta, &term.expression) {
            let Some(data) = Node::read(data) else { continue };
            let own = data.get("reading").and_then(Node::text);
            if own.is_some_and(|r| !r.is_empty() && text::hiragana(r) != reading) {
                continue;
            }
            match mode {
                "freq" => {
                    let value = if own.is_some() { data.get("frequency") } else { Some(&data) };
                    if let Some((text, value)) = value.and_then(frequency)
                        && !term.frequencies.iter().any(|f| f.title == d.title() && f.text == text)
                    {
                        term.frequencies.push(Frequency { title: d.title().into(), text, value });
                    }
                }
                "pitch" => {
                    for p in data.get("pitches").map_or(&[][..], Node::list) {
                        let Some(position) = p.get("position").and_then(downstep) else { continue };
                        if !accents.iter().any(|a| a.position == position) {
                            accents.push(Accent { position, nasal: numbers(p.get("nasal")), devoice: numbers(p.get("devoice")) });
                        }
                    }
                }
                _ => {}
            }
        }
        if !accents.is_empty() {
            let mora = text::mora(if term.reading.is_empty() { &term.expression } else { &term.reading });
            term.pitches.push(Pitch { title: d.title().into(), mora, accents });
        }
    }
}

fn find_kanji(character: char, dictionaries: &[Arc<Dictionary>]) -> Option<Kanji> {
    let character = character.to_string();
    let mut out = Kanji { character: character.clone(), frequencies: Vec::new(), entries: Vec::new() };
    for d in dictionaries {
        for (_, data) in d.file.meta(Kind::KanjiMeta, &character).filter(|(mode, _)| *mode == "freq") {
            if let Some((text, value)) = Node::read(data).as_ref().and_then(frequency) {
                out.frequencies.push(Frequency { title: d.title().into(), text, value });
            }
        }
        for [onyomi, kunyomi, tags, meanings, stats] in d.file.kanji(&character) {
            let split = |s: &str| s.split_whitespace().map(String::from).collect();
            let mut tags: Vec<Tag> = tags.split_whitespace().map(|name| d.tag(name)).collect();
            tags.sort_by(|a, b| a.order.total_cmp(&b.order));
            let meanings: Vec<Value> = serde_json::from_str(meanings).unwrap_or_default();
            let stats: serde_json::Map<String, Value> = serde_json::from_str(stats).unwrap_or_default();
            let mut stats: Vec<Tag> =
                stats.into_iter().map(|(name, value)| Tag { value: Some(value.as_str().map_or(value.to_string(), String::from)), ..d.tag(&name) }).collect();
            stats.sort_by(|a, b| a.order.total_cmp(&b.order));
            out.entries.push(KanjiEntry {
                title: d.title().into(),
                dictionary: d.key().into(),
                onyomi: split(onyomi),
                kunyomi: split(kunyomi),
                tags,
                meanings: meanings.iter().map(|m| m.as_str().map_or(m.to_string(), String::from)).collect(),
                stats,
            });
        }
    }
    (!out.entries.is_empty()).then_some(out)
}

impl Tag {
    pub fn named(name: &str) -> Tag {
        Tag { name: name.into(), category: String::new(), notes: String::new(), value: None, order: 0.0 }
    }
}

/// The text to show and the number behind it.
fn frequency(value: &Node) -> Option<(String, Option<f64>)> {
    let one = |value: &Node| match value {
        Node::Number(n) => Some((n.to_string(), Some(*n))),
        Node::Text(s) => Some((s.to_string(), leading_number(s))),
        _ => None,
    };
    let Some(inner) = value.get("value") else { return one(value) };
    let shown = value.get("displayValue").and_then(one);
    let own = one(inner);
    let number = own.as_ref().and_then(|o| o.1);
    Some((shown.or(own)?.0, number))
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
fn downstep(position: &Node) -> Option<usize> {
    if let Some(n) = position.number() {
        return Some(n as usize);
    }
    let pattern: Vec<char> = position.text()?.chars().collect();
    Some(pattern.windows(2).position(|w| w == ['H', 'L']).map_or(0, |i| i + 1))
}

fn numbers(value: Option<&Node>) -> Vec<usize> {
    let Some(value) = value else { return Vec::new() };
    value.number().into_iter().chain(value.list().iter().filter_map(Node::number)).map(|n| n as usize).collect()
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

    /// How long a lookup takes: every place of the sentences in the file `NUVIGO_SENTENCES`, each line `language|sentence`,
    /// with the dictionaries of `NUVIGO_DICTIONARIES`. Only an optimised build says something:
    /// `cargo test --release how_fast -- --nocapture --ignored`. All that was found goes into the file `NUVIGO_DUMP`, to
    /// compare it with that of another version.
    #[test]
    #[ignore = "needs dictionaries"]
    fn how_fast() {
        use std::io::Write;
        use std::time::Instant;
        let start = Instant::now();
        let library = Library::default();
        library.replace(store::open_all(File::new(&std::env::var("NUVIGO_DICTIONARIES").unwrap())));
        println!("{} dictionaries opened in {:?}", library.all().len(), start.elapsed());
        let text = std::fs::read_to_string(std::env::var("NUVIGO_SENTENCES").unwrap()).unwrap();
        let mut dump = std::env::var("NUVIGO_DUMP").ok().map(|p| std::io::BufWriter::new(std::fs::File::create(p).unwrap()));
        for round in ["first", "again"] {
            let (mut times, mut terms, mut size) = (Vec::new(), 0, 0);
            for (code, line) in text.lines().filter_map(|l| l.split_once('|')) {
                let mut config = Config::default();
                config.search.language = Language::of(code).unwrap();
                for (at, _) in line.chars().enumerate().filter(|(_, c)| c.is_alphanumeric()) {
                    let start = Instant::now();
                    let found = library.search_at(line, at, &config, "").unwrap();
                    size += serde_json::to_string(&found).unwrap().len();
                    times.push(start.elapsed().as_micros());
                    terms += found.terms.len();
                    let Some(dump) = &mut dump else { continue };
                    let mut found = serde_json::to_value(found).unwrap();
                    for definition in found["terms"].as_array_mut().unwrap().iter_mut().flat_map(|t| t["definitions"].as_array_mut().unwrap()) {
                        definition.as_object_mut().unwrap().remove("id");
                    }
                    writeln!(dump, "{code}|{line}|{at}|{found}").unwrap();
                }
            }
            dump = None;
            times.sort_unstable();
            let at = |share: usize| times[times.len() * share / 100];
            println!("{round}: {} lookups, half within {} µs, 95 % within {} µs, slowest {} µs; {terms} terms, {} KB each", times.len(), at(50), at(95), times[times.len() - 1], size / times.len() / 1000);
        }
    }

    /// `NUVIGO_LOOK="de|Er ging gestern aus.|ging" cargo test look_around -- --nocapture --ignored`, with the dictionaries of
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
