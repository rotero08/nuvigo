//! One playing video: follows mpv, picks the second subtitle and tells the page what to draw. Words are looked up in
//! whichever of the two subtitles is in the language that is learned.

use crate::app::{App, Second, expand};
use crate::config::{Config, Subtitle};
use crate::dict::language::Language;
use crate::mpv::Client;
use crate::subtitles::{self, Lines};
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Slot {
    #[default]
    Primary,
    Secondary,
}

impl Slot {
    pub fn name(self) -> &'static str {
        match self {
            Slot::Primary => "primary",
            Slot::Secondary => "secondary",
        }
    }

    /// mpv's names for the second subtitle start with this.
    fn prefix(self) -> &'static str {
        match self {
            Slot::Primary => "",
            Slot::Secondary => "secondary-",
        }
    }

    pub fn other(self) -> Slot {
        match self {
            Slot::Primary => Slot::Secondary,
            Slot::Secondary => Slot::Primary,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Line {
    pub text: String,
    /// In seconds of the video, with the subtitle delay applied.
    pub time: Option<(f64, f64)>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Track {
    pub id: i64,
    pub title: String,
    pub language: String,
    pub codec: String,
    /// Made of pictures, so there is no text to look up.
    pub image: bool,
    pub forced: bool,
    pub file: Option<String>,
}

#[derive(Default)]
struct State {
    lines: [Line; 2],
    tracks: Vec<Track>,
    selected: [Option<i64>; 2],
    delays: [f64; 2],
    paused: bool,
    /// Nuvio's own switch for subtitles, its V key.
    wanted: bool,
    /// The lines that each subtitle has had so far, by its track and when they start. Most versions of mpv cannot list them.
    seen: BTreeMap<(i64, i64), (f64, f64, String)>,
    /// All lines of the subtitle files that were read for the same reason.
    read: HashMap<String, Lines>,
    /// The second subtitle was set for this video, so it is left alone.
    settled: bool,
    tried_addons: Vec<String>,
    stopped_at: Option<f64>,
    /// Where the video was at its last picture, unless it jumped since then.
    position: Option<f64>,
    /// The end of the line before this one, for both.
    ended: [Option<f64>; 2],
    /// The next jump is the one back into a line.
    steps_back: bool,
    context: [Lines; 2],
}

impl State {
    fn track(&self, slot: Slot) -> Option<&Track> {
        self.tracks.iter().find(|t| Some(t.id) == self.selected[slot as usize])
    }

    /// The lines so far of the subtitle that is there now.
    fn seen(&self, slot: Slot) -> Lines {
        let (track, delay) = (self.selected[slot as usize], self.delays[slot as usize]);
        self.seen.iter().filter(|(key, _)| Some(key.0) == track).map(|(_, (start, end, text))| (start + delay, end + delay, text.clone())).collect()
    }

    /// Whether a subtitle is in this language, or nothing when its file does not say it.
    fn speaks(&self, slot: Slot, language: Language) -> Option<bool> {
        match self.track(slot) {
            Some(t) if t.image => Some(false), // there is no text in it
            Some(t) => is_in(&t.language, language),
            None if self.selected[slot as usize].is_some() => None,
            None => Some(false),
        }
    }

    /// In which of the two words can be looked up. The first one, too, when nobody knows better.
    fn words(&self, learned: Language) -> [bool; 2] {
        let (first, second) = (self.speaks(Slot::Primary, learned), self.speaks(Slot::Secondary, learned));
        let second = second == Some(true) || (second.is_none() && first == Some(false));
        [first != Some(false) || !second, second]
    }

    /// What the second one is chosen from by itself.
    fn second_languages(&self, config: &Config) -> Vec<String> {
        config.second_languages(self.track(Slot::Primary).map_or("", |t| &t.language))
    }

    /// The one that is learned from. When both are in that language, it is the first one.
    fn learned(&self, learned: Language) -> Slot {
        if self.words(learned)[1] && self.speaks(Slot::Primary, learned) != Some(true) { Slot::Secondary } else { Slot::Primary }
    }
}

/// The page draws the subtitles, and not Nuvio.
fn draws(config: &Config) -> bool {
    config.learns() && config.subtitle.enabled && config.subtitle.hide_native
}

fn pauses(config: &Config) -> bool {
    config.learns() && config.subtitle.pause_at_end
}

pub struct Player {
    pub id: u32,
    pub mpv: Arc<Client>,
    pub libmpv: String,
    state: Mutex<State>,
    /// Held while both subtitles change places.
    exchange: tokio::sync::Mutex<()>,
    room: Room,
}

/// How much of the window the video leaves free on its left and right. The list and the settings take each other's
/// place, which gives two wishes at once, and the last one has to win.
#[derive(Default)]
struct Room {
    wanted: Mutex<(f64, f64)>,
    /// Held while the player is told.
    telling: tokio::sync::Mutex<()>,
}

const OBSERVED: [&str; 13] = [
    "pause",
    "path",
    "track-list",
    "sid",
    "secondary-sid",
    "sub-delay",
    "secondary-sub-delay",
    "sub-text",
    "secondary-sub-text",
    "sub-visibility",
    "secondary-sub-visibility",
    "sub-end",
    "time-pos",
];

impl Player {
    /// Connects to a new player and follows it until it closes.
    pub async fn follow(app: Arc<App>, id: u32, ipc: String, libmpv: String) -> Result<()> {
        let (mpv, mut events) = Client::connect(&ipc, Duration::from_secs(30)).await?;
        crate::log!("player {id}: connected");
        app.connection_works(&app.player_worked);
        let state = Mutex::new(State { wanted: true, ..State::default() });
        let player = Arc::new(Self { id, mpv, libmpv, state, exchange: Default::default(), room: Room::default() });
        *app.player.write().unwrap() = Some(player.clone());
        player.apply_mpv_settings(&app.config()).await;
        for (i, property) in OBSERVED.iter().enumerate() {
            // The position changes with every frame, so it is only followed when it is needed.
            if *property != "time-pos" || pauses(&app.config()) {
                let _ = player.mpv.command(json!(["observe_property", i + 1, property])).await;
            }
        }
        let _ = player.mpv.command(json!(["request_log_messages", "error"])).await;
        player.announce(&app);
        while let Some(event) = events.recv().await {
            match event["event"].as_str() {
                Some("property-change") => {
                    let name = event["name"].as_str().unwrap_or_default();
                    player.changed(&app, name, event.get("data").unwrap_or(&Value::Null)).await;
                }
                Some("seek") => {
                    let ours = {
                        let mut state = player.state.lock().unwrap();
                        state.position = None;
                        let ours = std::mem::take(&mut state.steps_back);
                        if !ours {
                            state.stopped_at = None;
                        }
                        ours
                    };
                    if !ours {
                        app.send(&json!({"type": "seek"}));
                    }
                }
                Some("log-message") => {
                    player.refused(event["text"].as_str().unwrap_or_default()).await;
                }
                // The end of a jump.
                Some("playback-restart") => {
                    for slot in [Slot::Primary, Slot::Secondary] {
                        player.time_line(&app.config(), slot).await;
                    }
                }
                _ => {}
            }
        }
        let mut current = app.player.write().unwrap();
        if current.as_ref().is_some_and(|p| p.id == id) {
            *current = None;
            drop(current);
            app.send(&json!({"type": "closed"}));
        }
        Ok(())
    }

    async fn apply_mpv_settings(&self, config: &Config) {
        let c = &config.mpv;
        // What was watched stays in memory as long as what comes, so that a jump back shows its picture at once.
        for side in ["demuxer-max-bytes", "demuxer-max-back-bytes"] {
            let _ = self.mpv.command(json!(["set", side, "300MiB"])).await;
        }
        if !c.config_file.trim().is_empty() {
            let file = expand(c.config_file.trim());
            if let Err(e) = self.mpv.command(json!(["load-config-file", file])).await {
                crate::log!("{}: {e:#}", file.display());
            }
        }
        for (name, value) in &c.options {
            let value = match value {
                toml::Value::Boolean(b) => json!(if *b { "yes" } else { "no" }),
                toml::Value::String(s) => json!(s),
                other => json!(other.to_string()),
            };
            if let Err(e) = self.mpv.command(json!(["set", name, value])).await {
                crate::log!("mpv.options.{name}: {e:#}");
            }
        }
        for script in &c.scripts {
            if let Err(e) = self.mpv.command(json!(["load-script", expand(script)])).await {
                crate::log!("{script}: {e:#}");
            }
        }
    }

    /// Notes how much room there has to be. Comes in the order of the requests, before `make_room`.
    pub fn want_room(&self, left: f64, right: f64) {
        *self.room.wanted.lock().unwrap() = (left, right);
    }

    /// Tells the player the newest wish, which may be a later one than that of the caller.
    pub async fn make_room(&self) -> Result<()> {
        let _one_at_a_time = self.room.telling.lock().await;
        let (left, right) = *self.room.wanted.lock().unwrap();
        self.mpv.set("video-margin-ratio-left", left).await?;
        self.mpv.set("video-margin-ratio-right", right).await
    }

    /// Everything a page needs to start.
    pub fn announce(&self, app: &App) {
        for message in self.snapshot(app) {
            app.send(&message);
        }
    }

    pub fn snapshot(&self, app: &App) -> Vec<Value> {
        let state = self.state.lock().unwrap();
        vec![
            json!({"type": "pause", "paused": state.paused}),
            json!({"type": "visible", "visible": state.wanted}),
            tracks_message(app, &state),
            json!({"type": "line", "slot": "primary", "text": state.lines[0].text}),
            json!({"type": "line", "slot": "secondary", "text": state.lines[1].text}),
        ]
    }

    async fn changed(self: &Arc<Self>, app: &Arc<App>, name: &str, data: &Value) {
        let config = app.config();
        match name {
            "pause" => {
                let paused = data.as_bool().unwrap_or(false);
                self.state.lock().unwrap().paused = paused;
                app.send(&json!({"type": "pause", "paused": paused}));
            }
            "path" => {
                let mut state = self.state.lock().unwrap();
                let (wanted, paused) = (state.wanted, state.paused);
                let (tracks, selected) = (std::mem::take(&mut state.tracks), state.selected);
                *state = State { wanted, paused, tracks, selected, ..State::default() };
            }
            "sub-delay" => self.state.lock().unwrap().delays[0] = data.as_f64().unwrap_or(0.0),
            "secondary-sub-delay" => self.state.lock().unwrap().delays[1] = data.as_f64().unwrap_or(0.0),
            "sub-text" => self.line_changed(app, &config, Slot::Primary, data).await,
            "secondary-sub-text" => self.line_changed(app, &config, Slot::Secondary, data).await,
            "sid" | "secondary-sid" => {
                {
                    let mut state = self.state.lock().unwrap();
                    state.selected[(name != "sid") as usize] = data.as_i64();
                    state.context = Default::default();
                }
                self.tracks_changed(app).await;
                let slot = if name == "sid" { Slot::Primary } else { Slot::Secondary };
                if let Some(track) = data.as_i64() {
                    let (player, app) = (self.clone(), app.clone());
                    tokio::spawn(async move { player.ask_line(&app, slot, track).await });
                }
            }
            "track-list" => {
                let mut tracks: Vec<Track> = data.as_array().into_iter().flatten().filter_map(track).collect();
                {
                    // Nuvio adds the subtitles of addons without saying what they are.
                    let addons = app.addons.lock().unwrap();
                    for track in tracks.iter_mut().filter(|t| t.language.is_empty()) {
                        if let Some(addon) = addons.iter().find(|a| Some(&a.url) == track.file.as_ref()) {
                            track.language = addon.language.clone().unwrap_or_default();
                            track.title = addon.name();
                        }
                    }
                }
                {
                    let mut state = self.state.lock().unwrap();
                    if state.tracks == tracks {
                        return;
                    }
                    state.tracks = tracks;
                }
                self.tracks_changed(app).await;
            }
            "sub-visibility" | "secondary-sub-visibility" => self.keep_native_hidden(app).await,
            "time-pos" => self.maybe_stop(&config, data.as_f64()).await,
            _ => {}
        }
    }

    /// Asks for the line of a track that was just chosen. During a pause mpv may read it only after it has told that
    /// the text changed, and then it says nothing until the video goes on. From a slow server that takes a while.
    async fn ask_line(self: &Arc<Self>, app: &Arc<App>, slot: Slot, track: i64) {
        for wait in [300, 1000, 2000, 3000, 5000, 10000] {
            tokio::time::sleep(Duration::from_millis(wait)).await;
            let Some(text) = self.mpv.get(&format!("{}sub-text", slot.prefix())).await else { continue };
            {
                let state = self.state.lock().unwrap();
                if !state.paused || state.selected[slot as usize] != Some(track) {
                    return;
                }
            }
            self.line_changed(app, &app.config(), slot, &text).await;
        }
    }

    async fn line_changed(self: &Arc<Self>, app: &Arc<App>, config: &Arc<Config>, slot: Slot, data: &Value) {
        // Nobody needs the lines when nothing is learned.
        let text = if config.learns() { clean(data.as_str().unwrap_or_default(), &config.subtitle) } else { String::new() };
        {
            let mut state = self.state.lock().unwrap();
            if state.lines[slot as usize].text == text {
                return;
            }
            let before = std::mem::replace(&mut state.lines[slot as usize], Line { text: text.clone(), time: None });
            if let Some((_, end)) = before.time {
                state.ended[slot as usize] = Some(end);
            }
        }
        app.send(&json!({"type": "line", "slot": slot.name(), "text": text}));
        if text.is_empty() {
            return;
        }
        self.time_line(config, slot).await;
        if config.subtitle.auto_copy && slot == self.learned(config) {
            let (app, text) = (app.clone(), text.clone());
            tokio::task::spawn_blocking(move || app.copy(&text).inspect_err(|e| crate::log!("clipboard: {e:#}")));
        }
        let wants_readings = match slot {
            Slot::Primary => config.subtitle.primary.furigana,
            Slot::Secondary => config.subtitle.secondary.style.furigana,
        };
        if wants_readings {
            let (app, config) = (app.clone(), config.clone());
            tokio::task::spawn_blocking(move || {
                if let Ok(ruby) = app.library.readings(&text, &config) {
                    let parts: Vec<Value> = ruby.iter().map(|r| json!([r.text, r.reading])).collect();
                    app.send(&json!({"type": "ruby", "slot": slot.name(), "text": text, "parts": parts}));
                }
            });
        }
    }

    /// Asks when the current line starts and ends. mpv does not know while it jumps, and a jump can end in
    /// the same line or in one with the same words, so this is asked again after it and for a card.
    pub async fn time_line(&self, config: &Config, slot: Slot) {
        let text = self.line(slot).text;
        if text.is_empty() {
            return;
        }
        let p = slot.prefix();
        let track = self.selected(slot).await;
        let (start, end) = (self.mpv.get_f64(&format!("{p}sub-start")).await, self.mpv.get_f64(&format!("{p}sub-end")).await);
        let (Some(start), Some(end)) = (start, end) else { return };
        let now = self.mpv.get_string(&format!("{p}sub-text")).await.unwrap_or_default();
        if clean(&now, &config.subtitle) != text || self.selected(slot).await != track {
            return; // The answers were about the next line or another subtitle, which asks for itself.
        }
        let mut state = self.state.lock().unwrap();
        let delay = state.delays[slot as usize];
        if state.lines[slot as usize].text == text {
            state.lines[slot as usize].time = Some((start + delay, end + delay));
        }
        if let Some(track) = track {
            state.seen.insert((track, (start * 1000.0) as i64), (start, end, text));
        }
    }

    async fn tracks_changed(self: &Arc<Self>, app: &Arc<App>) {
        self.keep_native_hidden(app).await;
        {
            let state = self.state.lock().unwrap();
            app.send(&tracks_message(app, &state));
            let name = |slot: usize| match state.selected[slot].map(|id| (id, state.tracks.iter().find(|t| t.id == id))) {
                Some((id, Some(t))) => {
                    format!("{id} ({}{})", if t.language.is_empty() { "unknown language" } else { &t.language }, if t.image { ", pictures" } else { "" })
                }
                Some((id, None)) => id.to_string(),
                None => "none".into(),
            };
            crate::log!("player {}: subtitle {}, second {}", self.id, name(0), name(1));
        }
        let (player, app) = (self.clone(), app.clone());
        tokio::spawn(async move { player.pick_second(&app).await });
    }

    /// Text subtitles are drawn by the page, so mpv must not draw them too. Pictures stay with mpv.
    pub async fn keep_native_hidden(&self, app: &App) {
        let config = app.config();
        // Without a page to draw them, mpv is the only one that can.
        let ours = draws(&config) && app.connected.load(Ordering::Relaxed) > 0;
        let (wanted, image) = {
            let state = self.state.lock().unwrap();
            let image = |slot: usize| state.selected[slot].and_then(|id| state.tracks.iter().find(|t| t.id == id)).is_some_and(|t| t.image);
            (state.wanted, [image(0), image(1)])
        };
        for (slot, image) in [(Slot::Primary, image[0]), (Slot::Secondary, image[1])] {
            let show = wanted && (!ours || image);
            let property = format!("{}sub-visibility", slot.prefix());
            if self.mpv.get(&property).await != Some(Value::Bool(show)) {
                let _ = self.mpv.set(&property, show).await;
            }
        }
    }

    /// Nuvio's V key. True when mpv's own switch must be left alone.
    pub async fn set_visible(&self, app: &App, visible: bool) -> bool {
        let config = app.config();
        self.state.lock().unwrap().wanted = visible;
        app.send(&json!({"type": "visible", "visible": visible}));
        self.keep_native_hidden(app).await;
        draws(&config) && app.connected.load(Ordering::Relaxed) > 0
    }

    pub async fn config_changed(self: &Arc<Self>, app: &Arc<App>) {
        let config = app.config();
        self.keep_native_hidden(app).await;
        // Another language may be learned now, which can be the one of the other subtitle.
        app.send(&tracks_message(app, &self.state.lock().unwrap()));
        let i = OBSERVED.iter().position(|p| *p == "time-pos").unwrap_or_default() + 1;
        let _ = self.mpv.command(json!(["unobserve_property", i])).await;
        if pauses(&config) {
            let _ = self.mpv.command(json!(["observe_property", i, "time-pos"])).await;
        }
        // The text may be cleaned differently now.
        for (slot, name) in [(Slot::Primary, "sub-text"), (Slot::Secondary, "secondary-sub-text")] {
            self.state.lock().unwrap().lines[slot as usize].text = "\0".into();
            let text = self.mpv.get(name).await.unwrap_or_default();
            self.line_changed(app, &config, slot, &text).await;
        }
        self.pick_second(app).await;
    }

    /// Stops right before the line disappears, once per line.
    async fn maybe_stop(&self, config: &Config, position: Option<f64>) {
        let Some(position) = position.filter(|_| pauses(config)) else { return };
        let end = {
            let mut state = self.state.lock().unwrap();
            let Some(last) = state.position.replace(position) else { return };
            // When the pictures come slowly, the line can be gone before its end is noticed.
            let slot = state.learned(config.search.language) as usize;
            let ends = [state.ended[slot], state.lines[slot].time.map(|t| t.1)];
            let passed = ends.into_iter().flatten().find(|end| last < *end && position >= end - 0.09 && position < end + 2.0 && state.stopped_at != Some(*end));
            let Some(end) = passed.filter(|_| !state.paused) else { return };
            state.stopped_at = Some(end);
            end
        };
        let _ = self.mpv.set("pause", true).await;
        if self.mpv.get_f64("time-pos").await.is_some_and(|now| now > end - 0.02) {
            // A busy computer stops late, when the line is gone.
            self.state.lock().unwrap().steps_back = true;
            if self.mpv.command(json!(["seek", end - 0.08, "absolute+exact"])).await.is_err() {
                self.state.lock().unwrap().steps_back = false;
            }
        }
    }

    /// Subtitles made of pictures cannot be drawn by the page, so mpv shows them.
    pub fn shows_picture_subtitle(&self) -> bool {
        let state = self.state.lock().unwrap();
        state.tracks.iter().any(|t| t.image && state.selected.contains(&Some(t.id)))
    }

    pub fn line(&self, slot: Slot) -> Line {
        self.state.lock().unwrap().lines[slot as usize].clone()
    }

    /// The subtitle in the language that is learned.
    pub fn learned(&self, config: &Config) -> Slot {
        self.state.lock().unwrap().learned(config.search.language)
    }

    // ---- The second subtitle ----

    /// Fills the second slot when it is empty, or when its subtitle became the first one.
    pub async fn pick_second(self: &Arc<Self>, app: &Arc<App>) {
        let config = app.config();
        let second = app.second.lock().unwrap().clone();
        let languages = match &second {
            Second::Off => return,
            Second::Language(l) => vec![l.clone()],
            Second::Auto => self.state.lock().unwrap().second_languages(&config),
        };
        let unseen = app.connected.load(Ordering::Relaxed) == 0;
        if unseen || !config.learns() || !config.subtitle.enabled || !config.subtitle.secondary.enabled || languages.is_empty() {
            return;
        }
        let track = {
            let state = self.state.lock().unwrap();
            let has = |slot: usize| state.selected[slot].is_some_and(|id| state.tracks.iter().any(|t| t.id == id));
            if state.settled || has(1) || !has(0) {
                return;
            }
            best_track(&state.tracks, state.selected[0], &languages)
        };
        if let Some(id) = track {
            let _ = self.mpv.set("secondary-sid", id).await;
            return;
        }
        // Nothing inside the video: the user's addons may have one.
        let addons = app.addons.lock().unwrap().clone();
        let current = {
            let state = self.state.lock().unwrap();
            state.tracks.iter().find(|t| Some(t.id) == state.selected[0]).and_then(|t| t.file.clone())
        };
        for language in &languages {
            for addon in addons.iter().filter(|a| a.language.as_deref().is_some_and(|l| same_language(l, language))) {
                {
                    let mut state = self.state.lock().unwrap();
                    if state.tried_addons.contains(&addon.url) || current.as_deref() == Some(&addon.url) {
                        continue;
                    }
                    if state.tried_addons.len() >= 3 {
                        return;
                    }
                    state.tried_addons.push(addon.url.clone());
                }
                match self.add_subtitle(addon).await {
                    Ok(id) => {
                        let _ = self.mpv.set("secondary-sid", id).await;
                        return;
                    }
                    Err(e) => crate::log!("second subtitle from {}: {e:#}", addon.addon_name.as_deref().unwrap_or("an addon")),
                }
            }
        }
    }

    /// Loads an addon's subtitle without selecting it.
    async fn add_subtitle(&self, addon: &crate::app::AddonSubtitle) -> Result<i64> {
        let known = |tracks: &[Track]| tracks.iter().find(|t| t.file.as_deref() == Some(&addon.url)).map(|t| t.id);
        if let Some(id) = known(&self.state.lock().unwrap().tracks) {
            return Ok(id);
        }
        let language = addon.language.clone().unwrap_or_default();
        self.mpv.slow_command(json!(["sub-add", addon.url, "auto", addon.name(), language]), Duration::from_secs(30)).await?;
        let list = self.mpv.get("track-list").await.unwrap_or_default();
        let tracks: Vec<Track> = list.as_array().into_iter().flatten().filter_map(track).collect();
        known(&tracks).context("mpv did not load it")
    }

    /// The user's own choice, from the menu in the player.
    pub async fn choose_second(self: &Arc<Self>, app: &Arc<App>, choice: &Value) -> Result<()> {
        if choice["auto"] == true {
            *app.second.lock().unwrap() = Second::Auto;
            {
                let mut state = self.state.lock().unwrap();
                state.settled = false;
                state.tried_addons.clear();
                state.selected[1] = None;
            }
            self.mpv.set("secondary-sid", "no").await?;
            self.pick_second(app).await;
            return Ok(());
        }
        let (id, language) = if let Some(url) = choice["addon"].as_str() {
            let addon = app.addons.lock().unwrap().iter().find(|a| a.url == url).cloned().context("this subtitle is gone")?;
            (Some(self.add_subtitle(&addon).await?), addon.language)
        } else if let Some(id) = choice["track"].as_i64() {
            let language = self.state.lock().unwrap().tracks.iter().find(|t| t.id == id).map(|t| t.language.clone());
            (Some(id), language)
        } else {
            (None, None)
        };
        self.state.lock().unwrap().settled = true;
        *app.second.lock().unwrap() = match (id, language.filter(|l| !l.is_empty())) {
            (None, _) => Second::Off,
            (_, Some(l)) => Second::Language(l),
            _ => Second::Auto,
        };
        self.mpv.set("secondary-sid", id.map_or(json!("no"), |id| json!(id))).await
    }

    pub async fn swap(&self) -> Result<()> {
        let _one_at_a_time = self.exchange.lock().await;
        let first = self.selected(Slot::Primary).await;
        let second = self.selected(Slot::Secondary).await.context("there is no second subtitle to swap with")?;
        self.state.lock().unwrap().settled = true;
        // mpv refuses one track in both places, so the second one is freed first.
        self.mpv.set("secondary-sid", "no").await?;
        self.mpv.set("sid", second).await?;
        if let Some(first) = first {
            self.mpv.set("secondary-sid", first).await?;
        }
        Ok(())
    }

    /// What mpv itself says. Its events may still be on their way to our own copy of that.
    async fn selected(&self, slot: Slot) -> Option<i64> {
        self.mpv.get(&format!("{}sid", slot.prefix())).await?.as_i64()
    }

    /// Nuvio's menu can choose the second subtitle as the first one. mpv does not show one in both places and only
    /// writes an error, so this does what was meant. The second place is then filled again, if there is another one.
    async fn refused(&self, message: &str) -> Option<()> {
        let id = message.trim().strip_prefix("Track ")?.strip_suffix(" is already selected.")?.parse().ok()?;
        let _one_at_a_time = self.exchange.lock().await;
        if self.selected(Slot::Secondary).await != Some(id) {
            return None;
        }
        self.state.lock().unwrap().settled = false;
        self.mpv.set("secondary-sid", "no").await.ok()?;
        self.mpv.set("sid", id).await.ok()
    }

    // ---- Lines ----

    /// All lines mpv knows. For subtitles inside the video these are the ones read so far.
    pub async fn lines(&self, app: &App, slot: Slot, config: &Config) -> Lines {
        let name = format!("{}sub-lines", slot.prefix());
        let delay = self.state.lock().unwrap().delays[slot as usize];
        let all = match self.mpv.get(&name).await {
            Some(Value::Array(lines)) => lines
                .iter()
                .filter_map(|l| {
                    let start = l["start"].as_f64()?;
                    Some((start, l["end"].as_f64().unwrap_or(start + 3.0), l["text"].as_str()?.to_string()))
                })
                .collect(),
            _ => self.lines_of_file(app, slot).await,
        };
        if all.is_empty() {
            return self.state.lock().unwrap().seen(slot);
        }
        let shown = |(start, end, text): (f64, f64, String)| (start + delay, end + delay, clean(&text, &config.subtitle));
        let mut out: Lines = all.into_iter().map(shown).filter(|l| !l.2.is_empty()).collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.dedup();
        out
    }

    /// Nothing if the subtitle is a part of the video, or if its file cannot be read.
    async fn lines_of_file(&self, app: &App, slot: Slot) -> Lines {
        let file = {
            let state = self.state.lock().unwrap();
            let selected = state.selected[slot as usize];
            state.tracks.iter().find(|t| Some(t.id) == selected).and_then(|t| t.file.clone())
        };
        let Some(file) = file else { return Lines::new() };
        if let Some(lines) = self.state.lock().unwrap().read.get(&file) {
            return lines.clone();
        }
        let lines = subtitles::read(&app.http, &file).await.unwrap_or_else(|e| {
            crate::log!("player {}: the list of lines only has those that were shown: {e:#}", self.id);
            Lines::new()
        });
        self.state.lock().unwrap().read.insert(file, lines.clone());
        lines
    }

    pub fn set_context(&self, slot: Slot, lines: Lines) {
        self.state.lock().unwrap().context[slot as usize] = lines;
    }

    pub fn context(&self, slot: Slot) -> Lines {
        self.state.lock().unwrap().context[slot as usize].clone()
    }

    /// Lines of a subtitle seen while this part played.
    pub fn context_overlap(&self, slot: Slot, start: f64, end: f64) -> Lines {
        self.state.lock().unwrap().seen(slot).into_iter().filter(|(s, e, _)| *s < end - 0.05 && *e > start + 0.05).collect()
    }

    pub async fn replay(&self, config: &Config) -> Result<()> {
        match self.line(self.learned(config)).time {
            Some((start, _)) => self.mpv.command(json!(["seek", start + 0.01, "absolute+exact"])).await.map(drop)?,
            None => self.step(config, 0).await?,
        };
        self.mpv.set("pause", false).await
    }

    /// Goes to a line before or after this one.
    pub async fn step(&self, config: &Config, by: i64) -> Result<()> {
        let slot = self.learned(config);
        if slot == Slot::Secondary && self.mpv.command(json!(["sub-seek", by, slot.name()])).await.is_ok() {
            return Ok(());
        }
        self.mpv.command(json!(["sub-seek", by])).await.map(drop)
    }
}

fn tracks_message(app: &App, state: &State) -> Value {
    let config = app.config();
    json!({
        "words": state.words(config.search.language),
        "learned": state.learned(config.search.language).name(),
        "wanted": state.second_languages(&config),
        "type": "tracks",
        "tracks": state.tracks,
        "primary": state.selected[0],
        "secondary": state.selected[1],
        "addons": app.addons.lock().unwrap().iter().map(|a| json!({
            "url": a.url,
            "language": a.language,
            "title": a.name(),
            "addon": a.addon_name,
        })).collect::<Vec<_>>(),
        "auto": *app.second.lock().unwrap() == Second::Auto,
    })
}

fn track(value: &Value) -> Option<Track> {
    if value["type"] != "sub" {
        return None;
    }
    let text = |k: &str| value[k].as_str().unwrap_or_default().to_string();
    let codec = text("codec");
    Some(Track {
        id: value["id"].as_i64()?,
        title: text("title"),
        language: text("lang"),
        image: value["image"] == true || matches!(codec.as_str(), "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub"),
        codec,
        forced: value["forced"] == true,
        file: value["external-filename"].as_str().map(String::from),
    })
}

/// The text as it is shown, looked up and put on cards.
pub fn clean(text: &str, settings: &Subtitle) -> String {
    let mut text = text.replace("\r\n", "\n").replace("\\N", "\n").replace(['\u{200B}', '\u{FEFF}', '\u{200E}', '\u{200F}', '\u{2060}'], "");
    for expression in &settings.remove {
        // Checked when the config was read; a bad one is skipped.
        if let Ok(expression) = regex::Regex::new(expression) {
            text = expression.replace_all(&text, "").into_owned();
        }
    }
    let mut lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    // Styled subtitles draw some lines twice, one over the other.
    lines.dedup();
    lines.join(if settings.join_lines { &settings.line_separator } else { "\n" })
}

/// The best subtitle for the first language that has one.
fn best_track(tracks: &[Track], primary: Option<i64>, languages: &[String]) -> Option<i64> {
    languages.iter().find_map(|language| {
        tracks
            .iter()
            .filter(|t| Some(t.id) != primary && same_language(&t.language, language))
            .min_by_key(|t| {
                let title = t.title.to_lowercase();
                let partial = t.forced || ["sign", "song", "forced", "karaoke", "comment"].iter().any(|w| title.contains(w));
                (partial, t.image, t.id)
            })
            .map(|t| t.id)
    })
}

/// Whether a track is in this language, or nothing when it does not say it.
pub fn is_in(code: &str, language: Language) -> Option<bool> {
    let said = !matches!(code.trim().to_lowercase().as_str(), "" | "und" | "unknown" | "mis" | "mul" | "zxx");
    said.then(|| Language::of(code) == Some(language))
}

/// "en", "eng", "en-US" and "English" are the same language.
pub fn same_language(a: &str, b: &str) -> bool {
    fn plain(code: &str) -> String {
        const NAMES: &[&[&str]] = &[
            &["en", "eng", "english"],
            &["ja", "jpn", "jp", "japanese"],
            &["es", "spa", "spanish", "esp", "spl", "ea"],
            &["fr", "fre", "fra", "french"],
            &["de", "ger", "deu", "german"],
            &["pt", "por", "pob", "pb", "portuguese"],
            &["it", "ita", "italian"],
            &["zh", "chi", "zho", "chinese", "zht", "ze", "cmn"],
            &["ko", "kor", "korean"],
            &["ru", "rus", "russian"],
            &["ar", "ara", "arabic"],
            &["nl", "dut", "nld", "dutch"],
            &["pl", "pol", "polish"],
            &["tr", "tur", "turkish"],
            &["vi", "vie", "vietnamese"],
            &["th", "tha", "thai"],
            &["id", "ind", "indonesian"],
            &["sv", "swe", "swedish"],
            &["da", "dan", "danish"],
            &["no", "nor", "nb", "nob", "norwegian"],
            &["fi", "fin", "finnish"],
            &["el", "gre", "ell", "greek"],
            &["cs", "cze", "ces", "czech"],
            &["hu", "hun", "hungarian"],
            &["ro", "rum", "ron", "romanian"],
            &["uk", "ukr", "ukrainian"],
            &["he", "heb", "hebrew"],
            &["hi", "hin", "hindi"],
            &["ms", "may", "msa", "malay"],
            &["ca", "cat", "catalan"],
            &["hr", "hrv", "croatian"],
            &["sr", "srp", "serbian"],
            &["bg", "bul", "bulgarian"],
        ];
        let code = code.trim().to_lowercase();
        let first = code.split(['-', '_', ' ', '(']).next().unwrap_or_default();
        NAMES.iter().find(|n| n.contains(&first)).map_or(first.into(), |n| n[0].into())
    }
    let (a, b) = (plain(a), plain(b));
    !a.is_empty() && a == b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages() {
        assert!(same_language("eng", "en"));
        assert!(same_language("es-419", "spa"));
        assert!(same_language("English", "en-GB"));
        assert!(!same_language("", ""));
        assert!(!same_language("ja", "en"));
    }

    #[test]
    fn words_are_in_the_language_that_is_learned() {
        let t = |id, language: &str, image| Track { id, language: language.into(), image, ..Track::default() };
        let state = |first: Option<i64>, second: Option<i64>| State {
            tracks: vec![t(1, "jpn", false), t(2, "eng", false), t(3, "", false), t(4, "jpn", true), t(5, "ja", false)],
            selected: [first, second],
            ..State::default()
        };
        let look = |first, second| {
            let state = state(first, second);
            (state.words(Language::Japanese), state.learned(Language::Japanese).name())
        };
        assert_eq!(look(Some(1), Some(2)), ([true, false], "primary"));
        assert_eq!(look(Some(2), Some(1)), ([false, true], "secondary"));
        assert_eq!(look(Some(1), Some(5)), ([true, true], "primary"));
        assert_eq!(look(Some(3), Some(1)), ([true, true], "secondary"));
        assert_eq!(look(Some(2), Some(3)), ([false, true], "secondary"));
        // Pictures have no words, and neither has a subtitle that is not there.
        assert_eq!(look(Some(4), Some(5)), ([false, true], "secondary"));
        assert_eq!(look(None, Some(1)), ([false, true], "secondary"));
        // Nobody is kept from trying.
        assert_eq!(look(Some(2), None), ([true, false], "primary"));
        assert_eq!(look(Some(3), Some(2)), ([true, false], "primary"));
    }

    #[test]
    fn second_track() {
        let t = |id, language: &str, title: &str, image| Track { id, language: language.into(), title: title.into(), image, ..Track::default() };
        let tracks = [t(1, "jpn", "", false), t(2, "eng", "Signs & Songs", false), t(3, "eng", "PGS", true), t(4, "en", "Full", false), t(5, "spa", "", false)];
        let l = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        assert_eq!(best_track(&tracks, Some(1), &l("en")), Some(4));
        assert_eq!(best_track(&tracks, Some(4), &l("en")), Some(3));
        assert_eq!(best_track(&tracks, Some(1), &l("fr es en")), Some(5));
        assert_eq!(best_track(&tracks, Some(1), &l("ja")), None);
    }

    #[test]
    fn cleaning() {
        let mut s = Config::default().subtitle;
        assert_eq!(clean(" （店員）はい \n\nはい\nはい", &s), "（店員）はい\nはい");
        s.remove = vec!["（.*?）".into(), "(".into()];
        s.join_lines = true;
        assert_eq!(clean("（店員）はい\nどうぞ", &s), "はい どうぞ");
    }
}
