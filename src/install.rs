//! Puts Nuvigo in the user's own folders and in the menu, and takes it away again.
//! No administrator is needed, and a Nuvio that is installed stays the way it is.

use crate::nuvio::{self, State};
use crate::paths::Paths;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Where the installed copy lives.
pub fn program() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_default();
    if cfg!(windows) {
        dirs::data_local_dir().unwrap_or(home).join("Programs").join("nuvigo").join("nuvigo.exe")
    } else if cfg!(target_os = "macos") {
        home.join("Applications/Nuvigo.app/Contents/MacOS/nuvigo")
    } else {
        dirs::executable_dir().unwrap_or_else(|| home.join(".local/bin")).join("nuvigo")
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
        let new = folder.join(format!(".nuvigo-{}", std::process::id()));
        std::fs::copy(std::env::current_exe()?, &new).with_context(|| format!("could not write to {}", folder.display()))?;
        make_executable(&new)?;
        replace(&new, &target)?;
    }
    let next = menu()?;
    crate::before::remove(paths)?;
    State::change(paths, |s| {
        s.installed = env!("CARGO_PKG_VERSION").into();
        // This may be a repaired build.
        s.flags.clear();
        s.checked = 0;
    });
    Ok(next)
}

/// After an update the menu may need something new.
pub fn refresh(paths: &Paths) {
    if is_installed_copy() && State::load(paths).installed != env!("CARGO_PKG_VERSION") {
        match menu() {
            Ok(_) => State::change(paths, |s| s.installed = env!("CARGO_PKG_VERSION").into()),
            Err(e) => crate::log!("the menu entry was not renewed: {e:#}"),
        }
    }
}

/// Settings and dictionaries stay, unless `everything` is asked for.
pub fn uninstall(paths: &Paths, everything: bool) -> Result<()> {
    remove_menu()?;
    // What can be downloaded or made again. One that is open keeps its files on Windows.
    for folder in [&nuvio::managed_folder(paths), &paths.cache] {
        let _ = std::fs::remove_dir_all(folder);
    }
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

// ---- Linux: a menu entry ----

#[cfg(target_os = "linux")]
mod system {
    use super::*;

    const ENTRY: &str = "nuvigo.desktop";
    /// The task bar finds the entry by the class of the window, which Brand.java sets.
    const TEXT: &str = "[Desktop Entry]\nType=Application\nName=Nuvigo\nGenericName=Media Player\nComment=Learn languages with films and series\n\
                        Exec=PROGRAM run %u\nIcon=ICON\nTerminal=false\nCategories=AudioVideo;Video;Player;\n\
                        Keywords=Nuvio;Language;Subtitles;Anki;Dictionary;\nMimeType=LINKS\nStartupNotify=true\nStartupWMClass=nuvigo\n";
    /// Nuvio opens these as well.
    const LINKS: [&str; 2] = ["x-scheme-handler/nuvio", "x-scheme-handler/stremio"];

    fn data() -> Result<PathBuf> {
        dirs::data_dir().context("no data folder")
    }

    /// In the theme that all others fall back to.
    fn icons(data: &Path) -> [(PathBuf, &'static [u8]); 2] {
        let theme = data.join("icons/hicolor");
        [
            (theme.join("256x256/apps/nuvigo.png"), include_bytes!("../assets/brand/icon.png")),
            (theme.join("scalable/apps/nuvigo.svg"), include_bytes!("../assets/brand/icon.svg")),
        ]
    }

    pub fn icon() -> Option<PathBuf> {
        data().ok().map(|data| icons(&data)[0].0.clone()).filter(|file| file.exists())
    }

    pub fn menu() -> Result<String> {
        let data = data()?;
        for (file, picture) in icons(&data) {
            std::fs::create_dir_all(file.parent().context("no folder")?)?;
            crate::config::write_atomic(&file, picture)?;
        }
        let folder = data.join("applications");
        std::fs::create_dir_all(&folder)?;
        // Links that another program opens stay with it.
        let links: String = LINKS.iter().filter(|kind| !opens_elsewhere(kind)).map(|kind| format!("{kind};")).collect();
        crate::config::write_atomic(&folder.join(ENTRY), entry(&program(), &icons(&data)[0].0, &links).as_bytes())?;
        if !links.is_empty() {
            renew_database(&folder);
        }
        Ok("Start Nuvigo from the menu".into())
    }

    /// The whole path of the icon: a desktop that is running does not look into new folders of the theme.
    fn entry(program: &Path, icon: &Path, links: &str) -> String {
        let text = TEXT.replace("PROGRAM", &quote(program)).replace("ICON", &icon.to_string_lossy());
        if links.is_empty() { text.replace("MimeType=LINKS\n", "") } else { text.replace("LINKS", links) }
    }

    /// Desktops find the program for a link in it.
    pub fn renew_database(folder: &Path) {
        quietly(Command::new("update-desktop-database").arg(folder));
    }

    fn opens_elsewhere(kind: &str) -> bool {
        let answer = Command::new("xdg-mime").args(["query", "default", kind]).stdin(Stdio::null()).stderr(Stdio::null()).output();
        answer.is_ok_and(|a| !matches!(String::from_utf8_lossy(&a.stdout).trim(), "" | ENTRY))
    }

    pub fn remove_menu() -> Result<()> {
        let data = data()?;
        let folder = data.join("applications");
        for file in icons(&data).into_iter().map(|icon| icon.0).chain([folder.join(ENTRY)]) {
            if file.exists() {
                std::fs::remove_file(file)?;
            }
        }
        if folder.join("mimeinfo.cache").exists() {
            renew_database(&folder);
        }
        Ok(())
    }

    pub fn remove_program(program: &Path) -> Result<()> {
        Ok(std::fs::remove_file(program)?)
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
        fn the_entry_starts_the_program() {
            let icon = Path::new("/home/me/.local/share/icons/hicolor/256x256/apps/nuvigo.png");
            let text = entry(Path::new("/home/me/.local/bin/nuvigo"), icon, "x-scheme-handler/nuvio;");
            assert!(text.contains("\nExec=/home/me/.local/bin/nuvigo run %u\nIcon=/home/me/.local/share/icons/"), "{text}");
            assert!(text.contains("\nMimeType=x-scheme-handler/nuvio;\n"), "{text}");
            let text = entry(Path::new("/home/a b/50%/nuvigo"), icon, "");
            assert!(text.contains("\nExec=\"/home/a b/50%%/nuvigo\" run %u\n") && !text.contains("MimeType"), "{text}");
        }
    }
}

// ---- Windows: a shortcut in the start menu and an entry in the list of installed programs ----

#[cfg(windows)]
mod system {
    use super::*;
    use std::mem::ManuallyDrop;
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile};
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, SHStrDupW, ShellLink};
    use windows::core::{HSTRING, Interface, w};

    const LIST: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\nuvigo";
    /// The windows of Nuvio have the same one, from Brand.java. When somebody pins such a window to the task bar,
    /// Windows takes the shortcut with this ID.
    const APP: &str = "DelfosT.Nuvigo";

    fn shortcut() -> Result<PathBuf> {
        Ok(dirs::config_dir().context("no start menu")?.join(r"Microsoft\Windows\Start Menu\Programs\Nuvigo.lnk"))
    }

    pub fn menu() -> Result<String> {
        let program = program();
        make_shortcut(&shortcut()?, &program).context("the shortcut in the start menu could not be made")?;
        let program = program.display().to_string();
        for (name, value) in [
            ("DisplayName", "Nuvigo".to_string()),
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
        Ok("Start Nuvigo from the start menu".into())
    }

    fn make_shortcut(file: &Path, program: &Path) -> Result<()> {
        std::fs::create_dir_all(file.parent().context("no folder")?)?;
        let program = HSTRING::from(program);
        unsafe {
            // It is no mistake if this was done before.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&program)?;
            link.SetArguments(w!("run"))?;
            link.SetIconLocation(&program, 0)?;
            link.SetDescription(w!("Learn languages with films and series"))?;
            let text = PROPVARIANT_0_0_0 { pwszVal: SHStrDupW(&HSTRING::from(APP))? };
            let text = PROPVARIANT_0_0 { vt: VT_LPWSTR, Anonymous: text, ..Default::default() };
            let properties: IPropertyStore = link.cast()?;
            properties.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT { Anonymous: PROPVARIANT_0 { Anonymous: ManuallyDrop::new(text) } })?;
            properties.Commit()?;
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(file), true)?;
        }
        Ok(())
    }

    pub fn remove_menu() -> Result<()> {
        remove_entry(&shortcut()?, LIST)
    }

    pub fn remove_entry(shortcut: &Path, list: &str) -> Result<()> {
        if shortcut.exists() {
            std::fs::remove_file(shortcut)?;
        }
        quietly(Command::new("reg").args(["delete", list, "/f"]));
        Ok(())
    }

    /// A program that runs cannot be removed. Something hidden waits until the last one has ended, which
    /// may take a while: the uninstaller keeps its window open, and Nuvio may be running.
    pub fn remove_program(program: &Path) -> Result<()> {
        let script = "$folder = Split-Path $env:NM_PROGRAM; \
                      Get-Process -ErrorAction SilentlyContinue | Where-Object Path -eq $env:NM_PROGRAM | Wait-Process; \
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

    // The identifier keeps the name that the project's address had at first: to macOS another one would be another app.
    const PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Nuvigo</string>
  <key>CFBundleIdentifier</key><string>io.github.rotero08.nuvigo</string>
  <key>CFBundleExecutable</key><string>nuvigo</string>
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

    pub fn menu() -> Result<String> {
        let contents = contents()?;
        std::fs::create_dir_all(contents.join("Resources"))?;
        std::fs::write(contents.join("Info.plist"), PLIST.replace("VERSION", env!("CARGO_PKG_VERSION")))?;
        std::fs::write(contents.join("Resources/icon.icns"), include_bytes!("../assets/brand/icon.icns"))?;
        Ok("Open Nuvigo in the Applications folder of your home".into())
    }

    pub fn remove_menu() -> Result<()> {
        Ok(())
    }

    /// It is in Name.app/Contents/MacOS.
    pub fn remove_program(program: &Path) -> Result<()> {
        Ok(std::fs::remove_dir_all(program.ancestors().nth(3).context("no folder")?)?)
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod system {
    use super::*;

    pub fn menu() -> Result<String> {
        Ok("Start nuvigo".into())
    }

    pub fn remove_menu() -> Result<()> {
        Ok(())
    }

    pub fn remove_program(program: &Path) -> Result<()> {
        Ok(std::fs::remove_file(program)?)
    }
}

#[cfg(windows)]
pub use system::remove_entry;
pub use system::remove_program;
#[cfg(target_os = "linux")]
pub use system::{icon, renew_database};
use system::{menu, remove_menu};
