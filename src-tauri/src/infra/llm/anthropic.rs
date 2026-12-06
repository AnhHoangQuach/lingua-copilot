//! Claude over the Anthropic Messages API (raw HTTP: there is no official
//! Anthropic SDK for Rust).

use super::prompt::{parse_json, parse_partial, Prompt};
use crate::app::ports::PartialSink;
use crate::domain::settings::Settings;
use futures_util::StreamExt;
use serde_json::{json, Value};

const API_URL: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2026-10-21";
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

pub fn build_body(p: &Prompt, s: &Settings, with_fallback: bool) -> Value {
    let model = if s.model.is_empty() {
        "claude-opus-5-5"
    } else {
        &s.model
    };
    let mut body = json!({
        "model": model,
        "max_tokens": 4000,
        "system": [{"type": "text", "text": p.system, "cache_control": {"type": "ephemeral"}}],
        "output_config": {
            "effort": "low",
            "format": {"type": "json_schema", "schema": p.schema}
        },
        "messages": [{"role": "user", "content": p.user}],
        "stream": true
    });
    if with_fallback {
        body["fallbacks"] = json!("default");
    }
    body
}

fn describe_status(status: u16, body: &str) -> String {
    let msg = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(String::from))
        .unwrap_or_else(|| body.chars().take(200).collect());
    match status {
        401 => "Anthropic API key không hợp lệ.".into(),
        403 => "Key không có quyền dùng model này.".into(),
        404 => "Không tìm thấy model. Kiểm tra lại tên model trong Cài đặt.".into(),
        429 => "Đang bị giới hạn tốc độ, thử lại sau vài giây.".into(),
        529 => "Claude đang quá tải, thử lại sau vài giây.".into(),
        _ => format!("Lỗi Claude API ({status}): {msg}"),
    }
}

/// Read the server-sent events of a streamed answer, passing each newly
/// completed suggestion card to `partial`. Returns the whole answer text.
async fn read_stream(
    resp: reqwest::Response,
    partial: Option<&PartialSink>,
) -> Result<String, String> {
    let mut text = String::new();
    let mut buf = String::new();
    let mut shown = 0;
    let mut body = resp.bytes_stream();
    while let Some(chunk) = body.next().await {
        let chunk = chunk.map_err(|_| "Mất kết nối với Anthropic API.".to_string())?;
        buf.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(end) = buf.find("\n\n") {
            let event: String = buf.drain(..end + 2).collect();
            for data in event.lines().filter_map(|l| l.strip_prefix("data:")) {
                let Ok(v) = serde_json::from_str::<Value>(data.trim()) else {
                    continue;
                };
                match v["type"].as_str() {
                    Some("content_block_delta") if v["delta"]["type"] == "text_delta" => {
                        text.push_str(v["delta"]["text"].as_str().unwrap_or_default());
                        if let Some(r) = partial.and_then(|_| parse_partial(&text)) {
                            if r.suggestions.len() > shown {
                                shown = r.suggestions.len();
                                partial.unwrap()(r);
                            }
                        }
                    }
                    Some("message_delta") if v["delta"]["stop_reason"] == "refusal" => {
                        return Err("Claude từ chối trả lời đoạn hội thoại này.".into());
                    }
                    Some("error") => {
                        let msg = v["error"]["message"].as_str().unwrap_or("lỗi không rõ");
                        return Err(format!("Lỗi Claude API: {msg}"));
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(text)
}

/// Ask Claude; `partial` gets reply cards while they stream in.
pub async fn complete(
    client: &reqwest::Client,
    p: &Prompt,
    s: &Settings,
    partial: Option<&PartialSink>,
) -> Result<Value, String> {
    let key = if s.anthropic_key.is_empty() {
        std::env::var("ANTHROPIC_API_KEY").unwrap_or_default()
    } else {
        s.anthropic_key.clone()
    };
    if key.is_empty() {
        return Err("Chưa có Anthropic API key. Mở Cài đặt để nhập.".into());
    }
    let url = std::env::var("ANTHROPIC_BASE_URL")
        .map(|b| format!("{}/v1/messages", b.trim_end_matches('/')))
        .unwrap_or_else(|_| API_URL.to_string());

    for with_fallback in [true, false] {
        let mut request = client
            .post(&url)
            .header("x-api-key", &key)
            .header("anthropic-version", API_VERSION)
            .json(&build_body(p, s, with_fallback));
        if with_fallback {
            request = request.header("anthropic-beta", FALLBACK_BETA);
        }
        let resp = request.send().await.map_err(|e| {
            if e.is_timeout() {
                "Claude phản hồi quá lâu.".to_string()
            } else {
                "Không kết nối được tới Anthropic API.".to_string()
            }
        })?;
        let status = resp.status().as_u16();
        if status != 200 {
            let text = resp.text().await.map_err(|e| e.to_string())?;
            if status == 400 && with_fallback && text.to_lowercase().contains("fallback") {
                continue; // this model/account does not take server-side fallbacks: retry plain
            }
            return Err(describe_status(status, &text));
        }
        let text = read_stream(resp, partial).await?;
        return parse_json(&text, "Claude");
    }
    Err("Không gọi được Claude.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::suggestion::{SuggestRequest, SuggestResult};
    use crate::infra::llm::prompt::reply_prompt;

    #[test]
    fn body_shape() {
        let s = Settings::default();
        let b = build_body(&reply_prompt(&SuggestRequest::default(), &s), &s, true);
        assert_eq!(b["model"], "claude-opus-5-5");
        assert_eq!(b["fallbacks"], "default");
        assert_eq!(b["output_config"]["effort"], "low");
        assert!(
            build_body(&reply_prompt(&SuggestRequest::default(), &s), &s, false)
                .get("fallbacks")
                .is_none()
        );
    }

    /// A fake Messages API that streams the answer in small pieces.
    #[tokio::test]
    async fn streams_cards_as_they_complete() {
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let answer = r#"{"heard_language":"en","heard_translation":"Chào","addressed_to_me":true,"addressed_reason":"","suggestions":[{"intent":"A","reply":"One","meaning":"m","pronunciation":""},{"intent":"B","reply":"Two","meaning":"m","pronunciation":""}]}"#;
        let mut sse = String::from("event: message_start\ndata: {\"type\":\"message_start\"}\n\n");
        for piece in answer.as_bytes().chunks(17) {
            let delta = json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": String::from_utf8_lossy(piece)}});
            sse.push_str(&format!("event: content_block_delta\ndata: {delta}\n\n"));
        }
        sse.push_str("event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n");
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 65536];
            let _ = sock.read(&mut buf).await;
            let head = format!("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", sse.len());
            sock.write_all(head.as_bytes()).await.unwrap();
            for part in sse.as_bytes().chunks(50) {
                sock.write_all(part).await.unwrap();
                sock.flush().await.unwrap();
            }
        });
        std::env::set_var("ANTHROPIC_BASE_URL", &base);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let partial: PartialSink =
            Arc::new(move |r: SuggestResult| log.lock().unwrap().push(r.suggestions.len()));
        let s = Settings {
            anthropic_key: "k".into(),
            ..Settings::default()
        };
        let p = reply_prompt(&SuggestRequest::default(), &s);
        let v = complete(&reqwest::Client::new(), &p, &s, Some(&partial))
            .await
            .unwrap();
        let r: SuggestResult = serde_json::from_value(v).unwrap();
        std::env::remove_var("ANTHROPIC_BASE_URL");
        assert_eq!(r.suggestions.len(), 2);
        assert!(!r.partial);
        assert_eq!(*seen.lock().unwrap(), vec![1, 2]);
    }
}
