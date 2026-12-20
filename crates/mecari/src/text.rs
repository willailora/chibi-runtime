// Ported to Rust from input_normalization.cc, japanese_util.cc, japanese_moras.cc and japanese_lattice_populator.cc.
// Copyright 2026 Google LLC, Apache-2.0.

use unicode_normalization::UnicodeNormalization;

fn lookup(table: &[u8], c: char) -> u8 {
    let i = (c as usize >> 8) * 2;
    let page = u16::from_le_bytes([table[i], table[i + 1]]) as usize;
    table[0x2200 + page * 256 + (c as usize & 255)]
}
pub fn script(c: char) -> u8 {
    lookup(include_bytes!("data/scripts.bin"), c)
}
pub fn general(c: char) -> u8 {
    lookup(include_bytes!("data/types.bin"), c)
}
pub fn props(c: char) -> u8 {
    lookup(include_bytes!("data/properties.bin"), c)
}
pub fn cat(c: char) -> u8 {
    lookup(include_bytes!("data/categories.bin"), c)
}
pub fn letter(k: u8) -> bool {
    matches!(k, b'A' | b'C' | b'E'..=b'I' | b'M')
}
pub fn number(c: char) -> bool {
    matches!(general(c), 9..=11)
}
pub fn small(c: char) -> bool {
    "ぁぃぅぇぉゃゅょゎァィゥェォャュョヮ".contains(c)
}
pub fn kana(c: char) -> bool {
    matches!(c,'ぁ'..='ゖ'|'ァ'..='ヺ'|'ー')
}
pub fn hira(c: char) -> char {
    if matches!(c, 'ァ'..='ヶ' | 'ヽ' | 'ヾ') {
        char::from_u32(c as u32 - 0x60).unwrap()
    } else {
        c
    }
}
pub fn foreign(s: &str) -> bool {
    let mut letter = false;
    for c in s.chars() {
        if kana(c) || c == 'ｰ' || matches!(script(c), 17 | 20 | 22 | 54 | 105) {
            return false;
        }
        if !matches!(script(c), 0 | 1 | 103) && matches!(general(c), 1..=5) {
            letter = true
        }
    }
    letter
}
pub fn moras(mut s: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        loop {
            let mut chars = s.chars();
            let c = chars.next()?;
            let first = s;
            s = chars.as_str();
            if !kana(c) {
                continue;
            }
            if !small(c)
                && !matches!(hira(c), 'ー' | 'っ' | 'ん')
                && chars.next().is_some_and(small)
            {
                s = chars.as_str()
            }
            return Some(&first[..first.len() - s.len()]);
        }
    })
}
pub fn kana_reading(s: &[char]) -> Option<String> {
    s.iter()
        .map(|&c| {
            Some(match c {
                'ㇰ'..='ㇿ' => "くしすとぬはひふへほむらりるれろ"
                    .chars()
                    .nth(c as usize - 'ㇰ' as usize)?,
                'ヵ' | 'ヶ' | 'ゕ' => 'か',
                'ゖ' => 'け',
                _ if c == 'ー' || matches!(script(c), 20 | 22) => hira(c),
                _ => return None,
            })
        })
        .collect()
}
fn replacement(c: char) -> Option<&'static str> {
    Some(match c {
        '㍸' => "dm²",
        '㍹' => "dm³",
        '㎟' => "mm²",
        '㎠' => "cm²",
        '㎡' => "m²",
        '㎢' => "km²",
        '㎣' => "mm³",
        '㎤' => "cm³",
        '㎥' => "m³",
        '㎦' => "km³",
        '㎨' => "m/s²",
        '㎯' => "rad/s²",
        '\u{200e}'
        | '\u{200f}'
        | '\u{202a}'..='\u{202e}'
        | '\u{2066}'..='\u{2069}'
        | '\u{ad}'
        | '\u{2060}' => "",
        '´' | '‘' | '’' | '‚' | '‛' => "'",
        '‐'..='―' | '−' | '⸺' | '⸻' | '﹣' | '－' => "-",
        '﨑' => "崎",
        _ => return None,
    })
}
fn compatibility(c: char, tenji: bool) -> bool {
    if tenji {
        if matches!(c,'①'..='⑳'|'Ⓐ'..='⓿'|'🄋'..='🄌'|'🄫'..='🄯'|'🅐'..='🅩') {
            return false;
        }
        if number(c) && !matches!(c, '¹' | '²' | '³' | '⁰'..='\u{209f}') {
            return true;
        }
    }
    match c as u32 {
        0x1d400..=0x1d7ff
        | 0xff00..=0xffef
        | 0x2460..=0x24ff
        | 0x1f100..=0x1f1ff
        | 0x3200..=0x32ff
        | 0x1f200..=0x1f2ff
        | 0xfb00..=0xfb4f => true,
        0x2100..=0x214f => c == 'ℯ' || (c != 'ℳ' && matches!(general(c), 1..=5)),
        0x3300..=0x33ff => replacement(c).is_none(),
        _ => c == 'ゟ',
    }
}
// ICU Edits groups changes between normalization boundaries, which can
// split a grapheme (e.g. a fullwidth digit followed by a voicing mark).
fn normalization_spans(mut input: &str, nfkc: bool) -> impl Iterator<Item = &str> {
    let boundaries = move |c| lookup(include_bytes!("data/boundaries.bin"), c) >> (2 * nfkc as u8);
    std::iter::from_fn(move || {
        let mut chars = input.char_indices();
        let mut prev = boundaries(chars.next()?.1);
        let mut end = input.len();
        for (i, c) in chars {
            let next = boundaries(c);
            if prev & 2 != 0 || next & 1 != 0 {
                end = i;
                break;
            }
            prev = next;
        }
        let (span, rest) = input.split_at(end);
        input = rest;
        Some(span)
    })
}

pub struct Text {
    pub normalized: String,
    pub cp: Vec<char>,
    pub cats: Vec<u8>,
    pub offsets: Vec<usize>,
    pub source: Vec<(usize, usize)>,
}
impl Text {
    pub fn new(raw: &str, tenji: bool) -> Self {
        let mut cp = vec![];
        let mut source = vec![];
        let mut space = None;
        let mut emit = |c: char, l: usize, r: usize| {
            if !tenji && cat(c) == b'c' {
                let (_, end, n) = space.get_or_insert((l, r, 0usize));
                *end = r;
                *n += usize::from(c == '\n');
                return;
            }
            if let Some((start, end, n)) = space.take()
                && !cp.is_empty()
            {
                for _ in 0..n.clamp(1, 2) {
                    cp.push(if n == 0 { ' ' } else { '\n' });
                    source.push((start, end))
                }
            }
            cp.push(c);
            source.push((l, r))
        };
        let mut rewrite = |c: char, l, r| {
            if let Some(s) = replacement(c) {
                for v in s.chars() {
                    emit(v, l, r)
                }
            } else {
                emit(c, l, r)
            }
        };
        // Track each changed span as a unit so expansion and contraction retain both endpoints.
        let mut pos = 0;
        let mut run = 0;
        let mut form = false;
        for (at, c) in raw.char_indices().chain([(raw.len(), '\0')]) {
            let next = compatibility(c, tenji);
            if at < raw.len() && next == form {
                continue;
            }
            let segment = &raw[run..at];
            let unchanged = if form {
                unicode_normalization::is_nfkc_quick(segment.chars())
            } else {
                unicode_normalization::is_nfc_quick(segment.chars())
            };
            if unchanged == unicode_normalization::IsNormalized::Yes {
                for x in segment.chars() {
                    rewrite(x, pos, pos + 1);
                    pos += 1
                }
                run = at;
                form = next;
                continue;
            }
            for g in normalization_spans(segment, form) {
                let n = g.chars().count();
                let normalized = if form {
                    g.nfkc().collect::<String>()
                } else {
                    g.nfc().collect()
                };
                if normalized == g {
                    for (i, x) in g.chars().enumerate() {
                        rewrite(x, pos + i, pos + i + 1)
                    }
                } else {
                    for x in normalized.chars() {
                        rewrite(x, pos, pos + n)
                    }
                }
                pos += n;
            }
            run = at;
            form = next;
        }
        for i in 1..cp.len().saturating_sub(1) {
            let (l, r) = (cp[i - 1], cp[i + 1]);
            if cp[i] == 'ー' && l.is_ascii_digit() && r.is_ascii_digit() {
                cp[i] = '-'
            }
            if cp[i] == '=' && (script(l) == 22 || l == 'ー') && script(r) == 22 {
                cp[i] = '・'
            }
        }
        let normalized: String = cp.iter().collect();
        let offsets = normalized
            .char_indices()
            .map(|(i, _)| i)
            .chain([normalized.len()])
            .collect();
        let cats = cp.iter().copied().map(cat).collect();
        Self {
            cp,
            cats,
            normalized,
            offsets,
            source,
        }
    }
    pub fn slice(&self, l: usize, r: usize) -> &str {
        &self.normalized[self.offsets[l]..self.offsets[r]]
    }
    pub fn cats(&self, l: usize, r: usize) -> &str {
        std::str::from_utf8(&self.cats[l..r]).unwrap()
    }
    pub fn valid(&self, i: usize) -> bool {
        if i == 0 || i == self.cp.len() {
            return true;
        }
        let (p, c) = (self.cp[i - 1], self.cp[i]);
        let (l, r) = (general(p), general(c));
        if (l == r || ((1..=5).contains(&l) && (1..=5).contains(&r)))
            && script(p) == script(c)
            && (l == 9
                || (!matches!(script(p), 0 | 1 | 17 | 20 | 22..=24 | 28 | 38 | 54 | 105)
                    && !(l == 2 && r == 1)))
        {
            return false;
        }
        if p == '\u{200d}'
            || matches!(c as u32,0x200d|0x20d0..=0x20f0|0xfe00..=0xfe0f|0x1f3fb..=0x1f3ff|0xe0020..=0xe0040|0xe005b..=0xe007f)
        {
            return false;
        }
        !((small(c) || c == 'ー')
            && kana(p)
            && (c == 'ー' || p == 'ー' || (p < 'ァ') == (c < 'ァ')))
    }
    pub fn unknown(&self, i: usize) -> Option<usize> {
        let s = &self.cp;
        let c = s[i];
        let sc = script(c);
        let mut j = i + 1;
        let kat = |x| ('゠'..='ヿ').contains(&x) && x != '・';
        if number(c) {
            while j < s.len() && number(s[j]) {
                j += 1
            }
        } else if kat(c) && c != 'ー' && (!small(c) || c == 'ヮ') {
            while j < s.len() && kat(s[j]) {
                j += 1
            }
        } else if props(c) & 1 != 0 {
            while j < s.len() {
                let k = j + usize::from(s[j] == '\'');
                if k == s.len()
                    || props(s[k]) & 1 == 0
                    || (general(s[j - 1]) == 2 && general(s[k]) == 1)
                {
                    break;
                }
                j = k + 1;
            }
        } else if props(c) & 4 != 0 {
            j = emoji_end(s, i);
        } else {
            if matches!(sc, 0 | 1 | 17 | 20 | 22 | 54 | 105) {
                return None;
            }
            while j < s.len()
                && (script(s[j]) == sc || script(s[j]) == 1)
                && !(general(s[j - 1]) == 2 && general(s[j]) == 1)
            {
                j += 1
            }
            if j == i + 1 {
                return None;
            }
        }
        Some(j)
    }
}

// Match the Subako emoji alternatives in order, including the restricted
// tag alphabet and the combining marks for symbols block.
fn emoji_end(s: &[char], i: usize) -> usize {
    let next = |j: usize| s.get(j).copied().unwrap_or_default();
    let regional = |c: char| matches!(c as u32, 0x1f1e6..=0x1f1ff);
    let modifier = |j: usize| j + usize::from(matches!(next(j) as u32, 0x1f3fb..=0x1f3ff));
    let variation = |j: usize| j + usize::from(props(next(j)) & 8 != 0);
    if regional(s[i]) && regional(next(i + 1)) {
        return i + 2;
    }
    let tags = modifier(i + 1);
    let mut j = tags;
    while matches!(next(j)as u32,0xe0020..=0xe0040|0xe005b..=0xe007e) {
        j += 1
    }
    if j > tags && next(j) as u32 == 0xe007f {
        return j + 1;
    }
    j = variation(i + 1);
    if matches!(next(j) as u32, 0x20d0..=0x20ff) {
        return j + 1;
    }
    j = modifier(j);
    while next(j) as u32 == 0x200d && props(next(j + 1)) & 4 != 0 {
        j = modifier(variation(j + 2))
    }
    j
}
