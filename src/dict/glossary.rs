//! Turns Yomitan definitions (text, images, structured content) into HTML, for the popup and for cards.

use nuvigo_dict::json::Node;

/// Decides the address of an image. The popup and a card need different ones.
pub trait Media {
    fn source(&mut self, path: &str) -> Option<String>;
}

/// For text, and for attributes in double quotes. Apostrophes stay, so words on cards can be found.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    escape_into(text, &mut out);
    out
}

fn escape_into(text: &str, out: &mut String) {
    let mut from = 0;
    for (at, c) in text.bytes().enumerate() {
        let name = match c {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            _ => continue,
        };
        out.push_str(&text[from..at]);
        out.push_str(name);
        from = at + 1;
    }
    out.push_str(&text[from..]);
}

/// One piece of HTML per definition. Deinflection pointers ([word, [rules]]) are not definitions. `glossary` is JSON.
pub fn render(glossary: &str, media: &mut dyn Media) -> Vec<String> {
    let Some(glossary) = Node::read(glossary) else { return Vec::new() };
    let one = |item: &Node| {
        let mut out = String::new();
        match (item, item.get("type").and_then(Node::text)) {
            (Node::Text(s), _) => text(s, &mut out),
            (_, Some("text")) => text(item.get("text")?.text()?, &mut out),
            (_, Some("image")) => image(item, media, &mut out),
            (_, Some("structured-content")) => {
                out.push_str("<span class=\"structured-content\">");
                node(item.get("content")?, media, &mut out);
                out.push_str("</span>");
            }
            _ => return None,
        }
        (!out.is_empty()).then_some(out)
    };
    glossary.list().iter().filter_map(one).collect()
}

fn text(s: &str, out: &mut String) {
    for (i, line) in s.lines().enumerate() {
        if i > 0 {
            out.push_str("<br>");
        }
        escape_into(line, out);
    }
}

fn node(value: &Node, media: &mut dyn Media, out: &mut String) {
    match value {
        Node::Text(s) => text(s, out),
        Node::List(items) => items.iter().for_each(|i| node(i, media, out)),
        Node::Object(_) => {
            let Some(tag) = value.get("tag").and_then(Node::text) else { return };
            match tag {
                "br" => out.push_str("<br>"),
                "img" => image(value, media, out),
                "a" => link(value, media, out),
                "ruby" | "rt" | "rp" | "table" | "thead" | "tbody" | "tfoot" | "tr" | "td" | "th" | "span" | "div" | "ol" | "ul" | "li" | "details"
                | "summary" => {
                    out.push('<');
                    out.push_str(tag);
                    out.push_str(" class=\"gloss-sc-");
                    out.push_str(tag);
                    out.push('"');
                    common(value, out);
                    for (name, key) in [("colspan", "colSpan"), ("rowspan", "rowSpan")] {
                        if let Some(n) = value.get(key).and_then(Node::number) {
                            attribute(out, name, &(n as u64).to_string());
                        }
                    }
                    if value.get("open") == Some(&Node::Bool(true)) {
                        out.push_str(" open");
                    }
                    out.push('>');
                    if let Some(content) = value.get("content") {
                        node(content, media, out);
                    }
                    out.push_str("</");
                    out.push_str(tag);
                    out.push('>');
                }
                _ => {
                    if let Some(content) = value.get("content") {
                        node(content, media, out);
                    }
                }
            }
        }
        _ => {}
    }
}

fn attribute(out: &mut String, name: &str, value: &str) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    escape_into(value, out);
    out.push('"');
}

fn common(value: &Node, out: &mut String) {
    for name in ["lang", "title"] {
        if let Some(s) = value.get(name).and_then(Node::text) {
            attribute(out, name, s);
        }
    }
    for (key, v) in value.get("data").map_or(&[][..], Node::object) {
        if let Some(name) = data_name(key) {
            attribute(out, &name, v.text().unwrap_or_default());
        }
    }
    if let Some(style) = value.get("style") {
        let css = style_text(style);
        if !css.is_empty() {
            attribute(out, "style", &css);
        }
    }
}

/// The name Yomitan gives these attributes (element.dataset["sc" + Key]), which the dictionaries'
/// own style sheets rely on: partOfSpeech is data-sc-part-of-speech, 見出 is data-sc見出.
fn data_name(key: &str) -> Option<String> {
    let mut out = String::from("data-sc");
    for (i, c) in key.chars().enumerate() {
        if c.is_ascii() && !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) {
            return None;
        }
        if c.is_ascii_uppercase() || (i == 0 && c.is_ascii_lowercase()) {
            out.push('-');
        }
        out.push(c.to_ascii_lowercase());
    }
    (!key.is_empty()).then_some(out)
}

const STYLES: &[&str] = &[
    "background",
    "backgroundColor",
    "borderColor",
    "borderRadius",
    "borderStyle",
    "borderWidth",
    "clipPath",
    "color",
    "cursor",
    "fontSize",
    "fontStyle",
    "fontWeight",
    "listStyleType",
    "margin",
    "marginBottom",
    "marginLeft",
    "marginRight",
    "marginTop",
    "padding",
    "paddingBottom",
    "paddingLeft",
    "paddingRight",
    "paddingTop",
    "textAlign",
    "textDecorationColor",
    "textDecorationLine",
    "textDecorationStyle",
    "textEmphasis",
    "textShadow",
    "verticalAlign",
    "whiteSpace",
    "wordBreak",
];

fn style_text(style: &Node) -> String {
    let mut out = String::new();
    for (key, value) in style.object() {
        if !STYLES.contains(&&**key) {
            continue;
        }
        let value = match value {
            Node::Text(s) => s.to_string(),
            // Yomitan reads bare margin numbers as em.
            Node::Number(n) if key.starts_with("margin") => format!("{n}em"),
            Node::Number(n) => n.to_string(),
            Node::List(items) => items.iter().filter_map(Node::text).collect::<Vec<_>>().join(" "),
            _ => continue,
        };
        let lower = value.to_ascii_lowercase();
        if value.contains([';', '{', '}', '<', '\\']) || lower.contains("url(") || lower.contains("expression(") {
            continue;
        }
        for c in key.chars() {
            if c.is_ascii_uppercase() {
                out.push('-');
            }
            out.push(c.to_ascii_lowercase());
        }
        out.push(':');
        out.push_str(&value);
        out.push(';');
    }
    out
}

fn link(value: &Node, media: &mut dyn Media, out: &mut String) {
    let href = value.get("href").and_then(Node::text).unwrap_or_default();
    let mut close = "</span>";
    if href.starts_with("http://") || href.starts_with("https://") {
        out.push_str("<a class=\"gloss-link\" target=\"_blank\" rel=\"noreferrer noopener\"");
        attribute(out, "href", href);
        close = "</a>";
    } else if let Some(query) = query_of(href) {
        // The popup searches for this when it is clicked.
        out.push_str("<a class=\"gloss-link\"");
        attribute(out, "data-query", &query);
        close = "</a>";
    } else {
        out.push_str("<span");
    }
    common(value, out);
    out.push('>');
    if let Some(content) = value.get("content") {
        node(content, media, out);
    }
    out.push_str(close);
}

fn query_of(href: &str) -> Option<String> {
    let query = href.strip_prefix('?')?;
    let value = query.split('&').find_map(|p| p.strip_prefix("query="))?;
    Some(percent_encoding::percent_decode_str(&value.replace('+', " ")).decode_utf8_lossy().into_owned())
}

fn image(value: &Node, media: &mut dyn Media, out: &mut String) {
    let Some(path) = value.get("path").and_then(Node::text) else { return };
    let alt = ["alt", "title", "description"].iter().find_map(|k| value.get(k).and_then(Node::text)).unwrap_or_default();
    let Some(source) = media.source(path) else {
        text(alt, out);
        return;
    };
    let number = |key: &str| value.get(key).and_then(Node::number).filter(|n| *n > 0.0);
    let (width, height) = (number("width"), number("height"));
    let units = if value.get("sizeUnits").and_then(Node::text) == Some("em") { "em" } else { "px" };
    let mut css = String::new();
    match (number("preferredWidth"), number("preferredHeight")) {
        (Some(w), _) => css += &format!("width:{w}{units};"),
        (None, Some(h)) => css += &format!("height:{h}{units};"),
        (None, None) => match (width, height) {
            (Some(w), _) => css += &format!("width:{w}{units};"),
            (None, Some(h)) => css += &format!("height:{h}{units};"),
            _ => {}
        },
    }
    if let (Some(w), Some(h)) = (width, height) {
        css += &format!("aspect-ratio:{w}/{h};");
    }
    for (key, name) in [("verticalAlign", "vertical-align"), ("border", "border"), ("borderRadius", "border-radius"), ("imageRendering", "image-rendering")] {
        if let Some(v) = value.get(key).and_then(Node::text)
            && !v.contains([';', '{', '}', '<', '('])
        {
            css += &format!("{name}:{v};");
        }
    }
    if value.get("pixelated") == Some(&Node::Bool(true)) {
        css += "image-rendering:pixelated;";
    }
    let monochrome = value.get("appearance").and_then(Node::text) == Some("monochrome");
    out.push_str("<img");
    attribute(out, "class", if monochrome { "gloss-image gloss-image-mono" } else { "gloss-image" });
    attribute(out, "src", &source);
    attribute(out, "alt", alt);
    if let Some(title) = value.get("title").and_then(Node::text) {
        attribute(out, "title", title);
    }
    css += "max-width:100%;height:auto;";
    attribute(out, "style", &css);
    out.push('>');
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    struct Fixed;
    impl Media for Fixed {
        fn source(&mut self, path: &str) -> Option<String> {
            Some(format!("m/{path}"))
        }
    }

    fn html(value: Value) -> String {
        render(&value.to_string(), &mut Fixed).join("|")
    }

    #[test]
    fn text_is_escaped() {
        assert_eq!(html(json!(["a <b> & c\nd"])), "a &lt;b&gt; &amp; c<br>d");
        assert_eq!(html(json!([["食べる", ["past"]]])), "");
    }

    #[test]
    fn structured_content() {
        let out = html(json!([{"type": "structured-content", "content": [
            {"tag": "ul", "data": {"content": "glossary", "partOfSpeech": "n"}, "style": {"listStyleType": "circle", "marginTop": 1, "evil": "x"},
             "content": {"tag": "li", "content": "to eat"}},
            {"tag": "script", "content": "alert(1)"},
            {"tag": "a", "href": "?query=%E7%8C%AB&wildcards=off", "content": "猫"},
            {"tag": "a", "href": "javascript:alert(1)", "content": "x"}
        ]}]));
        assert!(out.contains(r#"<ul class="gloss-sc-ul" data-sc-content="glossary" data-sc-part-of-speech="n" style="list-style-type:circle;margin-top:1em;"><li class="gloss-sc-li">to eat</li></ul>"#), "{out}");
        assert!(out.contains("data-query=\"猫\""));
        assert!(!out.contains("script") && !out.contains("javascript"), "{out}");
    }

    #[test]
    fn data_names_match_yomitan() {
        let names = ["content", "partOfSpeech", "見出", "1st", "a b"].map(data_name);
        assert_eq!(names.map(Option::unwrap_or_default), ["data-sc-content", "data-sc-part-of-speech", "data-sc見出", "data-sc1st", ""]);
    }

    #[test]
    fn styles_cannot_break_out() {
        let out = html(
            json!([{"type": "structured-content", "content": {"tag": "span", "style": {"color": "red;background:url(http://x)", "fontWeight": "bold"}, "content": "a"}}]),
        );
        assert!(out.contains("style=\"font-weight:bold;\"") && !out.contains("url"), "{out}");
    }

    #[test]
    fn images() {
        let out = html(json!([{"type": "image", "path": "a b.png", "width": 20, "height": 10, "title": "T"}]));
        assert!(out.contains("src=\"m/a b.png\"") && out.contains("width:20px") && out.contains("aspect-ratio:20/10"), "{out}");
    }
}
