//! Claude Code, run as `claude -p` on this computer with the user's own plan.
//!
//! Two things keep it quick:
//! - The answer streams (`stream-json`), so the first reply card shows as soon
//!   as Claude has written it, the same way the Claude API provider does.
//! - The next process is started ahead of time. Starting `claude` (Node,
//!   settings, hooks, sign-in) takes a second or more; a warm process has done
//!   all that and is only waiting for the question on stdin. Each process
//!   answers one question and exits, so no conversation piles up in it.

use super::cli::{find_program, search_path};
use super::prompt::{parse_json, parse_partial, Prompt};
use crate::app::ports::PartialSink;
use crate::domain::settings::Settings;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

const TIMEOUT: Duration = Duration::from_secs(120);

/// Reply cards are short: the fastest model is the right default. Anything
/// typed in Settings (for example `sonnet`) wins.
const DEFAULT_REPLY_MODEL: &str = "haiku";

/// One process started ahead of time, and the arguments it was started with.
#[derive(Default)]
pub struct Warm(Mutex<Option<(Vec<OsString>, Child)>>);

pub fn args(s: &Settings, p: &Prompt) -> Vec<OsString> {
    let mut a: Vec<OsString> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--system-prompt",
    ]
    .map(OsString::from)
    .to_vec();
    // No --json-schema: Claude Code holds a schema answer back until it is
    // complete, which defeats streaming. The schema goes in the instructions.
    a.push(
        format!(
            "{}\n\nAnswer with only one JSON object matching this JSON Schema, no other text, no code fence:\n{}",
            p.system, p.schema
        )
        .into(),
    );
    // A plain question: no tools, no MCP servers, no skills, nothing saved,
    // and little thinking.
    for x in [
        "--tools",
        "",
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--no-session-persistence",
        "--effort",
        "low",
    ] {
        a.push(x.into());
    }
    let model = match s.cli_model.trim() {
        "" if p.name == "reply_suggestions" => DEFAULT_REPLY_MODEL,
        m => m,
    };
    if !model.is_empty() {
        a.push("--model".into());
        a.push(model.into());
    }
    a
}

/// The question, as one stream-json input line.
pub fn input_line(p: &Prompt) -> String {
    let msg = json!({"type": "user", "message": {"role": "user", "content": p.user}});
    format!("{msg}\n")
}

fn spawn(program: &Path, path: &OsString, args: &[OsString], dir: &Path) -> Result<Child, String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(dir)
        .env("PATH", path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true); // a newer request aborts this one, and the process with it
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    cmd.spawn()
        .map_err(|e| format!("Không chạy được Claude Code: {e}"))
}

/// Ask Claude Code; `partial` gets reply cards while they stream in.
pub async fn complete(
    p: &Prompt,
    s: &Settings,
    work_dir: &Path,
    warm: &Arc<Warm>,
    partial: Option<&PartialSink>,
) -> Result<Value, String> {
    let path = search_path();
    let program = find_program("claude", &path).ok_or_else(|| {
        "Không tìm thấy lệnh `claude`. Cài Claude Code và đăng nhập trong Terminal trước."
            .to_string()
    })?;
    tokio::fs::create_dir_all(work_dir)
        .await
        .map_err(|e| e.to_string())?;
    let args = args(s, p);

    // Use the warm process if it was started for the same question type and
    // is still alive; start a fresh one otherwise.
    let ready = warm.0.lock().await.take();
    let mut child = match ready {
        Some((a, mut c)) if a == args => match c.try_wait() {
            Ok(None) => c,
            _ => spawn(&program, &path, &args, work_dir)?,
        },
        _ => spawn(&program, &path, &args, work_dir)?,
    };
    // Warm up the next one while this one answers.
    if p.name == "reply_suggestions" {
        if let Ok(next) = spawn(&program, &path, &args, work_dir) {
            *warm.0.lock().await = Some((args.clone(), next));
        }
    }

    let mut stdin = child
        .stdin
        .take()
        .ok_or("Claude Code không nhận câu hỏi.")?;
    stdin
        .write_all(input_line(p).as_bytes())
        .await
        .map_err(|e| format!("Claude Code không nhận câu hỏi: {e}"))?;
    drop(stdin); // one question, then the process ends

    let stderr = child.stderr.take();
    let stderr_text = tokio::spawn(async move {
        let mut t = String::new();
        if let Some(mut e) = stderr {
            let _ = e.read_to_string(&mut t).await;
        }
        t
    });
    let stdout = child.stdout.take().ok_or("Claude Code không trả lời.")?;
    let answer = tokio::time::timeout(TIMEOUT, read_stream(stdout, partial))
        .await
        .map_err(|_| "Claude Code phản hồi quá lâu.".to_string())?;
    let _ = child.wait().await;
    match answer {
        Ok(Some(v)) => Ok(v),
        Ok(None) => Err(stderr_error(&stderr_text.await.unwrap_or_default())),
        Err(e) => Err(e),
    }
}

fn stderr_error(stderr: &str) -> String {
    let tail: Vec<&str> = stderr.trim().lines().rev().take(3).collect();
    let tail: Vec<&str> = tail.into_iter().rev().collect();
    if tail.is_empty() {
        "Claude Code dừng mà không trả lời.".into()
    } else {
        format!("Claude Code báo lỗi: {}", tail.join(" "))
    }
}

/// Read Claude Code's event lines until its `result`. Ok(None) means the
/// process ended without one.
async fn read_stream(
    stdout: tokio::process::ChildStdout,
    partial: Option<&PartialSink>,
) -> Result<Option<Value>, String> {
    let mut lines = BufReader::new(stdout).lines();
    let mut text = String::new();
    let mut shown = 0;
    while let Ok(Some(line)) = lines.next_line().await {
        match read_event(&line, &mut text) {
            Event::Text => {
                if let Some(r) = partial.and_then(|_| parse_partial(&text)) {
                    if r.suggestions.len() > shown {
                        shown = r.suggestions.len();
                        partial.unwrap()(r);
                    }
                }
            }
            Event::Done(r) => return r.map(Some),
            Event::Other => {}
        }
    }
    Ok(None)
}

pub enum Event {
    /// More answer text arrived.
    Text,
    /// The run ended, with the answer or an error.
    Done(Result<Value, String>),
    Other,
}

/// Handle one line of `--output-format stream-json`.
pub fn read_event(line: &str, text: &mut String) -> Event {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return Event::Other;
    };
    match v["type"].as_str() {
        Some("stream_event")
            if v["event"]["type"] == "content_block_delta"
                && v["event"]["delta"]["type"] == "text_delta"
                && v["parent_tool_use_id"].is_null() =>
        {
            text.push_str(v["event"]["delta"]["text"].as_str().unwrap_or_default());
            Event::Text
        }
        Some("result") => {
            let result = v["result"].as_str().unwrap_or_default();
            if v["is_error"] == true || v["subtype"].as_str().is_some_and(|s| s != "success") {
                let msg = if result.is_empty() {
                    "không có kết quả"
                } else {
                    result
                };
                return Event::Done(Err(format!("Claude Code: {msg}")));
            }
            // The result carries the whole answer; fall back to what streamed.
            let answer = if result.trim().is_empty() {
                text.as_str()
            } else {
                result
            };
            Event::Done(parse_json(answer, "Claude Code"))
        }
        _ => Event::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::suggestion::SuggestRequest;
    use crate::infra::llm::prompt::{reply_prompt, summary_prompt};

    fn strings(a: Vec<OsString>) -> Vec<String> {
        a.into_iter()
            .map(|x| x.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn streams_without_tools_and_defaults_to_a_fast_model() {
        let p = reply_prompt(&SuggestRequest::default(), &Settings::default());
        let a = strings(args(&Settings::default(), &p));
        let at = |flag: &str| a.iter().position(|x| x == flag).unwrap();
        assert_eq!(a[at("--tools") + 1], "");
        assert_eq!(a[at("--output-format") + 1], "stream-json");
        assert_eq!(a[at("--input-format") + 1], "stream-json");
        assert_eq!(a[at("--model") + 1], "haiku");
        assert!(a[at("--system-prompt") + 1].contains("JSON Schema"));
        assert!(!a.contains(&"--json-schema".to_string()));

        let s = Settings {
            cli_model: "sonnet".into(),
            ..Settings::default()
        };
        assert_eq!(strings(args(&s, &p))[at("--model") + 1], "sonnet");
        // Summaries keep the plan's default model.
        let sum = strings(args(&Settings::default(), &summary_prompt(&[], &s)));
        assert!(!sum.contains(&"--model".to_string()));
    }

    #[test]
    fn input_is_one_user_message() {
        let p = reply_prompt(&SuggestRequest::default(), &Settings::default());
        let line = input_line(&p);
        assert!(line.ends_with('\n') && line.matches('\n').count() == 1);
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["message"]["content"], p.user.as_str());
    }

    #[test]
    fn reads_stream_events() {
        let mut text = String::new();
        let delta = r#"{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"{\"a\":"}}}"#;
        assert!(matches!(read_event(delta, &mut text), Event::Text));
        assert_eq!(text, "{\"a\":");
        let ok = r#"{"type":"result","subtype":"success","is_error":false,"result":"{\"a\":1}"}"#;
        match read_event(ok, &mut text) {
            Event::Done(Ok(v)) => assert_eq!(v["a"], 1),
            _ => panic!(),
        }
        let err = r#"{"type":"result","subtype":"success","is_error":true,"result":"Not logged in · Please run /login"}"#;
        match read_event(err, &mut text) {
            Event::Done(Err(e)) => assert!(e.contains("Not logged in")),
            _ => panic!(),
        }
        assert!(matches!(read_event("not json", &mut text), Event::Other));
    }
}
