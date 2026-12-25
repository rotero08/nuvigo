//! What the pages add, remove, move and rename: entries of lists, and profiles for cards. Each of
//! these changes the text of the config file.

use super::{Facts, anki, pages, short_name};
use crate::config::{AudioSource, CardModel, Config, DEFAULT, SourceType};
use crate::dict::store::matches;
use crate::edit::Edit;
use anyhow::{Context, Result, bail};
use toml_edit::{Array, Table};

const GONE: &str = "This is not there any more. Open the page again";

fn place(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| p.to_string()).collect()
}

fn shift<T>(all: &mut Vec<T>, from: usize, to: usize) -> Result<()> {
    if from >= all.len() {
        bail!(GONE);
    }
    let one = all.remove(from);
    all.insert(to.min(all.len()), one);
    Ok(())
}

/// The default file. The section for developers stays, because nobody would know that it is gone.
pub fn all_defaults(text: &str) -> String {
    let (Ok(mut new), Ok(old)) = (Edit::new(DEFAULT), Edit::new(text)) else { return DEFAULT.into() };
    new.carry_over(&old, "developer");
    new.text()
}

// ---- Dictionaries ----

/// `to` counts the installed ones, in the order the pages show.
pub fn move_dictionary(facts: &Facts, text: &str, title: &str, to: usize) -> Result<String> {
    let mut titles: Vec<&str> = facts.dictionaries.iter().map(|d| d.title.as_str()).collect();
    let from = titles.iter().position(|t| *t == title).context(GONE)?;
    shift(&mut titles, from, to)?;
    let before = &facts.config.dictionaries.order;
    let name_of = |title: &str| {
        // The name that is there already, unless it stands for several.
        let own = |name: &&String| matches(title, name) && titles.iter().filter(|t| matches(t, name)).count() == 1;
        before.iter().find(own).cloned().unwrap_or_else(|| short_name(title, &titles).into())
    };
    let mut new: Vec<String> = titles.iter().map(|t| name_of(t)).collect();
    // A dictionary that is not installed now may come back, so its name stays behind the one it stood behind.
    for (i, gone) in before.iter().enumerate().filter(|(_, name)| !titles.iter().any(|t| matches(t, name))) {
        let at = before[..i].iter().rev().find_map(|name| new.iter().position(|n| n == name)).map_or(0, |at| at + 1);
        new.insert(at, gone.clone());
    }
    let mut edit = Edit::new(text)?;
    edit.set(&place(&["dictionaries", "order"]), Array::from_iter(new).into())?;
    Ok(edit.text())
}

// ---- Word audio ----

/// The source of the default file with this address.
pub fn known_source(url: &str) -> Option<AudioSource> {
    Config::default().audio.sources.into_iter().find(|s| s.url == url)
}

/// A new one, called after its site if it has no name.
pub fn add_source(config: &Config, text: &str, source: AudioSource) -> Result<String> {
    if source.kind != SourceType::Commons {
        pages::source_address(&source.url)?;
    }
    let site = || {
        let address = reqwest::Url::parse(&source.url).ok()?;
        let host = address.host_str()?.to_string();
        Some(address.port().map_or(host.clone(), |port| format!("{host}:{port}")))
    };
    let name = if source.name.is_empty() { site().unwrap_or_else(|| "Source".into()) } else { source.name.clone() };
    let mut new = Table::new();
    new["name"] = toml_edit::value(another_name(&name, |n| config.audio.sources.iter().any(|s| s.name == n)));
    new["url"] = toml_edit::value(&source.url);
    new["type"] = toml_edit::value(match source.kind {
        SourceType::File => "file",
        SourceType::Json => "json",
        SourceType::Commons => "commons",
    });
    if !source.skip_md5.is_empty() {
        new["skip-md5"] = toml_edit::value(&source.skip_md5);
    }
    if !source.languages.is_empty() {
        new["languages"] = toml_edit::value(Array::from_iter(source.languages.iter().map(|l| l.code())));
    }
    change_sources(text, |all| {
        all.push(new);
        Ok(())
    })
}

/// Sources go by their number, because two can have the same name.
pub fn remove_source(text: &str, number: &str) -> Result<String> {
    let at: usize = number.parse().context(GONE)?;
    change_sources(text, |all| {
        if at >= all.len() {
            bail!(GONE);
        }
        all.remove(at);
        Ok(())
    })
}

pub fn move_source(text: &str, number: &str, to: usize) -> Result<String> {
    let from = number.parse().context(GONE)?;
    change_sources(text, |all| shift(all, from, to))
}

fn change_sources(text: &str, change: impl FnOnce(&mut Vec<Table>) -> Result<()>) -> Result<String> {
    let mut edit = Edit::new(text)?;
    edit.list(&place(&["audio", "sources"]), change)?;
    Ok(edit.text())
}

fn another_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let numbered = (2..).map(|n| format!("{name} {n}"));
    std::iter::once(name.to_string()).chain(numbered).find(|n| !taken(n)).unwrap_or_default()
}

// ---- Keys for commands of mpv ----

/// It has no key yet. The file names commands by their key, so only one of them can be without.
pub fn add_command(config: &Config, text: &str, command: &str) -> Result<String> {
    let command = command.trim();
    if command.is_empty() {
        bail!("Type the command first");
    }
    if let Some((_, other)) = config.commands().find(|(key, _)| key.is_empty()) {
        bail!("“{other}” has no key yet. Give it one first");
    }
    let mut edit = Edit::new(text)?;
    edit.set(&place(&["keys", "mpv", ""]), command.into())?;
    Ok(edit.text())
}

/// They go by their number, so that an open one stays open when its key changes.
pub fn remove_command(config: &Config, text: &str, number: &str) -> Result<String> {
    let (key, _) = number.parse().ok().and_then(|n| config.commands().nth(n)).context(GONE)?;
    let mut edit = Edit::new(text)?;
    edit.remove(&place(&["keys", "mpv", key]))?;
    Ok(edit.text())
}

// ---- Profiles for cards ----

fn free_name<'a>(config: &Config, name: &'a str) -> Result<&'a str> {
    let name = name.trim();
    if name.is_empty() {
        bail!("Type a name first");
    }
    if config.anki.profiles.contains_key(name) {
        bail!("There is a profile called “{name}” already");
    }
    Ok(name)
}

/// The new one starts as a copy of the one in use.
pub fn add_profile(config: &Config, text: &str, name: &str) -> Result<String> {
    let name = free_name(config, name)?;
    let mut edit = Edit::new(text)?;
    edit.copy(&place(&["anki", "profiles", &config.anki.profile]), name)?;
    edit.set(&place(&["anki", "profile"]), name.into())?;
    Ok(edit.text())
}

pub fn rename_profile(config: &Config, text: &str, name: &str) -> Result<String> {
    if name.trim() == config.anki.profile {
        return Ok(text.into());
    }
    let name = free_name(config, name)?;
    let mut edit = Edit::new(text)?;
    edit.rename(&place(&["anki", "profiles", &config.anki.profile]), name)?;
    edit.set(&place(&["anki", "profile"]), name.into())?;
    Ok(edit.text())
}

/// The next one is used then.
pub fn remove_profile(config: &Config, text: &str) -> Result<String> {
    let all = &config.anki.profiles;
    let at = all.get_index_of(&config.anki.profile).context(GONE)?;
    if all.len() < 2 {
        bail!("This is the only profile. Add another one first");
    }
    let next = if at + 1 < all.len() { at + 1 } else { at - 1 };
    let (next, _) = all.get_index(next).context(GONE)?;
    let mut edit = Edit::new(text)?;
    edit.drop_table(&place(&["anki", "profiles", &config.anki.profile]))?;
    edit.set(&place(&["anki", "profile"]), next.as_str().into())?;
    Ok(edit.text())
}

fn card(config: &Config, kanji: bool) -> Result<&CardModel> {
    let profile = config.anki_profile().context(GONE)?;
    Ok(if kanji { &profile.kanji } else { &profile.term })
}

fn field(config: &Config, kanji: bool, name: &str) -> Vec<String> {
    place(&["anki", "profiles", &config.anki.profile, if kanji { "kanji" } else { "term" }, "fields", name])
}

/// Fills the fields that are empty and have a name that says what they are for.
pub fn fill_fields(facts: &Facts, text: &str, kanji: bool) -> Result<String> {
    let mut edit = Edit::new(text)?;
    for (name, markers) in anki::guesses(&facts.anki, card(&facts.config, kanji)?, kanji) {
        edit.set(&field(&facts.config, kanji, name), markers.into())?;
    }
    Ok(edit.text())
}

/// Removes what was written for fields that the note type does not have.
pub fn drop_fields(facts: &Facts, text: &str, kanji: bool) -> Result<String> {
    let mut edit = Edit::new(text)?;
    for name in anki::strangers(&facts.anki, card(&facts.config, kanji)?) {
        edit.remove(&field(&facts.config, kanji, name))?;
    }
    Ok(edit.text())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse;
    use crate::settings::Installed;
    use std::sync::Arc;

    fn config(text: &str) -> Config {
        let loaded = parse(text).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        loaded.config
    }

    #[test]
    fn dictionaries_change_places() {
        let titles = ["A [2026-01-01]", "B", "C (new)", "C (old)"];
        let moved = |order: &str, title: &str, to: usize| {
            let text = DEFAULT.replace("order = [] ", &format!("order = {order} "));
            let mut dictionaries: Vec<Installed> = titles.iter().map(|t| Installed { title: (*t).into(), ..Installed::default() }).collect();
            let config = config(&text);
            let place = |t: &str| config.dictionaries.order.iter().position(|n| matches(t, n)).unwrap_or(usize::MAX);
            dictionaries.sort_by_key(|d| place(&d.title));
            let facts = Facts { config: Arc::new(config), dictionaries, ..Facts::default() };
            super::tests::config(&move_dictionary(&facts, &text, title, to).unwrap()).dictionaries.order
        };
        // Without a date where that is enough.
        assert_eq!(moved("[]", "B", 0), ["B", "A", "C (new)", "C (old)"]);
        assert_eq!(moved("[]", "A [2026-01-01]", 99), ["B", "C (new)", "C (old)", "A"]);
        assert_eq!(moved(r#"["X", "b", "Y", "Z"]"#, "B", 1), ["X", "A", "b", "Y", "Z", "C (new)", "C (old)"]);
    }

    #[test]
    fn starting_over_keeps_the_section_for_developers() {
        let own = DEFAULT.replace("width = 500", "width = 600") + "\n# mine\n[developer]\nproject = \"/source\"\n";
        let text = all_defaults(&own);
        assert_eq!(text, DEFAULT.to_string() + "\n# mine\n[developer]\nproject = \"/source\"\n");
        assert!(config(&text).develops());
        assert_eq!((all_defaults(DEFAULT).as_str(), all_defaults("[popup").as_str()), (DEFAULT, DEFAULT));
    }

    #[test]
    fn sources_come_and_go() {
        let names = |text: &str| config(text).audio.sources.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
        let url = "http://localhost:5050/?term={term}&reading={reading}";
        let add =
            |text: &str, url: &str, kind| add_source(&config(text), text, AudioSource { name: String::new(), url: url.into(), kind, skip_md5: String::new(), languages: Vec::new() });
        let one = add(DEFAULT, url, SourceType::Json).unwrap();
        let two = add(&one, url, SourceType::File).unwrap();
        let known = ["JapanesePod101", "WaniKani", "Wikimedia Commons"];
        let with = |new: &[&'static str]| [&known[..], new].concat();
        assert_eq!(names(&two), with(&["localhost:5050", "localhost:5050 2"]));
        let new = &config(&two).audio.sources[3];
        assert_eq!((new.url.as_str(), new.kind, new.skip_md5.as_str()), (url, SourceType::Json, ""));

        let moved = move_source(&two, "4", 0).unwrap();
        assert_eq!(names(&moved), [&["localhost:5050 2"][..], &with(&["localhost:5050"])].concat());
        assert_eq!(names(&move_source(&moved, "0", 9).unwrap()), with(&["localhost:5050", "localhost:5050 2"]));
        // What explains the others stays, and so does everything after them.
        for text in [&one, &two, &moved] {
            assert!(text.starts_with(&DEFAULT[..DEFAULT.find("[[audio.sources]]").unwrap()]), "{text}");
            assert!(text.ends_with(&DEFAULT[DEFAULT.find("\n# Cards through").unwrap()..]), "{text}");
        }
        let none = ["0"; 5].iter().fold(two, |text, number| remove_source(&text, number).unwrap());
        assert!(names(&none).is_empty());
        assert!(remove_source(&none, "0").is_err() && move_source(&none, "0", 0).is_err());
        assert_eq!(names(&add(&none, url, SourceType::File).unwrap()), ["localhost:5050"]);
        assert!(add(DEFAULT, "http://localhost/", SourceType::File).unwrap_err().to_string().contains("{term}"));
        // Those from the start come back with all they had.
        let all = config(DEFAULT).audio.sources;
        let back = all.iter().fold(none, |text, s| add_source(&config(&text), &text, known_source(&s.url).unwrap()).unwrap());
        assert_eq!(format!("{:?}", config(&back).audio.sources), format!("{all:?}"));
        assert!(known_source(url).is_none());
    }

    #[test]
    fn commands_come_and_go() {
        let text = add_command(&config(DEFAULT), DEFAULT, " screenshot ").unwrap();
        assert_eq!(config(&text).commands().collect::<Vec<_>>(), [("", "screenshot")]);
        assert!(add_command(&config(&text), &text, "cycle mute").unwrap_err().to_string().contains("“screenshot” has no key yet"));
        let text = DEFAULT.replace("[keys.mpv]\n", "[keys.mpv]\nF9 = \"b\"  # mine\nF1 = \"a\"\n");
        assert_eq!(config(&text).commands().collect::<Vec<_>>(), [("F9", "b"), ("F1", "a")]);
        let rest = remove_command(&config(&text), &text, "1").unwrap();
        assert_eq!(rest, text.replace("F1 = \"a\"\n", ""));
        assert!(remove_command(&config(&rest), &rest, "1").is_err());
        assert!(add_command(&config(DEFAULT), DEFAULT, " ").is_err());
    }

    #[test]
    fn profiles_come_and_go() {
        let names = |text: &str| config(text).anki.profiles.keys().cloned().collect::<Vec<_>>();
        let two = add_profile(&config(DEFAULT), DEFAULT, "My 2nd. one").unwrap();
        assert_eq!((names(&two), config(&two).anki.profile.as_str()), (vec!["default".to_string(), "My 2nd. one".into()], "My 2nd. one"));
        assert_eq!(format!("{:?}", config(&two).anki.profiles[0]), format!("{:?}", config(&two).anki.profiles[1]));
        // The explanations are there once, and what follows the cards still does.
        assert_eq!(two.matches("# Markers:").count(), 1);
        assert!(two.contains(&DEFAULT[DEFAULT.find("\n# Sound, pictures").unwrap()..]), "{two}");
        assert!(two.find("My 2nd. one\".kanji.fields").unwrap() < two.find("# Sound, pictures").unwrap());

        let renamed = rename_profile(&config(&two), &two, " Other ").unwrap();
        assert_eq!((names(&renamed), config(&renamed).anki.profile.as_str()), (vec!["default".to_string(), "Other".into()], "Other"));
        assert!(rename_profile(&config(&two), &two, "default").unwrap_err().to_string().contains("already"));
        assert!(add_profile(&config(&two), &two, "  ").is_err());

        let one = remove_profile(&config(&renamed), &renamed).unwrap();
        assert_eq!(one, DEFAULT);
        assert!(remove_profile(&config(&one), &one).is_err());
        // Without the first one, the next takes over the explanations.
        let first = two.replace("profile = \"My 2nd. one\"", "profile = \"default\"");
        let other = remove_profile(&config(&first), &first).unwrap();
        assert_eq!((names(&other), config(&other).anki.profile.as_str()), (vec!["My 2nd. one".to_string()], "My 2nd. one"));
        assert_eq!(other, DEFAULT.replace("profiles.default", "profiles.\"My 2nd. one\"").replace("profile = \"default\"", "profile = \"My 2nd. one\""));
    }

    #[test]
    fn profiles_in_other_ways_to_write_them() {
        let fields = "{ F = \"{expression}\" }";
        for text in [
            format!("[anki]\nenabled = true\nprofile = \"a\"\nprofiles = {{ a = {{ term = {{ deck = \"D\", fields = {fields} }} }} }}\n"),
            format!("[anki]\nenabled = true\nprofile = \"a\"\nprofiles.a.term.deck = \"D\"\nprofiles.a.term.fields = {fields}\n"),
            format!("anki.enabled = true\nanki.profile = \"a\"\n[anki.profiles]\na.term = {{ deck = \"D\", fields = {fields} }}\n"),
        ] {
            let shown = |text: &str| config(text).anki.profiles.iter().map(|(n, p)| format!("{n} {} {}", p.term.deck, p.term.fields["F"])).collect::<Vec<_>>();
            let two = add_profile(&config(&text), &text, "b c").unwrap();
            assert_eq!(shown(&two), ["a D {expression}", "b c D {expression}"], "{two}");
            let renamed = rename_profile(&config(&two), &two, "d").unwrap();
            assert_eq!((shown(&renamed).len(), config(&renamed).anki.profile.as_str()), (2, "d"), "{renamed}");
            let one = remove_profile(&config(&renamed), &renamed).unwrap();
            assert_eq!((shown(&one), config(&one).anki.profile.as_str()), (vec!["a D {expression}".to_string()], "a"), "{one}");
        }
    }

    #[test]
    fn fields_are_filled_by_their_names() {
        let fields = ["ID", "Word", "Sentence", "Notes"].map(String::from).to_vec();
        let anki = anki::Anki { models: vec!["Basic".into()], fields: [("Basic".to_string(), fields)].into(), ..anki::Anki::default() };
        let facts = |text: &str| Facts { config: Arc::new(config(text)), anki: anki.clone(), ..Facts::default() };
        let filled = fill_fields(&facts(DEFAULT), DEFAULT, false).unwrap();
        let term = |text: &str| config(text).anki_profile().unwrap().term.fields.clone();
        assert_eq!(term(&filled).keys().collect::<Vec<_>>(), ["Front", "Back", "ID", "Word", "Sentence"]);
        assert_eq!((term(&filled)["ID"].as_str(), term(&filled)["Word"].as_str()), ("{expression}", "{expression}"));
        let clean = drop_fields(&facts(&filled), &filled, false).unwrap();
        assert_eq!(term(&clean).keys().collect::<Vec<_>>(), ["ID", "Word", "Sentence"]);
        // What is there stays as it is.
        assert_eq!(fill_fields(&facts(&clean), &clean, false).unwrap(), clean);
        assert_eq!(config(&clean).anki_profile().unwrap().kanji.fields.len(), 2);
    }
}
