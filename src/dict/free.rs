//! Free dictionaries that can be fetched for the user: JMdict, KANJIDIC and JMnedict as Yomitan
//! archives, built every day by https://github.com/yomidevs/jmdict-yomitan from the files of the
//! Electronic Dictionary Research and Development Group.

use crate::github;
use crate::paths::Paths;
use crate::update::Say;
use anyhow::{Result, bail};

const REPOSITORY: &str = "yomidevs/jmdict-yomitan";
pub const STARTER: [&str; 2] = ["JMdict_english", "KANJIDIC_english"];

pub async fn get<T: AsRef<str>>(http: &reqwest::Client, paths: &Paths, names: &[T], say: Say<'_>) -> Result<Vec<String>> {
    let release = github::latest(http, REPOSITORY).await?;
    let zips = || release.assets.iter().filter_map(|a| Some((a.name.strip_suffix(".zip")?, a)));
    let mut titles = Vec::new();
    for name in names {
        let name = name.as_ref();
        let Some((name, asset)) = zips().find(|(n, _)| n.eq_ignore_ascii_case(name)) else {
            bail!("there is no \"{name}\". There are: {}", zips().map(|z| z.0).collect::<Vec<_>>().join(", "));
        };
        let file = crate::media::temporary(&paths.cache, "zip");
        github::download(http, asset, &file.0, &|percent| say(format!("Downloading {name}: {percent} %"))).await?;
        let place = paths.clone();
        let title = tokio::task::spawn_blocking(move || crate::app::add_archive(&place, &file.0, &|_| ())).await??;
        say(format!("Added {title}"));
        titles.push(title);
    }
    Ok(titles)
}
