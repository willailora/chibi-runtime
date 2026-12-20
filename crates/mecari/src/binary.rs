// Ported to Rust from feature_indexer.h, shrunk_array.fbs and japanese_model_linear.fbs.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{Error::InvalidModel as Bad, Result};

pub fn take<'a>(buf: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    let (a, b) = buf.split_at_checked(n).ok_or(Bad)?;
    *buf = b;
    Ok(a)
}

pub fn varint(buf: &mut &[u8]) -> Result<usize> {
    let mut n = 0;
    for shift in (0..=28).step_by(7) {
        let b = take(buf, 1)?[0];
        if shift == 28 && b > 15 {
            return Err(Bad);
        }
        n |= usize::from(b & 127) << shift;
        if b < 128 {
            return Ok(n);
        }
    }
    Err(Bad)
}

pub fn le<const N: usize>(data: &[u8], pos: usize) -> Result<[u8; N]> {
    data.get(pos..)
        .and_then(|s| s.first_chunk())
        .copied()
        .ok_or(Bad)
}

fn size(d: &[u8], p: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(le(d, p)?) as usize)
}

#[derive(Clone, Copy)]
pub struct Table<'a> {
    data: &'a [u8],
    pos: usize,
    vt: &'a [u8],
    len: usize,
}
impl<'a> Table<'a> {
    pub fn root(d: &'a [u8]) -> Result<Self> {
        Self::new(d, size(d, 0)?)
    }
    fn new(data: &'a [u8], pos: usize) -> Result<Self> {
        let back = i32::from_le_bytes(le(data, pos)?);
        let p = usize::try_from(pos as i64 - back as i64).map_err(|_| Bad)?;
        let v = data.get(p..).ok_or(Bad)?;
        let l = u16::from_le_bytes(le(v, 0)?) as usize;
        let len = u16::from_le_bytes(le(v, 2)?) as usize;
        if l < 4 || !l.is_multiple_of(2) || len < 4 || len > data.len() - pos {
            return Err(Bad);
        }
        Ok(Self {
            data,
            pos,
            vt: v.get(..l).ok_or(Bad)?,
            len,
        })
    }
    fn field(self, i: usize, w: usize) -> Result<Option<usize>> {
        let k = 4 + i * 2;
        if k >= self.vt.len() {
            return Ok(None);
        }
        let off = u16::from_le_bytes(le(self.vt, k)?) as usize;
        if off == 0 {
            return Ok(None);
        }
        if off < 4 || off + w > self.len {
            return Err(Bad);
        }
        Ok(Some(self.pos + off))
    }
    pub fn has(self, i: usize) -> Result<bool> {
        Ok(self.field(i, 1)?.is_some())
    }
    pub fn num(self, i: usize, w: usize) -> Result<usize> {
        let Some(p) = self.field(i, w)? else {
            return Ok(0);
        };
        let mut a = [0; 8];
        a.get_mut(..w)
            .ok_or(Bad)?
            .copy_from_slice(&self.data[p..p + w]);
        usize::try_from(u64::from_le_bytes(a)).map_err(|_| Bad)
    }
    pub fn shrunk_width(self) -> Result<usize> {
        let p = self.field(0, 16)?.ok_or(Bad)?;
        if u64::from_le_bytes(le(self.data, p + 8)?) != 0 {
            return Err(Bad);
        }
        self.num(0, 8)
    }
    pub fn byte(self, i: usize) -> Result<u8> {
        Ok(self.num(i, 1)? as u8)
    }
    fn indirect(self, p: usize) -> Result<usize> {
        let delta = size(self.data, p)?;
        if delta < 4 || delta > self.data.len() - p {
            return Err(Bad);
        }
        Ok(p + delta)
    }
    fn at(self, i: usize) -> Result<usize> {
        self.indirect(self.field(i, 4)?.ok_or(Bad)?)
    }
    pub fn child(self, i: usize) -> Result<Self> {
        Self::new(self.data, self.at(i)?)
    }
    fn values(self, p: usize, w: usize) -> Result<&'a [u8]> {
        let l = size(self.data, p)?.checked_mul(w).ok_or(Bad)?;
        self.data[p + 4..].get(..l).ok_or(Bad)
    }
    pub fn vec(self, i: usize, w: usize) -> Result<&'a [u8]> {
        self.values(self.at(i)?, w)
    }
    pub fn bytes(self, i: usize) -> Result<&'a [u8]> {
        self.vec(i, 1)
    }
    pub fn str(self, i: usize) -> Result<&'a str> {
        std::str::from_utf8(self.bytes(i)?).map_err(|_| Bad)
    }
    pub fn opt(self, i: usize) -> Result<&'a str> {
        if self.has(i)? { self.str(i) } else { Ok("") }
    }
    pub fn nested(self, i: usize) -> Result<Self> {
        Self::root(self.bytes(i)?)
    }
    pub fn len(self, i: usize) -> Result<usize> {
        if self.has(i)? {
            Ok(self.vec(i, 4)?.len() / 4)
        } else {
            Ok(0)
        }
    }
    fn slot(self, i: usize, j: usize) -> Result<usize> {
        if j >= self.len(i)? {
            return Err(Bad);
        }
        self.indirect(self.at(i)? + 4 + 4 * j)
    }
    pub fn element(self, i: usize, j: usize) -> Result<Self> {
        Self::new(self.data, self.slot(i, j)?)
    }
    pub fn string(self, i: usize, j: usize) -> Result<&'a str> {
        std::str::from_utf8(self.values(self.slot(i, j)?, 1)?).map_err(|_| Bad)
    }
    pub fn items(self, i: usize) -> Result<impl Iterator<Item = Result<Self>>> {
        Ok((0..self.len(i)?).map(move |j| self.element(i, j)))
    }
    pub fn find(self, i: usize, key: &str) -> Result<Option<Self>> {
        let (mut lo, mut hi) = (0, self.len(i)?);
        while lo < hi {
            let mid = (hi + lo) / 2;
            let item = self.element(i, mid)?;
            match item.str(0)?.cmp(key) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                _ => return Ok(Some(item)),
            }
        }
        Ok(None)
    }
}

pub fn bit(d: &[u8], i: usize) -> bool {
    d[i / 8] & (1 << (i % 8)) != 0
}

pub fn packed(d: &[u8], i: usize, width: usize) -> usize {
    let pos = i * width;
    let s = &d[pos / 8..];
    let a = if let Some(bytes) = s.first_chunk::<8>() {
        *bytes
    } else {
        let mut a = [0; 8];
        a[..s.len()].copy_from_slice(s);
        a
    };
    ((u64::from_le_bytes(a) >> (pos % 8)) & ((1 << width) - 1)) as usize
}

// The i-th one is at i + (key >> width). Ignore the optional select indexes.
pub fn keys(mut data: &[u8]) -> Result<Vec<u32>> {
    if !matches!(varint(&mut data)?, 2 | 3) {
        return Err(Bad);
    }
    varint(&mut data)?;
    let count = varint(&mut data)?;
    let max = varint(&mut data)? as u64;
    let width = varint(&mut data)?;
    if width > 32 {
        return Err(Bad);
    }
    let end = usize::try_from((max >> width) + count as u64).map_err(|_| Bad)?;
    let high = take(&mut data, end / 8 + 1)?;
    if count.checked_mul(width).ok_or(Bad)?.div_ceil(8) > data.len() {
        return Err(Bad);
    }
    let mut keys = Vec::new();
    let mut pos = 0;
    for i in 0..count {
        while pos < end && !bit(high, pos) {
            pos += 1
        }
        if pos >= end {
            return Err(Bad);
        }
        let key = (((pos - i) as u64) << width) | packed(data, i, width) as u64;
        if key > max || keys.last().is_some_and(|&v| v > key as u32) {
            return Err(Bad);
        }
        keys.push(key as u32);
        pos += 1;
    }
    Ok(keys)
}

// Each bucket fixes at least 16 high bits. Store only the low half of
// the fingerprint and keep quantized weights as indices into their codebook.
pub struct Index {
    buckets: Vec<u32>,
    shift: u32,
    low: Vec<u16>,
    weights: Vec<f32>,
    codes: Codes,
}
enum Codes {
    Direct,
    Eight(Vec<u8>),
    Sixteen(Vec<u16>),
}

impl Index {
    pub fn load(t: Table) -> Result<Self> {
        if t.byte(3)? != 0 {
            return Err(Bad);
        }
        let ids = keys(t.bytes(0)?)?;
        let w = t.child(2)?;
        let weights: Vec<_> = w
            .vec(0, 4)?
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(f32::from_le_bytes)
            .collect();
        if weights.iter().any(|x| !x.is_finite()) {
            return Err(Bad);
        }
        let codes = match t.byte(1)? {
            1 if weights.len() == ids.len() => Codes::Direct,
            2 => {
                let map = w.bytes(1)?;
                if map.len() != ids.len() || map.iter().any(|&x| x as usize >= weights.len()) {
                    return Err(Bad);
                }
                Codes::Eight(map.into())
            }
            3 => {
                let map = w.vec(1, 2)?;
                if map.len() / 2 != ids.len() {
                    return Err(Bad);
                }
                let mut codes = Vec::with_capacity(ids.len());
                for &pair in map.as_chunks::<2>().0 {
                    let x = u16::from_le_bytes(pair);
                    if x as usize >= weights.len() {
                        return Err(Bad);
                    }
                    codes.push(x)
                }
                Codes::Sixteen(codes)
            }
            _ => return Err(Bad),
        };
        let shift = (ids.len() as u32).leading_zeros().clamp(12, 16);
        let mut buckets = vec![0; (1usize << (32 - shift)) + 1];
        let mut low = Vec::with_capacity(ids.len());
        for key in ids {
            low.push(key as u16);
            buckets[(key >> shift) as usize + 1] += 1;
        }
        for i in 1..buckets.len() {
            buckets[i] += buckets[i - 1]
        }
        Ok(Self {
            buckets,
            shift,
            low,
            weights,
            codes,
        })
    }
    #[inline]
    pub fn weight(&self, s: &[u8]) -> f32 {
        let key = crate::hash::hash(s);
        let b = (key >> self.shift) as usize;
        for i in self.buckets[b] as usize..self.buckets[b + 1] as usize {
            let k = self.low[i];
            if k == key as u16 {
                let j = match &self.codes {
                    Codes::Direct => i,
                    Codes::Eight(codes) => codes[i] as usize,
                    Codes::Sixteen(codes) => codes[i] as usize,
                };
                return self.weights[j];
            }
            if k > key as u16 {
                break;
            }
        }
        0.
    }
}
