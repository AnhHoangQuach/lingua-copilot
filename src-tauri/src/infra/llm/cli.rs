//! Claude Code and Codex, run as command-line tools on this computer. They use
//! the plan the user is signed in with, so no API key is needed, but each call
//! starts a process and is slower than calling an API.

use super::prompt::{
    build_user_message, output_schema, parse_suggestions, single_prompt, SYSTEM_PROMPT,
};
use crate::domain::conversation::Turn;
use crate::domain::settings::Settings;
use crate::domain::suggestion::SuggestResult;
use serde_json::Value;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

const TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    ClaudeCode,
    Codex,
}

impl Tool {
    fn program(self) -> &'static str {
        match self {
            Tool::ClaudeCode => "claude",
            Tool::Codex => "codex",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Tool::ClaudeCode => "Claude Code",
            Tool::Codex => "Codex",
        }
    }
}

/// Apps started from the Dock or Start menu get a short PATH, without the
/// folders where these CLIs are usually installed. Add those folders.
fn search_path() -> OsString {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let home =
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    if let Some(h) = &home {
        for sub in [
            ".local/bin",
            ".claude/local",
            ".npm-global/bin",
            ".bun/bin",
            ".volta/bin",
            ".cargo/bin",
        ] {
            dirs.push(h.join(sub));
        }
    }
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("npm"));
        }
    } else {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

fn find_program(name: &str, path: &OsString) -> Option<PathBuf> {
    let names: Vec<String> = if cfg!(windows) {
        vec![format!("{name}.exe"), format!("{name}.cmd")]
    } else {
        vec![name.to_string()]
    };
    std::env::split_paths(path)
        .flat_map(|dir| names.iter().map(move |n| dir.join(n)))
        .find(|p| p.is_file())
}

fn unique_name(prefix: &str) -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    format!(
        "{prefix}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    )
}

/// Arguments for one run. Codex also gets the paths of its schema and answer files.
pub fn args(
    tool: Tool,
    s: &Settings,
    schema_file: &Path,
    answer_file: &Path,
    dir: &Path,
) -> Vec<OsString> {
    let mut a: Vec<OsString> = Vec::new();
    match tool {
        Tool::ClaudeCode => {
            for x in ["-p", "--output-format", "json", "--json-schema"] {
                a.push(x.into());
            }
            a.push(output_schema().to_string().into());
            a.push("--system-prompt".into());
            a.push(SYSTEM_PROMPT.into());
            // A plain question: no tools, no MCP servers, no skills, nothing saved.
            for x in [
                "--tools",
                "",
                "--strict-mcp-config",
                "--disable-slash-commands",
                "--no-session-persistence",
            ] {
                a.push(x.into());
            }
        }
        Tool::Codex => {
            for x in [
                "exec",
                "--skip-git-repo-check",
                "--ephemeral",
                "--sandbox",
                "read-only",
                "--output-schema",
            ] {
                a.push(x.into());
            }
            a.push(schema_file.into());
            a.push("-o".into());
            a.push(answer_file.into());
            a.push("-C".into());
            a.push(dir.into());
        }
    }
    if !s.cli_model.trim().is_empty() {
        a.push("--model".into());
        a.push(s.cli_model.trim().into());
    }
    if tool == Tool::Codex {
        a.push("-".into()); // prompt on stdin
    }
    a
}

/// Claude Code prints one JSON object; the answer is in `structured_output`.
pub fn read_claude_output(stdout: &str) -> Result<SuggestResult, String> {
    let v: Value = serde_json::from_str(stdout.trim()).map_err(|_| {
        format!(
            "Claude Code trả về kết quả lạ: {}",
            stdout.chars().take(200).collect::<String>()
        )
    })?;
    if let Some(out) = v.get("structured_output").filter(|o| !o.is_null()) {
        return serde_json::from_value(out.clone())
            .map_err(|e| format!("Kết quả từ Claude Code không đọc được: {e}"));
    }
    let msg = v["result"].as_str().unwrap_or("không có kết quả");
    Err(format!("Claude Code: {msg}"))
}

pub async fn suggest(
    tool: Tool,
    turns: &[Turn],
    s: &Settings,
    work_dir: &Path,
) -> Result<SuggestResult, String> {
    let path = search_path();
    let program = find_program(tool.program(), &path).ok_or_else(|| {
        format!(
            "Không tìm thấy lệnh `{}`. Cài {} và đăng nhập trong Terminal trước.",
            tool.program(),
            tool.label()
        )
    })?;
    tokio::fs::create_dir_all(work_dir)
        .await
        .map_err(|e| e.to_string())?;
    let id = unique_name("reply");
    let schema_file = work_dir.join(format!("{id}.schema.json"));
    let answer_file = work_dir.join(format!("{id}.answer.json"));
    let stdin_text = match tool {
        Tool::ClaudeCode => build_user_message(turns, s),
        Tool::Codex => {
            tokio::fs::write(&schema_file, output_schema().to_string())
                .await
                .map_err(|e| e.to_string())?;
            single_prompt(turns, s)
        }
    };

    let mut cmd = Command::new(&program);
    cmd.args(args(tool, s, &schema_file, &answer_file, work_dir))
        .current_dir(work_dir)
        .env("PATH", &path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true); // a newer request aborts this one, and the process with it
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

    let result = run(cmd, stdin_text, tool).await;
    let answer = match (&result, tool) {
        (Ok(stdout), Tool::ClaudeCode) => read_claude_output(stdout),
        (Ok(_), Tool::Codex) => tokio::fs::read_to_string(&answer_file)
            .await
            .map_err(|_| "Codex không trả về câu trả lời.".to_string())
            .and_then(|t| parse_suggestions(&t, "Codex")),
        (Err(e), _) => Err(e.clone()),
    };
    let _ = tokio::fs::remove_file(&schema_file).await;
    let _ = tokio::fs::remove_file(&answer_file).await;
    answer
}

async fn run(mut cmd: Command, stdin_text: String, tool: Tool) -> Result<String, String> {
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Không chạy được {}: {e}", tool.label()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(stdin_text.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
    } // stdin closes here
    let out = tokio::time::timeout(TIMEOUT, child.wait_with_output())
        .await
        .map_err(|_| format!("{} phản hồi quá lâu.", tool.label()))?
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    if out.status.success() || (tool == Tool::ClaudeCode && !stdout.trim().is_empty()) {
        return Ok(stdout);
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let tail: String = stderr
        .trim()
        .lines()
        .rev()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(" ");
    Err(format!(
        "{} báo lỗi: {}",
        tool.label(),
        if tail.is_empty() {
            "không rõ lý do"
        } else {
            &tail
        }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_code_args_disable_tools() {
        let s = Settings {
            cli_model: "sonnet".into(),
            ..Settings::default()
        };
        let a: Vec<String> = args(
            Tool::ClaudeCode,
            &s,
            Path::new("s"),
            Path::new("a"),
            Path::new("d"),
        )
        .into_iter()
        .map(|x| x.to_string_lossy().into_owned())
        .collect();
        let at = |flag: &str| a.iter().position(|x| x == flag).unwrap();
        assert_eq!(a[at("--tools") + 1], "");
        assert_eq!(a[at("--model") + 1], "sonnet");
        assert_eq!(a[at("--output-format") + 1], "json");
    }

    #[test]
    fn codex_args_read_prompt_from_stdin() {
        let a: Vec<String> = args(
            Tool::Codex,
            &Settings::default(),
            Path::new("s.json"),
            Path::new("a.json"),
            Path::new("d"),
        )
        .into_iter()
        .map(|x| x.to_string_lossy().into_owned())
        .collect();
        assert_eq!(a[0], "exec");
        assert_eq!(a.last().unwrap(), "-");
        assert!(a.contains(&"--ephemeral".to_string()));
        assert!(!a.contains(&"--model".to_string()));
    }

    #[test]
    fn reads_claude_code_output() {
        let ok = r#"{"type":"result","is_error":false,"result":"","structured_output":{"heard_language":"en","heard_translation":"Chào","suggestions":[]}}"#;
        assert_eq!(read_claude_output(ok).unwrap().heard_language, "en");
        let err =
            r#"{"type":"result","is_error":true,"result":"Not logged in · Please run /login"}"#;
        assert!(read_claude_output(err)
            .unwrap_err()
            .contains("Not logged in"));
    }
}
