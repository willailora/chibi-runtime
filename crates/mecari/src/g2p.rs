// Ported to Rust from foreign_to_kana.cc, g2p_feature_extractor.cc, g2p_lattice.h, and romaji_to_kana.cc.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{binary::Index, model::Converter};
use caseless::Caseless;
use std::{
    collections::{BinaryHeap, HashMap, HashSet},
    fmt::Write,
    sync::LazyLock,
};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

const GEM: &[u8] = b"bcdfghjkmprstvwz";
fn vowel(b: u8) -> bool {
    b"aeiou".contains(&b)
}
struct Keys {
    kana: HashMap<&'static str, &'static str>,
    prefix: HashSet<&'static str>,
    valid: [[bool; 26]; 26],
}
static KEYS: LazyLock<Keys> = LazyLock::new(|| {
    let mut table = Keys {
        kana: HashMap::new(),
        prefix: HashSet::new(),
        valid: [[false; 26]; 26],
    };
    let (mut starts, mut ends) = ([false; 26], [false; 26]);
    for line in include_str!("data/hiragana_to_romaji.tsv").lines() {
        let (k, r) = line.split_once('\t').unwrap();
        if r.starts_with(['-', '\'']) {
            continue;
        }
        for i in 1..=r.len() {
            table.prefix.insert(&r[..i]);
        }
        table.kana.insert(r, k);
        let b = r.as_bytes();
        starts[(b[0] - 97) as usize] = true;
        ends[(b[b.len() - 1] - 97) as usize] = true;
        for x in b.windows(2) {
            table.valid[(x[0] - 97) as usize][(x[1] - 97) as usize] = true
        }
    }
    for (i, row) in table.valid.iter_mut().enumerate() {
        for (j, ok) in row.iter_mut().enumerate() {
            *ok |= ends[i] && starts[j] || i == j && GEM.contains(&(i as u8 + 97));
        }
    }
    table
});
fn valid(l: &str, r: &str) -> bool {
    let a = l.bytes().last().unwrap_or(0);
    let b = r.bytes().next().unwrap_or(0);
    if b == b'-' {
        return vowel(a);
    }
    !a.is_ascii_lowercase()
        || !b.is_ascii_lowercase()
        || KEYS.valid[(a - 97) as usize][(b - 97) as usize]
}
fn kana(word: &str) -> Option<String> {
    let mut s = word.strip_suffix('\'').unwrap_or(word);
    let mut out = String::new();
    while !s.is_empty() {
        let b = s.as_bytes();
        if matches!(b[0], b'.' | b'-') {
            if b[0] == b'-' {
                out.push('ー')
            }
            s = &s[1..];
            continue;
        }
        if b.len() > 1 && b[0] == b[1] && GEM.contains(&b[0]) {
            out.push('っ');
            s = &s[1..]
        }
        let n = (1..=3.min(s.len()))
            .rev()
            .find(|&n| KEYS.kana.contains_key(&s[..n]))?;
        out.push_str(KEYS.kana[&s[..n]]);
        s = &s[n..]
    }
    if word.ends_with('\'') {
        out.push('っ')
    }
    Some(out)
}
// A suffix can be validated once no kana key or geminate crosses its left edge.
fn extend(rom: &str, prefix: &str, start: bool) -> Option<String> {
    let mut s = format!("{rom}{prefix}");
    let threshold = if s.as_bytes().first().is_some_and(|x| GEM.contains(x)) {
        5
    } else {
        4
    };
    while s.len() >= threshold {
        let off = s.len().saturating_sub(7);
        let b = s.as_bytes();
        let Some(k) = (off + 1..s.len()).rev().find(|&k| {
            !(b[k - 1] == b[k] && GEM.contains(&b[k])
                || KEYS.prefix.contains(&s[k - 1..=k])
                || k >= off + 2 && KEYS.prefix.contains(&s[k - 2..=k]))
        }) else {
            if start && off == 0 {
                break;
            } else {
                return None;
            }
        };
        kana(&s[k..])?;
        s.truncate(k)
    }
    if start {
        kana(&s)?;
        s.clear()
    }
    Some(s)
}
fn syllables(s: &str) -> &'static str {
    let mut prev = false;
    let mut count = 0usize;
    for b in s.bytes() {
        let v = vowel(b) || b == b'y';
        if v && !prev {
            count += 1
        }
        prev = v
    }
    if s.ends_with('e') {
        count = count.saturating_sub(1)
    }
    if s.len() >= 3 && s.ends_with("le") && !b"aeiouy".contains(&s.as_bytes()[s.len() - 3]) {
        count += 1
    }
    ["0", "1", "2", "3", "4", "5", "6+"][count.min(6)]
}
struct Context<'a> {
    index: &'a Index,
    word: &'a str,
    offsets: Vec<usize>,
    classes: String,
    syllables: &'static str,
    n: u32,
}
impl Context<'_> {
    fn slice(&self, i: usize, j: usize) -> &str {
        &self.word[self.offsets[i]..self.offsets[j]]
    }
    fn edge(&self, l: u32, r: u32) -> f32 {
        let mut b = [0; 8];
        b[..4].copy_from_slice(&(r + self.n).to_le_bytes());
        b[4..].copy_from_slice(&(l + self.n).to_le_bytes());
        self.index.weight(&b)
    }
    fn score(&self, a: usize, b: usize, rom: &str) -> f32 {
        let c = &self.classes;
        let g = self.slice(a, b);
        let gr = format!("{g}|{rom}");
        let mut sum = 0.;
        let mut key = String::with_capacity(64);
        macro_rules! add {
            ($($x:tt)*) => {{
                key.clear();
                write!(&mut key, $($x)*).unwrap();
                sum += self.index.weight(key.as_bytes());
            }}
        }
        add!("GR+SYL_LEN[{}]={gr}", self.syllables);
        let left = a.min(4);
        let right = (c.len() - b).min(5);
        for phon in [false, true] {
            let name = if phon { 'C' } else { 'G' };
            let context = |i: usize, j: usize| if phon { &c[i..j] } else { self.slice(i, j) };
            for i in 0..=if phon { left.min(2) } else { left } {
                for j in 0..=if phon { right.min(4) } else { right } {
                    if i + j > (if phon { 5 } else { 6 }) || (i == left || j == right) && i + j > 4
                    {
                        break;
                    }
                    if (phon && i + j == 0) || (!phon && i == 2 && j == 2) {
                        continue;
                    }
                    let x = context(a - i, a);
                    let y = context(b, b + j);
                    let k = -(i as i32);
                    key.clear();
                    write!(&mut key, "^{name}({k},{j})={x}[{gr}]{y}").unwrap();
                    sum += self.index.weight(&key.as_bytes()[1..]);
                    if i == left {
                        sum += self.index.weight(key.as_bytes())
                    }
                    if j == right {
                        add!("{name}({k},{j})$={x}[{gr}]{y}")
                    }
                }
            }
            if !phon && right >= 2 {
                add!("G(2)={}/{gr}", self.slice(b + 1, b + 2))
            }
            if phon && left >= 2 {
                add!("C(-2)={}/{gr}", &c[a - 2..a - 1])
            }
        }
        if vowel(g.as_bytes()[0])
            && right >= 2
            && c.as_bytes()[b] == b'C'
            && self.slice(b, b + 1) == self.slice(b + 1, b + 2)
        {
            add!("GR+V_DBL_C={gr}")
        }
        if let Some(v) = g.bytes().find(|&x| vowel(x)) {
            let cur = v as char;
            let prev = self
                .slice(a.saturating_sub(5), a)
                .bytes()
                .rev()
                .find(|&x| vowel(x))
                .map_or(String::new(), |b| (b as char).to_string());
            let next = self
                .slice(b, b + right)
                .bytes()
                .find(|&x| vowel(x))
                .map_or(String::new(), |b| (b as char).to_string());
            add!("V_L={prev}/{cur}");
            add!("V_R={cur}/{next}");
            add!("V_LR={prev}/{cur}/{next}")
        }
        let shape: String = rom
            .bytes()
            .map(|b| {
                if b"-'.".contains(&b) {
                    b as char
                } else if vowel(b) {
                    'V'
                } else {
                    'C'
                }
            })
            .collect();
        add!("R_SHAPE={shape}");
        add!(
            "R_SHAPE+ENV={shape}/{}[{}]{}",
            &c[a.saturating_sub(1)..a],
            &c[a..a + 1],
            &c[b..b + 2.min(right)]
        );
        sum
    }
}
struct Edge<'a> {
    id: u32,
    rom: &'a str,
    begin: usize,
    score: f32,
    best: f32,
    prev: Option<usize>,
}
struct Hyp {
    node: usize,
    prefix: String,
    score: f32,
    next: usize,
}
#[derive(PartialEq)]
struct Priority(f32, usize);
impl Eq for Priority {}
impl PartialOrd for Priority {
    fn partial_cmp(&self, b: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(b))
    }
}
impl Ord for Priority {
    fn cmp(&self, b: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&b.0).then(b.1.cmp(&self.1))
    }
}
fn constrained(ctx: &Context, nodes: &[Edge], incoming: &[Vec<usize>]) -> Option<String> {
    let end = nodes.len() - 1;
    let mut agenda = BinaryHeap::from([Priority(nodes[end].best, 0)]);
    let mut seen = HashSet::new();
    let mut hyps = vec![Hyp {
        node: end,
        prefix: String::new(),
        score: nodes[end].best,
        next: 0,
    }];
    while let Some(Priority(_, i)) = agenda.pop() {
        let j = hyps[i].node;
        if !seen.insert((j, hyps[i].prefix.clone())) {
            continue;
        }
        if j == 0 {
            let mut s = String::new();
            let mut k = hyps[i].next;
            while k != 0 {
                s.push_str(nodes[hyps[k].node].rom);
                k = hyps[k].next
            }
            return kana(&s);
        }
        let n = &nodes[j];
        for &k in &incoming[n.begin] {
            let q = &nodes[k];
            if k != 0 && q.prev.is_none() || !valid(q.rom, n.rom) {
                continue;
            }
            if hyps.len() >= 1_000_000 {
                return None;
            }
            let Some(prefix) = extend(q.rom, &hyps[i].prefix, q.begin == 0) else {
                continue;
            };
            if seen.contains(&(k, prefix.clone())) {
                continue;
            }
            let score = n.score + ctx.edge(q.id, n.id) + hyps[i].score;
            agenda.push(Priority(q.best + score, hyps.len()));
            hyps.push(Hyp {
                node: k,
                prefix,
                score,
                next: i,
            })
        }
        if agenda.len() >= 100_000 {
            agenda = (0..512).filter_map(|_| agenda.pop()).collect()
        }
    }
    None
}
impl Converter {
    pub fn convert(&self, input: &str) -> Option<String> {
        let word: String = input.chars().default_case_fold().nfc().collect();
        if word.is_empty() {
            return None;
        }
        let offsets: Vec<_> = word
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .chain([word.len()])
            .collect();
        let size = offsets.len() - 1;
        let classes = offsets[..size]
            .iter()
            .map(|&i| {
                let b = word.as_bytes()[i];
                if !b.is_ascii_alphabetic() {
                    'X'
                } else if vowel(b) {
                    'V'
                } else {
                    'C'
                }
            })
            .collect();
        let n = self.choices.len() as u32;
        let ctx = Context {
            index: &self.weights,
            word: &word,
            offsets,
            classes,
            syllables: syllables(&word),
            n,
        };
        let mut incoming = vec![vec![]; size + 1];
        incoming[0].push(0);
        let mut nodes = vec![Edge {
            id: n,
            rom: "",
            begin: 0,
            score: 0.,
            best: 0.,
            prev: None,
        }];
        for a in 0..size {
            if incoming[a].is_empty() {
                continue;
            }
            for (len, id) in self.trie.prefixes(&word.as_bytes()[ctx.offsets[a]..]) {
                let Ok(b) = ctx.offsets.binary_search(&(ctx.offsets[a] + len)) else {
                    continue;
                };
                for r in &self.choices[id] {
                    if a == 0 && r.starts_with('-') {
                        continue;
                    }
                    let last = r.as_bytes()[r.len() - 1];
                    if r.contains('\'') {
                        if b != size || last != b'\'' {
                            continue;
                        }
                    } else if b == size && !vowel(last) && last != b'-' && last != b'.' {
                        continue;
                    }
                    incoming[b].push(nodes.len());
                    nodes.push(Edge {
                        id: id as u32,
                        rom: r,
                        begin: a,
                        score: ctx.score(a, b, r),
                        best: 0.,
                        prev: None,
                    })
                }
            }
        }
        nodes.push(Edge {
            id: n,
            rom: "",
            begin: size,
            score: 0.,
            best: 0.,
            prev: None,
        });
        for i in 1..nodes.len() {
            for &k in &incoming[nodes[i].begin] {
                let q = &nodes[k];
                let x = &nodes[i];
                if k != 0 && q.prev.is_none() || !valid(q.rom, x.rom) {
                    continue;
                }
                let score = q.best + (x.score + ctx.edge(q.id, x.id));
                if x.prev.is_none() || score > x.best {
                    nodes[i].prev = Some(k);
                    nodes[i].best = score
                }
            }
        }
        let mut i = nodes.last()?.prev?;
        let mut path = vec![];
        while let Some(j) = nodes[i].prev {
            path.push(nodes[i].rom);
            i = j
        }
        path.reverse();
        kana(&path.concat()).or_else(|| constrained(&ctx, &nodes, &incoming))
    }
}
