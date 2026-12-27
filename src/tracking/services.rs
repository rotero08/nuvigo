//! NihongoTracker and AniList: how each of them is asked, and what a log looks like there.

use super::matching::{Match, Source, ids};
use super::{Job, Video};
use crate::app::App;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

pub const KEY_PAGE: &str = "https://nihongotracker.app/settings";

/// Nuvigo's page on the web, which leads to AniList and back to whoever has asked (docs/anilist/index.html).
const ANILIST_PAGE: &str = "https://delfostdev.github.io/nuvigo/anilist/";
/// How long somebody may take to allow it there.
const ANILIST_PATIENCE: Duration = Duration::from_secs(20 * 60);

impl App {
    /// The address that connects AniList. The browser comes back from there to the local server, with the text that is the key.
    pub fn anilist_page(&self) -> anyhow::Result<String> {
        let code = crate::launch::random()?;
        let here = self.base.trim_start_matches("http://").split('/').next().unwrap_or_default();
        let page = format!("{ANILIST_PAGE}#to={here}/anilist/{code}");
        *self.anilist_code.lock().unwrap() = Some((code, Instant::now()));
        Ok(page)
    }

    pub fn asked_anilist(&self, code: &str) -> bool {
        self.anilist_code.lock().unwrap().as_ref().is_some_and(|(own, since)| own == code && since.elapsed() < ANILIST_PATIENCE)
    }
}

const PATIENCE: Duration = Duration::from_secs(30);
const ENTRY: &str = "query($id:Int){Media(id:$id,type:ANIME){id episodes duration format status title{native romaji english} coverImage{large} \
    relations{edges{relationType node{id type format status}}}}}";
const LIST: &str = "query($id:Int){Media(id:$id,type:ANIME){episodes status title{romaji english native} mediaListEntry{status progress repeat}}}";
const SAVE: &str = "mutation($mediaId:Int,$status:MediaListStatus,$progress:Int,$repeat:Int,$startedAt:FuzzyDateInput,$completedAt:FuzzyDateInput){\
    SaveMediaListEntry(mediaId:$mediaId,status:$status,progress:$progress,repeat:$repeat,startedAt:$startedAt,completedAt:$completedAt){status progress}}";

/// Why something was not done.
#[derive(Debug, PartialEq)]
pub enum Fail {
    /// It can work another time.
    Later(String),
    /// The key or the token is not accepted.
    Key,
    /// It will not work.
    Never(String),
}

impl From<reqwest::Error> for Fail {
    fn from(error: reqwest::Error) -> Self {
        // The address in the error could have a key in it one day.
        Self::Later(if error.is_timeout() { "no answer in time".into() } else { format!("no connection ({})", error.without_url()) })
    }
}

/// Development builds can use a server of their own.
pub fn own_place() -> Option<String> {
    std::env::var("STUDY_TOOLS_TRACKERS").ok().filter(|_| cfg!(debug_assertions))
}

/// The address of a service.
pub fn place(service: &str) -> String {
    if let Some(own) = own_place() {
        return format!("{own}/{service}");
    }
    match service {
        "nihongotracker" => "https://nihongotracker.app/api",
        "anilist" => "https://graphql.anilist.co",
        "arm" => "https://arm.haglund.dev/api/v2",
        "jiten" => "https://api.jiten.moe/api",
        // A list of all titles that Jiten has, which GitHub makes anew every few days (titles/build.py).
        "titles" => "https://github.com/delfostdev/nuvigo/releases/download/titles/titles.json",
        _ => "https://api.ani.zip",
    }
    .into()
}

fn passes(status: u16) -> bool {
    matches!(status, 408 | 425 | 429) || status >= 500
}

/// What is at an address, or nothing if there is nothing.
pub async fn look_up(app: &App, url: &str) -> Result<Option<Value>, Fail> {
    let answer = app.http.get(url).header("Accept", "application/json").timeout(PATIENCE).send().await?;
    match answer.status().as_u16() {
        200..=299 => Ok(Some(answer.json().await?)),
        status if passes(status) => Err(Fail::Later(format!("{} answers with {status}", answer.url().host_str().unwrap_or_default()))),
        _ => Ok(None),
    }
}

async fn anilist(app: &App, token: Option<&str>, query: &str, about: Value) -> Result<Value, Fail> {
    let mut request = app.http.post(place("anilist")).header("Accept", "application/json").timeout(PATIENCE).json(&json!({"query": query, "variables": about}));
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let answer = request.send().await?;
    let status = answer.status().as_u16();
    let value: Value = answer.json().await.unwrap_or_default();
    let said = value["errors"][0]["message"].as_str().unwrap_or_default().to_string();
    match status {
        200..=299 if said.is_empty() => Ok(value["data"].clone()),
        404 => Ok(Value::Null),
        _ if status == 401 || token.is_some() && said.to_lowercase().contains("token") => Err(Fail::Key),
        _ if passes(status) || status == 403 => Err(Fail::Later(format!("AniList answers with {status}"))),
        _ => Err(Fail::Never(if said.is_empty() { format!("AniList answers with {status}") } else { said })),
    }
}

/// An entry of AniList. Everybody can read them.
pub async fn anime(app: &App, id: i64) -> Result<Option<Value>, Fail> {
    if let Some(known) = app.tracking.entries.lock().unwrap().get(&id) {
        return Ok(Some(known.clone()));
    }
    let entry = anilist(app, None, ENTRY, json!({"id": id})).await?["Media"].take();
    if entry.is_null() {
        return Ok(None);
    }
    app.tracking.entries.lock().unwrap().insert(id, entry.clone());
    Ok(Some(entry))
}

/// Whose key it is.
pub async fn nihongotracker_name(app: &App, key: &str) -> Result<String, Fail> {
    let answer = app.http.get(format!("{}/users/me", place("nihongotracker"))).header("X-API-Key", key).timeout(PATIENCE).send().await?;
    match answer.status().as_u16() {
        200..=299 => Ok(answer.json::<Value>().await?["username"].as_str().unwrap_or("?").into()),
        401 | 403 => Err(Fail::Key),
        status => Err(Fail::Later(format!("NihongoTracker answers with {status}"))),
    }
}

pub async fn anilist_name(app: &App, token: &str) -> Result<String, Fail> {
    Ok(anilist(app, Some(token), "query{Viewer{name}}", json!({})).await?["Viewer"]["name"].as_str().unwrap_or("?").into())
}

// ---- NihongoTracker ----

/// What stands for a film or a series in the catalogue there. Only an exact title counts.
async fn in_catalogue(app: &App, video: &Video) -> Result<Option<Value>, Fail> {
    let (kind, letter, search) = if video.film { ("movie", 'm', "movie") } else { ("tv%20show", 's', "tv_show") };
    let base = place("nihongotracker");
    if let Some((_, id)) = ids(video).iter().find(|(source, _)| *source == Source::Tmdb) {
        return look_up(app, &format!("{base}/media/{kind}/{letter}{id}")).await;
    }
    if video.title.trim().is_empty() {
        return Ok(None);
    }
    let title = percent_encoding::utf8_percent_encode(video.title.trim(), percent_encoding::NON_ALPHANUMERIC);
    let found = look_up(app, &format!("{base}/media/search?search={title}&type={search}&page=1&perPage=8")).await?.unwrap_or_default();
    let list = found.as_array().or_else(|| found["results"].as_array()).cloned().unwrap_or_default();
    // Entries that somebody made by hand have a title as their id.
    let known = |m: &Value| m["contentId"].as_str().and_then(|id| id.strip_prefix(letter)).is_some_and(|n| n.parse::<u64>().is_ok());
    Ok(list.into_iter().find(|m| known(m) && titles(m).iter().any(|t| plain(t) == plain(&video.title))))
}

fn titles(media: &Value) -> Vec<String> {
    let names = ["contentTitleNative", "contentTitleEnglish", "contentTitleRomaji"];
    names.iter().filter_map(|name| media["title"][name].as_str()).filter(|t| !t.is_empty()).map(String::from).collect()
}

fn plain(title: &str) -> String {
    title.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The body of a log. It stays the same when it has to be sent again.
pub async fn log(app: &App, job: &Job, found: &Match, private: bool) -> Result<Value, Fail> {
    let video = &job.video;
    let mut body = json!({
        "type": if video.film { "movie" } else { "tv show" },
        "description": video.title,
        "time": job.minutes, "date": iso(job.at), "episodes": u8::from(job.whole), "chars": 0, "pages": 0,
        "private": private, "unknownDate": false,
    });
    let media = match found {
        Match::Anime { id, .. } => {
            body["type"] = "anime".into();
            anime(app, *id).await?.map(|m| {
                json!({
                    "contentId": id.to_string(), "contentTitleNative": m["title"]["native"], "contentTitleRomaji": m["title"]["romaji"], "contentTitleEnglish": m["title"]["english"],
                    "contentImage": m["coverImage"]["large"], "coverImage": m["coverImage"]["large"], "type": "anime", "episodes": m["episodes"], "episodeDuration": m["duration"],
                })
            })
        }
        Match::Lost => {
            body["type"] = "anime".into();
            None
        }
        Match::NotAnime => in_catalogue(app, video).await?.map(|m| {
            json!({
                "contentId": m["contentId"], "contentTitleNative": m["title"]["contentTitleNative"], "contentTitleRomaji": m["title"]["contentTitleRomaji"],
                "contentTitleEnglish": m["title"]["contentTitleEnglish"], "contentImage": m["contentImage"], "coverImage": m["coverImage"], "type": body["type"],
                "episodes": m["episodes"], "episodeDuration": m["episodeDuration"], "runtime": m["runtime"],
            })
        }),
    };
    if let Some(mut media) = media {
        if let Some(fields) = media.as_object_mut() {
            fields.retain(|_, value| !value.is_null() && value != "");
        }
        let first = ["contentTitleNative", "contentTitleRomaji", "contentTitleEnglish"].iter().find_map(|t| media[t].as_str()).unwrap_or(&video.title).to_string();
        body["description"] = first.clone().into();
        media["contentTitleNative"] = first.into();
        body["mediaId"] = media["contentId"].clone();
        body["mediaData"] = media;
    }
    // A server refuses a log without a name.
    if body["description"].as_str().is_none_or(|d| d.trim().is_empty()) {
        body["description"] = "Unknown title".into();
    }
    Ok(body)
}

/// The same name for a log gives the same log back, however often it is sent.
pub async fn send_log(app: &App, key: &str, name: &str, body: &Value) -> Result<(), Fail> {
    let request = app.http.post(format!("{}/logs", place("nihongotracker"))).header("X-API-Key", key).header("Idempotency-Key", name);
    let answer = request.timeout(PATIENCE).json(body).send().await?;
    match answer.status().as_u16() {
        200..=299 => Ok(()),
        401 | 403 => Err(Fail::Key),
        status if passes(status) => Err(Fail::Later(format!("NihongoTracker answers with {status}"))),
        status => {
            let said: Value = answer.json().await.unwrap_or_default();
            Err(Fail::Never(said["message"].as_str().map_or_else(|| format!("NihongoTracker answers with {status}"), String::from)))
        }
    }
}

// ---- AniList ----

/// What changes in somebody's list with an episode, if anything does. It never takes something back.
pub fn change(entry: &Value, episode: i64, total: Option<i64>, today: &Value) -> Option<Value> {
    let (status, progress) = (entry["status"].as_str(), entry["progress"].as_i64().unwrap_or(0));
    // Who has seen all of it and does not say that it is once more has nothing to change.
    if status == Some("COMPLETED") || progress >= episode {
        return None;
    }
    let last = total.is_some_and(|t| episode >= t);
    let again = status == Some("REPEATING");
    let mut change = json!({"progress": total.map_or(episode, |t| episode.min(t)), "status": if last { "COMPLETED" } else if again { "REPEATING" } else { "CURRENT" }});
    if last && again {
        change["repeat"] = json!(entry["repeat"].as_i64().unwrap_or(0) + 1);
    }
    if !again && progress == 0 {
        change["startedAt"] = today.clone();
    }
    if last && !again {
        change["completedAt"] = today.clone();
    }
    Some(change)
}

/// Writes an episode into the list. Answers with the title there, and whether something changed.
pub async fn mark(app: &App, token: &str, id: i64, episode: i64, today: &Value) -> Result<(String, bool), Fail> {
    let media = anilist(app, Some(token), LIST, json!({"id": id})).await?["Media"].take();
    if media.is_null() {
        return Err(Fail::Never("AniList does not have this entry any more".into()));
    }
    let title = ["english", "romaji", "native"].iter().find_map(|t| media["title"][t].as_str()).unwrap_or_default().to_string();
    // The number of episodes is no end while more of them come.
    let total = media["episodes"].as_i64().filter(|_| media["status"] == "FINISHED");
    let Some(mut change) = change(&media["mediaListEntry"], episode, total, today) else { return Ok((title, false)) };
    change["mediaId"] = json!(id);
    anilist(app, Some(token), SAVE, change).await?;
    Ok((title, true))
}

// ---- Days ----

/// Year, month and day of a number of days since 1970.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day_of_year - (153 * shifted + 2) / 5 + 1)
}

fn iso(at: i64) -> String {
    let ((year, month, day), time) = (civil(at.div_euclid(86_400)), at.rem_euclid(86_400));
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000Z", time / 3600, time / 60 % 60, time % 60)
}

/// The day where the user is, as AniList has it.
pub fn day(at: i64, offset: i64) -> Value {
    let (year, month, day) = civil((at + offset).div_euclid(86_400));
    json!({"year": year, "month": month, "day": day})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_on_the_web_is_for_the_same_app_at_anilist() {
        let page = include_str!("../../docs/anilist/index.html");
        assert!(page.contains(&format!("const CLIENT = \"{}\";", include_str!("../../assets/anilist-client.txt").trim())));
    }

    #[test]
    fn days_and_times() {
        assert_eq!(iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(1_709_210_096), "2024-02-29T12:34:56.000Z");
        // Half past one in the night in London is still the day before in Lima.
        assert_eq!(day(1_766_626_200, -5 * 3600), json!({"year": 2025, "month": 12, "day": 24}));
        assert_eq!(day(1_766_626_200, 0), json!({"year": 2025, "month": 12, "day": 25}));
    }

    #[test]
    fn a_list_only_goes_on() {
        let today = json!("today");
        let ask = |entry: Value, episode, total| change(&entry, episode, total, &today);
        assert_eq!(ask(Value::Null, 1, Some(12)), Some(json!({"status": "CURRENT", "progress": 1, "startedAt": "today"})));
        assert_eq!(ask(json!({"status": "PLANNING", "progress": 0}), 3, None), Some(json!({"status": "CURRENT", "progress": 3, "startedAt": "today"})));
        assert_eq!(ask(json!({"status": "PAUSED", "progress": 3}), 4, Some(12)), Some(json!({"status": "CURRENT", "progress": 4})));
        assert_eq!(ask(json!({"status": "CURRENT", "progress": 11}), 12, Some(12)), Some(json!({"status": "COMPLETED", "progress": 12, "completedAt": "today"})));
        assert_eq!(ask(json!({"status": "REPEATING", "progress": 11, "repeat": 1}), 12, Some(12)), Some(json!({"status": "COMPLETED", "progress": 12, "repeat": 2})));
        // A film that was not in the list.
        assert_eq!(ask(Value::Null, 1, Some(1)), Some(json!({"status": "COMPLETED", "progress": 1, "startedAt": "today", "completedAt": "today"})));
        assert_eq!(ask(json!({"status": "CURRENT", "progress": 5}), 4, Some(12)), None);
        assert_eq!(ask(json!({"status": "COMPLETED", "progress": 12}), 3, Some(12)), None);
    }

    #[test]
    fn titles_are_compared_without_signs() {
        assert_eq!(plain("Midnight Diner: Tokyo Stories"), plain("midnight diner – Tokyo stories"));
        assert_ne!(plain("Midnight Diner"), plain("Midnight Diner 2"));
    }
}
