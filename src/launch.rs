//! Starts Nuvio with the agent inside it, and serves it until it closes.

use crate::app::App;
use crate::nuvio::{Nuvio, State};
use crate::paths::Paths;
use crate::{config, update, web};
use anyhow::{Context, Result};
use std::path::PathBuf;
use std::time::Duration;

const AGENT: &[u8] = include_bytes!("../agent/build/agent.jar");

/// Runs Nuvio to its end. Without `tools` it runs as if there was no nuvio-memento.
pub async fn run(paths: &Paths, nuvio: &Nuvio, arguments: &[String], tools: bool) -> Result<Ended> {
    let started = std::time::Instant::now();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.context("no local port is free")?;
    let secret = random()?;
    let base = format!("http://{}/{secret}", listener.local_addr()?);
    config::ensure(&paths.config_file())?;
    let (loaded, problem) = match config::load(&paths.config_file()) {
        Ok(loaded) => (loaded, None),
        // Nuvio still starts, with the defaults.
        Err(e) => (config::parse("")?, Some(format!("config.toml was not applied. {e:#}"))),
    };
    let app = App::new(paths.clone(), base.clone(), loaded.config, nuvio.clone());
    let worker = app.clone();
    tokio::task::spawn_blocking(move || {
        clean(&worker.paths);
        worker.reload_dictionaries();
        worker.send_config();
    });
    tokio::spawn(app.clone().watch());
    let server = app.clone();
    let path = secret.clone();
    tokio::spawn(async move {
        if let Err(e) = web::serve(server, listener, &path).await {
            crate::log!("{e:#}");
        }
    });
    for text in State::load(paths).news {
        app.say_later("info", text);
    }
    let updates = tokio::spawn(update::in_background(app.clone()));
    for text in problem.into_iter().chain(loaded.warnings.iter().map(|w| format!("config.toml: {w}"))) {
        app.say_later("warning", text);
    }

    let ipc = ipc_prefix(paths);
    let mut command = nuvio.command(&[&agent(paths)?, &paths.run, &paths.cache]);
    if tools {
        let options = [std::env::var("JAVA_TOOL_OPTIONS").unwrap_or_default(), format!("-javaagent:{}", java_quote(&agent(paths)?))];
        nuvio.set(&mut command, "JAVA_TOOL_OPTIONS", options.join(" ").trim());
        nuvio.set(&mut command, "NUVIO_MEMENTO_URL", &base);
        nuvio.set(&mut command, "NUVIO_MEMENTO_IPC", &ipc);
    }
    if app.config().updates.nuvio != config::UpdateMode::Off {
        // Updates come from here, so Nuvio does not need to ask.
        nuvio.set(&mut command, "NUVIO_MEMENTO_HIDE_UPDATER", "1");
    }
    nuvio.finish(&mut command);
    command.args(arguments);
    if std::env::current_dir().is_err() {
        // Java does not start in a folder that is gone.
        command.current_dir(dirs::home_dir().unwrap_or_default());
    }
    let mut child = tokio::process::Command::from(command).spawn().with_context(|| format!("could not start {}", nuvio.describe()))?;
    let status = child.wait().await?;
    let lasted = started.elapsed();
    let _ = std::fs::remove_dir_all(web::page_folder(&app.paths));
    // A download that is under way is finished first.
    let _ = tokio::time::timeout(Duration::from_secs(900), app.busy.lock()).await;
    updates.abort();
    Ok(Ended { success: status.success(), worked: app.worked(), lasted })
}

pub struct Ended {
    pub success: bool,
    /// A video was opened and everything connected.
    pub worked: bool,
    pub lasted: Duration,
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
fn java_quote(path: &std::path::Path) -> String {
    let text = path.to_string_lossy();
    if text.contains([' ', '\t', '\'']) { format!("\"{text}\"") } else { text.into_owned() }
}

fn ipc_prefix(paths: &Paths) -> String {
    if cfg!(windows) {
        format!(r"\\.\pipe\nuvio-memento-{}-", std::process::id())
    } else {
        paths.run.join(format!("mpv-{}-", std::process::id())).to_string_lossy().into_owned()
    }
}

fn random() -> Result<String> {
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
    for (folder, days) in [(&paths.cache, 2), (&paths.run, 2), (&paths.cache.join("audio"), 60)] {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == "audio" || !old(&path, days) {
                continue;
            }
            let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        }
    }
}
