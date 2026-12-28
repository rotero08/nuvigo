//! Starts Nuvio with the agent inside it, and serves it until it closes.

use crate::app::App;
use crate::nuvio::{Nuvio, State};
use crate::paths::Paths;
use crate::quick::Quick;
use crate::{config, update, web};
use anyhow::{Context, Result};
use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

pub const AGENT: &[u8] = include_bytes!("../agent/build/agent.jar");

/// Runs Nuvio to its end. Without `tools` it runs as if there was no Nuvigo. With `listen` the reason of a crash is kept.
pub async fn run(paths: &Paths, nuvio: &Nuvio, arguments: &[String], tools: bool, listen: bool) -> Result<Ended> {
    let started = std::time::Instant::now();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.context("no local port is free")?;
    let secret = random()?;
    let base = format!("http://{}/{secret}", listener.local_addr()?);
    config::ensure(&paths.config_file())?;
    let app = App::new(paths.clone(), base.clone(), nuvio.clone());
    // With a mistake in the file Nuvio still starts, with the default settings.
    let mistakes = app.read_config();
    let worker = app.clone();
    tokio::task::spawn_blocking(move || {
        clean(&worker.paths);
        worker.open_dictionaries();
    });
    tokio::spawn(app.clone().watch());
    tokio::spawn(app.clone().watch_folder());
    tokio::spawn(crate::tracking::follow(app.clone()));
    tokio::spawn(crate::advice::follow(app.clone()));
    let server = app.clone();
    let path = secret.clone();
    tokio::spawn(async move {
        if let Err(e) = web::serve(server, listener, &path).await {
            crate::log!("{e:#}");
        }
    });
    for text in State::load(paths).news {
        // Without a video in the meantime, it may have been updated once more.
        if !text.starts_with("Nuvigo was updated to ") || text.ends_with(concat!(" ", env!("CARGO_PKG_VERSION"))) {
            app.say_later("info", text);
        }
    }
    let updates = tokio::spawn(update::in_background(app.clone()));
    for (level, text) in mistakes {
        app.say_later(level, text);
    }

    let ipc = ipc_prefix(paths);
    let mut command = nuvio.command(&[&agent(paths)?, &paths.run, &paths.cache]);
    let quick = if !app.config().nuvio.quick_start {
        Quick::forget(paths);
        None
    } else if tools {
        Quick::of(paths, nuvio)
    } else {
        None
    };
    let quickly = quick.as_ref().is_some_and(Quick::ready);
    if tools {
        let mut options = vec![std::env::var("JAVA_TOOL_OPTIONS").unwrap_or_default(), java_option("-javaagent:", &agent(paths)?)];
        options.extend(quick.as_ref().and_then(Quick::option).map(|(name, file)| java_option(name, &file)));
        nuvio.set(&mut command, "JAVA_TOOL_OPTIONS", options.join(" ").trim());
        nuvio.set(&mut command, "STUDY_TOOLS_URL", &base);
        nuvio.set(&mut command, "STUDY_TOOLS_IPC", &ipc);
        // Parts on Nuvio's own pages that do not work in this version.
        let flags = State::load(paths).flags.remove(&nuvio.version.to_string()).unwrap_or_default();
        for (flag, part) in [("settings", "STUDY_TOOLS_SETTINGS"), ("advice", "STUDY_TOOLS_ADVICE"), ("title", "STUDY_TOOLS_TITLE")] {
            if flags.iter().any(|f| f.name == flag) {
                nuvio.set(&mut command, part, "off");
            }
        }
        if app.config().nuvio.quick_start && !flags.iter().any(|f| f.name == "home") {
            // Its home starts with what the addons said the last time.
            nuvio.set(&mut command, "STUDY_TOOLS_KEPT", &paths.cache.join("home").to_string_lossy());
        }
    }
    if app.config().updates.nuvio != config::UpdateMode::Off {
        // Updates come from here, so Nuvio does not need to ask.
        nuvio.set(&mut command, "STUDY_TOOLS_HIDE_UPDATER", "1");
    }
    if let Some(library) = std::env::var_os("STUDY_TOOLS_INSERT").filter(|_| cfg!(debug_assertions)) {
        // For the player check on macOS. The system's own programs do not start with it.
        command.env("DYLD_INSERT_LIBRARIES", library);
    }
    nuvio.finish(&mut command);
    command.args(arguments);
    if std::env::current_dir().is_err() {
        // Java does not start in a folder that is gone.
        command.current_dir(dirs::home_dir().unwrap_or_default());
    }
    if listen {
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
    }
    let mut child = tokio::process::Command::from(command).spawn().with_context(|| format!("could not start {}", nuvio.describe()))?;
    let reason = Arc::new(Mutex::new(None));
    let mut heard = tokio::task::JoinSet::new();
    if let Some(output) = child.stdout.take() {
        heard.spawn(overhear(output, reason.clone()));
    }
    if let Some(output) = child.stderr.take() {
        heard.spawn(overhear(output, reason.clone()));
    }
    let success = tokio::select! {
        status = child.wait() => status?.success(),
        // Its window is closed and everything is kept, but the process can stay behind without an end.
        () = async { app.closing.notified().await; tokio::time::sleep(Duration::from_secs(15)).await } => {
            crate::log!("Nuvio was closed but did not end, so Nuvigo ended it");
            child.kill().await?;
            true
        }
    };
    let lasted = started.elapsed();
    // Something that Nuvio started may live on and keep its output open.
    let _ = tokio::time::timeout(Duration::from_secs(1), async { while heard.join_next().await.is_some() {} }).await;
    let reason = reason.lock().unwrap().take();
    let _ = std::fs::remove_dir_all(web::page_folder(&app.paths));
    crate::tracking::finish(&app).await;
    // A download that is under way is finished first.
    let _ = tokio::time::timeout(Duration::from_secs(900), app.busy.lock()).await;
    updates.abort();
    if let Some(quick) = quick {
        // Builds for tests can do without a video.
        let enough = app.worked() || cfg!(debug_assertions) && std::env::var_os("STUDY_TOOLS_QUICK").is_some();
        quick.finish(nuvio, success && enough).await;
    }
    Ok(Ended { success, worked: app.worked(), lasted, quickly, reason })
}

pub struct Ended {
    pub success: bool,
    /// A video was opened and everything connected.
    pub worked: bool,
    pub lasted: Duration,
    /// It started with its prepared classes.
    pub quickly: bool,
    /// What Nuvio said about its end, if anything was heard.
    pub reason: Option<String>,
}

/// Passes on what Nuvio prints, and keeps the first line that sounds like the reason of a crash.
async fn overhear(output: impl AsyncRead + Unpin, reason: Arc<Mutex<Option<String>>>) {
    let mut lines = BufReader::new(output).split(b'\n');
    while let Ok(Some(line)) = lines.next_segment().await {
        let line = String::from_utf8_lossy(&line);
        let line = line.trim_end();
        let _ = writeln!(std::io::stderr(), "{line}");
        if ["Exception", "Error: ", "FATAL", "SIG"].iter().any(|word| line.contains(word)) {
            reason.lock().unwrap().get_or_insert_with(|| crate::log::without_home(line).chars().take(300).collect());
        }
    }
}

fn agent(paths: &Paths) -> Result<PathBuf> {
    use sha2::Digest;
    let name = format!("agent-{}.jar", &hex::encode(sha2::Sha256::digest(AGENT))[..12]);
    let file = paths.data.join(name);
    if std::fs::metadata(&file).map_or(true, |m| m.len() != AGENT.len() as u64) {
        crate::config::write_atomic(&file, AGENT)?;
    }
    Ok(file)
}

/// JAVA_TOOL_OPTIONS is split at spaces, except inside quotes.
fn java_option(name: &str, path: &std::path::Path) -> String {
    let text = path.to_string_lossy();
    if text.contains([' ', '\t', '\'']) { format!("{name}\"{text}\"") } else { format!("{name}{text}") }
}

fn ipc_prefix(paths: &Paths) -> String {
    if cfg!(windows) {
        format!(r"\\.\pipe\nuvigo-{}-", std::process::id())
    } else {
        paths.run.join(format!("mpv-{}-", std::process::id())).to_string_lossy().into_owned()
    }
}

pub fn random() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("no random numbers: {e}"))?;
    Ok(hex::encode(bytes))
}

/// Removes what earlier runs left behind.
fn clean(paths: &Paths) {
    let old = |path: &std::path::Path, days: u64| {
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(days * 86_400))
    };
    for (folder, days) in [(&paths.cache, 2), (&paths.run, 2), (&paths.cache.join("quick"), 2), (&paths.cache.join("home"), 30), (&paths.cache.join("audio"), 60)] {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            // Folders with times of their own, and what the quick start lives on.
            let stays = ["audio", "quick", "home"].contains(&name.as_str()) || name.ends_with(".jsa") || name.ends_with(".refused");
            if stays || !old(&path, days) {
                continue;
            }
            let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        }
    }
}
