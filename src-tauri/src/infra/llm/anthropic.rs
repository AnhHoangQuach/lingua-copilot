//! Claude over the Anthropic Messages API (raw HTTP: there is no official
//! Anthropic SDK for Rust).

use super::prompt::{build_user_message, output_schema, parse_suggestions, SYSTEM_PROMPT};
use crate::domain::settings::Settings;
use crate::domain::suggestion::{SuggestRequest, SuggestResult};
use serde_json::{json, Value};

const API_URL: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2026-10-21";
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

pub fn build_body(req: &SuggestRequest, s: &Settings, with_fallback: bool) -> Value {
    let model = if s.model.is_empty() {
        "claude-opus-5-5"
    } else {
        &s.model
    };
    let mut body = json!({
        "model": model,
        "max_tokens": 4000,
        "system": [{"type": "text", "text": SYSTEM_PROMPT, "cache_control": {"type": "ephemeral"}}],
        "output_config": {
            "effort": "low",
            "format": {"type": "json_schema", "schema": output_schema()}
        },
        "messages": [{"role": "user", "content": build_user_message(req, s)}]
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

pub fn parse_response(v: &Value) -> Result<SuggestResult, String> {
    if v["stop_reason"] == "refusal" {
        return Err("Claude từ chối trả lời đoạn hội thoại này.".into());
    }
    let text: String = v["content"]
        .as_array()
        .map(|blocks| {
            blocks
                .iter()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str())
                .collect()
        })
        .unwrap_or_default();
    parse_suggestions(&text, "Claude")
}

pub async fn suggest(
    client: &reqwest::Client,
    req: &SuggestRequest,
    s: &Settings,
) -> Result<SuggestResult, String> {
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
        let mut req = client
            .post(&url)
            .header("x-api-key", &key)
            .header("anthropic-version", API_VERSION)
            .json(&build_body(req, s, with_fallback));
        if with_fallback {
            req = req.header("anthropic-beta", FALLBACK_BETA);
        }
        let resp = req.send().await.map_err(|e| {
            if e.is_timeout() {
                "Claude phản hồi quá lâu.".to_string()
            } else {
                "Không kết nối được tới Anthropic API.".to_string()
            }
        })?;
        let status = resp.status().as_u16();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status == 400 && with_fallback && text.to_lowercase().contains("fallback") {
            continue; // this model/account does not take server-side fallbacks: retry plain
        }
        if status != 200 {
            return Err(describe_status(status, &text));
        }
        let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        return parse_response(&v);
    }
    Err("Không gọi được Claude.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_shape() {
        let s = Settings::default();
        let b = build_body(&SuggestRequest::default(), &s, true);
        assert_eq!(b["model"], "claude-opus-5-5");
        assert_eq!(b["fallbacks"], "default");
        assert_eq!(b["output_config"]["effort"], "low");
        assert!(build_body(&SuggestRequest::default(), &s, false)
            .get("fallbacks")
            .is_none());
    }

    #[test]
    fn parses_and_detects_refusal() {
        let ok = json!({"stop_reason": "end_turn", "content": [{"type": "text", "text": "{\"heard_language\":\"en\",\"heard_translation\":\"Chào\",\"suggestions\":[{\"intent\":\"Đồng ý\",\"reply\":\"Sure\",\"meaning\":\"Được\",\"pronunciation\":\"\"}]}"}]});
        assert_eq!(parse_response(&ok).unwrap().suggestions.len(), 1);
        assert!(parse_response(&json!({"stop_reason": "refusal", "content": []})).is_err());
    }
}
