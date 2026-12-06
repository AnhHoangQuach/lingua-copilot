//! Streaming speech-to-text with Soniox (real-time WebSocket API).
//! Soniox also translates live in the same stream, so the user sees the
//! meaning of what the other person said before Claude has answered.

use crate::app::ports::{PcmSink, SpeechCallback, SpeechToText, StreamOptions};
use crate::domain::audio::SAMPLE_RATE;
use crate::domain::transcript::{SpeechEvent, TokenBatch};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, http::HeaderValue, Message};

pub const MODEL: &str = "stt-rt-v6";
const END_TOKEN: &str = "<end>";

pub fn ws_url() -> String {
    std::env::var("LINGUA_STT_URL")
        .unwrap_or_else(|_| "wss://stt-rt.soniox.com/transcribe-websocket".into())
}

/// The first message: stream settings. `translate_to` turns on live one-way translation.
pub fn config_message(
    api_key: &str,
    sample_rate: u32,
    language_hints: &[String],
    translate_to: Option<&str>,
    diarize: bool,
    terms: &[String],
    context_text: &str,
) -> Value {
    let mut cfg = json!({
        // Deprecated in favour of the Authorization header (sent too); kept for older servers.
        "api_key": api_key,
        "model": MODEL,
        "audio_format": "pcm_s16le",
        "sample_rate": sample_rate,
        "num_channels": 1,
        "enable_language_identification": true,
        "enable_endpoint_detection": true,
        "max_endpoint_delay_ms": 1000,
    });
    if diarize {
        cfg["enable_speaker_diarization"] = json!(true);
    }
    let terms: Vec<&str> = terms
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .take(300)
        .collect();
    // Soniox caps the whole context at about 10,000 characters.
    let text: String = context_text.trim().chars().take(3000).collect();
    if !terms.is_empty() || !text.is_empty() {
        let mut ctx = json!({});
        if !terms.is_empty() {
            ctx["terms"] = json!(terms);
        }
        if !text.is_empty() {
            ctx["text"] = json!(text);
        }
        cfg["context"] = ctx;
    }
    if !language_hints.is_empty() {
        cfg["language_hints"] = json!(language_hints);
    }
    if let Some(target) = translate_to {
        cfg["translation"] = json!({"type": "one_way", "target_language": target});
    }
    cfg
}

fn voice_of(t: &Value) -> Option<String> {
    match &t["speaker"] {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Split one Soniox response into final/interim original and translated text,
/// one batch per voice when diarization labels the words.
pub fn parse_response(text: &str) -> Option<Result<Vec<TokenBatch>, String>> {
    let v: Value = serde_json::from_str(text).ok()?;
    if let Some(code) = v.get("error_code") {
        let msg = v["error_message"].as_str().unwrap_or("lỗi không rõ");
        return Some(Err(match code.as_u64() {
            Some(401) => "Soniox API key không hợp lệ.".to_string(),
            Some(402) => "Tài khoản Soniox hết tiền. Nạp thêm trong Soniox Console.".to_string(),
            Some(c) => format!("Lỗi Soniox ({c}): {msg}"),
            None => format!("Lỗi Soniox: {msg}"),
        }));
    }
    let tokens = v["tokens"].as_array()?;
    let mut batches = vec![TokenBatch::default()];
    for t in tokens {
        let word = t["text"].as_str().unwrap_or_default();
        let is_final = t["is_final"].as_bool().unwrap_or(false);
        if word == END_TOKEN {
            batches.last_mut().unwrap().endpoint = true;
            continue;
        }
        let translated = t["translation_status"].as_str() == Some("translation");
        if !translated {
            let voice = voice_of(t);
            let b = batches.last().unwrap();
            let has_words = !(b.final_text.is_empty() && b.interim_text.is_empty());
            if voice.is_some() && b.voice.is_some() && voice != b.voice && has_words {
                batches.push(TokenBatch::default());
            }
            let b = batches.last_mut().unwrap();
            if b.voice.is_none() {
                b.voice = voice;
            }
            if let Some(l) = t["language"].as_str() {
                b.language = Some(l.to_string());
            }
        }
        let b = batches.last_mut().unwrap();
        let target = match (translated, is_final) {
            (false, true) => &mut b.final_text,
            (false, false) => &mut b.interim_text,
            (true, true) => &mut b.final_translation,
            (true, false) => &mut b.interim_translation,
        };
        target.push_str(word);
    }
    Some(Ok(batches))
}

/// Adapter for the `SpeechToText` port, backed by the Soniox real-time API.
pub struct Soniox {
    runtime: Handle,
}

impl Soniox {
    pub fn new(runtime: Handle) -> Self {
        Self { runtime }
    }
}

impl SpeechToText for Soniox {
    fn open(&self, opts: StreamOptions, on_event: SpeechCallback) -> PcmSink {
        let tx = open(&self.runtime, opts, on_event);
        Arc::new(move |pcm| {
            let _ = tx.send(pcm);
        })
    }
}

/// How one connection ended.
enum Outcome {
    /// The app closed the stream and Soniox finished.
    Finished,
    /// Retrying will not help (bad key, no credit, bad settings).
    Fatal(String),
    /// The network dropped; `heard` says whether any result came back first.
    Lost { reason: String, heard: bool },
}

const MAX_RETRIES: u32 = 5;

/// Open the stream. Send PCM chunks into the returned sender; drop it to close.
/// A dropped connection is retried a few times with backoff.
fn open(
    runtime: &Handle,
    opts: StreamOptions,
    on_event: SpeechCallback,
) -> mpsc::UnboundedSender<Vec<u8>> {
    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
    runtime.spawn(async move {
        let mut attempt = 0u32;
        loop {
            match connect_once(&opts, &mut rx, &on_event, attempt > 0).await {
                Outcome::Finished => break,
                Outcome::Fatal(msg) => {
                    on_event(SpeechEvent::Error(msg));
                    break;
                }
                Outcome::Lost { reason, heard } => {
                    if heard {
                        attempt = 0;
                    }
                    attempt += 1;
                    if attempt > MAX_RETRIES || rx.is_closed() {
                        on_event(SpeechEvent::Error(reason));
                        break;
                    }
                    on_event(SpeechEvent::Reconnecting(attempt));
                    let wait = 1u64 << (attempt - 1).min(3);
                    tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
                    // Audio from while we were away is stale: drop it.
                    while rx.try_recv().is_ok() {}
                }
            }
        }
        on_event(SpeechEvent::Closed);
    });
    tx
}

async fn connect_once(
    opts: &StreamOptions,
    rx: &mut mpsc::UnboundedReceiver<Vec<u8>>,
    on_event: &SpeechCallback,
    retry: bool,
) -> Outcome {
    let lost = |reason: String, heard: bool| Outcome::Lost { reason, heard };
    let mut request = match ws_url().into_client_request() {
        Ok(r) => r,
        Err(e) => return Outcome::Fatal(e.to_string()),
    };
    if let Ok(h) = HeaderValue::from_str(&format!("Bearer {}", opts.api_key)) {
        request.headers_mut().insert("Authorization", h);
    }
    let ws = match tokio_tungstenite::connect_async(request).await {
        Ok((ws, _)) => ws,
        Err(tokio_tungstenite::tungstenite::Error::Http(resp)) => {
            let code = resp.status().as_u16();
            let msg = format!("Soniox từ chối kết nối (HTTP {code}). Kiểm tra Soniox API key.");
            return if code >= 500 {
                lost(msg, false)
            } else {
                Outcome::Fatal(msg)
            };
        }
        Err(e) => return lost(format!("Không kết nối được Soniox: {e}"), false),
    };
    let (mut sink, mut stream) = ws.split();
    let cfg = config_message(
        &opts.api_key,
        SAMPLE_RATE,
        &opts.language_hints,
        opts.translate_to.as_deref(),
        opts.diarize,
        &opts.terms,
        &opts.context_text,
    );
    if sink.send(Message::Text(cfg.to_string())).await.is_err() {
        return lost("Không gửi được cấu hình tới Soniox.".into(), false);
    }
    if retry {
        on_event(SpeechEvent::Reconnected);
    }
    let mut keepalive = tokio::time::interval(std::time::Duration::from_secs(15));
    let mut ping_id: u64 = 0;
    let mut closing = false;
    let mut heard = false;
    loop {
        tokio::select! {
            chunk = rx.recv(), if !closing => match chunk {
                Some(bytes) => {
                    if sink.send(Message::Binary(bytes)).await.is_err() {
                        return lost("Mất kết nối Soniox.".into(), heard);
                    }
                }
                None => {
                    // Empty text frame ends the stream; keep reading until `finished`.
                    closing = true;
                    if sink.send(Message::Text(String::new())).await.is_err() { return Outcome::Finished; }
                }
            },
            msg = stream.next() => match msg {
                Some(Ok(Message::Text(t))) => {
                    heard = true;
                    let finished = t.contains("\"finished\":true") || t.contains("\"finished\": true");
                    match parse_response(&t) {
                        Some(Ok(batches)) => batches.into_iter().for_each(|b| on_event(SpeechEvent::Update(b))),
                        Some(Err(e)) => return Outcome::Fatal(e),
                        None => {}
                    }
                    if finished { return Outcome::Finished; }
                }
                Some(Ok(Message::Close(_))) | None => {
                    return if closing { Outcome::Finished } else { lost("Soniox đóng kết nối.".into(), heard) };
                }
                Some(Err(e)) => {
                    return if closing { Outcome::Finished } else { lost(format!("Mất kết nối Soniox: {e}"), heard) };
                }
                _ => {}
            },
            _ = keepalive.tick(), if !closing => {
                ping_id += 1;
                let _ = sink.send(Message::Text(json!({"type": "ping", "id": ping_id}).to_string())).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_original_translation_and_endpoint() {
        let m = r#"{"tokens":[
            {"text":"お仕事","is_final":true,"language":"ja","translation_status":"original"},
            {"text":"は？","is_final":true,"language":"ja","translation_status":"original"},
            {"text":"Bạn làm","is_final":true,"translation_status":"translation","language":"vi"},
            {"text":" nghề gì?","is_final":true,"translation_status":"translation","language":"vi"},
            {"text":"<end>","is_final":true},
            {"text":"で","is_final":false,"language":"ja","translation_status":"original"}
        ]}"#;
        let all = parse_response(m).unwrap().unwrap();
        assert_eq!(all.len(), 1);
        let b = &all[0];
        assert_eq!(b.final_text, "お仕事は？");
        assert_eq!(b.final_translation, "Bạn làm nghề gì?");
        assert_eq!(b.interim_text, "で");
        assert_eq!(b.language.as_deref(), Some("ja"));
        assert!(b.endpoint);
        assert_eq!(b.voice, None);
    }

    #[test]
    fn splits_batches_by_voice() {
        let m = r#"{"tokens":[
            {"text":"Thanks.","is_final":true,"speaker":"1","translation_status":"original"},
            {"text":"Cảm ơn.","is_final":true,"speaker":"1","translation_status":"translation"},
            {"text":" Mai,","is_final":true,"speaker":"2","translation_status":"original"},
            {"text":" any","is_final":false,"speaker":"2","translation_status":"original"},
            {"text":"<end>","is_final":true}
        ]}"#;
        let all = parse_response(m).unwrap().unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].voice.as_deref(), Some("1"));
        assert_eq!(all[0].final_translation, "Cảm ơn.");
        assert!(!all[0].endpoint);
        assert_eq!(all[1].voice.as_deref(), Some("2"));
        assert_eq!(all[1].final_text, " Mai,");
        assert_eq!(all[1].interim_text, " any");
        assert!(all[1].endpoint);
    }

    #[test]
    fn reports_errors() {
        let e =
            parse_response(r#"{"tokens":[],"error_code":401,"error_message":"bad key"}"#).unwrap();
        assert!(e.unwrap_err().contains("không hợp lệ"));
        assert!(parse_response(r#"{"type":"pong","id":1}"#).is_none());
    }

    #[test]
    fn config_has_translation_and_format() {
        let c = config_message(
            "k",
            16000,
            &["ja".into()],
            Some("vi"),
            true,
            &["Kubernetes".into(), " ".into()],
            "Phỏng vấn backend",
        );
        assert_eq!(c["context"]["terms"], json!(["Kubernetes"]));
        assert_eq!(c["context"]["text"], "Phỏng vấn backend");
        assert_eq!(c["enable_speaker_diarization"], true);
        assert_eq!(c["model"], MODEL);
        assert_eq!(c["audio_format"], "pcm_s16le");
        assert_eq!(c["translation"]["target_language"], "vi");
        assert_eq!(c["language_hints"][0], "ja");
        let plain = config_message("k", 16000, &[], None, false, &[], "  ");
        assert!(plain.get("context").is_none());
        assert!(plain.get("translation").is_none());
        assert!(plain.get("enable_speaker_diarization").is_none());
    }

    /// A fake Soniox that drops the first connection and answers on the second.
    #[tokio::test]
    async fn reconnects_after_a_dropped_connection() {
        use std::sync::Mutex;
        use tokio::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            // First connection: read the config, then hang up.
            let (s, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(s).await.unwrap();
            let _ = ws.next().await;
            drop(ws);
            // Second: send one finished turn.
            let (s, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(s).await.unwrap();
            let _ = ws.next().await;
            let msg = r#"{"tokens":[{"text":"Hi","is_final":true,"translation_status":"original"},{"text":"<end>","is_final":true}]}"#;
            ws.send(Message::Text(msg.into())).await.unwrap();
            let _ = ws.next().await;
        });
        std::env::set_var("LINGUA_STT_URL", format!("ws://{addr}"));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let opts = StreamOptions {
            api_key: "k".into(),
            language_hints: vec![],
            translate_to: None,
            diarize: false,
            terms: vec![],
            context_text: String::new(),
        };
        let tx = open(
            &Handle::current(),
            opts,
            Box::new(move |ev| log.lock().unwrap().push(format!("{ev:?}"))),
        );
        for _ in 0..60 {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            if seen.lock().unwrap().iter().any(|e| e.contains("Hi")) {
                break;
            }
        }
        drop(tx);
        let seen = seen.lock().unwrap().join(" | ");
        assert!(seen.contains("Reconnecting(1)"), "{seen}");
        assert!(seen.contains("Reconnected"), "{seen}");
        assert!(seen.contains("final_text: \"Hi\""), "{seen}");
    }
}
