//! What Anki has: decks, note types and their fields. It is asked in the background, so that the
//! pages open at once and work without Anki too.

use crate::anki::Connection;
use crate::app::App;
use crate::config::{self, CardModel};
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Anki is on this computer or in the same network, so it answers soon or not at all.
const PATIENCE: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Anki {
    pub decks: Vec<String>,
    pub tags: Vec<String>,
    pub models: Vec<String>,
    /// The fields of note types, by name.
    pub fields: BTreeMap<String, Vec<String>>,
    /// None until it was asked once.
    pub contact: Option<Contact>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Contact {
    Works,
    /// Why not.
    Fails(String),
}

/// The settings that an answer depends on.
#[derive(Clone, Debug, Default, PartialEq)]
struct Question {
    url: String,
    key: String,
    models: Vec<String>,
}

#[derive(Default)]
pub struct Asked {
    pub anki: Anki,
    question: Question,
    at: Option<Instant>,
    busy: bool,
}

fn question(settings: &config::Anki) -> Question {
    let profile = settings.profiles.get(&settings.profile);
    let models = profile.into_iter().flat_map(|p| [&p.term.model, &p.kanji.model]).filter(|m| !m.is_empty()).cloned().collect();
    Question { url: settings.url.clone(), key: settings.api_key.clone(), models }
}

impl App {
    /// Asks again, also when the last answer is new.
    pub fn ask_anki_again(self: &Arc<Self>) {
        {
            let mut last = self.settings.anki.lock().unwrap();
            last.at = None;
            last.anki.contact = None;
        }
        self.ask_anki();
    }

    /// Asks Anki what it has, if that was not just done. The pages hear of it when something is different.
    pub fn ask_anki(self: &Arc<Self>) {
        let config = self.config();
        let asks = question(&config.anki);
        {
            let mut last = self.settings.anki.lock().unwrap();
            if !config.anki.enabled {
                *last = Asked::default();
                return;
            }
            let fresh = last.question == asks && last.at.is_some_and(|at| at.elapsed() < Duration::from_secs(5));
            if last.busy || fresh {
                return;
            }
            last.busy = true;
        }
        let app = self.clone();
        tokio::spawn(async move {
            let answer = ask(&app, &config.anki, &asks.models).await;
            let changed = {
                let mut last = app.settings.anki.lock().unwrap();
                let before = last.anki.clone();
                match answer {
                    Ok(anki) => last.anki = anki,
                    Err(e) => {
                        if last.question.url != asks.url {
                            last.anki = Anki::default();
                        }
                        // The lists from before stay useful.
                        last.anki.contact = Some(Contact::Fails(format!("{e:#}")));
                    }
                }
                (last.question, last.at, last.busy) = (asks.clone(), Some(Instant::now()), false);
                last.anki != before
            };
            if changed {
                app.settings_changed();
            }
            if question(&app.config().anki) != asks {
                app.ask_anki();
            }
        });
    }

    /// While a page waits for Anki to be opened, somebody has to look whether it is.
    pub fn look_for_anki(self: &Arc<Self>) {
        let fails = matches!(self.settings.anki.lock().unwrap().anki.contact, Some(Contact::Fails(_)));
        if fails && self.settings.is_watched() {
            self.ask_anki();
        }
    }
}

async fn ask(app: &App, settings: &config::Anki, models: &[String]) -> Result<Anki> {
    let connection = Connection { http: &app.http, settings };
    let names = async |action: &str, about: Value| -> Result<Vec<String>> {
        Ok(serde_json::from_value(connection.ask_within(PATIENCE, action, about).await?).unwrap_or_default())
    };
    let mut anki = Anki { contact: Some(Contact::Works), ..Anki::default() };
    anki.decks = names("deckNames", json!({})).await?;
    anki.models = names("modelNames", json!({})).await?;
    // Only a hint for the name of a show, so the page is there without them too.
    anki.tags = names("getTags", json!({})).await.unwrap_or_default();
    for list in [&mut anki.decks, &mut anki.models] {
        list.sort_by_cached_key(|name| name.to_lowercase());
    }
    for model in models.iter().filter(|m| anki.models.contains(m)) {
        anki.fields.insert(model.clone(), names("modelFieldNames", json!({"modelName": model})).await?);
    }
    Ok(anki)
}

/// What people call the fields of their cards, in small letters without spaces, and what goes in them.
const WORD: &[(&[&str], &str)] = &[
    (&["expression", "word", "vocab", "vocabulary", "term", "kanji", "front", "key", "vocabularykanji", "headword"], "{expression}"),
    (&["reading", "expressionreading", "wordreading", "vocabreading", "vocabularykana", "vocabularyreading", "kana"], "{reading}"),
    (&["furigana", "expressionfurigana", "wordfurigana", "vocabfurigana", "vocabularyfurigana"], "{furigana-plain}"),
    (&["audio", "expressionaudio", "wordaudio", "vocabaudio", "vocabularyaudio"], "{audio}"),
    (
        &["glossary", "definition", "definitions", "maindefinition", "meaning", "meanings", "wordmeaning", "vocabdef", "vocabularyenglish", "english", "back"],
        "{glossary}",
    ),
    (&["sentence", "sentencekanji", "example", "context", "line"], "{cloze-prefix}<b>{cloze-body}</b>{cloze-suffix}"),
    (&["sentenceaudio", "lineaudio", "contextaudio"], "{audio-media}"),
    (&["picture", "image", "screenshot", "snapshot", "photo"], "{screenshot-video}"),
    (&["video", "clip"], "{video}"),
    (&["sentencetranslation", "sentencemeaning", "sentenceenglish", "sentencedef", "translation"], "{sentence-2}"),
    (&["selection", "selectiontext"], "{selection}"),
    (&["pitch", "pitchaccent", "pitchaccents"], "{pitch}"),
    (&["pitchposition", "pitchpositions", "pitchaccentposition", "pitchnumber"], "{pitch-positions}"),
    (&["pitchcategories", "pitchcategory", "pitchaccentcategories"], "{pitch-categories}"),
    (&["pitchgraph", "pitchgraphs", "pitchaccentgraph"], "{pitch-graphs}"),
    (&["frequency", "frequencies", "freq"], "{frequencies}"),
    (&["freqsort", "frequencysort", "frequencyrank", "frequenciesstylized"], "{frequency-harmonic-rank}"),
    (&["tags", "partofspeech", "pos"], "{tags-brief}"),
    (&["source", "title", "show", "miscinfo", "document", "documenttitle"], "{title}"),
];

const KANJI: &[(&[&str], &str)] = &[
    (&["kanji", "character", "expression", "front", "key"], "{character}"),
    (&["onyomi", "on", "onreading", "onreadings"], "{onyomi}"),
    (&["kunyomi", "kun", "kunreading", "kunreadings"], "{kunyomi}"),
    (&["reading", "readings"], "{onyomi}<br>{kunyomi}"),
    (&["meaning", "meanings", "glossary", "definition", "definitions", "keyword", "english", "back"], "{glossary}"),
    (&["strokes", "strokecount", "numberofstrokes", "strokenumber"], "{stroke-count}"),
    (&["frequency", "frequencies"], "{frequencies}"),
    (&["sentence", "example", "context"], "{sentence}"),
];

/// Fields that are empty, with what goes in them. The first one always gets something, or Anki would refuse the card.
pub fn guesses<'a>(anki: &'a Anki, card: &CardModel, kanji: bool) -> Vec<(&'a str, &'static str)> {
    let first = if kanji { "{character}" } else { "{expression}" };
    let empty = |field: &str| card.fields.get(field).is_none_or(|text| text.trim().is_empty());
    let fields = anki.fields.get(&card.model).into_iter().flatten().enumerate();
    fields.filter(|(_, f)| empty(f)).filter_map(|(i, f)| Some((f.as_str(), guess(f, kanji).or((i == 0).then_some(first))?))).collect()
}

/// Fields with a text that this note type does not have.
pub fn strangers<'a>(anki: &Anki, card: &'a CardModel) -> Vec<&'a str> {
    let Some(known) = anki.fields.get(&card.model) else { return Vec::new() };
    card.fields.iter().filter(|(name, text)| !text.is_empty() && !known.contains(name)).map(|(name, _)| name.as_str()).collect()
}

/// What a field is most likely for, going by its name.
fn guess(field: &str, kanji: bool) -> Option<&'static str> {
    let plain: String = field.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    let known = if kanji { KANJI } else { WORD };
    known.iter().find(|(names, _)| names.contains(&plain.as_str())).map(|(_, markers)| *markers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_by_their_name() {
        assert_eq!(guess("Expression", false), Some("{expression}"));
        assert_eq!(guess("Word Reading", false), Some("{reading}"));
        assert_eq!(guess("Vocabulary-Audio", false), Some("{audio}"));
        assert_eq!(guess("Kanji", true), Some("{character}"));
        assert_eq!(guess("IsWordAndSentenceCard", false), None);
        for known in [WORD, KANJI] {
            let mut all: Vec<&str> = known.iter().flat_map(|k| k.0).copied().collect();
            let count = all.len();
            all.sort_unstable();
            all.dedup();
            assert_eq!(all.len(), count, "a name is there twice");
        }
    }
}
