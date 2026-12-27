//! What a page starts that takes a while: adding dictionaries and taking over from Memento. The
//! pages show how far it is, and in the end what came of it.

use crate::app::App;
use crate::dict::free;
use crate::memento;
use crate::requests::open_file;
use crate::tracking::services;
use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long the pages show what came of a job.
const REMEMBERED: Duration = Duration::from_secs(600);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Job {
    pub id: String,
    pub title: String,
    /// From 0 to 1, if it is known.
    pub progress: Option<f64>,
}

/// What came of a job.
pub struct Ended {
    job: String,
    pub level: &'static str,
    pub text: String,
    at: Instant,
}

impl Ended {
    pub fn is_news(&self) -> bool {
        self.at.elapsed() < REMEMBERED
    }
}

/// A job that is shown until this is dropped.
pub struct Running {
    app: Arc<App>,
    id: String,
    told: Mutex<Instant>,
}

impl App {
    pub fn begin(self: &Arc<Self>, id: &str, title: &str) -> Result<Running> {
        {
            let mut jobs = self.settings.jobs.lock().unwrap();
            if jobs.iter().any(|j| j.id == id) {
                bail!("This is under way already");
            }
            jobs.push(Job { id: id.into(), title: title.into(), progress: None });
            self.settings.ended.lock().unwrap().retain(|e| e.job != id);
        }
        self.settings_changed();
        Ok(Running { app: self.clone(), id: id.into(), told: Mutex::new(Instant::now()) })
    }
}

impl Running {
    /// Shows how far it is. The texts are the ones of the command line, like "JMdict: words 3/25" or "Downloading JMdict: 40 %".
    pub fn say(&self, text: &str) {
        crate::log!("{text}");
        let (title, progress) = split_progress(text);
        if let Some(job) = self.app.settings.jobs.lock().unwrap().iter_mut().find(|j| j.id == self.id) {
            (job.title, job.progress) = (title.into(), progress);
        }
        let mut told = self.told.lock().unwrap();
        if told.elapsed() > Duration::from_millis(400) {
            *told = Instant::now();
            drop(told);
            self.app.settings_changed();
        }
    }

    /// The end of it. The player says it too, if a video is open.
    pub fn end(self, result: Result<String>) {
        let (level, text) = match result {
            Ok(text) => ("info", text),
            Err(e) => {
                crate::log!("{}: {e:#}", self.id);
                ("error", reason(&e))
            }
        };
        if self.app.player().is_some() {
            self.app.toast(level, &text);
        } else {
            crate::log!("{level}: {text}");
        }
        self.app.settings.ended.lock().unwrap().push(Ended { job: self.id.clone(), level, text, at: Instant::now() });
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.app.settings.jobs.lock().unwrap().retain(|j| j.id != self.id);
        self.app.settings_changed();
    }
}

/// Why something failed, without what only programmers understand.
pub fn reason(error: &anyhow::Error) -> String {
    if let Some(e) = error.chain().find_map(|e| e.downcast_ref::<reqwest::Error>()).filter(|e| e.is_connect() || e.is_timeout()) {
        let site = e.url().and_then(|u| u.host_str().map(String::from)).unwrap_or_else(|| "the site".into());
        return format!("{site} does not answer. Check your connection to the internet and try again");
    }
    let known = error.chain().take_while(|e| e.downcast_ref::<zip::result::ZipError>().is_none());
    known.map(ToString::to_string).collect::<Vec<_>>().join(": ")
}

/// The words, and how much of it is done.
fn split_progress(text: &str) -> (&str, Option<f64>) {
    let number = |t: &str| t.trim().parse::<f64>().ok();
    let found = match text.strip_suffix('%') {
        Some(rest) => rest.trim_end().rsplit_once(' ').and_then(|(words, n)| Some((words, number(n)? / 100.0))),
        None => text.rsplit_once(' ').and_then(|(words, part)| {
            let (done, all) = part.split_once('/')?;
            Some((words, number(done)? / number(all).filter(|n| *n > 0.0)?))
        }),
    };
    found.map_or((text, None), |(words, part)| (words.trim_end_matches(':'), Some(part.clamp(0.0, 1.0))))
}

/// The free ones for the language that is learned.
pub fn free_dictionaries(app: &Arc<App>) -> Result<()> {
    let config = app.config();
    let offer = free::starter(config.search.language, &config.dictionaries.explained_in);
    let job = app.begin("free-dictionaries", &format!("Downloading {}", offer.title))?;
    let app = app.clone();
    tokio::spawn(async move {
        let got = free::get(&app.http, &app.paths, &offer.names, &|text: String| job.say(&text)).await;
        renew(&app).await;
        job.end(got.map(|titles| format!("{} {} ready", titles.join(" and "), if titles.len() == 1 { "is" } else { "are" })));
    });
    Ok(())
}

pub fn add_dictionary(app: &Arc<App>, path: &str) -> Result<()> {
    // Copied paths often come in quotes.
    let path = path.trim().trim_matches(['"', '\'']);
    if path.is_empty() {
        bail!("Type the path of a .zip file first");
    }
    let file = crate::app::expand(path);
    if !file.is_file() {
        bail!("There is no file at {}. Give the whole path of a .zip file", file.display());
    }
    if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        bail!("{} is not a .zip file. Yomitan dictionaries come as one", file.file_name().unwrap_or_default().display());
    }
    let name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let job = app.begin(&format!("add {}", file.display()), &format!("Adding {name}"))?;
    let app = app.clone();
    tokio::task::spawn_blocking(move || {
        let added = app.add_archive(&file, &|text| job.say(text));
        app.send_config();
        job.end(added.map(|title| format!("{title} is ready")).with_context(|| format!("{name} was not added")));
    });
    Ok(())
}

/// Takes the file of a dictionary away. Its place in the settings stays, in case it comes back.
pub fn remove_dictionary(app: &Arc<App>, title: &str) -> Result<()> {
    let path: PathBuf = {
        let all = app.library.all();
        all.iter().find(|d| d.title() == title).with_context(|| format!("“{title}” is not there any more"))?.path.clone()
    };
    app.library.forget(title);
    // Windows does not delete a file that is open, and a search may still be going on in it.
    let mut result = std::fs::remove_file(&path);
    for _ in 0..20 {
        if result.is_ok() || !path.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        result = std::fs::remove_file(&path);
    }
    if path.exists() {
        app.reload_dictionaries();
        result.with_context(|| format!("{title} could not be removed"))?;
    }
    app.send_config();
    Ok(())
}

/// Takes over the settings of Memento, and its dictionaries if they are wanted too.
pub fn import_memento(app: &Arc<App>, found: memento::Memento, dictionaries: bool) -> Result<()> {
    let job = app.begin("memento", "Reading the settings of Memento")?;
    let app = app.clone();
    tokio::task::spawn_blocking(move || {
        let work = || -> Result<String> {
            let list = if dictionaries { found.import_dictionaries(&app.paths, &|text| job.say(text))? } else { None };
            app.reload_dictionaries();
            let taken = {
                let _one = app.changing();
                found.import_settings(&app.paths, list.as_deref())?
            };
            for (level, text) in app.read_config() {
                app.tell(level, text);
            }
            let kept = taken
                .kept
                .map_or(String::new(), |file| format!(" Your settings from before are in {}.", crate::log::without_home(&file.display().to_string())));
            let notes: String = taken.notes.iter().map(|n| format!(" {n}.")).collect();
            Ok(match list {
                Some(list) => format!("The settings and {} dictionaries of Memento are here now.{kept}{notes}", list.len()),
                None => format!("The settings of Memento are here now.{kept}{notes}"),
            })
        };
        let result = work();
        app.send_config();
        job.end(result);
    });
    Ok(())
}

pub fn open(app: &App, what: &str) -> Result<()> {
    match what {
        "nihongotracker" => return open_file(services::KEY_PAGE),
        "anilist" => return open_file(app.anilist_page()?),
        "jiten" => return open_file(crate::advice::KEY_PAGE),
        _ => {}
    }
    open_file(match what {
        "config" => app.paths.config_file(),
        "dictionaries" => app.paths.inbox(),
        "log" => app.paths.data.join("log.txt"),
        _ => bail!("There is nothing to open"),
    })
}

/// Dictionaries were added, so they are opened and the pages told.
async fn renew(app: &Arc<App>) {
    let worker = app.clone();
    let _ = tokio::task::spawn_blocking(move || worker.reload_dictionaries()).await;
    app.send_config();
}

#[cfg(test)]
mod tests {
    use super::split_progress;

    #[test]
    fn progress_in_words() {
        assert_eq!(split_progress("Downloading JMdict_english: 40 %"), ("Downloading JMdict_english", Some(0.4)));
        assert_eq!(split_progress("JMdict [2026]: words 5/25"), ("JMdict [2026]: words", Some(0.2)));
        assert_eq!(split_progress("words 60 %"), ("words", Some(0.6)));
        for text in ["JMdict: sorting", "Added 1/", "100 %"] {
            assert_eq!(split_progress(text), (text, None));
        }
    }
}
