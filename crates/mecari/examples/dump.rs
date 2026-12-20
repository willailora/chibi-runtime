//! cargo run --release --offline -p mecari --example dump -- model.bin input.txt out.jsonl
use mecari::{Analyzer, Model};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
#[path = "../tests/common/mod.rs"]
mod common;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let model = Model::load(args.next().ok_or("expected model path")?)?;
    let analyzer = Analyzer::new(&model);
    let input = BufReader::new(File::open(args.next().ok_or("expected input path")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("expected output path")?)?);
    for line in input.lines() {
        let text = line?;
        if text.trim().is_empty() {
            continue;
        }
        serde_json::to_writer(&mut output, &common::analyze(&analyzer, &text))?;
        writeln!(output)?;
    }
    output.flush()?;
    Ok(())
}
