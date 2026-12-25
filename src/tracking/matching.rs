//! Finds out which entry of AniList an episode belongs to. Nuvio knows films and series by the ids and seasons of IMDb,
//! TMDB, TVDB or Kitsu, and AniList has an entry of its own for each season or part of one.
//!
//! arm.haglund.dev lists the anime entries of a series, and none for what is not anime. api.ani.zip has the episodes of
//! one entry with their numbers elsewhere. Both are free services, and a log waits when one of them does not answer.

use super::Video;
use super::services::{Fail, anime, look_up, place};
use crate::app::App;
use serde_json::Value;

/// So many tables of episodes are looked at for one episode.
const TABLES: usize = 8;
const SEQUELS: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub enum Match {
    /// `sure`: it is this episode of this entry, and not only counted from the start of the series.
    Anime { id: i64, episode: i64, sure: bool },
    /// Listed as anime, without an entry.
    Lost,
    NotAnime,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    AniList,
    Kitsu,
    MyAnimeList,
    AniDb,
    Imdb,
    Tmdb,
    Tvdb,
}

/// The ids in Nuvio's names for a video and its series, like `tt0388629:1:5`, `kitsu:46474:3` or `tmdb:209867`.
pub fn ids(video: &Video) -> Vec<(Source, String)> {
    let mut all: Vec<(Source, String)> = Vec::new();
    for name in [&video.id, &video.show] {
        let mut parts = name.split(':');
        let first = parts.next().unwrap_or_default();
        let source = match first {
            "anilist" => Source::AniList,
            "kitsu" => Source::Kitsu,
            "mal" | "myanimelist" => Source::MyAnimeList,
            "anidb" => Source::AniDb,
            "tmdb" => Source::Tmdb,
            "tvdb" => Source::Tvdb,
            _ => Source::Imdb,
        };
        let number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        let id = if source == Source::Imdb { Some(first).filter(|id| id.strip_prefix("tt").is_some_and(number)) } else { parts.find(|p| number(p)) };
        if let Some(id) = id
            && !all.iter().any(|(s, _)| *s == source)
        {
            all.push((source, id.into()));
        }
    }
    all.sort_by_key(|(source, _)| *source as u8);
    all
}

/// An anime entry of a series, with the season that it starts in.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    id: i64,
    film: bool,
    season: Option<i64>,
}

fn entries(answer: &Value, by: Source) -> Vec<Entry> {
    let season = if by == Source::Tmdb { "themoviedb-season" } else { "thetvdb-season" };
    let all = answer.as_array().into_iter().flatten();
    all.filter_map(|e| Some(Entry { id: e["anilist"].as_i64()?, film: e["media"] == "MOVIE", season: e[season].as_i64() })).collect()
}

/// Most likely first: what starts in this season, then what goes through all seasons, then the other seasons.
fn ranked(entries: &[Entry], season: i64) -> Vec<&Entry> {
    let mut all: Vec<&Entry> = entries.iter().filter(|e| e.season == Some(season)).collect();
    all.extend(entries.iter().filter(|e| e.season.is_none() && !e.film));
    if season != 0 {
        all.extend(entries.iter().filter(|e| e.season.is_some_and(|s| s != 0 && s != season) && !e.film));
    }
    all
}

/// The number of an episode inside of an entry, by its number in a season. `None` inside for a special of the entry.
fn within(table: &Value, season: i64, episode: i64) -> Option<Option<i64>> {
    let rows = table["episodes"].as_object()?;
    let (name, _) = rows.iter().find(|(_, row)| row["seasonNumber"].as_i64() == Some(season) && row["episodeNumber"].as_i64() == Some(episode))?;
    Some(name.parse().ok())
}

/// What an episode counts as when only the entry at the start of its season is known: the 15th of 12 is the third of the sequel.
async fn count_on(app: &App, mut id: i64, mut episode: i64) -> Result<(i64, i64), Fail> {
    for _ in 0..SEQUELS {
        let Some(entry) = anime(app, id).await? else { break };
        let total = entry["episodes"].as_i64().unwrap_or(0);
        let mut sequels: Vec<&Value> = entry["relations"]["edges"].as_array().into_iter().flatten().collect();
        sequels.retain(|e| e["relationType"] == "SEQUEL" && e["node"]["type"] == "ANIME" && e["node"]["status"] != "NOT_YET_RELEASED");
        sequels.sort_by_key(|e| match e["node"]["format"].as_str() {
            Some("TV" | "ONA") => 1,
            Some("TV_SHORT") => 2,
            Some("OVA") => 3,
            _ => 4,
        });
        let Some(next) = sequels.first().and_then(|e| e["node"]["id"].as_i64()).filter(|_| total > 0 && episode > total) else { break };
        episode -= total;
        id = next;
    }
    Ok((id, episode))
}

pub async fn find(app: &App, video: &Video) -> Result<Match, Fail> {
    let (season, episode) = (video.season.unwrap_or(1), video.episode.unwrap_or(1));
    let all = ids(video);
    // Sites for anime have an entry for each season, as AniList has.
    if let Some((source, id)) = all.iter().find(|(s, _)| matches!(s, Source::AniList | Source::Kitsu | Source::MyAnimeList | Source::AniDb)) {
        // The last number in the name of the video is the one of the episode there.
        let own = video.id.rsplit(':').next().filter(|_| video.id.split(':').count() == 3).and_then(|n| n.parse().ok()).unwrap_or(episode);
        let name = match source {
            Source::Kitsu => "kitsu",
            Source::MyAnimeList => "myanimelist",
            Source::AniDb => "anidb",
            _ => return Ok(id.parse().map_or(Match::Lost, |id| Match::Anime { id, episode: own, sure: true })),
        };
        let found = look_up(app, &format!("{}/ids?source={name}&id={id}&include=anilist", place("arm"))).await?;
        return Ok(found.and_then(|f| f["anilist"].as_i64()).map_or(Match::Lost, |id| Match::Anime { id, episode: own, sure: true }));
    }
    let mut found = Vec::new();
    for (source, id) in &all {
        let name = match source {
            Source::Imdb => "imdb",
            Source::Tmdb => "themoviedb",
            _ => "thetvdb",
        };
        let answer = look_up(app, &format!("{}/{name}?id={id}&include=anilist,media,thetvdb-season,themoviedb-season", place("arm"))).await?.unwrap_or_default();
        found = entries(&answer, *source);
        if *source == Source::Tmdb {
            // TMDB counts films and series apart, so the same number can be both.
            found.retain(|e| e.film == video.film);
        }
        if !found.is_empty() {
            break;
        }
        if answer.as_array().is_some_and(|a| !a.is_empty()) && *source != Source::Tmdb {
            return Ok(Match::Lost);
        }
    }
    if found.is_empty() {
        return Ok(Match::NotAnime);
    }
    if video.film {
        let film = found.iter().find(|e| e.film).unwrap_or(&found[0]);
        return Ok(Match::Anime { id: film.id, episode: 1, sure: true });
    }
    let ranked = ranked(&found, season);
    for entry in ranked.iter().take(TABLES) {
        let table = look_up(app, &format!("{}/mappings?anilist_id={}", place("anizip"), entry.id)).await?.unwrap_or_default();
        if let Some(Some(episode)) = within(&table, season, episode) {
            return Ok(Match::Anime { id: entry.id, episode, sure: true });
        }
    }
    let Some(start) = ranked.first().filter(|_| season > 0) else { return Ok(Match::Lost) };
    let covers = start.season == Some(season);
    let (id, episode) = count_on(app, start.id, episode).await?;
    // Counting only holds from the first episode of a season on.
    Ok(Match::Anime { id, episode, sure: covers })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn video(id: &str, show: &str) -> Video {
        Video { id: id.into(), show: show.into(), ..Video::default() }
    }

    #[test]
    fn ids_in_the_names_of_nuvio() {
        assert_eq!(ids(&video("tt0388629:1:5", "tt0388629")), [(Source::Imdb, "tt0388629".into())]);
        assert_eq!(ids(&video("kitsu:46474:3", "tt22248376")), [(Source::Kitsu, "46474".into()), (Source::Imdb, "tt22248376".into())]);
        assert_eq!(ids(&video("tmdb:209867:1:2", "tmdb:209867")), [(Source::Tmdb, "209867".into())]);
        assert_eq!(ids(&video("tmdb:movie:129", "")), [(Source::Tmdb, "129".into())]);
        assert_eq!(ids(&video("/home/me/video.mkv", "local")), []);
    }

    #[test]
    fn the_same_season_comes_first() {
        let answer = json!([
            {"anilist": 1, "media": "TV", "thetvdb-season": 1}, {"anilist": 2, "media": "TV", "thetvdb-season": 2},
            {"anilist": 3, "media": "MOVIE"}, {"anilist": 4, "media": "ONA"}, {"anilist": null, "media": "TV", "thetvdb-season": 3}
        ]);
        let all = entries(&answer, Source::Imdb);
        let order = |season| ranked(&all, season).iter().map(|e| e.id).collect::<Vec<_>>();
        assert_eq!((order(2), order(1), order(3)), (vec![2, 4, 1], vec![1, 4, 2], vec![4, 1, 2]));
    }

    #[test]
    fn an_episode_in_the_table_of_an_entry() {
        let table = json!({"episodes": {"1": {"seasonNumber": 2, "episodeNumber": 13}, "S1": {"seasonNumber": 0, "episodeNumber": 1}}});
        assert_eq!(within(&table, 2, 13), Some(Some(1)));
        assert_eq!(within(&table, 0, 1), Some(None));
        assert_eq!(within(&table, 1, 1), None);
    }
}
