//! Any server that speaks the OpenAI Chat Completions API: Ollama, LM Studio,
//! llama.cpp, vLLM, Jan, or a cloud provider.

use super::prompt::{build_user_message, output_schema, parse_suggestions, SYSTEM_PROMPT};
use crate::domain::settings::Settings;
use crate::domain::suggestion::{SuggestRequest, SuggestResult};
use serde_json::{json, Value};

fn endpoint(base_url: &str, path: &str) -> String {
    format!("{}/{path}", base_url.trim().trim_end_matches('/'))
}

/// `structured` asks the server to enforce the schema. Servers without
/// schema support get JSON mode, and the schema is in the prompt either way.
pub fn build_body(req: &SuggestRequest, s: &Settings, structured: bool) -> Value {
    let system = format!(
        "{SYSTEM_PROMPT}\n\nAnswer with only one JSON object matching this JSON Schema:\n{}",
        output_schema()
    );
    let response_format = if structured {
        json!({"type": "json_schema", "json_schema": {"name": "reply_suggestions", "strict": true, "schema": output_schema()}})
    } else {
        json!({"type": "json_object"})
    };
    json!({
        "model": s.local_model.trim(),
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": build_user_message(req, s)}
        ],
        "temperature": 0.4,
        "stream": false,
        "response_format": response_format
    })
}

fn connect_error(base_url: &str, e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "Model local phản hồi quá lâu. Thử model nhỏ hơn.".into()
    } else {
        format!("Không kết nối được tới {base_url}. Ollama hoặc LM Studio đã chạy chưa?")
    }
}

fn describe_status(status: u16, body: &str) -> String {
    let msg = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v["error"]["message"]
                .as_str()
                .or(v["error"].as_str())
                .map(String::from)
        })
        .unwrap_or_else(|| body.chars().take(200).collect());
    match status {
        401 | 403 => "Máy chủ từ chối API key.".into(),
        404 => format!("Không tìm thấy model hoặc địa chỉ API: {msg}"),
        _ => format!("Lỗi từ máy chủ model ({status}): {msg}"),
    }
}

pub async fn suggest(
    http: &reqwest::Client,
    req: &SuggestRequest,
    s: &Settings,
) -> Result<SuggestResult, String> {
    if s.local_model.trim().is_empty() {
        return Err("Chưa chọn model local. Mở Cài đặt để chọn.".into());
    }
    let url = endpoint(&s.local_base_url, "chat/completions");
    for structured in [true, false] {
        let mut req = http.post(&url).json(&build_body(req, s, structured));
        if !s.local_api_key.is_empty() {
            req = req.bearer_auth(&s.local_api_key);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| connect_error(&s.local_base_url, &e))?;
        let status = resp.status().as_u16();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if structured && (status == 400 || status == 422) {
            continue; // no json_schema support here: retry in JSON mode
        }
        if status != 200 {
            return Err(describe_status(status, &text));
        }
        let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let content = v["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or_default();
        return parse_suggestions(content, "model local");
    }
    Err("Không gọi được model local.".into())
}

pub async fn list_models(
    http: &reqwest::Client,
    base_url: &str,
    api_key: &str,
) -> Result<Vec<String>, String> {
    let mut req = http.get(endpoint(base_url, "models"));
    if !api_key.is_empty() {
        req = req.bearer_auth(api_key);
    }
    let resp = req.send().await.map_err(|e| connect_error(base_url, &e))?;
    let status = resp.status().as_u16();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if status != 200 {
        return Err(describe_status(status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut ids: Vec<String> = v["data"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| m["id"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_uses_schema_then_json_mode() {
        let s = Settings {
            local_model: "qwen3:8b".into(),
            ..Settings::default()
        };
        let b = build_body(&SuggestRequest::default(), &s, true);
        assert_eq!(b["model"], "qwen3:8b");
        assert_eq!(b["response_format"]["type"], "json_schema");
        assert_eq!(
            b["response_format"]["json_schema"]["schema"],
            output_schema()
        );
        assert_eq!(
            build_body(&SuggestRequest::default(), &s, false)["response_format"]["type"],
            "json_object"
        );
        assert_eq!(
            endpoint("http://localhost:11434/v1/", "models"),
            "http://localhost:11434/v1/models"
        );
    }
}
