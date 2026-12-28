//! Recordings of words, from the sources in the config file.

use crate::app::App;
use crate::config::{AudioSource, SourceType};
use crate::dict::language::Language;
use crate::worker::Play;
use anyhow::{Context, Result, anyhow, bail};
use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use md5::Digest;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Recording {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub skip_md5: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceList {
    #[serde(default)]
    audio_sources: Vec<Listed>,
}

#[derive(Deserialize)]
struct Listed {
    #[serde(default)]
    name: Option<String>,
    url: String,
}

/// How long a source may take for one word.
const PATIENCE: Duration = Duration::from_secs(6);
/// The next source starts when the one before it takes longer than this.
const HEAD_START: Duration = Duration::from_millis(600);
/// How long the sources before it still have when a later one has found something.
const GRACE: Duration = Duration::from_millis(700);
/// A source that did not answer is left alone for so long.
const REST: Duration = Duration::from_secs(120);

pub struct Audio {
    http: reqwest::Client,
    folder: PathBuf,
    player: Mutex<Option<(String, tokio::process::Child)>>,
    memory: std::sync::Mutex<Memory>,
}

#[derive(Default)]
struct Memory {
    /// The recordings of the last words, so that a card gets the one that was heard, and at once.
    found: VecDeque<(String, Recording)>,
    /// Addresses without a recording.
    nothing: HashSet<String>,
    /// Sources that did not answer, and since when.
    silent: HashMap<String, Instant>,
}

const ENCODE: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');

/// The site answers, but does not have the word.
#[derive(Debug)]
struct NoRecording(String);

impl std::fmt::Display for NoRecording {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} has no recording of this word", self.0)
    }
}

impl std::error::Error for NoRecording {}

impl Audio {
    pub fn new(http: reqwest::Client, cache: &Path) -> Self {
        Self { http, folder: cache.join("audio"), player: Mutex::new(None), memory: Default::default() }
    }

    fn memory(&self) -> std::sync::MutexGuard<'_, Memory> {
        self.memory.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The recordings that one source has of a word. They are really there, except for lists of a server, which are
    /// taken as they come.
    pub async fn ask(&self, source: &AudioSource, language: Language, term: &str, reading: &str) -> Result<Vec<Recording>> {
        if self.memory().silent.get(&source.url).is_some_and(|since| since.elapsed() < REST) {
            bail!("{} does not answer", source.name);
        }
        let answer = tokio::time::timeout(PATIENCE, async {
            let recording = |name: Option<String>, url: String| Recording {
                name: name.filter(|n| !n.is_empty()).unwrap_or_else(|| source.name.clone()),
                url,
                skip_md5: source.skip_md5.clone(),
            };
            Ok(match source.kind {
                SourceType::File => {
                    let only = recording(None, fill(&source.url, language, term, reading));
                    match self.fetch(&only).await {
                        Ok(_) => vec![only],
                        Err(e) if e.is::<NoRecording>() => Vec::new(),
                        Err(e) => return Err(e),
                    }
                }
                SourceType::Json => self.json(&fill(&source.url, language, term, reading)).await?.audio_sources.into_iter().map(|l| recording(l.name, l.url)).collect(),
                SourceType::Commons => {
                    let answer: Value = self.http.get(commons::search(&source.url, language, term)?).send().await?.error_for_status()?.json().await?;
                    commons::recordings(&answer, language, term, reading)
                        .into_iter()
                        .map(|(speaker, url)| recording(Some(format!("{} ({speaker})", source.name)), url))
                        .collect()
                }
            })
        });
        let answer = answer.await.unwrap_or_else(|_| {
            self.memory().silent.insert(source.url.clone(), Instant::now());
            Err(anyhow!("{} does not answer", source.name))
        });
        match &answer {
            Ok(_) => drop(self.memory().silent.remove(&source.url)),
            Err(e) => crate::log!("audio source {}: {e:#}", source.name),
        }
        answer
    }

    /// Everything that the sources have of a word, in their order.
    pub async fn list(&self, sources: &[AudioSource], language: Language, term: &str, reading: &str) -> Vec<Recording> {
        let all = futures_util::future::join_all(sources.iter().map(|source| self.ask(source, language, term, reading))).await;
        all.into_iter().flatten().flatten().collect()
    }

    /// The recording of the first source that has the word, with its file. A later source only starts when the ones
    /// before it have nothing or take their time.
    pub async fn first(&self, sources: &[AudioSource], language: Language, term: &str, reading: &str) -> Result<(Recording, PathBuf)> {
        let word = sources.iter().map(|s| s.url.as_str()).chain([language.code(), term, reading]).collect::<Vec<_>>().join("\n");
        let known = self.memory().found.iter().find(|(w, _)| *w == word).map(|(_, r)| r.clone());
        if let Some(recording) = known
            && let Ok(file) = self.fetch(&recording).await
        {
            return Ok((recording, file));
        }
        let look = |i: usize| async move {
            let mut problem = None;
            for recording in self.ask(&sources[i], language, term, reading).await? {
                match self.fetch(&recording).await {
                    Ok(file) => return Ok(Some((recording, file))),
                    Err(e) => problem = Some(e),
                }
            }
            problem.filter(|e| !e.is::<NoRecording>()).map_or(Ok(None), Err)
        };
        let found = race(sources.len(), look).await?;
        let mut memory = self.memory();
        memory.found.push_front((word, found.0.clone()));
        memory.found.truncate(200);
        Ok(found)
    }

    /// Whether each source works, seen with a word that everybody has.
    pub async fn check(&self, sources: &[AudioSource], language: Language) -> Vec<(String, String)> {
        let (term, reading) = language.example();
        let all = sources.iter().map(|source| async move {
            let state = match self.ask(source, language, term, reading).await {
                Ok(found) if found.is_empty() => format!("answers, but has no recording of {term}"),
                Ok(found) => match self.fetch(&found[0]).await {
                    Ok(_) if found.len() == 1 => "works".into(),
                    Ok(_) => format!("works, {} recordings of {term}", found.len()),
                    Err(e) => format!("{e:#}"),
                },
                Err(e) => format!("{e:#}"),
            };
            (source.name.clone(), state)
        });
        futures_util::future::join_all(all).await
    }

    /// What an address gives, seen with a word that everybody has.
    pub async fn kind(&self, url: &str, language: Language) -> SourceType {
        let (term, reading) = language.example();
        if reqwest::Url::parse(url).is_ok_and(|u| u.host_str() == Some("commons.wikimedia.org")) {
            SourceType::Commons
        } else if tokio::time::timeout(PATIENCE, self.json(&fill(url, language, term, reading))).await.is_ok_and(|a| a.is_ok()) {
            SourceType::Json
        } else {
            SourceType::File
        }
    }

    async fn json(&self, url: &str) -> Result<SourceList> {
        let response = self.http.get(url).send().await?.error_for_status()?;
        Ok(response.json().await?)
    }

    /// Downloads a recording once. Fails for the "we do not have this word" files some sites send.
    pub async fn fetch(&self, recording: &Recording) -> Result<PathBuf> {
        let nothing = || NoRecording(recording.name.clone());
        if self.memory().nothing.contains(&recording.url) {
            bail!(nothing());
        }
        tokio::fs::create_dir_all(&self.folder).await?;
        let key = hex::encode(md5::Md5::digest(recording.url.as_bytes()));
        for extension in EXTENSIONS {
            let file = self.folder.join(format!("{key}.{extension}"));
            if file.exists() {
                return Ok(file);
            }
        }
        let response = self.http.get(&recording.url).timeout(Duration::from_secs(15)).send().await?;
        let missing = matches!(response.status().as_u16(), 404 | 410);
        let (kind, data) = if missing {
            Default::default()
        } else {
            let response = response.error_for_status()?;
            let kind = response.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
            (kind, response.bytes().await?)
        };
        let not_there = || !recording.skip_md5.is_empty() && hex::encode(md5::Md5::digest(&data)) == recording.skip_md5.to_lowercase();
        if data.len() < 100 || not_there() {
            let mut memory = self.memory();
            if memory.nothing.len() > 2000 {
                memory.nothing.clear();
            }
            memory.nothing.insert(recording.url.clone());
            bail!(nothing());
        }
        let extension = extension_of(&data, &kind).with_context(|| format!("{} did not send an audio file", recording.name))?;
        let file = self.folder.join(format!("{key}.{extension}"));
        // Two may load the same one at the same time, and nobody should see half a file.
        static PARTS: AtomicUsize = AtomicUsize::new(0);
        let part = self.folder.join(format!("{key}.{}-{}.part", std::process::id(), PARTS.fetch_add(1, Ordering::Relaxed)));
        tokio::fs::write(&part, &data).await?;
        tokio::fs::rename(&part, &file).await?;
        Ok(file)
    }

    pub async fn play(&self, recording: &Recording, volume: f64, libmpv: &str, app: &App) -> Result<()> {
        let file = self.fetch(recording).await?;
        let line = format!("{}\n", serde_json::to_string(&Play { file: file.to_string_lossy().into_owned(), volume })?);
        let mut player = self.player.lock().await;
        for _ in 0..2 {
            if player.as_mut().is_none_or(|(library, child)| library != libmpv || !matches!(child.try_wait(), Ok(None))) {
                let mut command = app.nuvio.helper(&app.paths, &["play", libmpv])?;
                command.stdin(Stdio::piped()).stdout(Stdio::null());
                *player = Some((libmpv.into(), command.spawn()?));
            }
            let input = player.as_mut().and_then(|(_, child)| child.stdin.as_mut()).context("the audio player has no input")?;
            if input.write_all(line.as_bytes()).await.is_ok() {
                return Ok(());
            }
            *player = None;
        }
        bail!("the audio player does not start")
    }
}

/// Asks one after the other for the first that has something. When one of them takes its time, the next one starts
/// beside it, and what that finds is taken if those before it do not answer soon.
async fn race<T, F: Future<Output = Result<Option<T>>>>(count: usize, look: impl Fn(usize) -> F) -> Result<T> {
    let numbered = |i: usize| {
        let answer = look(i);
        async move { (i, answer.await) }
    };
    // For each of them: no answer yet, nothing, or something.
    let mut answers: Vec<Option<Option<T>>> = (0..count).map(|_| None).collect();
    let mut running = FuturesUnordered::new();
    let mut problems = Vec::new();
    let mut started = 0;
    let mut wait = tokio::time::Instant::now();
    loop {
        let Some(leader) = answers.iter().position(|a| !matches!(a, Some(None))) else {
            bail!(["No recording of this word".to_string()].into_iter().chain(problems).collect::<Vec<_>>().join(". "));
        };
        if matches!(answers[leader], Some(Some(_))) {
            return Ok(answers.swap_remove(leader).flatten().expect("there is something"));
        }
        if started <= leader {
            running.push(numbered(started));
            started += 1;
            wait = tokio::time::Instant::now() + HEAD_START;
        }
        let ready = answers.iter().position(|a| matches!(a, Some(Some(_))));
        tokio::select! {
            Some((i, answer)) = running.next() => {
                answers[i] = Some(answer.unwrap_or_else(|e| {
                    problems.push(format!("{e:#}"));
                    None
                }));
                if ready.is_none() && matches!(answers[i], Some(Some(_))) {
                    wait = tokio::time::Instant::now() + GRACE;
                }
            }
            () = tokio::time::sleep_until(wait), if ready.is_some() || started < count => match ready {
                Some(i) => return Ok(answers.swap_remove(i).flatten().expect("there is something")),
                None => {
                    running.push(numbered(started));
                    started += 1;
                    wait = tokio::time::Instant::now() + HEAD_START;
                }
            },
        }
    }
}

/// Wikimedia Commons: words that volunteers have read, most of them for Lingua Libre. The licence stands on the page
/// of each file.
mod commons {
    use super::*;

    /// How the files name the language.
    fn code(language: Language) -> &'static str {
        match language {
            Language::Japanese => "jpn",
            Language::Chinese => "cmn",
            Language::English => "eng",
            Language::French => "fra",
            Language::German => "deu",
            Language::Spanish => "spa",
            Language::Nothing => "",
        }
    }

    pub fn search(site: &str, language: Language, term: &str) -> Result<reqwest::Url> {
        // Japanese names have the reading after the word. For the others the whole end of the name is known, and without
        // it there would be too many longer words.
        let name = if language == Language::Japanese {
            // Quotes and backslashes would end the phrase.
            format!("\"{}\"", term.replace(['"', '\\'], " "))
        } else {
            let plain: String = term.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '\'') { c } else { '.' }).collect();
            format!("/-{plain}\\.wav/")
        };
        let parameters = [
            ("action", "query"),
            ("format", "json"),
            ("formatversion", "2"),
            ("generator", "search"),
            ("gsrnamespace", "6"),
            ("gsrlimit", "50"),
            ("gsrsearch", &format!("intitle:{name} incategory:\"Lingua Libre pronunciation-{}\"", code(language))),
            ("prop", "videoinfo"),
            ("viprop", "url|derivatives|user"),
            ("vilimit", "1"),
        ];
        Ok(reqwest::Url::parse_with_params(&format!("{}/w/api.php", site.trim_end_matches('/')), parameters)?)
    }

    /// Speaker and address. The search also finds longer words, and the names of the files tell which ones are ours:
    /// `LL-Q5287 (jpn)-SPEAKER-日本 (にほん).wav`.
    pub fn recordings(answer: &Value, language: Language, term: &str, reading: &str) -> Vec<(String, String)> {
        let mut pages: Vec<&Value> = answer["query"]["pages"].as_array().into_iter().flatten().collect();
        pages.sort_by_key(|p| p["index"].as_i64());
        let endings = [format!("-{term}"), format!("-{term} ({reading})"), format!("-{term}（{reading}）")];
        let mark = format!("({})-", code(language));
        let ours = |page: &&Value| {
            let name = page["title"].as_str()?.rsplit_once('.')?.0.split_once(mark.as_str())?.1;
            let speaker = endings.iter().find_map(|e| name.strip_suffix(e.as_str())).filter(|s| !s.is_empty())?;
            let file = &page["videoinfo"][0];
            // Nearly everybody brings the own voice, which tells where the name ends: "Ann-summer-house" by Ann is another word.
            let user = file["user"].as_str().unwrap_or_default();
            if speaker != user && !user.is_empty() && name.strip_prefix(user).is_some_and(|rest| rest.starts_with('-')) {
                return None;
            }
            // An MP3 is a fifth of the original, and every Anki plays it.
            let small = file["derivatives"].as_array().into_iter().flatten().find(|d| d["type"] == "audio/mpeg").and_then(|d| d["src"].as_str());
            let unclear = speaker != user && speaker.contains('-');
            Some((unclear, (speaker.to_string(), small.or(file["url"].as_str())?.to_string())))
        };
        let mut found: Vec<(bool, (String, String))> = pages.iter().filter_map(ours).collect();
        found.sort_by_key(|(unclear, _)| *unclear);
        found.into_iter().map(|(_, recording)| recording).collect()
    }
}

/// An address from the settings, for one word.
pub fn fill(url: &str, language: Language, term: &str, reading: &str) -> String {
    let encode = |s: &str| percent_encoding::utf8_percent_encode(s, ENCODE).to_string();
    let reading = if reading.is_empty() { term } else { reading };
    url.replace("{term}", &encode(term))
        .replace("{expression}", &encode(term))
        .replace("{reading}", &encode(reading))
        .replace("{language}", language.code())
}

const EXTENSIONS: [&str; 7] = ["mp3", "opus", "ogg", "m4a", "aac", "flac", "wav"];

/// By content first: servers are often wrong about the type.
fn extension_of(data: &[u8], kind: &str) -> Option<&'static str> {
    Some(match data {
        [b'I', b'D', b'3', ..] => "mp3",
        [0xff, b, ..] if b & 0xf6 == 0xf0 => "aac",
        [0xff, b, ..] if b & 0xe0 == 0xe0 => "mp3",
        [b'O', b'g', b'g', b'S', ..] => {
            if data.windows(8).take(200).any(|w| w == b"OpusHead") {
                "opus"
            } else {
                "ogg"
            }
        }
        [b'f', b'L', b'a', b'C', ..] => "flac",
        [b'R', b'I', b'F', b'F', ..] => "wav",
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => "m4a",
        _ if kind.starts_with("audio/mpeg") => "mp3",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Sources that answer after some time, and which of them were asked. The clock jumps from one event to the next.
    async fn asked(sources: &[(u64, Result<Option<&'static str>, &'static str>)]) -> (String, u64, Vec<usize>) {
        let asked = std::sync::Mutex::new(Vec::new());
        let start = tokio::time::Instant::now();
        let look = |i: usize| {
            asked.lock().unwrap().push(i);
            async move {
                tokio::time::sleep(Duration::from_millis(sources[i].0)).await;
                sources[i].1.map_err(anyhow::Error::msg)
            }
        };
        let found = race(sources.len(), look).await.map_or_else(|e| format!("{e:#}"), String::from);
        (found, start.elapsed().as_millis() as u64, asked.into_inner().unwrap())
    }

    #[tokio::test(start_paused = true)]
    async fn the_first_source_that_has_the_word() {
        let run = async |sources: &[_], expected: (&str, u64, &[usize])| {
            let (found, time, order) = asked(sources).await;
            assert_eq!((found.as_str(), time, order.as_slice()), expected);
        };
        // Nobody else is asked when the first one has it.
        run(&[(100, Ok(Some("a"))), (0, Ok(Some("b")))], ("a", 100, &[0])).await;
        run(&[(100, Ok(None)), (50, Ok(Some("b"))), (0, Ok(Some("c")))], ("b", 150, &[0, 1])).await;
        // A slow one gets company, and is still taken when it answers soon after.
        run(&[(1000, Ok(Some("a"))), (100, Ok(Some("b")))], ("a", 1000, &[0, 1])).await;
        run(&[(5000, Ok(Some("a"))), (100, Ok(Some("b")))], ("b", 1400, &[0, 1])).await;
        // The order counts, not who is faster.
        run(&[(1200, Ok(None)), (700, Ok(Some("b"))), (10, Ok(Some("c")))], ("b", 1300, &[0, 1, 2])).await;
        run(&[(10, Err("a is broken")), (10, Ok(None))], ("No recording of this word. a is broken", 20, &[0, 1])).await;
        run(&[], ("No recording of this word", 0, &[])).await;
    }

    #[test]
    fn words_on_wikimedia_commons() {
        let page = |index: u64, title: &str, small: bool| {
            let derivatives = if small { json!([{"src": format!("small {title}"), "type": "audio/mpeg"}]) } else { json!([]) };
            json!({"title": title, "index": index, "videoinfo": [{"url": format!("original {title}"), "derivatives": derivatives}]})
        };
        let answer = json!({"query": {"pages": [
            page(3, "File:LL-Q5287 (jpn)-B-C-日本.wav", true),
            page(1, "File:LL-Q5287 (jpn)-A-日本 (にほん).wav", false),
            page(2, "File:LL-Q5287 (jpn)-A-日本 (にっぽん).wav", true),
            page(4, "File:LL-Q5287 (jpn)-A-全日本.wav", true),
            page(5, "File:LL-Q5287 (jpn)-A-日本語.wav", true),
        ]}});
        let found = commons::recordings(&answer, Language::Japanese, "日本", "にほん");
        let expected = [("A", "original File:LL-Q5287 (jpn)-A-日本 (にほん).wav"), ("B-C", "small File:LL-Q5287 (jpn)-B-C-日本.wav")];
        assert_eq!(found, expected.map(|(a, b)| (a.to_string(), b.to_string())));
        let by = |index: u64, user: &str, name: &str| json!({"title": format!("File:LL-Q1860 (eng)-{name}.wav"), "index": index, "videoinfo": [{"url": "x", "user": user}]});
        let houses = json!({"query": {"pages": [by(1, "Ann", "Ann-summer-house"), by(2, "A club", "Bob-Lee-house"), by(3, "I10-10I", "I10-10I-house")]}});
        let speakers: Vec<String> = commons::recordings(&houses, Language::English, "house", "").into_iter().map(|(speaker, _)| speaker).collect();
        assert_eq!(speakers, ["I10-10I", "Bob-Lee"]);
        assert!(commons::recordings(&json!({"batchcomplete": true}), Language::Japanese, "日本", "").is_empty());
        let url = commons::search("https://commons.wikimedia.org/", Language::Japanese, "a\" b").unwrap();
        assert!(url.query_pairs().any(|(k, v)| k == "gsrsearch" && v.starts_with("intitle:\"a  b\" incategory:")), "{url}");
    }

    #[test]
    fn addresses_are_filled_in() {
        assert_eq!(fill("http://x/{term}【{reading}】.mp3", Language::Japanese, "食べる", "たべる"), "http://x/%E9%A3%9F%E3%81%B9%E3%82%8B【%E3%81%9F%E3%81%B9%E3%82%8B】.mp3");
        assert_eq!(fill("http://x/?k={expression}&r={reading}", Language::Japanese, "a b&c", ""), "http://x/?k=a%20b%26c&r=a%20b%26c");
    }
}
