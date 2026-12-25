//! chibi-tts on Windows (or any native target) as a local speech server: an OpenAI-compatible /v1/audio/speech, a page
//! to try the voices, and --say for one file. It reads the text with Mecari (the mecari-rs crate) or chibi-yomi, after the
//! reading table of DisplayDeck's tools/tts/chibi_tts_server.py, and speaks it with every voice model found.
//!
//!   chibi-tts-server [--model <file or folder>]... [--reader mecari|yomi] [--mecari <bin>] [--english dictionary|mecari] [--yomi <gguf>]
//!                    [--yomi-words <tsv>] [--words <tsv>]... [--voice <name>] [--laugh on|off] [--port 50032] [--threads 4] [--priority above|normal]
//!   chibi-tts-server --say <text> --output <wav> [--voice <name>] [--speed 1.0]
//!
//! By default the models are the .gguf files in models\ beside the executable, the reader is Mecari when
//! mecari\mecari_prons_pitch.bin is there and chibi-yomi (yomi\chibi-yomi.gguf with yomi\words.tsv) otherwise, and the
//! reading tables are chibi_words.tsv and chibi_words.user.tsv beside it. Nothing it speaks is written anywhere but the
//! answer, or the --output file.
mod frontend;
mod http;
mod laugh;
mod priority;
mod reading;
mod words;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chibi_tts::model::{Model, Options};
use unicode_normalization::UnicodeNormalization;

use frontend::{Inventory, finished, sentences, shorter};
use words::{Prepared, Table};

const PEAK: f32 = 0.99;
const TOKEN_MARGIN: usize = 12;
pub const MAX_TEXT: usize = 2000;

struct Voice {
    model: Model<'static>,
    inventory: Inventory,
}

pub enum Reader {
    Mecari(mecari::Model),
    Yomi(chibi_yomi::model::Model<'static>),
}

/// What a reader gave for a piece: its reading, layer 1 and the laughs among its symbols, or that the piece is longer than it
/// reads.
enum Read {
    Layer(String, chibi_yomi::layer1::Layer1, Vec<std::ops::Range<usize>>),
    TooLong,
    Nothing,
}

pub struct Engine {
    voices: Vec<Voice>,
    /// Each voice name and the model that speaks it, the first model that has it.
    names: Vec<(String, usize, usize)>,
    default_voice: String,
    reader: Reader,
    table: Mutex<Table>,
}

pub struct Speech {
    pub audio: Vec<f32>,
    pub sample_rate: u32,
    /// The reader's reading of each utterance, with its accent marks.
    pub readings: Vec<String>,
}

#[derive(Debug)]
pub enum Fail {
    NothingToSay,
    TooLong,
    Model(String),
}

impl Engine {
    pub fn voice_names(&self) -> Vec<String> {
        self.names.iter().map(|(n, _, _)| n.clone()).collect()
    }

    pub fn default_voice(&self) -> &str {
        &self.default_voice
    }

    pub fn reader_name(&self) -> &'static str {
        match self.reader {
            Reader::Mecari(_) => "mecari",
            Reader::Yomi(_) => "chibi-yomi",
        }
    }

    /// A piece read as layer 1: the table's English words as kana, then the reader, with the readings given for words.
    fn read(&self, piece: &str, prepared: &Prepared) -> Read {
        let normalized: String = piece.nfkc().collect();
        let (tokens, layer, laughs) = match &self.reader {
            Reader::Yomi(reader) => {
                let piece = prepared.piece(normalized.trim(), |written| written.nfkc().collect());
                // Longer than chibi-yomi reads: in pieces.
                let Ok(read) = reader.read(&piece.text, &piece.spans) else { return Read::TooLong };
                let layer = chibi_yomi::layer1::layer1(&piece.text, &read.tokens, &read.long);
                (read.tokens, layer, piece.laughs)
            }
            Reader::Mecari(model) => {
                // Mecari normalizes the text itself; NFKC before it makes ℃ into °C, which it reads as ど しー.
                let piece = prepared.piece(&reading::quiet_marks(piece.trim()), str::to_string);
                let Some(tokens) = reading::tokens(&mecari::Analyzer::new(model), &piece.text, &piece.spans) else { return Read::Nothing };
                let tokens = reading::reading(&tokens);
                let layer = chibi_yomi::layer1::layer1(normalized.trim(), &tokens, &[]);
                (tokens, layer, piece.laughs)
            }
        };
        match layer {
            Ok(layer) => {
                let laughs = reading::laughs(&tokens, &laughs, &layer.symbols);
                Read::Layer(tokens, layer, laughs)
            }
            Err(_) => Read::Nothing,
        }
    }

    /// `text` in `voice` (the default voice when empty or unknown), at `speed`.
    pub fn speak(&self, text: &str, voice: &str, speed: f32) -> Result<Speech, Fail> {
        let mut table = self.table.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = table.refresh() {
            eprintln!("{e}");
        }
        let prepared = table.prepare(text);
        let (_, m, v) = self.names.iter().find(|(n, _, _)| n == voice)
            .or_else(|| self.names.iter().find(|(n, _, _)| *n == self.default_voice)).expect("the default voice");
        let model = &self.voices[*m];
        let mut speech = Speech { audio: Vec::new(), sample_rate: model.model.config.sample_rate as u32, readings: Vec::new() };
        for sentence in sentences(&finished(&prepared.text)) {
            self.say(&sentence, model, *v, speed, &prepared, &mut speech)?;
        }
        if speech.readings.is_empty() {
            return Err(Fail::NothingToSay);
        }
        let loudest = speech.audio.iter().fold(0f32, |m, s| m.max(s.abs()));
        if loudest > PEAK {
            speech.audio.iter_mut().for_each(|s| *s *= PEAK / loudest);
        }
        Ok(speech)
    }

    /// chibi_tts.speak's say: one piece read and spoken, or cut shorter where it is too long; the n-th utterance has seed n.
    fn say(&self, piece: &str, voice: &Voice, index: usize, speed: f32, prepared: &Prepared, speech: &mut Speech) -> Result<(), Fail> {
        let (tokens, layer, laughs) = match self.read(piece, prepared) {
            Read::Layer(tokens, layer, laughs) => (tokens, layer, laughs),
            Read::TooLong => return self.pieces(piece, voice, index, speed, prepared, speech),
            Read::Nothing => return Ok(()),
        };
        let Some((ids, stress)) = voice.inventory.from_layer1(&layer.symbols, &layer.pitch) else { return Ok(()) };
        if ids.len() <= voice.model.config.max_tokens - TOKEN_MARGIN {
            let options = Options { voice: index, speed, pitch_shift: 0.0, pitch_range: 1.0, seed: speech.readings.len() as u32 };
            let timing = |mut frames: Vec<usize>| {
                for laugh in laughs {
                    laugh::shorten(&layer.symbols[laugh.clone()], &mut frames[laugh], speed);
                }
                Ok::<_, String>(frames)
            };
            match voice.model.synthesize(&ids, &stress, &options, None, None, timing) {
                Ok(out) => {
                    speech.audio.extend(out.audio);
                    speech.readings.push(tokens);
                    return Ok(());
                }
                Err(e) if e.contains("max_frames") => {}
                Err(e) => return Err(Fail::Model(e)),
            }
        }
        self.pieces(piece, voice, index, speed, prepared, speech)
    }

    fn pieces(&self, piece: &str, voice: &Voice, index: usize, speed: f32, prepared: &Prepared, speech: &mut Speech) -> Result<(), Fail> {
        let parts = shorter(piece);
        if parts.is_empty() {
            return Err(Fail::TooLong);
        }
        for part in parts {
            self.say(&part, voice, index, speed, prepared, speech)?;
        }
        Ok(())
    }

    /// The ids and pitch values of each utterance of `text` in the default voice's model, for comparing with Python.
    fn utterances(&self, text: &str) -> Vec<(Vec<usize>, Vec<usize>)> {
        let mut table = self.table.lock().unwrap_or_else(|e| e.into_inner());
        let _ = table.refresh();
        let prepared = table.prepare(text);
        let (_, m, _) = self.names.iter().find(|(n, _, _)| *n == self.default_voice).unwrap();
        let voice = &self.voices[*m];
        let mut out = Vec::new();
        let limit = voice.model.config.max_tokens - TOKEN_MARGIN;
        fn walk(engine: &Engine, piece: &str, voice: &Voice, prepared: &Prepared, limit: usize, out: &mut Vec<(Vec<usize>, Vec<usize>)>) {
            let layer = match engine.read(piece, prepared) {
                Read::Layer(_, layer, _) => layer,
                Read::TooLong => return shorter(piece).iter().for_each(|p| walk(engine, p, voice, prepared, limit, out)),
                Read::Nothing => return,
            };
            let Some((ids, stress)) = voice.inventory.from_layer1(&layer.symbols, &layer.pitch) else { return };
            if ids.len() <= limit {
                out.push((ids, stress));
            } else {
                shorter(piece).iter().for_each(|p| walk(engine, p, voice, prepared, limit, out));
            }
        }
        for sentence in sentences(&finished(&prepared.text)) {
            walk(self, &sentence, voice, &prepared, limit, &mut out);
        }
        out
    }
}

pub fn wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let bytes = (samples.len() * 2) as u32;
    let mut data = Vec::with_capacity(44 + bytes as usize);
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(36 + bytes).to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&16u32.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&rate.to_le_bytes());
    data.extend_from_slice(&(rate * 2).to_le_bytes());
    data.extend_from_slice(&2u16.to_le_bytes());
    data.extend_from_slice(&16u16.to_le_bytes());
    data.extend_from_slice(b"data");
    data.extend_from_slice(&bytes.to_le_bytes());
    for s in samples {
        let v = if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 };
        data.extend_from_slice(&((v * 32767.0).round_ties_even() as i16).to_le_bytes());
    }
    data
}

fn leaked(path: &Path) -> Result<&'static [u8], String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(chibi_core::memory::leak_aligned(&bytes))
}

/// The .gguf files of `paths`: a file, or every .gguf directly in a folder, by name.
fn model_files(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            let mut found: Vec<PathBuf> = std::fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("gguf"))).collect();
            found.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
            if found.is_empty() {
                return Err(format!("{} has no .gguf file", path.display()));
            }
            files.extend(found);
        } else {
            files.push(path.clone());
        }
    }
    Ok(files)
}

struct Args {
    models: Vec<PathBuf>,
    reader: Option<String>,
    mecari: PathBuf,
    english_dictionary: Option<bool>,
    laughs: bool,
    yomi: PathBuf,
    yomi_words: PathBuf,
    words: Vec<PathBuf>,
    voice: Option<String>,
    port: u16,
    threads: Option<usize>,
    above_normal: bool,
    say: Option<String>,
    output: Option<PathBuf>,
    speed: f32,
    dump: Option<PathBuf>,
}

const USAGE: &str = "usage: chibi-tts-server [--model <file or folder>]... [--reader mecari|yomi] [--mecari <bin>] [--english dictionary|mecari] [--yomi <gguf>]
                        [--yomi-words <tsv>] [--words <tsv>]... [--voice <name>] [--laugh on|off] [--port 50032] [--threads <n>] [--priority above|normal]
       chibi-tts-server --say <text> --output <wav> [--voice <name>] [--speed 1.0]";

fn args() -> Result<Args, String> {
    let here = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
    let mut a = Args {
        models: Vec::new(), reader: None, mecari: here.join("mecari").join("mecari_prons_pitch.bin"), english_dictionary: None, laughs: true,
        yomi: here.join("yomi").join("chibi-yomi.gguf"), yomi_words: here.join("yomi").join("words.tsv"),
        words: Vec::new(), voice: None, port: 50032, threads: None, above_normal: true, say: None, output: None, speed: 1.0, dump: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{arg} needs a value\n{USAGE}"));
        match arg.as_str() {
            "--model" => a.models.push(value()?.into()),
            "--reader" => {
                let r = value()?;
                if r != "mecari" && r != "yomi" {
                    return Err("--reader takes mecari or yomi".into());
                }
                a.reader = Some(r);
            }
            "--mecari" => a.mecari = value()?.into(),
            "--english" => {
                a.english_dictionary = match value()?.as_str() {
                    "dictionary" => Some(true),
                    "mecari" => Some(false),
                    _ => return Err("--english takes dictionary or mecari".into()),
                };
            }
            "--laugh" => {
                a.laughs = match value()?.as_str() {
                    "on" => true,
                    "off" => false,
                    _ => return Err("--laugh takes on or off".into()),
                };
            }
            "--yomi" => a.yomi = value()?.into(),
            "--yomi-words" => a.yomi_words = value()?.into(),
            "--words" => a.words.push(value()?.into()),
            "--voice" => a.voice = Some(value()?),
            "--port" => a.port = value()?.parse().map_err(|_| "--port takes a number from 1 to 65535".to_string())?,
            "--threads" => a.threads = Some(value()?.parse().ok().filter(|&n: &usize| n >= 1).ok_or("--threads takes a number from 1")?),
            "--priority" => {
                a.above_normal = match value()?.as_str() {
                    "above" => true,
                    "normal" => false,
                    _ => return Err("--priority takes above or normal".into()),
                };
            }
            "--say" => a.say = Some(value()?),
            "--output" => a.output = Some(value()?.into()),
            "--speed" => a.speed = value()?.parse().map_err(|_| "--speed takes a number such as 1.2".to_string())?,
            "--dump-ids" => a.dump = Some(value()?.into()),
            "--help" | "-h" => return Err(USAGE.to_string()),
            _ => return Err(format!("unknown argument {arg}\n{USAGE}")),
        }
    }
    if a.port == 0 {
        return Err("--port takes a number from 1 to 65535".into());
    }
    if a.models.is_empty() {
        a.models.push(here.join("models"));
    }
    if a.words.is_empty() {
        a.words = vec![here.join("chibi_words.tsv"), here.join("chibi_words.user.tsv")];
    }
    if a.say.is_some() != a.output.is_some() {
        return Err(format!("--say and --output go together\n{USAGE}"));
    }
    Ok(a)
}

fn load(a: &Args) -> Result<Engine, String> {
    let mut voices = Vec::new();
    let mut names: Vec<(String, usize, usize)> = Vec::new();
    for path in model_files(&a.models)? {
        let file = chibi_core::gguf::read(leaked(&path)?).map_err(|e| format!("{}: {e}", path.display()))?;
        let model = Model::new(&file).map_err(|e| format!("{}: {e}", path.display()))?;
        for (v, name) in model.config.voices.iter().enumerate() {
            if !names.iter().any(|(n, _, _)| n == name) {
                names.push((name.clone(), voices.len(), v));
            }
        }
        eprintln!("model {} (voices {})", path.display(), model.config.voices.join(", "));
        let inventory = Inventory::new(&model.config.symbols, model.config.pitch_values);
        voices.push(Voice { model, inventory });
    }
    // The default: --voice, else the last voice of the first model (the one add-voice added, or mio).
    let default_voice = match &a.voice {
        Some(v) if names.iter().any(|(n, _, _)| n == v) => v.clone(),
        Some(v) => return Err(format!("--voice: no model has {v}; the voices are {}", names.iter().map(|(n, _, _)| n.as_str()).collect::<Vec<_>>().join(", "))),
        None => voices[0].model.config.voices.last().cloned().unwrap(),
    };
    // Mecari when its model is there, unless --reader says otherwise. With Mecari, chibi-yomi's English dictionary still
    // replaces the words it has, unless --english mecari or it is missing: on 411 sentences read aloud and transcribed
    // by Cohere Transcribe nano (2026-12-21), the dictionary gave a character error rate of 27.9% where Mecari's own
    // English gave 28.3%.
    let mecari = a.reader.as_deref().map_or(a.mecari.is_file(), |r| r == "mecari");
    let (reader, base) = if mecari {
        let model = mecari::Model::load(&a.mecari).map_err(|e| format!("{}: {e}", a.mecari.display()))?;
        eprintln!("reader Mecari ({})", a.mecari.display());
        let base = if a.english_dictionary.unwrap_or_else(|| a.yomi_words.is_file()) {
            std::fs::read_to_string(&a.yomi_words).map_err(|e| format!("{}: {e}", a.yomi_words.display()))?
        } else {
            "chibi-yomi-words 2\n".to_string()
        };
        (Reader::Mecari(model), base)
    } else {
        let file = chibi_core::gguf::read(leaked(&a.yomi)?).map_err(|e| format!("{}: {e}", a.yomi.display()))?;
        let model = chibi_yomi::model::Model::new(&file).map_err(|e| format!("{}: {e}", a.yomi.display()))?;
        let base = std::fs::read_to_string(&a.yomi_words).map_err(|e| format!("{}: {e}", a.yomi_words.display()))?;
        eprintln!("reader chibi-yomi ({})", a.yomi.display());
        (Reader::Yomi(model), base)
    };
    let table = Table::new(base, a.words.clone(), a.laughs)?;
    Ok(Engine { voices, names, default_voice, reader, table: Mutex::new(table) })
}

fn main() {
    let a = match args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    if a.above_normal {
        priority::raise();
    }
    if let Some(n) = a.threads {
        // Read once, by chibi-core, before the first product; nothing else runs yet.
        unsafe { std::env::set_var("CHIBI_THREADS", n.to_string()) };
    }
    let engine = match load(&a) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    if let Some(path) = &a.dump {
        let text = std::fs::read_to_string(path).expect("read the texts");
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let u: Vec<_> = engine.utterances(line).into_iter().map(|(ids, stress)| serde_json::json!({"ids": ids, "stress": stress})).collect();
            println!("{}", serde_json::json!({"text": line, "utterances": u}));
        }
        return;
    }
    if let (Some(text), Some(output)) = (&a.say, &a.output) {
        match engine.speak(text, a.voice.as_deref().unwrap_or(""), a.speed.clamp(0.5, 2.0)) {
            Ok(speech) => {
                std::fs::write(output, wav(&speech.audio, speech.sample_rate)).unwrap_or_else(|e| {
                    eprintln!("{}: {e}", output.display());
                    std::process::exit(1);
                });
                eprintln!("{} ({:.2} s)", output.display(), speech.audio.len() as f64 / speech.sample_rate as f64);
            }
            Err(e) => {
                eprintln!("could not speak it: {e:?}");
                std::process::exit(1);
            }
        }
        return;
    }
    http::serve(engine, a.port);
}
