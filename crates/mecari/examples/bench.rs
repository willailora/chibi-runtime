//! Pass model and corpus paths, then optionally --wait to sample working set after loading.
use mecari::{Analyzer, Model};
use std::{hint::black_box, time::Instant};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let model_path = args.next().ok_or("expected model")?;
    let t = Instant::now();
    let m = Model::load(model_path)?;
    let analyzer = Analyzer::new(&m);
    println!("load_ms {:.3}", t.elapsed().as_secs_f64() * 1e3);
    let path = args.next().ok_or("expected corpus")?;
    if args.next().is_some_and(|x| x == "--wait") {
        std::io::stdin().read_line(&mut String::new())?;
    }
    let corpus = std::fs::read_to_string(path)?;
    let lines: Vec<_> = corpus.lines().filter(|s| !s.trim().is_empty()).collect();
    let t = Instant::now();
    for &s in &lines {
        black_box(analyzer.analyze(s)?);
    }
    println!(
        "sentences {} us_per_sentence {:.3}",
        lines.len(),
        t.elapsed().as_secs_f64() * 1e6 / lines.len() as f64
    );
    Ok(())
}
