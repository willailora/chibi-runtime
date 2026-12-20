// Ported to Rust from hamlex/trie.h and trie_map.h (MARISA LOUDS).
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{
    Error::InvalidModel as Bad,
    Result,
    binary::{bit, le, packed, take},
};

fn vector<'a>(input: &mut &'a [u8]) -> Result<&'a [u8]> {
    let n = usize::try_from(u64::from_le_bytes(le(take(input, 8)?, 0)?)).map_err(|_| Bad)?;
    let bytes = take(input, n)?;
    take(input, n.wrapping_neg() & 7)?;
    Ok(bytes)
}
struct Bits<'a> {
    data: &'a [u8],
    len: usize,
    ones: usize,
}
impl<'a> Bits<'a> {
    fn read(input: &mut &'a [u8]) -> Result<Self> {
        let data = vector(input)?;
        let meta = take(input, 8)?;
        let len = u32::from_le_bytes(le(meta, 0)?) as usize;
        let ones = u32::from_le_bytes(le(meta, 4)?) as usize;
        if len.div_ceil(8) > data.len() || ones > len {
            return Err(Bad);
        }
        for _ in 0..3 {
            vector(input)?;
        }
        Ok(Self { data, len, ones })
    }
    fn has(&self, i: usize) -> bool {
        i < self.len && bit(self.data, i)
    }
}

struct Edge {
    start: u32,
    first: u32,
    id: u32,
}
pub struct Trie {
    edges: Vec<Edge>,
    labels: Vec<u8>,
    pub count: usize,
}
impl Trie {
    pub fn load(mut data: &[u8]) -> Result<Self> {
        if take(&mut data, 16)? != b"We love Marisa.\0" {
            return Err(Bad);
        }
        Self::read(&mut data, 0)
    }
    fn read(data: &mut &[u8], depth: u8) -> Result<Self> {
        if depth >= 16 {
            return Err(Bad);
        }
        let louds = Bits::read(data)?;
        let terms = Bits::read(data)?;
        let links = Bits::read(data)?;
        let base = vector(data)?;
        let extras = vector(data)?;
        let meta = take(data, 16)?;
        let width = u32::from_le_bytes(le(meta, 0)?) as usize;
        let n = base.len();
        if width > 24
            || links.ones.checked_mul(width).ok_or(Bad)?.div_ceil(8) > extras.len()
            || n == 0
            || n != links.len
            || n != louds.ones
            || !louds.has(0)
            || louds.has(1)
            || louds.len / 2 < n
            || (terms.len != 0 && terms.len < n)
        {
            return Err(Bad);
        }
        let tail = vector(data)?;
        let ends = Bits::read(data)?;
        let child = if links.ones > 0 && tail.is_empty() {
            Some(Self::read(data, depth + 1)?)
        } else {
            None
        };
        vector(data)?;
        take(data, 8)?;
        let mut edges = Vec::with_capacity(n + 1);
        let mut labels = Vec::with_capacity(n);
        let (mut p, mut first, mut link, mut count) = (2, 1, 0, 0);
        for (i, &b) in base.iter().enumerate() {
            if first <= i || first > n || p >= louds.len {
                return Err(Bad);
            }
            let id = if terms.has(i) {
                count += 1;
                count - 1
            } else {
                u32::MAX
            };
            edges.push(Edge {
                start: labels.len() as u32,
                first: first as u32,
                id,
            });
            while louds.has(p) {
                p += 1;
                first += 1
            }
            p += 1;
            if !links.has(i) {
                labels.push(b);
                continue;
            }
            if link >= links.ones {
                return Err(Bad);
            }
            let mut j = (packed(extras, link, width) << 8) | b as usize;
            link += 1;
            // In a nested trie the stored path runs back towards the root.
            if let Some(sub) = &child {
                while j > 0 {
                    if j >= sub.edges.len() - 1 {
                        return Err(Bad);
                    }
                    labels.extend_from_slice(sub.label(j));
                    j = sub.edges[j].first as usize;
                    if labels.len() > 512 << 20 {
                        return Err(Bad);
                    }
                }
            } else {
                loop {
                    let x = *tail.get(j).ok_or(Bad)?;
                    if ends.len == 0 && x == 0 {
                        break;
                    }
                    labels.push(x);
                    if ends.has(j) {
                        break;
                    }
                    j += 1;
                }
            }
            if labels.len() == edges[i].start as usize || labels.len() > 512 << 20 {
                return Err(Bad);
            }
        }
        if first != n || link != links.ones || count as usize != terms.ones {
            return Err(Bad);
        }
        edges.push(Edge {
            start: labels.len() as u32,
            first: n as u32,
            id: u32::MAX,
        });
        let mut result = Self {
            edges,
            labels,
            count: terms.ones,
        };
        if depth > 0 {
            result.invert()
        }
        Ok(result)
    }
    fn label(&self, i: usize) -> &[u8] {
        &self.labels[self.edges[i].start as usize..self.edges[i + 1].start as usize]
    }
    fn invert(&mut self) {
        let mut last = self.edges.len() - 1;
        for i in (0..last).rev() {
            let first = self.edges[i].first as usize;
            for child in &mut self.edges[first..last] {
                child.first = i as u32
            }
            last = first;
        }
    }
    pub fn reverse(mut self) -> Reverse {
        self.invert();
        let nodes = self
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.id != u32::MAX)
            .map(|(i, _)| i as u32)
            .collect();
        Reverse { trie: self, nodes }
    }
    pub fn prefixes<'a>(&'a self, input: &'a [u8]) -> impl Iterator<Item = (usize, usize)> + 'a {
        let (mut node, mut pos) = (0, 0);
        std::iter::from_fn(move || {
            while pos < input.len() {
                let children = self.edges[node].first..self.edges[node + 1].first;
                node = children
                    .into_iter()
                    .map(|i| i as usize)
                    .find(|&i| input[pos..].starts_with(self.label(i)))?;
                pos += self.label(node).len();
                let id = self.edges[node].id;
                if id != u32::MAX {
                    return Some((pos, id as usize));
                }
            }
            None
        })
    }
}
pub struct Reverse {
    trie: Trie,
    nodes: Vec<u32>,
}
impl Reverse {
    pub fn lookup(&self, id: usize) -> Result<Vec<u8>> {
        let mut j = *self.nodes.get(id).ok_or(Bad)? as usize;
        let mut bytes = vec![];
        while j != 0 {
            bytes.extend(self.trie.label(j).iter().rev());
            j = self.trie.edges[j].first as usize;
        }
        bytes.reverse();
        Ok(bytes)
    }
}
