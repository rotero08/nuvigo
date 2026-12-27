//! Logs what was watched in NihongoTracker and in the user's list on AniList.
//!
//! Nuvio says what plays and where the credits start (`report`), and mpv how far it is. When the outro starts, the
//! episode counts as watched, and a log for each service goes into a queue on the disk. It stays there until the
//! service has it, so nothing is lost without a connection, and nothing is there twice.

mod matching;
pub mod services;

use crate::app::App;
use crate::config::{Config, LogAt, LoggedTime};
use crate::dict::language::Language;
use anyhow::{Context, Result, bail};
use matching::Match;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use services::Fail;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const STEP: Duration = Duration::from_secs(2);
/// Nuvio starts a video and then jumps to where it was left, so the first seconds say nothing about where somebody begins.
const SETTLED: f64 = 20.0;
const DAY: i64 = 86_400;
/// Shorter ones are what a service shows while it still fetches the file, also for Nuvio.
const SHORTEST: f64 = 121.0;

fn too_short(length: f64) -> bool {
    // The video of the checks is short as well.
    length < SHORTEST && services::own_place().is_none()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Video {
    /// Nuvio's names for the video and for its series.
    pub id: String,
    pub show: String,
    pub title: String,
    pub film: bool,
    pub season: Option<i64>,
    pub episode: Option<i64>,
}

impl Video {
    fn name(&self) -> String {
        match self.episode.filter(|_| !self.film) {
            Some(episode) => format!("{}, episode {episode}", self.title),
            None => self.title.clone(),
        }
    }
}

/// How much of a video was watched, over all the times it was opened, until it is watched anew.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Viewing {
    /// Seconds that somebody sat there, without pauses.
    watched: f64,
    /// Seconds of the video that went by.
    seen: f64,
    /// Of the watched ones, those that are in a log already.
    logged: f64,
    /// The episode is counted.
    nihongotracker: bool,
    anilist: bool,
    at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Service {
    NihongoTracker,
    AniList,
}

impl Service {
    const ALL: [Self; 2] = [Self::NihongoTracker, Self::AniList];

    fn name(self) -> &'static str {
        match self {
            Self::NihongoTracker => "NihongoTracker",
            Self::AniList => "AniList",
        }
    }

    /// The key or token, if this service is in use.
    fn key(self, config: &Config) -> Option<String> {
        let c = &config.tracking;
        let (on, key) = match self {
            // It is only for Japanese.
            Self::NihongoTracker => (c.nihongotracker.enabled && config.search.language == Language::Japanese, &c.nihongotracker.key),
            Self::AniList => (true, &c.anilist.token),
        };
        Some(key.trim().to_string()).filter(|key| on && !key.is_empty())
    }
}

/// A log that is on its way.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    /// Random, so that the service knows it when it comes twice.
    id: String,
    service: Service,
    video: Video,
    minutes: u32,
    /// The whole episode, and not only a part of it.
    whole: bool,
    at: i64,
    offset: i64,
    /// What is sent, once it is known.
    #[serde(default)]
    body: Option<Value>,
    #[serde(default)]
    tries: u32,
    #[serde(default)]
    next: i64,
    /// Somebody pressed a button for it and wants to know what came of it.
    #[serde(default)]
    asked: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    viewings: BTreeMap<String, Viewing>,
    queue: Vec<Job>,
}

/// What is on the screen.
#[derive(Clone, Debug, Default)]
struct Now {
    video: Video,
    /// Where the credits start, as a part of the length.
    end: Option<f64>,
    offset: i64,
    player: u32,
    position: f64,
    length: f64,
    /// Where it was opened, how long that is ago in seconds of watching, and how far it has come since then.
    opened: f64,
    since: f64,
    moved: f64,
    settled: bool,
}

#[derive(Default)]
struct Inner {
    kept: Kept,
    read: bool,
    changed: bool,
    now: Option<Now>,
    /// Another file plays, and Nuvio has not said yet what it is.
    unsure: bool,
    /// Watched meanwhile.
    pending: (f64, f64),
    keys: [Option<String>; 2],
    /// Whose keys they are, or why they do not work.
    accounts: [Option<(String, Result<String, String>)>; 2],
    asking: bool,
    told: Vec<Service>,
}

#[derive(Default)]
pub struct Tracking {
    inner: Mutex<Inner>,
    pub entries: Mutex<HashMap<i64, Value>>,
    matches: Mutex<HashMap<String, Match>>,
    sending: tokio::sync::Mutex<()>,
    news: tokio::sync::Notify,
}

/// For the settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Accounts {
    pub nihongotracker: Option<Result<String, String>>,
    pub anilist: Option<Result<String, String>>,
    pub waiting: usize,
}

fn now() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The place in the video where it counts as watched, as a part of its length.
fn mark(config: &Config, end: Option<f64>) -> f64 {
    let c = &config.tracking;
    // What stands in the first half is no end, whoever wrote that.
    end.filter(|e| c.at == LogAt::Outro && (0.5..1.0).contains(e)).unwrap_or(c.percent)
}

/// Whether so much of the video was seen that it did not only jump to its end.
fn enough(opened: f64, seen: f64, mark: f64) -> bool {
    opened + seen >= mark / 2.0
}

fn minutes(seconds: f64) -> u32 {
    (seconds / 60.0).round().max(1.0) as u32
}

impl Inner {
    fn read(&mut self, app: &App) {
        if !std::mem::replace(&mut self.read, true) {
            let file = file(app);
            if let Ok(text) = std::fs::read_to_string(&file) {
                match serde_json::from_str(&text) {
                    Ok(kept) => self.kept = kept,
                    Err(e) => {
                        crate::log!("tracking.json: {e}");
                        let _ = std::fs::rename(&file, file.with_extension("broken.json"));
                    }
                }
            }
            let today = now();
            self.kept.viewings.retain(|_, v| today - v.at < 90 * DAY);
            self.kept.queue.retain(|j| today - j.at < 90 * DAY);
        }
    }

    fn save(&mut self, app: &App) {
        if std::mem::take(&mut self.changed) {
            let text = serde_json::to_vec(&self.kept).unwrap_or_default();
            if let Err(e) = crate::config::write_atomic(&file(app), &text) {
                crate::log!("tracking.json: {e:#}");
            }
        }
    }

    /// The video on the screen and what was watched of it.
    fn viewing(&mut self) -> Option<(&mut Now, &mut Viewing)> {
        let now = self.now.as_mut()?;
        let viewing = self.kept.viewings.entry(now.video.id.clone()).or_default();
        Some((now, viewing))
    }

    fn queue(&mut self, service: Service, minutes: u32, whole: bool, asked: bool) {
        let Some(on) = &self.now else { return };
        let mut id = [0u8; 12];
        let _ = getrandom::fill(&mut id);
        let job = Job {
            id: format!("nuvigo:{}", hex::encode(id)),
            service,
            video: on.video.clone(),
            minutes,
            whole,
            at: now(),
            offset: on.offset,
            body: None,
            tries: 0,
            next: 0,
            asked,
        };
        self.kept.queue.push(job);
        self.changed = true;
    }
}

fn file(app: &App) -> PathBuf {
    app.paths.data.join("tracking.json")
}

/// What Nuvio says about the video, through the agent.
pub fn report(app: &App, r: &Value) {
    let text = |name: &str| r[name].as_str().unwrap_or_default().trim().to_string();
    let mut video = Video { id: text("videoId"), show: text("parentMetaId"), title: text("title"), film: false, season: r["seasonNumber"].as_i64(), episode: r["episodeNumber"].as_i64() };
    video.film = r["contentType"] == "movie" || video.episode.is_none();
    if video.id.is_empty() {
        video.id = format!("{}:{}:{}", video.show, video.season.unwrap_or(0), video.episode.unwrap_or(0));
    }
    let end = r["end"].as_f64().map(|percent| percent / 100.0);
    let mut inner = app.tracking.inner.lock().unwrap();
    inner.read(app);
    let offset = r["offset"].as_i64().unwrap_or(0);
    match &mut inner.now {
        Some(now) if now.video.id == video.id => {
            now.end = end.or(now.end);
            (now.video, now.offset) = (video, offset);
        }
        other => {
            crate::log!("tracking: another video plays{}", if end.is_some() { ", and its outro is known" } else { "" });
            *other = Some(Now { video, end, offset, opened: -1.0, ..Now::default() });
        }
    }
    inner.unsure = false;
    let (watched, seen) = std::mem::take(&mut inner.pending);
    if let Some((now, viewing)) = inner.viewing() {
        viewing.watched += watched;
        viewing.seen += seen;
        now.since += watched;
        now.moved += seen;
    }
}

struct Look {
    player: u32,
    path: String,
    position: f64,
    speed: f64,
    at: Instant,
}

/// Follows the video until the end of the program.
pub async fn follow(app: Arc<App>) {
    let mut last: Option<Look> = None;
    let mut saved = Instant::now();
    loop {
        let _ = tokio::time::timeout(STEP, app.tracking.news.notified()).await;
        let config = app.config();
        let keys = Service::ALL.map(|s| s.key(&config));
        {
            let mut inner = app.tracking.inner.lock().unwrap();
            inner.read(&app);
            if inner.keys != keys {
                // With another key it may work now.
                inner.told.clear();
                inner.kept.queue.iter_mut().for_each(|j| j.next = 0);
                inner.keys = keys.clone();
            }
        }
        if keys.iter().any(Option::is_some) {
            look(&app, &config, &mut last).await;
            let due = {
                let mut inner = app.tracking.inner.lock().unwrap();
                if saved.elapsed() > Duration::from_secs(30) {
                    inner.save(&app);
                    saved = Instant::now();
                }
                let at = now();
                inner.kept.queue.iter().any(|j| j.next <= at && keys[j.service as usize].is_some())
            };
            if due && app.tracking.sending.try_lock().is_ok() {
                let app = app.clone();
                tokio::spawn(async move { send(&app).await });
            }
        }
    }
}

async fn look(app: &Arc<App>, config: &Config, last: &mut Option<Look>) {
    let Some(player) = app.player() else {
        *last = None;
        let mut inner = app.tracking.inner.lock().unwrap();
        if inner.now.take().is_some() {
            inner.save(app);
        }
        return;
    };
    let mpv = &player.mpv;
    let (Some(position), Some(length), Some(path)) = (mpv.get_f64("time-pos").await, mpv.get_f64("duration").await, mpv.get_string("path").await) else { return };
    let speed = mpv.get_f64("speed").await.unwrap_or(1.0).max(0.01);
    let sound = mpv.get_string("current-tracks/audio/lang").await.unwrap_or_default();
    let before = last.replace(Look { player: player.id, path: path.clone(), position, speed, at: Instant::now() });
    if length <= 0.0 {
        return;
    }
    let mut inner = app.tracking.inner.lock().unwrap();
    let mut went = (0.0, 0.0);
    match &before {
        Some(before) if before.player == player.id && before.path == path => {
            let (moved, time) = (position - before.position, before.at.elapsed().as_secs_f64());
            // More than that is a jump. A pause does not move, and what was watched right before one counts.
            let fastest = speed.max(before.speed);
            if moved > 0.0 && moved <= time * fastest + 1.5 {
                went = ((moved / fastest).min(time), moved);
            }
        }
        // Another file. It is another episode only if Nuvio says so.
        _ => inner.unsure = inner.now.as_ref().is_some_and(|n| n.length > 0.0 && n.player == player.id),
    }
    if inner.unsure {
        inner.pending.0 += went.0;
        inner.pending.1 += went.1;
        return;
    }
    let Some((on, viewing)) = inner.viewing() else { return };
    if on.player != player.id {
        (on.player, on.since, on.moved, on.settled) = (player.id, 0.0, 0.0, false);
    }
    (on.position, on.length) = (position, length);
    on.since += went.0;
    on.moved += went.1;
    viewing.watched += went.0;
    viewing.seen += went.1;
    viewing.at = now();
    if !on.settled {
        // Where it goes on, after the jump to the place where it was left.
        on.opened = (position - on.moved).max(0.0);
        if on.moved < SETTLED.min(length / 10.0) {
            return;
        }
        on.settled = true;
        if (viewing.nihongotracker || viewing.anilist) && position < length / 2.0 {
            // It is watched once more.
            *viewing = Viewing { watched: on.since, seen: on.moved, at: now(), ..Viewing::default() };
        }
    }
    let place = mark(config, on.end) * length;
    let due = !too_short(length) && position >= place && enough(on.opened, viewing.seen, place);
    let (open, counted) = (viewing.watched - viewing.logged, [viewing.nihongotracker, viewing.anilist]);
    inner.changed = inner.changed || went.0 > 0.0;
    if !due {
        return;
    }
    let c = &config.tracking.nihongotracker;
    // Many files do not say which language it is.
    let japanese = sound.is_empty() || sound == "und" || ["ja", "jpn", "ja-JP", "jp"].contains(&sound.as_str());
    if !counted[0] && inner.keys[0].is_some() && (japanese || !c.japanese_sound) {
        let time = if c.time == LoggedTime::Episode { length - inner.logged() } else { open };
        // Somebody who has logged nearly all of it by hand gets no log of a minute.
        if time >= 30.0 || inner.logged() == 0.0 {
            inner.queue(Service::NihongoTracker, minutes(time), true, false);
        }
        inner.count(Service::NihongoTracker);
    }
    if !counted[1] && inner.keys[1].is_some() {
        inner.queue(Service::AniList, minutes(length), true, false);
        inner.count(Service::AniList);
    }
    inner.save(app);
}

impl Inner {
    fn logged(&mut self) -> f64 {
        self.viewing().map_or(0.0, |(_, v)| v.logged)
    }

    fn count(&mut self, service: Service) {
        if let Some((_, viewing)) = self.viewing() {
            match service {
                Service::NihongoTracker => (viewing.nihongotracker, viewing.logged) = (true, viewing.watched),
                Service::AniList => viewing.anilist = true,
            }
        }
        self.changed = true;
    }
}

// ---- The button ----

/// What the menu of the button shows.
pub fn describe(app: &App) -> Value {
    let mut inner = app.tracking.inner.lock().unwrap();
    let keys = inner.keys.clone();
    let mut about = json!({"nihongotracker": keys[0].is_some(), "anilist": keys[1].is_some()});
    if let Some((now, viewing)) = inner.viewing().filter(|(now, _)| now.length > 0.0) {
        about["name"] = now.video.name().into();
        about["film"] = now.video.film.into();
        about["watched"] = json!(((viewing.watched - viewing.logged).max(0.0) / 60.0).round());
        about["length"] = json!(minutes((now.length - viewing.logged).max(0.0)));
        about["counted"] = json!((viewing.nihongotracker || keys[0].is_none()) && (viewing.anilist || keys[1].is_none()));
    }
    about
}

/// Logs the video on the screen now, all of it or as much as was watched.
pub fn by_hand(app: &App, whole: bool) -> Result<()> {
    let mut inner = app.tracking.inner.lock().unwrap();
    if inner.keys.iter().all(Option::is_none) {
        bail!("Neither NihongoTracker nor AniList is connected. That is done in the settings under “Tracking”");
    }
    let (now, viewing) = inner.viewing().filter(|(now, _)| now.length > 0.0).context("Nuvio has not said yet what this video is. Try it again in a minute")?;
    let (open, rest, counted) = ((viewing.watched - viewing.logged).max(0.0), now.length - viewing.logged, [viewing.nihongotracker, viewing.anilist]);
    let connected = inner.keys.clone().map(|k| k.is_some());
    if whole {
        if (0..2).all(|i| counted[i] || !connected[i]) {
            bail!("This is logged already");
        }
        if connected[0] && !counted[0] {
            inner.queue(Service::NihongoTracker, minutes(rest), true, true);
            inner.count(Service::NihongoTracker);
        }
        if connected[1] && !counted[1] {
            inner.queue(Service::AniList, minutes(rest), true, true);
            inner.count(Service::AniList);
        }
    } else {
        if !connected[0] {
            bail!("AniList only knows whole episodes");
        }
        if open < 30.0 {
            bail!("There is less than a minute to log");
        }
        inner.queue(Service::NihongoTracker, minutes(open), false, true);
        if let Some((_, viewing)) = inner.viewing() {
            viewing.logged = viewing.watched;
        }
    }
    inner.save(app);
    drop(inner);
    app.tracking.news.notify_one();
    Ok(())
}

// ---- The queue ----

/// Sends everything that is due, one after another.
async fn send(app: &Arc<App>) {
    let _one = app.tracking.sending.lock().await;
    loop {
        let config = app.config();
        let next = {
            let inner = app.tracking.inner.lock().unwrap();
            let at = now();
            inner.kept.queue.iter().find(|j| j.next <= at && inner.keys[j.service as usize].is_some()).cloned()
        };
        let Some(mut job) = next else { break };
        let Some(key) = job.service.key(&config) else { break };
        let result = deliver(app, &config, &key, &mut job).await;
        let service = job.service.name();
        let mut message = None;
        let mut inner = app.tracking.inner.lock().unwrap();
        let place = inner.kept.queue.iter().position(|j| j.id == job.id);
        match result {
            Ok(said) => {
                crate::log!("tracking: {service} has it");
                if job.service == Service::NihongoTracker {
                    crate::advice::logged(app);
                }
                place.map(|i| inner.kept.queue.remove(i));
                message = said.or_else(|| job.asked.then(|| format!("{service} had this already"))).map(|text| ("info", text));
            }
            Err(Fail::Never(why)) => {
                place.map(|i| inner.kept.queue.remove(i));
                message = Some(("error", format!("{service} did not take the log of {}: {why}", job.video.name())));
            }
            Err(fail) => {
                job.tries += 1;
                let (wait, text) = match fail {
                    // It waits for another key.
                    Fail::Key => (DAY, format!("{service} does not accept the key any more. The logs wait until there is a new one in the settings under “Tracking”")),
                    Fail::Later(why) => {
                        crate::log!("tracking: {service}: {why}");
                        ([60, 300, 900, 3600][(job.tries as usize - 1).min(3)], format!("{service} cannot be reached. The log is kept and sent later"))
                    }
                    Fail::Never(_) => unreachable!("handled above"),
                };
                job.next = now() + wait;
                if !inner.told.contains(&job.service) {
                    inner.told.push(job.service);
                    message = Some(("warning", text));
                }
                if let Some(i) = place {
                    inner.kept.queue[i] = job;
                }
            }
        }
        inner.changed = true;
        inner.save(app);
        drop(inner);
        if let Some((level, text)) = message {
            app.tell(level, text);
        }
        app.settings_changed();
    }
}

/// Answers with what the user is told, or nothing if nothing had to be done.
async fn deliver(app: &App, config: &Config, key: &str, job: &mut Job) -> Result<Option<String>, Fail> {
    let known = app.tracking.matches.lock().unwrap().get(&job.video.id).cloned();
    let found = match known {
        Some(found) => found,
        None if job.body.is_some() => Match::Lost,
        None => {
            let found = matching::find(app, &job.video).await?;
            crate::log!("tracking: {found:?}");
            app.tracking.matches.lock().unwrap().insert(job.video.id.clone(), found.clone());
            found
        }
    };
    match job.service {
        Service::NihongoTracker => {
            let body = match &job.body {
                Some(body) => body.clone(),
                None => services::log(app, job, &found, config.tracking.nihongotracker.private).await?,
            };
            // Kept first: when no answer comes, the same log has to go out again.
            job.body = Some(body.clone());
            {
                let mut inner = app.tracking.inner.lock().unwrap();
                if let Some(kept) = inner.kept.queue.iter_mut().find(|j| j.id == job.id) {
                    kept.body = Some(body.clone());
                }
                inner.changed = true;
                inner.save(app);
            }
            services::send_log(app, key, &job.id, &body).await?;
            Ok(Some(format!("NihongoTracker: {} min of {}", job.minutes, job.video.name())))
        }
        Service::AniList => match found {
            Match::Anime { id, episode, sure: true } => {
                let (title, changed) = services::mark(app, key, id, episode, &services::day(job.at, job.offset)).await?;
                Ok(changed.then(|| if job.video.film { format!("AniList: {title}") } else { format!("AniList: {title}, episode {episode}") }))
            }
            Match::NotAnime if !job.asked => Ok(None),
            Match::NotAnime => Err(Fail::Never("only anime is there".into())),
            _ => Err(Fail::Never("its entry there was not found, so nothing was changed".into())),
        },
    }
}

/// Before the program ends: what is left goes out if it is quick, and otherwise the next time.
pub async fn finish(app: &Arc<App>) {
    let due = {
        let mut inner = app.tracking.inner.lock().unwrap();
        inner.save(app);
        let at = now();
        inner.kept.queue.iter().any(|j| j.next <= at && inner.keys[j.service as usize].is_some())
    };
    if due {
        let _ = tokio::time::timeout(Duration::from_secs(10), send(app)).await;
    }
}

// ---- For the settings ----

impl App {
    pub fn trackers(&self) -> Accounts {
        let inner = self.tracking.inner.lock().unwrap();
        let config = self.config();
        let account = |service: Service| {
            let key = service.key(&config)?;
            inner.accounts[service as usize].as_ref().filter(|(of, _)| *of == key).map(|(_, said)| said.clone())
        };
        Accounts { nihongotracker: account(Service::NihongoTracker), anilist: account(Service::AniList), waiting: inner.kept.queue.len() }
    }

    /// Asks whose keys these are, if that is not known.
    pub fn ask_trackers(self: &Arc<Self>) {
        let config = self.config();
        let open: Vec<(Service, String)> = {
            let mut inner = self.tracking.inner.lock().unwrap();
            inner.read(self);
            let open = Service::ALL.into_iter().filter_map(|s| Some((s, s.key(&config)?))).filter(|(s, key)| inner.accounts[*s as usize].as_ref().is_none_or(|(of, _)| of != key));
            let open: Vec<_> = open.collect();
            if open.is_empty() || std::mem::replace(&mut inner.asking, true) {
                return;
            }
            open
        };
        let app = self.clone();
        tokio::spawn(async move {
            for (service, key) in open {
                let said = match service {
                    Service::NihongoTracker => services::nihongotracker_name(&app, &key).await,
                    Service::AniList => services::anilist_name(&app, &key).await,
                };
                let said = said.map_err(|fail| match fail {
                    Fail::Key => format!("{} does not accept it", service.name()),
                    Fail::Later(why) | Fail::Never(why) => why,
                });
                app.tracking.inner.lock().unwrap().accounts[service as usize] = Some((key, said));
            }
            app.tracking.inner.lock().unwrap().asking = false;
            app.settings_changed();
        });
    }

    /// Everything that waits is tried again, and so are the keys.
    pub fn send_logs_again(self: &Arc<Self>) {
        {
            let mut inner = self.tracking.inner.lock().unwrap();
            inner.kept.queue.iter_mut().for_each(|j| j.next = 0);
            inner.told.clear();
            inner.accounts = [None, None];
        }
        self.tracking.news.notify_one();
        self.ask_trackers();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse;

    #[test]
    fn where_a_video_counts_as_watched() {
        let config = |text: &str| parse(text).unwrap().config;
        let usual = config("");
        assert_eq!(mark(&usual, None), 0.9);
        assert_eq!(mark(&usual, Some(0.93)), 0.93);
        assert_eq!(mark(&usual, Some(0.05)), 0.9);
        assert_eq!(mark(&config("[tracking]\nat = \"percent\"\npercent = 0.8"), Some(0.93)), 0.8);
    }

    #[test]
    fn a_jump_to_the_end_is_not_watching() {
        assert!(!enough(0.0, 60.0, 1300.0));
        assert!(enough(0.0, 1290.0, 1300.0));
        // The first part was watched elsewhere.
        assert!(enough(900.0, 400.0, 1300.0));
    }

    #[test]
    fn keys_count_only_where_they_are_used() {
        let config = |text: &str| parse(text).unwrap().config;
        let both = "[tracking.nihongotracker]\nkey = \" a \"\n[tracking.anilist]\ntoken = \"b\"\n";
        assert_eq!(Service::ALL.map(|s| s.key(&config(both))), [Some("a".into()), Some("b".into())]);
        assert_eq!(Service::ALL.map(|s| s.key(&config(&format!("{both}[search]\nlanguage = \"de\"")))), [None, Some("b".into())]);
        assert_eq!(Service::ALL.map(|s| s.key(&config(""))), [None, None]);
    }
}
