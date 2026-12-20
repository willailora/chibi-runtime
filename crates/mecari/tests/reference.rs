use mecari::{Analyzer, Model};
use std::path::PathBuf;
mod common;
fn model_path() -> PathBuf {
    std::env::var_os("MECARI_MODEL")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../../../mecari/models/mecari_prons_pitch.bin")
        })
}

#[test]
fn reference() {
    let model =
        Model::load(model_path()).expect("set MECARI_MODEL to the uncompressed prons_pitch model");
    let analyzer = Analyzer::new(&model);
    for data in [
        include_str!("data/targeted.jsonl"),
        include_str!("data/corpus.jsonl"),
    ] {
        for line in data.lines() {
            let expected: serde_json::Value = serde_json::from_str(line).unwrap();
            let text = expected["text"].as_str().unwrap();
            assert_eq!(common::analyze(&analyzer, text), expected, "{text}")
        }
    }
}
#[test]
fn invalid_model() {
    fn shareable<T: Send + Sync>() {}
    shareable::<Model>();
    let model = std::fs::read(model_path()).unwrap();
    for bytes in [
        &model[..64],
        &model[..model.len() / 2],
        &model[..model.len() - 128],
        &b""[..],
        b"abcdMJLL",
        b"\x04\0\0\0MJL0",
        b"\xff\xff\xff\xffMJLL",
        b"\x08\0\0\0MJLL\0\0\0\x80",
    ] {
        assert!(Model::from_bytes(bytes.into()).is_err())
    }
}
