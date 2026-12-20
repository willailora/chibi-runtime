//! The local HTTP side: 127.0.0.1 only, one request a connection. A request whose Host or Origin is not this server's
//! is refused, so that a web page elsewhere cannot use it through the browser.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use crate::{Engine, Fail, MAX_TEXT, wav};

const PAGE: &str = include_str!("page.html");
const MAX_BODY: usize = 16 * 1024 * 1024;
const MAX_HEAD: usize = 64 * 1024;
/// One speaking and one waiting; more are answered 503, as the Python server does.
const SLOTS: usize = 2;
static BUSY: AtomicUsize = AtomicUsize::new(0);

pub fn serve(engine: Engine, port: u16) {
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("could not listen on 127.0.0.1:{port}: {e}");
            std::process::exit(1);
        }
    };
    let engine: &'static Engine = Box::leak(Box::new(engine));
    println!("chibi-tts listening on http://127.0.0.1:{port} (voices: {}); try it at http://127.0.0.1:{port}/",
             engine.voice_names().join(", "));
    for stream in listener.incoming().flatten() {
        std::thread::spawn(move || {
            if let Err(e) = handle(stream, engine, port) {
                eprintln!("request: {e}");
            }
        });
    }
}

struct Request {
    method: String,
    path: String,
    host: Option<String>,
    origin: Option<String>,
    body: Vec<u8>,
}

fn read_request(s: &mut TcpStream) -> Result<Request, (u16, String)> {
    let mut head = Vec::new();
    let mut chunk = [0u8; 8192];
    let end = loop {
        let n = s.read(&mut chunk).map_err(|e| (400, e.to_string()))?;
        if n == 0 {
            return Err((400, "the request ended early".into()));
        }
        head.extend_from_slice(&chunk[..n]);
        if let Some(i) = head.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if head.len() > MAX_HEAD {
            return Err((431, "the request's head is too long".into()));
        }
    };
    let text = String::from_utf8_lossy(&head[..end]).to_string();
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let method = first.next().unwrap_or("").to_string();
    let path = first.next().unwrap_or("").split('?').next().unwrap_or("").to_string();
    let (mut length, mut host, mut origin) = (0usize, None, None);
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        let value = value.trim().to_string();
        match name.trim().to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().map_err(|_| (400, "Content-Length is not a number".to_string()))?,
            "host" => host = Some(value),
            "origin" => origin = Some(value),
            "transfer-encoding" => return Err((411, "send the body with Content-Length".into())),
            _ => {}
        }
    }
    if length > MAX_BODY {
        return Err((413, "Request exceeds 16 MB".into()));
    }
    let mut body = head[end + 4..].to_vec();
    while body.len() < length {
        let n = s.read(&mut chunk).map_err(|e| (400, e.to_string()))?;
        if n == 0 {
            return Err((400, "the body ended early".into()));
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(length);
    Ok(Request { method, path, host, origin, body })
}

fn respond(s: &mut TcpStream, status: u16, kind: &str, body: &[u8]) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        411 => "Length Required",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    };
    let head = format!("HTTP/1.1 {status} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
    s.write_all(head.as_bytes())?;
    s.write_all(body)?;
    s.flush()
}

fn json(s: &mut TcpStream, status: u16, value: serde_json::Value) -> std::io::Result<()> {
    respond(s, status, "application/json", value.to_string().as_bytes())
}

fn error(s: &mut TcpStream, status: u16, message: &str) -> std::io::Result<()> {
    json(s, status, serde_json::json!({"error": message}))
}

struct Ask {
    text: String,
    voice: String,
    speed: f32,
}

fn ask(body: &[u8]) -> Option<Ask> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    let text = v.get("input")?.as_str()?.to_string();
    let voice = match v.get("voice") {
        None | Some(serde_json::Value::Null) => String::new(),
        Some(voice) => voice.as_str()?.trim().to_string(),
    };
    let speed = match v.get("speed") {
        None | Some(serde_json::Value::Null) => 1.0,
        Some(speed) => speed.as_f64().filter(|s| s.is_finite())? as f32,
    };
    (!text.trim().is_empty() && text.chars().count() <= MAX_TEXT).then_some(Ask { text, voice, speed: speed.clamp(0.5, 2.0) })
}

fn handle(mut s: TcpStream, engine: &'static Engine, port: u16) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(30)))?;
    let request = match read_request(&mut s) {
        Ok(r) => r,
        Err((status, message)) => return error(&mut s, status, &message),
    };
    let ours = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    if request.host.as_ref().is_some_and(|h| !ours.contains(h))
        || request.origin.as_ref().is_some_and(|o| !ours.iter().any(|h| *o == format!("http://{h}")))
    {
        return error(&mut s, 403, "only this computer's pages and programs may use this server");
    }
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => respond(&mut s, 200, "text/html; charset=utf-8", PAGE.as_bytes()),
        ("GET", "/health") => json(&mut s, 200, serde_json::json!({"status": "ok", "voices": engine.voice_names(),
                                                                   "default": engine.default_voice(),
                                                                   "reader": engine.reader_name()})),
        ("POST", "/v1/audio/speech") | ("POST", "/speak") => {
            if BUSY.fetch_add(1, Ordering::SeqCst) >= SLOTS {
                BUSY.fetch_sub(1, Ordering::SeqCst);
                return error(&mut s, 503, "Speech synthesis is busy");
            }
            let result = speak(&mut s, engine, &request);
            BUSY.fetch_sub(1, Ordering::SeqCst);
            result
        }
        _ => error(&mut s, 404, "Unknown route"),
    }
}

fn speak(s: &mut TcpStream, engine: &Engine, request: &Request) -> std::io::Result<()> {
    let Some(a) = ask(&request.body) else {
        return error(s, 400, &format!("Input text of up to {MAX_TEXT} characters required"));
    };
    match engine.speak(&a.text, &a.voice, a.speed) {
        Ok(speech) => {
            let audio = wav(&speech.audio, speech.sample_rate);
            if request.path == "/speak" {
                json(s, 200, serde_json::json!({"wav": base64(&audio), "readings": speech.readings,
                                               "seconds": speech.audio.len() as f64 / speech.sample_rate as f64}))
            } else {
                respond(s, 200, "audio/wav", &audio)
            }
        }
        Err(Fail::NothingToSay) => error(s, 400, "Nothing to read (chibi-tts reads Japanese only)"),
        Err(Fail::TooLong) => error(s, 400, "One word is too long to speak"),
        Err(Fail::Model(e)) => {
            eprintln!("chibi-tts synthesis failed: {e}");
            error(s, 500, "chibi-tts synthesis failed")
        }
    }
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            out.push(if i <= chunk.len() { ABC[(n >> shift & 63) as usize] as char } else { '=' });
        }
    }
    out
}
