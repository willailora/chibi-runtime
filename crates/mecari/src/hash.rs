// Ported to Rust from feature_indexer.h and FarmHash 1.1 (farmhash.cc, farmhashmk::Hash32).
// Copyright 2026 Google LLC, Apache-2.0.

// FarmHash copyright 2014 Google, Inc. See NOTICE.
use std::num::Wrapping as W;
const C1: W<u32> = W(0xcc9e2d51);
const C2: W<u32> = W(0x1b873593);
fn rot(x: W<u32>, r: u32) -> W<u32> {
    W(x.0.rotate_right(r))
}
fn step(x: W<u32>) -> W<u32> {
    rot(x, 19) * W(5) + W(0xe6546b64)
}
fn mur(a: W<u32>, h: W<u32>) -> W<u32> {
    step(h ^ (rot(a * C1, 17) * C2))
}
fn mix(x: W<u32>) -> u32 {
    let a = (x ^ (x >> 16)) * W(0x85ebca6b);
    let b = (a ^ (a >> 13)) * W(0xc2b2ae35);
    (b ^ (b >> 16)).0
}
pub fn hash(s: &[u8]) -> u32 {
    let n = s.len();
    let len = W(n as u32);
    let read = |i: usize| W(u32::from_le_bytes(s[i..i + 4].try_into().unwrap()));
    if n <= 4 {
        let (mut b, mut c) = (W(0), W(9));
        for &x in s {
            b = b * C1 + W(x as i8 as u32);
            c ^= b
        }
        return mix(mur(b, mur(len, c)));
    }
    if n <= 12 {
        let a = len + read(0);
        let b = len * W(5) + read(n - 4);
        let c = W(9) + read((n / 2) & 4);
        return mix(mur(c, mur(b, mur(a, len * W(5)))));
    }
    if n <= 24 {
        let d = read(n / 2);
        let f = read(n - 4);
        let c = read(n - 8);
        let mut a = rot(read(n / 2 - 4), 12) + f;
        let mut h = mur(c, d * C1 + len) + a;
        a = rot(a, 3) + c;
        h = mur(read(0), h) + a;
        a = rot(a + f, 12) + d;
        return mix(mur(read(4), h) + a);
    }
    let mut g = len * C1;
    let mut f = rot(g + rot(read(n - 20) * C1, 17) * C2, 19) + W(113);
    let mut h = mur(read(n - 16), mur(read(n - 4), len));
    g = mur(read(n - 12), mur(read(n - 8), g));
    for i in (0..n - 20).step_by(20) {
        let (a, b, c, d, e) = (
            read(i),
            read(i + 4),
            read(i + 8),
            read(i + 12),
            read(i + 16),
        );
        h = mur(d, h + a) + e;
        g = mur(c, g + b) + a;
        f = mur(b + e * C1, f + c) + d;
        f += g;
        g += f;
    }
    for x in [g, f] {
        let y = rot(rot(x, 11) * C1, 17) * C1;
        h = rot(step(h + y), 17) * C1;
    }
    h.0
}
