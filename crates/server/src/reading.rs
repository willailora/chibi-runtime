//! Mecari's analysis of a sentence as the reading chibi-yomi's layer1 takes, such as キョ'ーワ/イ'ー/テ'ンキデスネ:
//! upstream js/mecari.mjs's reading(), in Rust.
use mecari::Token;

const SMALL: &str = "ぁぃぅぇぉゃゅょゎァィゥェォャュョヮ";

/// Marks of Markdown and code that Mecari reads aloud (アスタリスク, バッククォート, アンダーバー, and 中括弧 around kana
/// or kanji) and chibi-yomi passes over, as spaces: an AI's answer is full of them. A # before a digit stays, as the
/// reading table reads #123.
pub fn quiet_marks(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    chars
        .iter()
        .enumerate()
        .map(|(i, &c)| match c {
            '*' | '`' | '_' | '|' | '^' | '{' | '}' | '＊' | '｀' | '＿' | '｜' | '｛' | '｝' => ' ',
            '#' | '＃' if !chars.get(i + 1).is_some_and(|n| n.is_ascii_digit()) => ' ',
            _ => c,
        })
        .collect()
}

/// The moras of a pronunciation: a small kana goes with the kana before it, as Mecari splits them for ruby.
fn moras(pron: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in pron.chars() {
        if let Some(last) = out.last_mut().filter(|_| SMALL.contains(c)) {
            last.push(c);
        } else {
            out.push(c.to_string());
        }
    }
    out
}

/// Whether layer1 reads a ー after `kana`: as the last vowel before it, or as ん once more after ん.
fn lengthens(kana: &str) -> bool {
    kana.chars().any(|c| !"んンっッー'".contains(c)) || kana.trim_end_matches(['ー', '\'']).ends_with(['ん', 'ン'])
}

/// The reading of what Mecari gave for a sentence, in katakana: ' after the mora where the pitch falls, / between accent
/// phrases and _ at a pause.
pub fn reading(tokens: &[Token]) -> String {
    struct Phrase {
        kana: String,
        fallen: bool,
        pause: bool,
    }
    let mut phrases: Vec<Phrase> = Vec::new();
    let mut open = false;
    for part in tokens.iter().flat_map(|t| &t.parts) {
        // Mecari's special pronunciations: sil-… is a pause, ∅ a mark that is not spoken, * one it has no reading for.
        if part.special {
            if part.pron.starts_with("sil") && let Some(last) = phrases.last_mut() {
                last.pause = true;
                open = false;
            }
            continue;
        }
        let (starts, given) = part.accent.map_or((false, 0), |(starts, falls)| (starts, falls as usize));
        // A ー with no vowel or ん before it in its phrase is left out, since layer1 would refuse the whole sentence
        // (Mecari gives a lone ー as a pause but ーー as it is written).
        let before = match phrases.last() {
            Some(p) if open && !starts => p.kana.clone(),
            _ => String::new(),
        };
        let mut kept: Vec<String> = Vec::new();
        let mut falls = given;
        for (j, mora) in moras(&part.pron).into_iter().enumerate() {
            if mora != "ー" || lengthens(&(before.clone() + &kept.concat())) {
                kept.push(mora);
            } else if j < given {
                falls = falls.saturating_sub(1);
            }
        }
        if kept.is_empty() {
            if starts {
                open = false;
            }
            continue;
        }
        if starts || !open {
            phrases.push(Phrase { kana: String::new(), fallen: false, pause: false });
            open = true;
        }
        let phrase = phrases.last_mut().expect("a phrase is open");
        // A phrase has one fall; Mecari gives each part of it its own, and after the first the pitch is already low.
        if falls > 0 && !phrase.fallen {
            let at = falls.min(kept.len());
            phrase.kana += &kept[..at].concat();
            phrase.kana.push('\'');
            phrase.kana += &kept[at..].concat();
            phrase.fallen = true;
        } else {
            phrase.kana += &kept.concat();
        }
    }
    let last = phrases.len().saturating_sub(1);
    let mut out = String::new();
    for (i, p) in phrases.iter().enumerate() {
        out.extend(p.kana.chars().map(katakana));
        if i < last {
            out.push(if p.pause { '_' } else { '/' });
        }
    }
    out
}

fn katakana(c: char) -> char {
    match c {
        '\u{3041}'..='\u{3096}' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mecari::Part;

    fn token(parts: &[(&str, Option<(bool, u8)>)]) -> Token {
        Token {
            surface: String::new(),
            start: 0,
            end: 0,
            norm_start: 0,
            norm_end: 0,
            semiotic: None,
            parts: parts
                .iter()
                .map(|&(pron, accent)| Part {
                    pron: pron.to_string(),
                    special: matches!(pron, "*" | "∅") || pron.starts_with("sil"),
                    foreign: false,
                    accent,
                })
                .collect(),
        }
    }

    #[test]
    fn marks_that_are_not_read() {
        for (text, want) in [
            ("**設定**を開く", "  設定  を開く"),
            ("`chapter:start` と pet_rules.rs", " chapter:start  と pet rules.rs"),
            ("| A | B |", "  A   B  "),
            ("{曜日} と {x}", " 曜日  と  x "),
            ("# 見出し と Issue #123", "  見出し と Issue #123"),
            ("10~13時と50%", "10~13時と50%"),
        ] {
            assert_eq!(quiet_marks(text), want, "{text}");
        }
    }

    #[test]
    fn readings() {
        let cases: &[(&[(&str, Option<(bool, u8)>)], &str)] = &[
            // 作業が終わりました。: one fall a phrase, a pause at the end.
            (
                &[("さぎょー", Some((true, 1))), ("が", Some((false, 0))), ("おわり", Some((true, 0))), ("まし", Some((false, 1))),
                  ("た", Some((false, 0))), ("sil-m", None)],
                "サ'ギョーガ/オワリマ'シタ",
            ),
            // A second fall in a phrase is dropped; a pause between phrases is _.
            (
                &[("はい", Some((true, 1))), ("sil-s", None), ("ええ", Some((true, 1))), ("と", Some((false, 1)))],
                "ハ'イ_エ'エト",
            ),
            // ∅ is not spoken and keeps the phrase open.
            (&[("あ", Some((true, 0))), ("∅", None), ("い", Some((false, 0)))], "アイ"),
            // A ー with nothing to lengthen is left out, with the fall after it.
            (&[("ーー", Some((true, 2))), ("い", Some((false, 0)))], "イ"),
            // ー after ん stays.
            (&[("んー", Some((true, 0)))], "ンー"),
            // Small kana go with the kana before them when the fall is counted.
            (&[("きょーと", Some((true, 1)))], "キョ'ート"),
        ];
        for (parts, want) in cases {
            let tokens: Vec<Token> = parts.iter().map(|p| token(&[*p])).collect();
            assert_eq!(reading(&tokens), *want, "{parts:?}");
        }
    }
}
