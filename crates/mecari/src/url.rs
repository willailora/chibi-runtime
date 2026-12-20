// Ported to Rust from semiotic/url_matcher.cc.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{lattice::Lattice, spans::at, text::props};

fn url_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-._~:/?#[]@!$&'()*+,;=%".contains(c)
}
fn host(t: &[char], i: usize) -> Option<(usize, &'static str)> {
    let mut j = i;
    while j < t.len() {
        if props(t[j]) & 2 == 0 && !matches!(t[j], '_' | '-') {
            break;
        }
        while j < t.len() && (props(t[j]) & 2 != 0 || matches!(t[j], '_' | '-')) {
            j += 1
        }
        if at(t, j) != '.' || props(at(t, j + 1)) & 2 == 0 && !matches!(at(t, j + 1), '_' | '-') {
            break;
        }
        j += 1
    }
    if j > i {
        return Some((j, "URL_DOMAIN"));
    }
    let mut p = i;
    for k in 0..4 {
        let start = p;
        while at(t, p).is_ascii_digit() && p - start < 3 {
            p += 1
        }
        let v = t[start..p].iter().collect::<String>().parse::<u16>();
        if p == start || v.map_or(true, |x| x > 254) || p - start == 3 && t[start] == '0' {
            break;
        }
        if k == 3 {
            if !at(t, p).is_ascii_digit() && !(at(t, p) == '.' && at(t, p + 1).is_ascii_digit()) {
                return Some((p, "URL_IP"));
            }
            break;
        }
        if at(t, p) != '.' {
            break;
        }
        p += 1
    }
    let seq: String = t[i..]
        .iter()
        .take(39)
        .take_while(|c| c.is_ascii_hexdigit() || **c == ':')
        .collect();
    if seq.contains(':') {
        for k in (2..=seq.len()).rev() {
            if seq[..k].parse::<std::net::Ipv6Addr>().is_ok()
                && !(at(t, i + k) == ':'
                    && (at(t, i + k + 1) == ':' || at(t, i + k + 1).is_ascii_hexdigit()))
            {
                return Some((i + k, "URL_IP"));
            }
        }
    }
    if i + 17 <= t.len()
        && (0..17).all(|k| {
            if k % 3 == 2 {
                matches!(t[i + k], '-' | ':')
            } else {
                t[i + k].is_ascii_hexdigit()
            }
        })
    {
        return Some((i + 17, "URL_MAC"));
    }
    None
}
pub fn mark(l: &mut Lattice) {
    let t = &l.t.cp[..l.last];
    let mut i = 0;
    while i < t.len() {
        if !t[i].is_ascii_alphanumeric() && t[i] != ':' {
            i += 1;
            continue;
        }
        let mut j = i;
        while at(t, j).is_ascii_alphabetic() {
            j += 1
        }
        let scheme = j - i <= 12 && t.get(j..j + 3) == Some(&[':', '/', '/']);
        if scheme {
            j += 3
        } else {
            j = i
        }
        let scheme_end = j;
        if at(t, j).is_ascii_alphanumeric() {
            let mut k = j + 1;
            while at(t, k).is_ascii_alphanumeric() || "_-.+~".contains(at(t, k)) {
                k += 1
            }
            if at(t, k) == '@'
                && (t[k - 1].is_ascii_alphanumeric() || matches!(t[k - 1], '_' | '-'))
            {
                j = k + 1
            }
        }
        let host_start = j;
        let found = host(t, j);
        let (end, kind) = found.unwrap_or((j, ""));
        if !scheme && kind == "URL_DOMAIN" {
            let s = l.t.slice(j, end);
            let Some((_, tld)) = s.rsplit_once('.') else {
                i += 1;
                while at(t, i).is_ascii_alphanumeric() {
                    i += 1
                }
                continue;
            };
            let upper = tld.starts_with(|c: char| c.is_ascii_uppercase());
            if !include_str!("data/tlds.txt").lines().any(|x| {
                if upper {
                    x.eq_ignore_ascii_case(tld) && !tld.bytes().any(|b| b.is_ascii_lowercase())
                } else {
                    x == tld
                }
            }) {
                i = end;
                continue;
            }
        }
        if !scheme && found.is_none() && j == i {
            i += 1;
            while at(t, i).is_ascii_alphanumeric() {
                i += 1
            }
            continue;
        }
        j = end;
        if found.is_some() && at(t, j) == ':' {
            let mut k = j + 1;
            while at(t, k).is_ascii_digit() {
                k += 1
            }
            if (2..=6).contains(&(k - j)) {
                j = k
            }
        }
        let port_end = j;
        if found.is_some() && matches!(at(t, j), '/' | '?' | '#') {
            j += 1;
            while url_char(at(t, j)) && !(at(t, j) == '.' && !url_char(at(t, j + 1))) {
                j += 1
            }
        }
        for (b, e, label) in [
            (i, scheme_end, "URL_SCHEME"),
            (scheme_end, host_start, "URL_USER"),
            (host_start, end, kind),
            (end, port_end, "URL_PORT"),
            (port_end, j, "URL_PATH_QUERY_FRAGMENT"),
        ] {
            for p in &mut l.pos[b..e] {
                p.url = label
            }
        }
        i = j.max(i + 1);
    }
}
