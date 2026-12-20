// Ported to Rust from icu_transliterator_to_latin.cc and japanese_transliterator.cc.
// Copyright 2026 Google LLC, Apache-2.0.

//! Context rules from ICU Greek-Latin, Katakana-Latin and Han-Latin (see NOTICE).

use crate::text::{hira, script};
use unicode_normalization::UnicodeNormalization;

// The immutable table is generated offline, with the same supported Latin
// letters as the released vocabulary. No ICU library is needed at runtime.
fn latin_letter(c: char) -> &'static str {
    let d = include_bytes!("data/latin.bin");
    let u32_at = |i: usize| u32::from_le_bytes(d[i..i + 4].try_into().unwrap()) as usize;
    let u16_at = |i: usize| u16::from_le_bytes(d[i..i + 2].try_into().unwrap()) as usize;
    let index = 8 + u32_at(0);
    let pool = index + u32_at(4);
    let page = u16_at(8 + 2 * (c as usize >> 8));
    let id = u16_at(8 + 0x2200 + 512 * page + 2 * (c as usize & 255));
    let s = &d[pool + u32_at(index + 4 * id)..];
    std::str::from_utf8(&s[..s.iter().position(|&x| x == 0).unwrap()]).unwrap()
}

// In a Greek diphthong the breathing is written on the second vowel,
// but the rough breathing supplies an h before the entire vowel group.
fn breathings(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    let mut start = 0;
    for c in word.nfd() {
        match c {
            'α' | 'ε' | 'η' | 'ι' | 'ο' | 'υ' | 'ω' | 'Α' | 'Ε' | 'Η' | 'Ι' | 'Ο' | 'Υ' | 'Ω' =>
            {
                out.push(c);
                continue;
            }
            '\u{304}' | '\u{308}' if out.len() > start => {
                out.push(c);
                continue;
            }
            '\u{313}' if out.len() > start => {}
            '\u{314}' if out.len() > start => out.insert(start, 'h'),
            _ => out.push(c),
        }
        start = out.len();
    }
    out.nfc().collect()
}

// Greek-Latin sees NFD input. Eta and omega emit a trailing macron, so
// they do not license the vowel rule for upsilon even after ASCII folding.
fn greek(c: char, prev: char, next: char) -> Option<&'static str> {
    let velar = "ΓΚΞΧγκξχϰ".contains(next);
    Some(match c {
        'γ' | 'Γ' if velar => "n",
        'ν' | 'Ν' if velar => "n'",
        'π' | 'Π' | 'ϖ' if "ΣςσϷϸϺϻ".contains(next) => "p'",
        'υ' | 'Υ' | 'ύ' | 'Ύ' | 'ϋ' | 'Ϋ' | 'ΰ' | 'ὺ' | 'ῦ' | 'ῢ' | 'ῠ' | 'ῡ' | 'Ῠ' | 'Ῡ' | 'Ὺ'
            if "αεοιυΑΕΟΙΥ".contains(prev) =>
        {
            if c == 'ϋ' {
                "ü"
            } else {
                "u"
            }
        }
        'α' if next == '\u{308}' => "ä",
        'ε' if next == '\u{308}' => "ë",
        'ο' if next == '\u{308}' => "ö",
        _ => return None,
    })
}

// A kana run inside a mixed-script word also goes through the Latin transform.
fn contracted(c: char, next: char) -> Option<&'static str> {
    let row = match hira(c) {
        'き' => ["kya", "kyi", "kyu", "kye", "kyo"],
        'ぎ' => ["gya", "gyi", "gyu", "gye", "gyo"],
        'し' => ["sha", "shii", "shu", "she", "sho"],
        'じ' => ["ja", "jii", "ju", "je", "jo"],
        'ち' => ["cha", "chii", "chu", "che", "cho"],
        'ぢ' => ["dja", "djii", "dju", "dje", "djo"],
        'に' => ["nya", "nyi", "nyu", "nye", "nyo"],
        'ひ' => ["hya", "hyi", "hyu", "hye", "hyo"],
        'び' => ["bya", "byi", "byu", "bye", "byo"],
        'ぴ' => ["pya", "pyi", "pyu", "pye", "pyo"],
        'み' => ["mya", "myi", "myu", "mye", "myo"],
        'り' => ["rya", "ryi", "ryu", "rye", "ryo"],
        'て' | 'で' | 'へ' | 'ふ' => {
            return match (hira(c), hira(next)) {
                ('て', 'ぃ') => Some("ti"),
                ('て', 'ぅ') => Some("tu"),
                ('で', 'ぃ') => Some("di"),
                ('で', 'ぅ') => Some("du"),
                ('へ', 'ぅ') => Some("hu"),
                ('ふ', 'ぁ') => Some("fa"),
                ('ふ', 'ぃ') => Some("fi"),
                ('ふ', 'ぇ') => Some("fe"),
                ('ふ', 'ぉ') => Some("fo"),
                _ => None,
            };
        }
        _ => return None,
    };
    let i = "ゃぃゅぇょ".chars().position(|x| x == hira(next))?;
    Some(row[i])
}

fn strong(c: char) -> bool {
    !matches!(script(c), 0 | 1)
}

pub fn convert(word: &str) -> String {
    let expanded;
    let word = if word.contains(|c| matches!(c, '\u{313}' | '\u{314}' | '\u{1f00}'..='\u{1fff}')) {
        expanded = breathings(word);
        expanded.as_str()
    } else {
        word
    };
    let mut out = String::new();
    let mut chars = word.chars();
    let mut prev = '\0';
    let mut script_left = 0;
    while let Some(c) = chars.next() {
        let next = chars.clone().next().unwrap_or_default();
        let sc = script(c);
        // Han-Spacedhan runs before filtering. A joiner prevents a space.
        if sc == 17 && script(prev) == 17 {
            out.push(' ')
        }
        match c {
            'a'..='z' | 'A'..='Z' | '\'' | ' ' => out.push(c.to_ascii_lowercase()),
            '「' | '」'
                if script_left == 17
                    || chars
                        .clone()
                        .find(|&x| strong(x))
                        .is_some_and(|x| script(x) == 17) =>
            {
                out.push('\'')
            }
            '藏' if next == '文' => out.push_str("zang"),
            '重' if next == '庆' => out.push_str("chong"),
            '沈' if next == '阳' => out.push_str("shen"),
            '秘' if next == '鲁' => out.push_str("bi"),
            'ん' | 'ン' if "あいうえおなにぬねのやゆよん".contains(hira(next)) => {
                out.push_str("n'")
            }
            _ if let Some(s) = greek(c, prev, next) => out.push_str(s),
            _ if let Some(s) = contracted(c, next) => {
                out.push_str(s);
                chars.next();
            }
            _ if !c.is_ascii() => out.push_str(latin_letter(c)),
            _ => {}
        }
        prev = c;
        if strong(c) {
            script_left = sc;
        }
    }
    out
}
