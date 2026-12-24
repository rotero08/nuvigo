//! Takes over the settings, Anki profiles and dictionaries of Memento. Its files are only read.

use crate::config;
use crate::dict::import;
use crate::paths::Paths;
use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use toml_edit::{Array, ArrayOfTables, Item, Table, value};

pub struct Memento {
    config: PathBuf,
    data: PathBuf,
}

/// Looks in the usual places, or in the given folder.
pub fn find(chosen: Option<&Path>) -> Option<Memento> {
    let home = dirs::home_dir()?;
    let mut places: Vec<(PathBuf, PathBuf)> = Vec::new();
    if let Some(folder) = chosen {
        places.push((folder.into(), folder.into()));
        places.push((folder.join("config/memento"), folder.join("data/memento")));
    } else if cfg!(target_os = "linux") {
        let flatpak = home.join(".var/app/io.github.ripose_jp.Memento");
        places.push((flatpak.join("config/memento"), flatpak.join("data/memento")));
        places.push((dirs::config_dir()?.join("memento"), dirs::data_dir()?.join("memento")));
    } else {
        for base in [dirs::data_local_dir(), dirs::preference_dir(), dirs::data_dir()].into_iter().flatten() {
            places.push((base.join("memento"), base.join("memento")));
        }
    }
    places
        .into_iter()
        .map(|(config, data)| Memento { config, data })
        .find(|m| m.anki().is_file() || m.dictionaries().is_file() || m.settings_file().is_file())
}

impl Memento {
    fn anki(&self) -> PathBuf {
        self.config.join("anki_connect.json")
    }

    fn settings_file(&self) -> PathBuf {
        self.config.join("memento.conf")
    }

    pub fn dictionaries(&self) -> PathBuf {
        self.data.join("dictionaries.sqlite")
    }

    pub fn describe(&self) -> String {
        self.config.display().to_string()
    }

    /// Names are "group/key".
    fn settings(&self) -> BTreeMap<String, String> {
        if cfg!(windows) && !self.settings_file().exists() {
            // Memento keeps them in the registry there.
            let output = crate::desktop::hidden(std::process::Command::new("reg").args(["query", r"HKCU\Software\memento\memento", "/s"])).output();
            return output.map(|o| read_registry(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default();
        }
        std::fs::read_to_string(self.settings_file()).map(|t| read_ini(&t)).unwrap_or_default()
    }
}

/// What came of taking over the settings.
pub struct Taken {
    /// The file with the settings from before, if they were not the default ones.
    pub kept: Option<PathBuf>,
    /// What is left to do by hand.
    pub notes: Vec<String>,
}

impl Memento {
    /// None if Memento has none.
    pub fn import_dictionaries(&self, paths: &Paths, progress: import::Progress) -> Result<Option<Vec<import::MementoDictionary>>> {
        if !self.dictionaries().is_file() {
            return Ok(None);
        }
        import::memento(&self.dictionaries(), &paths.dictionaries(), progress).map(Some)
    }

    /// Changes the config file to Memento's settings. `dictionaries` are the ones that came over.
    pub fn import_settings(&self, paths: &Paths, dictionaries: Option<&[import::MementoDictionary]>) -> Result<Taken> {
        let file = paths.config_file();
        config::ensure(&file)?;
        let before = std::fs::read_to_string(&file)?;
        let (mut text, notes) = convert(self, &before)?;
        if let Some(list) = dictionaries {
            let off: Array = list.iter().filter(|d| !d.enabled).map(|d| d.title.as_str()).collect();
            text = config::set_in(&text, "dictionaries.disabled", off.into())?;
        }
        config::parse(&text)?;
        let kept = file.with_extension("before-import.toml");
        let own = before != config::DEFAULT && before != text;
        if own {
            std::fs::write(&kept, before)?;
        }
        config::write_atomic(&file, text.as_bytes())?;
        Ok(Taken { kept: own.then_some(kept), notes })
    }
}

/// Changes the text of a config file to Memento's settings. Also answers with what is left to do by hand.
fn convert(memento: &Memento, text: &str) -> Result<(String, Vec<String>)> {
    let old = memento.settings();
    let anki: Value = std::fs::read(memento.anki()).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default();
    convert_values(&old, &anki, text)
}

fn convert_values(old: &BTreeMap<String, String>, anki: &Value, text: &str) -> Result<(String, Vec<String>)> {
    let get = |key: &str| old.get(key).map(String::as_str);
    let on = |key: &str| get(key).map(|v| v == "true" || v == "1");
    let number = |key: &str| get(key).and_then(|v| v.parse::<f64>().ok());
    let one_of = |key: &str, names: &[&'static str]| get(key).and_then(|v| v.parse::<usize>().ok()).and_then(|i| names.get(i).copied());
    let font = |key: &str| get(key).and_then(Font::read);
    let mut notes = Vec::new();
    let mut new: Vec<(String, toml_edit::Value)> = Vec::new();
    macro_rules! set {
        ($name:expr, $value:expr) => {
            if let Some(v) = $value {
                new.push(($name.into(), v.into()));
            }
        };
    }

    set!("search.method", one_of("search/method", &["hover", "modifier"]));
    set!("search.modifier", one_of("search/modifier", &["alt", "ctrl", "shift", "super"]));
    set!("search.delay", number("search/delay").map(|d| d as i64));
    set!("search.middle-click", on("search/middle-mouse-scan"));
    // With "hide-bar" Memento's subtitles are only there while paused, so there is nothing left to pause.
    let pauses = on("search/hover-pause").map(|p| p && on("search/hide-bar") != Some(true));
    set!("search.pause-on-hover", pauses);
    set!("search.resume-after-hover", pauses.filter(|p| *p).map(|_| false));
    set!("popup.auto-play-audio", on("search/auto-play-audio"));
    set!("popup.glossary-style", one_of("search/list-result", &["bullets", "lines", "pipes"]));
    set!("popup.show-checkboxes", on("search/show-anki-glossary-checkbox"));
    set!("popup.theme", one_of("interface/theme", &["dark", "dark", "light"]));
    set!("popup.width", number("interface/sub-popup-width").map(|n| n as i64));
    set!("popup.height", number("interface/sub-popup-height").map(|n| n as i64));
    for (from, size, family) in [
        ("interface/search-glossary-font", "popup.glossary-size", Some("popup.font")),
        ("interface/search-expression-font", "popup.expression-size", Some("popup.expression-font")),
        ("interface/search-kanji-font", "popup.kanji-size", Some("popup.kanji-font")),
        ("interface/search-reading-font", "popup.reading-size", None),
        ("interface/search-conj-font", "popup.conjugation-size", None),
        ("interface/search-tag-font", "popup.tag-size", None),
        ("interface/sub-list-primary-font", "subtitle-list.text-size", None),
    ] {
        if let Some(font) = font(from) {
            set!(size, Some(font.pixels()));
            if let Some(family) = family {
                set!(family, Some(font.family));
            }
        }
    }

    set!("subtitle.remove", get("search/remove-regex").filter(|r| !r.is_empty()).map(|r| Array::from_iter([r])));
    set!("subtitle.join-lines", on("search/replace-lines"));
    set!("subtitle.line-separator", get("search/replace-with").filter(|_| on("search/replace-lines") == Some(true)));
    set!("subtitle.pause-at-end", on("behavior/subtitle-pause"));
    set!("subtitle.primary.furigana", on("search/subtitle-furigana"));
    let scale = number("interface/sub-scale");
    set!("subtitle.primary.size", scale);
    set!("subtitle.primary.offset", number("interface/sub-offset"));
    if let Some(font) = font("interface/sub-font") {
        set!("subtitle.primary.bold", Some(font.bold));
        set!("subtitle.secondary.font", Some(font.family.clone()));
        set!("subtitle.primary.font", Some(font.family));
    }
    // Memento's outline is in pixels, half of it hidden behind the text. Here it grows with the text.
    let outline = number("interface/sub-stroke").map(|s| s / 2.0 / (scale.unwrap_or(0.05).max(0.005) * 1080.0));
    set!("subtitle.primary.outline", outline.map(|o| (o * 1000.0).round() / 1000.0));
    for (from, to) in [("sub-text-color", "color"), ("sub-bg-color", "background"), ("sub-stroke-color", "outline-color")] {
        set!(format!("subtitle.primary.{to}"), get(&format!("interface/{from}")).and_then(color));
    }
    set!("subtitle.secondary.visibility", on("behavior/subtitle-cursor-show-secondary").map(|hover| if hover { "hover" } else { "always" }));
    set!("subtitle-list.timestamps", on("interface/sub-list-timestamps"));
    set!("subtitle-list.search-seeks", on("subtitle-list/auto-seek"));
    set!("subtitle-list.ignore-whitespace", on("subtitle-list/ignore-whitespace"));

    let keys = format!("keybind/profiles/{}", get("keybind/current").unwrap_or("Default"));
    for (from, to) in KEYS {
        set!(format!("keys.{to}"), get(&format!("{keys}/{from}")).map(key_name));
    }

    if let Some(profile) = profiles(anki).into_iter().find(|p| p["name"] == anki["setProfile"]) {
        set!("media.screenshot-format", profile["screenshot"].as_u64().and_then(|i| ["jpg", "png", "webp"].get(i as usize).copied()));
        set!("media.audio-pad-start", profile["audio-pad-start"].as_f64());
        set!("media.audio-pad-end", profile["audio-pad-end"].as_f64());
        set!("media.audio-normalize", profile["audio-normalize"].as_bool());
        set!("media.audio-db", profile["audio-db"].as_f64());
        let excluded: Vec<&str> = profile["ex-glos"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|t| !t.is_empty()).collect();
        set!("dictionaries.not-on-cards", Some(Array::from_iter(excluded)).filter(|a| !a.is_empty()));
        let host = profile["host"].as_str().unwrap_or("http://localhost").trim_end_matches('/');
        let host = if host.contains("://") { host.to_string() } else { format!("http://{host}") };
        set!("anki.url", Some(format!("{host}:{}", profile["port"].as_str().unwrap_or("8765"))));
        set!("anki.api-key", profile["api-key"].as_str().filter(|_| profile["use-api-key"] == true));
        set!("anki.profile", profile["name"].as_str());
    }
    set!("anki.enabled", anki["enabled"].as_bool());

    let mut text = text.to_string();
    for (setting, value) in new {
        text = config::set_in(&text, &setting, value).with_context(|| setting.clone())?;
    }
    let mut document: toml_edit::DocumentMut = text.parse()?;
    set_profiles(&mut document, anki);
    set_sources(&mut document, old);

    if on("ocr/enable") == Some(true) {
        notes.push("Reading text in the picture: choose the program for it again, in the settings under Player or in config.toml under [ocr]".to_string());
    }
    Ok((document.to_string(), notes))
}

/// Memento's names for keys, and the ones here.
const KEYS: [(&str, &str); 18] = [
    ("card-add", "add-card"),
    ("card-next", "next-word"),
    ("card-prev", "previous-word"),
    ("osc-visibility", "hide-controls"),
    ("show-search", "search"),
    ("show-sub-list", "subtitle-list"),
    ("start-ocr", "ocr"),
    ("sub-auto-pause", "toggle-pause-at-end"),
    ("sub-decrease-size", "smaller-text"),
    ("sub-increase-size", "larger-text"),
    ("sub-move-down", "move-down"),
    ("sub-move-up", "move-up"),
    ("sub-show", "toggle-subtitles"),
    ("sub-furigana", "furigana"),
    ("sub-list-copy-selected", "copy-selected"),
    ("sub-list-find", "find"),
    ("sub-list-find-next", "find-next"),
    ("sub-list-find-prev", "find-previous"),
];

/// "Ctrl+Del" of Qt is "Ctrl+Delete" here.
fn key_name(key: &str) -> String {
    let (modifiers, last) = match key.strip_suffix("++") {
        Some(rest) => (rest.split('+').collect(), "Plus"),
        None => {
            let mut parts: Vec<&str> = key.split('+').collect();
            let last = parts.pop().unwrap_or_default();
            (parts, last)
        }
    };
    let last = match last {
        "Del" => "Delete",
        "Ins" => "Insert",
        "Return" => "Enter",
        "PgUp" => "PageUp",
        "PgDown" => "PageDown",
        "," => "Comma",
        "." => "Period",
        other => other,
    };
    modifiers.into_iter().map(|m| if m == "Meta" { "Super" } else { m }).chain([last]).collect::<Vec<_>>().join("+")
}

/// Qt writes "#AARRGGBB".
fn color(text: &str) -> Option<String> {
    let digits = text.strip_prefix('#').filter(|d| d.is_ascii())?;
    match digits.len() {
        6 => Some(format!("#{}", digits.to_uppercase())),
        8 if digits[..2].eq_ignore_ascii_case("ff") => Some(format!("#{}", digits[2..].to_uppercase())),
        8 => Some(format!("#{}{}", &digits[2..], &digits[..2]).to_uppercase()),
        _ => None,
    }
}

struct Font {
    family: String,
    points: f64,
    bold: bool,
}

impl Font {
    /// "Noto Sans CJK JP,20,-1,5,400,0,..."
    fn read(text: &str) -> Option<Self> {
        let parts: Vec<&str> = text.split(',').collect();
        let weight: f64 = parts.get(4)?.parse().ok()?;
        // Before Qt 6 weights ended at 99.
        Some(Self { family: parts[0].into(), points: parts.get(1)?.parse().ok()?, bold: weight >= 600.0 || (63.0..100.0).contains(&weight) })
    }

    fn pixels(&self) -> i64 {
        (self.points * 96.0 / 72.0).round() as i64
    }
}

fn profiles(anki: &Value) -> Vec<&Value> {
    anki["profiles"].as_array().into_iter().flatten().filter(|p| p["name"].is_string()).collect()
}

fn set_profiles(document: &mut toml_edit::DocumentMut, anki: &Value) {
    let found = profiles(anki);
    if found.is_empty() {
        return;
    }
    let mut all = Table::new();
    all.set_implicit(true);
    // The explanations in the default file stay, above the first profile.
    let before = document.get("anki").and_then(|a| a.get("profiles")).and_then(|p| p.as_table()).and_then(|p| p.iter().next()).map(|(_, t)| t.clone());
    for (i, profile) in found.into_iter().enumerate() {
        let mut table = Table::new();
        let tags = profile["tags"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|t| !t.trim().is_empty());
        table["tags"] = value(Array::from_iter(tags));
        table["duplicates"] = value(["deny", "allow-other-deck", "allow"][profile["duplicate"].as_u64().unwrap_or(1).min(2) as usize]);
        table["newline"] = value(profile["newline-replace"].as_str().unwrap_or("<br>"));
        for kind in ["term", "kanji"] {
            let from = &profile[kind];
            let mut card = Table::new();
            card["deck"] = value(from["deck"].as_str().unwrap_or_default());
            card["model"] = value(from["model"].as_str().unwrap_or_default());
            let mut fields = Table::new();
            let pairs: Vec<(&str, &str)> = match &from["fields"] {
                Value::Array(list) => list.iter().filter_map(|p| Some((p.get(0)?.as_str()?, p.get(1)?.as_str()?))).collect(),
                Value::Object(map) => map.iter().filter_map(|(k, v)| Some((k.as_str(), v.as_str()?))).collect(),
                _ => Vec::new(),
            };
            for (name, text) in pairs.into_iter().filter(|p| !p.1.is_empty()) {
                fields[name] = value(text);
            }
            if fields.is_empty() {
                continue;
            }
            card["fields"] = Item::Table(fields);
            if let (0, Some(old)) = (i, before.as_ref().and_then(|t| t.get(kind)).and_then(Item::as_table)) {
                *card.decor_mut() = old.decor().clone();
            }
            table[kind] = Item::Table(card);
        }
        if let (0, Some(old)) = (i, before.as_ref().and_then(Item::as_table)) {
            *table.decor_mut() = old.decor().clone();
        }
        all[profile["name"].as_str().unwrap_or_default()] = Item::Table(table);
    }
    if let Some(anki) = document["anki"].or_insert(Item::Table(Table::new())).as_table_mut() {
        anki["profiles"] = Item::Table(all);
    }
}

fn set_sources(document: &mut toml_edit::DocumentMut, old: &BTreeMap<String, String>) {
    let mut sources = ArrayOfTables::new();
    for i in 1.. {
        let Some(url) = old.get(&format!("audio-srcs/{i}/url")) else { break };
        let get = |key: &str| old.get(&format!("audio-srcs/{i}/{key}")).map(String::as_str).unwrap_or_default();
        let mut source = Table::new();
        source["name"] = value(get("name"));
        source["url"] = value(url.replace("{expression}", "{term}"));
        source["type"] = value(if get("type") == "1" { "json" } else { "file" });
        if !get("md5").is_empty() {
            source["skip-md5"] = value(get("md5"));
        }
        sources.push(source);
    }
    if let (false, Some(audio)) = (sources.is_empty(), document["audio"].or_insert(Item::Table(Table::new())).as_table_mut()) {
        audio["sources"] = Item::ArrayOfTables(sources);
    }
}

// ---- Qt's settings files ----

fn read_ini(text: &str) -> BTreeMap<String, String> {
    let mut group = String::new();
    let mut out = BTreeMap::new();
    let decode = |t: &str| percent_encoding::percent_decode_str(t).decode_utf8_lossy().replace('\\', "/");
    for line in text.lines() {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            group = if name == "General" { String::new() } else { format!("{}/", decode(name)) };
        } else if let Some((key, value)) = line.split_once('=') {
            out.insert(format!("{group}{}", decode(key)), unescape(value));
        }
    }
    out
}

fn unescape(text: &str) -> String {
    let text = text.trim();
    let text = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or(text);
    let mut out = String::new();
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match rest.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('x') => {
                let mut code = 0;
                while let Some(digit) = rest.peek().and_then(|d| d.to_digit(16)) {
                    code = code * 16 + digit;
                    rest.next();
                }
                out.extend(char::from_u32(code));
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// The output of `reg query KEY /s`.
fn read_registry(text: &str) -> BTreeMap<String, String> {
    let mut group = String::new();
    let mut out = BTreeMap::new();
    for line in text.lines() {
        if line.starts_with("HKEY_") {
            let inside = line.trim().split(r"\memento\memento").nth(1).unwrap_or_default();
            group = inside.trim_start_matches('\\').replace('\\', "/");
            if !group.is_empty() {
                group.push('/');
            }
            continue;
        }
        let Some((name, rest)) = line.trim_start().split_once("    REG_") else { continue };
        let Some((kind, value)) = rest.split_once("    ") else { continue };
        let value = match (kind, value.trim().strip_prefix("0x")) {
            ("DWORD" | "QWORD", Some(hex)) => u64::from_str_radix(hex, 16).unwrap_or_default().to_string(),
            _ => value.trim().to_string(),
        };
        out.insert(format!("{group}{}", name.trim()), value);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Duplicates, GlossaryStyle, Visibility, parse};
    use serde_json::json;

    #[test]
    fn settings_come_over() {
        let ini = "[General]\nversion=6\n\n[audio-srcs]\n1\\md5=\n1\\name=mine\n1\\type=1\n1\\url=\"http://localhost:5050/?term={term}&reading={reading}\"\n2\\md5=abc\n2\\name=other\n2\\type=0\n2\\url=http://x/?k={expression}\nsize=2\n\n\
                   [behavior]\nsubtitle-cursor-show-secondary=false\n\n[interface]\nsearch-kanji-font=\"Kanji Stroke Orders,108,-1,5,400,0\"\nsearch-tag-font=\"Noto Sans CJK JP,10,-1,5,700,0\"\nsub-font=\"Noto Sans CJK JP,24,-1,5,700,0\"\nsub-scale=0.05\nsub-stroke=7\nsub-bg-color=#80000000\nsub-text-color=#ffffff00\n\n\
                   [keybind]\ncurrent=My Keys\nprofiles\\My%20Keys\\card-add=Ctrl+Del\nprofiles\\My%20Keys\\sub-list-find=Ctrl+,\n\n[search]\nhover-pause=true\nhide-bar=false\nlist-result=2\nmodifier=0\nremove-regex=[(]([^)]*)[)]\n";
        let anki = json!({"enabled": true, "setProfile": "Second one", "profiles": [
            {"name": "Default", "host": "http://localhost", "port": "8765", "tags": [""], "duplicate": 1, "newline-replace": "",
             "term": {"deck": "A::B", "model": "M", "fields": [["*x", "1"], ["Word", "{expression}"], ["Empty", ""]]}, "kanji": {"deck": "K", "model": "M", "fields": []}},
            {"name": "Second one", "host": "http://localhost", "port": "8766", "tags": ["memento"], "duplicate": 0, "audio-pad-end": 0.5, "screenshot": 2, "ex-glos": ["JMnedict"],
             "term": {"deck": "D", "model": "M", "fields": {"Word": "{expression}"}}},
        ]});
        let (text, _) = convert_values(&read_ini(ini), &anki, &format!("{}\n[developer]\nproject = \"/source\"\n", config::DEFAULT)).unwrap();
        assert!(parse(&text).unwrap().config.develops(), "the section for developers is gone");
        let loaded = parse(&text).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let c = loaded.config;
        assert_eq!((c.audio.sources.len(), c.audio.sources[0].url.as_str()), (2, "http://localhost:5050/?term={term}&reading={reading}"));
        assert_eq!((c.audio.sources[1].url.as_str(), c.audio.sources[1].skip_md5.as_str()), ("http://x/?k={term}", "abc"));
        assert_eq!((c.popup.kanji_font.as_str(), c.popup.kanji_size, c.popup.tag_size), ("Kanji Stroke Orders", 144.0, 13.0));
        assert_eq!((c.subtitle.primary.outline, c.subtitle.primary.bold), (0.065, true));
        assert_eq!((c.subtitle.primary.background.as_str(), c.subtitle.primary.color.as_str()), ("#00000080", "#FFFF00"));
        assert_eq!(c.subtitle.secondary.style.visibility, Visibility::Always);
        assert_eq!(c.subtitle.remove, ["[(]([^)]*)[)]"]);
        assert_eq!(c.popup.glossary_style, GlossaryStyle::Pipes);
        assert!(c.search.pause_on_hover && !c.search.resume_after_hover);
        assert!(text.contains("add-card = \"Ctrl+Delete\"") && text.contains("find = \"Ctrl+Comma\""));
        assert_eq!((c.anki.url.as_str(), c.anki.profiles.len(), c.media.audio_pad_end), ("http://localhost:8766", 2, 0.5));
        let first = &c.anki.profiles["Default"];
        assert_eq!((first.duplicates, first.newline.as_str(), first.tags.len(), first.term.fields.len()), (Duplicates::AllowOtherDeck, "", 0, 2));
        assert_eq!(c.anki_profile().unwrap().duplicates, Duplicates::Deny);
        assert_eq!(c.dictionaries.not_on_cards, ["JMnedict"]);
        // The explanations of the default file are still there.
        assert!(text.contains("# Markers: {expression}") && text.contains("# Sound, pictures and clips"));
    }

    #[test]
    fn settings_from_the_registry() {
        let text = "\r\nHKEY_CURRENT_USER\\Software\\memento\\memento\\search\r\n    delay    REG_DWORD    0xc8\r\n    remove-regex    REG_SZ    a b\r\n\r\nHKEY_CURRENT_USER\\Software\\memento\\memento\\audio-srcs\\1\r\n    url    REG_SZ    http://x\r\n";
        let map = read_registry(text);
        assert_eq!((map["search/delay"].as_str(), map["search/remove-regex"].as_str(), map["audio-srcs/1/url"].as_str()), ("200", "a b", "http://x"));
    }
}
