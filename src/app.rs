//! Everything that is shared while Nuvio runs.

use crate::audio::Audio;
use crate::cards::Moment;
use crate::config::{self, Config};
use crate::dict::search::{Found, Library};
use crate::dict::{import, store};
use crate::nuvio::{Nuvio, State};
use crate::paths::Paths;
use crate::player::{Line, Player};
use crate::settings;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::{Notify, broadcast};

/// A subtitle offered by one of the user's Nuvio addons.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct AddonSubtitle {
    pub url: String,
    pub language: Option<String>,
    pub display: Option<String>,
    pub addon_name: Option<String>,
    pub label: Option<String>,
    pub title: Option<String>,
}

impl AddonSubtitle {
    pub fn name(&self) -> String {
        [&self.title, &self.label, &self.display].into_iter().flatten().find(|t| !t.is_empty()).cloned().unwrap_or_default()
    }
}

/// What the user picked as second subtitle. It carries over to the next episode.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Second {
    /// By the languages in the config file.
    #[default]
    Auto,
    Off,
    Language(String),
}

/// A search and the moment it was made, kept so a card can be made from it later. The page gets what was found.
#[derive(Serialize)]
pub struct Lookup {
    #[serde(rename = "lookup")]
    pub id: u64,
    #[serde(flatten)]
    pub found: Found,
    #[serde(skip)]
    moment: Mutex<Moment>,
}

impl Lookup {
    pub fn moment(&self) -> Moment {
        self.moment.lock().unwrap().clone()
    }

    /// When its line is said, once that is known.
    pub fn say_when(&self, line: &Line) {
        let mut moment = self.moment.lock().unwrap();
        if line.time.is_some() && moment.sentence == line.text {
            moment.time = line.time;
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Playing {
    pub show: String,
    pub episode: String,
}

/// What was found lately. The page asks for every word that the pointer passes, and most of those are never shown.
#[derive(Default)]
struct Lookups {
    asked: VecDeque<Arc<Lookup>>,
    shown: VecDeque<Arc<Lookup>>,
}

/// A message for the user: "info", "warning" or "error", and the words.
pub type Message = (&'static str, String);

pub struct App {
    /// Of the Nuvio that is running.
    pub nuvio: Nuvio,
    pub paths: Paths,
    /// http://127.0.0.1:port/secret
    pub base: String,
    pub http: reqwest::Client,
    pub library: Library,
    /// Dictionaries of an older version are being made ready.
    renewing: AtomicBool,
    /// The dictionaries were opened, or will be with the start. Without a language to learn they stay closed.
    opened: AtomicBool,
    pub audio: Audio,
    config: RwLock<Arc<Config>>,
    /// The text of the config file that is in use, and the mistakes in the file.
    file: Mutex<(String, Vec<Message>)>,
    /// Held while the file is read and changed.
    changing: Mutex<()>,
    /// The file was changed here, so that nobody has to wait until that is noticed.
    written: Notify,
    /// Since when something is tried out that is not in the file.
    preview: Mutex<Option<Instant>>,
    pub settings: settings::Memory,
    pub tracking: crate::tracking::Tracking,
    pub advice: crate::advice::Advice,
    /// The way back from AniList: a code that only the browser knows that was opened for it, and since when.
    pub anilist_code: Mutex<Option<(String, Instant)>>,
    /// Messages for every connected page.
    pub pages: broadcast::Sender<Arc<str>>,
    /// How many there are.
    pub connected: AtomicUsize,
    pub player: RwLock<Option<Arc<Player>>>,
    pub addons: Mutex<Vec<AddonSubtitle>>,
    pub second: Mutex<Second>,
    /// Subtitles switched off with a key, first and second.
    pub hidden: Mutex<[bool; 2]>,
    pub playing: Mutex<Playing>,
    lookups: Mutex<Lookups>,
    next_lookup: AtomicU64,
    clipboard: Mutex<Option<arboard::Clipboard>>,
    /// Our page was loaded, and our connection to a player worked.
    pub page_worked: AtomicBool,
    pub player_worked: AtomicBool,
    /// Nuvio has begun to end.
    pub closing: Notify,
    /// Messages from before there was a player to show them in.
    waiting: Mutex<Vec<Value>>,
    /// Held during a download that should not be cut short when Nuvio closes.
    pub busy: tokio::sync::Mutex<()>,
}

impl App {
    pub fn new(paths: Paths, base: String, nuvio: Nuvio) -> Arc<Self> {
        let http = http_client();
        Arc::new(Self {
            nuvio,
            audio: Audio::new(http.clone(), &paths.cache),
            paths,
            base,
            http,
            library: Library::default(),
            config: RwLock::default(),
            file: Mutex::default(),
            changing: Mutex::default(),
            written: Notify::new(),
            preview: Mutex::default(),
            settings: settings::Memory::default(),
            tracking: Default::default(),
            advice: Default::default(),
            anilist_code: Mutex::default(),
            pages: broadcast::channel(512).0,
            connected: AtomicUsize::new(0),
            player: RwLock::new(None),
            addons: Mutex::new(Vec::new()),
            second: Mutex::new(Second::default()),
            hidden: Mutex::new([false; 2]),
            playing: Mutex::new(Playing::default()),
            lookups: Mutex::default(),
            next_lookup: AtomicU64::new(1),
            clipboard: Mutex::new(None),
            renewing: AtomicBool::new(false),
            opened: AtomicBool::new(true),
            page_worked: AtomicBool::new(false),
            player_worked: AtomicBool::new(false),
            closing: Notify::new(),
            waiting: Mutex::new(Vec::new()),
            busy: tokio::sync::Mutex::new(()),
        })
    }

    pub fn config(&self) -> Arc<Config> {
        self.config.read().unwrap().clone()
    }

    pub fn player(&self) -> Option<Arc<Player>> {
        self.player.read().unwrap().clone().filter(|p| !p.mpv.is_closed())
    }

    pub fn send(&self, message: &Value) {
        let _ = self.pages.send(message.to_string().into());
    }

    /// One of the two connections works. With both, this Nuvio version is known to be fine.
    pub fn connection_works(&self, which: &AtomicBool) {
        let first = !which.swap(true, Ordering::Relaxed);
        if first && self.worked() {
            State::change(&self.paths, |s| {
                s.works = Some(self.nuvio.version.clone());
                if let Some(flags) = s.flags.get_mut(&self.nuvio.version.to_string()) {
                    flags.retain(|f| !f.vital());
                }
            });
        }
    }

    pub fn worked(&self) -> bool {
        self.page_worked.load(Ordering::Relaxed) && self.player_worked.load(Ordering::Relaxed)
    }

    pub fn send_config(&self) {
        self.send(&json!({"type": "config", "config": self.page_config()}));
        self.settings_changed();
    }

    /// A message for the next time a video is opened.
    pub fn say_later(&self, level: &str, text: String) {
        crate::log!("{level}: {text}");
        self.waiting.lock().unwrap().push(json!({"type": "toast", "level": level, "text": text}));
    }

    /// Now if a video is open, otherwise with the next one.
    pub fn tell(&self, level: &str, text: String) {
        if self.player().is_some() { self.toast(level, text) } else { self.say_later(level, text) }
    }

    pub fn take_waiting_messages(&self) -> Vec<Value> {
        let messages = std::mem::take(&mut *self.waiting.lock().unwrap());
        if !messages.is_empty() {
            State::change(&self.paths, |s| s.news.clear());
        }
        messages
    }

    /// A short message in the player.
    pub fn toast(&self, level: &str, text: impl std::fmt::Display) {
        let text = text.to_string();
        crate::log!("{level}: {text}");
        self.send(&json!({"type": "toast", "level": level, "text": text}));
    }

    pub fn remember(&self, found: Found, moment: Moment) -> Arc<Lookup> {
        let lookup = Arc::new(Lookup { id: self.next_lookup.fetch_add(1, Ordering::Relaxed), found, moment: Mutex::new(moment) });
        let asked = &mut self.lookups.lock().unwrap().asked;
        asked.push_back(lookup.clone());
        while asked.len() > 8 {
            asked.pop_front();
        }
        lookup
    }

    /// One that the page shows. It can become a card for as long as it may be open.
    pub fn lookup(&self, id: u64) -> Option<Arc<Lookup>> {
        let Lookups { asked, shown } = &mut *self.lookups.lock().unwrap();
        if let Some(at) = asked.iter().position(|l| l.id == id) {
            shown.extend(asked.remove(at));
            while shown.len() > 40 {
                shown.pop_front();
            }
        }
        shown.iter().find(|l| l.id == id).cloned()
    }

    /// The clipboard stays open: on Linux its content belongs to the program that set it.
    pub fn copy(&self, text: &str) -> Result<()> {
        let mut clipboard = self.clipboard.lock().unwrap();
        if clipboard.is_none() {
            *clipboard = Some(arboard::Clipboard::new()?);
        }
        if let Some(c) = clipboard.as_mut() {
            c.set_text(text)?;
        }
        Ok(())
    }

    pub fn pasted(&self) -> String {
        let mut clipboard = self.clipboard.lock().unwrap();
        if clipboard.is_none() {
            *clipboard = arboard::Clipboard::new().ok();
        }
        clipboard.as_mut().and_then(|c| c.get_text().ok()).unwrap_or_default()
    }

    /// The settings the page needs, plus names it cannot know.
    pub fn page_config(&self) -> Value {
        let config = Config::clone(&self.config()).at_rest();
        let free = crate::dict::free::starter(config.search.language, &config.dictionaries.explained_in);
        let css = Some(config.popup.custom_css.trim()).filter(|p| !p.is_empty()).and_then(|p| std::fs::read_to_string(expand(p)).ok());
        json!({
            "search": config.search,
            "popup": config.popup,
            "subtitle": config.subtitle,
            "subtitle-list": config.subtitle_list,
            "player": config.player,
            "keys": config.keys,
            "tracking": {"button": config.tracking.button},
            "anki": {"enabled": config.anki.enabled, "profile": config.anki.profile},
            "hidden": *self.hidden.lock().unwrap(),
            "ocr": config.search.language != crate::dict::language::Language::Nothing,
            "custom-css": css.unwrap_or_default(),
            "styles": self.dictionary_styles(),
            "dictionaries": self.library.all().iter().filter(|d| d.is_for(config.search.language)).count().max(self.renewing.load(Ordering::Relaxed) as usize),
            "free": {"title": free.title, "about": free.about},
            "spaced": config.search.language.spaced(),
            "repair": config.develops().then(|| State::load(&self.paths).to_repair()),
        })
    }

    fn dictionary_styles(&self) -> String {
        self.library
            .all()
            .iter()
            .filter(|d| !d.info.styles.is_empty())
            .map(|d| crate::cards::scope_css(&d.info.styles, &crate::cards::scope_of(d.title())))
            .collect()
    }

    pub fn reload_dictionaries(&self) {
        // The list of the one that began first would not have what the other one added.
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        self.library.replace(store::open_all(&self.paths.dictionaries()));
    }

    /// Opens the dictionaries at the start. Those of older versions follow one after the other.
    /// Without a language to learn they stay closed: the start is quicker, and nothing takes memory.
    pub fn open_dictionaries(&self) {
        let learns = self.config().learns();
        self.opened.store(learns, Ordering::Relaxed);
        if !learns {
            return;
        }
        let folder = self.paths.dictionaries();
        let show = || {
            self.reload_dictionaries();
            self.send_config();
        };
        self.renewing.store(store::has_older(&folder), Ordering::Relaxed);
        show();
        for title in store::renew(&folder, show) {
            self.tell("warning", format!("{title} is damaged. Add it again"));
        }
        if self.renewing.swap(false, Ordering::Relaxed) {
            self.send_config();
        }
        self.library.warm();
    }

    /// Only one at a time reads and changes the config file.
    pub fn changing(&self) -> MutexGuard<'_, ()> {
        self.changing.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What is wrong in the config file.
    pub fn problems(&self) -> Vec<Message> {
        self.file.lock().unwrap().1.clone()
    }

    /// Uses the text that the config file has now.
    pub fn use_config(self: &Arc<Self>, loaded: config::Loaded) {
        let problems: Vec<Message> = loaded.warnings.iter().map(|w| ("warning", format!("config.toml: {w}"))).collect();
        let before = std::mem::replace(&mut *self.file.lock().unwrap(), (loaded.text.clone(), problems.clone()));
        let previewed = self.preview.lock().unwrap().take().is_some();
        if previewed || before.0 != loaded.text {
            let first = loaded.config.learns() && !self.opened.swap(true, Ordering::Relaxed);
            if first {
                // Before anybody hears of the language, or the first word would find nothing.
                self.reload_dictionaries();
            }
            *self.config.write().unwrap() = Arc::new(loaded.config);
            if first {
                let (app, there) = (self.clone(), tokio::runtime::Handle::try_current().ok());
                there.inspect(|there| drop(there.spawn_blocking(move || app.open_dictionaries())));
            }
            self.send_config();
            self.written.notify_one();
        } else if before.1 != problems {
            self.settings_changed();
        }
    }

    /// Shows a change that is not saved, for as long as somebody is choosing.
    pub fn preview_config(&self, config: Config) {
        *self.preview.lock().unwrap() = Some(Instant::now());
        *self.config.write().unwrap() = Arc::new(config);
        self.send(&json!({"type": "config", "config": self.page_config()}));
    }

    /// Reads the config file. Answers with what the user has to know about it. After a mistake the settings from before stay.
    pub fn read_config(self: &Arc<Self>) -> Vec<Message> {
        let _one = self.changing();
        let before = self.problems();
        match config::load(&self.paths.config_file()) {
            Ok(loaded) => {
                self.use_config(loaded);
                self.problems().into_iter().filter(|p| !before.contains(p)).collect()
            }
            Err(e) => {
                let problem = ("error", format!("config.toml was not applied: {e:#}"));
                self.file.lock().unwrap().1 = vec![problem.clone()];
                self.settings_changed();
                vec![problem]
            }
        }
    }

    /// Changes one value in the config file, for keys like "larger text".
    pub fn change_setting(self: &Arc<Self>, setting: &str, value: toml_edit::Value) -> Result<()> {
        let _one = self.changing();
        let file = self.paths.config_file();
        config::ensure(&file)?;
        let text = config::set_in(&std::fs::read_to_string(&file)?, setting, value)?;
        let loaded = config::parse(&text)?;
        config::write_atomic(&file, text.as_bytes())?;
        self.use_config(loaded);
        Ok(())
    }

    /// Follows the config file while Nuvio runs.
    pub async fn watch(self: Arc<Self>) {
        let stamp = || std::fs::metadata(self.paths.config_file()).and_then(|m| m.modified()).ok();
        let mut seen = stamp();
        loop {
            let _ = tokio::time::timeout(Duration::from_millis(700), self.written.notified()).await;
            let now = stamp();
            self.look_for_anki();
            // A page that was closed while something was tried out does not say so.
            let left = self.preview.lock().unwrap().is_some_and(|since| since.elapsed() > Duration::from_secs(15));
            if now == seen && !left {
                continue;
            }
            seen = now;
            for (level, text) in self.read_config() {
                self.toast(level, text);
            }
            if let Some(player) = self.player() {
                player.config_changed(&self).await;
            }
        }
    }

    /// Follows the dictionary folder while Nuvio runs.
    pub async fn watch_folder(self: Arc<Self>) {
        let mut waiting: Vec<(PathBuf, u64, Option<SystemTime>)> = Vec::new();
        loop {
            tokio::time::sleep(Duration::from_millis(700)).await;
            // An archive is added once its size stops changing.
            let files = self.new_archives();
            let ready: Vec<PathBuf> = files.iter().filter(|f| waiting.contains(f)).map(|f| f.0.clone()).collect();
            waiting = files;
            for file in ready {
                self.toast("info", format!("Adding {}", file.file_stem().unwrap_or_default().to_string_lossy()));
                let app = self.clone();
                let result = tokio::task::spawn_blocking(move || app.add_archive(&file, &|_| ())).await;
                match result {
                    Ok(Ok(title)) => {
                        self.toast("info", format!("{title} is ready"));
                        self.send_config();
                    }
                    Ok(Err(e)) => self.toast("error", format!("{e:#}")),
                    Err(e) => self.toast("error", e),
                }
            }
        }
    }

    fn new_archives(&self) -> Vec<(PathBuf, u64, Option<SystemTime>)> {
        new_archives(&self.paths)
    }

    pub fn add_archive(&self, file: &std::path::Path, progress: import::Progress) -> Result<String> {
        let title = add_archive(&self.paths, file, progress)?;
        self.reload_dictionaries();
        Ok(title)
    }
}

fn record_file(paths: &Paths) -> PathBuf {
    paths.data.join("added-archives.json")
}

fn archive_id(path: &std::path::Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    Some(format!("{}:{}", path.file_name()?.to_string_lossy(), meta.len()))
}

/// Archives in the config's dictionary folder that were not added yet. Kept zips are not added twice.
pub fn new_archives(paths: &Paths) -> Vec<(PathBuf, u64, Option<SystemTime>)> {
    let done: Vec<String> = std::fs::read_to_string(record_file(paths)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    std::fs::read_dir(paths.inbox())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")))
        .filter(|p| archive_id(p).is_some_and(|id| !done.contains(&id)))
        .filter_map(|p| std::fs::metadata(&p).ok().map(|m| (p, m.len(), m.modified().ok())))
        .collect()
}

pub fn add_archive(paths: &Paths, file: &std::path::Path, progress: import::Progress) -> Result<String> {
    // Also remembered when it fails, or a broken archive would be tried for ever.
    if file.starts_with(paths.inbox())
        && let Some(id) = archive_id(file)
    {
        let mut done: Vec<String> = std::fs::read_to_string(record_file(paths)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        done.push(id);
        std::fs::write(record_file(paths), serde_json::to_string(&done)?)?;
    }
    Ok(import::yomitan(file, &paths.dictionaries(), progress)?.title)
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("nuvigo/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .expect("the HTTP client has valid settings")
}

/// `~` at the start of a path in the config file.
pub fn expand(path: &str) -> PathBuf {
    match path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        Some(rest) => dirs::home_dir().unwrap_or_default().join(rest),
        None => path.into(),
    }
}
