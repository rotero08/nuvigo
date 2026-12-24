//! Until version 0.2 this program was nuvio-memento, and stood in the place of Nuvio in the menu. This takes over its
//! settings and dictionaries, gives Nuvio its place back, and removes the rest.

use crate::install;
use crate::paths::Paths;
use anyhow::{Context, Result};
use std::path::PathBuf;
use std::process::Command;

const NAME: &str = "nuvio-memento";

/// Where it installed itself.
fn program() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_default();
    if cfg!(windows) {
        dirs::data_local_dir().unwrap_or(home).join("Programs").join(NAME).join("nuvio-memento.exe")
    } else if cfg!(target_os = "macos") {
        home.join("Applications/Nuvio Memento.app/Contents/MacOS").join(NAME)
    } else {
        dirs::executable_dir().unwrap_or_else(|| home.join(".local/bin")).join(NAME)
    }
}

/// Its last update put this version in its place.
pub fn is_here() -> bool {
    let real = |p: PathBuf| std::fs::canonicalize(p).ok();
    std::env::current_exe().ok().and_then(real).is_some_and(|here| real(program()) == Some(here))
}

/// Moves its folders, if there are no new ones yet.
pub fn take_over(new: &Paths) -> Result<()> {
    if Paths::portable().is_some() {
        return Ok(());
    }
    move_folders(&Paths::named(NAME)?, new)
}

fn move_folders(old: &Paths, new: &Paths) -> Result<()> {
    for (from, to) in [(&old.config, &new.config), (&old.data, &new.data), (&old.cache, &new.cache)] {
        if !from.is_dir() || to.exists() {
            continue;
        }
        std::fs::create_dir_all(to.parent().context("no folder")?)?;
        std::fs::rename(from, to).with_context(|| format!("{} could not be moved to {}. Close Nuvio and try it again", from.display(), to.display()))?;
        let file = new.config_file();
        if to == &new.config
            && let Ok(text) = std::fs::read_to_string(&file)
        {
            crate::config::write_atomic(&file, new_name(&text).as_bytes())?;
        }
    }
    Ok(())
}

/// Only in the comments: the name may also be part of a folder that somebody chose.
fn new_name(settings: &str) -> String {
    let line = |line: &str| match line.split_once('#') {
        Some((setting, comment)) => format!("{setting}#{}", comment.replace("`nuvio-memento", "`nuvigo").replace(NAME, "Nuvigo")),
        None => line.to_string(),
    };
    settings.split('\n').map(line).collect::<Vec<_>>().join("\n")
}

/// Removes the old program and what it put in the menu.
pub fn remove(paths: &Paths) -> Result<()> {
    remove_menu(paths)?;
    let program = program();
    if program.exists() {
        install::remove_program(&program)?;
    }
    Ok(())
}

/// Nuvio's own entries were kept in the folder that has been taken over.
#[cfg(target_os = "linux")]
fn remove_menu(paths: &Paths) -> Result<()> {
    let folder = dirs::data_dir().context("no data folder")?.join("applications");
    let kept = paths.data.join("menu");
    for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if !std::fs::read_to_string(&path).is_ok_and(|text| text.lines().any(|line| line.trim() == "X-Nuvio-Memento=true")) {
            continue;
        }
        let before = kept.join(entry.file_name());
        if before.exists() {
            std::fs::copy(before, &path)?;
        } else {
            std::fs::remove_file(&path)?;
        }
        if entry.file_name() == "nuvio-memento.desktop" {
            install::renew_database(&folder);
        }
    }
    let _ = std::fs::remove_dir_all(kept);
    let _ = std::fs::remove_file(paths.data.join("nuvio.png"));
    Ok(())
}

#[cfg(windows)]
fn remove_menu(_: &Paths) -> Result<()> {
    let shortcut = dirs::config_dir().context("no start menu")?.join(r"Microsoft\Windows\Start Menu\Programs\Nuvio Memento.lnk");
    if shortcut.exists() {
        install::remove_entry(&shortcut, r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\nuvio-memento")?;
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "linux")))]
fn remove_menu(_: &Paths) -> Result<()> {
    Ok(())
}

/// Goes on in the installed copy, with what this one was asked to do.
pub fn hand_over() -> Result<()> {
    let mut command = Command::new(install::program());
    command.args(std::env::args_os().skip(1));
    #[cfg(unix)]
    return Err(std::os::unix::process::CommandExt::exec(&mut command).into());
    #[cfg(not(unix))]
    std::process::exit(command.status()?.code().unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_dictionaries_come_along() {
        let home = std::env::temp_dir().join(format!("nuvigo-test-{}-before", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let paths = |name: &str| Paths {
            config: home.join("config").join(name),
            data: home.join("data").join(name),
            cache: home.join("cache").join(name),
            run: home.join("run").join(name),
        };
        let (old, new) = (paths(NAME), paths("nuvigo"));
        old.create().unwrap();
        std::fs::write(old.config_file(), "# nuvio-memento settings\nfolder = \"/a/nuvio-memento\"  # see `nuvio-memento config check`\n").unwrap();
        std::fs::write(old.dictionaries().join("one"), "").unwrap();
        move_folders(&old, &new).unwrap();
        assert_eq!(std::fs::read_to_string(new.config_file()).unwrap(), "# Nuvigo settings\nfolder = \"/a/nuvio-memento\"  # see `nuvigo config check`\n");
        assert!(new.dictionaries().join("one").exists() && !old.config.exists() && !old.data.exists());
        // What is there already stays.
        old.create().unwrap();
        std::fs::write(old.config_file(), "other").unwrap();
        move_folders(&old, &new).unwrap();
        assert!(std::fs::read_to_string(new.config_file()).unwrap().starts_with("# Nuvigo") && old.config_file().exists());
        std::fs::remove_dir_all(home).unwrap();
    }
}
