// Ported to Rust from suffix_word_verbalizer.cc, suffix_word_verbalizer_rules.cc and japanese_apply_number_suffix.h.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{
    Result,
    binary::Table,
    lattice::{Lattice, Node, Reading, Sandhi},
    numbers::digit,
    text::props,
};
use std::collections::{HashMap, HashSet};

fn general(s: &str, r: &str) -> usize {
    if matches!(s, "F" | "階") && r == "かい" {
        return 12;
    }
    if (s.starts_with("キロ") || s.starts_with(['k', 'K'])) && r.starts_with("きろ") {
        return 11;
    }
    let Some(c) = r.chars().next() else { return 0 };
    if !matches!(c, 'ぁ'..='ゖ') {
        return 0;
    }
    let next = r.chars().nth(1);
    if "あいうえおがぎぐげござずぜぞだぢづでどばびぶべぼまみむめもらりるれろ".contains(c)
    {
        return 1;
    }
    if c == 'じ' {
        return if matches!(next, Some('ゃ' | 'ゅ' | 'ょ')) {
            2
        } else {
            4
        };
    }
    if ('な'..='の').contains(&c) {
        return if (s.starts_with("ナノ") || s.starts_with('n')) && r.starts_with("なの") {
            0
        } else {
            3
        };
    }
    let ka = "かきくけこ".contains(c);
    let mut chars = s.chars();
    let Some(x) = chars.next() else { return 0 };
    if props(x) & 1 != 0
        || x == '%'
        || (props(x) & 16 != 0 && chars.next().is_none_or(|y| props(y) & 16 != 0))
    {
        if ka {
            return 5;
        }
        if "ばぱびぴぶぷべぺぼぽ".contains(c) {
            return 6;
        }
    }
    if ka {
        return 7;
    }
    if "さしすせそたちつてと".contains(c) {
        return 8;
    }
    if "はひふへほ".contains(c) && next != Some('ー') && s.chars().any(|x| props(x) & 32 != 0)
    {
        return 9;
    }
    if s == "羽" && r == "わ" {
        return 10;
    }
    0
}
pub fn category<'a>(data: Table<'a>, s: &'a str, r: &str) -> Result<Option<&'a str>> {
    if data.child(1)?.find(0, s)?.is_some() {
        return Ok(Some(s));
    }
    let Some(entry) = data.child(0)?.find(0, &s.to_ascii_lowercase())? else {
        return Ok(None);
    };
    let Some(word) = entry.find(1, r)? else {
        return Ok(None);
    };
    if word.has(1)? {
        return Ok(Some(word.str(1)?));
    }
    Ok(Some(
        [
            "NONE",
            "DEFAULT_1",
            "DEFAULT_2",
            "DEFAULT_3",
            "DEFAULT_4",
            "DEFAULT_5",
            "DEFAULT_6",
            "DEFAULT_7",
            "DEFAULT_8",
            "DEFAULT_9",
            "DEFAULT_10",
            "KILO",
            "KAI_FLOOR",
        ][general(s, r)],
    ))
}
fn exception<'a>(rule: Table<'a>, text: &str, before: &str) -> Result<Option<Table<'a>>> {
    for i in 0..rule.len(0)? {
        if rule.string(0, i)? == before {
            return Ok(None);
        }
    }
    let mut number = text;
    let value = match text {
        "10" | "十" => Some(10),
        "14" | "十四" => Some(14),
        "17" | "十七" => Some(17),
        "24" | "二十四" => Some(24),
        "27" | "二十七" => Some(27),
        _ => {
            if text.len() > 1 {
                number = text.strip_prefix('0').unwrap_or(text)
            }
            if number.chars().count() == 1 {
                number.chars().next().and_then(digit)
            } else {
                None
            }
        }
    };
    for entry in rule.items(1)? {
        let e = entry?;
        if e.has(0)? && e.str(0)? != before {
            continue;
        }
        if let Some(v) = value
            && e.bytes(1)?.contains(&(v as u8))
        {
            return Ok(Some(e.child(2)?));
        }
    }
    if let Some(v) = text.chars().last().and_then(digit) {
        for entry in rule.items(2)? {
            let e = entry?;
            if e.bytes(0)?.contains(&(v as u8)) {
                return Ok(Some(e.child(1)?));
            }
        }
    }
    for entry in rule.items(3)? {
        let e = entry?;
        for j in 0..e.len(0)? {
            if e.string(0, j)? == number {
                return Ok(Some(e.child(1)?));
            }
        }
    }
    Ok(if rule.has(4)? {
        Some(rule.child(4)?.child(0)?)
    } else {
        None
    })
}
fn rewrite(s: &mut String, mode: u8) {
    let Some(c) = s.chars().next() else { return };
    let x = if c == 'わ' {
        'は'
    } else if "はひふへほ".contains(c) || mode == 1 && "かきくけこさしすせそたちつてと".contains(c)
    {
        c
    } else {
        return;
    };
    s.replace_range(
        ..c.len_utf8(),
        &char::from_u32(x as u32 + mode as u32).unwrap().to_string(),
    )
}
struct Change {
    num: String,
    suffix: String,
}
fn apply_rule(rule: Table, field: usize, mut change: Change, frac: usize) -> Result<Change> {
    let endings = [
        (1, "いち"),
        (3, "さん"),
        (4, "よん"),
        (6, "ろく"),
        (7, "なな"),
        (8, "はち"),
        (9, "きゅー"),
        (9, "きゅう"),
        (10, "じゅー"),
        (10, "じゅう"),
        (90, "ぜろ"),
        (91, "なに"),
        (92, "なん"),
        (100, "ひゃく"),
        (100, "びゃく"),
        (100, "ぴゃく"),
        (101, "せん"),
        (102, "まん"),
    ];
    for entry in rule.items(field)? {
        let e = entry?;
        let value = e.byte(0)?;
        for (v, pron) in endings {
            if v != value || !change.num.ends_with(pron) {
                continue;
            }
            let limit = e.byte(5)? as usize;
            if limit > 0 && frac >= limit {
                return Ok(change);
            }
            let mode = e.byte(3)?;
            if matches!(mode, 1 | 2) {
                rewrite(&mut change.suffix, mode)
            } else if e.has(4)? {
                change.suffix = e.str(4)?.into()
            }
            if e.has(2)? {
                change.num.truncate(change.num.len() - pron.len());
                change.num.push_str(e.str(2)?)
            } else if e.byte(1)? != 0 && matches!(value, 1 | 4 | 6 | 8 | 10 | 100) {
                change.num.pop();
                change.num.push('っ')
            }
            return Ok(change);
        }
    }
    Ok(change)
}
fn change(l: &Lattice, data: Table, num: &Node, suf: &Node) -> Result<Option<Change>> {
    let s = &suf.surface;
    let Some(entry) = data.child(0)?.find(0, &s.to_ascii_lowercase())? else {
        return Ok(None);
    };
    let Some(word) = entry.find(1, &suf.pron)? else {
        return Ok(None);
    };
    let rules = data.child(1)?;
    let mut ch = Change {
        num: num.parts.last().unwrap().pron.clone(),
        suffix: suf.pron.clone(),
    };
    let item = match rules.find(0, s)? {
        Some(x) => Some(x),
        None => rules.find(0, &format!("{s}\t{}", suf.pron))?,
    };
    if let Some(item) = item {
        let rule = rules.element(1, item.num(1, 4)?)?;
        let before = l.t.slice(num.begin.saturating_sub(1), num.begin);
        if let Some(e) = exception(rule, &num.surface, before)? {
            if e.byte(2)? != 0 {
                return Ok(None);
            }
            if e.has(0)? {
                ch.num = e.str(0)?.into()
            }
            if e.has(1)? {
                ch.suffix = e.str(1)?.into()
            }
            return Ok(Some(ch));
        }
    }
    let frac = if num.kind == Some("DECIMAL") {
        crate::spans::find(
            &l.t.cp[num.begin..(num.end + 1).min(l.last)],
            l.model.output != 2,
        )
        .iter()
        .find(|s| s.quantity.is_some() && s.end <= num.len())
        .map_or(0, |s| s.digits.len())
    } else {
        0
    };
    if word.has(2)? {
        ch.suffix = word.str(2)?.into()
    }
    if word.has(1)?
        && let Some(item) = rules.find(2, word.str(1)?)?
    {
        return Ok(Some(apply_rule(
            rules.element(3, item.num(1, 4)?)?,
            0,
            ch,
            frac,
        )?));
    }
    let cat = general(s, &ch.suffix);
    for rule in rules.items(4)? {
        let rule = rule?;
        if rule.byte(0)? as usize == cat {
            return Ok(Some(apply_rule(rule, 1, ch, frac)?));
        }
    }
    Ok(Some(ch))
}
fn existing(l: &Lattice, id: usize, end: &str) -> Option<usize> {
    let src = &l.nodes[id];
    let k = src.parts.len() - 1;
    if src.parts[k].pron == end {
        return Some(id);
    }
    l.pos[src.begin].starts.iter().copied().find(|&j| {
        let n = &l.nodes[j];
        n.end == src.end
            && n.parts.len() == k + 1
            && l.full(n)
            && n.parts[k].pron == end
            && n.parts[..k]
                .iter()
                .zip(&src.parts)
                .all(|(a, b)| a.pron == b.pron)
    })
}
fn clone_node(l: &mut Lattice, id: usize, end: String, side: Sandhi) -> usize {
    let src = &l.nodes[id];
    let kind = src.kind;
    let mut parts = src.parts.clone();
    if side == Sandhi::Suffix {
        parts[0] = Reading::new(&end)
    } else {
        parts.last_mut().unwrap().pron = end
    }
    let j = l.add(src.begin, src.end, parts, None);
    l.nodes[j].kind = kind;
    l.nodes[j].sandhi = side;
    j
}
pub fn apply(l: &mut Lattice) -> Result<()> {
    let data = Table::root(&l.model.counters)?;
    for at in 1..l.last {
        let mut matches = vec![];
        for &a in &l.pos[at].ends {
            let num = &l.nodes[a];
            if !(matches!(num.kind, Some("INTEGER" | "DECIMAL" | "FRACTION"))
                || (num.surface == "何"
                    && num.parts.len() == 1
                    && matches!(num.pron.as_str(), "なに" | "なん"))
                || num.surface.contains('数')
                || num.surface.contains("いく"))
            {
                continue;
            }
            for &b in &l.pos[at].starts {
                let suf = &l.nodes[b];
                if suf.kind.is_some() || suf.parts.len() != 1 || !l.full(suf) {
                    continue;
                }
                let Some(ch) = change(l, data, num, suf)? else {
                    continue;
                };
                if ch.num == num.parts.last().unwrap().pron && ch.suffix == suf.pron {
                    continue;
                }
                matches.push((
                    a,
                    b,
                    existing(l, a, &ch.num),
                    existing(l, b, &ch.suffix),
                    ch,
                ))
            }
        }
        if matches.is_empty() {
            continue;
        }
        let (lc, rc) = (l.pos[at].ends.len(), l.pos[at].starts.len());
        let (mut nums, mut suffixes, mut pairs) = (HashMap::new(), HashMap::new(), HashSet::new());
        for (a, b, left, right, ch) in matches {
            if let Some(x) = left {
                if x != a {
                    l.nodes[x].sandhi = Sandhi::Number
                }
                if l.nodes[a].kind.is_some() {
                    l.nodes[x].kind = l.nodes[a].kind
                }
            }
            if let Some(x) = right
                && x != b
            {
                l.nodes[x].sandhi = Sandhi::Suffix
            }
            let n = &l.nodes[a];
            let mut key = n.spaced[..n.spaced.len() - n.parts.last().unwrap().pron.len()]
                .trim_end()
                .to_owned();
            key.push_str(&ch.num);
            if !pairs.insert((key.clone(), ch.suffix.clone())) {
                continue;
            }
            let x = left.unwrap_or_else(|| {
                *nums
                    .entry(key)
                    .or_insert_with(|| clone_node(l, a, ch.num, Sandhi::Number))
            });
            let y = right.unwrap_or_else(|| {
                *suffixes
                    .entry(ch.suffix.clone())
                    .or_insert_with(|| clone_node(l, b, ch.suffix, Sandhi::Suffix))
            });
            l.nodes[y].constrain(x);
        }
        for &r in &l.pos[at].starts[..rc] {
            for &left in &l.pos[at].ends[..lc] {
                l.nodes[r].constrain(left)
            }
            if l.full(&l.nodes[r]) {
                l.nodes[r].allowed.clear()
            }
        }
    }
    Ok(())
}
