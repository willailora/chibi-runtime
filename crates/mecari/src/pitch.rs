// Ported to Rust from japanese_accent_feature_extractor.cc, japanese_allowed_accent_labels.cc and japanese_analyzer_with_linear_accent_scorer.h.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{
    Error, Result,
    binary::{Index, Table},
    lattice::{Node, Reading},
    special,
    text::{Text, moras, small},
};
use std::fmt::Write;

fn question(path: &[&Node], t: &Text) -> usize {
    let mut q = 0;
    for (i, n) in path.iter().enumerate().rev() {
        if n.start + 1 != n.end || !matches!(t.cats[n.start], 86..=92) {
            if q == 0
                && i > 0
                && n.surface == "か"
                && matches!(path[i - 1].surface.as_str(), "です" | "ます")
            {
                return i;
            }
            break;
        }
        if q > 0 || matches!(n.surface.as_str(), "?" | "？") {
            q = i
        }
    }
    q
}
fn spelling<'a>(n: &'a Node, p: &'a Reading) -> &'a str {
    if !p.spelling.is_empty() {
        &p.spelling
    } else if n.parts.len() == 1 {
        &n.surface
    } else if special(&p.pron) {
        ""
    } else {
        &p.pron
    }
}
struct Unit<'a> {
    word: usize,
    part: &'a Reading,
    spelling: &'a str,
    count: usize,
}

// All labels of one unit share the same features, in accumulation order.
#[derive(Default)]
struct Features {
    text: String,
    ranges: Vec<std::ops::Range<usize>>,
}
impl Features {
    fn add(&mut self, args: std::fmt::Arguments<'_>) {
        let start = self.text.len();
        self.text.write_fmt(args).unwrap();
        self.ranges.push(start..self.text.len());
    }
}

struct Sentence<'a> {
    t: &'a Text,
    path: &'a [&'a Node],
    units: Vec<Unit<'a>>,
    q: usize,
    counters: Table<'a>,
}
impl Sentence<'_> {
    fn features(&self, k: usize, mo: &[&str], keys: &mut Features) -> Result<()> {
        let Self {
            t,
            path,
            units,
            q,
            counters,
        } = self;
        let u = &units[k];
        let i = u.word;
        let n = path[i];
        let s = &n.surface;
        let p = &u.part.pron;
        let m = mo.len();
        keys.text.clear();
        keys.ranges.clear();
        macro_rules! add {
            ($($x:tt)*) => { keys.add(format_args!($($x)*)) }
        }
        if *q > 0 {
            let end = q + usize::from(!matches!(path[*q].surface.as_str(), "?" | "？"));
            for feat in ["Q", &format!("Q({})", path[end - 1].surface)] {
                if i < 6 {
                    add!("{feat}{i}_W:{s}_P:{}", n.pron)
                }
                if end >= 6 && i >= end - 6 {
                    add!("{feat}{}_W:{s}_P:{}", i as isize - end as isize, n.pron)
                }
            }
        }
        if s.chars().all(|c| {
            c.is_ascii_digit() || "零〇一二三四五六七八九十百千万億兆参壱弐拾阡萬".contains(c)
        }) {
            add!("N")
        }
        if n.parts.len() == 1
            && let Some(c) = crate::counter::category(*counters, s, p)?
        {
            add!("C");
            add!("C:{c}")
        }
        if p.contains(['ゃ', 'ゅ', 'ょ', 'ー', 'ん', 'っ']) {
            add!("SP")
        }
        for &a in &u.part.accents {
            let x = a as usize;
            if x == 0 {
                add!("LA:0")
            } else if x == m {
                add!("LA:-1")
            } else if x + 1 == m {
                add!("LA:-2_{}{}", mo[m - 2], mo[m - 1])
            } else if x + 2 == m {
                add!("LA:-3_{}{}", mo[m - 3], mo[m - 2])
            }
        }
        for (j, v) in mo.iter().enumerate() {
            add!("M-{}:{v}", m - j)
        }
        if m > 2 {
            add!("M-2..-1:{}{}", mo[m - 2], mo[m - 1])
        }
        for (j, v) in mo.iter().enumerate() {
            add!("NM:{m}_M{}:{v}", j + 1)
        }
        let lex = || u.part.accents.iter().copied().filter(|&a| a as usize <= m);
        for a in lex() {
            add!("NM:{m}_LEX:{a}")
        }
        add!("NM:{m}");
        let wl = if i == 0 { "" } else { &path[i - 1].surface };
        let wr = path.get(i + 1).map_or("", |v| v.surface.as_str());
        add!("WL1:{wl}");
        add!("W:{s}");
        add!("WR1:{wr}");
        let pron = |j| {
            units.get(j).map_or("sil", |x: &Unit| {
                if x.part.pron.starts_with("sil") {
                    "sil"
                } else {
                    &x.part.pron
                }
            })
        };
        let spell = |j| units.get(j).map_or("sil", |x: &Unit| x.spelling);
        let (pl, pll, pr, prr) = (
            pron(k.wrapping_sub(1)),
            pron(k.wrapping_sub(2)),
            pron(k + 1),
            pron(k + 2),
        );
        let (sl, sr, srr) = (spell(k.wrapping_sub(1)), spell(k + 1), spell(k + 2));
        // The upstream two-step lookback uses the nearer node for the spelling fallback.
        let sll = if k > 1 {
            spelling(path[units[k - 1].word], units[k - 2].part)
        } else {
            "sil"
        };
        for a in lex() {
            add!("NM:{m}_LEX:{a}_PL1:{pl}");
            add!("NM:{m}_LEX:{a}_PR1:{pr}")
        }
        add!("W:{s}_P:{p}");
        add!("WR1:{wr}_PR1:{pr}");
        add!("PL1:{}", pl.len());
        add!("PR1NM:{}", pr.len());
        add!("PL1:{pl}_P:{p}_PR1:{pr}");
        if pl != "sil" || pll != "sil" {
            add!("PL2:{pll}_PL1:{pl}")
        }
        add!("PL1:{pl}_P:{p}");
        let left = format!("SL2:{sll}_PL2:{pll}_SL1:{sl}_PL1:{pl}_");
        let center = format!("S:{}_P:{p}", u.spelling);
        let right = format!("_SR1:{sr}_PR1:{pr}");
        let far = format!("_SR2:{srr}_PR2:{prr}");
        add!("{left}{center}");
        add!("{center}{right}{far}");
        add!("{left}{center}{right}");
        add!("{left}{center}{right}{far}");
        add!("PL1:{pl}");
        add!("PL2:{pll}");
        add!("PR1:{pr}_PR2:{prr}");
        add!("P:{p}_PR1:{pr}");
        add!("PR1:{pr}");
        add!("PR2:{prr}");
        add!("P:{p}");
        let c = t.cats(n.begin, n.begin + 1);
        add!("C0:{c}");
        add!("C0:{c}_NM:{m}");
        add!("C-1:{}_NM:{m}", t.cats(n.end - 1, n.end));
        add!("WC:{}", t.cats(n.begin, n.end));
        if i > 0 {
            let prev = path[i - 1];
            let last = t.cats(prev.end - 1, prev.end);
            let ch = t.cp[prev.end - 1];
            add!("WL1C:{}", t.cats(prev.start, prev.end));
            add!("L1C-1:{last}_C0:{c}");
            add!("L1C-1:{last}_W:{s}");
            add!("L1CH-1:{ch}_CH0:{}", t.cp[n.begin]);
            add!("L1CH-1:{ch}");
        }
        if let Some(next) = path.get(i + 1) {
            let r = t.cats(next.start, next.start + 1);
            let ch = t.cp[next.start];
            add!("WR1C:{}", t.cats(next.start, next.end));
            add!("CH-1:{}_R1CH0:{ch}", t.cp[n.end - 1]);
            add!("R1CH0:{ch}");
            add!("C0:{c}_R1C0:{r}");
            add!("W:{s}_R1C0:{r}");
            if let Some(next) = path.get(i + 2) {
                let rr = t.cats(next.start, next.start + 1);
                add!("C0:{c}_R2C0:{rr}");
                add!("R1C0:{r}_R2C0:{rr}");
                add!("WR1:{wr}_R2C0:{rr}")
            }
        }
        Ok(())
    }
}
fn edge(index: &Index, l: &Unit, a: u8, r: &Unit, b: u8, buf: &mut String) -> f32 {
    let (m, n) = (l.count, r.count);
    buf.clear();
    write!(buf, "{a}:{b}").unwrap();
    let mut score = index.weight(buf.as_bytes());
    buf.clear();
    write!(buf, "{m}/{a}:{n}/{b}").unwrap();
    score += index.weight(buf.as_bytes());
    for x in &l.part.accents {
        for y in &r.part.accents {
            buf.clear();
            write!(buf, "{m}/{x}/{a}:{n}/{y}/{b}").unwrap();
            score += index.weight(buf.as_bytes());
        }
    }
    score
}
struct State {
    id: u8,
    score: f32,
    prev: Option<usize>,
    at: usize,
}
const AFTER: u8 = 64;
type Accent = Option<(bool, u8)>;
pub fn predict(t: &Text, path: &[&Node], index: &Index, counters: &[u8]) -> Result<Vec<Accent>> {
    let mut units = vec![];
    for (i, n) in path.iter().enumerate() {
        for part in &n.parts {
            units.push(Unit {
                word: i,
                part,
                spelling: spelling(n, part),
                count: moras(&part.pron).count(),
            })
        }
    }
    let sentence = Sentence {
        t,
        path,
        units,
        q: question(path, t),
        counters: Table::root(counters)?,
    };
    let units = &sentence.units;
    let mut result = vec![None; units.len()];
    let mut states: Vec<State> = vec![];
    let mut prev = 0..0;
    let mut last = 0;
    let mut prev_pron = "sil";
    let mut winner: Option<usize> = None;
    let mut buf = String::with_capacity(128);
    let mut keys = Features::default();
    for (k, u) in units.iter().enumerate() {
        let p = u.part.pron.as_str();
        if p == "∅" {
            continue;
        }
        let required = prev_pron.starts_with("sil") || prev_pron == "*";
        let forbidden = !required
            && !prev_pron.is_empty()
            && !prev_pron.ends_with('ん')
            && p.starts_with(|c| c == 'ー' || (c < 'ァ' && small(c)));
        prev_pron = p;
        let m = u.count;
        if special(p) || p.len() > 93 || m == 0 {
            continue;
        }
        let mo: Vec<_> = moras(p).collect();
        sentence.features(k, &mo, &mut keys)?;
        let threshold = winner.map_or(f32::NEG_INFINITY, |j| states[j].score - 20.);
        winner = None;
        let begin = states.len();
        for label in 0..2 * (m + 1) {
            if (label % 2 == 0 && (required || (prev.is_empty() && !forbidden)))
                || (label % 2 == 1 && forbidden)
            {
                continue;
            }
            let down = label / 2;
            if down > 0 && matches!(mo[down - 1], "っ" | "ー" | "ん") {
                continue;
            }
            buf.clear();
            write!(
                buf,
                "AL:{}{}:",
                if label % 2 == 1 { "^" } else { "" },
                if down == 0 {
                    0
                } else {
                    down as i32 - m as i32 - 1
                }
            )
            .unwrap();
            let prefix = buf.len();
            let mut em = 0.;
            for range in &keys.ranges {
                buf.truncate(prefix);
                buf.push_str(&keys.text[range.clone()]);
                em += index.weight(buf.as_bytes())
            }
            for id in [label as u8, AFTER] {
                if id == AFTER && (label != 0 || prev.is_empty()) {
                    break;
                }
                let mut best = State {
                    id,
                    score: if prev.is_empty() {
                        em
                    } else {
                        f32::NEG_INFINITY
                    },
                    prev: None,
                    at: k,
                };
                for j in prev.clone() {
                    let from = &states[j];
                    if from.score < threshold || id % 2 == 0 && (from.id >= 2) != (id == AFTER) {
                        continue;
                    }
                    let trans = if k == last + 1 {
                        edge(index, &units[last], from.id, u, id, &mut buf)
                    } else {
                        edge(
                            index,
                            &units[last],
                            from.id,
                            &units[last + 1],
                            255,
                            &mut buf,
                        ) + edge(index, &units[k - 1], 255, u, id, &mut buf)
                    };
                    let score = from.score + trans + em;
                    if score > best.score {
                        best.score = score;
                        best.prev = Some(j)
                    }
                }
                if !prev.is_empty() && best.prev.is_none() {
                    continue;
                }
                if winner.is_none_or(|j| best.score > states[j].score) {
                    winner = Some(states.len())
                }
                states.push(best)
            }
        }
        if winner.is_none() {
            return Err(Error::NoPath);
        }
        prev = begin..states.len();
        last = k
    }
    while let Some(j) = winner {
        let state = &states[j];
        let id = state.id;
        result[state.at] = Some((id & 1 != 0, if id == AFTER { 0 } else { id >> 1 }));
        winner = state.prev
    }
    Ok(result)
}
