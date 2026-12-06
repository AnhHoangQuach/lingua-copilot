//! Reply suggestions from the provider the user picked in Settings.

mod anthropic;
mod claude_code;
mod cli;
mod openai_compat;
mod prompt;

use crate::app::ports::{BoxFuture, ModelCatalog, PartialSink, ReplySuggester, Summarizer};
use crate::domain::conversation::Turn;
use crate::domain::history::CallSummary;
use crate::domain::settings::{Provider, Settings};
use crate::domain::suggestion::{SuggestRequest, SuggestResult};
use std::path::PathBuf;
use std::time::Duration;

/// Adapter for `ReplySuggester` and `ModelCatalog`: routes each request to
/// Claude API, an OpenAI-compatible server, Claude Code or Codex.
pub struct LlmRouter {
    cloud: reqwest::Client,
    local: reqwest::Client,
    work_dir: PathBuf,
    /// Claude Code process started ahead of the next question.
    warm: std::sync::Arc<claude_code::Warm>,
}

impl LlmRouter {
    /// `work_dir` holds the short-lived files the CLIs need.
    pub fn new(work_dir: PathBuf) -> Self {
        let client = |secs| {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(secs))
                .build()
                .expect("http client")
        };
        // Local models on a laptop can take a while.
        Self {
            cloud: client(60),
            local: client(180),
            work_dir,
            warm: Default::default(),
        }
    }
}

impl LlmRouter {
    /// Send a prompt to the provider picked in Settings and get its JSON back.
    async fn complete(
        &self,
        p: &prompt::Prompt,
        s: &Settings,
        partial: Option<&PartialSink>,
    ) -> Result<serde_json::Value, String> {
        match s.provider {
            Provider::Anthropic => anthropic::complete(&self.cloud, p, s, partial).await,
            Provider::OpenaiCompatible => openai_compat::complete(&self.local, p, s).await,
            Provider::ClaudeCode => {
                claude_code::complete(p, s, &self.work_dir, &self.warm, partial).await
            }
            Provider::Codex => cli::complete(p, s, &self.work_dir).await,
        }
    }
}

fn who(s: &Settings) -> &'static str {
    match s.provider {
        Provider::Anthropic => "Claude",
        Provider::OpenaiCompatible => "model local",
        Provider::ClaudeCode => "Claude Code",
        Provider::Codex => "Codex",
    }
}

impl ReplySuggester for LlmRouter {
    fn suggest<'a>(
        &'a self,
        req: &'a SuggestRequest,
        s: &'a Settings,
        partial: PartialSink,
    ) -> BoxFuture<'a, Result<SuggestResult, String>> {
        Box::pin(async move {
            let v = self
                .complete(&prompt::reply_prompt(req, s), s, Some(&partial))
                .await?;
            prompt::read_answer(v, who(s))
        })
    }
}

impl Summarizer for LlmRouter {
    fn summarize<'a>(
        &'a self,
        turns: &'a [Turn],
        s: &'a Settings,
    ) -> BoxFuture<'a, Result<CallSummary, String>> {
        Box::pin(async move {
            let v = self
                .complete(&prompt::summary_prompt(turns, s), s, None)
                .await?;
            prompt::read_answer(v, who(s))
        })
    }
}

impl ModelCatalog for LlmRouter {
    fn list_models(
        &self,
        base_url: String,
        api_key: String,
    ) -> BoxFuture<'_, Result<Vec<String>, String>> {
        Box::pin(async move { openai_compat::list_models(&self.local, &base_url, &api_key).await })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::conversation::Conversation;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const ANSWER: &str = r#"{"heard_language":"en","heard_translation":"Chào bạn","suggestions":[{"intent":"Chào","reply":"Nice to meet you too!","meaning":"Rất vui được gặp bạn","pronunciation":""}]}"#;

    fn turns() -> Vec<Turn> {
        vec![Conversation::sample_turn("Nice to meet you", "en")]
    }

    /// A tiny OpenAI-compatible server that, like some local servers,
    /// refuses `json_schema` and only takes JSON mode. Records request bodies.
    async fn mock_server() -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            loop {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 8192];
                let (head, body) = loop {
                    let n = sock.read(&mut chunk).await.unwrap();
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf).to_string();
                    if let Some(i) = text.find("\r\n\r\n") {
                        let len = text[..i]
                            .lines()
                            .find_map(|l| {
                                l.to_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if buf.len() >= i + 4 + len {
                            break (text[..i].to_string(), text[i + 4..].to_string());
                        }
                    }
                };
                let (status, reply) = if head.starts_with("GET /v1/models") {
                    (
                        200,
                        r#"{"data":[{"id":"qwen3:8b"},{"id":"gemma3:4b"}]}"#.to_string(),
                    )
                } else if body.contains("json_schema") {
                    (
                        400,
                        r#"{"error":{"message":"response_format json_schema not supported"}}"#
                            .to_string(),
                    )
                } else {
                    let content = format!("```json\n{ANSWER}\n```");
                    (200, serde_json::json!({"choices":[{"message":{"role":"assistant","content":content}}]}).to_string())
                };
                log.lock().unwrap().push(body);
                let resp = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                    reply.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });
        (base, seen)
    }

    #[tokio::test]
    async fn local_model_falls_back_to_json_mode_and_lists_models() {
        let (base, seen) = mock_server().await;
        let router = LlmRouter::new(std::env::temp_dir());
        let s = Settings {
            provider: Provider::OpenaiCompatible,
            local_base_url: base.clone(),
            local_model: "qwen3:8b".into(),
            ..Settings::default()
        };
        let r = router
            .suggest(&SuggestRequest::replies(turns()), &s, Arc::new(|_| {}))
            .await
            .unwrap();
        assert_eq!(r.suggestions[0].reply, "Nice to meet you too!");
        let bodies = seen.lock().unwrap().clone();
        assert_eq!(bodies.len(), 2, "schema attempt, then JSON mode");
        assert!(bodies[1].contains("json_object"));

        let models = router.list_models(base, String::new()).await.unwrap();
        assert_eq!(models, vec!["gemma3:4b", "qwen3:8b"]);
    }

    #[tokio::test]
    async fn local_model_reports_a_server_that_is_not_running() {
        let router = LlmRouter::new(std::env::temp_dir());
        let s = Settings {
            provider: Provider::OpenaiCompatible,
            local_base_url: "http://127.0.0.1:9/v1".into(),
            local_model: "x".into(),
            ..Settings::default()
        };
        let err = router
            .suggest(&SuggestRequest::replies(turns()), &s, Arc::new(|_| {}))
            .await
            .unwrap_err();
        assert!(err.contains("Ollama"), "{err}");
    }

    /// Fake `claude` and `codex` executables check their arguments and answer
    /// the way the real tools do.
    #[cfg(unix)]
    #[tokio::test]
    async fn claude_code_and_codex_cli() {
        use std::os::unix::fs::PermissionsExt;
        let bin = std::env::temp_dir().join(format!("lingua-fake-cli-{}", std::process::id()));
        std::fs::create_dir_all(&bin).unwrap();
        let result = serde_json::to_string(ANSWER).unwrap();
        let claude = format!(
            "#!/bin/sh\ncase \"$*\" in *stream-json*--tools*) ;; *) echo bad args >&2; exit 2;; esac\nread -r line\ncase \"$line\" in *'\"type\":\"user\"'*) ;; *) echo bad input >&2; exit 3;; esac\necho '{{\"type\":\"stream_event\",\"parent_tool_use_id\":null,\"event\":{{\"type\":\"content_block_delta\",\"delta\":{{\"type\":\"text_delta\",\"text\":\"{{}}\"}}}}}}'\necho '{{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":{result}}}'\n"
        );
        let codex = format!(
            "#!/bin/sh\nout=''\nwhile [ $# -gt 0 ]; do [ \"$1\" = -o ] && out=$2; shift; done\nprompt=$(cat)\ncase \"$prompt\" in *JSON\\ Schema*) ;; *) echo no schema in prompt >&2; exit 3;; esac\necho '{ANSWER}' > \"$out\"\n"
        );
        for (name, script) in [("claude", claude), ("codex", codex)] {
            let p = bin.join(name);
            std::fs::write(&p, script).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let old_path = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs = vec![bin.clone()];
        dirs.extend(std::env::split_paths(&old_path));
        std::env::set_var("PATH", std::env::join_paths(dirs).unwrap());

        let router = LlmRouter::new(bin.join("work"));
        for provider in [Provider::ClaudeCode, Provider::Codex] {
            let s = Settings {
                provider,
                ..Settings::default()
            };
            let r = router
                .suggest(&SuggestRequest::replies(turns()), &s, Arc::new(|_| {}))
                .await;
            assert_eq!(r.unwrap().heard_translation, "Chào bạn", "{provider:?}");
        }
        // Temporary files are cleaned up.
        assert_eq!(std::fs::read_dir(bin.join("work")).unwrap().count(), 0);

        std::env::set_var("PATH", old_path);
        let _ = std::fs::remove_dir_all(&bin);
    }
}
