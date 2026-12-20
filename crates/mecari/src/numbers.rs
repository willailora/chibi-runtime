// Ported to Rust from japanese_number_verbalization.cc and japanese_number_factorization.cc.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{
    Result,
    lattice::{Lattice, Reading},
    spans::{self, Span, power},
};
pub use spans::digit;
pub fn part(p: &str, s: &str, a: u8) -> Reading {
    Reading {
        pron: p.into(),
        spelling: s.into(),
        accents: vec![a],
    }
}
pub const NUM: [&str; 10] = ["ゼロ", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
pub fn numeral(d: usize, read: bool, long: bool) -> Reading {
    let p = [
        "ぜろ",
        "いち",
        if long { "にー" } else { "に" },
        "さん",
        "よん",
        if long { "ごー" } else { "ご" },
        "ろく",
        "なな",
        "はち",
        if read { "きゅう" } else { "きゅー" },
    ];
    part(p[d], NUM[d], [1, 2, 1, 0, 1, 1, 2, 1, 2, 1][d])
}
type Factor = (&'static str, &'static str, u8, &'static str);
const HUNDREDS: [Factor; 9] = [
    ("ひゃく", "ひゃく", 2, "百"),
    ("にひゃく", "にひゃく", 3, "二百"),
    ("さんびゃく", "さんびゃく", 1, "三百"),
    ("よんひゃく", "よんひゃく", 1, "四百"),
    ("ごひゃく", "ごひゃく", 3, "五百"),
    ("ろっぴゃく", "ろっぴゃく", 4, "六百"),
    ("ななひゃく", "ななひゃく", 2, "七百"),
    ("はっぴゃく", "はっぴゃく", 4, "八百"),
    ("きゅーひゃく", "きゅうひゃく", 1, "九百"),
];
const HUNDREDS_SOKUON: [Factor; 9] = [
    ("ひゃっ", "ひゃっ", 2, "百"),
    ("にひゃっ", "にひゃっ", 2, "二百"),
    ("さんびゃっ", "さんびゃっ", 1, "三百"),
    ("よんひゃっ", "よんひゃっ", 1, "四百"),
    ("ごひゃっ", "ごひゃっ", 3, "五百"),
    ("ろっぴゃっ", "ろっぴゃっ", 4, "六百"),
    ("ななひゃっ", "ななひゃっ", 2, "七百"),
    ("はっぴゃっ", "はっぴゃっ", 4, "八百"),
    ("きゅーひゃっ", "きゅうひゃっ", 1, "九百"),
];
const THOUSANDS: [Factor; 9] = [
    ("いっせん", "いっせん", 3, "一千"),
    ("にせん", "にせん", 2, "二千"),
    ("さんぜん", "さんぜん", 3, "三千"),
    ("よんせん", "よんせん", 3, "四千"),
    ("ごせん", "ごせん", 2, "五千"),
    ("ろくせん", "ろくせん", 3, "六千"),
    ("ななせん", "ななせん", 3, "七千"),
    ("はっせん", "はっせん", 3, "八千"),
    ("きゅーせん", "きゅうせん", 3, "九千"),
];
const TRILLIONS: [Factor; 9] = [
    ("いっちょー", "いっちょう", 0, "一兆"),
    ("にちょー", "にちょう", 1, "二兆"),
    ("さんちょー", "さんちょう", 1, "三兆"),
    ("よんちょー", "よんちょう", 1, "四兆"),
    ("ごちょー", "ごちょう", 0, "五兆"),
    ("ろくちょー", "ろくちょう", 0, "六兆"),
    ("ななちょー", "ななちょう", 2, "七兆"),
    ("はっちょー", "はっちょう", 0, "八兆"),
    ("きゅーちょー", "きゅうちょう", 0, "九兆"),
];
const TEN_QUADRILLIONS: [Factor; 9] = [
    ("いっけー", "いっけい", 0, "一京"),
    ("にけー", "にけい", 1, "二京"),
    ("さんけー", "さんけい", 1, "三京"),
    ("よんけー", "よんけい", 1, "四京"),
    ("ごけー", "ごけい", 0, "五京"),
    ("ろっけー", "ろっけい", 0, "六京"),
    ("ななけー", "ななけい", 2, "七京"),
    ("はっけー", "はっけい", 0, "八京"),
    ("きゅーけー", "きゅうけい", 0, "九京"),
];
fn factor(f: Factor, read: bool) -> Reading {
    part(if read { f.1 } else { f.0 }, f.3, f.2)
}
fn magnitude(x: usize, out: usize) -> Reading {
    let read = out == 1;
    match x {
        1 => part(if read { "じゅう" } else { "じゅー" }, "十", 1),
        2 => part("ひゃく", "百", 2),
        3 => part("せん", "千", 1),
        4 => part("まん", "万", 1),
        8 => part("おく", "億", 0),
        12 => part(if read { "ちょう" } else { "ちょー" }, "兆", 0),
        16 => part(if out != 0 { "けい" } else { "けー" }, "京", 1),
        _ => unreachable!(),
    }
}
pub fn cardinal(digits: &str, out: usize) -> Vec<Reading> {
    let read = out == 1;
    if digits.trim_start_matches('0').is_empty() {
        return vec![numeral(0, read, false)];
    }
    let mut v = vec![];
    let mut prev = 0;
    let mut last = 0;
    for (i, b) in digits.bytes().enumerate() {
        let d = (b - b'0') as usize;
        let f = spans::FACTORS[20 - digits.len() + i];
        if d == 0 && (f <= 3 || prev >= 4) {
            continue;
        }
        match f {
            2 => v.push(factor(HUNDREDS[d - 1], read)),
            3 => v.push(
                if d == 1 && (digits.len() <= i + 4 || !digits[i + 1..].starts_with("000")) {
                    magnitude(3, out)
                } else {
                    factor(THOUSANDS[d - 1], read)
                },
            ),
            12 | 16 => {
                if d != 0 {
                    v.push(if f == 12 {
                        factor(TRILLIONS[d - 1], read)
                    } else {
                        factor(TEN_QUADRILLIONS[d - 1], out != 0)
                    })
                } else if prev == 1 {
                    *v.last_mut().unwrap() = if f == 12 {
                        part(
                            if read {
                                "じゅっちょう"
                            } else {
                                "じゅっちょー"
                            },
                            "十兆",
                            0,
                        )
                    } else {
                        part(
                            if out != 0 {
                                "じゅっけい"
                            } else {
                                "じゅっけー"
                            },
                            "十京",
                            0,
                        )
                    }
                } else {
                    if f == 16 && prev == 2 {
                        *v.last_mut().unwrap() = factor(HUNDREDS_SOKUON[last - 1], read)
                    }
                    v.push(magnitude(f, out))
                }
            }
            _ => {
                if d != 0 && !(d == 1 && f == 1) {
                    v.push(numeral(d, out != 0, false))
                }
                if f != 0 {
                    v.push(magnitude(f, out))
                }
            }
        }
        prev = f;
        last = d
    }
    v
}
fn alternatives(
    l: &mut Lattice,
    i: usize,
    e: usize,
    mut v: Vec<Reading>,
    kind: &'static str,
    short: &'static str,
) {
    if v.is_empty() {
        return;
    }
    if !matches!(v.last().unwrap().pron.as_str(), "にー" | "ごー") {
        l.add(i, e, v, Some(kind));
        return;
    }
    l.add(i, e, v.clone(), Some(kind));
    v.last_mut().unwrap().pron.pop();
    if v.len() == 1
        && l.pos[i]
            .starts
            .iter()
            .any(|&x| l.nodes[x].end == e && l.nodes[x].pron == v[0].pron)
    {
        return;
    }
    l.add(i, e, v, Some(short));
}
fn digits(l: &mut Lattice, s: &Span) {
    let i = s.begin;
    let e = s.end;
    let d = &s.digits;
    let out = l.model.output;
    if d.len() <= 20 && (!d.starts_with('0') || d.len() <= 2) {
        let v = cardinal(
            if d.len() == 2 && d.starts_with('0') {
                &d[1..]
            } else {
                d
            },
            out,
        );
        l.add(i, e, v, Some("INTEGER"));
    }
    if s.power || s.sep == ' ' {
        return;
    }
    for (kind, short, zero) in [
        ("DIGITS", "DIGITS_S", None),
        (
            "DIGITS_ZERO_REI",
            "DIGITS_ZERO_REI_S",
            Some(part(if out == 0 { "れー" } else { "れい" }, "零", 1)),
        ),
        (
            "DIGITS_ZERO_MARU",
            "DIGITS_ZERO_MARU_S",
            Some(part("まる", "丸", 0)),
        ),
    ] {
        if zero.is_none() && d.len() == 1 && !matches!(d.as_str(), "2" | "5")
            || zero.is_some() && !d.contains('0')
        {
            continue;
        }
        let v = d
            .bytes()
            .map(|b| {
                if b == b'0'
                    && let Some(z) = &zero
                {
                    z.clone()
                } else {
                    numeral((b - 48) as usize, out == 1, true)
                }
            })
            .collect();
        alternatives(l, i, e, v, kind, short)
    }
    if !s.kanji && d != "0" {
        let v = d
            .bytes()
            .map(|b| {
                let j = (b - 48) as usize;
                part(
                    [
                        "ぜろ",
                        "わん",
                        "つー",
                        "すりー",
                        "ふぉー",
                        "ふぁいぶ",
                        "しっくす",
                        "せぶん",
                        "えいと",
                        "ないん",
                    ][j],
                    [
                        "ゼロ",
                        "ワン",
                        "ツー",
                        "スリー",
                        "フォー",
                        "ファイブ",
                        "シックス",
                        "セブン",
                        "エイト",
                        "ナイン",
                    ][j],
                    if j == 3 { 2 } else { 1 },
                )
            })
            .collect();
        l.add(i, e, v, Some("DIGITS_EN"));
    }
}
pub fn verbalize(
    out: usize,
    whole: &str,
    mut frac: &str,
    mut mag: &[char],
    money: bool,
) -> Option<Vec<Reading>> {
    let shift = match mag {
        ['百', '万'] => 2,
        ['千', '万'] => 3,
        ['十', '億'] => 1,
        _ => 0,
    };
    let mut whole = whole.to_owned();
    if shift != 0 {
        let mut zero = whole.trim_start_matches('0').is_empty();
        for _ in 0..shift {
            let c = frac.chars().next().unwrap_or('0');
            frac = frac.get(1..).unwrap_or("");
            if zero && c == '0' {
                continue;
            }
            zero = false;
            whole.push(c);
        }
        if zero {
            whole = "0".into()
        }
        if frac.trim_end_matches('0').is_empty() {
            frac = ""
        }
        mag = &mag[1..];
    }
    if money {
        frac = frac.trim_end_matches('0')
    }
    if whole.len() > 20 {
        return None;
    }
    let rei = whole.trim_start_matches('0').is_empty();
    if frac.is_empty() {
        if !rei {
            let mut prev = 0;
            for &c in mag {
                let x = power(c)?;
                if x <= prev || whole.len() + x > 20 {
                    return None;
                }
                prev = x;
                whole.extend(std::iter::repeat_n('0', x))
            }
        }
        return Some(cardinal(&whole, out));
    }
    let mut v = cardinal(&whole, out);
    let last = v.last_mut()?;
    let zero = part(if out == 0 { "れー" } else { "れい" }, "零", 1);
    if rei {
        *last = zero.clone()
    }
    if matches!(last.pron.as_str(), "に" | "ご") {
        last.pron.push('ー')
    }
    if matches!(last.pron.as_str(), "いち" | "はち") || last.spelling == "十" {
        last.pron.pop();
        last.pron.push('っ')
    }
    v.push(part("てん", "点", 0));
    for b in frac.bytes() {
        v.push(if b == 48 && rei {
            zero.clone()
        } else {
            numeral((b - 48) as usize, out != 0, frac.len() > 1)
        })
    }
    if !mag.is_empty() {
        let p = v.last_mut()?;
        let d = (frac.as_bytes().last()? - 48) as usize;
        let pow = power(mag[0])?;
        if matches!(d, 2 | 5) || pow == 3 && d == 0 {
            *p = numeral(d, out != 0, false)
        } else if pow == 3 && d == 1 {
            *p = part("いっせん", "一千", 3);
            mag = &mag[1..]
        } else if pow == 2 && matches!(d, 3 | 6 | 8) || pow == 3 && matches!(d, 3 | 8) {
            *p = cardinal(&format!("{d}{}", "0".repeat(pow)), out).remove(0);
            mag = &mag[1..]
        }
        for &c in mag {
            v.push(magnitude(power(c)?, out))
        }
    }
    Some(v)
}

pub fn populate(l: &mut Lattice) -> Result<()> {
    let out = l.model.output;
    let v = spans::find(&l.t.cp[..l.last], out != 2);
    let mut i = 0;
    while i < v.len() {
        let s = &v[i];
        i += 1;
        if s.decimal {
            let Some(b) = v.get(i) else { continue };
            let Some(q) = b.quantity else { continue };
            i += 1;
            if let Some(parts) = verbalize(out, &s.digits, &b.digits, &l.t.cp[q..b.end], false) {
                for &id in &l.pos[b.start - 1].starts {
                    let n = &mut l.nodes[id];
                    if n.surface == "." && n.parts.len() == 1 && n.pron == "てん" {
                        n.marked = true
                    }
                }
                alternatives(l, s.begin, b.end, parts, "DECIMAL", "DECIMAL_S")
            }
        } else if !s.digits.is_empty() {
            digits(l, s)
        }
    }
    if out == 2 {
        return Ok(());
    }
    crate::fractions::pairs(l, &v);
    for (i, s) in v.iter().enumerate() {
        crate::fractions::base(l, s, v.get(i + 1))
    }
    crate::calendar::populate(l, &v)?;
    for s in &v {
        if s.sep != '、'
            || !s.arabic()
            || s.decimal
            || s.quantity.is_some()
            || s.digits.is_empty()
            || s.digits.len() % 4 != 0
        {
            continue;
        }
        let mut parts = vec![];
        for year in s.digits.as_bytes().chunks(4) {
            if !matches!(year[0], b'1' | b'2') {
                parts.clear();
                break;
            }
            if !parts.is_empty() {
                parts.push(Reading::new("sil-s"))
            }
            parts.extend(cardinal(std::str::from_utf8(year).unwrap(), out))
        }
        if !parts.is_empty() {
            l.add(s.begin, s.end, parts, Some("YEARS_LIST"));
        }
    }
    crate::money::populate(l, &v)
}
