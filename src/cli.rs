//! The command line.

use crate::flags::{self, Flag};
use crate::nuvio::{self, State, Version};
use crate::paths::Paths;
use crate::update::{self, Outcome};
use crate::{anki, app, config, desktop, dict, install, launch, log, memento, requests};
use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

/// Japanese study tools for the Nuvio desktop player
#[derive(Parser)]
#[command(name = "nuvio-memento", version, max_term_width = 100)]
struct Cli {
    #[command(subcommand)]
    task: Option<Task>,
}

#[derive(Subcommand)]
enum Task {
    /// Start Nuvio with the study tools
    Run {
        /// Passed on to Nuvio
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        arguments: Vec<String>,
    },
    /// Install for this user: Nuvio in the menu then starts with the study tools
    Install,
    /// Undo the installation. Settings and dictionaries stay
    Uninstall {
        /// Remove settings, dictionaries and downloaded versions of Nuvio too
        #[arg(long)]
        everything: bool,
    },
    /// Update Nuvio and nuvio-memento now
    Update {
        /// Only tell whether there is something new
        #[arg(long)]
        check: bool,
    },
    /// Check that everything is set up well
    Doctor,
    /// For developers, after a change in Nuvio: write the prompt for an AI agent that repairs the study tools
    #[command(hide = true)]
    Repair {
        /// What is wrong, in your own words, if no flag was raised
        problem: Vec<String>,
        /// Look at this copy of Nuvio
        #[arg(long, value_name = "PATH")]
        nuvio: Option<PathBuf>,
        /// Only list the raised flags, and fail if the study tools cannot work
        #[arg(long)]
        check: bool,
    },
    /// Add, list and remove dictionaries
    Dict {
        #[command(subcommand)]
        task: DictTask,
    },
    /// Take over the settings, Anki profiles and dictionaries of Memento
    ImportMemento {
        /// Memento's folder, if it is not in the usual place
        folder: Option<PathBuf>,
        /// Leave the dictionaries out
        #[arg(long)]
        no_dictionaries: bool,
    },
    /// Find, check or open the settings file
    Config {
        #[command(subcommand)]
        task: ConfigTask,
    },
}

#[derive(Subcommand)]
enum DictTask {
    /// Add Yomitan dictionaries (.zip)
    Add {
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Show the installed dictionaries
    List,
    /// Remove dictionaries by name
    Remove {
        #[arg(required = true)]
        names: Vec<String>,
    },
    /// Download free dictionaries: JMdict and KANJIDIC, or the ones named
    Get { names: Vec<String> },
}

#[derive(Subcommand)]
enum ConfigTask {
    /// Print where the settings file is
    Path,
    /// Look for mistakes
    Check,
    /// Open the settings file in your editor
    Open,
    /// Start again with the default settings. The old file is kept
    Reset,
}

pub fn main() -> ExitCode {
    let first = std::env::args().nth(1);
    // Started from a menu there is no terminal, and on Windows none is wanted either.
    let quiet = first.as_deref() == Some("run") || (first.is_none() && install::is_installed_copy());
    let own_window = window::open(!quiet);
    let cli = Cli::try_parse();
    // A double click on the downloaded file opens a window on Windows. Elsewhere nobody sees what it prints.
    let installs = cfg!(not(windows)) && matches!(cli, Ok(Cli { task: None | Some(Task::Install) }));
    let unseen = (quiet || installs) && !desktop::has_terminal();
    let result = cli.map_err(anyhow::Error::from).and_then(|cli| work(cli.task));
    let code = match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => match e.downcast_ref::<clap::Error>() {
            Some(usage) => {
                let _ = usage.print();
                ExitCode::from(usage.exit_code() as u8)
            }
            None => {
                if unseen {
                    desktop::fail(&format!("{e:#}"))
                } else {
                    eprintln!("Error: {e:#}")
                }
                ExitCode::FAILURE
            }
        },
    };
    if own_window {
        println!("\nPress Enter to close this window.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    code
}

fn work(task: Option<Task>) -> Result<()> {
    let paths = Paths::find()?;
    paths.create()?;
    match task {
        Some(Task::Run { arguments }) => run(&paths, &arguments),
        None if install::is_installed_copy() => run(&paths, &[]),
        None | Some(Task::Install) => set_up(&paths),
        Some(Task::Uninstall { everything }) => {
            install::uninstall(&paths, everything)?;
            desktop::done("Uninstalled. Nuvio starts as before.");
            if !everything {
                println!("Settings:     {}\nDictionaries: {}", paths.config.display(), paths.data.display());
            }
            Ok(())
        }
        Some(Task::Update { check }) => update(&paths, check),
        Some(Task::Doctor) => doctor(&paths),
        Some(Task::Repair { problem, nuvio, check }) => repair(&paths, &problem.join(" "), nuvio, check),
        Some(Task::Dict { task }) => dictionaries(&paths, task),
        Some(Task::ImportMemento { folder, no_dictionaries }) => import_memento(&paths, folder, !no_dictionaries),
        Some(Task::Config { task }) => settings(&paths, task),
    }
}

/// One line that is written over again and again.
fn progress(text: &str) {
    if desktop::has_terminal() {
        print!("\r\x1b[K{text}");
        let _ = std::io::stdout().flush();
    } else {
        println!("{text}");
    }
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Runtime::new()?)
}

fn load(paths: &Paths) -> config::Config {
    config::load(&paths.config_file()).map(|l| l.config).unwrap_or_default()
}

// ---- Starting ----

fn run(paths: &Paths, arguments: &[String]) -> Result<()> {
    log::keep(&paths.data.join("log.txt"));
    install::clean();
    install::refresh(paths);
    config::ensure(&paths.config_file())?;
    let runtime = runtime()?;
    let mut downloaded = false;
    let mut crashed: Option<Version> = None;
    loop {
        let settings = load(paths);
        let copies = nuvio::find(paths, &settings.nuvio.path);
        let Some(nuvio) = copies.first() else {
            if !settings.nuvio.path.trim().is_empty() {
                bail!("There is no Nuvio at {}. Change nuvio.path in {}", settings.nuvio.path, paths.config_file().display());
            }
            if std::mem::replace(&mut downloaded, true) {
                bail!("Nuvio could not be started");
            }
            desktop::notify("Nuvio is not on this computer yet. It is being downloaded and starts by itself");
            runtime.block_on(get_nuvio(paths, &|text| crate::log!("{text}")))?;
            install::refresh(paths);
            continue;
        };
        crate::log!("{}", nuvio.describe());
        let version = nuvio.version.clone();
        let state = State::load(paths);
        let proven = state.works.as_ref() == Some(&version);
        if state.is_broken(&version) {
            // No copy works. The user was told, but that may be long ago.
            if update::now().saturating_sub(state.told) > 7 * 86_400 {
                flags::tell(paths, &version, None);
            }
        } else if !proven {
            // New here, for example after an update by a package manager.
            let found = nuvio.look(paths);
            if flags::keep(paths, &version, &found) {
                flags::tell(paths, &version, None);
                continue;
            }
        }
        let tools = !state.flags.get(&version.to_string()).is_some_and(|f| f.iter().any(|f| f.name == "start"));
        let ended = runtime.block_on(launch::run(paths, nuvio, arguments, tools, crashed.as_ref() == Some(&version)))?;
        if ended.worked {
            update::tidy(paths, &version);
        } else if !ended.success && !proven && tools && ended.lasted < Duration::from_secs(10) {
            // Once can have many reasons. Twice is a flag, and then another copy or Nuvio on its own is started.
            let again = crashed.replace(version.clone()) == Some(version.clone());
            let reason = ended.reason.map_or(String::new(), |r| format!(": {r}"));
            // With no other copy, the next start is without the tools.
            if again && flags::keep(paths, &version, &[Flag::new("start", format!("it ended after {:.1} s, twice{reason}", ended.lasted.as_secs_f64()))]) {
                flags::tell(paths, &version, None);
            }
            continue;
        } else if !ended.success && !tools && ended.lasted < Duration::from_secs(10) {
            // It does not start on its own either, so the tools are not the reason.
            State::change(paths, |s| {
                s.flags.remove(&version.to_string());
            });
            bail!("Nuvio {version} closes right after the start, also without nuvio-memento. In a terminal it may say why: {}", nuvio.place());
        }
        return Ok(());
    }
}

async fn get_nuvio(paths: &Paths, say: update::Say<'_>) -> Result<()> {
    match update::update_nuvio(&app::http_client(), paths, "", config::UpdateMode::Auto, load(paths).develops(), say).await? {
        Outcome::Ready(_) => Ok(()),
        Outcome::Flagged(version, _) => bail!("{}", flags::notice(paths, &version)),
        Outcome::Waiting(tag) => bail!("nuvio-memento does not work with Nuvio {tag} yet"),
        _ => bail!("Nuvio has no download for this system"),
    }
}

fn set_up(paths: &Paths) -> Result<()> {
    config::ensure(&paths.config_file())?;
    if nuvio::find(paths, &load(paths).nuvio.path).is_empty() {
        println!("Nuvio is not on this computer yet, so it is downloaded too.");
        let got = runtime()?.block_on(get_nuvio(paths, &|text| progress(&text)));
        println!();
        if let Err(e) = got {
            println!("That did not work now: {e:#}.\nIt is tried again when you start Nuvio.\n");
        }
    }
    let next = install::install(paths)?;
    desktop::done(&format!("Installed. {next}."));
    println!("Settings:     {}", paths.config_file().display());
    println!("Dictionaries: {}", paths.inbox().display());
    if dict::store::open_all(&paths.dictionaries()).is_empty() {
        println!("\nPoint at a word in the subtitles, and the player offers JMdict and KANJIDIC.");
        println!("Your own Yomitan dictionaries go into the folder above, as .zip files.");
        if memento::find(None).is_some() {
            let program = install::program();
            let on_path = std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|f| Some(f.as_path()) == program.parent()));
            let command = if on_path { "nuvio-memento".into() } else { format!("\"{}\"", program.display()) };
            println!("\nYou have Memento. This takes over its settings, Anki profiles and dictionaries:\n  {command} import-memento");
        }
    }
    Ok(())
}

fn update(paths: &Paths, check: bool) -> Result<()> {
    let settings = load(paths);
    let mode = if check { config::UpdateMode::Notify } else { config::UpdateMode::Auto };
    let http = app::http_client();
    let say = |text: String| progress(&text);
    let show = |name: &str, outcome: Result<Outcome>| {
        progress("");
        match outcome {
            Ok(Outcome::Current) => println!("{name} is up to date"),
            Ok(Outcome::Available(tag)) => println!("{name} {tag} is out"),
            Ok(Outcome::Ready(tag)) => println!("{name} {tag} is ready and will be used from the next start"),
            Ok(Outcome::Waiting(tag)) => println!("{name} {tag} is out. It is used once nuvio-memento has been checked with it"),
            Ok(Outcome::Flagged(version, raised)) => {
                println!("{}", flags::notice(paths, &version));
                if settings.develops() {
                    println!("Flags: {}\nThe prompt: nuvio-memento repair", flags::names(&raised));
                }
            }
            Err(e) => {
                println!("{name} was not updated: {e:#}");
                return false;
            }
        }
        true
    };
    let fine = runtime()?.block_on(async {
        // First itself: the new version may already follow a Nuvio that this one does not.
        let own = show("nuvio-memento", update::update_self(&http, mode, &say).await);
        let nuvio = show("Nuvio", update::update_nuvio(&http, paths, &settings.nuvio.path, mode, settings.develops(), &say).await);
        own && nuvio
    });
    if !fine {
        bail!("not everything could be updated");
    }
    Ok(())
}

// ---- Repairing ----

fn repair(paths: &Paths, problem: &str, nuvio: Option<PathBuf>, check: bool) -> Result<()> {
    if !load(paths).develops() {
        bail!("This is for developers of nuvio-memento. {}/blob/main/AGENTS.md tells how to turn it on", env!("CARGO_PKG_REPOSITORY"));
    }
    let chosen = nuvio.as_ref().map_or_else(|| load(paths).nuvio.path, |p| p.to_string_lossy().into_owned());
    let Some(repair) = flags::repair(paths, &chosen, nuvio.is_some(), problem)? else {
        println!("No flag is raised. If something is wrong all the same, say what: nuvio-memento repair \"the popup stays empty\"");
        return Ok(());
    };
    let vital = repair.flags.iter().any(Flag::vital);
    if check {
        println!("Nuvio {}", repair.version);
        for flag in &repair.flags {
            println!("  {}{}: {}", flag.name, if flag.vital() { " (vital)" } else { "" }, flag.found);
        }
        if vital {
            bail!("the study tools cannot work in Nuvio {}", repair.version);
        }
        return Ok(());
    }
    if !desktop::has_terminal() {
        // For claude "$(nuvio-memento repair)".
        print!("{}", repair.prompt());
        return Ok(());
    }
    let file = repair.hand_over(paths)?;
    if !repair.flags.is_empty() {
        println!("Flags raised in Nuvio {}: {}", repair.version, flags::names(&repair.flags));
    }
    println!("The prompt for an AI agent is in the clipboard, and in {}", file.display());
    println!("Paste it to one that can edit code, like Claude Code or Codex. Or start it right here:\n");
    println!("  claude \"$(nuvio-memento repair)\"");
    Ok(())
}

// ---- Dictionaries ----

fn dictionaries(paths: &Paths, task: DictTask) -> Result<()> {
    match task {
        DictTask::Add { files } => {
            for file in files {
                let title = app::add_archive(paths, &file, &|text| progress(text)).with_context(|| file.display().to_string())?;
                progress("");
                println!("Added {title}");
            }
        }
        DictTask::Get { names } => {
            let names = if names.is_empty() { dict::free::STARTER.map(String::from).to_vec() } else { names };
            let say = |text: String| if text.starts_with("Added") { println!("\r\x1b[K{text}") } else { progress(&text) };
            runtime()?.block_on(dict::free::get(&app::http_client(), paths, &names, &say))?;
        }
        DictTask::List => {
            let settings = load(paths);
            let all = dict::store::open_all(&paths.dictionaries());
            if all.is_empty() {
                println!("There are none yet. `nuvio-memento dict get` downloads JMdict and KANJIDIC.");
            }
            for d in all {
                let off = settings.dictionaries.disabled.iter().any(|n| dict::store::matches(d.title(), n));
                let count = [(d.info.terms, "words"), (d.info.kanji, "kanji"), (d.info.meta, "frequencies and accents")];
                let count: Vec<String> = count.iter().filter(|c| c.0 > 0).map(|(n, what)| format!("{n} {what}")).collect();
                println!("{}{}  ({})", d.title(), if off { "  [off]" } else { "" }, count.join(", "));
            }
        }
        DictTask::Remove { names } => {
            // Only names and places: Windows does not remove a file that is open.
            let all: Vec<_> = dict::store::open_all(&paths.dictionaries()).into_iter().map(|d| (d.info.title.clone(), d.path.clone())).collect();
            for name in names {
                let found: Vec<_> = all.iter().filter(|(title, _)| dict::store::matches(title, &name)).collect();
                match found.as_slice() {
                    [(title, path)] => {
                        std::fs::remove_file(path).with_context(|| format!("{title} could not be removed"))?;
                        println!("Removed {title}");
                    }
                    [] => bail!("there is no dictionary called \"{name}\""),
                    several => bail!("\"{name}\" could be any of: {}", several.iter().map(|(title, _)| title.as_str()).collect::<Vec<_>>().join(", ")),
                }
            }
        }
    }
    Ok(())
}

fn import_memento(paths: &Paths, folder: Option<PathBuf>, dictionaries: bool) -> Result<()> {
    let found = memento::find(folder.as_deref()).context("Memento's settings were not found. Add its folder to the command")?;
    println!("Reading {}", found.describe());
    let file = paths.config_file();
    config::ensure(&file)?;
    let before = std::fs::read_to_string(&file)?;
    let (mut text, notes) = memento::convert(&found, &before)?;
    if dictionaries && found.dictionaries().is_file() {
        let list = dict::import::memento(&found.dictionaries(), &paths.dictionaries(), &|text| progress(text))?;
        progress("");
        let off: toml_edit::Array = list.iter().filter(|d| !d.enabled).map(|d| d.title.as_str()).collect();
        println!("Dictionaries: {}, {} of them off", list.len(), off.len());
        text = config::set_in(&text, "dictionaries.disabled", off.into())?;
    }
    config::parse(&text)?;
    if before != config::DEFAULT && before != text {
        let kept = file.with_extension("before-import.toml");
        std::fs::write(&kept, before)?;
        println!("Your settings from before are in {}", kept.display());
    }
    config::write_atomic(&file, text.as_bytes())?;
    println!("Settings: {}", file.display());
    for note in notes {
        println!("{note}");
    }
    Ok(())
}

// ---- Settings ----

fn settings(paths: &Paths, task: ConfigTask) -> Result<()> {
    let file = paths.config_file();
    config::ensure(&file)?;
    match task {
        ConfigTask::Path => println!("{}", file.display()),
        ConfigTask::Check => {
            let loaded = config::load(&file)?;
            for warning in &loaded.warnings {
                println!("{warning}");
            }
            if loaded.warnings.is_empty() {
                println!("{} is fine", file.display());
            }
        }
        ConfigTask::Open => requests::open_file(&file)?,
        ConfigTask::Reset => {
            let old = file.with_extension("old.toml");
            std::fs::rename(&file, &old)?;
            config::ensure(&file)?;
            println!("The old settings are in {}", old.display());
        }
    }
    Ok(())
}

// ---- Doctor ----

fn doctor(paths: &Paths) -> Result<()> {
    log::quiet();
    let row = |name: &str, text: String| println!("{name:<13} {text}");
    let more = |text: String| println!("{:<13} {text}", "");
    row("Version", format!("{} {}", env!("CARGO_PKG_VERSION"), if install::is_installed_copy() { "" } else { "(not the installed copy)" }));
    config::ensure(&paths.config_file())?;
    row("Settings", paths.config_file().display().to_string());
    let settings = match config::load(&paths.config_file()) {
        Ok(loaded) => {
            loaded.warnings.iter().for_each(|w| more(w.clone()));
            loaded.config
        }
        Err(e) => {
            more(format!("not used, there is a mistake: {e:#}"));
            config::Config::default()
        }
    };
    let mut raised = State::load(paths).flags;
    let copies = nuvio::find(paths, &settings.nuvio.path);
    for (i, copy) in copies.iter().enumerate() {
        let text = copy.describe().trim_start_matches("Nuvio ").to_string();
        if i == 0 {
            row("Nuvio", format!("{text} is used"))
        } else {
            more(text)
        }
        let kept = raised.entry(copy.version.to_string()).or_default();
        for flag in copy.look(paths) {
            kept.retain(|k| k.name != flag.name);
            kept.push(flag);
        }
    }
    if copies.is_empty() {
        row("Nuvio", "not found. It is downloaded at the first start".into());
    }
    raised.retain(|_, flags| !flags.is_empty());
    for (version, flags) in &raised {
        let vital = flags.iter().any(Flag::vital);
        more(format!(
            "flags in {version}: {}. {}",
            flags::names(flags),
            if vital {
                "nuvio-memento needs an update for it"
            } else {
                "The study tools work, but not in every detail"
            }
        ));
    }
    if !raised.is_empty() && settings.develops() {
        more("`nuvio-memento repair` writes the prompt for an AI agent that repairs them".into());
    }
    row("Updates", format!("Nuvio: {:?}, nuvio-memento: {:?}", settings.updates.nuvio, settings.updates.app).to_lowercase());

    let all = dict::store::open_all(&paths.dictionaries());
    row(
        "Dictionaries",
        if all.is_empty() {
            "none. `nuvio-memento dict get` downloads two free ones".into()
        } else {
            all.len().to_string()
        },
    );
    let names = &settings.dictionaries;
    for name in names.order.iter().chain(&names.disabled).chain(&names.collapsed).chain(&names.not_on_cards) {
        if !all.iter().any(|d| dict::store::matches(d.title(), name)) {
            more(format!("\"{name}\" in the settings is not one of them"));
        }
    }
    runtime()?.block_on(async {
        let http = app::http_client();
        if settings.anki.enabled {
            match check_anki(&http, &settings).await {
                Ok(problems) if problems.is_empty() => row("Anki", format!("ready, profile \"{}\"", settings.anki.profile)),
                Ok(problems) => {
                    row("Anki", format!("connected, but the profile \"{}\" needs changes", settings.anki.profile));
                    problems.into_iter().for_each(more);
                }
                Err(e) => row("Anki", format!("{e:#}")),
            }
        } else {
            row("Anki", "off. Set enabled = true under [anki]".into());
        }
        let audio = crate::audio::Audio::new(http, &paths.cache);
        for (i, source) in settings.audio.sources.iter().enumerate() {
            let found = audio.list(std::slice::from_ref(source), "食べる", "たべる").await;
            let works = match found.first() {
                Some(recording) => audio.fetch(recording).await.map(|_| "works".to_string()).unwrap_or_else(|e| format!("{e:#}")),
                None => "no answer".into(),
            };
            if i == 0 {
                row("Word audio", format!("{}: {works}", source.name))
            } else {
                more(format!("{}: {works}", source.name))
            }
        }
    });
    Ok(())
}

/// Decks, note types and fields that the profile names but Anki does not have. Only asks.
async fn check_anki(http: &reqwest::Client, settings: &config::Config) -> Result<Vec<String>> {
    let connection = anki::Connection { http, settings: &settings.anki };
    let profile = settings.anki_profile().with_context(|| format!("there is no profile called \"{}\"", settings.anki.profile))?;
    let names = |v: serde_json::Value| -> Vec<String> { serde_json::from_value(v).unwrap_or_default() };
    let decks = names(connection.ask("deckNames", serde_json::json!({})).await?);
    let models = names(connection.ask("modelNames", serde_json::json!({})).await?);
    let mut problems = Vec::new();
    for (kind, card) in [("words", &profile.term), ("kanji", &profile.kanji)] {
        if card.deck.is_empty() && card.model.is_empty() {
            continue;
        }
        if !decks.contains(&card.deck) {
            problems.push(format!("{kind}: there is no deck \"{}\"", card.deck));
        }
        if !models.contains(&card.model) {
            problems.push(format!("{kind}: there is no note type \"{}\"", card.model));
            continue;
        }
        let fields = names(connection.ask("modelFieldNames", serde_json::json!({"modelName": card.model})).await?);
        for name in card.fields.keys().filter(|n| !fields.contains(n)) {
            problems.push(format!("{kind}: \"{}\" has no field \"{name}\"", card.model));
        }
    }
    Ok(problems)
}

/// On Windows the program has no terminal of its own. It uses the one it was started from,
/// or opens one for tasks that show something.
mod window {
    #[cfg(windows)]
    pub fn open(wanted: bool) -> bool {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AllocConsole, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE};
        unsafe {
            // Already sent to a file or another program.
            if !GetStdHandle(STD_OUTPUT_HANDLE).is_null() || AttachConsole(ATTACH_PARENT_PROCESS) != 0 {
                return false;
            }
            wanted && AllocConsole() != 0
        }
    }

    #[cfg(not(windows))]
    pub fn open(_: bool) -> bool {
        false
    }
}
