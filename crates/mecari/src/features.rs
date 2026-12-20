// Ported to Rust from japanese_feature_extractor.h, japanese_text_analysis.cc and text_lattice.h.
// Copyright 2026 Google LLC, Apache-2.0.

use crate::{
    binary::Index,
    lattice::{Lattice, Node, Sandhi},
    text::letter,
};

pub fn prepare(l: &mut Lattice) -> Vec<bool> {
    let mut reachable = vec![false; l.nodes.len()];
    for (i, p) in l.pos.iter().enumerate() {
        for &j in &p.starts {
            reachable[j] = i == 0
                || p.ends
                    .iter()
                    .any(|&k| reachable[k] && l.nodes[j].connected(k))
        }
    }
    for p in l.pos.iter().rev() {
        for &j in &p.starts {
            let e = l.nodes[j].end;
            if reachable[j] && e != l.last {
                reachable[j] = l.pos[e]
                    .starts
                    .iter()
                    .any(|&k| reachable[k] && l.nodes[k].connected(j))
            }
        }
    }
    let mut frontier = 0;
    let mut ambiguous = false;
    let mut flags = Vec::new();
    for (i, p) in l.pos.iter().enumerate() {
        let mut cut = i == frontier;
        let mut count = 0;
        for &j in &p.starts {
            if !reachable[j] {
                continue;
            }
            count += 1;
            let n = &l.nodes[j];
            frontier = frontier.max(n.end);
            if cut && p.ends.iter().any(|&k| !n.connected(k)) {
                cut = false
            }
        }
        if cut {
            ambiguous = count > 1
        }
        flags.push(ambiguous)
    }
    if !flags.contains(&true) {
        return flags;
    }
    let mut prev = None;
    let t = l.t;
    for i in 0..l.last {
        l.pos[i].prev_letter = prev;
        if letter(t.cats[i]) {
            prev = Some(i)
        }
        let s = t.slice(i, l.last);
        for (len, _) in l.model.salient.prefixes(s.as_bytes()) {
            if let Some(word) = s.get(..len) {
                if let Some((_, v)) = l.indicators.iter_mut().find(|(w, _)| *w == word) {
                    v.push(i)
                } else {
                    l.indicators.push((word, vec![i]))
                }
            }
        }
    }
    let mut next = None;
    for i in (0..l.last).rev() {
        if letter(t.cats[i]) {
            next = Some(i)
        }
        l.pos[i].next_letter = next
    }
    flags
}

struct Features<'a> {
    index: &'a Index,
    sum: f32,
    key: String,
}
impl Features<'_> {
    fn add(&mut self, w: f32, pieces: &[&str]) {
        self.key.clear();
        self.key.extend(pieces.iter().copied());
        self.sum += w * self.index.weight(self.key.as_bytes())
    }
    fn foreign(&mut self, n: &Node, url: &str) {
        let Some(k) = n.foreign else { return };
        self.add(1., &[k]);
        if !url.is_empty() {
            self.add(0.5, &[k, ":", url])
        }
        let (mut count, mut run, mut longest) = ([0usize; 2], [0usize; 2], [0usize; 2]);
        for b in n.surface.bytes() {
            if !b.is_ascii() {
                run = [0; 2];
                continue;
            }
            let i = usize::from(b"AEIOUY".contains(&b.to_ascii_uppercase()));
            count[i] += 1;
            run[1 - i] = 0;
            run[i] += 1;
            longest[i] = longest[i].max(run[i])
        }
        let buckets = ["0", "1", "2", "3", "4", "5", "6+"];
        if longest[0] != 0 {
            self.add(
                1.,
                &[
                    k,
                    ":MAX_CONSECUTIVE_CONSONANTS:",
                    if longest[0] >= 4 {
                        ">=4"
                    } else {
                        buckets[longest[0]]
                    },
                ],
            )
        }
        if longest[1] != 0 {
            self.add(
                1.,
                &[
                    k,
                    ":MAX_CONSECUTIVE_VOWELS:",
                    if longest[1] >= 3 {
                        ">=3"
                    } else {
                        buckets[longest[1]]
                    },
                ],
            )
        }
        let a = count[0].min(count[1]);
        let b = count[0].max(count[1]);
        if b > 0 {
            let ratio = if count[1] == 0 {
                "0"
            } else if count[0] == 0 {
                "inf"
            } else if a == b {
                "1"
            } else if a * 6 <= b {
                "(0, 1/6]"
            } else if a * 5 <= b {
                "(1/6, 1/5]"
            } else if a * 4 <= b {
                "(1/5, 1/4]"
            } else if a * 3 <= b {
                "(1/4, 1/3]"
            } else if a * 2 <= b {
                "(1/3, 1/2]"
            } else if a * 3 <= b * 2 {
                "(1/2, 2/3]"
            } else if a * 4 <= b * 3 {
                "(2/3, 3/4]"
            } else if a * 5 <= b * 4 {
                "(3/4, 4/5]"
            } else if a * 6 <= b * 5 {
                "(4/5, 5/6]"
            } else {
                "(5/6, 1]"
            };
            self.add(
                1.,
                &[
                    k,
                    ":VOWEL_TO_CONSONANT_RATIO:",
                    if a > 0 && count[1] > count[0] {
                        "1 + "
                    } else {
                        ""
                    },
                    ratio,
                ],
            )
        }
        self.add(1., &[k, ":LEN", buckets[n.surface.len().min(6)]])
    }
    fn salient(&mut self, l: &Lattice, n: &Node, id: &str) {
        for (word, positions) in &l.indicators {
            let i = positions.partition_point(|&x| x < n.start);
            if positions.get(i) == Some(&n.start) || (i > 0 && n.start - positions[i - 1] <= 32) {
                self.add(1., &["SALIENT:>=-32:", word, ":", id])
            }
            if i < positions.len() && positions[i] - n.start <= 16 {
                self.add(1., &["SALIENT:<=16:", word, ":", id])
            }
        }
    }
    fn context(&mut self, l: &Lattice, n: &Node, id: &str) {
        let left = |i: usize| l.pos[i].left.map(|j| &l.nodes[j]);
        let right = |i: usize| l.pos[i].right.map(|j| &l.nodes[j]);
        let (a, b) = (left(n.begin), right(n.end));
        for (v, w, c) in [(a, "W-1:", "C-1:"), (b, "W+1:", "C+1:")] {
            if let Some(x) = v {
                self.add(0.5, &[w, id, "/", x.identity()]);
                self.add(0.5, &[c, id, "/", l.t.cats(x.begin, x.end)])
            }
        }
        if let Some(x) = a
            && let Some(y) = left(x.begin)
        {
            self.add(0.5, &["W2-1:", id, "/", y.identity(), "/", x.identity()])
        }
        if let Some(x) = b
            && let Some(y) = right(x.end)
        {
            self.add(0.5, &["W2+1:", id, "/", x.identity(), "/", y.identity()]);
            if let Some(z) = right(y.end) {
                self.add(
                    0.5,
                    &[
                        "W3+1:",
                        id,
                        "/",
                        x.identity(),
                        "/",
                        y.identity(),
                        "/",
                        z.identity(),
                    ],
                )
            }
        }
        if let (Some(x), Some(y)) = (a, b) {
            self.add(0.5, &["W2+0:", id, "/", x.identity(), "/", y.identity()])
        }
    }
}
fn kind(n: &Node) -> Option<&'static str> {
    if n.kind == Some("INTEGER")
        && n.end == n.start + 1
        && n.surface
            .chars()
            .next()
            .and_then(crate::numbers::digit)
            .is_some()
    {
        Some("INTEGER_OR_DIGIT")
    } else {
        n.kind
    }
}
pub fn score(l: &Lattice, n: &Node) -> f32 {
    let mut f = Features {
        index: &l.model.weights,
        sum: 0.,
        key: String::with_capacity(100),
    };
    let t = l.t;
    let s = n.surface.as_str();
    let p = n.spaced.as_str();
    let len = n.len();
    f.add(1., &["W:", s]);
    f.add(1., &["C:", t.cats(n.begin, n.end)]);
    f.add(1., &["WL:", &len.to_string()]);
    f.add((len as f32).sqrt(), &["SQL"]);
    f.add(len as f32 * 0.5, &["LL"]);
    if n.parts.len() == 1 || n.kind.is_none() {
        f.add(1., &["R:", p]);
        f.add(1., &["WR:", s, "/", p]);
        let plen = p.len() as f64 / 3.;
        f.add(plen.sqrt() as f32, &["SQRL"]);
        f.add((plen * 0.5) as f32, &["LRL"])
    }
    for (at, a, b) in [(n.begin, "BSS", "BCS"), (n.end, "ESS", "ECS")] {
        if at < 2 {
            continue;
        }
        for i in at - 2..=at {
            for d in 1..=3 {
                if i + d >= l.last {
                    break;
                }
                let x = ["0_", "-1_", "-2_"][at - i];
                let y = ["1:", "2:", "3:"][d - 1];
                f.add(0.1, &[a, x, y, t.slice(i, i + d)]);
                f.add(0.1, &[b, x, y, t.cats(i, i + d)])
            }
        }
    }
    let url = l.pos[n.start].url;
    if let Some(k) = kind(n) {
        let id = format!("{s}+{k}");
        f.context(l, n, k);
        f.context(l, n, &id);
        if n.sandhi == Sandhi::Number {
            f.context(l, n, &format!("{k}+S"));
            f.context(l, n, &format!("{id}+S"))
        }
        if !url.is_empty() {
            f.context(l, n, &format!("{k}+{url}"));
            f.context(l, n, &format!("{id}+{url}"))
        }
    } else if !p.is_empty() {
        f.context(l, n, &format!("{s}+{p}"))
    } else {
        f.context(l, n, s)
    }
    if !p.is_empty() && !url.is_empty() {
        f.add(0.5, &[s, "/", p, ":", url])
    }
    if let Some(k) = kind(n) {
        f.add(1., &["S:", k]);
        if !url.is_empty() {
            f.add(0.5, &[k, ":", url])
        }
        f.salient(l, n, k)
    }
    let before = |i: usize| t.slice(i.saturating_sub(1), i);
    let after = |i: usize| t.slice(i, l.last.min(i + 1));
    let right = after(n.end);
    if n.sandhi == Sandhi::Number {
        let last = &n.parts.last().unwrap().pron;
        let left = before(n.begin);
        f.add(1., &["CNT_S_NUM"]);
        f.add(1., &["CNT_S_NUM_S:", s]);
        f.add(1., &["CNT_S_NUM_PN:", last]);
        f.add(1., &["CNT_S_NUM_L1+PN:", left, "+", last]);
        f.add(1., &["CNT_S_NUM_PN+R1:", last, "+", right]);
        f.add(
            1.,
            &["CNT_S_NUM_L1+SPN+R1:", left, "+", s, "/", last, "+", right],
        )
    } else if n.sandhi == Sandhi::Suffix {
        let p = &n.pron;
        f.add(1., &["CNT_S_SUF"]);
        f.add(1., &["CNT_S_SUF_SP:", s, "/", p]);
        if !right.is_empty() {
            f.add(1., &["CNT_S_SUF_SP+R1:", s, "/", p, "+", right])
        }
        if let Some(num) = l
            .prev(n)
            .iter()
            .map(|&j| &l.nodes[j])
            .filter(|x| x.kind == Some("INTEGER"))
            .min_by_key(|x| x.begin)
        {
            let left = before(num.begin);
            f.add(1., &["CNT_S_SUF_L1+SP:", &num.surface, "+", s, "/", p]);
            if !left.is_empty() {
                f.add(1., &["CNT_S_SUF_L2+SP:", left, "+", s, "/", p]);
                if !right.is_empty() {
                    f.add(
                        1.,
                        &["CNT_S_SUF_L2+SP+R1:", left, "+", s, "/", p, "+", right],
                    )
                }
            }
        }
    }
    let full = format!("{s}/{}", n.pron);
    let id = kind(n).unwrap_or(&full);
    for left in [true, false] {
        let mut adj = if left {
            l.prev(n)
        } else {
            &l.pos[n.end].starts
        }
        .iter()
        .map(|&i| &l.nodes[i])
        .filter(|x| {
            x.kind.is_some()
                && (left
                    || x.allowed.is_empty()
                    || x.allowed.iter().any(|&i| std::ptr::eq(n, &l.nodes[i])))
        });
        let Some(mut min) = adj.next() else { continue };
        let mut max = min;
        for x in adj {
            if x.len() < min.len() {
                min = x
            }
            if x.len() > max.len() {
                max = x
            }
        }
        let side = if left { ":LS_" } else { ":RS_" };
        f.add(1., &[id, side, "MIN:", kind(min).unwrap()]);
        f.add(0.5, &[id, side, "MAX:", kind(max).unwrap()]);
        for (x, w, k) in [(min, 1., "MIN"), (max, 0.5, "MAX")] {
            f.add(
                w,
                &[
                    id,
                    side,
                    k,
                    if left { "-1:" } else { "+1:" },
                    if left { before(x.begin) } else { after(x.end) },
                ],
            )
        }
    }
    f.foreign(n, url);
    for (k, nearest) in [
        ("LEFT", l.pos[n.begin].prev_letter),
        ("RIGHT", l.pos[n.end].next_letter),
    ] {
        if let Some(i) = nearest {
            let distance = if i < n.begin {
                n.begin - i
            } else {
                i - n.end + 1
            };
            if distance <= 20 {
                if n.kind.is_some() || matches!(t.cats[n.start], 86..=96) || distance != 1 {
                    f.add(1., &[k, "_LETTER:", t.slice(i, i + 1), "/", id])
                }
                f.add(1., &[k, "_LETTER_CATEGORY:", t.cats(i, i + 1), "/", id])
            }
        }
    }
    if n.begin > 0
        && n.end < l.last
        && matches!(s, "-" | "・")
        && t.cats[n.begin - 1] == b'S'
        && t.cats[l.skip(n.end)] == b'S'
    {
        f.salient(l, n, &full)
    }
    f.sum
}
