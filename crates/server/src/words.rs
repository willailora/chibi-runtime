//! The reading table of DisplayDeck's chibi-tts server (tools/tts/chibi_tts_server.py), read the same way: files of
//! "surface<TAB>reading" lines, a later file winning; Latin words go into chibi-yomi's dictionary, the rest replace the
//! text before it is read. A few fixed readings of what AI answers often hold come first. A file that changes is read
//! again before the next text.
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chibi_yomi::words::Words;
use fancy_regex::{Captures, Regex};

const KANJI: &str = "\u{3400}-\u{4dbf}\u{4e00}-\u{9fff}\u{3005}";
const HEX: &str = r"(?<![0-9A-Za-z])(?=[0-9a-f]*[0-9])(?=[0-9a-f]*[a-f])[0-9a-f]{7,40}(?![0-9A-Za-z])";

enum Replacement {
    Text(String),
    Date,
}

/// The fixed readings before the table: a commit id (241d113) is not read, 2026-12-19 is 2026年12月19日, #123 is 123番,
/// the v of v5 is ブイ, and the space between a digit and Japanese goes (「6 分」 is read ろっくぷん with it).
fn tidy_rules() -> Vec<(Regex, Replacement)> {
    let japanese = format!("\u{3040}-\u{30ff}{KANJI}");
    let rule = |pattern: String, replacement: Replacement| (Regex::new(&pattern).expect("a fixed reading"), replacement);
    vec![
        rule(format!(r"[（(]\s*{HEX}\s*[)）]"), Replacement::Text(String::new())),
        rule(HEX.to_string(), Replacement::Text(String::new())),
        rule(r"(?<!\d)(\d{4})-(\d{1,2})-(\d{1,2})(?!\d)".to_string(), Replacement::Date),
        rule(r"(?<![0-9A-Za-z&])#(\d+)".to_string(), Replacement::Text("${1}番".to_string())),
        rule(r"(?<![0-9A-Za-z])[vV](?=\d)".to_string(), Replacement::Text("ブイ".to_string())),
        rule(format!(r"(?<=\d)[ \u{{3000}}]+(?=[{japanese}])"), Replacement::Text(String::new())),
        rule(format!(r"(?<=[{japanese}])[ \u{{3000}}]+(?=\d)"), Replacement::Text(String::new())),
    ]
}

fn katakana(text: &str) -> String {
    text.chars().map(|c| if ('ぁ'..='ゖ').contains(&c) { char::from_u32(c as u32 + 0x60).unwrap() } else { c }).collect()
}

fn word(surface: &str) -> bool {
    // [A-Za-z]+ joined by single spaces, hyphens or apostrophes
    !surface.is_empty() && surface.split([' ', '-', '\'']).all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphabetic()))
}

/// Whether chibi-yomi's dictionary replaces `surface` by its kana, in any case: four or more ASCII letters, or a phrase of
/// words joined by single spaces.
fn english(surface: &str) -> bool {
    word(surface) && !surface.contains(['-', '\'']) && (surface.contains(' ') || surface.len() >= 4)
}

fn is_kanji(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0x3005)
}

/// The replacement's pattern: an ASCII letter or digit at an end of `surface` is not matched next to another; a surface
/// ending in kanji is not matched before kanji, and one of kanji only not after kanji either. ASCII surfaces ignore case.
fn bounded(surface: &str) -> Regex {
    let all_kanji = surface.chars().all(is_kanji);
    let edge = |c: char, look: &str, check_kanji: bool| {
        if c.is_ascii_alphanumeric() {
            format!("(?{look}[0-9A-Za-z])")
        } else if check_kanji && is_kanji(c) {
            format!("(?{look}[{KANJI}])")
        } else {
            String::new()
        }
    };
    let first = surface.chars().next().unwrap();
    let last = surface.chars().last().unwrap();
    let flags = if surface.is_ascii() { "(?i)" } else { "" };
    let pattern = format!("{flags}{}{}{}", edge(first, "<!", all_kanji), fancy_regex::escape(surface), edge(last, "!", true));
    Regex::new(&pattern).expect("an escaped surface")
}

/// [(surface, reading)] of one file: blank lines and lines starting with # are skipped, as are lines without a tab.
fn read_words(path: &Path) -> std::io::Result<Vec<(String, String)>> {
    let text = std::fs::read_to_string(path)?;
    let mut entries = Vec::new();
    for (number, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let Some((surface, reading)) = line.split_once('\t') else {
            eprintln!("{} line {}: not \"surface<TAB>reading\", skipped", path.display(), number + 1);
            continue;
        };
        let (surface, reading) = (surface.trim(), reading.trim_end());
        if surface.is_empty() || reading.trim().is_empty() {
            eprintln!("{} line {}: not \"surface<TAB>reading\", skipped", path.display(), number + 1);
            continue;
        }
        entries.push((surface.to_string(), reading.to_string()));
    }
    Ok(entries)
}

type Stamp = Vec<Option<(SystemTime, u64)>>;

pub struct Table {
    paths: Vec<PathBuf>,
    base: String,
    stamp: Option<Stamp>,
    pub words: Words,
    replacements: Vec<(Regex, String)>,
    tidy: Vec<(Regex, Replacement)>,
}

impl Table {
    /// `base` is chibi-yomi's own dictionary file; `paths` the reading tables, a later one winning.
    pub fn new(base: String, paths: Vec<PathBuf>) -> Result<Self, String> {
        let mut table = Table { paths, base, stamp: None, words: Words::default(), replacements: Vec::new(), tidy: tidy_rules() };
        table.refresh()?;
        Ok(table)
    }

    fn stamp(&self) -> Stamp {
        self.paths.iter().map(|p| std::fs::metadata(p).ok().map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))).collect()
    }

    /// Reads the tables again when one of them changed. Keeps the table it has when they cannot be read.
    pub fn refresh(&mut self) -> Result<(), String> {
        let stamp = self.stamp();
        if self.stamp.as_ref() == Some(&stamp) {
            return Ok(());
        }
        let mut merged: Vec<(String, (String, String))> = Vec::new();
        let mut used = Vec::new();
        for (path, present) in self.paths.iter().zip(&stamp) {
            if present.is_none() {
                continue;
            }
            let entries = match read_words(path) {
                Ok(entries) => entries,
                Err(e) if self.stamp.is_some() => {
                    eprintln!("could not read {}: {e}; the table stays as it was", path.display());
                    self.stamp = Some(stamp);
                    return Ok(());
                }
                Err(e) => return Err(format!("could not read {}: {e}", path.display())),
            };
            used.push(path.display().to_string());
            for (surface, reading) in entries {
                let key = if surface.is_ascii() { surface.to_lowercase() } else { surface.clone() };
                match merged.iter_mut().find(|(k, _)| *k == key) {
                    Some(slot) => slot.1 = (surface, reading),
                    None => merged.push((key, (surface, reading))),
                }
            }
        }
        let mut words = Words::parse(&self.base).map_err(|e| format!("chibi-yomi's dictionary: {e}"))?;
        let mut replacements = Vec::new();
        for (_, (surface, reading)) in &merged {
            // Latin words go into chibi-yomi's dictionary; a surface with a dot, a digit or a mark (Node.js, .py, C#) is
            // replaced instead, longest first, since replacements come before the dictionary.
            if english(surface) && words.add(surface, &katakana(reading.trim())).is_ok() {
                continue;
            }
            replacements.push((surface.chars().count(), bounded(surface), reading.clone()));
        }
        replacements.sort_by(|a, b| b.0.cmp(&a.0));
        self.words = words;
        self.replacements = replacements.into_iter().map(|(_, p, r)| (p, r)).collect();
        self.stamp = Some(stamp);
        if !used.is_empty() {
            eprintln!("reading table: {} words ({})", merged.len(), used.join(", "));
        }
        Ok(())
    }

    /// The text with the fixed readings and the table's replacements.
    pub fn prepare(&self, text: &str) -> String {
        let mut text = text.to_string();
        for (pattern, replacement) in &self.tidy {
            text = match replacement {
                Replacement::Text(r) => pattern.replace_all(&text, r.as_str()).into_owned(),
                Replacement::Date => pattern.replace_all(&text, |c: &Captures| {
                    let n = |i: usize| c[i].parse::<u32>().unwrap_or(0);
                    format!("{}年{}月{}日", &c[1], n(2), n(3))
                }).into_owned(),
            };
        }
        for (pattern, reading) in &self.replacements {
            text = pattern.replace_all(&text, fancy_regex::NoExpand(reading)).into_owned();
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_readings() {
        let rules = tidy_rules();
        let tidy = |text: &str| {
            let mut text = text.to_string();
            for (pattern, replacement) in &rules {
                text = match replacement {
                    Replacement::Text(r) => pattern.replace_all(&text, r.as_str()).into_owned(),
                    Replacement::Date => pattern.replace_all(&text, |c: &Captures| format!("{}年{}月{}日", &c[1], c[2].parse::<u32>().unwrap(), c[3].parse::<u32>().unwrap())).into_owned(),
                };
            }
            text
        };
        // What tidy() of tools/tts/chibi_tts_server.py gives for each.
        for (text, want) in [
            ("直しました（241d113）。", "直しました。"),
            ("2026-12-09 に", "2026年12月9日 に"),
            ("#123 の Issue", "123番 の Issue"),
            ("v5 と v0.1.7", "ブイ5と ブイ0.1.7"),
            ("約 6 分です", "約6分です"),
            ("deadbeef と 1234567", "deadbeef と1234567"),
        ] {
            assert_eq!(tidy(text), want, "{text}");
        }
    }

    #[test]
    fn surfaces_match_at_their_edges_only() {
        for (surface, text, want) in [
            ("の値", "この値は。最大値と値段。", "このあたいは。最大値と値段。"),
            ("通ってい", "全部通っています", "全部とおっています"),
            ("rs", "hook.rs と rsync", "hook.アールエス と rsync"),
            ("uv", "UV で uvx", "ユーブイ で uvx"),
        ] {
            let reading = match surface { "の値" => "のあたい", "通ってい" => "とおってい", "rs" => "アールエス", _ => "ユーブイ" };
            assert_eq!(bounded(surface).replace_all(text, fancy_regex::NoExpand(reading)), want, "{surface}");
        }
    }
}
