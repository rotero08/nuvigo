//! The settings pages: what they show, and what they ask for.
//!
//! The same pages are drawn twice: in the player by our script, and in Nuvio's own settings by our
//! agent. Both get the description of everything as JSON and send back what the user did with it.
//! The config file stays the place where it is all kept.

pub mod anki;
pub mod fonts;
pub mod item;
pub mod jobs;
pub mod keys;
#[cfg(test)]
mod live;
pub mod pages;
pub mod records;
pub mod updates;

use crate::app::{App, Message};
use crate::config::{self, AudioSource, Config, SourceType};
use crate::dict::language::Language;
use crate::dict::store::matches;
use crate::edit::{self, Edit};
use anyhow::{Context, Result, anyhow, bail};
use item::{Form, Item, Kind, same};
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// Everything the pages are made from.
#[derive(Clone, Default)]
pub struct Facts {
    pub config: Arc<Config>,
    /// In the order of the settings, with the ones that are off.
    pub dictionaries: Vec<Installed>,
    pub anki: anki::Anki,
    /// The show or film that plays, empty without one.
    pub show: String,
    pub fonts: Arc<Vec<fonts::Font>>,
    /// The jobs that are under way.
    pub busy: Vec<String>,
    pub versions: updates::Versions,
    /// Memento is on this computer, so its settings can be taken over.
    pub memento: bool,
    pub trackers: crate::tracking::Accounts,
    pub advice: crate::advice::Known,
}

#[derive(Clone, Debug, Default)]
pub struct Installed {
    pub title: String,
    pub contents: String,
    pub frequencies: bool,
    pub language: Option<Language>,
    /// It can have words of the language that is learned.
    pub used: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Notice {
    pub level: &'static str,
    pub text: String,
}

/// What the program remembers for these pages.
pub struct Memory {
    /// Grows with every change, so that a page knows when to ask again.
    revision: watch::Sender<u64>,
    jobs: Mutex<Vec<jobs::Job>>,
    ended: Mutex<Vec<jobs::Ended>>,
    anki: Mutex<anki::Asked>,
    versions: Mutex<updates::Known>,
    fonts: OnceLock<Arc<Vec<fonts::Font>>>,
    memento: OnceLock<bool>,
    looked_around: AtomicBool,
    /// When a page asked last.
    seen: Mutex<Option<Instant>>,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            revision: watch::channel(1).0,
            jobs: Mutex::default(),
            ended: Mutex::default(),
            anki: Mutex::default(),
            versions: Mutex::default(),
            fonts: OnceLock::new(),
            memento: OnceLock::new(),
            looked_around: AtomicBool::new(false),
            seen: Mutex::default(),
        }
    }
}

impl Memory {
    /// Says when a setting may have changed.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.revision.subscribe()
    }

    /// Somebody looks at the settings, or did a moment ago.
    fn is_watched(&self) -> bool {
        self.seen.lock().unwrap().is_some_and(|at| at.elapsed() < Duration::from_secs(120))
    }
}

impl App {
    /// Something that the settings pages show is different now.
    pub fn settings_changed(&self) {
        let mut now = 0;
        self.settings.revision.send_modify(|revision| {
            *revision += 1;
            now = *revision;
        });
        self.send(&json!({"type": "settings", "revision": now}));
    }

    fn facts(&self, config: Arc<Config>) -> Facts {
        let order = &config.dictionaries.order;
        let place = |title: &str| order.iter().position(|n| n == title).or_else(|| order.iter().position(|n| matches(title, n))).unwrap_or(usize::MAX);
        let mut all = self.library.all();
        all.sort_by_key(|d| place(d.title()));
        let dictionaries = all.iter().map(|d| Installed { title: d.title().into(), contents: d.info.contents(), frequencies: d.has_frequencies(), language: d.language(), used: d.is_for(config.search.language) }).collect();
        Facts {
            dictionaries,
            anki: self.settings.anki.lock().unwrap().anki.clone(),
            show: self.playing.lock().unwrap().show.clone(),
            fonts: self.settings.fonts.get().cloned().unwrap_or_default(),
            busy: self.settings.jobs.lock().unwrap().iter().map(|j| j.id.clone()).collect(),
            versions: self.versions(&config),
            memento: self.settings.memento.get().copied().unwrap_or_default(),
            trackers: self.trackers(),
            advice: self.advice_known(),
            config,
        }
    }

    /// What this computer has. Finding the fonts takes a moment, so it is done once, when a page is opened for the first time.
    fn look_around(self: &Arc<Self>) {
        if !self.settings.looked_around.swap(true, Ordering::Relaxed) {
            let app = self.clone();
            tokio::task::spawn_blocking(move || {
                let _ = app.settings.memento.set(crate::memento::find(None).is_some());
                let _ = app.settings.fonts.set(Arc::new(fonts::installed()));
                app.settings_changed();
            });
        }
    }

    fn describe_settings(&self) -> Value {
        // Taken first: a change in between is then seen as a new one.
        let revision = *self.settings.revision.borrow();
        let facts = self.facts(self.config());
        let broken = facts.versions.broken.iter().map(|(_, text)| ("warning", text.clone()));
        let news: Vec<Message> = self.settings.ended.lock().unwrap().iter().filter(|e| e.is_news()).map(|e| (e.level, e.text.clone())).collect();
        let notices: Vec<Notice> = self.problems().into_iter().chain(broken).chain(news).map(|(level, text)| Notice { level, text: sentence(&text) }).collect();
        json!({
            "revision": revision,
            "version": env!("CARGO_PKG_VERSION"),
            "pages": pages::visible(&facts),
            "markers": pages::markers(),
            "jobs": *self.settings.jobs.lock().unwrap(),
            "notices": notices,
        })
    }

    /// Changes the text of the config file. As a preview only the player follows, and the file stays as it is.
    fn change_config(self: &Arc<Self>, preview: bool, change: impl FnOnce(&Facts, &str) -> Result<String>) -> Result<()> {
        let _one = self.changing();
        let file = self.paths.config_file();
        config::ensure(&file)?;
        let before = std::fs::read_to_string(&file).with_context(|| format!("The settings file cannot be read: {}", file.display()))?;
        let loaded = config::parse(&before).map_err(|e| {
            anyhow!("The settings file has a mistake, so nothing can be saved in it. Open it under “Updates and files” and correct this: {e:#}")
        })?;
        let after = change(&self.facts(Arc::new(loaded.config)), &before)?;
        let loaded = config::parse(&after).map_err(|e| anyhow!("This cannot be saved: {e:#}"))?;
        if preview {
            self.preview_config(loaded.config);
            return Ok(());
        }
        if after != before {
            config::write_atomic(&file, after.as_bytes()).with_context(|| format!("The settings file cannot be written: {}", file.display()))?;
        }
        self.use_config(loaded);
        Ok(())
    }
}

/// Answers a request of a page.
pub async fn handle(app: &Arc<App>, request: &Value) -> Value {
    *app.settings.seen.lock().unwrap() = Some(Instant::now());
    app.look_around();
    app.ask_anki();
    app.ask_trackers();
    app.ask_advice();
    if let Some(after) = request["after"].as_u64().filter(|_| request["do"] == "get") {
        let mut news = app.settings.revision.subscribe();
        if tokio::time::timeout(Duration::from_secs(20), news.wait_for(|revision| *revision != after)).await.is_err() {
            return json!({});
        }
    }
    let (worker, r) = (app.clone(), request.clone());
    let done = tokio::task::spawn_blocking(move || work(&worker, &r)).await.unwrap_or_else(|e| Err(e.into()));
    let mut answer = json!({});
    match done {
        Ok(_) if request["preview"] == true => return answer,
        Ok(Some(message)) => answer["message"] = message.into(),
        Ok(None) => {}
        Err(e) => answer["error"] = sentence(&format!("{e:#}")).into(),
    }
    // The change may be about Anki, or a key.
    app.ask_anki();
    app.ask_trackers();
    app.ask_advice();
    let worker = app.clone();
    answer["settings"] = tokio::task::spawn_blocking(move || worker.describe_settings()).await.unwrap_or_default();
    answer
}

/// With a capital letter at the start and a full stop at the end. Names of files and programs stay as they are.
fn sentence(text: &str) -> String {
    let text = text.trim();
    let is_name = text.split_whitespace().next().is_some_and(|word| word.trim_end_matches([':', '.', ',']).contains(['.', '-', '/', '_']));
    let mut out: String = if is_name {
        text.into()
    } else {
        text.chars().take(1).flat_map(char::to_uppercase).chain(text.chars().skip(1)).collect()
    };
    if !out.is_empty() && !out.ends_with(['.', '?', '…', ':']) {
        out.push('.');
    }
    out
}

/// Does what a request says. Answers with a message for the user, if there is something to say.
fn work(app: &Arc<App>, r: &Value) -> Result<Option<String>> {
    let id = || r["id"].as_str().context("The request does not say which setting it is about");
    let text = |name: &str| r[name].as_str().unwrap_or_default().trim();
    let kanji = r["kanji"] == true;
    match r["do"].as_str().unwrap_or_default() {
        "get" => {}
        "set" => {
            let id = id()?;
            app.change_config(r["preview"] == true, |facts, text| set(facts, text, id, &r["value"]))?;
        }
        "reset" => {
            let id = id()?;
            app.change_config(false, |facts, text| reset(facts, text, id))?;
        }
        "add" => match id()? {
            "dictionaries.order" => jobs::add_dictionary(app, text("value"))?,
            "audio.sources" => {
                let url = text("value");
                let known = records::known_source(url);
                if known.is_none() {
                    pages::source_address(url)?;
                }
                let source = known.unwrap_or_else(|| {
                    let kind = tokio::runtime::Handle::current().block_on(app.audio.kind(url, app.config().search.language));
                    AudioSource { name: String::new(), url: url.into(), kind, skip_md5: String::new(), languages: Vec::new() }
                });
                let gives_lists = source.kind == SourceType::Json;
                app.change_config(false, |facts, file| records::add_source(&facts.config, file, source))?;
                if gives_lists {
                    return Ok(Some("Added. The address gives a list of recordings".into()));
                }
            }
            "keys.mpv" => app.change_config(false, |facts, file| records::add_command(&facts.config, file, text("value")))?,
            _ => bail!("Nothing can be added there"),
        },
        "remove" => match id()? {
            "dictionaries.order" => {
                jobs::remove_dictionary(app, text("record"))?;
                return Ok(Some(format!("{} was removed", text("record"))));
            }
            "audio.sources" => app.change_config(false, |_, file| records::remove_source(file, text("record")))?,
            "keys.mpv" => app.change_config(false, |facts, file| records::remove_command(&facts.config, file, text("record")))?,
            _ => bail!("Nothing can be removed there"),
        },
        "move" => {
            let to = r["to"].as_u64().context("The request does not say where to")? as usize;
            match id()? {
                "dictionaries.order" => app.change_config(false, |facts, file| records::move_dictionary(facts, file, text("record"), to))?,
                "audio.sources" => app.change_config(false, |_, file| records::move_source(file, text("record"), to))?,
                _ => bail!("Nothing can be moved there"),
            }
        }
        "free-dictionaries" => jobs::free_dictionaries(app)?,
        "ask-anki" => app.ask_anki_again(),
        "send-logs" => app.send_logs_again(),
        "try-audio" => {
            let states = tokio::runtime::Handle::current().block_on(app.audio.check(&app.config().sources(), app.config().search.language));
            let all = states.into_iter().map(|(name, state)| format!("{name}: {state}")).collect::<Vec<_>>().join(". ");
            return Ok(Some(if all.is_empty() { "There are no sources".into() } else { all }));
        }
        "add-profile" => {
            app.change_config(false, |facts, file| records::add_profile(&facts.config, file, text("value")))?;
            return Ok(Some(format!("“{}” is in use now", text("value"))));
        }
        "rename-profile" => app.change_config(false, |facts, file| records::rename_profile(&facts.config, file, text("value")))?,
        "remove-profile" => {
            app.change_config(false, |facts, file| records::remove_profile(&facts.config, file))?;
            return Ok(Some(format!("“{}” is in use now", app.config().anki.profile)));
        }
        "fill-fields" => app.change_config(false, |facts, file| records::fill_fields(facts, file, kanji))?,
        "drop-fields" => app.change_config(false, |facts, file| records::drop_fields(facts, file, kanji))?,
        "open" => jobs::open(app, text("what"))?,
        "check-updates" => updates::check(app, false)?,
        "update" => updates::check(app, true)?,
        "import-memento" => {
            let found = crate::memento::find(None).context("Memento was not found on this computer")?;
            jobs::import_memento(app, found, r["dictionaries"] == true)?;
        }
        "start-over" => {
            return Ok(Some(match updates::start_over(app)? {
                Some(kept) => format!("Everything is back to the default. Your settings from before are in {kept}"),
                None => "Everything is as at the start already".into(),
            }));
        }
        "repair" => {
            updates::copy_prompt(app)?;
            return Ok(Some("The prompt is in the clipboard".into()));
        }
        other => bail!("The program does not know the request “{other}”"),
    }
    Ok(None)
}

fn find<'a>(pages: &'a [pages::Page], id: &str) -> Result<&'a Item> {
    pages::all(pages).find(|i| i.id == id).context("This setting is not there any more. Open the page again")
}

/// The text of the config file with one value changed.
pub fn set(facts: &Facts, text: &str, id: &str, value: &Value) -> Result<String> {
    let pages = pages::describe(facts);
    let item = find(&pages, id)?;
    let value = item.accept(value)?;
    change(facts, text, item, &value)
}

pub fn reset(facts: &Facts, text: &str, id: &str) -> Result<String> {
    let pages = pages::describe(facts);
    let item = find(&pages, id)?;
    change(facts, text, item, item.default.as_ref().with_context(|| format!("“{}” has no default", item.title))?)
}

fn change(facts: &Facts, text: &str, item: &Item, value: &Value) -> Result<String> {
    if item.value.as_ref().is_some_and(|present| same(present, value)) {
        return Ok(text.into());
    }
    let mut edit = Edit::new(text)?;
    let texts = || -> Vec<String> { serde_json::from_value(value.clone()).unwrap_or_default() };
    match &item.form {
        Form::Same => {
            let place = edit::parts(&item.id)?;
            if (item.kind == Kind::Template || item.id.starts_with("anki.shows.")) && item.default.is_none() && value == "" {
                // An empty field needs no line, and neither does a show without a name of its own.
                edit.remove(&place)?;
            } else {
                edit.set(&place, toml_value(value, edit::is_decimal(&place))?)?;
            }
        }
        Form::Keys => {
            let keys = texts();
            let value = match keys.as_slice() {
                [] => "".into(),
                [one] => one.as_str().into(),
                several => toml_edit::Array::from_iter(several.iter().map(String::as_str)).into(),
            };
            edit.set(&edit::parts(&item.id)?, value)?;
        }
        Form::Command => {
            let words = pages::split_command(value.as_str().unwrap_or_default());
            edit.set(&edit::parts(&item.id)?, toml_edit::Array::from_iter(words).into())?;
        }
        Form::Options => options(facts, &mut edit, &texts())?,
        Form::Listed { title, off } => {
            let mut place = edit::parts(&item.id)?;
            place.pop();
            let present = pages::at(&pages::tree(&facts.config), &place.join(".")).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
            let titles: Vec<&str> = facts.dictionaries.iter().map(|d| d.title.as_str()).collect();
            let list = listed(present, &titles, title, value.as_bool().unwrap_or_default() != *off);
            edit.set(&place, toml_edit::Array::from_iter(list).into())?;
        }
        Form::Name => {
            let new = texts().pop().unwrap_or_default();
            if new.is_empty() {
                bail!("A command needs a key. Remove it if you do not want it any more");
            }
            if pages::at(&pages::tree(&facts.config), &edit::name(&["keys", "mpv", &new])).is_some() {
                bail!("Another command has this key already");
            }
            edit.rename(&edit::parts(item.id.trim_start_matches("name:"))?, &new)?;
        }
    }
    Ok(edit.text())
}

fn toml_value(value: &Value, decimal: bool) -> Result<toml_edit::Value> {
    Ok(match value {
        Value::Bool(on) => (*on).into(),
        Value::String(text) => text.as_str().into(),
        Value::Number(n) => match n.as_i64().filter(|_| !decimal) {
            Some(whole) => whole.into(),
            None => n.as_f64().unwrap_or_default().into(),
        },
        Value::Array(list) => toml_edit::Array::from_iter(list.iter().filter_map(Value::as_str)).into(),
        _ => bail!("This kind of value cannot be kept"),
    })
}

/// Options that stay the same keep their line, with its comment and its kind of value.
fn options(facts: &Facts, edit: &mut Edit, lines: &[String]) -> Result<()> {
    let place = |name: &str| ["mpv", "options", name].map(String::from);
    let mut wanted: Vec<(&str, &str)> = Vec::new();
    for line in lines {
        let (name, value) = line.split_once('=').context("An option needs a value")?;
        let (name, value) = (name.trim().trim_start_matches("--"), value.trim());
        if wanted.iter().any(|w| w.0 == name) {
            bail!("The option {name} is there twice");
        }
        wanted.push((name, value));
    }
    let present = &facts.config.mpv.options;
    for name in present.keys().filter(|n| !wanted.iter().any(|w| w.0 == *n)) {
        edit.remove(&place(name))?;
    }
    for (name, value) in wanted {
        let kept = present.get(name).is_some_and(|v| pages::option_text(&serde_json::to_value(v).unwrap_or_default()) == value);
        if !kept {
            edit.set(&place(name), value.into())?;
        }
    }
    Ok(())
}

/// A list of dictionary names with this one in it, or without it.
fn listed(list: Vec<String>, titles: &[&str], title: &str, wanted: bool) -> Vec<String> {
    let (gone, mut new): (Vec<String>, Vec<String>) = list.into_iter().partition(|n| matches(title, n));
    if wanted {
        new.push(short_name(title, titles).into());
        return new;
    }
    // A short name can stand for several. The others stay.
    for other in titles.iter().filter(|t| **t != title) {
        if gone.iter().any(|n| matches(other, n)) && !new.iter().any(|n| matches(other, n)) {
            new.push((*other).into());
        }
    }
    new
}

/// Without the date that many titles end with, so that the next edition of the dictionary goes by the same name.
fn short_name<'a>(title: &'a str, titles: &[&str]) -> &'a str {
    let short = title.rfind(['[', '(', '［', '（']).map_or(title, |at| title[..at].trim_end());
    let alone = titles.iter().filter(|t| matches(t, short)).count() <= 1;
    if matches(title, short) && alone { short } else { title }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DEFAULT, parse};

    fn facts(text: &str) -> Facts {
        let installed = |title: &str, frequencies| Installed { title: title.into(), contents: "3 words".into(), frequencies, language: None, used: true };
        Facts {
            config: Arc::new(parse(text).unwrap().config),
            dictionaries: vec![installed("JMdict [2026-03-29]", false), installed("Made up", true)],
            ..Facts::default()
        }
    }

    fn items(facts: &Facts) -> Vec<Item> {
        pages::all(&pages::describe(facts)).cloned().collect()
    }

    /// The names of all values in the default file.
    fn names(table: &toml::Table, above: &[String]) -> Vec<String> {
        let mut all = Vec::new();
        for (key, value) in table {
            let place = [above, std::slice::from_ref(key)].concat();
            let join = |place: &[String]| edit::name(&place.iter().map(String::as_str).collect::<Vec<_>>());
            match value {
                toml::Value::Table(inside) if !inside.is_empty() => all.extend(names(inside, &place)),
                toml::Value::Array(list) if list.first().is_some_and(toml::Value::is_table) => {
                    for (i, entry) in list.iter().enumerate() {
                        all.extend(names(entry.as_table().unwrap(), &[place.clone(), vec![i.to_string()]].concat()));
                    }
                }
                _ => all.push(join(&place)),
            }
        }
        all
    }

    /// A value that differs from the one it has, if there is one.
    fn another(item: &Item) -> Option<Value> {
        let value = item.value.clone().unwrap();
        Some(match item.kind {
            Kind::Switch => json!(!value.as_bool().unwrap()),
            Kind::Choice => match item.choices.iter().flatten().find(|c| value != json!(c.value)) {
                Some(other) => json!(other.value),
                None if item.free => json!("Something else"),
                None => return None,
            },
            Kind::Number => {
                if same(&item.min, &value) {
                    item.max.clone()
                } else {
                    item.min.clone()
                }
            }
            Kind::Color => json!("#123456"),
            Kind::Key => json!(["Ctrl+F9", "Shift+F9"]),
            Kind::Lines if item.id.ends_with(".languages") && item.id.starts_with("audio.") => json!(["de"]),
            Kind::Lines => json!([if item.id == "mpv.options" { "a=b" } else { "new" }]),
            Kind::Text if item.id.ends_with("url") || item.id == "audio.website" => json!("http://localhost/{term}"),
            Kind::Text if item.id.ends_with("md5") => json!("0123456789abcdef0123456789abcdef"),
            Kind::Text if item.id == "nuvio.path" => json!("flatpak"),
            Kind::Text if item.id == "ocr.command" => json!("ocr --language \"ja jp\""),
            Kind::Text | Kind::Template => json!("something \"new\" with \\ in it"),
            Kind::Records | Kind::Action | Kind::Info => unreachable!("{}", item.id),
        })
    }

    fn editable(facts: &Facts) -> Vec<Item> {
        items(facts).into_iter().filter(|i| !matches!(i.kind, Kind::Records | Kind::Action | Kind::Info)).collect()
    }

    #[test]
    fn every_setting_has_one_item() {
        let facts = facts(DEFAULT);
        let ids: Vec<String> = items(&facts).into_iter().filter(|i| !matches!(i.kind, Kind::Action | Kind::Info)).map(|i| i.id).collect();
        let settings = names(&toml::from_str(DEFAULT).unwrap(), &[]);
        assert!(settings.len() > 140, "{}", settings.len());
        for setting in &settings {
            let count = ids.iter().filter(|id| *id == setting).count();
            // Lists of dictionaries are a switch at each dictionary.
            let switches = ids.iter().filter(|id| id.starts_with(&format!("{setting}."))).count();
            assert!((count, switches) == (1, 0) || (count, switches) == (0, facts.dictionaries.len()), "{setting}: {count} items, {switches} switches");
        }
        for id in &ids {
            assert_eq!(ids.iter().filter(|i| *i == id).count(), 1, "{id} is there twice");
            let inside = |a: &str, b: &str| a == b || a.starts_with(&format!("{b}."));
            assert!(id.ends_with(".skip-md5") || settings.iter().any(|s| inside(id, s) || inside(s, id)), "{id} is not in the default file");
        }
    }

    #[test]
    fn the_present_value_changes_nothing() {
        let own = r##"
[search]
delay = 123   # not a multiple of the step
[popup]
expression-size = 28.5
custom-css = 'C:\my style.css'
[subtitle]
remove = ['a  b', "c"]
[subtitle.primary]
offset = 0.0123456
color = "#abcdef"
[keys]
add-card = ["Ctrl+D", "F8"]
search = ""
[keys.mpv]
"Ctrl+Shift+S" = "screenshot"
"" = "cycle mute"
[mpv.options]
hr-seek = true
cache-secs = 12
[ocr]
command = ["C:\\my programs\\ocr.exe", "--lang", "ja jp"]
[anki]
enabled = true
profile = "My. profile"
[anki.profiles."My. profile".term]
deck = "日本語"
model = "Mine"
[anki.profiles."My. profile".term.fields]
"My.Field one" = "{expression}"
[dictionaries]
order = ["Made up"]
disabled = ["JMdict"]
"##;
        for text in [DEFAULT, own] {
            let facts = facts(text);
            for item in editable(&facts) {
                let value = item.value.as_ref().unwrap();
                assert_eq!(set(&facts, text, &item.id, value).unwrap(), text, "{}", item.id);
            }
        }
        let anki = facts(own);
        let ids: Vec<String> = items(&anki).into_iter().map(|i| i.id).collect();
        assert!(ids.contains(&r#"anki.profiles."My. profile".term.fields."My.Field one""#.to_string()), "{ids:#?}");
    }

    #[test]
    fn a_reset_gives_the_default_back() {
        let before = facts(DEFAULT);
        for item in editable(&before) {
            assert!(!item.changed, "{}", item.id);
            let Some(new) = another(&item) else { continue };
            let changed = set(&before, DEFAULT, &item.id, &new).unwrap_or_else(|e| panic!("{}: {e:#}", item.id));
            let now = facts(&changed);
            assert_ne!(pages::tree(&now.config), pages::tree(&before.config), "{} changed nothing", item.id);
            let more = changed.lines().count() - DEFAULT.lines().count();
            let other = changed.lines().zip(DEFAULT.lines()).filter(|(a, b)| a != b).count();
            let new_line = ["mpv.options", "audio.sources.1.skip-md5"].contains(&item.id.as_str());
            assert_eq!((more, other), if new_line { (1, other) } else { (0, 1) }, "{}", item.id);
            let shown = items(&now).into_iter().find(|i| i.id == item.id).unwrap_or_else(|| panic!("{} is gone", item.id));
            assert!(shown.changed && same(shown.value.as_ref().unwrap(), &new), "{shown:?}");
            let back = reset(&now, &changed, &item.id).unwrap();
            // A line that was not there before stays, without a value.
            assert_eq!(back.replace("skip-md5 = \"\"\n", ""), DEFAULT, "{}", item.id);
        }
    }

    #[test]
    fn a_show_gets_a_name_for_its_tag() {
        let own = DEFAULT.replace("tags = [\"nuvio\"]", "tags = [\"anime::{show}\"]");
        let id = r#"anki.shows."Dr. STONE: New World""#;
        let with = |text: &str, show: &str| Facts { show: show.into(), anki: anki::Anki { tags: vec!["anime::Dr.Stone".into()], ..Default::default() }, ..facts(text) };
        let item = |facts: &Facts| items(facts).into_iter().find(|i| i.id == id);
        assert!(item(&with(&own, "")).is_none() && item(&with(DEFAULT, "Dr. STONE: New World")).is_none());
        let before = with(&own, "Dr. STONE: New World");
        assert!(item(&before).unwrap().note.contains("gets anime::Dr.Stone."), "{:?}", item(&before));
        let named = set(&before, &own, id, &json!("ドクターストーン")).unwrap();
        assert!(parse(&named).unwrap().warnings.is_empty());
        let after = with(&named, "Dr. STONE: New World");
        assert!(item(&after).unwrap().note.contains("gets anime::ドクターストーン."), "{named}");
        // Without a name it is as before.
        assert!(parse(&set(&after, &named, id, &json!("")).unwrap()).unwrap().config.anki.shows.is_empty());
    }

    #[test]
    fn what_is_refused_is_explained() {
        let facts = facts(DEFAULT);
        for (id, value, reason) in [
            ("popup.width", json!(5), "between 240 and 1400 px"),
            ("popup.width", json!("wide"), "needs a number"),
            ("subtitle.primary.size", json!(2), "between 1.5 and 20 %"),
            ("popup.theme", json!("pink"), "Dark, Black, Light"),
            ("popup.accent", json!("blue"), "#FFFFFF"),
            ("popup.accent", json!("#FFFFFF80"), "is not a color"),
            ("subtitle.enabled", json!("yes"), "on or off"),
            ("subtitle.remove", json!(["("]), "not a regular expression"),
            ("keys.add-card", json!(["Ctrl"]), "one more key"),
            ("anki.url", json!("127.0.0.1:8765"), "start with http"),
            ("mpv.options", json!(["fullscreen"]), "hr-seek=yes"),
            ("mpv.options", json!(["a=1", "a=2"]), "twice"),
            ("nuvio.path", json!("/there/is/no/nuvio"), "There is no Nuvio at"),
            ("anki.profiles.default.tags", json!(["two words"]), "space"),
            ("fly.high", json!(true), "not there any more"),
            ("audio.sources", json!([]), "nothing that can be changed"),
        ] {
            let error = format!("{:#}", set(&facts, DEFAULT, id, &value).unwrap_err());
            assert!(error.contains(reason), "{id}: {error}");
        }
    }

    #[test]
    fn numbers_are_as_exact_as_they_are_shown() {
        let facts = facts(DEFAULT);
        let text = set(&facts, DEFAULT, "subtitle.primary.size", &json!(0.05500000000000001 + 0.001)).unwrap();
        assert!(text.contains("size = 0.056 "), "{text}");
        let text = set(&facts, DEFAULT, "media.audio-pad-start", &json!(1)).unwrap();
        assert!(text.contains("audio-pad-start = 1.0 "), "{text}");
    }

    #[test]
    fn names_of_dictionaries() {
        let titles = ["JMdict [2026-03-29]", "JMdict (old)", "Made up"];
        let list = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(listed(list(&["Gone"]), &titles, "Made up", true), ["Gone", "Made up"]);
        // JMdict could be both, so it needs the whole title.
        assert_eq!(listed(vec![], &titles, titles[0], true), [titles[0]]);
        assert_eq!(listed(vec![], &["JMdict [2026-03-29]", "Made up"], titles[0], true), ["JMdict"]);
        assert_eq!(listed(list(&["JMdict", "Gone"]), &titles, titles[0], false), ["Gone", titles[1]]);
    }

    #[test]
    fn commands_in_one_line() {
        for words in [vec!["ocr"], vec![r"C:\my programs\ocr.exe", "--lang", "", "it's", "say \"hi\""], vec![]] {
            let words: Vec<String> = words.into_iter().map(String::from).collect();
            assert_eq!(pages::split_command(&pages::join_command(&words)), words);
        }
    }

    #[test]
    fn the_sources_from_the_start_can_come_back() {
        let back = |text: &str| {
            let all = items(&facts(text));
            all.iter().filter(|i| i.id.starts_with("audio.known.")).map(|i| i.request["value"].as_str().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert!(back(DEFAULT).is_empty());
        let known: Vec<String> = Config::default().audio.sources.into_iter().map(|s| s.url).collect();
        assert_eq!(back("[audio]\nsources = []"), known);
    }

    #[test]
    fn the_same_key_twice() {
        let facts = facts("[keys]\nsearch = \"control+d\"\n[keys.mpv]\n\"Ctrl+D\" = \"screenshot\"");
        let warning = |id: &str| items(&facts).into_iter().find(|i| i.id == id).unwrap().warning;
        assert_eq!(warning("keys.add-card"), "The same key is used for “Search for a word” and “screenshot”.");
        assert_eq!(warning("name:keys.mpv.\"Ctrl+D\""), "The same key is used for “Make a card” and “Search for a word”.");
        assert_eq!(warning("keys.find"), "");
    }

    #[test]
    fn plain_words() {
        for item in items(&facts(DEFAULT)) {
            for text in [&item.title, &item.note, &item.warning, &item.button, &item.confirm] {
                assert!(!text.contains(['—', '!']), "{}: {text}", item.id);
            }
            assert!(item.note.is_empty() || item.note.ends_with(['.', '?']), "{}: {}", item.id, item.note);
            assert!(!item.title.is_empty() && !item.title.ends_with('.'), "{}: {}", item.id, item.title);
        }
        assert_eq!(sentence("cards are off"), "Cards are off.");
        assert_eq!(sentence("config.toml: \"a.b\" is not a setting"), "config.toml: \"a.b\" is not a setting.");
        assert_eq!(sentence("Nuvigo 0.1.3 is out"), "Nuvigo 0.1.3 is out.");
    }
}
