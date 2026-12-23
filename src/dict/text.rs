//! Small Japanese text helpers.

use unicode_normalization::UnicodeNormalization;

pub fn is_kanji(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}'
        | '\u{20000}'..='\u{323AF}' | '々' | '〆' | '〇')
}

pub fn is_kana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}' | '\u{309D}'..='\u{309F}' | '\u{30A1}'..='\u{30FF}')
}

pub fn hiragana(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut previous = None;
    for c in text.chars() {
        let new = match c {
            '\u{30A1}'..='\u{30F6}' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            '\u{30FD}' | '\u{30FE}' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            // ラーメン and らあめん are the same word.
            'ー' => previous.and_then(long_vowel).unwrap_or(c),
            _ => c,
        };
        out.push(new);
        previous = Some(new);
    }
    out
}

pub fn katakana(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{3041}'..='\u{3096}' | '\u{309D}' | '\u{309E}' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

fn long_vowel(c: char) -> Option<char> {
    Some(match c {
        'あ' | 'か' | 'が' | 'さ' | 'ざ' | 'た' | 'だ' | 'な' | 'は' | 'ば' | 'ぱ' | 'ま' | 'や' | 'ら' | 'わ' | 'ぁ' | 'ゃ' | 'ゎ' => 'あ',
        'い' | 'き' | 'ぎ' | 'し' | 'じ' | 'ち' | 'ぢ' | 'に' | 'ひ' | 'び' | 'ぴ' | 'み' | 'り' | 'ぃ' => 'い',
        'う' | 'く' | 'ぐ' | 'す' | 'ず' | 'つ' | 'づ' | 'ぬ' | 'ふ' | 'ぶ' | 'ぷ' | 'む' | 'ゆ' | 'る' | 'ぅ' | 'ゅ' | 'ゔ' => 'う',
        'え' | 'け' | 'げ' | 'せ' | 'ぜ' | 'て' | 'で' | 'ね' | 'へ' | 'べ' | 'ぺ' | 'め' | 'れ' | 'ぇ' => 'え',
        'お' | 'こ' | 'ご' | 'そ' | 'ぞ' | 'と' | 'ど' | 'の' | 'ほ' | 'ぼ' | 'ぽ' | 'も' | 'よ' | 'ろ' | 'を' | 'ぉ' | 'ょ' => 'う',
        _ => return None,
    })
}

/// すっっごーーい gives すっごーい (`all` false) and すごい (`all` true).
fn collapse_emphasis(text: &str, all: bool) -> String {
    let emphatic = |c: char| matches!(c, 'っ' | 'ッ' | 'ー' | '〜' | '～');
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        // The first and last characters are never emphasis.
        if emphatic(c) && i > 0 && i + 1 < chars.len() && (all || chars[i - 1] == c) {
            continue;
        }
        out.push(c);
    }
    out
}

/// The spellings under which a piece of text may be in a dictionary, the text itself first.
pub fn variants(text: &str) -> Vec<String> {
    let mut out = vec![text.to_string()];
    let mut add = |s: String| {
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };
    let wide: String = text.nfkc().collect();
    add(wide.clone());
    add(hiragana(&wide));
    add(katakana(&wide));
    for all in [false, true] {
        let short = collapse_emphasis(&wide, all);
        add(hiragana(&short));
        add(short);
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ruby {
    pub text: String,
    pub reading: String,
}

/// Puts each part of the reading over the kanji it belongs to: 食べ物 + たべもの gives 食[た]べ物[もの].
pub fn furigana(expression: &str, reading: &str) -> Vec<Ruby> {
    let whole = |reading: &str| vec![Ruby { text: expression.into(), reading: reading.into() }];
    if reading.is_empty() || expression == reading || hiragana(expression) == hiragana(reading) {
        return whole("");
    }
    let mut parts: Vec<(bool, String)> = Vec::new();
    for c in expression.chars() {
        let kana = is_kana(c);
        match parts.last_mut() {
            Some((k, s)) if *k == kana => s.push(c),
            _ => parts.push((kana, c.to_string())),
        }
    }
    let original: Vec<char> = reading.chars().collect();
    let plain: Vec<char> = original.iter().map(|&c| kata_to_hira(c)).collect();

    fn solve(parts: &[(bool, String)], plain: &[char], at: usize, lengths: &mut Vec<usize>, found: &mut Vec<Vec<usize>>) {
        if found.len() > 1 {
            return;
        }
        let Some((kana, text)) = parts.first() else {
            if at == plain.len() {
                found.push(lengths.clone());
            }
            return;
        };
        let size = text.chars().count();
        if *kana {
            let same = plain.len() >= at + size && text.chars().map(kata_to_hira).eq(plain[at..at + size].iter().copied());
            if same {
                lengths.push(size);
                solve(&parts[1..], plain, at + size, lengths, found);
                lengths.pop();
            }
        } else {
            // Every kanji is read as at least one kana.
            for length in size..=plain.len().saturating_sub(at) {
                lengths.push(length);
                solve(&parts[1..], plain, at + length, lengths, found);
                lengths.pop();
            }
        }
    }
    let mut found = Vec::new();
    solve(&parts, &plain, 0, &mut Vec::new(), &mut found);
    let [lengths] = found.as_slice() else { return whole(reading) };
    let mut at = 0;
    parts
        .into_iter()
        .zip(lengths)
        .map(|((kana, text), &length)| {
            let part: String = original[at..at + length].iter().collect();
            at += length;
            Ruby { text, reading: if kana { String::new() } else { part } }
        })
        .collect()
}

fn kata_to_hira(c: char) -> char {
    match c {
        '\u{30A1}'..='\u{30F6}' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
        _ => c,
    }
}

/// Splits kana into mora: きょう gives きょ, う.
pub fn mora(reading: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in reading.chars() {
        let small = matches!(c, 'ゃ' | 'ゅ' | 'ょ' | 'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'ゎ' | 'ャ' | 'ュ' | 'ョ' | 'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ' | 'ヮ');
        match out.last_mut() {
            Some(last) if small => last.push(c),
            _ => out.push(c.into()),
        }
    }
    out
}

/// Reads text typed in letters as Japanese: "taberu" is たべる. Anything else stays as it is.
pub fn from_romaji(text: &str) -> String {
    const TABLE: &str = "kya きゃ kyu きゅ kyo きょ gya ぎゃ gyu ぎゅ gyo ぎょ sha しゃ shi し shu しゅ she しぇ sho しょ sya しゃ syu しゅ syo しょ \
        ja じゃ ji じ ju じゅ je じぇ jo じょ jya じゃ jyu じゅ jyo じょ zya じゃ zyu じゅ zyo じょ cha ちゃ chi ち chu ちゅ che ちぇ cho ちょ tya ちゃ tyu ちゅ tyo ちょ \
        tsu つ dya ぢゃ dyu ぢゅ dyo ぢょ nya にゃ nyu にゅ nyo にょ hya ひゃ hyu ひゅ hyo ひょ bya びゃ byu びゅ byo びょ pya ぴゃ pyu ぴゅ pyo ぴょ \
        mya みゃ myu みゅ myo みょ rya りゃ ryu りゅ ryo りょ fa ふぁ fi ふぃ fe ふぇ fo ふぉ thi てぃ dhi でぃ va ゔぁ vi ゔぃ vu ゔ ve ゔぇ vo ゔぉ wi うぃ we うぇ \
        ka か ki き ku く ke け ko こ ga が gi ぎ gu ぐ ge げ go ご sa さ si し su す se せ so そ za ざ zi じ zu ず ze ぜ zo ぞ ta た ti ち tu つ te て to と \
        da だ di ぢ du づ de で do ど na な ni に nu ぬ ne ね no の ha は hi ひ hu ふ fu ふ he へ ho ほ ba ば bi び bu ぶ be べ bo ぼ pa ぱ pi ぴ pu ぷ pe ぺ po ぽ \
        ma ま mi み mu む me め mo も ya や yu ゆ yo よ ra ら ri り ru る re れ ro ろ wa わ wo を a あ i い u う e え o お - ー n' ん nn ん";
    if !text.chars().any(|c| c.is_ascii_alphabetic()) || !text.chars().all(|c| c.is_ascii_alphabetic() || matches!(c, '-' | '\'' | ' ')) {
        return text.into();
    }
    let table: Vec<&str> = TABLE.split_whitespace().collect();
    let lower = text.to_ascii_lowercase().replace(' ', "");
    let mut rest = lower.as_str();
    let mut out = String::new();
    while let Some(first) = rest.chars().next() {
        if let Some(pair) = table.chunks(2).find(|p| rest.starts_with(p[0])) {
            // "nna" is んな, not んあ.
            let vowel_after = rest.as_bytes().get(2).is_some_and(|b| b"aiueoy".contains(b));
            if pair[0] == "nn" && vowel_after {
                out.push('ん');
                rest = &rest[1..];
                continue;
            }
            out.push_str(pair[1]);
            rest = &rest[pair[0].len()..];
        } else if first == 'n' {
            out.push('ん');
            rest = &rest[1..];
        } else if rest.len() > 1 && rest.as_bytes()[1] == first as u8 {
            out.push('っ');
            rest = &rest[1..];
        } else {
            // Not romaji after all.
            return text.into();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ruby(expression: &str, reading: &str) -> String {
        furigana(expression, reading)
            .iter()
            .map(|r| if r.reading.is_empty() { r.text.clone() } else { format!("{}[{}]", r.text, r.reading) })
            .collect()
    }

    #[test]
    fn readings_go_over_their_kanji() {
        assert_eq!(ruby("食べ物", "たべもの"), "食[た]べ物[もの]");
        assert_eq!(ruby("昨日", "きのう"), "昨日[きのう]");
        assert_eq!(ruby("ありがとう", "ありがとう"), "ありがとう");
        assert_eq!(ruby("お母さん", "おかあさん"), "お母[かあ]さん");
        assert_eq!(ruby("取り扱い", "とりあつかい"), "取[と]り扱[あつか]い");
        assert_eq!(ruby("カメラ屋", "カメラや"), "カメラ屋[や]");
        // Two ways to split it: the whole reading goes over the whole word.
        assert_eq!(ruby("可愛い", "かわいい"), "可愛[かわい]い");
        assert_eq!(ruby("土産", "みやげ"), "土産[みやげ]");
    }

    #[test]
    fn spellings() {
        assert!(variants("ｶﾞﾗｽ").contains(&"ガラス".into()));
        assert!(variants("すっっごーーい").contains(&"すごい".into()));
        assert!(variants("ラーメン").contains(&"らあめん".into()));
        assert!(variants("たべる").contains(&"タベル".into()));
        assert_eq!(variants("猫")[0], "猫");
    }

    #[test]
    fn romaji() {
        for (from, to) in [
            ("taberu", "たべる"),
            ("kippu", "きっぷ"),
            ("shin'you", "しんよう"),
            ("konna", "こんな"),
            ("onna", "おんな"),
            ("hon", "ほん"),
            ("ra-men", "らーめん"),
            ("tomodachi", "ともだち"),
            ("cat", "cat"),
            ("猫", "猫"),
        ] {
            assert_eq!(from_romaji(from), to);
        }
    }

    #[test]
    fn morae() {
        assert_eq!(mora("きょうと"), ["きょ", "う", "と"]);
        assert_eq!(mora("チェック"), ["チェ", "ッ", "ク"]);
    }
}
