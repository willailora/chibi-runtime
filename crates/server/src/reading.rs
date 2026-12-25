//! Mecari's analysis of a sentence as the reading chibi-yomi's layer1 takes, such as キョ'ーワ/イ'ー/テ'ンキデスネ:
//! upstream js/mecari.mjs's reading(), in Rust.
use chibi_yomi::words::Span;
use mecari::{Analyzer, Part, Token};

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

/// The word of a span as Mecari would give it: a phrase that starts with it, and the pitch falls where the span says.
fn word(span: &Span) -> Token {
    let kana: String = chibi_yomi::words::split_moras(&span.kana).into_iter().take(span.accent.unwrap_or(0)).collect();
    let part = Part { pron: span.kana.clone(), special: false, foreign: false, accent: Some((true, moras(&kana).len() as u8)) };
    Token { surface: span.kana.clone(), start: span.start, end: span.end, norm_start: 0, norm_end: 0, semiotic: None, parts: vec![part] }
}

/// `tokens` with the words of `spans` in place of what they have there; None where a token is only partly in a span.
fn placed(tokens: &[Token], spans: &[Span]) -> Option<Vec<Token>> {
    let mut out = Vec::with_capacity(tokens.len());
    let mut rest = tokens.iter().peekable();
    for span in spans {
        while let Some(token) = rest.next_if(|t| t.end <= span.start) {
            out.push(token.clone());
        }
        while let Some(token) = rest.next_if(|t| t.start < span.end) {
            if token.start < span.start || token.end > span.end {
                return None;
            }
        }
        out.push(word(span));
    }
    out.extend(rest.cloned());
    Some(out)
}

/// Mecari's tokens of `text` with the words of `spans` read as given. Where Mecari joins a word as written to what is beside
/// it, the text is analyzed with the words' kana instead, and where it joins those too, the text around them on its own.
pub fn tokens(analyzer: &Analyzer, text: &str, spans: &[Span]) -> Option<Vec<Token>> {
    let analyze = |text: &str| analyzer.analyze(text).ok().map(|a| a.tokens);
    if let Some(tokens) = placed(&analyze(text)?, spans) {
        return Some(tokens);
    }
    let chars: Vec<char> = text.chars().collect();
    let mut around = Vec::new();
    let (mut kana, mut kana_spans, mut done, mut count) = (String::new(), Vec::new(), 0, 0);
    for span in spans {
        let before: String = chars[done..span.start].iter().collect();
        let start = count + span.start - done;
        count = start + span.kana.chars().count();
        kana_spans.push(Span { start, end: count, ..span.clone() });
        kana = kana + &before + &span.kana;
        around.push(before);
        done = span.end;
    }
    let last: String = chars[done..].iter().collect();
    if let Some(tokens) = placed(&analyze(&(kana + &last))?, &kana_spans) {
        return Some(tokens);
    }
    let mut out = Vec::new();
    for (before, span) in around.iter().zip(spans) {
        out.extend(analyze(before).unwrap_or_default());
        out.push(word(span));
    }
    out.extend(analyze(&last).unwrap_or_default());
    Some(out)
}

/// Where layer 1's `symbols` have the laughs, of these kana in order, of a reading: each is a phrase of its own.
pub fn laughs(reading: &str, laughs: &[String], symbols: &[String]) -> Vec<std::ops::Range<usize>> {
    let phones: Vec<usize> = (0..symbols.len()).filter(|&i| !matches!(symbols[i].as_str(), "<bos>" | "<eos>" | "<sp>" | "_" | "?" | "!")).collect();
    let mut left = laughs.iter().peekable();
    let (mut out, mut at) = (Vec::new(), 0);
    for phrase in reading.split(['/', '_']) {
        let kana = phrase.replace('\'', "");
        let count = chibi_yomi::layer1::moras_of(&kana).map_or(0, |m| m.iter().map(Vec::len).sum());
        if left.next_if(|l| **l == kana).is_some() && count > 0 && at + count <= phones.len() {
            out.push(phones[at]..phones[at + count - 1] + 1);
        }
        at += count;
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
    fn given_words_take_the_place_of_their_tokens() {
        // 今日/深津/が/来: the token at each two characters or one, as Mecari gives them.
        let sentence = |cuts: &[(usize, usize, &str, bool, u8)]| -> Vec<Token> {
            cuts.iter().map(|&(start, end, pron, starts, falls)| Token { start, end, ..token(&[(pron, Some((starts, falls)))]) }).collect()
        };
        let span = |start, end, kana: &str, accent| Span { start, end, kana: kana.into(), accent: Some(accent) };
        let whole = sentence(&[(0, 2, "きょー", true, 1), (2, 4, "ふかづ", false, 0), (4, 5, "が", false, 1), (5, 6, "き", true, 0)]);
        for (tokens, span, want) in [
            // The word starts a phrase, and one after it with a fall of its own keeps the word's.
            (&whole, span(2, 4, "フカツ", 2), Some("キョ'ー/フカ'ツガ/キ")),
            (&whole, span(2, 4, "フカツ", 3), Some("キョ'ー/フカツ'ガ/キ")),
            // A word that does not fall leaves the fall to what follows.
            (&whole, span(2, 4, "フカツ", 0), Some("キョ'ー/フカツガ'/キ")),
            // Two tokens in one word, and a word that ends or starts inside a token.
            (&whole, span(2, 5, "フカツガ", 1), Some("キョ'ー/フ'カツガ/キ")),
            (&whole, span(1, 4, "フカツ", 1), None),
            (&whole, span(2, 3, "フカ", 1), None),
        ] {
            assert_eq!(placed(tokens, &[span.clone()]).map(|t| reading(&t)).as_deref(), want, "{span:?}");
        }
    }

    #[test]
    fn a_laugh_is_a_phrase_of_the_symbols() {
        let reading = "ウレシ'ーナ/エ'ヘヘ_ハハ'ワ_ア'ッハッハ";
        let layer = chibi_yomi::layer1::layer1("。", reading, &[]).unwrap();
        let found = laughs(reading, &["エヘヘ".into(), "アッハッハ".into()], &layer.symbols);
        let found: Vec<String> = found.into_iter().map(|r| layer.symbols[r].join(" ")).collect();
        assert_eq!(found, ["e h e h e", "a cl h a cl h a"]);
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
