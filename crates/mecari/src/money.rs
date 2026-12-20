// Ported to Rust from japanese_populate_money.cc, japanese_monetary_data.cc and japanese_monetary_verbalization.cc.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{
    Error::InvalidModel as Bad,
    Result,
    binary::{Table, le},
    foreign::LETTERS,
    lattice::{Lattice, Reading},
    numbers::{cardinal, part, verbalize},
    spans::Span,
};

pub fn parse(raw: &str) -> Result<Reading> {
    if let Some((p, a)) = raw.split_once('_') {
        Ok(part(p, "", a.parse().map_err(|_| Bad)?))
    } else {
        Ok(Reading::new(raw))
    }
}
fn unit(info: Table, country: bool, sub: bool) -> Result<Vec<Reading>> {
    let base = if sub { 4 } else { 2 };
    let code = info.str(0)?;
    let mut raw = info.opt(base + usize::from(!country))?;
    if raw.is_empty() {
        raw = info.opt(base + usize::from(country))?
    }
    if raw.is_empty() {
        if sub || !code.bytes().all(|b| b.is_ascii_alphabetic()) {
            return Ok(vec![]);
        }
        return Ok(code
            .bytes()
            .enumerate()
            .map(|(i, c)| {
                part(
                    LETTERS[(c.to_ascii_uppercase() - 65) as usize],
                    &code[i..i + 1],
                    1,
                )
            })
            .collect());
    }
    let mut parts = raw
        .split_ascii_whitespace()
        .map(parse)
        .collect::<Result<Vec<_>>>()?;
    if let [p] = parts.as_mut_slice() {
        p.spelling = match (code, sub, p.pron.as_str()) {
            ("JPY", true, _) => "銭",
            ("JPY", false, "にほんえん") => "日本円",
            ("JPY", false, "えん") => "円",
            (_, true, "せんと") => "セント",
            (_, true, "ぺんす") => "ペンス",
            (_, false, "どる") => "ドル",
            (_, false, "ぽんど") => "ポンド",
            (_, false, "ゆーろ") => "ユーロ",
            _ => "",
        }
        .into()
    }
    Ok(parts)
}
fn append(
    v: &mut Vec<Reading>,
    mut number: Vec<Reading>,
    mut currency: Vec<Reading>,
    sub: bool,
) -> bool {
    let one = number.len() == 1;
    let (Some(tail), Some(first)) = (number.last_mut(), currency.first_mut()) else {
        return false;
    };
    match (sub, first.pron.as_str(), tail.pron.as_str()) {
        (true, "ぺんす", "いち") if one => {
            first.pron = "ぺにー".into();
            first.spelling = "ペニー".into()
        }
        (false, "えん", "よん") => tail.pron = "よ".into(),
        (false, "ぽんど", "じゅー") | (true, "せん" | "せんと", "いち" | "はち" | "じゅー") =>
        {
            tail.pron.pop();
            tail.pron.push('っ')
        }
        _ => {}
    }
    v.extend(number);
    v.extend(currency);
    true
}
struct Amount<'a> {
    end: usize,
    whole: &'a str,
    frac: &'a str,
    mag: Vec<char>,
}
fn boundary(l: &Lattice, i: usize) -> bool {
    !matches!(l.t.cats.get(i), Some(b'A' | b'H' | b'I'))
}
fn amount<'a>(l: &Lattice, v: &'a [Span]) -> Amount<'a> {
    let a = &v[0];
    let dec = a.decimal && v.get(1).is_some_and(|s| s.quantity.is_some());
    let b = if dec { &v[1] } else { a };
    let mut x = Amount {
        end: b.end,
        whole: &a.digits,
        frac: if dec { &b.digits } else { "" },
        mag: vec![],
    };
    if dec && b.magnitude() {
        x.mag = l.t.cp[b.quantity.unwrap()..b.end].into();
        return x;
    }
    let start = l.skip(b.end);
    let mut end = start;
    while end < l.last && l.t.cats[end] == b'A' {
        end += 1
    }
    if !boundary(l, end) {
        return x;
    }
    x.mag = match l.t.slice(start, end) {
        "k" | "THOUSAND" | "Thousand" | "thousand" => vec!['千'],
        "m" | "M" | "million" | "Million" | "MILLION" | "mILLION" => vec!['百', '万'],
        "b" | "B" | "bn" | "Bn" | "BN" | "bN" | "billion" | "Billion" | "BILLION" | "bILLION" => {
            vec!['十', '億']
        }
        "t" | "T" | "tn" | "Tn" | "TN" | "tN" | "trillion" | "Trillion" | "TRILLION"
        | "tRILLION" => vec!['兆'],
        _ => return x,
    };
    x.end = end;
    x
}
impl Amount<'_> {
    fn emit(
        &self,
        l: &mut Lattice,
        begin: usize,
        end: usize,
        info: Table,
        mode: u8,
        prefix: &[Reading],
    ) -> Result<()> {
        let out = l.model.output;
        let frac = self.frac.trim_end_matches('0');
        let whole = self.whole.trim_start_matches('0');
        if whole.len() > 20 {
            return Ok(());
        }
        let scale = match info.byte(1)? {
            0 => 2,
            1 => 3,
            _ => 0,
        };
        let sub =
            prefix.is_empty() && !frac.is_empty() && self.mag.is_empty() && frac.len() <= scale;
        let nation = info.has(2)?;
        for country in [false, true] {
            if !country && mode == 1 && nation || country && mode == 2 {
                continue;
            }
            for decimal in [false, true] {
                if decimal && (frac.is_empty() || country && !nation) {
                    continue;
                }
                if !decimal {
                    if !sub && !frac.is_empty() {
                        continue;
                    }
                    if country
                        && !(if sub && whole.is_empty() {
                            info.has(4)?
                        } else {
                            nation
                        })
                    {
                        continue;
                    }
                }
                let kind = match (country, decimal) {
                    (false, false) => "MONEY",
                    (false, true) => "MONEY_AS_DECIMAL",
                    (true, false) => "MONEY_WITH_COUNTRY",
                    (true, true) => "MONEY_WITH_COUNTRY_AS_DECIMAL",
                };
                let mut parts = prefix.to_vec();
                if sub && !decimal && (info.has(4)? || info.has(5)?) {
                    if !whole.is_empty()
                        && !append(
                            &mut parts,
                            cardinal(whole, out),
                            unit(info, country, false)?,
                            false,
                        )
                    {
                        continue;
                    }
                    let digits = format!("{frac:0<scale$}");
                    if !append(
                        &mut parts,
                        cardinal(digits.trim_start_matches('0'), out),
                        unit(info, country, true)?,
                        true,
                    ) {
                        continue;
                    }
                } else {
                    let Some(num) = verbalize(
                        out,
                        if whole.is_empty() { "0" } else { whole },
                        frac,
                        &self.mag,
                        true,
                    ) else {
                        continue;
                    };
                    if !append(&mut parts, num, unit(info, country, false)?, false) {
                        continue;
                    }
                }
                l.add(begin, end, parts, Some(kind));
            }
        }
        Ok(())
    }
}
fn record(table: Table, field: usize, id: usize) -> Result<(Table, u8)> {
    let raw = table.vec(field, 4)?;
    let code = u16::from_le_bytes(le(raw, 4 * id)?) as usize;
    Ok((table.element(0, code)?, *raw.get(4 * id + 2).ok_or(Bad)?))
}
pub fn populate(l: &mut Lattice, v: &[Span]) -> Result<()> {
    let m = l.model;
    let table = Table::root(&m.money)?;
    let t = l.t;
    for (i, s) in v.iter().enumerate() {
        if s.quantity.is_some() {
            continue;
        }
        let a = amount(l, &v[i..]);
        let next = l.skip(a.end);
        if let Some((len, id)) = m.after.prefixes(t.slice(next, l.last).as_bytes()).last()
            && let Ok(end) = t.offsets.binary_search(&(t.offsets[next] + len))
            && boundary(l, end)
        {
            let (info, mode) = record(table, 1, id)?;
            a.emit(l, s.begin, end, info, mode, &[])?
        }
        if s.begin == 0 {
            continue;
        }
        let rev: Vec<u8> = t
            .slice(0, s.begin)
            .bytes()
            .rev()
            .take(table.num(5, 2)?)
            .collect();
        let Some((len, id)) = m.before.prefixes(&rev).last() else {
            continue;
        };
        let (info, mode) = record(table, 3, id)?;
        if info.byte(6)? != 0 {
            continue;
        }
        let Ok(start) = t.offsets.binary_search(&(t.offsets[s.begin] - len)) else {
            continue;
        };
        if start > 0 && !boundary(l, start - 1) {
            continue;
        }
        let begin = l.back(start);
        a.emit(l, begin, a.end, info, mode, &[])?;
        let k = i + if a.frac.is_empty() { 1 } else { 2 };
        let marker = l.skip(a.end);
        if k < v.len()
            && marker < l.last
            && matches!(t.cp[marker], '-' | '~' | '〜')
            && v[k].start == l.skip(marker + 1)
        {
            let b = amount(l, &v[k..]);
            let mag = if a.mag.is_empty() { &b.mag } else { &a.mag };
            if let Some(mut prefix) = verbalize(m.output, a.whole, a.frac, mag, false) {
                prefix.push(part("から", "", 0));
                b.emit(l, begin, b.end, info, mode, &prefix)?
            }
        }
    }
    Ok(())
}
