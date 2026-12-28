//! Free dictionaries that can be fetched for the user, by the language that is learned and the one that explains it:
//!
//! - Japanese: JMdict, KANJIDIC and JMnedict of the Electronic Dictionary Research and Development Group, built every day
//!   by https://github.com/yomidevs/jmdict-yomitan
//! - Chinese: CC-CEDICT, built by https://github.com/MarvNC/cc-cedict-yomitan
//! - The others: Wiktionary, from https://github.com/yomidevs/wiktionary-to-yomitan

use super::import;
use super::language::Language::{self, *};
use crate::github;
use crate::paths::Paths;
use crate::update::Say;
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Duration;

const JMDICT: &str = "yomidevs/jmdict-yomitan";
const CEDICT: &str = "MarvNC/cc-cedict-yomitan";
/// Its files are not at GitHub.
const WIKTIONARY: &str = "https://huggingface.co";
const FILES: &str = "datasets/daxida/wty-release";
/// English in easy words, from https://simple.wiktionary.org
const SIMPLE: &str = "simple-simple";

/// The languages that explain, by their code, with the name that they have in the files of JMdict, and those that
/// Wiktionary explains each language in. The TV version has the same list.
#[derive(serde::Deserialize)]
struct Known {
    explained: Vec<(String, String, String)>,
    wiktionary: HashMap<String, Vec<String>>,
}
static KNOWN: LazyLock<Known> = LazyLock::new(|| serde_json::from_str(include_str!("../../assets/dictionaries.json")).expect("the list of dictionaries is valid"));

fn wiktionary(language: Language) -> &'static [String] {
    KNOWN.wiktionary.get(language.code()).map_or(&[], |all| all)
}

/// The languages that there are explanations in for this one: code and name.
pub fn explained_in(language: Language) -> Vec<(&'static str, &'static str)> {
    let there = |(code, _, file): &&(String, String, String)| match language {
        Japanese => !file.is_empty(),
        _ => wiktionary(language).contains(code),
    };
    KNOWN.explained.iter().filter(there).map(|(code, name, _)| (code.as_str(), name.as_str())).collect()
}

pub struct Offer {
    /// The names that `get` knows.
    pub names: Vec<String>,
    /// How they are called in a sentence.
    pub title: &'static str,
    pub about: String,
}

/// What a beginner needs. English explains where the wanted language does not.
pub fn starter(language: Language, explained: &str) -> Offer {
    let all = explained_in(language);
    let (code, name) = all.iter().find(|(code, _)| *code == explained).copied().unwrap_or(("en", "English"));
    match language {
        Japanese => {
            let file = KNOWN.explained.iter().find(|e| e.0 == code).map_or("english", |e| e.2.as_str());
            let kanji = if ["french", "spanish"].contains(&file) { file } else { "english" };
            Offer {
                names: vec![format!("JMdict_{file}"), format!("KANJIDIC_{kanji}")],
                title: "JMdict and KANJIDIC",
                about: format!("JMdict for words and KANJIDIC for kanji, in {name}."),
            }
        }
        Chinese if code == "en" => Offer {
            names: vec!["CC-CEDICT".into(), "CC-CEDICT.Hanzi".into()],
            title: "CC-CEDICT",
            about: "CC-CEDICT, for words and for single characters, in English.".into(),
        },
        Nothing => Offer { names: Vec::new(), title: "", about: String::new() },
        _ => {
            // The whole one would be 112 MB, and it is not written for learners.
            if (language, code) == (English, "en") {
                return Offer { names: vec![SIMPLE.into()], title: "Wiktionary", about: "Wiktionary in simple English, which is made for learners.".into() };
            }
            Offer { names: vec![format!("{}-{code}", language.code())], title: "Wiktionary", about: format!("Wiktionary, with {} explained in {name}.", language.name()) }
        }
    }
}

/// What the place with the files of Wiktionary says about one.
async fn checksum(http: &reqwest::Client, path: &str) -> Result<String> {
    let address = format!("{WIKTIONARY}/api/{FILES}/paths-info/main");
    let question = serde_json::json!({"paths": [path]}).to_string();
    let answer = http.post(address).header("Content-Type", "application/json").timeout(Duration::from_secs(20)).body(question).send().await;
    let answer = answer.context("Wiktionary's dictionaries cannot be reached")?.error_for_status()?.text().await?;
    let files: Vec<Value> = serde_json::from_str(&answer)?;
    Ok(files.first().and_then(|f| f["lfs"]["oid"].as_str()).with_context(|| format!("there is no {path} any more"))?.into())
}

pub async fn get<T: AsRef<str>>(http: &reqwest::Client, paths: &Paths, names: &[T], say: Say<'_>) -> Result<Vec<String>> {
    let mut titles = Vec::new();
    for name in names {
        let name = name.as_ref();
        let file = crate::media::temporary(&paths.cache, "zip");
        // "de-en" or "wty-de-en", as its files are called.
        let pair = name.trim_start_matches("wty-").to_lowercase();
        let pair = pair.split_once('-').filter(|(of, to)| pair == SIMPLE || Language::ALL.iter().any(|l| l.code() == *of && wiktionary(*l).iter().any(|code| code == to)));
        let mut title = None;
        if let Some((of, to)) = pair {
            title = Some(if of == "simple" { "Wiktionary simple English".into() } else { format!("Wiktionary {of}-{to}") });
            let path = format!("latest/dict/{of}/{to}/wty-{of}-{to}.zip");
            let sum = checksum(http, &path).await?;
            let address = format!("{WIKTIONARY}/{FILES}/resolve/main/{path}");
            github::download_from(http, &address, "Wiktionary", &sum, &file.0, &|percent| say(format!("Downloading Wiktionary: {percent} %"))).await?;
        } else {
            let release = github::latest(http, if name.to_uppercase().starts_with("CC-C") { CEDICT } else { JMDICT }).await?;
            let zips = || release.assets.iter().filter_map(|a| Some((a.name.strip_suffix(".zip")?, a)));
            let Some((name, asset)) = zips().find(|(n, _)| n.eq_ignore_ascii_case(name)) else {
                bail!("there is no \"{name}\". There are: {}, CC-CEDICT, and pairs like de-en", zips().map(|z| z.0).collect::<Vec<_>>().join(", "));
            };
            github::download(http, asset, &file.0, &|percent| say(format!("Downloading {name}: {percent} %"))).await?;
        }
        let place = paths.dictionaries();
        say("Reading it".into());
        let title = tokio::task::spawn_blocking(move || import::yomitan_as(&file.0, &place, title, &|_| ())).await??.title;
        say(format!("Added {title}"));
        titles.push(title);
    }
    Ok(titles)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers() {
        assert_eq!(starter(Japanese, "en").names, ["JMdict_english", "KANJIDIC_english"]);
        assert_eq!(starter(Japanese, "de").names, ["JMdict_german", "KANJIDIC_english"]);
        assert_eq!(starter(Chinese, "en").names[0], "CC-CEDICT");
        assert_eq!(starter(Chinese, "fr").names, ["zh-fr"]);
        assert_eq!(starter(English, "en").names, [SIMPLE]);
        assert_eq!(starter(German, "vi").names, ["de-en"], "English when there is no other");
        for language in Language::ALL {
            assert!(explained_in(language).iter().any(|e| e.0 == "en"));
            assert!(wiktionary(language).iter().all(|code| KNOWN.explained.iter().any(|e| e.0 == *code)));
        }
    }
}
