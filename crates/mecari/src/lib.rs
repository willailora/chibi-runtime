// Ported to Rust from japanese_text_analysis.cc, special_prons.h and pymecari engine.cc.
// Copyright 2026 Google LLC, Apache-2.0.

//! Native Mecari inference. Share a Model and create an Analyzer per thread.
//! Both offset ranges are half-open, measured in Unicode scalar values.
//!
//! ```no_run
//! use mecari::{Analyzer, Model};
//! let model = Model::load("mecari_prons_pitch.bin")?;
//! let analyzer = Analyzer::new(&model);
//! let analysis = analyzer.analyze("東京は晴れです。")?;
//! for token in analysis.tokens {
//!     for part in token.parts {
//!         println!("{} {} {:?}", token.surface, part.pron, part.accent);
//!     }
//! }
//! # Ok::<(), mecari::Error>(())
//! ```

#![forbid(unsafe_code)]

mod binary;
mod calendar;
mod counter;
mod features;
mod foreign;
mod fractions;
mod g2p;
mod hash;
mod latin;
mod lattice;
mod model;
mod money;
mod numbers;
mod pitch;
mod romaji;
mod spans;
mod text;
mod trie;
mod url;
mod validate;

pub use model::Model;

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    InvalidModel,
    NoPath,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => e.fmt(f),
            Self::InvalidModel => f.write_str("invalid or unsupported Mecari model"),
            Self::NoPath => f.write_str("no complete analysis"),
        }
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Analysis {
    pub normalized: String,
    /// Empty when no path covers the entire normalized input.
    pub tokens: Vec<Token>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// Original input between `start` and `end`, excluding leading whitespace.
    pub surface: String,
    pub start: usize,
    pub end: usize,
    pub norm_start: usize,
    pub norm_end: usize,
    /// Upstream semiotic class name, for example INTEGER or DATE_YMD.
    pub semiotic: Option<&'static str>,
    pub parts: Vec<Part>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub pron: String,
    /// Silence, empty pronunciation, or an unknown pronunciation.
    pub special: bool,
    pub foreign: bool,
    /// Phrase start and accent type, when the model supplies an accent.
    pub accent: Option<(bool, u8)>,
}
fn special(s: &str) -> bool {
    matches!(s, "*" | "∅") || s.starts_with("sil")
}

pub struct Analyzer<'a> {
    model: &'a Model,
}
impl<'a> Analyzer<'a> {
    pub fn new(model: &'a Model) -> Self {
        Self { model }
    }
    pub fn analyze(&self, raw: &str) -> Result<Analysis> {
        let t = text::Text::new(raw, self.model.output == 2);
        let mut l = lattice::Lattice::new(self.model, &t);
        l.populate()?;
        let path = l.best();
        let mut accents = if let Some(index) = &self.model.pitch {
            pitch::predict(&t, &path, index, &self.model.counters)?
        } else {
            Vec::new()
        }
        .into_iter();
        let mut tokens: Vec<Token> = vec![];
        let offsets: Vec<usize> = raw
            .char_indices()
            .map(|(i, _)| i)
            .chain([raw.len()])
            .collect();
        for n in path {
            let (start, end) = (t.source[n.start].0, t.source[n.end - 1].1);
            let foreign = n.kind.is_none() && text::foreign(&n.surface);
            let parts = n.parts.iter().map(|p| Part {
                pron: p.pron.clone(),
                special: special(&p.pron),
                foreign,
                accent: accents.next().flatten(),
            });
            if let Some(prev) = tokens.last_mut()
                && start < prev.end
            {
                prev.end = prev.end.max(end);
                prev.norm_end = n.end;
                prev.surface = raw[offsets[prev.start]..offsets[prev.end]].into();
                prev.semiotic = prev.semiotic.or(n.kind);
                prev.parts.extend(parts)
            } else {
                tokens.push(Token {
                    start,
                    end,
                    surface: raw[offsets[start]..offsets[end]].into(),
                    norm_start: n.start,
                    norm_end: n.end,
                    semiotic: n.kind,
                    parts: parts.collect(),
                })
            }
        }
        Ok(Analysis {
            normalized: t.normalized,
            tokens,
        })
    }
}
