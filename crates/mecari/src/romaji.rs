// Ported to Rust from romaji_to_hiragana_pron.cc and icu_transliterator_to_latin.cc.
// Copyright 2026 Google LLC, Apache-2.0.

fn row(g: char, i: usize) -> Option<char> {
    match g {
        'a' => "あいうえお",
        'k' => "かきくけこ",
        'g' => "がぎぐげご",
        's' => "さしすせそ",
        'z' => "ざじずぜぞ",
        't' => "たちつてと",
        'd' => "だぢづでど",
        'n' => "なにぬねの",
        'h' => "はひふへほ",
        'b' => "ばびぶべぼ",
        'p' => "ぱぴぷぺぽ",
        'm' => "まみむめも",
        'r' => "らりるれろ",
        _ => return None,
    }
    .chars()
    .nth(i)
}
fn vowel(s: &[char], i: usize) -> Option<(usize, usize, bool)> {
    let c = *s.get(i)?;
    if let Some(j) = "aiueo".find(c) {
        let extra = s.get(i + 1).is_some_and(|&x| {
            x == c && (i == 0 || i + 2 == s.len())
                || c == 'o'
                    && x == 'h'
                    && s.get(i + 2)
                        .is_none_or(|&k| "bcdfghjklmnpqrstvwz".contains(k))
        });
        return Some((j, i + 1 + usize::from(extra), extra));
    }
    let j = "āâĀÂīîĪÎūûŪÛēêĒÊōôŌÔ".chars().position(|x| x == c)? / 4;
    Some((j, i + 1, true))
}
pub fn convert(word: &str) -> Option<String> {
    let s: Vec<_> = word.to_ascii_lowercase().chars().collect();
    let mut i = 0;
    let mut out = String::new();
    let mut gem = false;
    while i < s.len() {
        let c = s[i];
        let next = s.get(i + 1).copied().unwrap_or_default();
        if c == next && s.get(i + 2) == Some(&c) {
            return None;
        }
        if let Some((v, end, long)) = vowel(&s, i) {
            out.push(row('a', v)?);
            if long {
                out.push('ー')
            }
            i = end;
            continue;
        }
        if c == next && "bcdfghjkmpstvwz".contains(c) {
            gem = true;
            i += 1;
            continue;
        }
        let group = match c {
            'c' | 'q' => 'k',
            'l' => 'r',
            'j' => 'z',
            'f' => 'h',
            _ => c,
        };
        let mut extra = None;
        let small = |v: usize, yoon: bool| {
            if yoon {
                "ゃぃゅぇょ"
            } else {
                "ぁぃぅぇぉ"
            }
            .chars()
            .nth(v)
        };
        let (sound, end, long) = if let Some((v, end, long)) = vowel(&s, i + 1) {
            let sound = match c {
                'y' | 'w' => {
                    if c == 'y' && v == 1 {
                        return None;
                    }
                    out.push_str(
                        if c == 'y' {
                            ["や", "", "ゆ", "いぇ", "よ"]
                        } else {
                            ["わ", "うぃ", "う", "うぇ", "を"]
                        }[v],
                    );
                    if long {
                        out.push('ー')
                    }
                    i = end;
                    continue;
                }
                'v' | 'f' | 'q' | 'j' => {
                    let base = if c == 'j' { 1 } else { 2 };
                    if v != base {
                        extra = small(v, c == 'j')
                    }
                    if c == 'v' { 'ゔ' } else { row(group, base)? }
                }
                _ => row(group, v)?,
            };
            (sound, end, long)
        } else if c == 'n' && (next != 'y' || vowel(&s, i + 2).is_none()) {
            out.push('ん');
            i += 1;
            continue;
        } else {
            let (v, end, long) = vowel(&s, i + 2)?;
            let sound = match next {
                'y' => {
                    extra = small(v, true);
                    if c == 'v' {
                        'ゔ'
                    } else {
                        row(
                            if c == 'c' { 't' } else { group },
                            if matches!(c, 'f' | 'q') { 2 } else { 1 },
                        )?
                    }
                }
                'h' if "cdts".contains(c) => {
                    let j = if matches!(c, 'd' | 't') { 3 } else { 1 };
                    if j != v {
                        extra = small(v, true)
                    }
                    row(if c == 'c' { 't' } else { group }, j)?
                }
                'w' if "dtgkqs".contains(c) => {
                    extra = small(v, false);
                    row(group, if matches!(c, 'd' | 't') { 4 } else { 2 })?
                }
                's' if c == 't' => {
                    if v != 2 {
                        extra = small(v, false)
                    }
                    'つ'
                }
                _ => return None,
            };
            (sound, end, long)
        };
        if gem {
            out.push('っ');
            gem = false
        }
        out.push(sound);
        out.extend(extra);
        if long {
            out.push('ー')
        }
        i = end;
    }
    (!gem && !out.is_empty()).then_some(out)
}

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
pub fn latin(word: &str) -> String {
    let mut out = String::new();
    for c in word.chars() {
        if c.is_ascii_alphabetic() || c == '\'' || c == ' ' {
            out.push(c.to_ascii_lowercase())
        } else if !c.is_ascii() {
            if crate::text::script(c) == 17 && !out.is_empty() {
                out.push(' ')
            }
            out.push_str(latin_letter(c))
        }
    }
    out
}
