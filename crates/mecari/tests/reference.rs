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
fn unusual_sequences() {
    let model = Model::load(model_path()).unwrap();
    let analyzer = Analyzer::new(&model);
    for (input, normalized, surfaces, readings) in [
        ("０\u{200d}", "0\u{200d}", "", ""),
        ("7\u{200d}8", "7\u{200d}8", "", ""),
        ("８\u{fe0f}", "8\u{fe0f}", "８\u{fe0f}", "*"),
        ("５ﾟ", "5\u{309a}", "５|ﾟ", "ご|∅"),
        ("ﾅﾞ", "ナ\u{3099}", "ﾅ|ﾞ", "な|∅"),
        ("ｶﾞ", "ガ", "ｶﾞ", "が"),
        (
            "日\u{308}\u{3099}",
            "日\u{3099}\u{308}",
            "日|\u{308}\u{3099}",
            "ひ|∅,*",
        ),
        (
            "か\u{301}\u{3099}",
            "が\u{301}",
            "か\u{301}\u{3099}",
            "が,*",
        ),
        ("γγγ", "γγγ", "γγγ", "んぐ"),
        ("νγ", "νγ", "νγ", "んぐ"),
        ("αα\u{308}", "αα\u{308}", "αα\u{308}", "あえ"),
        ("ηυ", "ηυ", "ηυ", "えー"),
        ("αυ", "αυ", "αυ", "あう"),
        ("αἱ", "αἱ", "αἱ", "はい"),
        ("αὑ", "αὑ", "αὑ", "はう"),
        ("αὐτός", "αὐτός", "αὐτός", "おーとす"),
        ("ûûûû", "ûûûû", "ûûûû", "うーうーうーうー"),
        ("好\u{200d}日", "好\u{200d}日", "好\u{200d}日", "はおり"),
        (
            "キュ\u{200d}日",
            "キュ\u{200d}日",
            "キュ\u{200d}日",
            "きゅり",
        ),
    ] {
        let result = analyzer.analyze(input).unwrap();
        assert_eq!(result.normalized, normalized, "{input:?}");
        let mut source = Vec::new();
        let mut parts = Vec::new();
        for token in &result.tokens {
            source.push(token.surface.as_str());
            parts.push(
                token
                    .parts
                    .iter()
                    .map(|p| p.pron.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
        assert_eq!(source.join("|"), surfaces, "{input:?}");
        assert_eq!(parts.join("|"), readings, "{input:?}");
    }
    for (input, kind) in [
        ("1V127.0.0.1:8080", "DIGITS"),
        ("15:3050%127.0.0.1:8080", "INTEGER"),
    ] {
        let result = analyzer.analyze(input).unwrap();
        let ip = result.tokens.iter().find(|t| t.surface == "127").unwrap();
        assert_eq!(ip.semiotic, Some(kind), "{input}");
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
