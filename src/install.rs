//! Puts nuvio-memento in the place of Nuvio in the menu, and takes it away again.
//! Everything happens in the user's own folders, so no administrator is needed and
//! Nuvio's own files are never changed.

use crate::nuvio::{self, State};
use crate::paths::Paths;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Where the installed copy lives.
pub fn program() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_default();
    if cfg!(windows) {
        dirs::data_local_dir().unwrap_or(home).join("Programs").join("nuvio-memento").join("nuvio-memento.exe")
    } else if cfg!(target_os = "macos") {
        home.join("Applications/Nuvio Memento.app/Contents/MacOS/nuvio-memento")
    } else {
        dirs::executable_dir().unwrap_or_else(|| home.join(".local/bin")).join("nuvio-memento")
    }
}

pub fn is_installed_copy() -> bool {
    let real = |p: PathBuf| std::fs::canonicalize(p).ok();
    std::env::current_exe().ok().and_then(real).is_some_and(|here| real(program()) == Some(here))
}

/// Copies this program to its place and adds it to the menu. Answers with what to do next.
pub fn install(paths: &Paths) -> Result<String> {
    let target = program();
    let folder = target.parent().context("no folder")?;
    std::fs::create_dir_all(folder)?;
    if !is_installed_copy() {
        let new = folder.join(format!(".nuvio-memento-{}", std::process::id()));
        std::fs::copy(std::env::current_exe()?, &new).with_context(|| format!("could not write to {}", folder.display()))?;
        make_executable(&new)?;
        replace(&new, &target)?;
    }
    let name = menu(paths)?;
    let seen = seen(paths);
    State::change(paths, |s| {
        s.installed = seen;
        // This may be a repaired build.
        s.flags.clear();
        s.checked = 0;
    });
    Ok(name)
}

/// After an update of nuvio-memento or of Nuvio, the menu may need something new.
pub fn refresh(paths: &Paths) {
    if is_installed_copy() && State::load(paths).installed != env!("CARGO_PKG_VERSION") {
        match menu(paths) {
            Ok(_) => {
                let seen = seen(paths);
                State::change(paths, |s| s.installed = seen);
            }
            Err(e) => crate::log!("the menu entry was not renewed: {e:#}"),
        }
    }
}

/// The version that made the menu entry. The icon is Nuvio's, so without a Nuvio it is made again later.
fn seen(paths: &Paths) -> String {
    if nuvio::find(paths, "").is_empty() { String::new() } else { env!("CARGO_PKG_VERSION").into() }
}

/// Settings and dictionaries stay, unless `everything` is asked for.
pub fn uninstall(paths: &Paths, everything: bool) -> Result<()> {
    remove_menu(paths)?;
    if everything {
        for folder in [&paths.config, &paths.cache, &paths.data, &paths.run] {
            if folder.exists() {
                std::fs::remove_dir_all(folder).with_context(|| format!("could not remove {}", folder.display()))?;
            }
        }
    }
    let program = program();
    if program.exists() {
        remove_program(&program)?;
    }
    Ok(())
}

pub fn make_executable(file: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))?;
    }
    let _ = file;
    Ok(())
}

/// Puts a program in the place of another one, which may be running.
pub fn replace(new: &Path, target: &Path) -> Result<()> {
    if cfg!(windows) && target.exists() {
        // Windows keeps a running program from being overwritten, but not from being renamed.
        let mut old = target.as_os_str().to_owned();
        old.push(format!(".old{}", std::process::id()));
        std::fs::rename(target, &old)?;
        if let Err(e) = std::fs::rename(new, target) {
            let _ = std::fs::rename(&old, target);
            return Err(e.into());
        }
        return Ok(());
    }
    std::fs::rename(new, target)?;
    Ok(())
}

/// Removes programs that were replaced while they were running.
pub fn clean() {
    let program = program();
    if !cfg!(windows) || !is_installed_copy() {
        return;
    }
    for entry in program.parent().and_then(|f| std::fs::read_dir(f).ok()).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().contains(".exe.old") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[allow(dead_code)]
fn quietly(command: &mut Command) -> bool {
    crate::desktop::hidden(command).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

// ---- Linux: menu entries ----

/// An entry in the user's folder is used instead of the system's entry of the same name. That way
/// the Nuvio that is already in the menu, the task bar or the favourites starts with the mod.
#[cfg(target_os = "linux")]
mod system {
    use super::*;

    const MARK: &str = "X-Nuvio-Memento=true";
    const OWN: &str = "nuvio-memento.desktop";
    const PLAIN: &str = "[Desktop Entry]\nType=Application\nName=Nuvio\nComment=Nuvio Media Player\nExec=nuvio %u\nIcon=video-x-generic\nTerminal=false\n\
                         Categories=AudioVideo;\nStartupNotify=true\nStartupWMClass=com-nuvio-app-MainKt\nMimeType=x-scheme-handler/nuvio;x-scheme-handler/stremio;\n";

    fn folder() -> Result<PathBuf> {
        Ok(dirs::data_dir().context("no data folder")?.join("applications"))
    }

    fn kept(paths: &Paths) -> PathBuf {
        paths.data.join("menu")
    }

    fn is_ours(text: &str) -> bool {
        text.lines().any(|l| l.trim() == MARK)
    }

    pub fn menu(paths: &Paths) -> Result<String> {
        let folder = folder()?;
        std::fs::create_dir_all(&folder)?;
        let mut done: Vec<std::ffi::OsString> = Vec::new();
        for entry in nuvio::menu_entries() {
            let Some(name) = entry.file_name().map(ToOwned::to_owned) else { continue };
            let Ok(mut text) = std::fs::read_to_string(&entry) else { continue };
            // The first entry that is not ours is the one the user had.
            if done.contains(&name) {
                continue;
            }
            let (target, before) = (folder.join(&name), kept(paths).join(&name));
            if is_ours(&text) {
                match std::fs::read_to_string(&before) {
                    Ok(kept) => text = kept,
                    Err(_) => continue,
                }
            } else if entry == target {
                std::fs::create_dir_all(kept(paths))?;
                std::fs::copy(&entry, &before)?;
            }
            crate::config::write_atomic(&target, with_us(&text, &program(), None).as_bytes())?;
            done.push(name);
        }
        if done.is_empty() && !nuvio::menu_entries().iter().any(|e| std::fs::read_to_string(e).is_ok_and(|t| is_ours(&t))) {
            // Only a downloaded Nuvio, or none yet: it brings its own entry and icon.
            let unpacked = nuvio::managed(paths).first().map(|(tag, _)| nuvio::managed_folder(paths).join(tag));
            let text = unpacked.as_ref().and_then(|f| std::fs::read_to_string(f.join("Nuvio.desktop")).ok()).unwrap_or_else(|| PLAIN.into());
            let icon = paths.data.join("nuvio.png");
            let has_icon = unpacked.is_some_and(|f| std::fs::copy(f.join("Nuvio.png"), &icon).is_ok());
            let text = without_types(&text, opens_elsewhere);
            std::fs::write(folder.join(OWN), with_us(&text, &program(), has_icon.then_some(icon.as_path())))?;
            renew_database(&folder);
        }
        Ok("Start Nuvio from the menu".into())
    }

    /// Desktops find the program for a link in it. Only an entry with a name of its own needs this: the
    /// others are in the system's database, and the user's one goes before that, so writing it would
    /// take links and files away from other programs.
    fn renew_database(folder: &Path) {
        quietly(Command::new("update-desktop-database").arg(folder));
    }

    fn opens_elsewhere(kind: &str) -> bool {
        let answer = Command::new("xdg-mime").args(["query", "default", kind]).stdin(Stdio::null()).stderr(Stdio::null()).output();
        answer.is_ok_and(|a| !matches!(String::from_utf8_lossy(&a.stdout).trim(), "" | OWN))
    }

    /// Links that another program opens stay with it.
    fn without_types(text: &str, taken: impl Fn(&str) -> bool) -> String {
        let keep = |types: &str| types.split_terminator(';').filter(|t| !taken(t)).map(|t| format!("{t};")).collect::<String>();
        text.lines().map(|l| l.strip_prefix("MimeType=").map_or(l.to_string(), |types| format!("MimeType={}", keep(types))) + "\n").collect()
    }

    pub fn remove_menu(paths: &Paths) -> Result<()> {
        let folder = folder()?;
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "desktop") || !std::fs::read_to_string(&path).is_ok_and(|t| is_ours(&t)) {
                continue;
            }
            let before = kept(paths).join(entry.file_name());
            if before.exists() {
                std::fs::copy(&before, &path)?;
                std::fs::remove_file(before)?;
            } else {
                std::fs::remove_file(&path)?;
            }
            if entry.file_name() == OWN {
                renew_database(&folder);
            }
        }
        Ok(())
    }

    pub fn remove_program(program: &Path) -> Result<()> {
        Ok(std::fs::remove_file(program)?)
    }

    /// The same entry, starting this program.
    fn with_us(text: &str, program: &Path, icon: Option<&Path>) -> String {
        let opens = text.lines().any(|l| l.starts_with("MimeType="));
        let mut out = String::new();
        for line in text.lines() {
            let line = line.trim_end();
            if let Some(exec) = line.strip_prefix("Exec=") {
                let code = ["%u", "%U", "%f", "%F"].into_iter().find(|c| exec.contains(c)).or(opens.then_some("%u"));
                out.push_str(&format!("Exec={} run", quote(program)));
                if let Some(code) = code {
                    out.push(' ');
                    out.push_str(code);
                }
            } else if line.starts_with("TryExec=") || line.starts_with("DBusActivatable=") || line == MARK {
                continue;
            } else if let (Some(icon), true) = (icon, line.starts_with("Icon=")) {
                out.push_str(&format!("Icon={}", icon.display()));
            } else {
                out.push_str(line);
                if line == "[Desktop Entry]" {
                    out.push('\n');
                    out.push_str(MARK);
                }
            }
            out.push('\n');
        }
        out
    }

    /// As the rules for menu entries want it.
    fn quote(path: &Path) -> String {
        let text = path.to_string_lossy().replace('%', "%%");
        if text.chars().all(|c| c.is_alphanumeric() || "/._-+%".contains(c)) {
            return text;
        }
        let escaped: String = text.chars().flat_map(|c| if "\"`$\\".contains(c) { vec!['\\', c] } else { vec![c] }).collect();
        // Backslashes are read twice.
        format!("\"{}\"", escaped.replace('\\', "\\\\"))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn entries_start_us_instead() {
            let text = "[Desktop Entry]\nType=Application\nName=Nuvio\nExec=/opt/nuvio-desktop/nuvio-desktop.AppImage\nTryExec=/opt/x\nMimeType=x-scheme-handler/nuvio;\n";
            let out = with_us(text, Path::new("/home/me/.local/bin/nuvio-memento"), None);
            assert_eq!(
                out,
                "[Desktop Entry]\nX-Nuvio-Memento=true\nType=Application\nName=Nuvio\nExec=/home/me/.local/bin/nuvio-memento run %u\nMimeType=x-scheme-handler/nuvio;\n"
            );
            assert!(is_ours(&out));
            assert_eq!(with_us(&out, Path::new("/home/me/.local/bin/nuvio-memento"), None), out);
            let flatpak =
                "[Desktop Entry]\nExec=/usr/bin/flatpak run --command=Nuvio --file-forwarding com.nuvio.media.desktop @@u %U @@\nDBusActivatable=true\n";
            assert_eq!(with_us(flatpak, Path::new("/home/a b/n"), None), "[Desktop Entry]\nX-Nuvio-Memento=true\nExec=\"/home/a b/n\" run %U\n");
        }

        #[test]
        fn links_stay_where_they_open() {
            let taken = |kind: &str| kind.ends_with("/stremio");
            assert_eq!(
                without_types("[Desktop Entry]\nMimeType=x-scheme-handler/nuvio;x-scheme-handler/stremio;\n", taken),
                "[Desktop Entry]\nMimeType=x-scheme-handler/nuvio;\n"
            );
        }
    }
}

// ---- Windows: a shortcut in the start menu and an entry in the list of installed programs ----

#[cfg(windows)]
mod system {
    use super::*;

    const LIST: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\nuvio-memento";

    fn shortcut() -> Result<PathBuf> {
        Ok(dirs::config_dir().context("no start menu")?.join(r"Microsoft\Windows\Start Menu\Programs\Nuvio Memento.lnk"))
    }

    pub fn menu(paths: &Paths) -> Result<String> {
        let link = shortcut()?;
        let program = program();
        // The icon of Nuvio, which is what this starts.
        let icon = nuvio::find(paths, "").first().map_or_else(|| program.clone(), |n| n.path.clone());
        let script = "$s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:NM_LINK); $s.TargetPath = $env:NM_TARGET; \
                      $s.Arguments = 'run'; $s.IconLocation = $env:NM_ICON; $s.Description = 'Nuvio with Japanese study tools'; $s.Save()";
        let made = quietly(
            Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
                .env("NM_LINK", &link)
                .env("NM_TARGET", &program)
                .env("NM_ICON", format!("{},0", icon.display())),
        );
        if !made || !link.exists() {
            anyhow::bail!("the shortcut in the start menu could not be made");
        }
        let program = program.display().to_string();
        for (name, value) in [
            ("DisplayName", "Nuvio Memento".to_string()),
            ("DisplayVersion", env!("CARGO_PKG_VERSION").to_string()),
            ("DisplayIcon", program.clone()),
            ("Publisher", env!("CARGO_PKG_AUTHORS").to_string()),
            ("UninstallString", format!("\"{program}\" uninstall")),
            ("URLInfoAbout", env!("CARGO_PKG_REPOSITORY").to_string()),
        ] {
            quietly(Command::new("reg").args(["add", LIST, "/f", "/v", name, "/d", &value]));
        }
        for name in ["NoModify", "NoRepair"] {
            quietly(Command::new("reg").args(["add", LIST, "/f", "/v", name, "/t", "REG_DWORD", "/d", "1"]));
        }
        Ok("Start Nuvio Memento from the start menu".into())
    }

    pub fn remove_menu(_: &Paths) -> Result<()> {
        let link = shortcut()?;
        if link.exists() {
            std::fs::remove_file(link)?;
        }
        quietly(Command::new("reg").args(["delete", LIST, "/f"]));
        Ok(())
    }

    /// A program that runs cannot be removed. Something hidden waits until the last one has ended, which
    /// may take a while: the uninstaller keeps its window open, and Nuvio may be running.
    pub fn remove_program(program: &Path) -> Result<()> {
        let script = "$folder = Split-Path $env:NM_PROGRAM; \
                      Get-Process nuvio-memento -ErrorAction SilentlyContinue | Where-Object Path -eq $env:NM_PROGRAM | Wait-Process; \
                      foreach ($i in 1..20) { if (Test-Path $folder) { Start-Sleep -Milliseconds 300; \
                      Remove-Item -LiteralPath $folder -Recurse -Force -ErrorAction SilentlyContinue } }";
        let mut command = Command::new("powershell");
        command.args(["-NoProfile", "-NonInteractive", "-Command", script]).env("NM_PROGRAM", program).current_dir(std::env::temp_dir());
        crate::desktop::hidden(&mut command).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
        Ok(())
    }
}

// ---- macOS: a small app around the program ----

#[cfg(target_os = "macos")]
mod system {
    use super::*;

    const PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Nuvio Memento</string>
  <key>CFBundleIdentifier</key><string>io.github.rotero08.nuvio-memento</string>
  <key>CFBundleExecutable</key><string>nuvio-memento</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>VERSION</string>
  <key>LSUIElement</key><true/>
</dict>
</plist>
"#;

    fn contents() -> Result<PathBuf> {
        Ok(program().parent().and_then(Path::parent).context("no folder")?.to_path_buf())
    }

    pub fn menu(paths: &Paths) -> Result<String> {
        let contents = contents()?;
        std::fs::create_dir_all(contents.join("Resources"))?;
        std::fs::write(contents.join("Info.plist"), PLIST.replace("VERSION", env!("CARGO_PKG_VERSION")))?;
        // The icon of Nuvio, which is what this starts.
        let resources = nuvio::find(paths, "").first().and_then(|n| Some(n.path.parent()?.parent()?.join("Resources")));
        let icon = resources.and_then(|r| std::fs::read_dir(r).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "icns")));
        if let Some(icon) = icon {
            let _ = std::fs::copy(icon, contents.join("Resources/icon.icns"));
        }
        Ok("Open Nuvio Memento in the Applications folder of your home".into())
    }

    pub fn remove_menu(_: &Paths) -> Result<()> {
        Ok(())
    }

    pub fn remove_program(_: &Path) -> Result<()> {
        Ok(std::fs::remove_dir_all(contents()?.parent().context("no folder")?)?)
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod system {
    use super::*;

    pub fn menu(_: &Paths) -> Result<String> {
        Ok("Start nuvio-memento".into())
    }

    pub fn remove_menu(_: &Paths) -> Result<()> {
        Ok(())
    }

    pub fn remove_program(program: &Path) -> Result<()> {
        Ok(std::fs::remove_file(program)?)
    }
}

use system::{menu, remove_menu, remove_program};
