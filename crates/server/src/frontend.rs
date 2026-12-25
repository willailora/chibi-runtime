//! What chibi_tts.speak and chibi_tts.text do between the text and the model, as js/frontend.js ports them: sentences,
//! the final mark, the shorter pieces, the rule devoice-v2 and the ids. Keep it alike with those two.
use std::collections::{HashMap, HashSet};

pub const BOS: &str = "<bos>";
pub const EOS: &str = "<eos>";
const PAD: &str = "<pad>";
const SP: &str = "<sp>";
const UNK: &str = "<unk>";
const PUNCTUATION: [&str; 3] = ["_", "?", "!"];
const HIGH: u8 = 2;
const FALL: u8 = 3;
const VOICELESS_ONSETS: [&str; 15] = ["k", "s", "t", "h", "p", "f", "sh", "ch", "ts", "ky", "hy", "py", "fy", "ty", "kw"];
const FRICATIVES: [&str; 6] = ["s", "sh", "h", "f", "hy", "fy"];

fn mora_end(s: &str) -> bool {
    matches!(s, "a" | "i" | "u" | "e" | "o" | "A" | "I" | "U" | "E" | "O" | "N" | "cl")
}

fn boundary(s: &str) -> bool {
    s == SP || s == EOS || PUNCTUATION.contains(&s)
}

fn is_final(s: &str) -> bool {
    s == EOS || PUNCTUATION.contains(&s)
}

/// A model's symbols: layer 1 -> the ids and pitch values it reads.
pub struct Inventory {
    id: HashMap<String, usize>,
    phones: HashSet<String>,
    pitch_values: usize,
}

struct Mora {
    onset: Vec<String>,
    end: usize,
    pitch: u8,
    after: String,
}

impl Inventory {
    pub fn new(symbols: &[String], pitch_values: usize) -> Self {
        let specials = [PAD, BOS, EOS, SP, UNK, "_", "?", "!"];
        Inventory {
            id: symbols.iter().enumerate().map(|(i, s)| (s.clone(), i)).collect(),
            phones: symbols.iter().filter(|s| !specials.contains(&s.as_str())).cloned().collect(),
            pitch_values,
        }
    }

    /// read.fromLayer1: the ids and pitch values, or None when there is nothing to pronounce.
    pub fn from_layer1(&self, layer: &[String], pitch: &[u8]) -> Option<(Vec<usize>, Vec<usize>)> {
        let named: Vec<String> = layer.iter().map(|s| if self.id.contains_key(s) { s.clone() } else { UNK.to_string() }).collect();
        if !named.iter().any(|s| self.phones.contains(s) || s == UNK) {
            return None;
        }
        let stress: Vec<usize> = pitch.iter().map(|&p| if self.pitch_values == 4 || p != FALL { p as usize } else { HIGH as usize }).collect();
        let devoiced = self.devoice(&named, pitch);
        let unk = self.id[UNK];
        Some((devoiced.iter().map(|s| *self.id.get(s).unwrap_or(&unk)).collect(), stress))
    }

    /// Rule devoice-v2 (chibi_tts.text.devoice).
    fn devoice(&self, symbols: &[String], stress: &[u8]) -> Vec<String> {
        let mut morae: Vec<Mora> = Vec::new();
        let mut onset = Vec::new();
        for (i, s) in symbols.iter().enumerate() {
            if boundary(s) {
                if let Some(last) = morae.last_mut()
                    && (last.after.is_empty() || last.after == SP)
                {
                    last.after = s.clone();
                }
                continue;
            }
            if mora_end(s) {
                morae.push(Mora { onset: std::mem::take(&mut onset), end: i, pitch: stress[i], after: String::new() });
            } else if self.phones.contains(s) {
                onset.push(s.clone());
            }
        }
        let mut out = symbols.to_vec();
        let mut done = vec![false; morae.len()];
        let voiceless = |s: Option<&String>| s.is_some_and(|s| VOICELESS_ONSETS.contains(&s.as_str()));
        let candidate = |out: &[String], m: &Mora| (out[m.end] == "i" || out[m.end] == "u") && voiceless(m.onset.last());
        let can_go = |out: &[String], k: usize| {
            let m = &morae[k];
            if is_final(&m.after) || k + 1 == morae.len() {
                return m.onset.last().is_some_and(|s| s == "s") && out[m.end] == "u";
            }
            let next = &morae[k + 1];
            m.pitch != FALL && symbols[next.end] != "cl" && voiceless(next.onset.first())
        };
        let mut k = 0;
        while k < morae.len() {
            if !candidate(&out, &morae[k]) || (k > 0 && done[k - 1]) || !can_go(&out, k) {
                k += 1;
                continue;
            }
            if k + 1 < morae.len() {
                let next = &morae[k + 1];
                if !is_final(&morae[k].after) && next.onset.first().is_some_and(|s| FRICATIVES.contains(&s.as_str()))
                    && candidate(&out, next) && can_go(&out, k + 1)
                {
                    done[k + 1] = true;
                    k += 2;
                    continue;
                }
            }
            done[k] = true;
            k += 1;
        }
        for (m, d) in morae.iter().zip(&done) {
            if *d {
                out[m.end] = out[m.end].to_uppercase();
            }
        }
        out
    }
}

const ENDS: &str = "。．！？!?…";
const OPENING: &str = "「『（(【〈《“‘";
const CLOSING: &str = "」』）)】〉》\"'”’";

fn space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

fn has_text(s: &str) -> bool {
    s.chars().any(|c| c.is_alphanumeric() || crate::words::is_held(c))
}

/// chibi_tts.text.sentences.
pub fn sentences(text: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    for line in text.split(['\r', '\n']).filter(|l| !l.is_empty()) {
        let mut collapsed = String::new();
        let mut in_space = false;
        for c in line.chars() {
            if space(c) {
                if !in_space {
                    collapsed.push(' ');
                }
                in_space = true;
            } else {
                collapsed.push(c);
                in_space = false;
            }
        }
        let chars: Vec<char> = collapsed.trim_matches(' ').chars().collect();
        let (mut current, mut depth, mut ended) = (String::new(), 0usize, false);
        for (i, &c) in chars.iter().enumerate() {
            if ended && (CLOSING.contains(c) || ENDS.contains(c)) {
                parts.last_mut().unwrap().push(c);
                continue;
            }
            ended = false;
            current.push(c);
            if OPENING.contains(c) {
                depth += 1;
            } else if CLOSING.contains(c) && depth > 0 {
                depth -= 1;
            } else if ENDS.contains(c) && depth == 0 && !decimal_point(&chars, i) {
                parts.push(std::mem::take(&mut current));
                ended = true;
            }
        }
        if !current.trim_matches(' ').is_empty() {
            parts.push(current);
        }
    }
    let mut merged: Vec<String> = Vec::new();
    for part in parts {
        match merged.last_mut() {
            Some(last) if !has_text(&part) => last.push_str(&part),
            _ => merged.push(part),
        }
    }
    merged.into_iter().filter(|p| has_text(p)).map(|p| p.trim_matches(' ').to_string()).collect()
}

fn decimal_point(chars: &[char], i: usize) -> bool {
    chars[i] == '．' && i > 0 && i + 1 < chars.len() && chars[i - 1].is_numeric() && chars[i + 1].is_numeric()
}

/// chibi_tts.text.finished: 。 added where the text ends without a final mark.
pub fn finished(text: &str) -> String {
    let body = text.trim_end_matches(space);
    if body.is_empty() {
        return text.to_string();
    }
    let last = body.trim_end_matches(|c| CLOSING.contains(c)).chars().last();
    if last.is_some_and(|c| ENDS.contains(c) || "、，,".contains(c)) { text.to_string() } else { format!("{body}。") }
}

/// chibi_tts.text.shorter: cut after 、 and the like, else in two halves; empty for a single character.
pub fn shorter(text: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut current = String::new();
    for c in text.chars() {
        current.push(c);
        if "、，,；;：:".contains(c) {
            pieces.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        pieces.push(current);
    }
    if pieces.len() > 1 {
        return pieces;
    }
    let chars: Vec<char> = text.chars().collect();
    if chars.len() < 2 {
        return Vec::new();
    }
    let half = chars.len().div_ceil(2);
    vec![chars[..half].iter().collect(), chars[half..].iter().collect()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_cut_as_chibi_tts_cuts_it() {
        for (text, want) in [
            ("今日は晴れ。明日は雨！", vec!["今日は晴れ。", "明日は雨！"]),
            ("「行こう！」と言った。", vec!["「行こう！」と言った。"]),
            ("本当？！ええ。", vec!["本当？！", "ええ。"]),
            ("１．５倍です。", vec!["１．５倍です。"]),
            ("一行目\n二行目", vec!["一行目", "二行目"]),
            ("……。", vec![]),
        ] {
            assert_eq!(sentences(text), want, "{text}");
        }
        for (text, want) in [("終わり", "終わり。"), ("終わり。", "終わり。"), ("「終わり」", "「終わり」。"), ("ね、", "ね、")] {
            assert_eq!(finished(text), want, "{text}");
        }
        for (text, want) in [("あ、い、う", vec!["あ、", "い、", "う"]), ("あいう", vec!["あい", "う"]), ("あ", vec![])] {
            assert_eq!(shorter(text), want, "{text}");
        }
    }
}
