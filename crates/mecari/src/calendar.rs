// Ported to Rust from japanese_populate_dates.cc, japanese_date_verbalization.cc, japanese_populate_times.cc and japanese_time_verbalization.cc.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{
    Result,
    binary::Table,
    foreign::LETTERS,
    lattice::{Lattice, Reading},
    numbers::{NUM, cardinal, part},
    spans::{Span, at},
    text::props,
};

fn date(
    l: &mut Lattice,
    year: Option<&Span>,
    month: &Span,
    day: Option<&Span>,
    era: Option<Reading>,
    kind: &'static str,
) {
    let y = year.unwrap_or(month);
    let d = day.unwrap_or(month);
    let mm = month.value();
    let dd = d.value();
    if [y, month, d].iter().any(|s| s.magnitude())
        || !(1..=12).contains(&mm)
        || !(1..=31).contains(&dd)
        || month.digits.len() > 2
        || d.digits.len() > 2
    {
        return;
    }
    let mut start = y.begin.min(month.begin).min(d.begin);
    let out = l.model.output;
    let mut v = vec![];
    if year.is_some() {
        if let Some(e) = era {
            start = l.back(y.start - 1);
            v.push(e)
        }
        v.extend(cardinal(&y.digits, out));
        if y.value() % 10 == 4 {
            *v.last_mut().unwrap() = part("よ", "", 1)
        }
        v.push(part("ねん", "年", 0))
    }
    v.extend(cardinal(&month.digits, out));
    let last = v.last_mut().unwrap();
    match mm {
        4 => *last = part("し", "四", 0),
        7 => *last = part("しち", "七", 0),
        9 => *last = part("く", "九", 1),
        _ => {}
    }
    v.push(part("がつ", "月", 0));
    if day.is_some() {
        match dd {
            1 => v.push(part("ついたち", "一日", 4)),
            20 => v.push(part("はつか", "二十日", 0)),
            2..=10 => {
                let p = [
                    "",
                    "",
                    "ふつ",
                    "みっ",
                    "よっ",
                    "いつ",
                    "むい",
                    "なの",
                    if out == 1 { "よう" } else { "よー" },
                    "ここの",
                    if out == 1 { "とう" } else { "とー" },
                ];
                v.push(part(
                    p[dd],
                    if dd == 10 { "十" } else { NUM[dd] },
                    u8::from(dd == 2),
                ));
                v.push(part("か", "日", 0))
            }
            _ => {
                let mut days = cardinal(&d.digits, out);
                for x in &mut days {
                    x.accents = vec![0]
                }
                let last = days.last_mut().unwrap();
                match dd % 10 {
                    4 => last.pron = "よっ".into(),
                    7 => last.pron = "しち".into(),
                    9 => last.pron = "く".into(),
                    _ => {}
                }
                v.extend(days);
                v.push(part(if dd % 10 == 4 { "か" } else { "にち" }, "日", 0))
            }
        }
    }
    l.add(start, y.end.max(month.end).max(d.end), v, Some(kind));
}
fn era(l: &Lattice, y: &Span) -> Option<Reading> {
    if y.digits.len() > 2 || y.start == 0 {
        return None;
    }
    let c = l.t.cp[y.start - 1];
    if c.is_ascii()
        && y.start >= 2
        && (props(l.t.cp[y.start - 2]) & 1 != 0 || l.t.cats[y.start - 2] == b'S')
    {
        return None;
    }
    let read = l.model.output == 1;
    Some(match c.to_ascii_lowercase() {
        '明' | 'm' => part(if read { "めいじ" } else { "めーじ" }, "明治", 1),
        '大' | 't' => part(
            if read {
                "たいしょう"
            } else {
                "たいしょー"
            },
            "大正",
            0,
        ),
        '昭' | 's' => part(if read { "しょうわ" } else { "しょーわ" }, "昭和", 0),
        '平' | 'h' => part(if read { "へいせい" } else { "へーせー" }, "平成", 1),
        '令' | 'r' => part(if read { "れいわ" } else { "れーわ" }, "令和", 1),
        _ => return None,
    })
}
fn dates(l: &mut Lattice, v: &[Span]) {
    let t = &l.t.cp;
    let a = &v[0];
    let b = &v[1];
    if b.start != a.end + 1 {
        return;
    }
    let sep = t[a.end];
    let blocked = |c| c == sep || matches!(c, '/' | ':');
    if !matches!(sep, '/' | '-' | '.')
        || a.start >= 2 && blocked(t[a.start - 1]) && t[a.start - 2].is_ascii_digit()
    {
        return;
    }
    let end = v.last().unwrap().end;
    if end + 1 < l.last && blocked(t[end]) && t[end + 1].is_ascii_digit() {
        return;
    }
    if let Some(c) = v.get(2) {
        if at(t, b.end) != sep || c.start != b.end + 1 {
            return;
        }
        let era = era(l, a);
        if era.is_none() && a.digits.len() + b.digits.len() + c.digits.len() == 3 {
            return;
        }
        if era.is_some() && sep != '/' {
            date(l, Some(a), b, Some(c), era, "DATE_RYMD")
        }
        if a.year() {
            date(l, Some(a), b, Some(c), None, "DATE_YMD")
        }
        if c.year() {
            date(l, Some(c), b, Some(a), None, "DATE_DMY");
            date(l, Some(c), a, Some(b), None, "DATE_MDY")
        }
    } else {
        date(l, None, a, Some(b), None, "DATE_MD");
        if a.digits.len() == 1 && b.digits.len() == 1 {
            return;
        }
        date(l, None, b, Some(a), None, "DATE_DM");
        if b.year() {
            date(l, Some(b), a, None, None, "DATE_MY")
        }
        if a.year() && a.digits.len() > 2 {
            date(l, Some(a), b, None, None, "DATE_YM")
        }
    }
}
fn clock(v: &mut Vec<Reading>, out: usize, h: usize, m: usize, sec: Option<&str>) {
    v.extend(cardinal(&h.to_string(), out));
    let last = v.last_mut().unwrap();
    match h % 10 {
        _ if h == 0 => *last = part(if out == 1 { "れい" } else { "れー" }, "零", 1),
        4 => *last = part("よ", "四", 0),
        7 => *last = part("しち", "七", 2),
        9 => *last = part("く", "九", 0),
        _ => {}
    }
    v.push(part("じ", "時", 0));
    if m != 0 {
        v.extend(cardinal(&m.to_string(), out));
        let last = v.last_mut().unwrap();
        match m % 10 {
            0 => *last = part("じゅっ", "十", 0),
            1 => *last = part("いっ", "一", 1),
            6 => *last = part("ろっ", "六", 1),
            8 => *last = part("はっ", "八", 1),
            _ => {}
        }
        v.push(part(
            if matches!(m % 10, 0 | 1 | 3 | 4 | 6 | 8) {
                "ぷん"
            } else {
                "ふん"
            },
            "分",
            0,
        ));
    }
    if let Some(s) = sec {
        v.extend(cardinal(s, out));
        v.push(part(if out == 1 { "びょう" } else { "びょー" }, "秒", 1))
    }
}
fn offset(v: &mut Vec<Reading>, out: usize, s: &str) -> Option<usize> {
    let sign = s.chars().next()?;
    if !matches!(sign, '+' | '-') {
        return None;
    }
    let mut n = 1 + s[1..].bytes().take_while(u8::is_ascii_digit).count();
    if !(2..=3).contains(&n) {
        return None;
    }
    let digits = &s[1..n];
    let h = digits.parse().ok()?;
    if h > 14 {
        return None;
    }
    let mut m = 0;
    if let Some(x @ (":00" | ":30" | ":45")) = s.get(n..n + 3) {
        m = x[1..].parse().ok()?;
        n += 3
    }
    if s.as_bytes().get(n).is_some_and(u8::is_ascii_digit) {
        return None;
    }
    v.push(if sign == '+' {
        part("ぷらす", "プラス", 0)
    } else {
        part("まいなす", "マイナス", 0)
    });
    if m == 0 {
        v.extend(cardinal(if h == 0 { "0" } else { digits }, out))
    } else {
        clock(v, out, h, if m == 30 { 0 } else { m }, None);
        if m == 30 {
            v.push(part("はん", "半", 1))
        }
    }
    Some(n)
}
fn zone(l: &Lattice, v: &mut Vec<Reading>, stop: &mut usize) -> Result<Option<String>> {
    let start = l.skip(*stop);
    let s = l.t.slice(start, l.last);
    let Some((mut len, id)) = l.model.zone_names.prefixes(s.as_bytes()).last() else {
        return Ok(None);
    };
    let symbol = s.get(..len).ok_or(crate::Error::InvalidModel)?;
    let mut next = s[len..].trim_start_matches([' ', '\n']);
    if next
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
    {
        return Ok(None);
    }
    let e = Table::root(&l.model.zones)?.element(0, id)?;
    let count = e.len(0)?;
    for k in 0..count {
        let mut p = crate::money::parse(e.string(0, k)?)?;
        if k < e.len(1)? {
            p.spelling = e.string(1, k)?.into()
        }
        v.push(p)
    }
    if matches!(symbol, "GMT" | "UTC")
        && let Some(n) = offset(v, l.model.output, next)
    {
        next = &next[n..];
        len = s.len() - next.len()
    }
    for suffix in [".Z", "Z"] {
        if next.starts_with(suffix)
            && !next
                .as_bytes()
                .get(suffix.len())
                .is_some_and(u8::is_ascii_alphanumeric)
        {
            len = s.len() - next.len() + suffix.len()
        }
    }
    *stop = start + s[..len].chars().count();
    Ok(Some(if count == 0 {
        symbol.into()
    } else {
        String::new()
    }))
}
fn period(s: &str) -> Option<bool> {
    let c = s.chars().next()?;
    if !matches!(c, 'a' | 'p' | 'A' | 'P') {
        return None;
    }
    let rest = s[1..].strip_prefix('.').unwrap_or(&s[1..]);
    let rest = rest.strip_prefix(' ').unwrap_or(rest);
    let rest = rest.strip_prefix(if c.is_uppercase() { 'M' } else { 'm' })?;
    matches!(rest, "" | ".").then_some(matches!(c, 'p' | 'P'))
}
fn time(l: &mut Lattice, v: &[Span]) -> Result<usize> {
    let (a, b) = (&v[0], &v[1]);
    let t = l.t;
    if b.start != a.end + 1
        || t.cp[a.end] != ':'
        || !a.arabic()
        || !b.arabic()
        || a.digits.len() > 2
        || b.digits.len() != 2
    {
        return Ok(1);
    }
    if a.start >= 2 && t.cp[a.start - 1] == ':' && t.cats[a.start - 2] == b'S' {
        return Ok(1);
    }
    let (h, m) = (a.value(), b.value());
    if h > 32 || m >= 60 {
        return Ok(1);
    }
    let (mut start, mut stop) = (a.begin, b.end);
    let mut sec = None;
    if let Some(c) = v.get(2)
        && c.start == stop + 1
        && c.arabic()
        && matches!(t.cp[stop], ':' | '.')
    {
        if c.digits.len() > 2 || c.value() > 60 {
            return Ok(1);
        }
        sec = Some(c.digits.as_str());
        stop = c.end
    }
    let count = 2 + usize::from(sec.is_some());
    let mut affix = None;
    for k in start.saturating_sub(5)..start {
        if k > 0 && props(t.cp[k - 1]) & 1 != 0 {
            continue;
        }
        if let Some(p) = period(t.slice(k, start)) {
            affix = Some(p);
            start = l.back(k);
            break;
        }
    }
    let mut pm = affix == Some(true);
    let mut after = b.end;
    while after < l.last && t.cp[after] == ' ' {
        after += 1
    }
    for k in (after + 1..=(after + 5).min(l.last)).rev() {
        if k < l.last && props(t.cp[k]) & 1 != 0 {
            continue;
        }
        if let Some(p) = period(t.slice(after, k)) {
            pm |= p;
            if affix.is_none() {
                affix = Some(p);
                stop = k
            }
            break;
        }
    }
    if affix.is_none() {
        let mut parts = vec![];
        let tz = zone(l, &mut parts, &mut stop)?;
        clock(&mut parts, l.model.output, h, m, sec);
        if let Some(code) = &tz {
            for c in code.bytes().filter(u8::is_ascii_alphabetic) {
                parts.push(part(
                    LETTERS[(c.to_ascii_uppercase() - 65) as usize],
                    &(c as char).to_string(),
                    1,
                ))
            }
        }
        l.add(start, stop, parts, Some("TIME_OF_DAY_24"));
        if tz.is_some() {
            return Ok(count);
        }
    }
    let before = t.slice(0, a.begin);
    if before.ends_with("ごご") || before.ends_with("ごぜん") {
        return Ok(count);
    }
    let hour = if pm && h < 12 { h + 12 } else { h % 24 };
    let mut parts = vec![if hour < 13 {
        part("ごぜん", "午前", 1)
    } else {
        part("ごご", "午後", 1)
    }];
    clock(
        &mut parts,
        l.model.output,
        if hour == 0 {
            12
        } else if hour > 12 {
            hour - 12
        } else {
            hour
        },
        m,
        sec,
    );
    l.add(start, stop, parts, Some("TIME_OF_DAY_12"));
    Ok(count)
}
pub fn populate(l: &mut Lattice, v: &[Span]) -> Result<()> {
    let mut i = 0;
    while i + 1 < v.len() {
        i += time(l, &v[i..])?
    }
    for size in [3, 2] {
        for seq in v.windows(size) {
            dates(l, seq)
        }
    }
    Ok(())
}
