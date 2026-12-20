// Ported to Rust from japanese_lattice_populator.fbs, suffix_word_verbalizer_rules.fbs, japanese_monetary_data.fbs and time_zone_data.fbs.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{
    Error::InvalidModel as Bad,
    Result,
    binary::{Table, le},
};

// The analyzer keeps these nested buffers for indexed lookup. Walk the
// reachable tables now, including records not used by the first sentence.
pub fn money(t: Table) -> Result<()> {
    let n = t.len(0)?;
    t.num(5, 2)?;
    for currency in t.items(0)? {
        let c = currency?;
        c.str(0)?;
        if c.byte(1)? > 3 || c.byte(6)? > 1 {
            return Err(Bad);
        }
        for field in 2..=5 {
            for raw in c.opt(field)?.split_ascii_whitespace() {
                crate::money::parse(raw)?;
            }
        }
    }
    for field in [1, 3] {
        for record in t.vec(field, 4)?.as_chunks::<4>().0 {
            if u16::from_le_bytes(le(record, 0)?) as usize >= n || record[2] > 2 {
                return Err(Bad);
            }
        }
    }
    Ok(())
}
pub fn zones(t: Table, count: usize) -> Result<()> {
    if t.len(0)? != count {
        return Err(Bad);
    }
    for entry in t.items(0)? {
        let e = entry?;
        for j in 0..e.len(0)? {
            crate::money::parse(e.string(0, j)?)?;
        }
        for j in 0..e.len(1)? {
            e.string(1, j)?;
        }
    }
    Ok(())
}
fn replacements(t: Table) -> Result<()> {
    t.opt(0)?;
    t.opt(1)?;
    if t.byte(2)? > 1 {
        return Err(Bad);
    }
    Ok(())
}
fn matchers(t: Table, i: usize) -> Result<()> {
    for entry in t.items(i)? {
        let e = entry?;
        e.byte(0)?;
        if e.byte(1)? > 1 || e.byte(3)? > 2 {
            return Err(Bad);
        }
        e.opt(2)?;
        e.opt(4)?;
        e.byte(5)?;
    }
    Ok(())
}
fn strings(t: Table, i: usize) -> Result<()> {
    for j in 0..t.len(i)? {
        t.string(i, j)?;
    }
    Ok(())
}
pub fn counters(t: Table) -> Result<()> {
    for entry in t.child(0)?.items(0)? {
        let e = entry?;
        e.str(0)?;
        for item in e.items(1)? {
            let word = item?;
            word.str(0)?;
            word.opt(1)?;
            word.opt(2)?;
        }
    }
    let rules = t.child(1)?;
    for field in [0, 2] {
        let count = rules.len(field + 1)?;
        for item in rules.items(field)? {
            let e = item?;
            e.str(0)?;
            if e.num(1, 4)? >= count {
                return Err(Bad);
            }
        }
    }
    for rule in rules.items(1)? {
        let r = rule?;
        strings(r, 0)?;
        for entry in r.items(1)? {
            let e = entry?;
            e.opt(0)?;
            e.bytes(1)?;
            replacements(e.child(2)?)?;
        }
        for entry in r.items(2)? {
            let e = entry?;
            e.bytes(0)?;
            replacements(e.child(1)?)?;
        }
        for entry in r.items(3)? {
            let e = entry?;
            strings(e, 0)?;
            replacements(e.child(1)?)?;
        }
        if r.has(4)? {
            replacements(r.child(4)?.child(0)?)?
        }
    }
    for rule in rules.items(3)? {
        matchers(rule?, 0)?
    }
    for rule in rules.items(4)? {
        let r = rule?;
        if r.byte(0)? > 12 {
            return Err(Bad);
        }
        matchers(r, 1)?
    }
    Ok(())
}
