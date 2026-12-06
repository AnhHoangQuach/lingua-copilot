//! Codex, run as a command-line tool on this computer with the plan the user is
//! signed in with, so no API key is needed. Also the PATH lookup that Claude
//! Code shares.

use super::prompt::{parse_json, Prompt};
use crate::domain::settings::Settings;
use serde_json::Value;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

const TIMEOUT: Duration = Duration::from_secs(120);

/// Apps started from the Dock or Start menu get a short PATH, without the
/// folders where these CLIs are usually installed. Add those folders.
pub(super) fn search_path() -> OsString {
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

pub(super) fn find_program(name: &str, path: &OsString) -> Option<PathBuf> {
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

/// Arguments for one run, with the paths of the schema and answer files.
pub fn args(s: &Settings, schema_file: &Path, answer_file: &Path, dir: &Path) -> Vec<OsString> {
    let mut a: Vec<OsString> = [
        "exec",
        "--skip-git-repo-check",
        "--ephemeral",
        "--sandbox",
        "read-only",
        "--output-schema",
    ]
    .map(OsString::from)
    .to_vec();
    a.push(schema_file.into());
    a.push("-o".into());
    a.push(answer_file.into());
    a.push("-C".into());
    a.push(dir.into());
    if !s.cli_model.trim().is_empty() {
        a.push("--model".into());
        a.push(s.cli_model.trim().into());
    }
    a.push("-".into()); // prompt on stdin
    a
}

pub async fn complete(p: &Prompt, s: &Settings, work_dir: &Path) -> Result<Value, String> {
    let path = search_path();
    let program = find_program("codex", &path).ok_or_else(|| {
        "Không tìm thấy lệnh `codex`. Cài Codex và đăng nhập trong Terminal trước.".to_string()
    })?;
    tokio::fs::create_dir_all(work_dir)
        .await
        .map_err(|e| e.to_string())?;
    let id = unique_name("reply");
    let schema_file = work_dir.join(format!("{id}.schema.json"));
    let answer_file = work_dir.join(format!("{id}.answer.json"));
    tokio::fs::write(&schema_file, p.schema.to_string())
        .await
        .map_err(|e| e.to_string())?;

    let mut cmd = Command::new(&program);
    cmd.args(args(s, &schema_file, &answer_file, work_dir))
        .current_dir(work_dir)
        .env("PATH", &path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true); // a newer request aborts this one, and the process with it
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

    let answer = match run(cmd, p.single()).await {
        Ok(_) => tokio::fs::read_to_string(&answer_file)
            .await
            .map_err(|_| "Codex không trả về câu trả lời.".to_string())
            .and_then(|t| parse_json(&t, "Codex")),
        Err(e) => Err(e),
    };
    let _ = tokio::fs::remove_file(&schema_file).await;
    let _ = tokio::fs::remove_file(&answer_file).await;
    answer
}

async fn run(mut cmd: Command, stdin_text: String) -> Result<String, String> {
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Không chạy được Codex: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(stdin_text.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
    } // stdin closes here
    let out = tokio::time::timeout(TIMEOUT, child.wait_with_output())
        .await
        .map_err(|_| "Codex phản hồi quá lâu.".to_string())?
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    if out.status.success() {
        return Ok(stdout);
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let tail: Vec<&str> = stderr.trim().lines().rev().take(3).collect();
    let tail: Vec<&str> = tail.into_iter().rev().collect();
    Err(format!(
        "Codex báo lỗi: {}",
        if tail.is_empty() {
            "không rõ lý do".to_string()
        } else {
            tail.join(" ")
        }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_args_read_prompt_from_stdin() {
        let a: Vec<String> = args(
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
}
