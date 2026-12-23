//! Recordings of words, from the sources in the config file.

use crate::app::App;
use crate::config::{AudioSource, SourceType};
use crate::worker::Play;
use anyhow::{Context, Result, bail};
use md5::Digest;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;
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

pub struct Audio {
    http: reqwest::Client,
    folder: PathBuf,
    player: Mutex<Option<(String, tokio::process::Child)>>,
}

const ENCODE: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');

impl Audio {
    pub fn new(http: reqwest::Client, cache: &Path) -> Self {
        Self { http, folder: cache.join("audio"), player: Mutex::new(None) }
    }

    /// What each source offers for a word, in order. The files themselves are not checked yet.
    pub async fn list(&self, sources: &[AudioSource], term: &str, reading: &str) -> Vec<Recording> {
        let jobs = sources.iter().map(|source| {
            let url = fill(&source.url, term, reading);
            async move {
                match source.kind {
                    SourceType::File => vec![Recording { name: source.name.clone(), url, skip_md5: source.skip_md5.clone() }],
                    SourceType::Json => match self.json(&url).await {
                        Ok(list) => list
                            .audio_sources
                            .into_iter()
                            .map(|l| Recording {
                                name: l.name.filter(|n| !n.is_empty()).unwrap_or_else(|| source.name.clone()),
                                url: l.url,
                                skip_md5: source.skip_md5.clone(),
                            })
                            .collect(),
                        Err(e) => {
                            crate::log!("audio source {}: {e:#}", source.name);
                            Vec::new()
                        }
                    },
                }
            }
        });
        futures_util::future::join_all(jobs).await.into_iter().flatten().collect()
    }

    /// What an address gives, seen with a word that everybody has.
    pub async fn kind(&self, url: &str) -> SourceType {
        if self.json(&fill(url, "食べる", "たべる")).await.is_ok() {
            SourceType::Json
        } else {
            SourceType::File
        }
    }

    async fn json(&self, url: &str) -> Result<SourceList> {
        let response = self.http.get(url).timeout(std::time::Duration::from_secs(5)).send().await?.error_for_status()?;
        Ok(response.json().await?)
    }

    /// Downloads a recording once. Fails for the "we do not have this word" files some sites send.
    pub async fn fetch(&self, recording: &Recording) -> Result<PathBuf> {
        tokio::fs::create_dir_all(&self.folder).await?;
        let key = hex::encode(md5::Md5::digest(recording.url.as_bytes()));
        for extension in EXTENSIONS {
            let file = self.folder.join(format!("{key}.{extension}"));
            if file.exists() {
                return Ok(file);
            }
        }
        let response = self.http.get(&recording.url).timeout(std::time::Duration::from_secs(15)).send().await?.error_for_status()?;
        let kind = response.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
        let data = response.bytes().await?;
        if data.len() < 100 {
            bail!("no recording");
        }
        if !recording.skip_md5.is_empty() && hex::encode(md5::Md5::digest(&data)) == recording.skip_md5.to_lowercase() {
            bail!("{} has no recording of this word", recording.name);
        }
        let extension = extension_of(&data, &kind).context("this is not an audio file")?;
        let file = self.folder.join(format!("{key}.{extension}"));
        tokio::fs::write(&file, &data).await?;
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

fn fill(url: &str, term: &str, reading: &str) -> String {
    let encode = |s: &str| percent_encoding::utf8_percent_encode(s, ENCODE).to_string();
    let reading = if reading.is_empty() { term } else { reading };
    url.replace("{term}", &encode(term))
        .replace("{expression}", &encode(term))
        .replace("{reading}", &encode(reading))
        .replace("{language}", "ja")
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
