//! Releases on GitHub: looking them up and downloading their files.

use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use serde::Deserialize;
use sha2::Digest;
use std::path::Path;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Release {
    #[serde(rename = "tag_name")]
    pub tag: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    /// Like 2026-12-20T10:00:00Z.
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }

    /// For how many seconds it has been out.
    pub fn age(&self) -> Option<u64> {
        let since: u64 = rusqlite::Connection::open_in_memory().ok()?.query_row("SELECT unixepoch(?1)", [self.published_at.as_ref()?], |r| r.get(0)).ok()?;
        Some(crate::update::now().saturating_sub(since))
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Asset {
    pub name: String,
    #[serde(rename = "browser_download_url")]
    url: String,
    /// "sha256:" and the checksum GitHub calculated when the file was uploaded.
    #[serde(default)]
    digest: Option<String>,
}

/// Development builds can use a server of their own, to test updates.
fn api() -> String {
    std::env::var("STUDY_TOOLS_GITHUB").ok().filter(|_| cfg!(debug_assertions)).unwrap_or_else(|| "https://api.github.com".into())
}

/// The last releases, without drafts and previews.
pub async fn releases(http: &reqwest::Client, repository: &str) -> Result<Vec<Release>> {
    let mut all: Vec<Release> = ask(http, &format!("{repository}/releases?per_page=20")).await?;
    all.retain(|r| !r.draft && !r.prerelease);
    Ok(all)
}

pub async fn latest(http: &reqwest::Client, repository: &str) -> Result<Release> {
    ask(http, &format!("{repository}/releases/latest")).await
}

async fn ask<T: serde::de::DeserializeOwned>(http: &reqwest::Client, what: &str) -> Result<T> {
    let answer = http
        .get(format!("{}/repos/{what}", api()))
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .context("GitHub cannot be reached")?;
    if matches!(answer.status().as_u16(), 403 | 429) {
        // It answers an address 60 times an hour, and people in one house or school can share theirs.
        let when = answer.headers().get("x-ratelimit-reset").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
        let minutes = when.map_or(60, |t| t.saturating_sub(crate::update::now()) / 60 + 1);
        bail!("GitHub had too many questions from this address, and answers again in {minutes} minutes");
    }
    answer.error_for_status()?.json().await.context("GitHub's answer was not understood")
}

/// Reads a small file of a release.
pub async fn json<T: serde::de::DeserializeOwned>(http: &reqwest::Client, asset: &Asset) -> Result<T> {
    Ok(http.get(&asset.url).timeout(Duration::from_secs(30)).send().await?.error_for_status()?.json().await?)
}

/// Downloads a file and compares it with its checksum. `progress` gets the percentage.
pub async fn download(http: &reqwest::Client, asset: &Asset, to: &Path, progress: &(dyn Fn(u64) + Sync)) -> Result<()> {
    let wanted = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).with_context(|| format!("{} has no checksum", asset.name))?;
    download_from(http, &asset.url, &asset.name, wanted, to, progress).await
}

/// The same for any address. `wanted` is the SHA-256 of the file. When the connection breaks, the next one brings the rest.
pub async fn download_from(http: &reqwest::Client, url: &str, name: &str, wanted: &str, to: &Path, progress: &(dyn Fn(u64) + Sync)) -> Result<()> {
    let mut file = tokio::fs::File::create(to).await?;
    let mut hash = sha2::Sha256::new();
    let (mut done, mut shown, mut breaks) = (0u64, 0u64, 0);
    loop {
        let rest = async {
            let ask = http.get(url);
            let ask = if done > 0 { ask.header("Range", format!("bytes={done}-")) } else { ask };
            let answer = ask.send().await.with_context(|| format!("{name} could not be downloaded"))?.error_for_status()?;
            if done > 0 && answer.status() != 206 {
                // This server only has all of it.
                (file, hash, done) = (tokio::fs::File::create(to).await?, sha2::Sha256::new(), 0);
            }
            let total = (done + answer.content_length().unwrap_or(0)).max(1);
            let mut stream = answer.bytes_stream();
            while let Some(part) =
                tokio::time::timeout(Duration::from_secs(60), stream.next()).await.with_context(|| format!("the download of {name} stopped"))?
            {
                let part = part.with_context(|| format!("the download of {name} was interrupted"))?;
                hash.update(&part);
                file.write_all(&part).await?;
                done += part.len() as u64;
                let percent = (done * 100 / total).min(100);
                if percent >= shown + 5 {
                    shown = percent;
                    progress(percent);
                }
            }
            Ok::<_, anyhow::Error>(())
        };
        let Err(error) = rest.await else { break };
        // What the server does not have, it will not have in a moment, either.
        if breaks == 5 || error.downcast_ref::<reqwest::Error>().is_some_and(reqwest::Error::is_status) {
            return Err(error);
        }
        tokio::time::sleep(Duration::from_secs(1 << breaks)).await;
        breaks += 1;
    }
    file.sync_all().await?;
    if hex::encode(hash.finalize()) != wanted.to_ascii_lowercase() {
        bail!("{name} arrived damaged");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    /// A server that breaks off in the middle of its first answer. Returns the file, and where each question began.
    async fn broken(ranges: bool) -> (bool, Vec<usize>) {
        let text = "0123456789".repeat(30_000);
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/file", server.local_addr().unwrap());
        let body = text.clone();
        let asked = tokio::spawn(async move {
            let mut asked = Vec::new();
            for part in [2, 1] {
                let (mut to, _) = server.accept().await.unwrap();
                let mut ask = [0; 4096];
                let length = to.read(&mut ask).await.unwrap();
                let ask = String::from_utf8_lossy(&ask[..length]).to_lowercase();
                let from: usize = ask.split_once("range: bytes=").map_or(0, |(_, rest)| rest.split_once('-').unwrap().0.parse().unwrap());
                asked.push(from);
                let (from, status) = if ranges && from > 0 { (from, "206 Partial Content") } else { (0, "200 OK") };
                let length = body.len() - from;
                to.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\n\r\n").as_bytes()).await.unwrap();
                to.write_all(&body.as_bytes()[from..from + length / part]).await.unwrap();
            }
            asked
        });
        let file = std::env::temp_dir().join(format!("nuvigo-broken-{}-{ranges}", std::process::id()));
        let sum = hex::encode(sha2::Sha256::digest(&text));
        let done = download_from(&reqwest::Client::new(), &address, "It", &sum, &file, &|_| ()).await;
        let whole = done.is_ok() && std::fs::read_to_string(&file).unwrap() == text;
        let _ = std::fs::remove_file(file);
        (whole, asked.await.unwrap())
    }

    #[tokio::test]
    async fn a_download_goes_on_after_a_break() {
        assert_eq!(broken(true).await, (true, vec![0, 150_000]));
        assert_eq!(broken(false).await, (true, vec![0, 150_000]));
    }
}
