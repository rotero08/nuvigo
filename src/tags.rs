//! The tags of a card. `{show}`, `{episode}` and `{title}` in them become what plays, so every card says where it is from.

use indexmap::IndexMap;

/// What the tags are made from.
#[derive(Clone, Copy)]
pub struct Playing<'a> {
    pub show: &'a str,
    pub episode: &'a str,
    /// The user's own names for shows.
    pub names: &'a IndexMap<String, String>,
    /// All tags that Anki has.
    pub known: &'a [String],
}

const MARKERS: [&str; 3] = ["{show}", "{episode}", "{title}"];

/// Whether what plays is a part of these tags.
pub fn depend(tags: &[String]) -> bool {
    tags.iter().any(|tag| MARKERS.iter().any(|m| tag.contains(m)))
}

/// The tags for Anki. One that asks for the show is left out when nothing plays.
pub fn fill(templates: &[String], playing: Playing) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for template in templates {
        if let Some(tag) = one(template.trim(), playing).filter(|tag| !tag.is_empty() && !out.contains(tag)) {
            out.push(tag);
        }
    }
    out
}

fn one(template: &str, playing: Playing) -> Option<String> {
    if !MARKERS.iter().any(|m| template.contains(m)) {
        return Some(template.into());
    }
    let show = playing.show.trim();
    if show.is_empty() {
        return None;
    }
    let own = playing.names.get(show).map(|name| name.trim()).filter(|name| !name.is_empty());
    let name = own.unwrap_or(show);
    let title = format!("{name} {}", playing.episode);
    let filled = template.replace("{show}", &part(name)).replace("{episode}", &part(playing.episode)).replace("{title}", &part(&title));
    // A show that has cards already keeps its tag, however it was written there.
    if own.is_none() && let Some(above) = template.strip_suffix("{show}") {
        return Some(known(above, show, playing.known).cloned().unwrap_or(filled));
    }
    Some(filled)
}

/// A space of any kind. The last one is empty braille, which some people put into tags for a space.
fn is_blank(c: char) -> bool {
    c.is_whitespace() || c == '\u{2800}'
}

/// Anki ends a tag at a space, and "::" begins the next level.
fn part(text: &str) -> String {
    let text = text.replace("::", ":").replace('"', "");
    text.split(is_blank).filter(|word| !word.is_empty()).collect::<Vec<_>>().join("_")
}

/// The tag of this show among the ones right below `above`: "Dr.Stone" for "Dr. STONE", and "Frieren" for "Frieren: Beyond Journey's End".
fn known<'a>(above: &str, show: &str, tags: &'a [String]) -> Option<&'a String> {
    let below = || tags.iter().filter_map(|tag| Some((tag, tag.strip_prefix(above)?))).filter(|(_, name)| !name.contains("::"));
    let called = |name: &str| {
        let name = plain(name);
        below().find(|(_, own)| !name.is_empty() && plain(own) == name).map(|(tag, _)| tag)
    };
    called(show).or_else(|| [": ", " - ", " – ", " ~", " (", "："].iter().filter_map(|mark| show.find(mark)).min().and_then(|end| called(&show[..end])))
}

/// Without what people write differently: case, spaces and signs.
fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(template: &str, show: &str, names: &[(&str, &str)]) -> Option<String> {
        let names = names.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let known = ["アニメ", "アニメ::86", "アニメ::Dr.Stone", "アニメ::EDEN", "アニメ::Frieren", "アニメ::Hokkaido_Gals", "アニメ::Re:Zero", "アニメ::Re:Zero::x", "漫画::Yotsuba"].map(String::from);
        fill(&[template.into()], Playing { show, episode: "S1E4", names: &names, known: &known }).pop()
    }

    #[test]
    fn shows_keep_the_tag_they_have() {
        let made = |show| tag("アニメ::{show}", show, &[]).unwrap();
        assert_eq!(made("Dr. STONE"), "アニメ::Dr.Stone");
        assert_eq!(made("Hokkaido Gals"), "アニメ::Hokkaido_Gals");
        assert_eq!(made("Frieren: Beyond Journey's End"), "アニメ::Frieren");
        assert_eq!(made("Re:ZERO"), "アニメ::Re:Zero");
        // Another show that only begins the same, and one from another shelf.
        assert_eq!(made("Eden of the East"), "アニメ::Eden_of_the_East");
        assert_eq!(made("Yotsuba"), "アニメ::Yotsuba");
    }

    #[test]
    fn names_of_the_user_win() {
        let own = [("Dr. STONE", "ドクターストーン"), ("Nana", " ")];
        assert_eq!(tag("アニメ::{show}", "Dr. STONE", &own).unwrap(), "アニメ::ドクターストーン");
        assert_eq!(tag("アニメ::{show}", "Nana", &own).unwrap(), "アニメ::Nana");
    }

    #[test]
    fn a_tag_is_one_word() {
        assert_eq!(tag("a::{title}", "One　\u{2800} \"Two\" :: x", &[]).unwrap(), "a::One_Two_:_x_S1E4");
        assert_eq!(tag("nuvio", "", &[]).unwrap(), "nuvio");
        assert_eq!(tag("アニメ::{show}", " ", &[]), None);
        assert!(depend(&["x".into(), "y::{show}".into()]) && !depend(&["x".into(), "{expression}".into()]));
    }
}
