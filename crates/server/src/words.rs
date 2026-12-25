//! The reading table of DisplayDeck's chibi-tts server (tools/tts/chibi_tts_server.py), read the same way: files of
//! "surface<TAB>reading" lines, a later file winning; Latin words go into chibi-yomi's dictionary, the rest replace the
//! text before it is read. A few fixed readings of what AI answers often hold come first. A file that changes is read
//! again before the next text.
//!
//! A reading with a ' says where the pitch falls (フカ'ツ after カ, サクラ' after the word, 'サクラ nowhere). Such a word, and a
//! laugh, is held in the text as one private character until a sentence is read, so that nothing cuts or changes it, and the
//! reader then sees it as it was written.
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chibi_yomi::words::{Span, Words, check, split_moras};
use fancy_regex::{Captures, Regex};

use crate::laugh;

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

/// The private characters that hold the words whose reading is given: the n-th is the n-th of `Prepared::given`.
const HELD: std::ops::RangeInclusive<char> = '\u{e000}'..='\u{f8ff}';

pub fn is_held(c: char) -> bool {
    HELD.contains(&c)
}

/// A word whose reading is given, as written, with its kana and the morae before the pitch falls (0 where it does not).
#[derive(Clone, Debug, PartialEq)]
pub struct Given {
    written: String,
    kana: String,
    accent: usize,
    laugh: bool,
}

/// How a word of the table is read: by other text, or by its kana with an accent.
enum Reading {
    Text(String),
    Accent(String, usize),
}

/// A text with the fixed readings and the table's, and the words held in it.
pub struct Prepared<'a> {
    pub text: String,
    given: Vec<Given>,
    words: &'a Words,
}

/// A piece of a prepared text as a reader takes it.
pub struct Piece {
    pub text: String,
    /// The words whose reading is given, by their characters in `text`.
    pub spans: Vec<Span>,
    /// The kana of its laughs, in order.
    pub laughs: Vec<String>,
}

impl Prepared<'_> {
    fn hold(given: &mut Vec<Given>, word: Given) -> String {
        let c = char::from_u32(*HELD.start() as u32 + given.len() as u32).filter(|c| is_held(*c));
        c.map_or(word.kana.clone(), |c| {
            given.push(word);
            c.to_string()
        })
    }

    /// `piece` of the text with units and the dictionary's English words as kana, and the held words as `written` gives them.
    pub fn piece(&self, piece: &str, written: impl Fn(&str) -> String) -> Piece {
        let (held, english) = self.words.find(piece, &Words::default());
        let mut english = english.into_iter().peekable();
        let mut out = Piece { text: String::new(), spans: Vec::new(), laughs: Vec::new() };
        let mut count = 0;
        for (i, c) in held.chars().enumerate() {
            if let Some(span) = english.next_if(|s| s.start == i) {
                let start = count;
                out.spans.push(Span { start, end: start + span.end - span.start, ..span });
            }
            let Some(word) = is_held(c).then(|| self.given.get(c as usize - *HELD.start() as usize)).flatten() else {
                out.text.push(c);
                count += 1;
                continue;
            };
            let word_text = written(&word.written);
            let end = count + word_text.chars().count();
            out.spans.push(Span { start: count, end, kana: word.kana.clone(), accent: Some(word.accent) });
            if word.laugh {
                out.laughs.push(word.kana.clone());
            }
            out.text.push_str(&word_text);
            count = end;
        }
        out
    }
}

/// A reading of the table with a ' in it -> its kana and accent; None for one without, or that is not kana.
fn accented(surface: &str, reading: &str) -> Option<(String, usize)> {
    let reading = katakana(reading.trim()).replace('’', "'");
    let (before, after) = reading.split_once('\'')?;
    if let Err(e) = check(surface, &reading) {
        eprintln!("reading table: {e}; read as text");
        return None;
    }
    Some((format!("{before}{after}"), split_moras(before).len()))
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
    replacements: Vec<(Regex, Reading)>,
    laughs: Option<Regex>,
    tidy: Vec<(Regex, Replacement)>,
}

impl Table {
    /// `base` is chibi-yomi's own dictionary file; `paths` the reading tables, a later one winning; `laughs` whether laughs
    /// are spoken as such.
    pub fn new(base: String, paths: Vec<PathBuf>, laughs: bool) -> Result<Self, String> {
        let mut table = Table { paths, base, stamp: None, words: Words::default(), replacements: Vec::new(), laughs: laughs.then(laugh::pattern), tidy: tidy_rules() };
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
            if english(surface) && words.add(surface, &katakana(reading.trim()).replace('’', "'")).is_ok() {
                continue;
            }
            let read = accented(surface, reading).map_or_else(|| Reading::Text(reading.clone()), |(kana, accent)| Reading::Accent(kana, accent));
            replacements.push((surface.chars().count(), bounded(surface), read));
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

    /// The text with the fixed readings, the table's and its laughs.
    pub fn prepare(&self, text: &str) -> Prepared<'_> {
        // Private characters are icons of some font, with no reading, and hold words here.
        let mut text = text.replace(is_held, " ");
        let mut given = Vec::new();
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
            text = match reading {
                Reading::Text(reading) => pattern.replace_all(&text, fancy_regex::NoExpand(reading)).into_owned(),
                Reading::Accent(kana, accent) => pattern.replace_all(&text, |c: &Captures| {
                    Prepared::hold(&mut given, Given { written: c[0].to_string(), kana: kana.clone(), accent: *accent, laugh: false })
                }).into_owned(),
            };
        }
        if let Some(pattern) = &self.laughs {
            text = hold_laughs(&text, pattern, &mut given);
        }
        Prepared { text, given, words: &self.words }
    }
}

/// `text` with its laughs held. One before と or って (えへへと笑う) is told of, not laughed, so only its reading is given. A
/// laugh before a space or a mark that is not read gets a 、, so that it ends in a pause.
fn hold_laughs(text: &str, pattern: &Regex, given: &mut Vec<Given>) -> String {
    let (mut out, mut done) = (String::with_capacity(text.len()), 0);
    for m in pattern.find_iter(text).map_while(Result::ok) {
        let rest = &text[m.end()..];
        let told = rest.starts_with(['と', 'っ']);
        let kana = laugh::kana(m.as_str());
        if check(m.as_str(), &kana).is_err() {
            continue;
        }
        out.push_str(&text[done..m.start()]);
        let accent = if told { 0 } else { 1 };
        out += &Prepared::hold(given, Given { written: m.as_str().to_string(), kana, accent, laugh: !told });
        if !told && rest.chars().next().is_some_and(|c| !c.is_ascii_punctuation() && !"、。，．！？…‥「」『』（）・".contains(c)) {
            out.push('、');
        }
        done = m.end();
    }
    out + &text[done..]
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

    /// What a table with one line, and the laughs, makes of `text` for the reader: the text, and each word given in it with its
    /// reading as the table writes it and * for a laugh.
    fn given(surface: &str, reading: &str, text: &str) -> (String, Vec<(String, String)>) {
        let mut table = Table::new("chibi-yomi-words 2\npush\tプッシュ\n".into(), Vec::new(), true).unwrap();
        if english(surface) {
            table.words.add(surface, reading).unwrap();
        } else if !surface.is_empty() {
            let read = accented(surface, reading).map_or_else(|| Reading::Text(reading.into()), |(kana, accent)| Reading::Accent(kana, accent));
            table.replacements.push((bounded(surface), read));
        }
        let prepared = table.prepare(text);
        let piece = prepared.piece(&prepared.text, str::to_string);
        let chars: Vec<char> = piece.text.chars().collect();
        let mut laughs = piece.laughs.iter().peekable();
        let words = piece.spans.iter().map(|s| {
            let mut kana = split_moras(&s.kana);
            kana.insert(s.accent.unwrap(), "'".into());
            let laugh = if laughs.next_if(|l| **l == s.kana).is_some() { "*" } else { "" };
            (chars[s.start..s.end].iter().collect(), kana.concat() + laugh)
        }).collect();
        (piece.text, words)
    }

    #[test]
    fn readings_with_an_accent_are_given_to_the_reader() {
        for (surface, reading, text, want, words) in [
            ("深津", "ふか'つ", "今日は深津が、深津に会う", "今日は深津が、深津に会う", vec![("深津", "フカ'ツ"), ("深津", "フカ'ツ")]),
            ("深津", "フカ’ツ", "深津", "深津", vec![("深津", "フカ'ツ")]),
            ("桜", "'サクラ", "桜とpushの桜", "桜とプッシュの桜", vec![("桜", "'サクラ"), ("桜", "'サクラ")]),
            ("京都府", "キョート'フ", "京都府", "京都府", vec![("京都府", "キョート'フ")]),
            // Edges as for the readings without one: not inside a longer word of kanji.
            ("値", "アタイ'", "この値と最大値", "この値と最大値", vec![("値", "アタイ'")]),
            ("C#", "シーシャ'ープ", "c#とC#を", "c#とC#を", vec![("c#", "シーシャ'ープ"), ("C#", "シーシャ'ープ")]),
            // An English word is read as its kana, with the accent on them.
            ("push", "プ'ッシュ", "変更をPUSHした", "変更をプッシュした", vec![("プッシュ", "プ'ッシュ")]),
            // Without a ', or where it is not one, the reading is text as before.
            ("深津", "ふかつ", "深津が", "ふかつが", vec![]),
            ("深津", "ふ'か'つ", "深津が", "ふ'か'つが", vec![]),
        ] {
            let words: Vec<_> = words.into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
            assert_eq!(given(surface, reading, text), (want.to_string(), words), "{surface} {reading} {text}");
        }
    }

    #[test]
    fn laughs_are_found() {
        for (text, want, laughs) in [
            ("えへへ、ほめられちゃった。", "えへへ、ほめられちゃった。", vec!["エ'ヘヘ*"]),
            ("うれしいなえへへ♪", "うれしいなえへへ、♪", vec!["エ'ヘヘ*"]),
            ("はははは！ アハハハッ 参った", "はははは！ アハハハッ、 参った", vec!["ハ'ハハハ*", "ア'ハハハッ*"]),
            ("あっはっは〜。ふふ。", "あっはっは〜。ふふ。", vec!["ア'ッハッハー*", "フ'フ*"]),
            ("ははっ、そうか", "ははっ、そうか", vec!["ハ'ハッ*"]),
            ("えへへと笑い、うふふって言う", "えへへと笑い、うふふって言う", vec!["'エヘヘ", "'ウフフ"]),
            // Words, not laughs.
            ("ははは元気。はは、ほほ。ふふく、へへん、いははは", "ははは元気。はは、ほほ。ふふく、へへん、いははは", vec!["ハ'ハハ*"]),
        ] {
            let want_text = if text.starts_with("ははは元気") { "ははは、元気。はは、ほほ。ふふく、へへん、いははは" } else { want };
            let (out, words) = given("", "", text);
            assert_eq!((out.as_str(), words.into_iter().map(|w| w.1).collect::<Vec<_>>()), (want_text, laughs.into_iter().map(String::from).collect()), "{text}");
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
