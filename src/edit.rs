//! Changes to the text of the config file that keep its comments and its layout.

use crate::config::DEFAULT;
use anyhow::{Context, Result, bail};
use std::sync::LazyLock;
use toml_edit::{Array, ArrayOfTables, Decor, DocumentMut, Item, Key, RawString, Table, TableLike, Value};

/// These belong to the user as a whole: once the file has its own, the default ones are gone.
/// So the file gets the default ones before something in them is changed.
const WHOLE: [[&str; 2]; 2] = [["anki", "profiles"], ["audio", "sources"]];

static DEFAULTS: LazyLock<DocumentMut> = LazyLock::new(|| DEFAULT.parse().expect("default config is valid"));

/// The parts of a setting's name, like `anki.profiles."My profile".tags` or `audio.sources.0.url`.
pub fn parts(setting: &str) -> Result<Vec<String>> {
    let keys = Key::parse(setting).ok().with_context(|| format!("\"{setting}\" is not the name of a setting"))?;
    Ok(keys.iter().map(|k| k.get().to_string()).collect())
}

/// Whether the default file has a number with a point there, so that 1 is written as 1.0.
pub fn is_decimal(place: &[String]) -> bool {
    let Some((last, above)) = place.split_last() else { return false };
    let table = above.iter().try_fold(DEFAULTS.as_table() as &dyn TableLike, |table, part| table.get(part)?.as_table_like());
    table.and_then(|t| t.get(last)).is_some_and(Item::is_float)
}

/// The name made of these parts, with quotes where one needs them.
pub fn name(parts: &[&str]) -> String {
    parts.iter().map(|p| Key::new(*p).display_repr().into_owned()).collect::<Vec<_>>().join(".")
}

pub struct Edit(DocumentMut);

impl Edit {
    pub fn new(text: &str) -> Result<Self> {
        Ok(Self(text.parse()?))
    }

    pub fn text(&self) -> String {
        self.0.to_string()
    }

    /// Takes over a section that another file has.
    pub fn carry_over(&mut self, other: &Self, section: &str) {
        if let Some(item) = other.0.get(section) {
            self.0.insert(section, unplaced(item));
        }
    }

    /// The table with this name. Missing ones are made.
    fn table(&mut self, place: &[String]) -> Result<&mut dyn TableLike> {
        for [group, whole] in WHOLE {
            if place.len() >= 2 && place[0] == group && place[1] == whole {
                let table = enter(self.0.as_table_mut(), &place[..1]).context("this place in the file is taken")?;
                if table.get(whole).is_none_or(Item::is_none) {
                    table.insert(whole, unplaced(&DEFAULTS[group][whole]));
                }
            }
        }
        enter(self.0.as_table_mut(), place).with_context(|| format!("{} cannot be changed here. Change it in the file", place.join(".")))
    }

    pub fn set(&mut self, place: &[String], value: Value) -> Result<()> {
        let (last, above) = place.split_last().context("a setting needs a name")?;
        let table = self.table(above)?;
        match table.get_mut(last) {
            Some(Item::Value(old)) => replace(old, value),
            None | Some(Item::None) => {
                // New in this file: with the words that explain it in the default file.
                let (key, value) = match explained(above, last) {
                    Some((key, decor)) => (key, value.decorated(decor.0, decor.1)),
                    None => (Key::new(last), value),
                };
                table.remove(last);
                table.entry_format(&key).or_insert(Item::Value(value));
            }
            Some(_) => bail!("{} is more than one value", place.join(".")),
        }
        Ok(())
    }

    pub fn remove(&mut self, place: &[String]) -> Result<()> {
        let (last, above) = place.split_last().context("a setting needs a name")?;
        self.table(above)?.remove(last);
        Ok(())
    }

    /// Gives an entry another name, in the same place.
    pub fn rename(&mut self, place: &[String], name: &str) -> Result<()> {
        let (last, above) = place.split_last().context("a setting needs a name")?;
        let table = self.table(above)?;
        let entries: Vec<(Key, Item)> = table.iter().filter_map(|(k, item)| Some((table.key(k)?.clone(), item.clone()))).collect();
        table.clear();
        for (key, item) in entries {
            let key = if key.get() == last { Key::new(name).with_leaf_decor(key.leaf_decor().clone()) } else { key };
            table.entry_format(&key).or_insert(item);
        }
        Ok(())
    }

    /// Adds a copy of a table next to it.
    pub fn copy(&mut self, place: &[String], name: &str) -> Result<()> {
        let (last, above) = place.split_last().context("a setting needs a name")?;
        let table = self.table(above)?;
        let mut new = unplaced(table.get(last).with_context(|| format!("{} is not there", place.join(".")))?);
        if let Item::Table(new) = &mut new {
            without_words(new);
        }
        table.insert(name, new);
        Ok(())
    }

    /// Removes a table. The words that explain it go to the next one, if it was the first.
    pub fn drop_table(&mut self, place: &[String]) -> Result<()> {
        let (last, above) = place.split_last().context("a setting needs a name")?;
        let table = self.table(above)?;
        let first = table.iter().next().is_some_and(|(name, _)| name == last);
        let gone = table.remove(last);
        let next = table.iter().next().map(|(name, _)| name.to_string());
        if let (true, Some(Item::Table(gone)), Some(next)) = (first, gone, next)
            && let Some(Item::Table(next)) = table.get_mut(&next)
        {
            hand_over(&gone, next);
        }
        Ok(())
    }

    /// Changes the list of the tables with this name, like all of `[[audio.sources]]`.
    /// The words above the first one explain them all, so they stay above the first one.
    pub fn list(&mut self, place: &[String], change: impl FnOnce(&mut Vec<Table>) -> Result<()>) -> Result<()> {
        let (last, above) = place.split_last().context("a setting needs a name")?;
        // Called with the list's own name, so that the default ones are brought in.
        let _ = self.table(place);
        let table = self.table(above)?;
        let mut all: Vec<Table> = match table.get(last) {
            Some(Item::ArrayOfTables(all)) => all.iter().map(unplaced_table).collect(),
            Some(Item::Value(Value::Array(all))) => all.iter().filter_map(|v| Some(v.as_inline_table()?.clone().into_table())).collect(),
            _ => Vec::new(),
        };
        let words = all.first().map(|t| t.decor().clone()).or_else(|| {
            let known = above.iter().try_fold(DEFAULTS.as_item(), |item, part| item.get(part))?.get(last)?;
            Some(known.as_array_of_tables()?.get(0)?.decor().clone())
        });
        if let Some(first) = all.first_mut() {
            *first.decor_mut() = Decor::new("\n", "");
        }
        change(&mut all)?;
        for (i, table) in all.iter_mut().enumerate() {
            if let (0, Some(words)) = (i, &words) {
                *table.decor_mut() = words.clone();
            } else if table.decor().prefix().is_none() {
                *table.decor_mut() = Decor::new("\n", "");
            }
        }
        let item = if all.is_empty() {
            // Nothing at all would bring the default ones back.
            Item::Value(Value::Array(Array::new()))
        } else {
            Item::ArrayOfTables(ArrayOfTables::from_iter(all))
        };
        table.insert(last, item);
        Ok(())
    }
}

fn enter<'a>(table: &'a mut dyn TableLike, place: &[String]) -> Option<&'a mut dyn TableLike> {
    let Some((first, rest)) = place.split_first() else { return Some(table) };
    if table.get(first).is_none_or(Item::is_none) {
        let mut new = Table::new();
        new.set_implicit(true);
        table.insert(first, Item::Table(new));
    }
    // One of several tables is named by its number.
    let number = rest.first().and_then(|r| r.parse::<usize>().ok());
    match (table.get_mut(first)?, number) {
        (Item::ArrayOfTables(all), Some(n)) => enter(all.get_mut(n)?, &rest[1..]),
        (Item::Value(Value::Array(all)), Some(n)) => enter(all.get_mut(n)?.as_inline_table_mut()?, &rest[1..]),
        (item, _) => enter(item.as_table_like_mut()?, rest),
    }
}

/// A copy without its line numbers, or it would be written between the tables that have them.
fn unplaced(item: &Item) -> Item {
    match item {
        Item::Table(table) => Item::Table(unplaced_table(table)),
        Item::ArrayOfTables(all) => Item::ArrayOfTables(all.iter().map(unplaced_table).collect()),
        other => other.clone(),
    }
}

fn unplaced_table(table: &Table) -> Table {
    let mut new = Table::new();
    *new.decor_mut() = table.decor().clone();
    new.set_implicit(table.is_implicit());
    new.set_dotted(table.is_dotted());
    for (name, item) in table.iter() {
        new.insert_formatted(table.key(name).unwrap_or(&Key::new(name)), unplaced(item));
    }
    new
}

/// Only an empty line above each table, instead of explanations that are in the file already.
fn without_words(table: &mut Table) {
    *table.decor_mut() = Decor::new("\n", "");
    for (_, item) in table.iter_mut() {
        if let Item::Table(inside) = item {
            without_words(inside);
        }
    }
}

/// Gives the explanations above a table, and above the ones inside it, to another one.
fn hand_over(from: &Table, to: &mut Table) {
    let explains = |table: &Table| raw(table.decor().prefix()).contains('#');
    if explains(from) && !explains(to) || raw(to.decor().prefix()).trim().is_empty() {
        *to.decor_mut() = from.decor().clone();
    }
    for (name, item) in to.iter_mut() {
        if let (Some(Item::Table(from)), Item::Table(to)) = (from.get(name.get()), item) {
            hand_over(from, to);
        }
    }
}

/// What stands around a value in the default file.
fn explained(above: &[String], last: &str) -> Option<(Key, (String, String))> {
    let mut table: &dyn TableLike = DEFAULTS.as_table();
    for part in above {
        table = table.get(part)?.as_table_like()?;
    }
    let (key, value) = (table.key(last)?.clone(), table.get(last)?.as_value()?);
    Some((key, (raw(value.decor().prefix()), raw(value.decor().suffix()))))
}

fn raw(text: Option<&RawString>) -> String {
    text.and_then(RawString::as_str).unwrap_or_default().to_string()
}

fn replace(old: &mut Value, mut new: Value) {
    if let (Value::Array(old), Value::Array(new)) = (&*old, &mut new) {
        keep_entries(old, new);
    }
    *new.decor_mut() = old.decor().clone();
    *old = new;
}

/// Entries that stay are written as before and keep their comments, and a list with one entry per line stays one.
fn keep_entries(old: &Array, new: &mut Array) {
    let mut free: Vec<usize> = (0..old.len()).collect();
    let mut kept: Vec<Option<usize>> = Vec::new();
    for value in new.iter_mut() {
        let at = free.iter().position(|i| old.get(*i).and_then(Value::as_str) == value.as_str()).map(|i| free.remove(i));
        if let Some(same) = at.and_then(|i| old.get(i)) {
            *value = same.clone();
        }
        kept.push(at);
    }
    new.fmt();
    // What stands before each entry, and at the end. The first line of it belongs to the entry before.
    let mut gaps: Vec<String> = old.iter().map(|v| raw(v.decor().prefix())).collect();
    gaps.push(raw(old.iter().last().and_then(|v| v.decor().suffix())) + &raw(Some(old.trailing())));
    if new.is_empty() || !gaps.iter().any(|g| g.contains('\n')) {
        return;
    }
    let split = |i: usize| gaps[i].split_once('\n').unwrap_or(("", &gaps[i]));
    let indent = gaps.iter().filter_map(|g| g.rsplit_once('\n')).map(|g| g.1).find(|i| !i.is_empty()).unwrap_or("  ").to_string();
    let mut behind = split(0).0.to_string();
    for (value, at) in new.iter_mut().zip(kept) {
        let before = at.map_or(indent.clone(), |i| split(i).1.to_string());
        *value.decor_mut() = Decor::new(format!("{behind}\n{before}"), "");
        behind = at.map_or(String::new(), |i| split(i + 1).0.to_string());
    }
    new.set_trailing(format!("{behind}\n{}", split(old.len()).1));
    new.set_trailing_comma(true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{parse, set_in};

    #[test]
    fn names_with_dots_and_spaces() {
        for (setting, wanted) in
            [("search.delay", vec!["search", "delay"]), (r#"anki.profiles."My. profile".tags"#, vec!["anki", "profiles", "My. profile", "tags"])]
        {
            assert_eq!(parts(setting).unwrap(), wanted);
            assert_eq!(name(&wanted), setting);
        }
        assert_eq!(parts(&name(&["keys", "mpv", ""])).unwrap(), ["keys", "mpv", ""]);
        assert!(parts("a..b").is_err());
    }

    #[test]
    fn a_change_touches_only_its_line() {
        for (setting, value) in
            [("popup.width", Value::from(610)), ("audio.sources.0.name", "Mine".into()), ("anki.profiles.default.term.fields.Front", "{audio}".into())]
        {
            let text = set_in(DEFAULT, setting, value).unwrap();
            let changed = DEFAULT.lines().zip(text.lines()).filter(|(a, b)| a != b).count();
            assert_eq!((changed, text.lines().count()), (1, DEFAULT.lines().count()), "{setting}");
        }
    }

    #[test]
    fn a_new_line_brings_its_explanation() {
        let text = set_in("[popup]\nheight = 300\n", "popup.width", 610.into()).unwrap();
        assert_eq!(text, "[popup]\nheight = 300\nwidth = 610                 # pixels\n");
    }

    #[test]
    fn a_whole_is_brought_in_first() {
        let c = parse(&set_in("", "audio.sources.0.name", "Mine".into()).unwrap()).unwrap().config;
        assert_eq!((c.audio.sources.len(), c.audio.sources[0].name.as_str()), (3, "Mine"));
        assert!(c.audio.sources[0].url.starts_with("https://"));
        let text = set_in("[popup]\nwidth = 610\n", "anki.profiles.default.newline", "<br/>".into()).unwrap();
        let c = parse(&text).unwrap().config;
        assert_eq!((c.anki_profile().unwrap().newline.as_str(), c.anki_profile().unwrap().term.fields.len()), ("<br/>", 2));
        assert!(text.starts_with("[popup]\nwidth = 610\n") && text.contains("# Markers:"), "{text}");
    }

    #[test]
    fn lists_keep_their_comments() {
        let text = "[subtitle]\nremove = [  # what is cut\n  'a',   # names\n  # sounds\n  'b',\n  'c'  # signs\n]\n";
        let set = |new: &[&str]| set_in(text, "subtitle.remove", Array::from_iter(new.iter().copied()).into()).unwrap();
        assert_eq!(set(&["a", "b", "c"]), text.replace("'c'  # signs", "'c',  # signs"));
        assert_eq!(set(&["b", "d"]), "[subtitle]\nremove = [  # what is cut\n  # sounds\n  'b',\n  \"d\",\n]\n");
        assert_eq!(
            set_in("[subtitle]\nremove = ['a', 'b']  # x\n", "subtitle.remove", Array::from_iter(["b", "c"]).into()).unwrap(),
            "[subtitle]\nremove = ['b', \"c\"]  # x\n"
        );
    }

    #[test]
    fn renaming_keeps_the_place() {
        let mut edit = Edit::new(DEFAULT).unwrap();
        edit.rename(&["anki", "profiles", "default"].map(String::from), "My profile").unwrap();
        assert_eq!(edit.text(), DEFAULT.replace("[anki.profiles.default", "[anki.profiles.\"My profile\""));
        let mut edit = Edit::new("[keys.mpv]\nF1 = \"a\"  # one\nF2 = \"b\"\n").unwrap();
        edit.rename(&["keys", "mpv", "F1"].map(String::from), "Ctrl+F1").unwrap();
        assert_eq!(edit.text(), "[keys.mpv]\n\"Ctrl+F1\" = \"a\"  # one\nF2 = \"b\"\n");
    }

    #[test]
    fn lists_of_tables() {
        let place = ["audio", "sources"].map(String::from);
        let names = |text: &str| parse(text).unwrap().config.audio.sources.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
        let mut edit = Edit::new(DEFAULT).unwrap();
        edit.list(&place, |all| {
            let mut new = Table::new();
            new.insert("name", "Second".into());
            new.insert("url", "http://localhost".into());
            all.insert(0, new);
            Ok(())
        })
        .unwrap();
        assert_eq!(names(&edit.text()), ["Second", "JapanesePod101", "WaniKani", "Wikimedia Commons"]);
        // They stay where they were, above the cards.
        let text = edit.text();
        assert!(text.find("Second").unwrap() < text.find("JapanesePod101").unwrap());
        assert!(text.find("JapanesePod101").unwrap() < text.find("# Cards through AnkiConnect").unwrap(), "{text}");
        edit.list(&place, |all| {
            all.clear();
            Ok(())
        })
        .unwrap();
        assert!(names(&edit.text()).is_empty());
        edit.list(&place, |all| {
            assert!(all.is_empty());
            Ok(())
        })
        .unwrap();
        let mut edit = Edit::new("").unwrap();
        edit.list(&place, |all| {
            assert_eq!(all.len(), 3);
            Ok(())
        })
        .unwrap();
        assert_eq!(names(&edit.text()), ["JapanesePod101", "WaniKani", "Wikimedia Commons"]);
    }
}
