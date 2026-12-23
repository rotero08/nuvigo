//! The fonts on this computer.

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub family: String,
    /// It has kana and kanji.
    pub japanese: bool,
}
