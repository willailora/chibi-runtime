// Ported to Rust from japanese_numeric_spans.cc and japanese_number_factorization.cc.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::text::cat;

#[derive(Default, Clone)]
pub struct Span {
    pub begin: usize,
    pub start: usize,
    pub end: usize,
    pub digits: String,
    pub sep: char,
    pub kanji: bool,
    pub power: bool,
    pub decimal: bool,
    pub quantity: Option<usize>,
}
impl Span {
    pub fn arabic(&self) -> bool {
        !self.kanji && !self.power
    }
    fn cardinal(&self) -> bool {
        (1..=20).contains(&self.digits.len())
            && (self.digits.len() == 1 || !self.digits.starts_with('0'))
    }
    pub fn simple(&self) -> bool {
        self.arabic() && !self.decimal && self.quantity.is_none() && self.cardinal()
    }
    pub fn year(&self) -> bool {
        let d = &self.digits;
        (2..=4).contains(&d.len()) && (!d.starts_with('0') || (d.len() == 2 && d != "00"))
    }
    pub fn value(&self) -> usize {
        self.digits.parse().unwrap_or(usize::MAX)
    }
    pub fn magnitude(&self) -> bool {
        self.quantity.is_some_and(|x| x != self.end)
    }
    fn prev(&self, t: &[char]) -> char {
        at(t, self.start.wrapping_sub(1))
    }
    fn next(&self, t: &[char]) -> char {
        at(t, self.end)
    }
}
pub fn at(t: &[char], i: usize) -> char {
    t.get(i).copied().unwrap_or('\0')
}
pub fn digit(c: char) -> Option<usize> {
    match c {
        '0'..='9' => Some(c as usize - 48),
        '零' => Some(0),
        '壱' => Some(1),
        '弐' => Some(2),
        '参' => Some(3),
        _ => "〇一二三四五六七八九".chars().position(|d| d == c),
    }
}
pub fn power(c: char) -> Option<usize> {
    Some(match c {
        '十' | '拾' => 1,
        '百' => 2,
        '千' => 3,
        '万' | '萬' => 4,
        '億' => 8,
        '兆' => 12,
        '京' => 16,
        _ => return None,
    })
}
fn group(c: char) -> bool {
    matches!(c, ',' | '、' | ' ')
}
pub const FACTORS: [usize; 20] = [3, 2, 1, 16, 3, 2, 1, 12, 3, 2, 1, 8, 3, 2, 1, 4, 3, 2, 1, 0];
fn mixed(t: &[char]) -> Option<String> {
    if digit(*t.first()?) == Some(0) {
        return (t.len() == 1).then(|| "0".into());
    }
    let mut buf = [b'0'; 20];
    let mut i = 20;
    let mut pending = None;
    for &c in t.iter().rev() {
        if group(c) {
            continue;
        }
        if let Some(d) = digit(c) {
            if pending.take().is_none() {
                if i == 0 {
                    return None;
                }
                i -= 1
            }
            buf[i] = b'0' + d as u8;
        } else {
            let p = power(c)?;
            if pending.is_some_and(|x| x < 4) {
                buf[i] = b'1'
            }
            pending = Some(p);
            i = FACTORS[..i].iter().rposition(|&x| x == p)?;
        }
    }
    if i == 20 || pending.unwrap_or(0) > 3 {
        return None;
    }
    if buf[i] == b'0' {
        buf[i] = b'1'
    }
    String::from_utf8(buf[i..].to_vec()).ok()
}
fn collect(t: &[char], mut i: usize, kanji: bool, v: &mut Vec<Span>) {
    while i < t.len() {
        if !t[i].is_ascii_digit()
            && !(kanji && (digit(t[i]).is_some() || power(t[i]).unwrap_or(4) < 4))
        {
            i += 1;
            continue;
        }
        let mut s = Span {
            start: i,
            begin: i,
            ..Span::default()
        };
        while s.begin > 0 && cat(t[s.begin - 1]) == b'c' {
            s.begin -= 1
        }
        let mut arabic = false;
        while i < t.len() {
            let c = t[i];
            if c.is_ascii_digit() {
                if s.kanji {
                    break;
                }
                arabic = true
            } else if kanji && digit(c).is_some() && !arabic {
                s.kanji = true
            } else if kanji && power(c).is_some() {
                s.power = true
            } else {
                break;
            }
            i += 1;
        }
        s.end = i;
        if !matches!(s.next(t) as u32,0x20d0..=0x20f0|0xfe00..=0xfe0f) {
            v.push(s)
        }
    }
}
fn analyze(t: &[char], s: &mut Span) {
    let raw = &t[s.start..s.end];
    s.sep = raw
        .iter()
        .copied()
        .rev()
        .find(|&x| group(x))
        .unwrap_or_default();
    s.digits = if s.arabic() {
        raw.iter().filter(|x| x.is_ascii_digit()).collect()
    } else {
        mixed(raw).unwrap_or_default()
    }
}
fn merge_group(t: &[char], v: &mut Vec<Span>, i: usize, j: usize, sep: char, prev: char) {
    if j <= i + 1 {
        return;
    }
    let a = &v[i];
    let b = &v[j - 1];
    if (sep != ' ' && a.prev(t) == sep) || digit(t[a.start]) == Some(0) || a.end - a.start > 4 {
        return;
    }
    if a.start >= 2
        && a.prev(t) == '-'
        && t[a.start - 2].is_ascii_digit()
        && b.next(t) == '-'
        && at(t, b.end + 1).is_ascii_digit()
    {
        return;
    }
    let mut m = a.clone();
    m.end = b.end;
    for s in &v[i + 1..j] {
        if !matches!(s.end - s.start, 3 | 4) || m.kanji && s.arabic() {
            return;
        }
        m.kanji |= s.kanji;
        m.power |= s.power;
    }
    analyze(t, &mut m);
    if m.digits.is_empty() {
        return;
    }
    if sep == ' ' || (prev != '\0' && prev != ' ' && prev != sep) {
        v.push(m)
    } else {
        v[i] = m;
        for s in &mut v[i + 1..j] {
            s.end = 0
        }
    }
}
fn merge(t: &[char], v: &mut Vec<Span>) {
    if v.len() < 2 {
        return;
    }
    let (mut i, mut sep, mut prev) = (0, v[0].next(t), '\0');
    let mut j = 1;
    while j < v.len() {
        let next = v[j - 1].next(t);
        let consecutive = v[j - 1].end + 1 == v[j].start;
        if !consecutive || sep != next || !group(sep) {
            merge_group(t, v, i, j, sep, prev);
            prev = if consecutive { next } else { '\0' };
            i = j;
            if !consecutive || next != '.' {
                sep = v[j].next(t)
            }
        }
        j += 1
    }
    merge_group(t, v, i, j, sep, prev);
    v.retain(|s| s.end > 0);
    for s in v {
        if s.digits.is_empty() {
            analyze(t, s)
        }
    }
}
fn quantity(t: &[char], s: &Span) -> Option<usize> {
    if s.sep != '\0' {
        return None;
    }
    if !s.power {
        return Some(s.end);
    }
    digit(t[s.start])?;
    for i in s.start + 1..s.end {
        if let Some(p) = power(t[i]) {
            return (p != 1
                && (i + 1 == s.end || i + 2 == s.end && power(t[i + 1]).unwrap_or(0) > p))
                .then_some(i);
        }
        if digit(t[i]).is_none() || t[i].is_ascii_digit() != t[s.start].is_ascii_digit() {
            return None;
        }
    }
    Some(s.end)
}
fn decimals(t: &[char], v: &mut Vec<Span>) {
    let mut last = false;
    for i in 1..v.len() {
        let (l, r) = v.split_at_mut(i);
        let a = &mut l[i - 1];
        let b = &mut r[0];
        let (p, n) = (b.prev(t), b.next(t));
        let q = if (p == '.' || p == '・' && (b.kanji || n == '%'))
            && (n != p || digit(at(t, b.end + 1)).is_none())
        {
            quantity(t, b)
        } else {
            None
        };
        if !last
            && let Some(end) = q
            && a.cardinal()
            && a.end + 1 == b.start
            && a.prev(t) != a.next(t)
        {
            a.decimal = true;
            b.quantity = q;
            if let Some(s) = t[b.start..end]
                .iter()
                .map(|&c| digit(c).map(|d| (b'0' + d as u8) as char))
                .collect()
            {
                b.digits = s
            }
        }
        last = q.is_some();
    }
    for i in 0..v.len() {
        if v[i].quantity.is_none() {
            continue;
        }
        for j in i + 1..v.len() {
            if v[j].begin != v[i].begin || v[j].end < v[i].end {
                break;
            }
            v[j].end = 0;
        }
    }
    v.retain(|s| s.end > 0)
}
pub fn find(t: &[char], kanji: bool) -> Vec<Span> {
    let mut v = vec![];
    collect(t, 0, kanji, &mut v);
    merge(t, &mut v);
    for i in 0..v.len() {
        if v[i].digits.is_empty() {
            analyze(t, &mut v[i])
        }
        if t[v[i].end - 1] == '京' {
            let mut extra = vec![];
            collect(&t[..v[i].end - 1], v[i].begin, kanji, &mut extra);
            if let Some(mut s) = extra.into_iter().next() {
                analyze(t, &mut s);
                v.push(s)
            }
        }
    }
    v.sort_by_key(|s| (s.end, s.begin));
    decimals(t, &mut v);
    let mut changed = false;
    for i in 0..v.len() {
        let s = &v[i];
        if !s.arabic() && s.digits.is_empty() && s.quantity.is_none() {
            collect(&t[..s.end], s.begin, false, &mut v);
            v[i].end = 0;
            changed = true;
        }
    }
    if changed {
        v.retain(|s| s.end > 0);
        v.sort_by_key(|s| (s.end, s.begin));
        v.dedup_by_key(|s| (s.end, s.begin));
        merge(t, &mut v);
        for s in &mut v {
            if s.digits.is_empty() {
                analyze(t, s)
            }
        }
        decimals(t, &mut v);
        v.sort_by_key(|s| (s.end, s.begin))
    }
    v
}
