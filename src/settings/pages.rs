//! What the settings pages show. Every setting of the default file has one item here, and a page
//! that draws them needs to know none of them by name.

use super::anki::{Contact, guesses, strangers};
use super::item::{Choice, Form, Item, Kind, Record, State, number, same};
use super::{Facts, keys};
use crate::config::{AdviceFrom, AdviceLevel, AudioFormat, CardModel, Config, ImageFormat, LogAt, Nested, SearchMethod, SourceType, UpdateMode};
use crate::dict::free;
use crate::dict::language::Language;
use crate::dict::store::matches;
use crate::edit::{name, parts};
use anyhow::{Result, bail};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::LazyLock;

#[derive(Clone, Debug, Serialize)]
pub struct Page {
    pub id: &'static str,
    pub title: &'static str,
    pub note: &'static str,
    pub icon: &'static str,
    /// Has a place of its own in Nuvio's settings, so the list of our pages leaves it out.
    pub elsewhere: bool,
    pub groups: Vec<Group>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Group {
    pub id: &'static str,
    pub title: Option<&'static str>,
    pub note: Option<String>,
    pub items: Vec<Item>,
}

impl Page {
    fn new(id: &'static str, title: &'static str, note: &'static str, icon: &'static str) -> Self {
        Self { id, title, note, icon, elsewhere: false, groups: Vec::new() }
    }

    fn group(mut self, id: &'static str, title: &'static str, items: Vec<Item>) -> Self {
        self.groups.push(Group { id, title: Some(title).filter(|t| !t.is_empty()), note: None, items });
        self
    }

    /// A note for the group before.
    fn note(mut self, note: &str) -> Self {
        if let Some(group) = self.groups.last_mut() {
            group.note = Some(note.into());
        }
        self
    }
}

pub fn all(pages: &[Page]) -> impl Iterator<Item = &Item> {
    pages.iter().flat_map(|p| &p.groups).flat_map(|g| &g.items).flat_map(Item::all)
}

/// The settings as the file has them, to read them by name.
pub fn tree(config: &Config) -> Value {
    serde_json::to_value(config).unwrap_or_default()
}

static DEFAULTS: LazyLock<Value> = LazyLock::new(|| tree(&crate::config::parse(crate::config::DEFAULT).expect("default config is valid").config));

pub fn at<'a>(tree: &'a Value, setting: &str) -> Option<&'a Value> {
    let mut here = tree;
    for part in parts(setting).ok()? {
        here = match here {
            Value::Array(list) => list.get(part.parse::<usize>().ok()?)?,
            _ => here.get(&part)?,
        };
    }
    Some(here)
}

/// What the pages show for something in the file.
pub fn shown(form: &Form, value: &Value) -> Value {
    match form {
        // Whole numbers without the ".0" that they get here.
        Form::Same => value.as_f64().map_or_else(|| value.clone(), number),
        Form::Keys => match value {
            Value::String(key) if key.trim().is_empty() => json!([]),
            Value::String(key) => json!([key]),
            other => other.clone(),
        },
        Form::Command => json!(join_command(&serde_json::from_value::<Vec<String>>(value.clone()).unwrap_or_default())),
        Form::Options => json!(value.as_object().into_iter().flatten().map(|(name, value)| format!("{name}={}", option_text(value))).collect::<Vec<_>>()),
        Form::Listed { title, off } => {
            let listed = value.as_array().into_iter().flatten().filter_map(Value::as_str).any(|n| matches(title, n));
            json!(listed != *off)
        }
        Form::Name => Value::Null,
    }
}

/// An option of mpv the way mpv.conf has it.
pub fn option_text(value: &Value) -> String {
    match value {
        Value::Bool(on) => if *on { "yes" } else { "no" }.into(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Words with spaces are put in quotes. There is no other escape, so paths of Windows stay as they are.
pub fn join_command(words: &[String]) -> String {
    let quoted = |word: &String| match word {
        w if w.contains('"') => format!("'{w}'"),
        w if w.is_empty() || w.contains(char::is_whitespace) || w.contains('\'') => format!("\"{w}\""),
        w => w.clone(),
    };
    words.iter().map(quoted).collect::<Vec<_>>().join(" ")
}

pub fn split_command(text: &str) -> Vec<String> {
    let (mut words, mut word, mut quote) = (Vec::new(), None::<String>, None);
    for c in text.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            None if c.is_whitespace() => words.extend(word.take()),
            _ => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

struct Describe<'a> {
    facts: &'a Facts,
    values: Value,
}

impl Describe<'_> {
    /// An item with its value from the file and its default.
    fn item(&self, kind: Kind, id: &str, title: &str) -> Item {
        self.formed(kind, Form::Same, id, id, title)
    }

    fn formed(&self, kind: Kind, form: Form, id: &str, setting: &str, title: &str) -> Item {
        let show = |tree: &Value| at(tree, setting).map(|v| shown(&form, v));
        self.valued(kind, form.clone(), id, title, show(&self.values), show(&DEFAULTS))
    }

    fn valued(&self, kind: Kind, form: Form, id: &str, title: &str, value: Option<Value>, default: Option<Value>) -> Item {
        let changed = value.as_ref().zip(default.as_ref()).is_some_and(|(v, d)| !same(v, d));
        Item { form, value, default, changed, ..Item::new(kind, id, title) }
    }

    fn switch(&self, id: &str, title: &str) -> Item {
        self.item(Kind::Switch, id, title)
    }

    fn choice(&self, id: &str, title: &str, choices: &[(&str, &str)]) -> Item {
        let choices = choices.iter().map(|(value, title)| Choice { value: (*value).into(), title: (*title).into(), note: String::new() }).collect();
        Item { choices: Some(choices), ..self.item(Kind::Choice, id, title) }
    }

    fn number(&self, id: &str, title: &str, min: f64, max: f64, step: f64) -> Item {
        Item { min: number(min), max: number(max), step: number(step), ..self.item(Kind::Number, id, title) }
    }

    fn text(&self, id: &str, title: &str) -> Item {
        self.item(Kind::Text, id, title)
    }

    fn lines(&self, id: &str, title: &str) -> Item {
        self.item(Kind::Lines, id, title)
    }

    fn color(&self, id: &str, title: &str, alpha: bool) -> Item {
        Item { alpha, ..self.item(Kind::Color, id, title) }
    }

    fn key(&self, action: &str, title: &str) -> Item {
        let id = format!("keys.{action}");
        self.formed(Kind::Key, Form::Keys, &id, &id, title)
    }

    fn font(&self, id: &str, title: &str) -> Item {
        let mut choices = vec![Choice { value: String::new(), title: "Automatic".into(), note: String::new() }];
        // The ones that can write the language come first.
        let language = self.facts.config.search.language;
        let mut fonts: Vec<_> = self.facts.fonts.iter().map(|f| (f, f.writes.contains(&language))).collect();
        fonts.sort_by_key(|(_, writes)| !writes);
        choices.extend(fonts.into_iter().map(|(f, writes)| Choice {
            value: f.family.clone(),
            title: f.family.clone(),
            note: if writes { language.name().into() } else { String::new() },
        }));
        Item { choices: Some(choices), free: true, fonts: true, ..self.item(Kind::Choice, id, title) }
    }

    /// The path of a file. A wrong one is kept, because the file may come later.
    fn file(&self, id: &str, title: &str, ending: &'static str) -> Item {
        let item = self.text(id, title).code().files(&[ending]);
        let path = item.value.as_ref().and_then(Value::as_str).unwrap_or_default().trim().to_string();
        let missing = !path.is_empty() && !crate::app::expand(&path).is_file();
        item.warn(missing.then_some("There is no file with this path."))
    }
}

/// How the keys are called on this system.
pub const fn modifier_names() -> [(&'static str, &'static str); 4] {
    if cfg!(target_os = "macos") {
        [("shift", "Shift"), ("ctrl", "Control"), ("alt", "Option"), ("super", "Command")]
    } else if cfg!(windows) {
        [("shift", "Shift"), ("ctrl", "Ctrl"), ("alt", "Alt"), ("super", "Windows key")]
    } else {
        [("shift", "Shift"), ("ctrl", "Ctrl"), ("alt", "Alt"), ("super", "Super")]
    }
}

pub fn describe(facts: &Facts) -> Vec<Page> {
    let d = Describe { facts, values: tree(&facts.config) };
    vec![
        d.lookup(),
        d.popup(),
        d.subtitles(),
        d.subtitle("primary", Page::new("primary", "First subtitle", "The one that is chosen in Nuvio", "subtitles")),
        d.subtitle("secondary", Page::new("secondary", "Second subtitle", "Another language, there when you want it", "subtitles-second")),
        d.dictionaries(),
        d.anki(),
        d.media(),
        d.audio(),
        d.keys(),
        d.player(),
        d.tracking(),
        d.advice(),
        d.anilist(),
        d.updates(),
    ]
}

/// What the pages draw: without what has no use now.
pub fn visible(facts: &Facts) -> Vec<Page> {
    let mut pages = describe(facts);
    if !facts.config.learns() {
        let rest = ["lookup", "player", "anilist", "updates"];
        pages.retain(|page| rest.contains(&page.id));
    }
    for page in &mut pages {
        if !facts.config.learns() {
            page.groups.retain(|group| !["pointer", "playback", "scope", "list", "nuvio", "ocr"].contains(&group.id));
        }
        page.groups.iter_mut().for_each(|group| group.items.retain(|item| !item.hidden));
        page.groups.retain(|group| !group.items.is_empty());
    }
    pages
}

impl Describe<'_> {
    fn lookup(&self) -> Page {
        let c = &self.facts.config.search;
        let held = c.method == SearchMethod::Modifier || c.nested == Nested::Modifier;
        let spaced = c.language.spaced();
        let languages: Vec<(&str, &str)> = std::iter::once(&Language::Nothing).chain(&Language::ALL).map(|l| (l.code(), l.name())).collect();
        Page::new("lookup", "Looking words up", "The language you learn, and how a word is picked", "search")
            .group(
                "language",
                "Language",
                vec![
                    self.choice("search.language", "Language you learn", &languages)
                        .note(if self.facts.config.learns() { "Its words are looked up, with the dictionaries and recordings for it, in the first or the second subtitle: whichever is in this language." } else { "Choose one to look up words in the subtitles, make cards and more. With None, everything for learning is off." }),
                ],
            )
            .group(
                "pointer",
                "Pointer",
                vec![
                    self.choice(
                        "search.method",
                        "Pick a word",
                        &[("hover", "Rest the pointer on it"), ("modifier", "Rest the pointer on it with a key held down")],
                    ),
                    self.choice("search.modifier", "Key to hold down", &modifier_names())
                        .note("For words in the subtitles, and for words inside definitions if they are set to it.")
                        .only_if(held),
                    self.number("search.delay", "Delay", 0.0, 2000.0, 50.0).unit("ms").slider().note("How long the pointer has to rest on a word. While the key is held, it does not have to."),
                    self.switch("search.middle-click", "Middle mouse button").note("A click with it looks a word up at once."),
                ],
            )
            .group(
                "playback",
                "While a video plays",
                vec![
                    self.switch("search.while-playing", "Look words up during playback")
                        .note("The video pauses when the popup opens, and goes on when you leave it. Otherwise words are looked up while it is paused.")
                        .only_if(!c.keep_playing),
                    self.switch("search.pause-on-hover", "Pause at the subtitle")
                        .note("The video pauses when the pointer goes to the subtitle, and goes on when it leaves.")
                        .only_if(!c.keep_playing),
                    self.switch("search.keep-playing", "Never pause").note("The video goes on while you look words up."),
                ],
            )
            .group(
                "scope",
                "Search",
                vec![
                    self.choice(
                        "search.nested",
                        "Words inside definitions",
                        &[
                            ("hover", "Rest the pointer on them"),
                            ("modifier", "Rest the pointer on them with the key held down"),
                            ("click", "Click them"),
                            ("off", "Off"),
                        ],
                    )
                    .note("They open a popup of their own, over the first one."),
                    self.number("search.max-length", "Longest text to search", 1.0, 100.0, 1.0)
                        .unit("characters")
                        .note("Counted from the pointer. Expressions that are longer are not found.")
                        .only_if(!spaced),
                    self.number("search.max-results", "Most words in one popup", 1.0, 100.0, 1.0).unit("words"),
                    self.switch("search.kanji", "Kanji details").note("What your kanji dictionaries know about the character under the pointer.").only_if(!spaced),
                ],
            )
    }

    fn popup(&self) -> Page {
        let size = |id: &str, title: &str, min: f64, max: f64| self.number(id, title, min, max, 1.0).unit("px").slider();
        Page::new("popup", "Popup", "The window with the definitions", "popup")
            .group(
                "window",
                "Window",
                vec![
                    self.number("popup.width", "Width", 240.0, 1400.0, 10.0).unit("px").slider(),
                    self.number("popup.height", "Height", 160.0, 1200.0, 10.0).unit("px").slider(),
                    self.choice("popup.theme", "Theme", &[("dark", "Dark"), ("black", "Black"), ("light", "Light")]),
                    self.color("popup.accent", "Accent color", false),
                ],
            )
            .group(
                "content",
                "Content",
                vec![
                    self.choice(
                        "popup.glossary-style",
                        "Short definitions",
                        &[("bullets", "A list with dots"), ("lines", "One per line"), ("pipes", "On one line, with | between them")],
                    ),
                    self.switch("popup.show-conjugation", "Conjugation").note("How the word in the subtitle was formed, for example negative or past."),
                    self.switch("popup.show-tags", "Tags").note("The word class and other labels of the dictionaries."),
                    self.switch("popup.show-frequencies", "Frequencies").note("How common a word is. This needs a frequency dictionary."),
                    self.switch("popup.show-pitch", "Pitch accent").note("This needs a pitch accent dictionary."),
                    self.switch("popup.show-checkboxes", "Checkboxes for cards").note("They choose which definitions go on the card."),
                ],
            )
            .group(
                "fonts",
                "Fonts",
                vec![
                    self.font("popup.font", "Text"),
                    self.font("popup.expression-font", "Word").note("Automatic: the same as the text."),
                    self.font("popup.kanji-font", "Single kanji").note("A font like Kanji Stroke Orders shows how it is written."),
                ],
            )
            .group(
                "sizes",
                "Text sizes",
                vec![
                    size("popup.expression-size", "Word", 12.0, 96.0),
                    size("popup.reading-size", "Reading", 8.0, 48.0),
                    size("popup.glossary-size", "Definitions", 8.0, 48.0),
                    size("popup.conjugation-size", "Conjugation", 8.0, 48.0),
                    size("popup.tag-size", "Tags", 8.0, 48.0),
                    size("popup.kanji-size", "Single kanji", 24.0, 300.0),
                ],
            )
            .group(
                "style",
                "Your own style",
                vec![
                    self.file("popup.custom-css", "CSS file", "css")
                        .placeholder(example_path("popup.css"))
                        .note("Added after everything else, so it can change every detail of the popup."),
                ],
            )
    }

    fn subtitles(&self) -> Page {
        let c = &self.facts.config.subtitle;
        let name = self.facts.config.search.language.name();
        Page::new("subtitles", "Subtitles", "What happens with the text of both subtitles", "subtitles")
            .group(
                "choice",
                "Choice",
                vec![
                    self.choice("subtitle.choose", "Turn one on by itself", &[("original", "With original audio"), ("always", "Always"), ("never", "Never")])
                        .note(format!("The first one in {name}, for videos that were made in {name} or for all. With Never you choose one yourself.")),
                ],
            )
            .group(
                "drawing",
                "Drawing",
                vec![
                    self.switch("subtitle.enabled", "Subtitles you can point at")
                        .note("Without it Nuvio shows its own subtitle, words cannot be looked up and there is no second one."),
                    self.switch("subtitle.hide-native", "Hide Nuvio's own copy")
                        .note("Otherwise every line is there twice. Subtitles made of pictures always stay as they are.")
                        .only_if(c.enabled),
                ],
            )
            .group(
                "text",
                "Text",
                vec![
                    self.switch("subtitle.join-lines", "Join lines").note("Subtitles of several lines are shown on one."),
                    self.text("subtitle.line-separator", "Between joined lines").placeholder("A space").only_if(c.join_lines),
                    self.lines("subtitle.remove", "Cut out")
                        .note("Regular expressions, one per line. What they match is removed from the text, like names in brackets.")
                        .placeholder(r"\(.*?\)")
                        .code()
                        .checked(expression),
                ],
            )
            .group(
                "copying",
                "Copying",
                vec![
                    self.switch("subtitle.double-click-copies", "Copy with a double click").only_if(c.enabled),
                    self.switch("subtitle.auto-copy", "Copy every new line").note("For programs that follow the clipboard."),
                ],
            )
            .group("pausing", "Pausing", vec![self.switch("subtitle.pause-at-end", "Pause at the end of every line")])
    }

    /// The same for both subtitles. `which` is its name in the file.
    fn subtitle(&self, which: &str, mut page: Page) -> Page {
        let c = &self.facts.config.subtitle;
        let second = which == "secondary";
        let on = c.enabled && (!second || c.secondary.enabled);
        let style = if second { &c.secondary.style } else { &c.primary };
        let id = |name: &str| format!("subtitle.{which}.{name}");
        if second {
            page = page.group(
                "choice",
                "",
                vec![
                    self.switch("subtitle.secondary.enabled", "Show a second subtitle").only_if(c.enabled),
                    self.lines("subtitle.secondary.languages", "Translation")
                        .note(format!("Next to a first subtitle in {0}: the first of these languages that a video has. Next to any other first subtitle, the second one is always in {0}. Leave this empty to always choose by hand.", self.facts.config.search.language.name()))
                        .placeholder("en")
                        .checked(word)
                        .only_if(on),
                ],
            );
        }
        page.group(
            "showing",
            "When it shows",
            vec![
                self.choice(
                    &id("visibility"),
                    "Show it",
                    &[
                        ("always", "Always"),
                        ("hover", "When the pointer is in that part of the picture"),
                        ("paused", "While the video is paused"),
                        ("paused-or-hover", "While paused, or with the pointer there"),
                        ("hidden", "Never"),
                    ],
                )
                .only_if(on),
                self.switch(&id("blur"), "Blur").note("The text is blurred until the pointer is on it.").only_if(on),
            ],
        )
        .group(
            "place",
            "Place",
            vec![
                self.choice(&id("position"), "Edge", &[("bottom", "Bottom"), ("top", "Top")]).only_if(on),
                self.number(&id("offset"), "Distance from the edge", 0.0, 0.6, 0.005)
                    .percent()
                    .decimals(1)
                    .slider()
                    .note("Of the height of the window.")
                    .only_if(on),
            ],
        )
        .group(
            "text",
            "Text",
            vec![
                self.number(&id("size"), "Size", 0.015, 0.2, 0.001).percent().decimals(1).slider().note("Of the height of the window.").only_if(on),
                self.font(&id("font"), "Font").only_if(on),
                self.switch(&id("bold"), "Bold").only_if(on),
                self.number(&id("line-spacing"), "Line spacing", 0.8, 3.0, 0.05).decimals(2).slider().only_if(on),
                self.switch(&id("furigana"), "Furigana").note("Readings above the kanji, or pinyin for Chinese.").only_if(on && !self.facts.config.search.language.spaced()),
            ],
        )
        .group(
            "colors",
            "Colors",
            vec![
                self.color(&id("color"), "Text color", true).only_if(on),
                self.color(&id("background"), "Background color", true).only_if(on),
                self.color(&id("outline-color"), "Outline color", true).only_if(on && style.outline > 0.0),
                self.number(&id("outline"), "Outline width", 0.0, 0.5, 0.005).percent().decimals(1).slider().note("Of the text size.").only_if(on),
            ],
        )
    }

    fn dictionaries(&self) -> Page {
        let c = &self.facts.config.dictionaries;
        let language = self.facts.config.search.language;
        // One switch for a name in a list of the file.
        let listed = |list: &str, off: bool, title: &str, note: &str, dictionary: &str| {
            let place = format!("dictionaries.{list}");
            let form = Form::Listed { title: dictionary.into(), off };
            self.formed(Kind::Switch, form, &format!("{place}.{}", name(&[dictionary])), &place, title).note(note)
        };
        let records = self.facts.dictionaries.iter().map(|d| {
            let on = listed("disabled", true, "Use it", "", &d.title);
            let used = on.value == Some(json!(true));
            Record {
                id: d.title.clone(),
                title: d.title.clone(),
                note: match d.language.filter(|_| !d.used) {
                    Some(language) => format!("Only for {}. {}", language.name(), d.contents),
                    None => d.contents.clone(),
                },
                on: on.id.clone(),
                items: vec![
                    on,
                    listed("collapsed", false, "Folded", "The popup shows its definitions closed. A click opens them.", &d.title).only_if(used),
                    listed("not-on-cards", true, "On cards", "Its definitions go on new cards.", &d.title).only_if(used),
                ],
                removable: true,
                confirm: format!("Remove {}? You can add it again from its file.", d.title),
            }
        });
        let list = Item {
            records: Some(records.collect()),
            movable: true,
            add: Some(Box::new(
                Item::action("dictionaries.add", "Add a dictionary", "Add", json!({"do": "add", "id": "dictionaries.order"}))
                    .ask("Path of a Yomitan dictionary, a .zip file", "", &example_path("JMdict_english.zip"))
                    .files(&["zip"]),
            )),
            ..Item::new(Kind::Records, "dictionaries.order", "Installed dictionaries")
        };
        let mut sorting = vec![("auto", "Automatic"), ("", "Off")];
        let frequencies: Vec<&str> = self.facts.dictionaries.iter().filter(|d| d.frequencies).map(|d| d.title.as_str()).collect();
        sorting.extend(frequencies.iter().map(|t| (*t, *t)));
        let named = c.sort_by_frequency.trim();
        let unknown = !named.is_empty() && named != "auto" && !frequencies.iter().any(|t| matches(t, named));
        Page::new("dictionaries", "Dictionaries", "What is searched, and in which order", "book")
            .group("installed", "Installed", vec![list])
            .note(if self.facts.dictionaries.is_empty() {
                "There are none yet."
            } else {
                "The first one stands at the top of the popup."
            })
            .group(
                "more",
                "More dictionaries",
                vec![
                    self.choice("dictionaries.explained-in", "Explained in", &free::explained_in(language)).note("The language of the free ones. There is most in English."),
                    Item::action("dictionaries.free", &format!("Free dictionaries for {}", language.name()), "Download", json!({"do": "free-dictionaries"}))
                        .note(free::starter(language, &c.explained_in).about)
                        .only_if(!self.facts.busy.iter().any(|b| b == "free-dictionaries")),
                    Item::action("dictionaries.folder", "Dictionary folder", "Open", json!({"do": "open", "what": "dictionaries"}))
                        .note("Yomitan dictionaries (.zip) that you put there are added by themselves."),
                ],
            )
            .group(
                "sorting",
                "Sorting",
                vec![
                    Item { free: true, ..self.choice("dictionaries.sort-by-frequency", "Common words first", &sorting) }
                        .note("Which frequency dictionary decides between equal matches.")
                        .warn(unknown.then(|| format!("There is no frequency dictionary called “{named}”."))),
                ],
            )
    }

    fn anki(&self) -> Page {
        let c = &self.facts.config.anki;
        let on = c.enabled;
        let names: Vec<(&str, &str)> = c.profiles.keys().map(|n| (n.as_str(), n.as_str())).collect();
        let mut connection = vec![
            self.switch("anki.enabled", "Make cards with Anki").note("Anki has to be open, with the add-on AnkiConnect (2055492159)."),
            self.text("anki.url", "Address").code().placeholder("http://127.0.0.1:8765").checked(address).only_if(on),
            Item { secret: true, ..self.text("anki.api-key", "API key") }.note("Only if AnkiConnect is set to ask for one.").only_if(on),
        ];
        if on {
            let (value, state, note) = match &self.facts.anki.contact {
                None => ("Asking Anki", None, String::new()),
                Some(Contact::Works) => ("Connected", Some(State::Ok), String::new()),
                Some(Contact::Fails(why)) => ("Not connected", Some(State::Error), super::sentence(why)),
            };
            connection.insert(1, Item::info("anki.contact", "Connection", value, state).note(note));
            connection.push(
                Item::action("anki.ask", "Decks and note types", "Read again", json!({"do": "ask-anki"}))
                    .note("They are read from Anki when this page is opened. This is for changes made since then."),
            );
        }
        let mut page = Page::new("anki", "Cards", "Anki, and what goes on a card", "cards").group("connection", "Connection", connection).group(
            "profile",
            "Profile",
            vec![
                self.choice("anki.profile", "Profile", &names)
                    .note("Each profile has its own decks, note types and fields. A key in the player changes to the next one.")
                    .only_if(on),
                Item::action("anki.profile.add", "New profile", "Add", json!({"do": "add-profile"}))
                    .note("It starts as a copy of this one.")
                    .ask("Name of the new profile", "", "Sentences")
                    .only_if(on && !names.is_empty()),
                Item::action("anki.profile.rename", "Name of this profile", "Rename", json!({"do": "rename-profile"}))
                    .ask("New name of the profile", &c.profile, "")
                    .only_if(on && !names.is_empty()),
                Item::action("anki.profile.remove", "This profile", "Remove", json!({"do": "remove-profile"}))
                    .confirm(format!("Remove the profile “{}”? Its decks, note types and fields are forgotten. Cards in Anki stay.", c.profile))
                    .only_if(on && names.len() > 1),
            ],
        );
        let Some(profile) = self.facts.config.anki_profile() else { return page };
        let own = |rest: &str| format!("{}.{rest}", name(&["anki", "profiles", &c.profile]));
        // Only the profile of the default file has defaults of its own. Others share what is no matter of taste.
        let common = |kind: Kind, setting: &str, title: &str| {
            let value = at(&self.values, &own(setting)).cloned();
            let default = at(&DEFAULTS, &format!("anki.profiles.default.{setting}")).cloned();
            self.valued(kind, Form::Same, &own(setting), title, value, default)
        };
        let choices = [("deny", "No"), ("allow-other-deck", "If the other card is in another deck"), ("allow", "Yes")];
        let choices = choices.iter().map(|(value, title)| Choice { value: (*value).into(), title: (*title).into(), note: String::new() }).collect();
        for (id, which, title, card) in [("word-cards", "term", "Word cards", &profile.term), ("kanji-cards", "kanji", "Kanji cards", &profile.kanji)] {
            page = page.group(id, title, self.card(&own(which), if which == "term" { "word" } else { "kanji" }, card));
        }
        let mut tags = vec![
            common(Kind::Lines, "tags", "Tags")
                .placeholder("nuvio")
                .note("{show} in a tag becomes the name of what plays, as in anime::{show}. A show that has cards already keeps its tag.")
                .checked(word)
                .only_if(on),
        ];
        let show = self.facts.show.trim();
        if !show.is_empty() && crate::tags::depend(&profile.tags) {
            let made = crate::tags::fill(&profile.tags, crate::tags::Playing { show, episode: "", names: &c.shows, known: &self.facts.anki.tags });
            let id = name(&["anki", "shows", show]);
            let value = json!(c.shows.get(show).cloned().unwrap_or_default());
            let text = self.valued(Kind::Text, Form::Same, &id, "Name of this show in the tags", Some(value), None);
            tags.push(text.placeholder(show).note(format!("“{show}” gets {}. Write a shorter name here, and it is remembered.", made.join(", "))).only_if(on));
        }
        page.group("tags", "Tags", tags).group(
            "all-cards",
            "All cards",
            vec![
                Item { choices: Some(choices), ..common(Kind::Choice, "duplicates", "Allow duplicates") }.only_if(on),
                common(Kind::Text, "newline", "Line breaks").note("What a line break in a subtitle becomes on the card.").code().only_if(on),
            ],
        )
    }

    /// Deck, note type and fields of one kind of card.
    fn card(&self, place: &str, markers: &str, card: &CardModel) -> Vec<Item> {
        let on = self.facts.config.anki.enabled;
        let list = |id: &str, title: &str, known: &[String]| Item {
            choices: Some(known.iter().map(|n| Choice { value: n.clone(), title: n.clone(), note: String::new() }).collect()),
            free: true,
            ..self.item(Kind::Choice, id, title)
        };
        let anki = &self.facts.anki;
        let missing = |known: &[String], what: &str| {
            (!what.is_empty() && !known.is_empty() && !known.iter().any(|k| k == what)).then_some("Anki has none with this name.")
        };
        let mut items = vec![
            list(&format!("{place}.deck"), "Deck", &anki.decks).warn(missing(&anki.decks, &card.deck)).only_if(on),
            list(&format!("{place}.model"), "Note type", &anki.models).warn(missing(&anki.models, &card.model)).only_if(on),
        ];
        let fields = anki.fields.get(&card.model);
        let mut names: Vec<&String> = fields.into_iter().flatten().collect();
        names.extend(card.fields.keys().filter(|n| !fields.is_some_and(|f| f.contains(n))));
        for field in names {
            let id = format!("{place}.fields.{}", name(&[field]));
            let mut item = self.item(Kind::Template, &id, field);
            // A field that has no line in the file is empty.
            item.value.get_or_insert(json!(""));
            item.markers = markers.into();
            let gone = fields.is_some_and(|f| !f.contains(field)) && !card.fields.get(field).is_none_or(String::is_empty);
            items.push(item.code().warn(gone.then(|| format!("“{}” has no field with this name.", card.model))).only_if(on));
        }
        let kanji = markers == "kanji";
        let named: Vec<&str> = guesses(anki, card, kanji).into_iter().map(|g| g.0).collect();
        if !named.is_empty() {
            items.push(
                Item::action(&format!("{place}.fill"), "Fill empty fields by their names", "Fill", json!({"do": "fill-fields", "kanji": kanji}))
                    .note(format!("For {}.", named.join(", ")))
                    .only_if(on),
            );
        }
        let strange = strangers(anki, card);
        if !strange.is_empty() {
            items.push(
                Item::action(&format!("{place}.drop"), "Fields of another note type", "Remove", json!({"do": "drop-fields", "kanji": kanji}))
                    .note(format!("These are not in “{}”: {}.", card.model, strange.join(", ")))
                    .confirm(format!("Remove what stands in these fields: {}?", strange.join(", ")))
                    .only_if(on),
            );
        }
        items
    }

    fn media(&self) -> Page {
        let c = &self.facts.config.media;
        Page::new("media", "Pictures and sound for cards", "What is taken from the video", "image")
            .group(
                "pictures",
                "Pictures",
                vec![
                    self.choice("media.screenshot-format", "Format", &[("jpg", "JPEG"), ("webp", "WebP"), ("png", "PNG")]),
                    self.number("media.screenshot-quality", "Quality", 1.0, 100.0, 1.0).unit("%").slider().only_if(c.screenshot_format != ImageFormat::Png),
                ],
            )
            .group(
                "sound",
                "Sound",
                vec![
                    self.choice(
                        "media.audio-format",
                        "Format",
                        &[("mp3", "MP3"), ("opus", "Opus"), ("ogg", "Ogg Vorbis"), ("m4a", "M4A (AAC)"), ("flac", "FLAC"), ("wav", "WAV")],
                    ),
                    self.number("media.audio-bitrate", "Bitrate", 32.0, 320.0, 8.0)
                        .unit("kbit/s")
                        .slider()
                        .only_if(!matches!(c.audio_format, AudioFormat::Flac | AudioFormat::Wav)),
                    self.number("media.audio-pad-start", "Start earlier", 0.0, 5.0, 0.05).unit("s").decimals(2).slider().note("Added before the line."),
                    self.number("media.audio-pad-end", "End later", 0.0, 5.0, 0.05).unit("s").decimals(2).slider().note("Added after the line."),
                    self.switch("media.audio-normalize", "Same loudness on every card"),
                    self.number("media.audio-db", "Loudness", -60.0, 0.0, 1.0).unit("dB").decimals(1).slider().only_if(c.audio_normalize),
                ],
            )
            .group(
                "clips",
                "Video clips",
                vec![self.number("media.video-height", "Height", 120.0, 2160.0, 40.0).unit("px").slider().note("For cards with the marker {video}.")],
            )
            .group(
                "making",
                "How they are made",
                vec![
                    self.choice("media.encoder", "Program", &[("auto", "Automatic"), ("mpv", "The mpv inside Nuvio"), ("ffmpeg", "ffmpeg")])
                        .note("ffmpeg has to be installed on its own."),
                ],
            )
    }

    fn audio(&self) -> Page {
        let sources = &self.facts.config.audio.sources;
        let codes = Language::ALL.map(Language::code).join(", ");
        let records = sources.iter().enumerate().map(|(i, source)| {
            let id = |rest: &str| format!("audio.sources.{i}.{rest}");
            // A default belongs to the source it was written for, wherever that is now.
            let same_source = |d: &&Value| d["name"] == source.name.as_str() || d["url"] == source.url.as_str();
            let origin = DEFAULTS["audio"]["sources"].as_array().into_iter().flatten().find(same_source);
            let own = |mut item: Item| {
                item.default = origin.and_then(|o| o.get(item.id.rsplit('.').next()?)).cloned();
                item.changed = item.value.as_ref().zip(item.default.as_ref()).is_some_and(|(v, d)| !same(v, d));
                item
            };
            let mut parts = vec![own(self.text(&id("name"), "Name")).checked(something)];
            // It is searched in its own way, so there is nothing to choose.
            if source.kind == SourceType::Commons {
                parts.extend([
                    own(self.text(&id("url"), "Address")).code().only_if(false),
                    own(self.choice(&id("type"), "The address gives", &[("commons", "Words read by volunteers")])).only_if(false),
                ]);
            } else {
                parts.extend([
                    own(self.text(&id("url"), "Address")).code().note("{term}, {reading} and {language} are filled in.").checked(source_address),
                    own(self.choice(&id("type"), "The address gives", &[("file", "The recording"), ("json", "A list of recordings, as for Yomitan")])),
                    own(self.text(&id("skip-md5"), "Not a recording").code().note("The MD5 of the file that some sites send when they do not have the word."))
                        .checked(md5),
                    own(self.lines(&id("languages"), "Only for these languages")).note(format!("One code per line: {codes}. Leave this empty to always ask it.")).checked(code),
                ]);
            }
            Record {
                id: i.to_string(),
                title: source.name.clone(),
                note: reqwest::Url::parse(&source.url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default(),
                items: parts,
                removable: true,
                confirm: format!("Remove {}?", source.name),
                ..Record::default()
            }
        });
        let list = Item {
            records: Some(records.collect()),
            movable: true,
            add: Some(Box::new(Item::action("audio.add", "Add a source", "Add", json!({"do": "add", "id": "audio.sources"})).ask(
                "Address, with {term} and {reading} where the word goes",
                "",
                "http://localhost:5050/?term={term}&reading={reading}",
            ))),
            ..Item::new(Kind::Records, "audio.sources", "Sources")
        };
        let mut items = vec![list];
        // Whoever removed the source from the start would not find its address again.
        for (i, source) in Config::default().audio.sources.iter().enumerate().filter(|(_, d)| !sources.iter().any(|s| s.url == d.url)) {
            items.push(
                Item::action(&format!("audio.known.{i}"), &source.name, "Add", json!({"do": "add", "id": "audio.sources", "value": source.url}))
                    .note("A free source that comes with Nuvigo."),
            );
        }
        if !sources.is_empty() {
            items.push(
                Item::action("audio.try", "Try the sources", "Try", json!({"do": "try-audio"})).note(format!("Asks each of them for {}, and tells what it gives.", self.facts.config.search.language.example().0)),
            );
        }
        Page::new("audio", "Word audio", "Recordings of single words", "speaker")
            .group(
                "playback",
                "Playback",
                vec![
                    self.number("audio.volume", "Volume", 0.0, 200.0, 5.0).unit("%").slider(),
                    self.switch("popup.auto-play-audio", "Play the word by itself").note("As soon as the popup opens."),
                    self.text("audio.website", "Page to look on")
                        .code()
                        .placeholder("None")
                        .note("The menu of the speaker button opens it in the browser. {term}, {reading} and {language} are filled in.")
                        .checked(|text| if text.is_empty() { Ok(()) } else { source_address(text) }),
                ],
            )
            .group("sources", "Sources", items)
            .note("The first one that has the word is used. The others are in the menu of the speaker button.")
    }

    fn keys(&self) -> Page {
        let mut page = Page::new("keys", "Keys", "Keyboard shortcuts in the player", "keyboard");
        for (id, title, keys) in KEYS {
            page = page.group(id, title, keys.iter().map(|(action, title, note)| self.key(action, title).note(*note)).collect());
        }
        let records = self.facts.config.commands().enumerate().map(|(i, (key, command))| {
            let id = name(&["keys", "mpv", key]);
            let pressed = if key.is_empty() { json!([]) } else { json!([key]) };
            Record {
                // Its number, so that it stays open when its key changes.
                id: i.to_string(),
                title: command.into(),
                note: if key.is_empty() { "No key yet".into() } else { key.into() },
                items: vec![
                    Item { form: Form::Name, value: Some(pressed), single: true, ..Item::new(Kind::Key, format!("name:{id}"), "Key") },
                    self.text(&id, "Command").code().note("As in mpv's input.conf.").checked(something),
                ],
                removable: true,
                ..Record::default()
            }
        });
        let list = Item {
            records: Some(records.collect()),
            add: Some(Box::new(Item::action("keys.add", "Add a command", "Add", json!({"do": "add", "id": "keys.mpv"})).ask(
                "Command of mpv, as in input.conf",
                "",
                "screenshot",
            ))),
            ..Item::new(Kind::Records, "keys.mpv", "Commands of mpv")
        };
        let mut page = page.group("mpv", "Commands of mpv", vec![list]).note("Any key can run a command of mpv or of one of its scripts.");
        warn_of_doubles(&mut page);
        page
    }

    fn player(&self) -> Page {
        Page::new("player", "Player", "Line list, control bar, mpv, and text in the picture", "player")
            .group(
                "list",
                "Line list",
                vec![
                    self.choice("subtitle-list.side", "Side", &[("left", "Left"), ("right", "Right")]),
                    self.number("subtitle-list.width", "Width", 0.12, 0.6, 0.01).percent().slider().note("Of the width of the window."),
                    self.number("subtitle-list.text-size", "Text size", 8.0, 48.0, 1.0).unit("px").slider(),
                    self.switch("subtitle-list.timestamps", "Times"),
                    self.switch("subtitle-list.ignore-whitespace", "Ignore spaces when searching"),
                    self.switch("subtitle-list.search-seeks", "Jump to each match").note("The video follows while you search the list."),
                ],
            )
            .group(
                "nuvio",
                "Nuvio's player",
                vec![
                    self.switch("player.hide-pause-screen", "Hide the pause screen")
                        .note("Keeps Nuvio's title screen from covering the subtitles while the video is paused."),
                    self.switch("player.button", "Button for words").note("In Nuvio's control bar, with the second subtitle and the line list."),
                    self.switch("player.settings-button", "Button for these settings").note("Next to it."),
                    self.switch("player.picture-button", "Button for text in the picture").note("Mark a place in the video, and the text there can be looked up."),
                ],
            )
            .group(
                "streams",
                "Streams",
                vec![
                    self.switch("streams.search-ahead", "Search ahead")
                        .note("Looks for streams as soon as a film or series is on the screen, so that they are there when you press play."),
                ],
            )
            .note(
                "The stream you used last is on top of the list, also for the next episode. \
                 With Reuse Last Link and Reuse Binge Group in Nuvio's playback settings, a video opens with it at once.",
            )
            .group(
                "mpv",
                "mpv",
                vec![
                    self.file("mpv.config-file", "Settings file", "conf")
                        .placeholder(example_path("mpv.conf"))
                        .note("An mpv.conf to load. It applies to the next video."),
                    self.lines("mpv.scripts", "Scripts")
                        .code()
                        .files(&["lua", "js"])
                        .placeholder(example_path("script.lua"))
                        .note("Paths of mpv scripts, one per line. They are loaded with the next video."),
                    self.formed(Kind::Lines, Form::Options, "mpv.options", "mpv.options", "Options")
                        .code()
                        .placeholder("hr-seek=yes")
                        .checked(option)
                        .note("As in mpv.conf, one per line. They apply to the next video."),
                ],
            )
            .group(
                "ocr",
                "Text in the picture",
                vec![
                    self.formed(Kind::Text, Form::Command, "ocr.command", "ocr.command", "Another program")
                        .code()
                        .note("In place of the one that is built in. It gets the path of an image as its last argument and prints the text."),
                ],
            )
            .note(&format!("{} reads it, which is downloaded when you use it for the first time.", crate::ocr::reader(self.facts.config.search.language).0))
    }

    /// Whose account it is, or why a service does not accept the key.
    fn account(&self, id: &str, key: &str, said: &Option<Result<String, String>>) -> Item {
        match said {
            _ if key.trim().is_empty() => Item::info(id, "Account", "Not connected", None),
            None => Item::info(id, "Account", "Asking", None),
            Some(Ok(name)) => Item::info(id, "Account", name.as_str(), Some(State::Ok)),
            Some(Err(why)) => Item::info(id, "Account", "Not connected", Some(State::Error)).note(super::sentence(why)),
        }
    }

    /// Nuvio's own "Tracking" shows this page too, below the services that are connected there.
    fn tracking(&self) -> Page {
        let (c, found) = (&self.facts.config.tracking, &self.facts.trackers);
        let on = c.nihongotracker.enabled;
        let japanese = self.facts.config.search.language == Language::Japanese;
        let mut own = vec![self.switch("tracking.nihongotracker.enabled", "Log in NihongoTracker").warn((!japanese).then_some("It is only for Japanese, and you learn another language now."))];
        if on && japanese {
            own.push(self.account("tracking.nihongotracker.account", &c.nihongotracker.key, &found.nihongotracker));
        }
        own.extend([
            Item::action("tracking.nihongotracker.page", "Where you get the key", "Open", json!({"do": "open", "what": "nihongotracker"}))
                .note("Make an API key in the settings of your account, and paste it below.")
                .only_if(on),
            Item { secret: true, ..self.text("tracking.nihongotracker.key", "API key") }.code().only_if(on),
            self.choice("tracking.nihongotracker.time", "Time in a log", &[("watched", "What you have watched"), ("episode", "The whole episode")])
                .note("Pauses do not count as watched.")
                .only_if(on),
            self.switch("tracking.nihongotracker.japanese-sound", "Only with Japanese sound").only_if(on),
            self.switch("tracking.nihongotracker.private", "Private logs").note("Others cannot see them.").only_if(on),
        ]);
        let mut page = Page::new("tracking", "Tracking", "Logs in NihongoTracker, and when a video counts", "check")
            .group("nihongotracker", "NihongoTracker", own)
            .note("If NihongoTracker imports your list from AniList, connect only one of the two here: otherwise each episode counts twice there.")
            .group(
                "when",
                "When it counts",
                vec![
                    self.choice("tracking.at", "A video counts as watched", &[("outro", "When its outro starts"), ("percent", "At a part of its length")])
                        .note("Nuvio knows the outro of many episodes, from the chapters of the file or from sites that collect them."),
                    self.number("tracking.percent", if c.at == LogAt::Outro { "If the outro is not known" } else { "At" }, 0.5, 0.98, 0.01).percent().slider().note("Of the length of the video."),
                    self.switch("tracking.button", "Button in the player").note("Logs what you have watched so far, or the whole episode, whenever you press it."),
                ],
            )
            .note("For NihongoTracker, and for AniList, which you connect in Nuvio's settings under Tracking.");
        if found.waiting > 0 {
            let logs = if found.waiting == 1 { "1 log".into() } else { format!("{} logs", found.waiting) };
            page = page.group("waiting", "Not sent yet", vec![Item::action("tracking.send", &logs, "Send now", json!({"do": "send-logs"})).note("They are sent by themselves as soon as it works.")]);
        }
        page
    }

    /// All of it is off at first, so the page only has what somebody has switched on.
    fn advice(&self) -> Page {
        let c = &self.facts.config;
        let (rows, home, titles) = (&c.recommendations, &c.stats.home, &c.stats.titles);
        let tracker = !c.tracking.nihongotracker.key.trim().is_empty();
        let words = !c.jiten.key.trim().is_empty();
        let by_jiten = rows.from == AdviceFrom::Jiten || !tracker;
        let by_level = rows.enabled && (rows.rows.both || rows.rows.level) && by_jiten;
        let only = || (c.search.language != Language::Japanese).then_some("It is only for Japanese, and you learn another language now.");
        let known = if self.facts.advice.level.is_empty() { String::new() } else { super::sentence(&self.facts.advice.level) };
        let account = self.account("jiten.account", &c.jiten.key, &self.facts.advice.jiten);
        Page::new("advice", "Recommendations and stats", "What to watch next, and how far you are", "compass")
            .group(
                "recommendations",
                "Recommendations",
                vec![
                    self.switch("recommendations.enabled", "Recommend what to watch")
                        .note("In rows on the home, which change by themselves a few seconds after these settings. Nuvio's settings for the home can move, rename and hide them.")
                        .warn(only()),
                    self.choice("recommendations.level", "Your level", &[("auto", "Automatic"), ("beginner", "Beginner"), ("easy", "Easy"), ("average", "Average"), ("hard", "Hard"), ("expert", "Expert")])
                        .note(if rows.level == AdviceLevel::Auto { known } else { String::new() })
                        .shown_if(by_level),
                    self.choice("recommendations.difficulty", "Difficulty", &[("easier", "A little easier"), ("level", "Your level"), ("harder", "A little harder")]).shown_if(by_level && rows.level == AdviceLevel::Auto),
                    self.switch("recommendations.anime", "Anime").shown_if(rows.enabled),
                    self.switch("recommendations.dramas", "Dramas").shown_if(rows.enabled),
                    self.switch("recommendations.films", "Films").shown_if(rows.enabled),
                    self.choice("recommendations.from", "Recommended by", &[("jiten", "Jiten"), ("nihongotracker", "NihongoTracker")])
                        .note(if by_jiten { "NihongoTracker still says what you have watched." } else { "At most 30 titles, and without the settings for the level." })
                        .shown_if(rows.enabled && tracker),
                ],
            )
            .group(
                "recommendations-rows",
                "Rows on the home",
                [
                    ("both", "Recommended for you", "What is like the titles you have watched, and suits your level."),
                    ("level", "For your level", ""),
                    ("seen", "Like what you have watched", ""),
                    ("beginner", "Beginner Japanese", "Well-known titles of each difficulty, from the easiest to the hardest."),
                    ("easy", "Easy Japanese", ""),
                    ("average", "Average Japanese", ""),
                    ("hard", "Hard Japanese", ""),
                    ("expert", "Expert Japanese", ""),
                ]
                .map(|(id, name, note)| self.switch(&format!("recommendations.rows.{id}"), name).note(note).shown_if(rows.enabled))
                .into(),
            )
            .group(
                "stats-titles",
                "Each title",
                vec![
                    self.switch("stats.titles.enabled", "Show what its Japanese is like").note("Next to the rating of IMDb, for everything that Jiten knows.").warn(only()),
                    self.switch("stats.titles.difficulty", "Difficulty").shown_if(titles.enabled),
                    self.switch("stats.titles.known", "How much of it you know").shown_if(titles.enabled && words),
                    self.switch("stats.titles.posters", "Also below posters").shown_if(titles.enabled),
                    self.switch("stats.titles.words", "Different words").note("This and the next one stand on the page of a title, in a line of their own.").shown_if(titles.enabled),
                    self.switch("stats.titles.speed", "Speed of speech").shown_if(titles.enabled),
                    self.switch("stats.titles.time", "Hours you have watched").shown_if(titles.enabled && tracker),
                ],
            )
            .group(
                "stats-home",
                "Your numbers on the home",
                vec![
                    self.switch("stats.home.enabled", "Show a few numbers")
                        .note(if words && !tracker { "How many words you know, next to the title of the first row." } else { "Next to the title of the first row." })
                        .warn(only().or((home.enabled && !tracker && !words).then_some("They come from NihongoTracker, which you connect under “Tracking”, or from Jiten, below."))),
                    self.switch("stats.home.level", "Level").shown_if(home.enabled && tracker),
                    self.switch("stats.home.streak", "Days in a row").shown_if(home.enabled && tracker),
                    self.switch("stats.home.week", "Hours this week").shown_if(home.enabled && tracker),
                    self.switch("stats.home.total", "Hours in total").shown_if(home.enabled && tracker),
                    // Jiten alone has only this number, so there is nothing to choose.
                    self.switch("stats.home.words", "Known words").shown_if(home.enabled && tracker && words),
                ],
            )
            .group(
                "jiten",
                "Jiten",
                vec![
                    account.shown_if(words),
                    Item::action("jiten.page", "Where you get the key", "Open", json!({"do": "open", "what": "jiten"})).note("Make an API key in the settings of your account, and paste it below."),
                    Item { secret: true, ..self.text("jiten.key", "API key") }.code(),
                ],
            )
            .note("None of this needs an account. With your words at Jiten it knows how much of a title you understand.")
    }

    /// What the card of AniList in Nuvio's own "Tracking" is made of (Trackers.kt).
    fn anilist(&self) -> Page {
        let page = Page::new("anilist", "AniList", "Your anime list", "check").group(
            "account",
            "",
            vec![
                self.account("tracking.anilist.account", &self.facts.config.tracking.anilist.token, &self.facts.trackers.anilist),
                Item::action("tracking.anilist.page", "Where you get the token", "Open", json!({"do": "open", "what": "anilist"})),
                Item { secret: true, ..self.text("tracking.anilist.token", "Token") }.code().note("Only if the browser does not come back to Nuvigo by itself: the text that it shows then."),
            ],
        );
        Page { elsewhere: true, ..page }
    }

    fn updates(&self) -> Page {
        let c = &self.facts.config.updates;
        let versions = &self.facts.versions;
        let modes = [("auto", "Download them"), ("notify", "Tell me"), ("off", "Off")];
        let mut page = Page::new("updates", "Updates and files", "Versions, the settings file, and starting over", "update")
            .group("versions", "Versions", self.versions())
            .group(
                "updating",
                "New versions",
                vec![
                    self.choice("updates.self", "Nuvigo", &modes),
                    self.choice("updates.nuvio", "Nuvio", &modes).note("A new Nuvio is used from the next start, once Nuvigo works with it."),
                    self.number("updates.check-every-hours", "Look every", 1.0, 168.0, 1.0)
                        .unit("hours")
                        .note("While Nuvigo is open. It also looks at every start.")
                        .only_if(c.app != UpdateMode::Off || c.nuvio != UpdateMode::Off),
                    self.text("nuvio.path", "Which Nuvio to start")
                        .code()
                        .files(&[])
                        .placeholder("The newest one")
                        .checked(nuvio_path)
                        .note(format!("The path of its program, or “flatpak”. Empty: the newest one on this computer. In use now: {}.", versions.place)),
                    self.switch("nuvio.quick-start", "Quick start")
                        .note("Keeps about 120 MB of Nuvio prepared, so that it opens faster. They are made once, after a video was open. Its home starts with the rows from the last time, and gets the new ones meanwhile."),
                ],
            )
            .group(
                "files",
                "Files",
                vec![
                    Item::action("files.config", "Settings file", "Open", json!({"do": "open", "what": "config"}))
                        .note("Everything on these pages is saved in config.toml, and changes you make in it apply at once."),
                    Item::action("files.log", "Log", "Open", json!({"do": "open", "what": "log"}))
                        .note("What the program did, for when something does not work."),
                    Item::action("files.start-over", "Default settings", "Reset everything", json!({"do": "start-over"}))
                        .confirm("Set everything back to the default, also the profiles for cards? Your settings from now are kept in a file next to it."),
                ],
            );
        if self.facts.memento {
            let free = !self.facts.busy.iter().any(|b| b == "memento");
            let question = "Your settings here are replaced, and kept in a file next to the new one.";
            page = page
                .group(
                    "memento",
                    "Memento",
                    vec![
                        Item::action("memento.all", "Settings and dictionaries", "Import", json!({"do": "import-memento", "dictionaries": true}))
                            .confirm(format!("Take over the settings, profiles and dictionaries of Memento? {question}"))
                            .only_if(free),
                        Item::action("memento.settings", "Only the settings", "Import", json!({"do": "import-memento"}))
                            .confirm(format!("Take over the settings and profiles of Memento? {question}"))
                            .only_if(free),
                    ],
                )
                .note("Memento is on this computer. It is only read, never changed.");
        }
        page
    }

    fn versions(&self) -> Vec<Item> {
        let v = &self.facts.versions;
        let [own, nuvio] = &v.news;
        let row = |id: &str, title: &str, version: &str, news: &Option<(String, Option<State>)>| {
            let (note, state) = news.clone().unwrap_or_default();
            Item::info(id, title, version, state).note(note)
        };
        let mut items = vec![row("updates.version.self", "Nuvigo", env!("CARGO_PKG_VERSION"), own), row("updates.version.nuvio", "Nuvio", &v.nuvio, nuvio)];
        if let Some((version, text)) = &v.broken {
            items.push(Item::info("updates.broken", &format!("Nuvio {version}"), "Not supported yet", Some(State::Warning)).note(super::sentence(text)));
        }
        if !v.flags.is_empty() {
            items.push(
                Item::action("updates.repair", "Prompt for the repair", "Copy", json!({"do": "repair"}))
                    .note(format!("For an AI agent like Claude Code or Codex. Raised flags in {}.", v.flags.join("; "))),
            );
        }
        let free = !self.facts.busy.iter().any(|b| b == super::updates::JOB);
        if !v.offers.is_empty() {
            items.push(Item::action("updates.fetch", &v.offers.join(" and "), "Update now", json!({"do": "update"})).only_if(free));
        }
        items.push(
            Item::action("updates.check", "Look for new versions", "Check now", json!({"do": "check-updates"}))
                .note(format!("Last time: {}.", v.checked.to_lowercase()))
                .only_if(free),
        );
        items
    }
}

type Keys = &'static [(&'static str, &'static str, &'static str)];

const KEYS: [(&str, &str, Keys); 5] = [
    (
        "words",
        "Words and cards",
        &[
            ("add-card", "Make a card", ""),
            ("next-word", "Next word", "In the popup."),
            ("previous-word", "Previous word", ""),
            ("play-audio", "Play the word", ""),
            ("search", "Search for a word", "Opens a box to type it."),
            ("ocr", "Read text in the picture", ""),
            ("next-anki-profile", "Next Anki profile", ""),
        ],
    ),
    (
        "lines",
        "Lines",
        &[
            ("previous-line", "Previous line", ""),
            ("next-line", "Next line", ""),
            ("replay-line", "Play the line again", ""),
            ("copy-line", "Copy the line", ""),
            ("toggle-pause-at-end", "Pause after every line", "Turns it on and off."),
        ],
    ),
    (
        "list",
        "Line list",
        &[
            ("subtitle-list", "Open the line list", ""),
            ("find", "Search the list", ""),
            ("find-next", "Next match", ""),
            ("find-previous", "Previous match", ""),
            ("copy-selected", "Copy the chosen lines", ""),
        ],
    ),
    (
        "subtitles",
        "Subtitles",
        &[
            ("toggle-subtitles", "Hide the first subtitle", ""),
            ("toggle-secondary", "Hide the second subtitle", ""),
            ("choose-secondary", "Choose the second subtitle", ""),
            ("swap-subtitles", "Swap the two subtitles", ""),
            ("smaller-text", "Smaller text", "These four change the subtitle under the pointer."),
            ("larger-text", "Larger text", ""),
            ("move-up", "Move up", ""),
            ("move-down", "Move down", ""),
            ("furigana", "Furigana", "Readings above the characters of the first subtitle."),
        ],
    ),
    ("player", "Player", &[("hide-controls", "Hide the controls", ""), ("open-config", "Open these settings", "")]),
];

/// A key that is there twice does only one of the two things.
fn warn_of_doubles(page: &mut Page) {
    let mut used: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let pressed = |item: &Item| -> Vec<String> {
        let list = item.value.as_ref().and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
        if item.kind == Kind::Key { list.filter_map(keys::plain).collect() } else { Vec::new() }
    };
    for item in page.groups.iter().flat_map(|g| &g.items) {
        for key in pressed(item) {
            used.entry(key).or_default().push((item.id.clone(), item.title.clone()));
        }
        for record in item.records.iter().flatten() {
            for inner in &record.items {
                for key in pressed(inner) {
                    used.entry(key).or_default().push((inner.id.clone(), record.title.clone()));
                }
            }
        }
    }
    let warn = |item: &mut Item| {
        let others: Vec<String> =
            pressed(item).iter().filter_map(|k| used.get(k)).flatten().filter(|(id, _)| *id != item.id).map(|(_, title)| format!("“{title}”")).collect();
        if !others.is_empty() {
            item.warning = format!("The same key is used for {}.", others.join(" and "));
        }
    };
    for item in page.groups.iter_mut().flat_map(|g| &mut g.items) {
        warn(item);
        item.records.iter_mut().flatten().flat_map(|r| &mut r.items).for_each(&warn);
    }
}

/// How the path of a file looks on this system.
fn example_path(file: &str) -> String {
    if cfg!(windows) { format!(r"C:\Users\you\{file}") } else { format!("~/{file}") }
}

// ---- What a text has to be ----

fn expression(text: &str) -> Result<()> {
    if let Err(e) = regex::Regex::new(text) {
        let reason = match &e {
            regex::Error::Syntax(text) => text.lines().last().unwrap_or_default().trim_start_matches("error: ").to_string(),
            other => other.to_string(),
        };
        bail!("“{text}” is not a regular expression: {reason}. Write \\( and \\) for real brackets");
    }
    Ok(())
}

fn word(text: &str) -> Result<()> {
    if text.trim().contains(char::is_whitespace) {
        bail!("“{text}” has a space in it. Put each one on a line of its own");
    }
    Ok(())
}

fn code(text: &str) -> Result<()> {
    if !Language::ALL.iter().any(|l| l.code() == text.trim()) {
        bail!("“{text}” is not one of the codes: {}", Language::ALL.map(Language::code).join(", "));
    }
    Ok(())
}

fn something(text: &str) -> Result<()> {
    if text.trim().is_empty() {
        bail!("This cannot be empty");
    }
    Ok(())
}

fn address(text: &str) -> Result<()> {
    if !(text.starts_with("http://") || text.starts_with("https://")) {
        bail!("“{text}” is not an address. It has to start with http:// or https://");
    }
    Ok(())
}

pub fn source_address(text: &str) -> Result<()> {
    address(text)?;
    if !["{term}", "{expression}", "{reading}"].iter().any(|marker| text.contains(marker)) {
        bail!("“{text}” would give the same for every word. Put {{term}} where the word goes");
    }
    Ok(())
}

fn md5(text: &str) -> Result<()> {
    if !text.is_empty() && (text.len() != 32 || !text.chars().all(|c| c.is_ascii_hexdigit())) {
        bail!("An MD5 has 32 letters and digits. Leave this empty if you do not know it");
    }
    Ok(())
}

fn option(text: &str) -> Result<()> {
    let (name, _) = text.split_once('=').unwrap_or(("", ""));
    if name.trim().is_empty() || name.trim().contains(char::is_whitespace) {
        bail!("“{text}” is not an option. Write it like hr-seek=yes");
    }
    Ok(())
}

fn nuvio_path(text: &str) -> Result<()> {
    let text = text.trim();
    if !text.is_empty() && text != "flatpak" && !crate::app::expand(text).exists() {
        bail!("There is no Nuvio at {text}. Leave this empty to use the newest one on this computer");
    }
    Ok(())
}

/// What can stand in the fields of a card.
pub fn markers() -> Value {
    let list =
        |all: &[&[(&str, &str)]]| json!(all.concat().iter().map(|(value, title)| json!({"value": format!("{{{value}}}"), "title": title})).collect::<Vec<_>>());
    json!({"word": list(&[WORD_MARKERS, VIDEO_MARKERS, FREQUENCY_MARKERS]), "kanji": list(&[KANJI_MARKERS, VIDEO_MARKERS, FREQUENCY_MARKERS])})
}

pub const WORD_MARKERS: &[(&str, &str)] = &[
    ("expression", "Word"),
    ("reading", "Reading"),
    ("furigana", "Word with furigana"),
    ("furigana-plain", "Word with furigana, in Anki's own notation"),
    ("audio", "Recording of the word"),
    ("glossary", "Definitions"),
    ("glossary-brief", "Definitions without the names of the dictionaries"),
    ("glossary-compact", "Definitions, each on one line"),
    ("selection", "Text marked in the popup"),
    ("pitch", "Pitch accent, drawn over the reading"),
    ("pitch-graphs", "Pitch accent as a graph"),
    ("pitch-positions", "Pitch accent as a number"),
    ("pitch-categories", "Pitch accent by name, like heiban"),
    ("tags", "Tags with their explanations"),
    ("tags-brief", "Tags"),
];

pub const KANJI_MARKERS: &[(&str, &str)] = &[
    ("character", "Kanji"),
    ("onyomi", "On readings"),
    ("kunyomi", "Kun readings"),
    ("glossary", "Meanings"),
    ("stroke-count", "Number of strokes"),
    ("tags", "Tags with their explanations"),
    ("tags-brief", "Tags"),
];

pub const VIDEO_MARKERS: &[(&str, &str)] = &[
    ("sentence", "Line"),
    ("sentence-2", "Line of the second subtitle"),
    ("cloze-prefix", "Line before the word"),
    ("cloze-body", "Word as it is in the line"),
    ("cloze-suffix", "Line after the word"),
    ("context", "Lines chosen in the line list"),
    ("context-2", "The same lines of the second subtitle"),
    ("audio-media", "Sound of the line"),
    ("audio-context", "Sound of the chosen lines"),
    ("screenshot-video", "Picture"),
    ("screenshot", "Picture with the subtitles"),
    ("video", "Video clip of the line"),
    ("title", "Title and episode"),
    ("show", "Title"),
    ("episode", "Episode"),
    ("timestamp", "Time in the video"),
    ("clipboard", "Clipboard"),
];

pub const FREQUENCY_MARKERS: &[(&str, &str)] = &[
    ("frequencies", "Frequencies"),
    ("frequency-harmonic-rank", "Rank, harmonic mean"),
    ("frequency-average-rank", "Rank, average"),
    ("frequency-harmonic-occurrence", "Occurrences, harmonic mean"),
    ("frequency-average-occurrence", "Occurrences, average"),
];
