//! New versions of Nuvio and of Nuvigo itself. They are downloaded while Nuvio runs and
//! used from the next start, so nothing changes in the middle of a video.
//!
//! The mod is never written into Nuvio's files. A new version of Nuvio is unpacked next to the old
//! one, checked for everything the mod holds on to, and only then used. If the mod does not work in
//! it, the version before stays in use.
//!
//! The checks on GitHub use the mod in every new Nuvio, and people get it when they have passed.
//! When they fail, people wait for the next Nuvigo. Its developer is the first to try and to repair.

use crate::app::App;
use crate::config::UpdateMode;
use crate::flags::{self, Flag};
use crate::github::{self, Asset, Release};
use crate::nuvio::{self, Nuvio, State, Version};
use crate::paths::Paths;
use crate::settings::updates::Found;
use crate::{config, install};
use anyhow::{Context, Result, bail};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

const NUVIO: &str = "NuvioMedia/NuvioDesktop";
const SELF: &str = "delfostdev/nuvigo";
/// The versions of Nuvio that were checked with a release of Nuvigo, and whether it works in them.
/// It is one of the files of that release, and the checks on GitHub add to it.
const CHECKED: &str = "works-with.json";
/// A version that nobody checked is used after this many seconds, in case the checks have stopped.
const PATIENCE: u64 = 3 * 86_400;

pub type Say<'a> = &'a (dyn Fn(String) + Sync);

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Current,
    /// There is a new version, and the settings or the kind of installation leave it to the user.
    Available(String),
    /// Downloaded, used from the next start.
    Ready(String),
    /// There is a new version, but it has not passed the checks on GitHub.
    Waiting(String),
    /// The mod needs a repair for this version.
    Flagged(Version, Vec<Flag>),
}

impl Outcome {
    /// What it means for the user. `name` is the program it is about.
    pub fn tell(&self, paths: &Paths, name: &str) -> String {
        match self {
            Self::Current => format!("{name} is up to date"),
            Self::Available(tag) => format!("{name} {tag} is out"),
            Self::Ready(tag) => format!("{name} {tag} is ready and will be used from the next start"),
            Self::Waiting(tag) => format!("{name} {tag} is out. It is used once Nuvigo has been checked with it"),
            Self::Flagged(version, _) => flags::notice(paths, version),
        }
    }
}

// ---- Nuvio ----

/// The part of the file names that differs between systems.
fn nuvio_file() -> Option<(&'static str, &'static str)> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some(("Nuvio-Linux-x86_64-", ".AppImage")),
        ("windows", "x86_64") => Some(("Nuvio-Windows-x64-", ".msi")),
        ("macos", "aarch64") => Some(("Nuvio-macOS-arm64-", ".dmg")),
        ("macos", "x86_64") => Some(("Nuvio-macOS-x86_64-", ".dmg")),
        _ => None,
    }
}

fn nuvio_asset(release: &Release) -> Option<&Asset> {
    let (start, end) = nuvio_file()?;
    release.assets.iter().find(|a| a.name.starts_with(start) && a.name.ends_with(end))
}

/// The newest release the mod may work in, if it is newer than every working one of `copies`.
fn next<'a>(copies: &[Nuvio], releases: &'a [Release], state: &State) -> Option<&'a Release> {
    let have = copies.iter().filter(|c| !state.is_broken(&c.version)).map(|c| &c.version).max();
    releases
        .iter()
        .filter(|r| nuvio_asset(r).is_some() && Version::released(&r.tag).known() && !state.is_broken(&Version::released(&r.tag)))
        .max_by_key(|r| Version::released(&r.tag))
        .filter(|r| have.is_none_or(|have| Version::released(&r.tag) > *have))
}

/// What the checks on GitHub found out for this version of Nuvigo.
async fn checked(http: &reqwest::Client) -> Result<BTreeMap<String, bool>> {
    let releases = github::releases(http, SELF).await?;
    let own = releases.iter().find(|r| r.tag.trim_start_matches('v') == env!("CARGO_PKG_VERSION"));
    match own.and_then(|r| r.asset(CHECKED)) {
        Some(file) => github::json(http, file).await,
        None => Ok(BTreeMap::new()),
    }
}

fn passed(release: &Release, checked: &BTreeMap<String, bool>) -> bool {
    checked.get(&release.tag).copied().unwrap_or_else(|| release.age().is_none_or(|age| age > PATIENCE))
}

/// With `first`, new versions do not have to wait for the checks on GitHub.
pub async fn update_nuvio(http: &reqwest::Client, paths: &Paths, chosen: &str, mode: UpdateMode, first: bool, say: Say<'_>) -> Result<Outcome> {
    let all = github::releases(http, NUVIO).await?;
    let (releases, waiting): (Vec<Release>, Vec<Release>) = if first {
        (all, Vec::new())
    } else {
        let checked = checked(http).await.unwrap_or_else(|e| {
            crate::log!("{CHECKED}: {e:#}");
            BTreeMap::new()
        });
        all.into_iter().partition(|r| passed(r, &checked))
    };
    let mut flagged = None;
    loop {
        let (place, wanted) = (paths.clone(), chosen.to_string());
        let mut copies = tokio::task::spawn_blocking(move || nuvio::find(&place, &wanted)).await?;
        if mode == UpdateMode::Auto && chosen.trim().is_empty() {
            // One that is installed changes and goes when somebody else wants it, so there is always a copy of our own.
            copies.retain(|c| c.managed);
        }
        let state = State::load(paths);
        let Some(release) = next(&copies, &releases, &state) else {
            let waits = || next(&copies, &waiting, &state).map(|r| Outcome::Waiting(r.tag.clone()));
            return Ok(flagged.or_else(waits).unwrap_or(Outcome::Current));
        };
        // A copy the user pointed at is theirs to update.
        if mode != UpdateMode::Auto || !chosen.trim().is_empty() {
            return Ok(Outcome::Available(release.tag.clone()));
        }
        match get(http, paths, release, say).await? {
            None => return Ok(Outcome::Ready(release.tag.clone())),
            Some(flags) => {
                let version = Version::released(&release.tag);
                flags::keep(paths, &version, &flags);
                // Without a working copy, an older release may still do.
                flagged.get_or_insert(Outcome::Flagged(version, flags));
            }
        }
    }
}

/// Downloads and unpacks a release. Answers with its flags if the mod cannot work in it.
async fn get(http: &reqwest::Client, paths: &Paths, release: &Release, say: Say<'_>) -> Result<Option<Vec<Flag>>> {
    let asset = nuvio_asset(release).context("this release has no file for this system")?;
    let all = nuvio::managed_folder(paths);
    let work = Work::new(all.join(format!(".new-{}", std::process::id())))?;
    let file = work.0.join(&asset.name);
    say(format!("Downloading Nuvio {}", release.tag));
    github::download(http, asset, &file, &|percent| say(format!("Downloading Nuvio {}: {percent} %", release.tag))).await?;
    say(format!("Unpacking Nuvio {}", release.tag));
    let (folder, target) = (work.0.clone(), all.join(safe(&release.tag)));
    let checked = tokio::task::spawn_blocking(move || -> Result<Option<Vec<Flag>>> {
        let unpacked = unpack(&file, &folder)?;
        let _ = std::fs::remove_file(&file);
        let program = nuvio::program_in(&unpacked).context("the download has no Nuvio inside")?;
        let jars = nuvio::app_folder(&program).context("the download has no program files")?;
        let flags = flags::look(&jars)?;
        if flags.iter().any(Flag::vital) {
            return Ok(Some(flags));
        }
        std::fs::write(unpacked.join("complete"), "")?;
        let _ = std::fs::remove_dir_all(&target);
        std::fs::rename(&unpacked, &target)?;
        Ok(None)
    })
    .await??;
    Ok(checked)
}

/// A folder for unfinished work, removed at the end.
struct Work(PathBuf);

impl Work {
    fn new(folder: PathBuf) -> Result<Self> {
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder)?;
        Ok(Self(folder))
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn safe(tag: &str) -> String {
    tag.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' }).collect()
}

/// Takes a downloaded package apart without installing it, and answers with the folder.
fn unpack(file: &Path, work: &Path) -> Result<PathBuf> {
    let run = |command: &mut Command| -> Result<()> {
        let output = command.stdin(Stdio::null()).output().with_context(|| format!("could not run {}", command.get_program().display()))?;
        if !output.status.success() {
            let text = String::from_utf8_lossy(&output.stderr).trim().lines().last().unwrap_or_default().to_string();
            bail!("{} failed: {} {text}", command.get_program().display(), output.status);
        }
        Ok(())
    };
    match file.extension().and_then(|e| e.to_str()).unwrap_or_default() {
        "AppImage" => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))?;
            }
            run(Command::new(file).arg("--appimage-extract").current_dir(work))?;
            Ok(work.join("squashfs-root"))
        }
        "msi" => {
            // An administrative installation only copies the files, so it needs no rights.
            let out = work.join("files");
            std::fs::create_dir_all(&out)?;
            let mut target = std::ffi::OsString::from("TARGETDIR=");
            target.push(&out);
            run(Command::new("msiexec").arg("/a").arg(file).arg("/qn").arg(target))?;
            Ok(out)
        }
        "dmg" => {
            let (mount, out) = (work.join("disk"), work.join("files"));
            std::fs::create_dir_all(&mount)?;
            std::fs::create_dir_all(&out)?;
            run(Command::new("hdiutil").args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"]).arg(&mount).arg(file))?;
            let copied = run(Command::new("ditto").arg(mount.join("Nuvio.app")).arg(out.join("Nuvio.app")));
            let _ = run(Command::new("hdiutil").args(["detach", "-force"]).arg(&mount));
            copied?;
            Ok(out)
        }
        _ => bail!("{} is not a package this system can open", file.display()),
    }
}

/// Removes downloaded versions that are older than the one the mod was just seen working in, and their flags.
pub fn tidy(paths: &Paths, works: &Version) {
    State::change(paths, |s| s.flags.retain(|version, _| Version::released(version) >= *works));
    for (tag, _) in nuvio::managed(paths) {
        if Version::released(&tag) < *works {
            let _ = std::fs::remove_dir_all(nuvio::managed_folder(paths).join(tag));
        }
    }
    // Left by a download that was cut short.
    for entry in std::fs::read_dir(nuvio::managed_folder(paths)).into_iter().flatten().flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > Duration::from_secs(86_400));
        if old && entry.file_name().to_string_lossy().starts_with(".new-") {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

// ---- Nuvigo ----

fn own_file() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("nuvigo-linux-x86_64"),
        ("windows", "x86_64") => Some("nuvigo-windows-x86_64.exe"),
        ("macos", "aarch64") => Some("nuvigo-macos-arm64"),
        ("macos", "x86_64") => Some("nuvigo-macos-x86_64"),
        _ => None,
    }
}

pub async fn update_self(http: &reqwest::Client, mode: UpdateMode, say: Say<'_>) -> Result<Outcome> {
    let current = Version::installed(env!("CARGO_PKG_VERSION"));
    let releases = github::releases(http, SELF).await?;
    let newest = releases
        .iter()
        .filter_map(|r| Some((r, r.asset(own_file()?)?)))
        .max_by_key(|(r, _)| Version::installed(&r.tag))
        .filter(|(r, _)| Version::installed(&r.tag) > current);
    let Some((release, asset)) = newest else { return Ok(Outcome::Current) };
    let tag = release.tag.trim_start_matches('v').to_string();
    // Only the copy that `install` made is replaced. Any other belongs to a package manager or a developer.
    if mode != UpdateMode::Auto || !install::is_installed_copy() {
        return Ok(Outcome::Available(tag));
    }
    say(format!("Downloading Nuvigo {tag}"));
    let program = install::program();
    let folder = program.parent().context("no folder")?.to_path_buf();
    let work = Work::new(folder.join(format!(".nuvigo-{}", std::process::id())))?;
    let file = work.0.join(program.file_name().context("no name")?);
    github::download(http, asset, &file, &|_| ()).await?;
    let wanted = tag.clone();
    tokio::task::spawn_blocking(move || {
        install::make_executable(&file)?;
        // It has to run on this computer before it takes the place of one that does.
        let output = Command::new(&file).arg("--version").stdin(Stdio::null()).output().context("the new version does not start")?;
        if !String::from_utf8_lossy(&output.stdout).contains(&wanted) {
            bail!("the new version does not start");
        }
        install::replace(&file, &program)
    })
    .await??;
    Ok(Outcome::Ready(tag))
}

// ---- While Nuvio runs ----

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Not again this soon after a look, even at a start: whoever opens Nuvio ten times in a row gets one look.
const RECENT: u64 = 600;

/// Whether it is time to look. At a start it nearly always is, or a release would wait for hours in a Nuvio that is
/// only open for one video at a time.
fn due(start: bool, last: u64, now: u64, every_hours: f64) -> bool {
    let wait = if start { RECENT } else { (every_hours.max(0.25) * 3600.0) as u64 };
    last > now || now - last >= wait
}

/// Looks for updates soon after the start, and then now and then for as long as Nuvio is open.
pub async fn in_background(app: Arc<App>) {
    // Nuvio starts first.
    tokio::time::sleep(Duration::from_secs(if cfg!(debug_assertions) { 2 } else { 15 })).await;
    let mut start = true;
    loop {
        let settings = app.config();
        if due(start, State::load(&app.paths).checked, now(), settings.updates.check_every_hours) {
            in_the_background(&app, &settings).await;
        }
        start = false;
        tokio::time::sleep(Duration::from_secs(900)).await;
    }
}

/// Looks for new versions of Nuvigo and of Nuvio, and gets them if the modes say so.
pub async fn look(app: &Arc<App>, own: UpdateMode, nuvio: UpdateMode, say: Say<'_>) -> (Option<Result<Outcome>>, Option<Result<Outcome>>) {
    let _busy = app.busy.lock().await;
    let settings = app.config();
    let before = app.found_versions();
    // First itself: the new version may already follow a Nuvio that this one does not.
    let own = match (own, before.own) {
        (UpdateMode::Off, _) => None,
        // This program is still the old one, so it would get the new one again.
        (_, Some(ready @ Outcome::Ready(_))) => Some(Ok(ready)),
        (mode, _) => Some(update_self(&app.http, mode, say).await),
    };
    let nuvio = match nuvio {
        UpdateMode::Off => None,
        mode => Some(update_nuvio(&app.http, &app.paths, &settings.nuvio.path, mode, settings.develops(), say).await),
    };
    // What was fetched before is still what the next start uses.
    let nuvio = match (nuvio, before.nuvio) {
        (Some(Ok(Outcome::Current)), Some(ready @ Outcome::Ready(_))) => Some(Ok(ready)),
        (now, _) => now,
    };
    let ready = |name: &str, outcome: &Option<Result<Outcome>>| match outcome {
        Some(Ok(Outcome::Ready(tag))) => Some(format!("{name} was updated to {tag}")),
        _ => None,
    };
    let news = [ready("Nuvigo", &own), ready("Nuvio", &nuvio)];
    State::change(&app.paths, |s| {
        for text in news.into_iter().flatten().filter(|text| !s.news.contains(text)).collect::<Vec<_>>() {
            s.news.push(text);
        }
        if (own.is_some() || nuvio.is_some()) && !matches!(nuvio, Some(Err(_))) {
            s.checked = now();
        }
    });
    let kept = |outcome: &Option<Result<Outcome>>| outcome.as_ref().and_then(|o| o.as_ref().ok()).cloned();
    app.keep_found(Found { own: kept(&own), nuvio: kept(&nuvio) });
    (own, nuvio)
}

async fn in_the_background(app: &Arc<App>, settings: &config::Config) {
    let before = app.found_versions().nuvio;
    let (own, nuvio) = look(app, settings.updates.app, settings.updates.nuvio, &|text| crate::log!("{text}")).await;
    match &own {
        Some(Ok(Outcome::Available(tag))) => app.tell("info", format!("Nuvigo {tag} is out")),
        Some(Err(e)) => crate::log!("updates of Nuvigo: {e:#}"),
        _ => {}
    }
    match nuvio {
        Some(Ok(Outcome::Waiting(tag))) => crate::log!("Nuvio {tag} is out. It waits for the checks on GitHub"),
        Some(Ok(Outcome::Available(tag))) => app.tell("info", format!("Nuvio {tag} is out")),
        // Said when it was fetched.
        Some(Ok(ready @ Outcome::Ready(_))) if before.as_ref() == Some(&ready) => {}
        Some(Ok(ready @ Outcome::Ready(_))) => app.tell("info", ready.tell(&app.paths, "Nuvio")),
        Some(Ok(Outcome::Flagged(version, _))) => {
            app.send_config();
            if !matches!(own, Some(Ok(Outcome::Ready(_)))) {
                flags::tell(&app.paths, &version, Some(app));
            }
        }
        Some(Ok(Outcome::Current)) | None => {}
        Some(Err(e)) => crate::log!("updates: {e:#}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> Release {
        let (start, end) = nuvio_file().unwrap_or(("", ""));
        serde_json::from_value(serde_json::json!({
            "tag_name": tag,
            "assets": [{"name": format!("{start}{tag}{end}"), "browser_download_url": "x", "digest": "sha256:00"}],
        }))
        .unwrap()
    }

    #[test]
    fn every_start_looks_for_updates() {
        let hours = |h: u64| 1_000_000 - h * 3600;
        assert!(due(true, hours(1), 1_000_000, 6.0));
        assert!(!due(false, hours(1), 1_000_000, 6.0));
        assert!(due(false, hours(6), 1_000_000, 6.0));
        assert!(!due(true, 1_000_000 - 60, 1_000_000, 6.0));
        assert!(due(false, 1_000_001, 1_000_000, 6.0), "the clock was wrong once");
    }

    #[test]
    #[cfg(any(target_os = "windows", target_os = "macos", all(target_os = "linux", target_arch = "x86_64")))]
    fn which_release_is_next() {
        let releases = [release("0.1.46-beta"), release("0.1.45-beta"), release("0.1.44-beta")];
        let copy = |v: &str| Nuvio::for_tests(Version::installed(v));
        let tag = |copies: &[Nuvio], state: &State| next(copies, &releases, state).map(|r| r.tag.clone());
        let mut state = State::default();
        assert_eq!(tag(&[copy("1.1.45")], &state).as_deref(), Some("0.1.46-beta"));
        assert_eq!(tag(&[copy("1.1.46")], &state), None);
        assert_eq!(tag(&[], &state).as_deref(), Some("0.1.46-beta"));
        state.flags.insert("0.1.46".into(), vec![Flag::new("page", "moved")]);
        // The version before stays, and is fetched again when it is gone.
        assert_eq!(tag(&[copy("1.1.45"), copy("1.1.46")], &state), None);
        assert_eq!(tag(&[copy("1.1.46")], &state).as_deref(), Some("0.1.45-beta"));
    }

    #[test]
    fn a_new_nuvio_waits_for_the_checks() {
        let out = |time: &str| -> Release { serde_json::from_value(serde_json::json!({"tag_name": "0.1.46-beta", "published_at": time})).unwrap() };
        let (old, new) = (out("2020-01-02T03:04:05Z"), out("2100-01-02T03:04:05Z"));
        assert_eq!(old.age().map(|age| now() - age), Some(1_577_934_245));
        let checked = |works: bool| BTreeMap::from([("0.1.46-beta".to_string(), works)]);
        assert!(passed(&new, &checked(true)) && !passed(&old, &checked(false)));
        // Without a result, time decides.
        let other = BTreeMap::from([("0.1.45-beta".to_string(), true)]);
        assert!(!passed(&new, &other) && passed(&old, &other));
    }
}
