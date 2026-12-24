//! The copies of Nuvio on this computer: the user's own, and the ones downloaded as updates.

use crate::flags::{self, Flag};
use crate::paths::Paths;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const FLATPAK: &str = "com.nuvio.media.desktop";

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Program,
    AppImage,
    Flatpak,
}

#[derive(Clone, Debug)]
pub struct Nuvio {
    kind: Kind,
    pub path: PathBuf,
    pub version: Version,
    /// A copy of our own, downloaded by Nuvigo.
    pub managed: bool,
}

/// Numbers of a version as they are in the installed files: Nuvio turns 0.1.45-beta into 1.1.45 there.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Version(pub Vec<u64>);

impl Version {
    pub fn installed(text: &str) -> Self {
        let core = text.trim().trim_start_matches('v').split(['-', '+']).next().unwrap_or_default();
        let mut numbers: Vec<u64> = core.split('.').map_while(|p| p.parse().ok()).collect();
        if !numbers.is_empty() {
            numbers.resize(numbers.len().max(3), 0);
        }
        Self(numbers)
    }

    pub fn released(tag: &str) -> Self {
        let mut version = Self::installed(tag);
        if let Some(first) = version.0.first_mut() {
            *first = (*first).max(1);
        }
        version
    }

    pub fn known(&self) -> bool {
        !self.0.is_empty()
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        if !self.known() {
            return f.write_str("of unknown version");
        }
        // Nuvio is still in its 0.x versions.
        let first = if self.0[0] == 1 { 0 } else { self.0[0] };
        write!(f, "{first}")?;
        self.0[1..].iter().try_for_each(|n| write!(f, ".{n}"))
    }
}

/// What Nuvigo remembers between runs.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Versions of AppImages, which are slow to look into: "path|size|time" to version.
    versions: BTreeMap<String, String>,
    /// When updates were last looked for, in seconds since 1970.
    pub checked: u64,
    /// What Nuvio versions lack of the things the mod needs.
    pub flags: BTreeMap<String, Vec<Flag>>,
    /// When the user was last told about them.
    pub told: u64,
    /// The newest Nuvio version the mod was seen working in.
    pub works: Option<Version>,
    /// Shown once in the player.
    pub news: Vec<String>,
    /// The Nuvigo version that raised the flags: a newer one may support more.
    pub written_by: String,
    /// The version that made the menu entry.
    pub installed: String,
}

impl State {
    fn file(paths: &Paths) -> PathBuf {
        paths.data.join("state.json")
    }

    pub fn load(paths: &Paths) -> Self {
        let mut state: Self = std::fs::read(Self::file(paths)).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default();
        if state.written_by != env!("CARGO_PKG_VERSION") {
            state.flags.clear();
            state.checked = 0;
            state.written_by = env!("CARGO_PKG_VERSION").into();
        }
        state
    }

    fn save(&self, paths: &Paths) -> Result<()> {
        crate::config::write_atomic(&Self::file(paths), &serde_json::to_vec_pretty(self)?)
    }

    pub fn change(paths: &Paths, change: impl FnOnce(&mut Self)) {
        static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = ONE_AT_A_TIME.lock();
        let mut state = Self::load(paths);
        change(&mut state);
        if let Err(e) = state.save(paths) {
            crate::log!("state.json: {e:#}");
        }
    }

    /// The newest version whose vital flags are raised.
    pub fn to_repair(&self) -> Option<String> {
        self.flags.keys().map(|v| Version::released(v)).filter(|v| self.is_broken(v)).max().map(|v| v.to_string())
    }

    pub fn is_broken(&self, version: &Version) -> bool {
        self.flags.get(&version.to_string()).is_some_and(|flags| flags.iter().any(Flag::vital))
    }
}

/// Every copy that can be started, best first.
pub fn find(paths: &Paths, chosen: &str) -> Vec<Nuvio> {
    let mut state = State::load(paths);
    let before = state.versions.clone();
    let mut found: Vec<Nuvio> = Vec::new();
    let chosen = chosen.trim();
    // Development builds can leave out what is installed, to test a downloaded version.
    let alone = cfg!(debug_assertions) && std::env::var_os("STUDY_TOOLS_ALONE").is_some();
    if chosen.is_empty() {
        let installed = if alone { Vec::new() } else { installed() };
        for path in managed(paths).into_iter().map(|m| m.1).chain(installed) {
            add(&mut found, &mut state, paths, &path);
        }
    } else if chosen != "flatpak" {
        add(&mut found, &mut state, paths, &crate::app::expand(chosen));
    }
    if (chosen.is_empty() && !alone || chosen == "flatpak")
        && let Some(folder) = flatpak()
    {
        let version = version_in(&folder.join("lib/app/Nuvio.cfg"));
        found.push(Nuvio { kind: Kind::Flatpak, path: FLATPAK.into(), version, managed: false });
    }
    if state.versions != before {
        let versions = state.versions.clone();
        State::change(paths, |s| s.versions = versions);
    }
    // The newest one that works. A copy of our own is never changed or removed by anybody else, so it goes first.
    found.sort_by_key(|n| (state.is_broken(&n.version), !n.managed, std::cmp::Reverse(n.version.clone())));
    found
}

fn add(found: &mut Vec<Nuvio>, state: &mut State, paths: &Paths, path: &Path) {
    let path = std::fs::canonicalize(path).map(plain).unwrap_or_else(|_| path.to_path_buf());
    let path = if path.extension().is_some_and(|e| e == "app") { path.join("Contents/MacOS/Nuvio") } else { path };
    let path = if path.is_dir() { program_in(&path).unwrap_or(path) } else { path };
    if !path.is_file() || found.iter().any(|n| n.path == path) || is_us(&path) {
        return;
    }
    let managed = path.starts_with(managed_folder(paths));
    if is_appimage(&path) {
        let version = appimage_version(&path, state, paths);
        found.push(Nuvio { kind: Kind::AppImage, path, version, managed });
    } else {
        let version = config_of(&path).map(|c| version_in(&c)).unwrap_or_default();
        found.push(Nuvio { kind: Kind::Program, path, version, managed });
    }
}

/// Windows gives long paths a prefix that other programs do not understand.
fn plain(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with("UNC") => rest.into(),
        _ => path,
    }
}

fn is_us(path: &Path) -> bool {
    path.file_stem().is_some_and(|n| ["nuvigo", "nuvio-memento"].iter().any(|us| n.to_string_lossy().starts_with(us)))
}

pub fn managed_folder(paths: &Paths) -> PathBuf {
    paths.data.join("nuvio")
}

/// Downloaded versions that are complete, newest first: the tag and the program.
pub fn managed(paths: &Paths) -> Vec<(String, PathBuf)> {
    let mut all: Vec<(String, PathBuf)> = std::fs::read_dir(managed_folder(paths))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("complete").exists())
        .filter_map(|e| Some((e.file_name().into_string().ok()?, program_in(&e.path())?)))
        .collect();
    all.sort_by_key(|(tag, _)| std::cmp::Reverse(Version::released(tag)));
    all
}

/// The program inside an unpacked Nuvio.
pub fn program_in(folder: &Path) -> Option<PathBuf> {
    [
        "bin/Nuvio",
        "Nuvio.exe",
        "Nuvio/Nuvio.exe",
        "PFiles64/Nuvio/Nuvio.exe",
        "PFiles/Nuvio/Nuvio.exe",
        "Program Files/Nuvio/Nuvio.exe",
        "Nuvio.app/Contents/MacOS/Nuvio",
    ]
    .iter()
    .map(|p| folder.join(p))
    .find(|p| p.is_file())
}

/// The folder with the jars, next to the program. Its place depends on the system.
pub fn app_folder(program: &Path) -> Option<PathBuf> {
    let here = program.parent()?;
    [here.join("app"), here.join("../lib/app"), here.join("../app")].into_iter().find(|f| f.join("Nuvio.cfg").is_file())
}

fn config_of(program: &Path) -> Option<PathBuf> {
    Some(app_folder(program)?.join("Nuvio.cfg"))
}

fn version_in(config: &Path) -> Version {
    let text = std::fs::read_to_string(config).unwrap_or_default();
    text.lines().find_map(|l| l.split_once("-Djpackage.app-version=")).map(|(_, v)| Version::installed(v)).unwrap_or_default()
}

fn is_appimage(path: &Path) -> bool {
    let mut magic = [0u8; 3];
    std::fs::File::open(path).and_then(|mut f| f.seek(std::io::SeekFrom::Start(8)).and_then(|_| f.read_exact(&mut magic))).is_ok() && &magic == b"AI\x02"
}

fn appimage_version(path: &Path, state: &mut State, paths: &Paths) -> Version {
    let Ok(meta) = std::fs::metadata(path) else { return Version::default() };
    let time = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let key = format!("{}|{}|{time}", path.display(), meta.len());
    if let Some(version) = state.versions.get(&key) {
        return Version::installed(version);
    }
    let folder = paths.cache.join(format!("version-{}", std::process::id()));
    let version = std::fs::create_dir_all(&folder).ok().and_then(|_| {
        let mut command = Command::new(path);
        command.args(["--appimage-extract", "lib/app/Nuvio.cfg"]).current_dir(&folder);
        command.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        command.status().ok()?;
        let version = version_in(&folder.join("squashfs-root/lib/app/Nuvio.cfg"));
        version.known().then_some(version)
    });
    let _ = std::fs::remove_dir_all(&folder);
    let version = version.unwrap_or_default();
    if version.known() {
        state.versions.retain(|k, _| !k.starts_with(&format!("{}|", path.display())));
        state.versions.insert(key, version.0.iter().map(u64::to_string).collect::<Vec<_>>().join("."));
    }
    version
}

/// The usual places, and whatever the menu entries of Nuvio start.
fn installed() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    if cfg!(windows) {
        let base = |name: &str| std::env::var_os(name).map(PathBuf::from);
        return [base("ProgramFiles"), base("LOCALAPPDATA"), base("LOCALAPPDATA").map(|p| p.join("Programs"))]
            .into_iter()
            .flatten()
            .map(|p| p.join("Nuvio").join("Nuvio.exe"))
            .collect();
    }
    if cfg!(target_os = "macos") {
        return vec!["/Applications/Nuvio.app".into(), home.join("Applications/Nuvio.app")];
    }
    let mut out: Vec<PathBuf> = vec!["/opt/nuvio/bin/Nuvio".into(), "/opt/nuvio-desktop/nuvio-desktop.AppImage".into()];
    out.extend(menu_entries().iter().filter_map(|e| program_of(&std::fs::read_to_string(e).ok()?)));
    for folder in [home.join("Applications"), home.join(".local/bin"), home.join("bin"), "/opt".into()] {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.starts_with("nuvio") && name.ends_with(".appimage") {
                out.push(entry.path());
            }
        }
    }
    out
}

/// Menu entries of Nuvio itself, the user's first.
pub fn menu_entries() -> Vec<PathBuf> {
    let mut folders = vec![dirs::data_dir().unwrap_or_default()];
    let system = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    folders.extend(system.split(':').map(PathBuf::from));
    let mut out: Vec<PathBuf> = Vec::new();
    for folder in folders {
        for entry in std::fs::read_dir(folder.join("applications")).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.contains("nuvio") && name.ends_with(".desktop") && !out.contains(&entry.path()) {
                out.push(entry.path());
            }
        }
    }
    out
}

fn program_of(entry: &str) -> Option<PathBuf> {
    let line = entry.lines().find_map(|l| l.strip_prefix("Exec="))?.trim();
    let program = match line.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => line.split_whitespace().next()?,
    };
    let path = PathBuf::from(program);
    if path.is_absolute() {
        return Some(path);
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|p| p.join(program))
        .find(|p| p.is_file())
        .filter(|p| p.file_stem().is_some_and(|n| n != "flatpak" && n != "env"))
}

fn flatpak() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    [dirs::data_dir()?.join("flatpak"), "/var/lib/flatpak".into()]
        .into_iter()
        .map(|f| f.join("app").join(FLATPAK).join("current/active/files/opt/Nuvio"))
        .find(|f| f.is_dir())
}

impl Nuvio {
    #[cfg(test)]
    pub fn for_tests(version: Version) -> Self {
        Self { kind: Kind::Program, path: "Nuvio".into(), version, managed: false }
    }

    /// `reachable` are files the agent needs, for the sandbox of the Flatpak.
    pub fn command(&self, reachable: &[&Path]) -> Command {
        if self.kind != Kind::Flatpak {
            return Command::new(&self.path);
        }
        let mut command = Command::new("flatpak");
        command.arg("run");
        for path in reachable {
            command.arg(format!("--filesystem={}", path.display()));
        }
        command
    }

    pub fn set(&self, command: &mut Command, name: &str, value: &str) {
        if self.kind == Kind::Flatpak {
            command.arg(format!("--env={name}={value}"));
        } else {
            command.env(name, value);
        }
    }

    /// Between the options and the arguments for Nuvio.
    pub fn finish(&self, command: &mut Command) {
        if self.kind == Kind::Flatpak {
            command.arg(&self.path);
        }
    }

    /// Starts this program again next to Nuvio's libmpv. For the Flatpak that is inside its sandbox.
    pub fn helper(&self, paths: &Paths, job: &[&str]) -> Result<tokio::process::Command> {
        let program = std::env::current_exe()?;
        let mut command = match self.kind {
            Kind::Flatpak => self.command(&[&program, &paths.cache]),
            _ => Command::new(&program),
        };
        if self.kind == Kind::Flatpak {
            command.arg(format!("--command={}", program.display()));
        }
        self.finish(&mut command);
        crate::desktop::hidden(&mut command).arg("worker").args(job);
        let mut command = tokio::process::Command::from(command);
        command.kill_on_drop(true);
        Ok(command)
    }

    pub fn place(&self) -> String {
        match self.kind {
            Kind::Flatpak => format!("Flatpak {FLATPAK}"),
            _ => self.path.display().to_string(),
        }
    }

    /// Tells this copy from every other one, also from an update in the same place. None for those whose files are in
    /// another place at every start.
    pub fn print(&self) -> Option<String> {
        use sha2::Digest;
        let file = config_of(&self.path).filter(|_| self.kind == Kind::Program)?;
        let about = std::fs::metadata(&file).ok()?;
        let changed = about.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
        let print = sha2::Sha256::digest(format!("{}|{}|{changed}", file.display(), about.len()));
        Some(format!("{}-{}", self.version, &hex::encode(print)[..12]))
    }

    pub fn describe(&self) -> String {
        format!("Nuvio {} ({})", self.version, self.place())
    }

    /// The flags of this copy, as far as they show without starting it.
    pub fn look(&self, paths: &Paths) -> Vec<Flag> {
        let work = paths.cache.join(format!("look-{}", std::process::id()));
        let jars = match self.kind {
            Kind::Program => app_folder(&self.path),
            Kind::Flatpak => flatpak().map(|f| f.join("lib/app")),
            Kind::AppImage => std::fs::create_dir_all(&work).ok().map(|_| {
                let mut command = Command::new(&self.path);
                command.args(["--appimage-extract", "lib/app/composeApp*.jar"]).current_dir(&work);
                let _ = command.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
                work.join("squashfs-root/lib/app")
            }),
        };
        // What cannot be read raises no flag: the agent looks again when Nuvio runs.
        let flags = jars.filter(|j| j.is_dir()).and_then(|j| flags::look(&j).ok()).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&work);
        flags
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(Version::released("0.1.45-beta"), Version::installed("1.1.45"));
        assert!(Version::released("0.1.46-beta") > Version::installed("1.1.45"));
        assert!(Version::released("0.2") > Version::released("0.1.99"));
        assert!(Version::installed("1.1.45") > Version::default());
        assert_eq!(Version::installed("1.1.45").to_string(), "0.1.45");
        assert!(!Version::installed("nightly").known());
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn programs_of_menu_entries() {
        assert_eq!(program_of("[Desktop Entry]\nExec=/opt/nuvio/bin/Nuvio %u\n"), Some("/opt/nuvio/bin/Nuvio".into()));
        assert_eq!(program_of("Exec=\"/opt/a b/Nuvio\" %u"), Some("/opt/a b/Nuvio".into()));
        assert_eq!(program_of("Name=x"), None);
    }
}
