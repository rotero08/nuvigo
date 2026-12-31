//! The config file: its shape, its defaults, reading it and writing single values back.

use crate::edit::Edit;
use crate::dict::language::Language;
use crate::player::is_in;
use anyhow::{Context, Result, bail};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const DEFAULT: &str = include_str!("../assets/default-config.toml");

macro_rules! choice {
    ($name:ident { $($variant:ident),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $name { $($variant),+ }
    };
}

choice!(SearchMethod { Hover, Modifier });
choice!(Modifier { Shift, Ctrl, Alt, Super });
choice!(Nested { Hover, Modifier, Click, Off });
choice!(Theme { Dark, Black, Light });
choice!(GlossaryStyle { Bullets, Lines, Pipes });
choice!(Visibility { Always, Hover, Paused, PausedOrHover, Hidden });
choice!(Edge { Top, Bottom });
choice!(Choose { Original, Always, Never });
choice!(Side { Left, Right });
choice!(SourceType { File, Json, Commons });
choice!(Duplicates { Deny, AllowOtherDeck, Allow });
choice!(ImageFormat { Jpg, Webp, Png });
choice!(AudioFormat { Mp3, Opus, Ogg, M4a, Flac, Wav });
choice!(Encoder { Auto, Mpv, Ffmpeg });
choice!(UpdateMode { Auto, Notify, Off });
choice!(LogAt { Outro, Percent });
choice!(LoggedTime { Watched, Episode });
choice!(AdviceLevel { Auto, Beginner, Easy, Average, Hard, Expert });
choice!(AdviceDifficulty { Easier, Level, Harder });
choice!(AdviceFrom { Jiten, Nihongotracker });

macro_rules! section {
    ($(#[$meta:meta])* $name:ident { $($(#[$about:meta])* $field:ident : $type:ty),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub struct $name { $($(#[$about])* pub $field: $type),+ }
    };
}

section!(Config {
    search: Search,
    popup: Popup,
    subtitle: Subtitle,
    subtitle_list: SubtitleList,
    player: Player,
    streams: Streams,
    tracking: Tracking,
    recommendations: Recommendations,
    stats: Stats,
    jiten: Jiten,
    keys: BTreeMap<String, KeyValue>,
    audio: Audio,
    anki: Anki,
    media: Media,
    dictionaries: Dictionaries,
    mpv: Mpv,
    nuvio: Nuvio,
    updates: Updates,
    ocr: Ocr,
    #[serde(default)]
    developer: Developer,
});

section!(Search {
    language: Language,
    method: SearchMethod,
    modifier: Modifier,
    delay: u32,
    middle_click: bool,
    while_playing: bool,
    pause_on_hover: bool,
    keep_playing: bool,
    nested: Nested,
    max_length: usize,
    max_results: usize,
    kanji: bool,
});

section!(Popup {
    width: u32,
    height: u32,
    theme: Theme,
    accent: String,
    glossary_style: GlossaryStyle,
    show_conjugation: bool,
    show_tags: bool,
    show_frequencies: bool,
    show_pitch: bool,
    show_checkboxes: bool,
    auto_play_audio: bool,
    font: String,
    expression_font: String,
    expression_size: f64,
    reading_size: f64,
    conjugation_size: f64,
    tag_size: f64,
    glossary_size: f64,
    kanji_font: String,
    kanji_size: f64,
    custom_css: String,
});

section!(Subtitle {
    choose: Choose,
    enabled: bool,
    hide_native: bool,
    remove: Vec<String>,
    join_lines: bool,
    line_separator: String,
    double_click_copies: bool,
    auto_copy: bool,
    pause_at_end: bool,
    primary: SubtitleStyle,
    secondary: SecondarySubtitle,
});

section!(SubtitleStyle {
    visibility: Visibility,
    blur: bool,
    position: Edge,
    offset: f64,
    size: f64,
    font: String,
    bold: bool,
    color: String,
    background: String,
    outline_color: String,
    outline: f64,
    line_spacing: f64,
    furigana: bool,
});

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct SecondarySubtitle {
    pub enabled: bool,
    pub languages: Vec<String>,
    #[serde(flatten)]
    pub style: SubtitleStyle,
}

section!(SubtitleList { side: Side, width: f64, text_size: f64, timestamps: bool, ignore_whitespace: bool, search_seeks: bool });

section!(Player { hide_pause_screen: bool, button: bool, settings_button: bool, picture_button: bool });
section!(Streams { search_ahead: bool });
section!(Tracking { at: LogAt, percent: f64, button: bool, nihongotracker: NihongoTracker, anilist: AniList });
section!(NihongoTracker { enabled: bool, key: String, time: LoggedTime, japanese_sound: bool, private: bool });
section!(AniList { token: String });
section!(Recommendations {
    enabled: bool,
    level: AdviceLevel,
    difficulty: AdviceDifficulty,
    anime: bool,
    dramas: bool,
    films: bool,
    from: AdviceFrom,
    rows: AdviceRows,
});
section!(AdviceRows { both: bool, level: bool, seen: bool, beginner: bool, easy: bool, average: bool, hard: bool, expert: bool });
section!(Stats { home: HomeStats, titles: TitleStats });
section!(HomeStats { enabled: bool, level: bool, streak: bool, week: bool, total: bool, words: bool });
section!(TitleStats { enabled: bool, difficulty: bool, known: bool, words: bool, speed: bool, time: bool, posters: bool });
section!(Jiten { key: String });

/// One key, several keys, or the table of keys that run mpv commands, in the order of the file.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum KeyValue {
    One(String),
    Many(Vec<String>),
    Commands(IndexMap<String, String>),
}

section!(Audio { volume: f64, website: String, sources: Vec<AudioSource> });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct AudioSource {
    pub name: String,
    pub url: String,
    #[serde(rename = "type", default = "file_type")]
    pub kind: SourceType,
    #[serde(default)]
    pub skip_md5: String,
    /// The languages that it has words of. Empty: any.
    #[serde(default)]
    pub languages: Vec<Language>,
}

fn file_type() -> SourceType {
    SourceType::File
}

section!(Anki {
    enabled: bool,
    url: String,
    api_key: String,
    profile: String,
    profiles: IndexMap<String, AnkiProfile>,
    /// What a show is called in the tags, by the name that Nuvio has for it.
    #[serde(default)]
    shows: IndexMap<String, String>,
});

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct AnkiProfile {
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "deny")]
    pub duplicates: Duplicates,
    #[serde(default = "line_break")]
    pub newline: String,
    #[serde(default)]
    pub term: CardModel,
    #[serde(default)]
    pub kanji: CardModel,
}

fn deny() -> Duplicates {
    Duplicates::Deny
}

fn line_break() -> String {
    "<br>".into()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
pub struct CardModel {
    pub deck: String,
    pub model: String,
    pub fields: IndexMap<String, String>,
}

section!(Media {
    screenshot_format: ImageFormat,
    screenshot_quality: u8,
    audio_format: AudioFormat,
    audio_bitrate: u32,
    audio_pad_start: f64,
    audio_pad_end: f64,
    audio_normalize: bool,
    audio_db: f64,
    video_height: u32,
    encoder: Encoder,
});

section!(Dictionaries {
    order: Vec<String>,
    disabled: Vec<String>,
    collapsed: Vec<String>,
    not_on_cards: Vec<String>,
    sort_by_frequency: String,
    explained_in: String,
});

section!(Mpv { config_file: String, scripts: Vec<String>, options: IndexMap<String, toml::Value> });

section!(Nuvio { path: String, quick_start: bool });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Updates {
    pub nuvio: UpdateMode,
    #[serde(rename = "self")]
    pub app: UpdateMode,
    pub check_every_hours: f64,
}

section!(Ocr { command: Vec<String> });

/// For whoever repairs Nuvigo. It is not in the default file, because nobody else needs it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
pub struct Developer {
    /// The folder with the source.
    pub project: String,
}

pub struct Loaded {
    /// The file as it is written.
    pub text: String,
    pub config: Config,
    /// Things that were ignored: unknown names, bad expressions.
    pub warnings: Vec<String>,
}

/// Settings of older versions that nobody needs any more. They can stay in the file, and nobody is told about them.
const GONE: [(&str, &str); 3] = [("search", "secondary"), ("search", "resume-after-hover"), ("recommendations", "by")];

pub fn parse(text: &str) -> Result<Loaded> {
    // The defaults are the default file itself, so the two can never disagree.
    let mut merged: toml::Table = toml::from_str(DEFAULT).expect("default config is valid");
    let mut user: toml::Table = toml::from_str(text).map_err(|e| mistake(text, &e))?;
    for (section, name) in GONE {
        if let Some(toml::Value::Table(section)) = user.get_mut(section) {
            section.remove(name);
        }
    }
    let known = merged.clone();
    // Until version 0.9 a file could be without this line, and everybody learned something.
    merged["search"]["language"] = Language::Japanese.code().into();
    overlay(&mut merged, user, "");

    let mut warnings = Vec::new();
    let config: Config = serde_ignored::deserialize(toml::Value::Table(merged), |path| {
        warnings.push(format!("\"{path}\" is not a setting"));
    })
    .map_err(|e| anyhow::anyhow!("{}", e.to_string().trim().lines().collect::<Vec<_>>().join(" ")))?;

    let known_keys = known["keys"].as_table().expect("keys");
    for (name, value) in &config.keys {
        if !known_keys.contains_key(name) {
            warnings.push(format!("\"keys.{name}\" is not an action"));
        } else if matches!(value, KeyValue::Commands(_)) != (name == "mpv") {
            bail!("keys.{name} has the wrong kind of value");
        }
    }
    for expression in &config.subtitle.remove {
        if let Err(e) = regex::Regex::new(expression) {
            warnings.push(format!("subtitle.remove: {e}"));
        }
    }
    if config.anki.enabled && !config.anki.profiles.contains_key(&config.anki.profile) {
        warnings.push(format!("anki.profile: there is no profile called \"{}\"", config.anki.profile));
    }
    Ok(Loaded { text: text.into(), config, warnings })
}

/// Where the text stops being TOML.
fn mistake(text: &str, error: &toml::de::Error) -> anyhow::Error {
    let line = error.span().map_or(1, |s| text.get(..s.start).unwrap_or(text).matches('\n').count() + 1);
    let words = text.lines().nth(line - 1).unwrap_or_default().trim();
    anyhow::anyhow!("line {line}, {words}: {}", error.message().trim().lines().collect::<Vec<_>>().join(", "))
}

/// Tables are merged, everything else is replaced. Anki profiles, their fields and the audio
/// sources belong to the user as a whole: defaults are not mixed into them.
fn overlay(base: &mut toml::Table, user: toml::Table, path: &str) {
    for (key, value) in user {
        let here = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(old)), toml::Value::Table(new)) if here != "anki.profiles" => {
                overlay(old, new, &here);
            }
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        parse("").expect("default config is valid").config
    }
}

impl Config {
    pub fn anki_profile(&self) -> Option<&AnkiProfile> {
        self.anki.profiles.get(&self.anki.profile)
    }

    /// Somebody learns a language. Otherwise Nuvio is left as it is.
    pub fn learns(&self) -> bool {
        self.search.language != Language::Nothing
    }

    /// The settings as the page in the player gets them: without a language, all that is for learning is off.
    pub fn at_rest(mut self) -> Self {
        if self.learns() {
            return self;
        }
        self.subtitle.enabled = false;
        self.subtitle.pause_at_end = false;
        self.anki.enabled = false;
        self.player.hide_pause_screen = false;
        self.player.button = false;
        self.player.settings_button = false;
        self.player.picture_button = false;
        self.keys.retain(|name, _| ["open-config", "mpv"].contains(&name.as_str()));
        self
    }

    /// What the second subtitle is chosen from by itself, next to a first one in the language `first`: what is learned
    /// whenever the first one is in another language, and otherwise a translation. An empty list is for nothing.
    pub fn second_languages(&self, first: &str) -> Vec<String> {
        let (translations, learned) = (&self.subtitle.secondary.languages, self.search.language);
        if translations.is_empty() || !self.learns() {
            return Vec::new();
        }
        if is_in(first, learned) == Some(false) {
            return vec![learned.code().into()];
        }
        // What is learned is no translation, also when the settings name it: the default does for whoever learns English.
        let translates = |l: &&String| is_in(l, learned) != Some(true);
        let mut all: Vec<_> = translations.iter().filter(translates).cloned().collect();
        if all.is_empty() {
            all.extend(Some(&self.dictionaries.explained_in).filter(translates).cloned());
        }
        all
    }

    /// The sources of recordings for the language that is learned.
    pub fn sources(&self) -> Vec<AudioSource> {
        static OURS: LazyLock<Vec<AudioSource>> = LazyLock::new(|| Config::default().audio.sources);
        // Files from before there were several languages do not say it for the sources that came with them.
        let languages = |s: &AudioSource| match OURS.iter().find(|o| s.languages.is_empty() && o.url == s.url) {
            Some(own) => own.languages.clone(),
            None => s.languages.clone(),
        };
        let fits = |s: &&AudioSource| {
            let own = languages(s);
            own.is_empty() || own.contains(&self.search.language)
        };
        self.audio.sources.iter().filter(fits).cloned().collect()
    }

    /// The page about a word, with a place for the language. Files from before there were several have the Japanese one.
    pub fn website(&self) -> Option<String> {
        let page = self.audio.website.trim();
        let any = page.strip_suffix("/#ja").filter(|p| p.starts_with("https://forvo.com/")).map(|p| format!("{p}/#{{language}}"));
        (!page.is_empty()).then(|| any.unwrap_or_else(|| page.into()))
    }

    /// The keys that run a command of mpv, with the command.
    pub fn commands(&self) -> impl Iterator<Item = (&str, &str)> {
        let all = match self.keys.get("mpv") {
            Some(KeyValue::Commands(all)) => Some(all),
            _ => None,
        };
        all.into_iter().flatten().map(|(key, command)| (key.as_str(), command.as_str()))
    }

    /// Changes in Nuvio are repaired on this computer, with a prompt for an AI agent.
    /// Everybody else gets the repair as an update, and never hears of prompts.
    pub fn develops(&self) -> bool {
        !self.developer.project.trim().is_empty()
    }
}

pub fn load(path: &Path) -> Result<Loaded> {
    let text = std::fs::read_to_string(path).with_context(|| format!("could not read {}", path.display()))?;
    parse(&text)
}

/// Writes the commented default file the first time.
pub fn ensure(path: &Path) -> Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(path, DEFAULT)?;
    Ok(true)
}

/// Changes one value in the text of a config file.
pub fn set_in(text: &str, setting: &str, value: toml_edit::Value) -> Result<String> {
    let mut edit = Edit::new(text)?;
    edit.set(&crate::edit::parts(setting)?, value)?;
    Ok(edit.text())
}

/// Keeps the settings from before next to the file, each time under a name of its own.
pub fn keep(file: &Path, reason: &str, settings: &[u8]) -> std::io::Result<PathBuf> {
    let mut number = 1;
    loop {
        let kept = file.with_extension(if number == 1 { format!("{reason}.toml") } else { format!("{reason}-{number}.toml") });
        match std::fs::File::create_new(&kept) {
            Ok(mut new) => return new.write_all(settings).map(|()| kept),
            Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e),
            Err(_) if std::fs::read(&kept).is_ok_and(|old| old == settings) => return Ok(kept),
            Err(_) => number += 1,
        }
    }
}

pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    // A config that is a link (dotfiles) stays a link.
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut temporary = target.clone().into_os_string();
    temporary.push(".new");
    let temporary = PathBuf::from(temporary);
    std::fs::write(&temporary, data)?;
    if let Ok(meta) = std::fs::metadata(&target) {
        let _ = std::fs::set_permissions(&temporary, meta.permissions());
    }
    // Windows does not replace a file while somebody else looks at it, as virus scanners do for a moment.
    let mut tries = if cfg!(windows) { 20 } else { 0 };
    while let Err(e) = std::fs::rename(&temporary, &target) {
        if tries == 0 || e.kind() != ErrorKind::PermissionDenied {
            return Err(e.into());
        }
        tries -= 1;
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_is_complete_and_clean() {
        let loaded = parse(DEFAULT).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert_eq!(loaded.config.popup.width, 500);
        assert_eq!(loaded.config.subtitle.secondary.style.position, Edge::Top);
    }

    #[test]
    fn user_values_win_and_the_rest_stays() {
        let c = parse("[popup]\nwidth = 700\n[subtitle.secondary]\nlanguages = [\"es\"]").unwrap().config;
        assert_eq!((c.popup.width, c.popup.height), (700, 400));
        assert_eq!(c.subtitle.secondary.languages, ["es"]);
        assert_eq!(c.audio.sources.len(), 3);
    }

    #[test]
    fn the_second_subtitle_is_what_the_first_one_is_not() {
        let c = |text: &str| parse(text).unwrap().config;
        let japanese = c("");
        assert_eq!(japanese.second_languages("jpn"), ["en", "eng"]);
        assert_eq!(japanese.second_languages(""), ["en", "eng"]);
        assert_eq!(japanese.second_languages("eng"), ["ja"]);
        assert_eq!(japanese.second_languages("spa"), ["ja"]);
        // What is learned is not a translation.
        assert_eq!(c("[subtitle.secondary]\nlanguages = [\"ja\", \"es\"]").second_languages("jpn"), ["es"]);
        assert_eq!(c("[subtitle.secondary]\nlanguages = [\"ja\"]").second_languages("jpn"), ["en"]);
        assert!(c("[subtitle.secondary]\nlanguages = []").second_languages("eng").is_empty());
        let english = c("[search]\nlanguage = \"en\"");
        assert!(english.second_languages("en").is_empty());
        assert_eq!(english.second_languages("spa"), ["en"]);
        assert_eq!(c("[search]\nlanguage = \"en\"\n[dictionaries]\nexplained-in = \"es\"").second_languages("en"), ["es"]);
    }

    #[test]
    fn without_a_language_there_is_only_nuvio() {
        // Whoever installs it only watches at first. A file from before there was this choice goes on as it was.
        assert!(!parse(DEFAULT).unwrap().config.learns());
        assert_eq!(parse("[popup]\nwidth = 700").unwrap().config.search.language, Language::Japanese);
        let c = parse("[search]\nlanguage = \"none\"\n[keys]\nopen-config = \"F2\"\n[keys.mpv]\n\"g\" = \"screenshot\"").unwrap().config;
        assert!(c.second_languages("eng").is_empty());
        let page = c.clone().at_rest();
        assert!(c.subtitle.enabled && !page.subtitle.enabled && !page.anki.enabled && !page.player.button);
        assert!(page.keys.contains_key("open-config") && page.commands().count() == 1 && !page.keys.contains_key("search"));
        let learning = Config::default();
        assert_eq!(learning.keys.len(), learning.clone().at_rest().keys.len());
    }

    #[test]
    fn settings_that_are_gone_can_stay() {
        assert!(parse("[search]\nsecondary = true\nresume-after-hover = false\n[recommendations]\nby = \"each\"").unwrap().warnings.is_empty());
    }

    #[test]
    fn profiles_are_not_mixed_with_the_default_one() {
        let c = parse(
            "[anki]\nprofile = \"mine\"\n[anki.profiles.mine.term]\ndeck = \"D\"\nmodel = \"M\"\n[anki.profiles.mine.term.fields]\nWord = \"{expression}\"",
        )
        .unwrap()
        .config;
        assert_eq!(c.anki.profiles.len(), 1);
        assert_eq!(c.anki_profile().unwrap().term.fields.len(), 1);
    }

    #[test]
    fn only_a_developer_gets_prompts() {
        assert!(!Config::default().develops());
        assert!(!DEFAULT.contains("developer"));
        let loaded = parse("[developer]\nproject = \"/source\"").unwrap();
        assert!(loaded.config.develops() && loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    }

    #[test]
    fn mistakes_are_reported() {
        assert!(parse("[popup]\nwidth = \"wide\"").is_err());
        assert!(parse("[popup]\ntheme = \"pink\"").err().unwrap().to_string().contains("dark"));
        let w = parse("[popup]\nwitdh = 3\n[keys]\nfly = \"F9\"\n[subtitle]\nremove = [\"(\"]").unwrap().warnings;
        assert_eq!(w.len(), 3, "{w:?}");
    }

    #[test]
    fn setting_a_value_keeps_comments() {
        let text = set_in(DEFAULT, "subtitle.primary.size", 0.07.into()).unwrap();
        assert!(text.contains("size = 0.07                # text size") || text.contains("size = 0.07"), "{text}");
        assert!(text.contains("# text size, of the window height"));
        assert_eq!(parse(&text).unwrap().config.subtitle.primary.size, 0.07);
        let text = set_in("", "subtitle.primary.size", 0.07.into()).unwrap();
        assert_eq!(parse(&text).unwrap().config.subtitle.primary.size, 0.07);
    }
}
