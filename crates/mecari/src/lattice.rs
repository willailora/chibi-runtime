// Ported to Rust from japanese_lattice_populator.h, base_japanese_lattice.h and japanese_pronunciation_codebook.cc.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{
    Error,
    Error::InvalidModel as Bad,
    Model, Result, special,
    text::{self, Text},
};
use caseless::Caseless;
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Default)]
pub struct Reading {
    pub pron: String,
    pub spelling: String,
    pub accents: Vec<u8>,
}
impl Reading {
    pub fn new(p: &str) -> Self {
        Self {
            pron: p.into(),
            ..Self::default()
        }
    }
    fn decode(raw: &[u8]) -> Result<Self> {
        let mut r = Self::default();
        let mut it = raw.splitn(2, |&b| b == 3);
        for &b in it.next().unwrap() {
            match b {
                4..=8 => r
                    .pron
                    .push_str(["∅", "sil-s", "sil-m", "sil-l", "ー"][b as usize - 4]),
                9..=94 if r.accents.is_empty() => r
                    .pron
                    .push(char::from_u32('ぁ' as u32 + b as u32 - 9).ok_or(Bad)?),
                95.. => r.accents.push(b - 95),
                _ => return Err(Bad),
            }
        }
        if let Some(s) = it.next() {
            r.spelling = std::str::from_utf8(s).map_err(|_| Bad)?.into()
        }
        Ok(r)
    }
}
#[derive(Default, PartialEq, Eq, Clone, Copy)]
pub enum Sandhi {
    #[default]
    None,
    Number,
    Suffix,
}
#[derive(Default)]
pub struct Node {
    pub begin: usize,
    pub start: usize,
    pub end: usize,
    pub surface: String,
    pub pron: String,
    pub spaced: String,
    pub parts: Vec<Reading>,
    pub kind: Option<&'static str>,
    pub sandhi: Sandhi,
    pub foreign: Option<&'static str>,
    pub marked: bool,
    pub allowed: Vec<usize>,
}
impl Node {
    pub fn identity(&self) -> &str {
        if self.parts.len() != 1
            && let Some(k) = self.kind
        {
            k
        } else {
            &self.surface
        }
    }
    pub fn constrain(&mut self, id: usize) {
        if !self.allowed.contains(&id) {
            self.allowed.push(id)
        }
    }
    pub fn connected(&self, id: usize) -> bool {
        self.allowed.is_empty() || self.allowed.contains(&id)
    }
    pub fn len(&self) -> usize {
        self.end - self.begin
    }
}
#[derive(Default)]
pub struct Position {
    pub starts: Vec<usize>,
    pub ends: Vec<usize>,
    pub left: Option<usize>,
    pub right: Option<usize>,
    pub url: &'static str,
    pub valid: bool,
    pub prev_letter: Option<usize>,
    pub next_letter: Option<usize>,
}
pub struct Lattice<'a> {
    pub model: &'a Model,
    pub t: &'a Text,
    pub last: usize,
    pub nodes: Vec<Node>,
    pub pos: Vec<Position>,
    pub indicators: Vec<(&'a str, Vec<usize>)>,
}
impl<'a> Lattice<'a> {
    pub fn new(model: &'a Model, t: &'a Text) -> Self {
        let last = t.cats.iter().rposition(|&k| k != b'c').map_or(0, |i| i + 1);
        let pos = (0..=last)
            .map(|i| Position {
                valid: t.valid(i),
                ..Position::default()
            })
            .collect();
        Self {
            model,
            t,
            last,
            nodes: vec![],
            pos,
            indicators: vec![],
        }
    }
    pub fn skip(&self, mut i: usize) -> usize {
        while i < self.last && self.t.cats[i] == b'c' {
            i += 1
        }
        i
    }
    pub fn back(&self, mut i: usize) -> usize {
        while i > 0 && self.t.cats[i - 1] == b'c' {
            i -= 1
        }
        i
    }
    pub fn full(&self, n: &Node) -> bool {
        n.allowed.is_empty() || n.allowed.len() == self.pos[n.begin].ends.len()
    }
    pub fn prev<'b>(&'b self, n: &'b Node) -> &'b [usize] {
        if self.full(n) {
            &self.pos[n.begin].ends
        } else {
            &n.allowed
        }
    }
    pub fn add(
        &mut self,
        i: usize,
        end: usize,
        parts: Vec<Reading>,
        kind: Option<&'static str>,
    ) -> usize {
        let start = self.skip(i);
        let prons: Vec<_> = parts.iter().map(|p| p.pron.as_str()).collect();
        let pron = prons.concat();
        let spaced = prons.join(" ");
        if kind.is_some() {
            let mut found = None;
            for &id in &self.pos[i].starts {
                let n = &mut self.nodes[id];
                if n.end == end && n.kind.is_none() && n.pron == pron {
                    n.kind = kind;
                    n.parts = parts.clone();
                    n.spaced = spaced.clone();
                    found = Some(id)
                }
            }
            if let Some(id) = found {
                return id;
            }
        }
        let id = self.nodes.len();
        self.nodes.push(Node {
            begin: i,
            start,
            end,
            surface: self.t.slice(start, end).into(),
            pron,
            spaced,
            parts,
            kind,
            ..Node::default()
        });
        self.pos[i].starts.push(id);
        self.pos[end].ends.push(id);
        if self.pos[i].right.is_none_or(|j| self.nodes[j].end < end) {
            self.pos[i].right = Some(id)
        }
        if self.pos[end].left.is_none_or(|j| self.nodes[j].begin > i) {
            self.pos[end].left = Some(id)
        }
        id
    }
    fn insert(&mut self, i: usize, end: usize, id: usize) -> Result<()> {
        let data = self.model.lookup(id)?;
        for entry in data.split(|&x| x == 1) {
            let parts = if entry.is_empty() {
                vec![Reading::new("*")]
            } else {
                entry
                    .split(|&x| x == 2)
                    .map(Reading::decode)
                    .collect::<Result<_>>()?
            };
            self.add(i, end, parts, None);
        }
        Ok(())
    }
    fn dictionary(&mut self) -> Result<()> {
        let t = self.t;
        let mut i = 0;
        while i < self.last {
            let start = self.skip(i);
            if self.pos[i].valid {
                let mut end = start;
                for (len, id) in self
                    .model
                    .words
                    .prefixes(t.slice(start, self.last).as_bytes())
                {
                    let stop = t.offsets[start] + len;
                    while t.offsets[end] < stop {
                        end += 1
                    }
                    if t.offsets[end] == stop && self.pos[end].valid {
                        self.insert(i, end, id)?
                    }
                }
            }
            i = start + 1;
        }
        Ok(())
    }
    fn unknown(&mut self, i: usize, end: usize, allow: bool) -> Result<()> {
        let start = self.skip(i);
        let s = self.t.slice(start, end);
        for key in [
            s.chars().default_case_fold().collect::<String>(),
            s.nfkc().collect(),
        ] {
            if s != key
                && let Some((_, id)) = self
                    .model
                    .words
                    .prefixes(key.as_bytes())
                    .find(|&(len, _)| len == key.len())
            {
                return self.insert(i, end, id);
            }
        }
        if allow {
            if let Some(pron) = text::kana_reading(&self.t.cp[start..end]) {
                self.add(i, end, vec![Reading::new(&pron)], None);
            } else if !crate::foreign::populate(self, i, start, end) {
                self.add(i, end, vec![Reading::new("*")], None);
            }
        }
        Ok(())
    }
    fn fill_unknown(&mut self) -> Result<()> {
        let mut i = 0;
        while i < self.last {
            let start = i;
            let Some(end) = self.t.unknown(i) else {
                i += 1;
                continue;
            };
            i = end;
            let from = self.back(start);
            let longest = self.pos[from].right;
            if let Some(j) = longest {
                let e = self.nodes[j].end;
                if e >= end {
                    i = e;
                    continue;
                }
                if e + 2 == end
                    && self.pos[e]
                        .right
                        .is_some_and(|r| self.nodes[r].surface == "'s")
                {
                    continue;
                }
            }
            if !self.pos[from].valid
                || !self.pos[end].valid
                || self.pos[from]
                    .starts
                    .iter()
                    .chain(&self.pos[end].ends)
                    .any(|&j| self.nodes[j].kind.is_some())
            {
                continue;
            }
            let apostrophe = text::props(self.t.cp[start]) & 2 != 0
                && self.t.slice(start, end - 1).contains('\'');
            self.unknown(from, end, longest.is_none() || apostrophe)?
        }
        loop {
            let mut inserted = false;
            let mut pos = 0;
            while pos < self.last {
                let begin = self.skip(pos);
                let left = pos == 0 || !self.pos[pos].ends.is_empty();
                let right = !self.pos[pos].starts.is_empty();
                if self.pos[pos].valid {
                    if !left && right {
                        let mut from = pos;
                        while from > 0 {
                            from = self.back(from - 1);
                            if self.skip(from) < pos && self.pos[from].valid {
                                self.unknown(from, pos, true)?;
                                inserted = true;
                                break;
                            }
                        }
                    } else if left
                        && !right
                        && let Some(end) = (begin + 1..=self.last).find(|&j| self.pos[j].valid)
                    {
                        self.unknown(pos, end, true)?;
                        inserted = true
                    }
                }
                pos = begin + 1
            }
            if !inserted {
                break;
            }
        }
        Ok(())
    }
    fn remove(&mut self, j: usize) {
        let n = &self.nodes[j];
        let p = &mut self.pos[n.begin];
        p.starts.retain(|&id| id != j);
        if p.right == Some(j) {
            p.right = p
                .starts
                .iter()
                .copied()
                .min_by_key(|&id| std::cmp::Reverse(self.nodes[id].end))
        }
        let p = &mut self.pos[n.end];
        p.ends.retain(|&id| id != j);
        p.left = p
            .ends
            .iter()
            .copied()
            .min_by_key(|&id| std::cmp::Reverse(self.nodes[id].begin));
    }
    fn finish(&mut self) {
        let mut spans = Vec::new();
        for (i, p) in self.pos.iter().enumerate() {
            let start = spans.len();
            for &j in &p.starts {
                let n = &self.nodes[j];
                if n.kind.is_some() && !spans[start..].contains(&(i, n.end)) {
                    spans.push((i, n.end))
                }
            }
        }
        for &(b, e) in &spans {
            for i in b..e {
                for j in self.pos[i].starts.clone() {
                    let n = &self.nodes[j];
                    if n.end <= e && (n.marked || n.pron == "*") {
                        self.remove(j)
                    }
                }
            }
        }
        for (b, e) in spans {
            for i in (b..e).chain((b..e).rev()) {
                for j in self.pos[i].starts.clone() {
                    let n = &self.nodes[j];
                    if n.end <= e
                        && (i != b || n.end != e)
                        && ((i > 0 && self.pos[i].ends.is_empty())
                            || (n.end != self.last
                                && !self.pos[n.end]
                                    .starts
                                    .iter()
                                    .any(|&k| self.nodes[k].connected(j))))
                    {
                        self.remove(j)
                    }
                }
            }
        }
    }
    pub fn populate(&mut self) -> Result<()> {
        crate::url::mark(self);
        self.dictionary()?;
        crate::numbers::populate(self)?;
        for i in 1..self.last {
            if self.t.cp[i] != '々' {
                continue;
            }
            for j in self.pos[i].ends.clone() {
                let n = &self.nodes[j];
                if n.begin != i - 1 || n.parts.len() != 1 || special(&n.pron) {
                    continue;
                }
                let mut parts = n.parts.clone();
                parts[0].spelling = "々".into();
                let id = self.add(i, i + 1, parts, None);
                self.nodes[id].constrain(j)
            }
        }
        self.fill_unknown()?;
        self.finish();
        crate::counter::apply(self)
    }
    pub fn best(&mut self) -> Result<Vec<&Node>> {
        if self.last == 0 {
            return Ok(vec![]);
        }
        let ambiguous = crate::features::prepare(self);
        let mut scores = vec![(f32::NEG_INFINITY, None); self.nodes.len()];
        for pos in &self.pos {
            for &j in &pos.ends {
                let n = &self.nodes[j];
                let score = if ambiguous[n.begin] {
                    crate::features::score(self, n)
                } else {
                    0.
                };
                if n.begin == 0 {
                    scores[j] = (score, None)
                }
                for &q in self.prev(n) {
                    let v = scores[q].0 + score;
                    if v > scores[j].0 {
                        scores[j] = (v, Some(q))
                    }
                }
            }
        }
        let mut best = f32::NEG_INFINITY;
        let mut cur = None;
        for &j in &self.pos[self.last].ends {
            if scores[j].0 > best {
                cur = Some(j);
                best = scores[j].0
            }
        }
        if cur.is_none() {
            return Err(Error::NoPath);
        }
        let mut path = vec![];
        while let Some(j) = cur {
            path.push(&self.nodes[j]);
            cur = scores[j].1
        }
        path.reverse();
        Ok(path)
    }
}
