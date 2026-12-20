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

// Elias-Fano: the i-th one is at i + (key >> width). Decode directly
// into the destination index rather than materializing all fingerprints.
struct Keys<'a> {
    count: usize,
    max: u64,
    width: usize,
    end: usize,
    high: &'a [u8],
    low: &'a [u8],
}
impl<'a> Keys<'a> {
    fn read(mut data: &'a [u8]) -> Result<Self> {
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
        Ok(Self {
            count,
            max,
            width,
            end,
            high,
            low: data,
        })
    }
    fn decode(&self, mut push: impl FnMut(u32)) -> Result<()> {
        let mut i = 0;
        let mut prev = 0;
        for (block, chunk) in self.high.chunks(8).enumerate() {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            let mut bits = u64::from_le_bytes(word);
            while bits != 0 && i < self.count {
                let pos = block * 64 + bits.trailing_zeros() as usize;
                if pos >= self.end {
                    return Err(Bad);
                }
                let key =
                    (((pos - i) as u64) << self.width) | packed(self.low, i, self.width) as u64;
                if key > self.max || key < prev {
                    return Err(Bad);
                }
                push(key as u32);
                prev = key;
                i += 1;
                bits &= bits - 1;
            }
        }
        if i != self.count {
            return Err(Bad);
        }
        Ok(())
    }
}

pub fn keys(data: &[u8]) -> Result<Vec<u32>> {
    let ids = Keys::read(data)?;
    let mut keys = Vec::with_capacity(ids.count);
    ids.decode(|k| keys.push(k))?;
    Ok(keys)
}

// Each high half of a fingerprint has 16 sorted runs, indexed by the
// next nibble. Saturated offsets share a longer scan up to the next bucket.
#[derive(Clone, Default)]
struct Bucket {
    base: u32,
    ends: [u8; 16],
}
impl Bucket {
    fn slot(key: u32) -> usize {
        ((key >> 12) & 15) as usize
    }

    fn range(buckets: &[Self], key: u32) -> std::ops::Range<usize> {
        let i = (key >> 16) as usize;
        let bucket = &buckets[i];
        let slot = Self::slot(key);
        let base = bucket.base as usize;
        let start = if slot == 0 {
            base
        } else {
            base + bucket.ends[slot - 1] as usize
        };
        let end = match bucket.ends[slot] {
            u8::MAX => buckets[i + 1].base as usize,
            offset => base + offset as usize,
        };
        start..end
    }
}

pub struct Index {
    buckets: Vec<Bucket>,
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
        let ids = Keys::read(t.bytes(0)?)?;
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
            1 if weights.len() == ids.count => Codes::Direct,
            2 => {
                let map = w.bytes(1)?;
                if map.len() != ids.count || map.iter().any(|&x| x as usize >= weights.len()) {
                    return Err(Bad);
                }
                Codes::Eight(map.into())
            }
            3 => {
                let map = w.vec(1, 2)?;
                if map.len() / 2 != ids.count {
                    return Err(Bad);
                }
                let mut codes = Vec::with_capacity(ids.count);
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
        let mut buckets = vec![Bucket::default(); (1 << 16) + 1];
        let mut low = Vec::with_capacity(ids.count);
        ids.decode(|key| {
            low.push(key as u16);
            let bucket = &mut buckets[(key >> 16) as usize];
            bucket.base += 1;
            let n = &mut bucket.ends[Bucket::slot(key)];
            *n = n.saturating_add(1);
        })?;
        let mut base = 0;
        for bucket in &mut buckets {
            let count = bucket.base;
            bucket.base = base;
            base += count;
            for i in 1..16 {
                bucket.ends[i] = bucket.ends[i].saturating_add(bucket.ends[i - 1]);
            }
        }
        Ok(Self {
            buckets,
            low,
            weights,
            codes,
        })
    }
    #[inline]
    pub fn weight(&self, s: &[u8]) -> f32 {
        let key = crate::hash::hash(s);
        for i in Bucket::range(&self.buckets, key) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elias_fano_boundaries() {
        assert_eq!(keys(&[3, 3, 3, 7, 1, 0x25, 6]).unwrap(), [0, 3, 7]);
        // The 64th one ends one machine word and the next begins another.
        let mut data = vec![3, 3, 65, 0, 0];
        data.extend([0xff; 8]);
        data.push(1);
        assert_eq!(keys(&data).unwrap(), [0; 65]);
        for bytes in [
            &[3, 3, 3, 7, 1, 0x25][..], // truncated low bits
            &[3, 3, 3, 7, 1, 0x05, 6],  // missing terminal one
            &[3, 3, 3, 7, 1, 0x43, 6],  // one past the limit
            &[3, 3, 3, 7, 1, 0x23, 5],  // decreasing keys
        ] {
            assert!(matches!(keys(bytes), Err(Bad)));
        }
    }

    #[test]
    fn dense_bucket_keeps_all_candidates() {
        let mut buckets = [Bucket::default(), Bucket::default()];
        buckets[0].ends = [255; 16];
        buckets[0].ends[0] = 100;
        buckets[1].base = 400;
        for (key, expected) in [(0, 0..100), (0x1000, 100..400), (0xffff, 255..400)] {
            assert_eq!(Bucket::range(&buckets, key), expected);
        }
    }
}
