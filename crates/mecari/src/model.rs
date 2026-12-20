// Ported to Rust from japanese_model_linear.fbs, japanese_lexicon.cc and foreign_to_kana.cc.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{
    Error::InvalidModel as Bad,
    Result,
    binary::{Index, Table, keys, packed, varint},
    trie::{Reverse, Trie},
};

/// Read-only Mecari dictionary, rules, and linear scorers.
pub struct Model {
    pub(crate) words: Trie,
    readings: Reverse,
    mapping: Vec<u32>,
    pub(crate) weights: Index,
    pub(crate) pitch: Option<Index>,
    pub(crate) salient: Trie,
    pub(crate) output: usize,
    pub(crate) counters: Vec<u8>,
    pub(crate) money: Vec<u8>,
    pub(crate) before: Trie,
    pub(crate) after: Trie,
    pub(crate) zones: Vec<u8>,
    pub(crate) zone_names: Trie,
    pub(crate) foreign: Option<Converter>,
}

pub(crate) struct Converter {
    pub trie: Trie,
    pub weights: Index,
    pub choices: Vec<Vec<String>>,
}
impl Converter {
    fn load(t: Table) -> Result<Self> {
        if t.num(0, 4)? != 1 {
            return Err(Bad);
        }
        let v = t.nested(2)?;
        let trie = Trie::load(v.bytes(0)?)?;
        let ids = v.bytes(1)?;
        let offsets = keys(v.bytes(2)?)?;
        if offsets.len() != trie.count + 1
            || offsets[0] != 0
            || offsets[trie.count] as usize != ids.len()
        {
            return Err(Bad);
        }
        let mut choices = Vec::new();
        for pair in offsets.windows(2) {
            let mut bytes = &ids[pair[0] as usize..pair[1] as usize];
            let mut row = vec![];
            while !bytes.is_empty() {
                let r = v.string(3, varint(&mut bytes)?)?;
                if r.is_empty() || r.len() > 7 || !r.is_ascii() {
                    return Err(Bad);
                }
                row.push(r.into())
            }
            choices.push(row)
        }
        Ok(Self {
            trie,
            weights: Index::load(t.nested(1)?)?,
            choices,
        })
    }
}

impl Model {
    /// Read an uncompressed MJLL or MJL0 model.
    pub fn load(path: impl AsRef<std::path::Path>) -> Result<Self> {
        Self::from_bytes(std::fs::read(path)?)
    }
    /// Build the search indexes once. The model can be shared via `Arc`.
    pub fn from_bytes(data: Vec<u8>) -> Result<Self> {
        let pitch = match data.get(4..8) {
            Some(b"MJLL") => true,
            Some(b"MJL0") => false,
            _ => return Err(Bad),
        };
        let root = Table::root(&data)?;
        let pop = root.nested(0)?;
        let output = pop.byte(6)? as usize;
        if output > 2 {
            return Err(Bad);
        }
        let dict = pop.nested(5)?;
        let words = Trie::load(dict.child(0)?.bytes(0)?)?;
        let lists = dict.child(1)?;
        let readings = Trie::load(lists.bytes(0)?)?;
        let map = lists.child(1)?;
        let width = map.shrunk_width()?;
        let bits = map.bytes(1)?;
        if !(1..=32).contains(&width)
            || words.count.checked_mul(width).ok_or(Bad)?.div_ceil(8) > bits.len()
        {
            return Err(Bad);
        }
        let mut mapping = Vec::with_capacity(words.count);
        for i in 0..words.count {
            let id = packed(bits, i, width);
            if id >= readings.count {
                return Err(Bad);
            }
            mapping.push(id as u32)
        }
        let score = root.nested(1)?;
        let config = score.child(0)?;
        if config.num(0, 4)? != 2 || config.num(2, 4)? != 3 {
            return Err(Bad);
        }
        let pitch = if pitch {
            let accent = root.nested(2)?;
            if accent.child(0)?.num(0, 4)? != 2 {
                return Err(Bad);
            }
            Some(Index::load(accent.child(1)?)?)
        } else {
            None
        };
        let money = pop.nested(3)?;
        let before = Trie::load(money.bytes(4)?)?;
        let after = Trie::load(money.bytes(2)?)?;
        if before.count != money.len(3)? || after.count != money.len(1)? {
            return Err(Bad);
        }
        let zones = pop.nested(4)?;
        let zone_names = Trie::load(zones.bytes(1)?)?;
        let rules = pop.nested(1)?;
        crate::validate::money(money)?;
        crate::validate::zones(zones, zone_names.count)?;
        crate::validate::counters(rules)?;
        Ok(Self {
            output,
            words,
            readings: readings.reverse(),
            mapping,
            weights: Index::load(score.child(1)?)?,
            pitch,
            salient: Trie::load(config.bytes(1)?)?,
            before,
            after,
            zone_names,
            counters: pop.bytes(1)?.into(),
            zones: pop.bytes(4)?.into(),
            money: pop.bytes(3)?.into(),
            foreign: if pop.has(7)? {
                Some(Converter::load(pop.nested(7)?)?)
            } else {
                None
            },
        })
    }
    pub(crate) fn lookup(&self, id: usize) -> Result<Vec<u8>> {
        self.readings.lookup(self.mapping[id] as usize)
    }
}
