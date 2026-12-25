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

/// The same for any address. `wanted` is the SHA-256 of the file.
pub async fn download_from(http: &reqwest::Client, url: &str, name: &str, wanted: &str, to: &Path, progress: &(dyn Fn(u64) + Sync)) -> Result<()> {
    let answer = http.get(url).send().await.with_context(|| format!("{name} could not be downloaded"))?.error_for_status()?;
    let total = answer.content_length().unwrap_or(0).max(1);
    let mut file = tokio::fs::File::create(to).await?;
    let mut hash = sha2::Sha256::new();
    let mut stream = answer.bytes_stream();
    let (mut done, mut shown) = (0u64, 0u64);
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
    file.sync_all().await?;
    if hex::encode(hash.finalize()) != wanted.to_ascii_lowercase() {
        bail!("{name} arrived damaged");
    }
    Ok(())
}
