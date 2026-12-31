//! AnkiConnect client.

use crate::config::{Anki, AnkiProfile, CardModel, Duplicates};
use anyhow::{Context, Result, bail};
use base64::Engine;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::Duration;

pub struct Connection<'a> {
    pub http: &'a reqwest::Client,
    pub settings: &'a Anki,
}

/// Nobody listens where Anki would.
#[derive(Debug)]
pub struct Closed(String);

impl std::fmt::Display for Closed {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Anki does not answer at {}. Is it open, with AnkiConnect installed?", self.0)
    }
}

impl std::error::Error for Closed {}

impl Connection<'_> {
    pub async fn ask(&self, action: &str, params: Value) -> Result<Value> {
        self.ask_within(Duration::from_secs(30), action, params).await
    }

    pub async fn ask_within(&self, patience: Duration, action: &str, params: Value) -> Result<Value> {
        let mut request = json!({"action": action, "version": 6, "params": params});
        if !self.settings.api_key.is_empty() {
            request["key"] = self.settings.api_key.clone().into();
        }
        let answer: Value = self
            .http
            .post(&self.settings.url)
            .timeout(patience)
            .json(&request)
            .send()
            .await
            .map_err(|e| {
                if e.is_connect() || e.is_timeout() {
                    anyhow::Error::new(Closed(self.settings.url.clone()))
                } else {
                    e.into()
                }
            })?
            .json()
            .await
            .context("AnkiConnect sent something unexpected")?;
        match answer.get("error") {
            None | Some(Value::Null) => Ok(answer.get("result").cloned().unwrap_or(Value::Null)),
            Some(e) => bail!("{}", explain(e.as_str().unwrap_or("unknown error"))),
        }
    }

    /// Which of these notes could be added.
    pub async fn can_add(&self, notes: Vec<Value>) -> Result<Vec<bool>> {
        let answer = self.ask("canAddNotes", json!({"notes": notes})).await?;
        Ok(answer.as_array().into_iter().flatten().map(|v| v.as_bool().unwrap_or(false)).collect())
    }

    pub async fn add(&self, note: Value) -> Result<i64> {
        self.ask("addNote", json!({"note": note})).await?.as_i64().context("Anki did not add the card")
    }

    /// Stores a file and returns the name Anki gave it.
    pub async fn store(&self, name: &str, data: &[u8]) -> Result<String> {
        let data = base64::engine::general_purpose::STANDARD.encode(data);
        let answer = self.ask("storeMediaFile", json!({"filename": name, "data": data})).await?;
        Ok(answer.as_str().unwrap_or(name).into())
    }

    /// Shows the cards that already have this word.
    pub async fn browse(&self, model: &CardModel, profile: &AnkiProfile, first_field: &str, words: &[&str]) -> Result<()> {
        let clean = |s: &str| s.replace(['"', '\\', '*', '_', ':'], "?");
        let any: Vec<String> = words.iter().map(|w| format!("\"{}:{}\"", clean(first_field), clean(w))).collect();
        let mut query = if any.len() > 1 { format!("({})", any.join(" OR ")) } else { any.concat() };
        if profile.duplicates == Duplicates::AllowOtherDeck {
            query = format!("\"deck:{}\" {query}", model.deck.replace('"', "?"));
        }
        self.ask("guiBrowse", json!({"query": query})).await.map(drop)
    }

    /// The tags of a card about this moment. Without an answer about the tags that are there, they are made from the names alone.
    pub async fn tags(&self, profile: &AnkiProfile, show: &str, episode: &str) -> Vec<String> {
        let known = if crate::tags::depend(&profile.tags) && !show.is_empty() {
            let answer = self.ask_within(Duration::from_secs(5), "getTags", json!({})).await;
            answer.ok().and_then(|all| serde_json::from_value(all).ok()).unwrap_or_default()
        } else {
            Vec::new()
        };
        crate::tags::fill(&profile.tags, crate::tags::Playing { show, episode, names: &self.settings.shows, known: &known })
    }

    /// The name of the field Anki compares to find duplicates.
    pub async fn first_field(&self, model: &str) -> Result<String> {
        let names = self.ask("modelFieldNames", json!({"modelName": model})).await?;
        names.get(0).and_then(Value::as_str).map(String::from).with_context(|| format!("the note type \"{model}\" has no fields"))
    }
}

pub fn note(profile: &AnkiProfile, model: &CardModel, fields: &BTreeMap<String, String>, tags: &[String]) -> Value {
    let options = match profile.duplicates {
        Duplicates::Deny => json!({"allowDuplicate": false}),
        Duplicates::AllowOtherDeck => {
            json!({"allowDuplicate": false, "duplicateScope": "deck", "duplicateScopeOptions": {"deckName": model.deck, "checkChildren": false}})
        }
        Duplicates::Allow => json!({"allowDuplicate": true}),
    };
    json!({"deckName": model.deck, "modelName": model.model, "fields": fields, "tags": tags, "options": options})
}

fn explain(error: &str) -> String {
    match error {
        "cannot create note because it is a duplicate" => "this card is already in Anki".into(),
        "cannot create note because it is empty" => "the first field of the card would be empty".into(),
        "valid api key must be provided" => "AnkiConnect wants an API key: set anki.api-key".into(),
        other => other.into(),
    }
}
