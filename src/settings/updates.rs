//! Versions: which ones run, what is known about newer ones, and starting over with the settings.

use super::{item, jobs, records};
use crate::app::App;
use crate::config::{self, Config, UpdateMode};
use crate::flags;
use crate::nuvio::{State, Version};
use crate::update::{self, Outcome};
use crate::{install, log};
use anyhow::{Context, Result, bail};
use std::sync::Arc;

pub const JOB: &str = "updates";

/// What the page about versions shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Versions {
    /// The Nuvio that is running, and where it is.
    pub nuvio: String,
    pub place: String,
    /// What was found out when newer versions were last looked for, for nuvio-memento and for Nuvio.
    pub news: [Option<(String, Option<item::State>)>; 2],
    /// Newer versions that can be fetched now.
    pub offers: Vec<String>,
    /// When that was, in words.
    pub checked: String,
    /// The newest Nuvio that the study tools do not work in, and what that means.
    pub broken: Option<(String, String)>,
    /// For developers: every Nuvio with raised flags, with their names.
    pub flags: Vec<String>,
}

/// What the last look for newer versions found.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub own: Option<Outcome>,
    pub nuvio: Option<Outcome>,
}

/// What a text about flags was made from, so that it is only made again when that changes. It looks for every Nuvio
/// on this computer, which takes a while.
type Reasons = (String, String, bool, UpdateMode);

#[derive(Default)]
pub struct Known {
    found: Found,
    notice: Option<(Reasons, String)>,
}

impl App {
    pub fn found_versions(&self) -> Found {
        self.settings.versions.lock().unwrap().found.clone()
    }

    pub fn keep_found(&self, found: Found) {
        self.settings.versions.lock().unwrap().found = found;
        self.settings_changed();
    }

    pub(super) fn versions(&self, config: &Config) -> Versions {
        let state = State::load(&self.paths);
        let found = self.found_versions();
        let (own_copy, chosen) = (install::is_installed_copy(), !config.nuvio.path.trim().is_empty());
        let mut offers = Vec::new();
        let own = found.own.as_ref().map(|outcome| {
            if let (Outcome::Available(tag), true) = (outcome, own_copy) {
                offers.push(format!("nuvio-memento {tag}"));
            }
            let instead = (!own_copy).then(|| format!("Get it from {}/releases", env!("CARGO_PKG_REPOSITORY")));
            in_words(outcome, instead)
        });
        let nuvio = found.nuvio.as_ref().map(|outcome| {
            let instead = if self.nuvio.is_flatpak() {
                Some("Flatpak updates this one".to_string())
            } else {
                chosen.then(|| "It is not fetched from here while the path of your Nuvio is set below".into())
            };
            if let (Outcome::Available(tag), None) = (outcome, &instead) {
                offers.push(format!("Nuvio {tag}"));
            }
            in_words(outcome, instead)
        });
        let raised = state.flags.iter().filter(|(_, flags)| !flags.is_empty());
        Versions {
            nuvio: self.nuvio.version.to_string(),
            place: log::without_home(&self.nuvio.place()),
            news: [own, nuvio],
            offers,
            checked: ago(update::now(), state.checked),
            broken: self.broken(&state, config),
            flags: if config.develops() {
                raised.map(|(version, flags)| format!("Nuvio {version}: {}", flags::names(flags))).collect()
            } else {
                Vec::new()
            },
        }
    }

    fn broken(&self, state: &State, config: &Config) -> Option<(String, String)> {
        let version = state.to_repair()?;
        let reasons = (version.clone(), config.nuvio.path.clone(), config.develops(), config.updates.app);
        let known = self.settings.versions.lock().unwrap().notice.clone();
        if let Some((_, text)) = known.filter(|k| k.0 == reasons) {
            return Some((version, text));
        }
        let text = flags::notice(&self.paths, &Version::released(&version));
        self.settings.versions.lock().unwrap().notice = Some((reasons, text.clone()));
        Some((version, text))
    }
}

fn in_words(outcome: &Outcome, instead: Option<String>) -> (String, Option<item::State>) {
    match outcome {
        Outcome::Current => ("This is the newest version.".into(), Some(item::State::Ok)),
        Outcome::Available(tag) => (instead.map_or(format!("{tag} is out."), |instead| format!("{tag} is out. {instead}.")), None),
        Outcome::Ready(tag) => (format!("{tag} is ready and will be used from the next start."), Some(item::State::Ok)),
        Outcome::Waiting(tag) => (format!("{tag} is out. It is used once nuvio-memento has been checked with it."), None),
        // It has a line of its own.
        Outcome::Flagged(..) => (String::new(), None),
    }
}

/// How long ago something was, both in seconds since 1970.
fn ago(now: u64, then: u64) -> String {
    let some = |n: u64, unit: &str| if n == 1 { format!("1 {unit} ago") } else { format!("{n} {unit}s ago") };
    match now.saturating_sub(then) {
        _ if then == 0 => "Not yet".into(),
        ..60 => "Just now".into(),
        s @ ..3600 => some(s / 60, "minute"),
        s @ ..86_400 => some(s / 3600, "hour"),
        s => some(s / 86_400, "day"),
    }
}

/// Looks for newer versions. With `fetch` they are downloaded whatever the settings say, because somebody asked for it.
pub fn check(app: &Arc<App>, fetch: bool) -> Result<()> {
    let job = app.begin(JOB, "Looking for new versions")?;
    let app = app.clone();
    tokio::spawn(async move {
        let updates = app.config().updates.clone();
        let mode = |set: UpdateMode| match set {
            _ if fetch => UpdateMode::Auto,
            // Asking is not the same as wanting to have it.
            UpdateMode::Off => UpdateMode::Notify,
            other => other,
        };
        let (own, nuvio) = update::look(&app, mode(updates.app), mode(updates.nuvio), &|text| job.say(&text)).await;
        let mut failed = false;
        let mut texts = Vec::new();
        for (name, outcome) in [("nuvio-memento", own), ("Nuvio", nuvio)] {
            match outcome {
                // The notice about it stands right there, and says what that means.
                Some(Ok(Outcome::Flagged(version, _))) => texts.push(format!("{name} {version} is not supported yet")),
                Some(Ok(outcome)) => texts.push(outcome.tell(&app.paths, name)),
                Some(Err(e)) => {
                    failed = true;
                    texts.push(format!("{name} was not updated: {}", jobs::reason(&e)));
                }
                None => {}
            }
        }
        let text = texts.join(". ");
        job.end(if failed { Err(anyhow::anyhow!(text)) } else { Ok(text) });
    });
    Ok(())
}

/// Puts the prompt for an AI agent in the clipboard. Only developers get here.
pub fn copy_prompt(app: &App) -> Result<()> {
    let config = app.config();
    if !config.develops() {
        bail!("This is for developers of nuvio-memento");
    }
    let repair = flags::repair(&app.paths, &config.nuvio.path, false, "")?.context("no flag is raised any more")?;
    app.copy(&repair.prompt())
}

/// Everything as in the default file, also when the file has mistakes. Answers with where the old one is, if it was different.
pub fn start_over(app: &App) -> Result<Option<String>> {
    let _one = app.changing();
    let file = app.paths.config_file();
    // As it is: a file in another encoding cannot be read as text, and has to be kept all the same.
    let before = match std::fs::read(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        before => before.context("The settings file cannot be read, so nothing was changed")?,
    };
    let text = records::all_defaults(&String::from_utf8_lossy(&before));
    if before == text.as_bytes() {
        return Ok(None);
    }
    let kept = config::keep(&file, "before-reset", &before).context("The old settings cannot be kept in a file next to them, so nothing was changed")?;
    let loaded = config::parse(&text)?;
    config::write_atomic(&file, text.as_bytes()).with_context(|| format!("The settings file cannot be written: {}", file.display()))?;
    app.use_config(loaded);
    Ok(Some(log::without_home(&kept.display().to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_in_words() {
        for (then, words) in
            [(0, "Not yet"), (100_000, "Just now"), (99_930, "1 minute ago"), (90_000, "2 hours ago"), (10_000, "1 day ago"), (200_000, "Just now")]
        {
            assert_eq!(ago(100_000, then), words);
        }
        assert_eq!(in_words(&Outcome::Available("0.1.3".into()), Some("Get it".into())).0, "0.1.3 is out. Get it.");
    }
}
