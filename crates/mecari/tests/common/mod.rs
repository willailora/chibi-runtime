use serde_json::{Value, json};
pub fn analyze(analyzer: &mecari::Analyzer, text: &str) -> Value {
    let result = match analyzer.analyze(text) {
        Ok(r) => r,
        Err(e) => return json!({"text":text,"error":e.to_string()}),
    };
    let tokens=result.tokens.into_iter().map(|t|{
    let parts=t.parts.into_iter().map(|p|json!({"pron":p.pron,"special":p.special,"foreign":p.foreign,"accent":p.accent})).collect::<Vec<_>>();
    json!({"surface":t.surface,"start":t.start,"end":t.end,"norm_start":t.norm_start,"norm_end":t.norm_end,"semiotic":t.semiotic,"parts":parts})
 }).collect::<Vec<_>>();
    json!({"text":text,"normalized":result.normalized,"tokens":tokens})
}
