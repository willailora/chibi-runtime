// Ported to Rust from semiotic/url_matcher.cc.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{lattice::Lattice, spans::at, text::props};

fn url_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-._~:/?#[]@!$&'()*+,;=%".contains(c)
}
// MatchResult::next_pos() advances past the first mismatching character.
// AnyOf keeps the furthest failure. This affects later URL features even
// when the string at the starting position is not an address.
type Match = Result<usize, usize>;

fn expect(t: &[char], i: usize, test: impl FnOnce(char) -> bool) -> Match {
    match t.get(i) {
        Some(&c) if test(c) => Ok(i + 1),
        Some(_) => Err(i + 1),
        None => Err(i),
    }
}

fn ipv4(t: &[char], mut i: usize) -> Match {
    for k in 0..4 {
        if k != 0 {
            i = expect(t, i, |c| c == '.')?;
        }
        let first = at(t, i);
        i = expect(t, i, |c| c.is_ascii_digit())?;
        if at(t, i).is_ascii_digit() {
            let second = at(t, i);
            i += 1;
            let third = at(t, i);
            if third.is_ascii_digit()
                && (first == '1' || first == '2' && (second < '5' || second == '5' && third < '5'))
            {
                i += 1;
            }
        }
    }
    if at(t, i).is_ascii_digit() || at(t, i) == '.' && at(t, i + 1).is_ascii_digit() {
        Err(i)
    } else {
        Ok(i)
    }
}

fn hex(t: &[char], i: usize) -> Match {
    let mut j = expect(t, i, |c| c.is_ascii_hexdigit())?;
    while j < i + 4 && at(t, j).is_ascii_hexdigit() {
        j += 1;
    }
    Ok(j)
}

fn ipv6_end(t: &[char], i: usize) -> Match {
    if at(t, i) == ':' && (at(t, i + 1) == ':' || at(t, i + 1).is_ascii_hexdigit()) {
        Err(i)
    } else {
        Ok(i)
    }
}

fn ipv6_full(t: &[char], mut i: usize) -> Match {
    for _ in 0..7 {
        i = expect(t, hex(t, i)?, |c| c == ':')?;
    }
    ipv6_end(t, hex(t, i)?)
}

fn ipv6_tail(t: &[char], start: usize, count: usize) -> Match {
    let mut i = start;
    for _ in 0..count {
        let Ok(end) = hex(t, i) else { break };
        if at(t, end) != ':' {
            break;
        }
        i = end + 1;
    }
    ipv6_end(t, hex(t, i).unwrap_or(start))
}

fn ipv6_short(t: &[char], start: usize) -> Match {
    if t.get(start..start + 2) == Some(&[':', ':'])
        && let Ok(end) = ipv6_tail(t, start + 2, 7)
    {
        return Ok(end);
    }
    let mut i = start;
    let mut count = 0;
    while count < 6 {
        let pair = hex(t, i)
            .and_then(|j| expect(t, j, |c| c == ':'))
            .and_then(|j| if at(t, j) == ':' { Err(j) } else { Ok(j) });
        if count == 0 {
            i = pair?;
        } else if let Ok(j) = pair {
            i = j;
        } else {
            break;
        }
        count += 1;
    }
    i = hex(t, i)?;
    if t.get(i..i + 2) != Some(&[':', ':']) {
        // Eq("::") measures two bytes and maps the offset back to code points.
        let n = t[i..]
            .iter()
            .take(2)
            .scan(2usize, |left, c| {
                *left = left.checked_sub(c.len_utf8())?;
                Some(())
            })
            .count();
        return Err(i + n);
    }
    ipv6_tail(t, i + 2, 5usize.saturating_sub(count))
}

fn mac(t: &[char], mut i: usize) -> Match {
    for k in 0..17 {
        i = expect(t, i, |c| {
            if k % 3 == 2 {
                matches!(c, '-' | ':')
            } else {
                c.is_ascii_hexdigit()
            }
        })?;
    }
    Ok(i)
}

fn host(t: &[char], i: usize) -> Result<(usize, &'static str), usize> {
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
        return Ok((j, "URL_DOMAIN"));
    }
    let mut next = i;
    for matcher in [ipv4, ipv6_full, ipv6_short] {
        match matcher(t, i) {
            Ok(end) => return Ok((end, "URL_IP")),
            Err(end) => next = next.max(end),
        }
    }
    mac(t, i)
        .map(|end| (end, "URL_MAC"))
        .map_err(|end| next.max(end))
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
        if !scheme
            && j == i
            && let Err(next) = found
        {
            i = next.max(i + 1);
            continue;
        }
        j = end;
        if found.is_ok() && at(t, j) == ':' {
            let mut k = j + 1;
            while at(t, k).is_ascii_digit() {
                k += 1
            }
            if (2..=6).contains(&(k - j)) {
                j = k
            }
        }
        let port_end = j;
        if found.is_ok() && matches!(at(t, j), '/' | '?' | '#') {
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
