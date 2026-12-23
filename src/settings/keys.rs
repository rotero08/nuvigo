//! Key combinations, read the same way as in the player page (`readKeys` in memento.js).

use anyhow::{Result, bail};

const MODIFIERS: [(&str, &[&str]); 4] =
    [("Ctrl", &["ctrl", "control"]), ("Alt", &["alt", "option"]), ("Shift", &["shift"]), ("Super", &["super", "meta", "cmd", "command", "win"])];

/// Other names of a key.
const NAMES: [(&str, &str); 23] = [
    ("comma", ","),
    ("period", "."),
    ("dot", "."),
    ("space", " "),
    ("plus", "+"),
    ("minus", "-"),
    ("equal", "="),
    ("slash", "/"),
    ("backslash", "\\"),
    ("semicolon", ";"),
    ("quote", "'"),
    ("backquote", "`"),
    ("del", "delete"),
    ("ins", "insert"),
    ("esc", "escape"),
    ("return", "enter"),
    ("left", "arrowleft"),
    ("right", "arrowright"),
    ("up", "arrowup"),
    ("down", "arrowdown"),
    ("pgup", "pageup"),
    ("pgdn", "pagedown"),
    ("pgdown", "pagedown"),
];

/// Keys that have a name instead of a letter.
const LONG: [&str; 18] = [
    "delete",
    "insert",
    "escape",
    "enter",
    "arrowleft",
    "arrowright",
    "arrowup",
    "arrowdown",
    "pageup",
    "pagedown",
    "home",
    "end",
    "tab",
    "backspace",
    "contextmenu",
    "pause",
    "scrolllock",
    "printscreen",
];

/// One spelling for each combination, to compare them. None for a key that is off.
pub fn plain(combination: &str) -> Option<String> {
    let parts: Vec<String> = combination.split('+').map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()).collect();
    let (key, modifiers) = parts.split_last()?;
    let key = NAMES.iter().find(|n| n.0 == key).map_or(key.as_str(), |n| n.1);
    let held: Vec<&str> = MODIFIERS.iter().filter(|m| modifiers.iter().any(|p| m.1.contains(&p.as_str()))).map(|m| m.0).collect();
    Some(format!("{}:{key}", held.join("+")))
}

pub fn check(combination: &str) -> Result<()> {
    let parts: Vec<String> = combination.split('+').map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()).collect();
    let Some((key, modifiers)) = parts.split_last() else { bail!("Press a key") };
    let modifier = |name: &str| MODIFIERS.iter().any(|m| m.1.contains(&name));
    if modifier(key) {
        bail!("“{combination}” needs one more key, for example {combination}+D");
    }
    if let Some(unknown) = modifiers.iter().find(|m| !modifier(m)) {
        bail!("“{combination}” is not a key combination: “{unknown}” is not Ctrl, Alt, Shift or Super");
    }
    let key = NAMES.iter().find(|n| n.0 == key).map_or(key.as_str(), |n| n.1);
    let function = key.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=24).contains(&n));
    if key.chars().count() != 1 && !function && !LONG.contains(&key) && !key.starts_with("media") && !key.starts_with("audio") {
        bail!("“{combination}” is not a key combination. Write it like Ctrl+D, Shift+F3 or Delete");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellings() {
        assert_eq!(plain("Ctrl+Comma"), plain("control + ,"));
        assert_eq!(plain("Shift+Ctrl+Left"), plain("Ctrl+Shift+ArrowLeft"));
        assert_ne!(plain("Ctrl+1"), plain("Alt+1"));
        assert_eq!(plain(""), None);
        for good in ["Ctrl+D", "Shift+F3", "Delete", "Ctrl+Comma", "Alt+A", "ñ", "F12", "Ctrl+Plus", "MediaPlayPause", "Super+Space"] {
            check(good).unwrap();
        }
        for bad in ["", "Ctrl", "Ctrl+Shift", "Hyper+D", "Ctrl+Fly", "F30"] {
            assert!(check(bad).is_err(), "{bad}");
        }
    }
}
