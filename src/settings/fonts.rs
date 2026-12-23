//! The fonts on this computer, for the settings that name one.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub family: String,
    /// It has kana and kanji.
    pub japanese: bool,
}

/// All of them, the ones that can write Japanese first. This opens every font file, so it takes a moment.
pub fn installed() -> Vec<Font> {
    let mut files = fontdb::Database::new();
    files.load_system_fonts();
    let mut found: BTreeMap<&str, bool> = BTreeMap::new();
    for face in files.faces() {
        // On macOS a dot marks the ones that are only for the system.
        let Some(family) = face.families.first().map(|f| f.0.as_str()).filter(|f| !f.starts_with('.')) else {
            continue;
        };
        let japanese = found.entry(family).or_default();
        *japanese = *japanese || files.with_face_data(face.id, writes_japanese).unwrap_or_default();
    }
    let mut fonts: Vec<Font> = found.into_iter().map(|(family, japanese)| Font { family: family.into(), japanese }).collect();
    fonts.sort_by_cached_key(|f| (!f.japanese, f.family.to_lowercase()));
    fonts
}

fn writes_japanese(file: &[u8], index: u32) -> bool {
    ttf_parser::Face::parse(file, index).is_ok_and(|face| ['あ', 'ア', '食', '語'].iter().all(|c| face.glyph_index(*c).is_some()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_ones_for_japanese_come_first() {
        let start = std::time::Instant::now();
        let fonts = super::installed();
        println!("{} fonts in {:?}, {} for Japanese", fonts.len(), start.elapsed(), fonts.iter().filter(|f| f.japanese).count());
        assert!(fonts.is_sorted_by_key(|f| !f.japanese));
    }
}
