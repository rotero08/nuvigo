//! The fonts on this computer, for the settings that name one.

use crate::dict::language::Language;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub family: String,
    /// Which of the languages with characters it can write.
    pub writes: Vec<Language>,
}

/// All of them, by their names. This opens every font file, so it takes a moment.
pub fn installed() -> Vec<Font> {
    let mut files = fontdb::Database::new();
    files.load_system_fonts();
    let mut found: BTreeMap<&str, Vec<Language>> = BTreeMap::new();
    for face in files.faces() {
        // On macOS a dot marks the ones that are only for the system.
        let Some(family) = face.families.first().map(|f| f.0.as_str()).filter(|f| !f.starts_with('.')) else {
            continue;
        };
        let writes = found.entry(family).or_default();
        for (language, characters) in CHARACTERS {
            if !writes.contains(&language) && files.with_face_data(face.id, |file, index| has(file, index, characters)).unwrap_or_default() {
                writes.push(language);
            }
        }
    }
    let mut fonts: Vec<Font> = found.into_iter().map(|(family, writes)| Font { family: family.into(), writes }).collect();
    fonts.sort_by_cached_key(|f| f.family.to_lowercase());
    fonts
}

/// Characters that a font for the language has, and one for another language does not have by chance.
const CHARACTERS: [(Language, [char; 4]); 2] = [(Language::Japanese, ['あ', 'ア', '食', '語']), (Language::Chinese, ['们', '说', '这', '习'])];

fn has(file: &[u8], index: u32, characters: [char; 4]) -> bool {
    ttf_parser::Face::parse(file, index).is_ok_and(|face| characters.iter().all(|c| face.glyph_index(*c).is_some()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn they_are_found() {
        let start = std::time::Instant::now();
        let fonts = super::installed();
        println!("{} fonts in {:?}, {} for Japanese", fonts.len(), start.elapsed(), fonts.iter().filter(|f| f.writes.contains(&super::Language::Japanese)).count());
        assert!(fonts.is_sorted_by_key(|f| f.family.to_lowercase()));
    }
}
