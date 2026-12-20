// Ported to Rust from japanese_transliterator.cc, japanese_lattice_populator.h and japanese_ascii_verbalization.cc.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{
    lattice::{Lattice, Reading},
    model::Converter,
    numbers::part,
    romaji,
    text::{letter, moras},
};

pub const LETTERS: [&str; 26] = [
    "えー",
    "びー",
    "しー",
    "でぃー",
    "いー",
    "えふ",
    "じー",
    "えいち",
    "あい",
    "じぇー",
    "けー",
    "える",
    "えむ",
    "えぬ",
    "おー",
    "ぴー",
    "きゅー",
    "あーる",
    "えす",
    "てぃー",
    "ゆー",
    "ぶい",
    "だぶりゅー",
    "えっくす",
    "わい",
    "ぜっと",
];
fn predicted(pron: String) -> Reading {
    let weak: Vec<_> = moras(&pron)
        .map(|m| matches!(m, "ん" | "っ" | "ー"))
        .collect();
    let n = weak.len();
    let a = if n <= 3 {
        1
    } else if n > 4
        && pron.ends_with("んぐ")
        && pron
            .chars()
            .rev()
            .nth(2)
            .is_some_and(|c| "いきしちにひみりゐぎじぢびぴぃ".contains(c))
    {
        0
    } else {
        let mut i = n - 3 - usize::from(!pron.ends_with("ーん") && weak[n - 1]);
        while i > 0 && weak[i] {
            i -= 1
        }
        (i + 1).min(255) as u8
    };
    part(&pron, "", a)
}
fn transliterate(m: Option<&Converter>, s: &str) -> Option<Vec<Reading>> {
    let convert = |s: &str| romaji::convert(s).or_else(|| m?.convert(s));
    let mut parts = vec![];
    for word in s.split_ascii_whitespace() {
        if let Some(p) = convert(word) {
            parts.push(predicted(p));
            continue;
        }
        let latin = crate::latin::convert(word);
        if latin.is_empty() || latin == word {
            return None;
        }
        for w in latin.split_ascii_whitespace() {
            parts.push(predicted(convert(w)?))
        }
    }
    (!parts.is_empty()).then_some(parts)
}
pub fn populate(l: &mut Lattice, i: usize, start: usize, end: usize) -> bool {
    if !l.t.cats[i..end].iter().copied().any(letter) {
        return false;
    }
    let s = l.t.slice(start, end);
    let mut word = false;
    if let Some(parts) = transliterate(l.model.foreign.as_ref(), s) {
        let j = l.add(i, end, parts, None);
        l.nodes[j].foreign = Some("ASWD");
        word = true;
    }
    if !s.bytes().all(|b| b.is_ascii_alphabetic()) {
        return word;
    }
    let vowels = s
        .bytes()
        .filter(|b| b"AEIOUY".contains(&b.to_ascii_uppercase()))
        .count();
    if s.len() > 4
        && vowels != 0
        && vowels != s.len()
        && s.bytes().filter(u8::is_ascii_lowercase).count() > 1
        && l.pos[start].url.is_empty()
    {
        return word;
    }
    let parts = s
        .bytes()
        .enumerate()
        .map(|(i, b)| {
            part(
                LETTERS[(b.to_ascii_uppercase() - 65) as usize],
                &s[i..i + 1],
                1,
            )
        })
        .collect();
    let j = l.add(i, end, parts, None);
    l.nodes[j].foreign = Some("LSEQ");
    true
}
