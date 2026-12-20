// Ported to Rust from japanese_populate_fractions.cc, japanese_populate_ratios.cc and japanese_populate_base_prefixed_digits.cc.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{
    lattice::Lattice,
    numbers::{cardinal, numeral, part},
    spans::{Span, at},
};
fn valid_pair(t: &[char], x: &Span, y: &Span, ratio: bool) -> bool {
    let sep = |c| {
        if ratio {
            matches!(c, ':' | '∶' | '-')
        } else {
            matches!(c, '/' | '⁄')
        }
    };
    if !x.simple() || !y.simple() || x.begin > 0 && sep(t[x.begin - 1]) {
        return false;
    }
    match t.get(x.end..y.start) {
        Some([c]) | Some([' ', c, ' ']) if sep(*c) => {}
        _ => return false,
    }
    let end = y.end + usize::from(at(t, y.end) == ' ');
    !(sep(at(t, end)) || ratio && at(t, end) == '.' && crate::text::number(at(t, end + 1)))
}
fn fraction(l: &mut Lattice, start: usize, end: usize, whole: Option<&Span>, num: &str, den: &str) {
    let out = l.model.output;
    let mut v = vec![];
    if let Some(s) = whole {
        v = cardinal(&s.digits, out);
        v.push(part("と", "", 0))
    }
    v.extend(cardinal(den, out));
    v.push(part("ぶん", "分", 0));
    v.push(part("の", "", 0));
    v.extend(cardinal(num, out));
    l.add(whole.map_or(start, |s| s.begin), end, v, Some("FRACTION"));
}
pub fn pairs(l: &mut Lattice, v: &[Span]) {
    let t = &l.t.cp;
    let out = l.model.output;
    let whole = |s: &Span, k: usize| {
        s.simple()
            && (s.start == 0 || !matches!(t[s.start - 1], '/' | '⁄'))
            && s.end + usize::from(at(t, s.end) == ' ') == k
    };
    for (i, &c) in t.iter().enumerate() {
        if let Some(k) = "¼½¾⅐⅑⅒⅓⅔⅕⅖⅗⅘⅙⅚⅛⅜⅝⅞↉".chars().position(|x| x == c)
        {
            let d = [
                "14", "12", "34", "17", "19", "110", "13", "23", "15", "25", "35", "45", "16",
                "56", "18", "38", "58", "78", "03",
            ][k];
            fraction(
                l,
                l.back(i),
                i + 1,
                v.iter().find(|s| whole(s, i)),
                &d[..1],
                &d[1..],
            );
        }
    }
    for ratio in [false, true] {
        let mut i = 0;
        while i + 1 < v.len() {
            let (x, y) = (&v[i], &v[i + 1]);
            i += 1;
            if !ratio && i + 1 < v.len() && whole(x, y.start) && valid_pair(t, y, &v[i + 1], false)
            {
                fraction(
                    l,
                    x.begin,
                    v[i + 1].end,
                    Some(x),
                    &y.digits,
                    &v[i + 1].digits,
                );
                i += 2;
                continue;
            }
            if !valid_pair(t, x, y, ratio) {
                continue;
            }
            i += 1;
            if !ratio {
                fraction(l, x.begin, y.end, None, &x.digits, &y.digits);
                continue;
            }
            let mut parts = cardinal(&x.digits, out);
            let last = parts.last_mut().unwrap();
            if matches!(last.pron.as_str(), "いち" | "じゅー") {
                last.pron.pop();
                last.pron.push('っ')
            }
            let zero = part(if out == 1 { "れい" } else { "れー" }, "零", 1);
            if x.digits == "0" {
                *last = zero.clone()
            }
            parts.push(part("たい", "対", 1));
            parts.extend(cardinal(&y.digits, out));
            if y.digits == "0" {
                *parts.last_mut().unwrap() = zero
            }
            l.add(x.begin, y.end, parts, Some("RATIO"));
        }
    }
}
pub fn base(l: &mut Lattice, s: &Span, next: Option<&Span>) {
    let t = &l.t.cp;
    if !s.simple()
        || s.digits != "0"
        || s.end + 1 >= l.last
        || s.start > 0 && t[s.start - 1].is_ascii_alphanumeric()
    {
        return;
    }
    let read = l.model.output == 1;
    let (radix, first) = match t[s.end] {
        'x' => (
            16,
            part(
                if read {
                    "じゅうろく"
                } else {
                    "じゅーろく"
                },
                "十六",
                0,
            ),
        ),
        'o' => (8, part("はっ", "八", 0)),
        'b' => (2, part("に", "二", 0)),
        _ => return,
    };
    let mut end = s.end + 1;
    let mut v = vec![
        first,
        part(if read { "しんすう" } else { "しんすー" }, "進数", 0),
    ];
    while end < l.last && t[end].is_ascii_alphanumeric() {
        let Some(d) = t[end].to_digit(radix) else {
            return;
        };
        v.push(if d < 10 {
            numeral(d as usize, read, true)
        } else {
            part(
                crate::foreign::LETTERS[d as usize - 10],
                l.t.slice(end, end + 1),
                1,
            )
        });
        end += 1
    }
    if end == s.end + 1
        || radix != 16 && !next.is_some_and(|a| a.start == s.end + 1 && a.end == end)
    {
        return;
    }
    l.add(s.begin, end, v, Some("BASE_PREFIXED_DIGITS"));
}
