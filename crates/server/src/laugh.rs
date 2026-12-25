//! Laughter written in kana (えへへ, あっはっは): where a text has it, and how long its sounds are spoken. The readers take the
//! last へ or は of one for a particle (えへえ, はははわ), and at the lengths chibi-tts gives them its sounds are read out.
use fancy_regex::Regex;

/// The h sounds a laugh repeats, with the kana one may start with.
const LAUGHS: [(&str, &str); 5] = [("はハ", "あアわワがガ"), ("ひヒ", "いイにニきキ"), ("ふフ", "うウむムぐグくクぬヌ"), ("へヘ", "えエでデぐグげゲ"), ("ほホ", "おオ")];

/// A laugh, whole: one of a starting kana and two or more of its h sound (あはは, うっふっふ), or the h sound alone, three
/// or more times (はは is also a mother, ほほ a cheek), or twice where nothing else is written so (ふふ, へへ) or a small っ
/// ends it (ははっ). It is not part of a longer run of kana, but と or って may follow, and a starting kana may come after
/// other kana.
pub fn pattern() -> Regex {
    const KANA: &str = "ぁ-ゖァ-ヺー";
    let laughs: Vec<String> = LAUGHS.iter().map(|(h, starts)| {
        let twice = if "ふへ".contains(&h[..3]) { format!("(?<![{KANA}])[{h}][っッ]?[{h}][っッ]?") } else { format!("(?<![{KANA}])[{h}][っッ]?[{h}][っッ]") };
        format!("[{starts}](?:[っッ]?[{h}]){{2,}}[っッー〜~]*|(?<![{KANA}])[{h}](?:[っッ]?[{h}]){{2,}}[っッー〜~]*|{twice}")
    }).collect();
    Regex::new(&format!("(?:{})(?![{KANA}〜~])|(?:{})(?=と|って)", laughs.join("|"), laughs.join("|"))).expect("the laughs")
}

/// The kana of a laugh as a reading: katakana, with ー for a wave dash.
pub fn kana(written: &str) -> String {
    written.chars().map(|c| match c {
        '〜' | '~' => 'ー',
        'ぁ'..='ゖ' => char::from_u32(c as u32 + 0x60).unwrap(),
        _ => c,
    }).collect()
}

/// The frames of a laugh's sounds, from those chibi-tts gave: 0.7 of them, as upstream's README shortens one. Chosen by ear
/// (2026-12-25, Lumina's voice) over a longer h and vowels of 12 or 8 frames.
pub fn shorten(frames: &mut [usize]) {
    for n in frames {
        *n = ((*n as f32 * 0.7).round() as usize).max(1);
    }
}
