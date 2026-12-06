//! Commands the webview calls with `invoke`. Each one only unpacks arguments.

use crate::app::Copilot;
use crate::domain::audio::SourceList;
use crate::domain::history::{CallListItem, CallRecord};
use crate::domain::settings::Settings;
use crate::domain::suggestion::SuggestResult;
use serde::Deserialize;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

type Core<'a> = State<'a, Arc<Copilot>>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartArgs {
    them_source: String,
    mic_source: Option<String>,
}

#[tauri::command]
pub fn get_settings(core: Core) -> Settings {
    core.settings()
}

#[tauri::command]
pub fn save_settings(core: Core, settings: Settings) -> Result<Settings, String> {
    core.save_settings(settings)
}

/// Async so device discovery runs off the main thread.
#[tauri::command]
pub async fn list_sources(core: Core<'_>) -> Result<SourceList, String> {
    Ok(core.list_sources())
}

#[tauri::command]
pub async fn start_session(core: Core<'_>, args: StartArgs) -> Result<(), String> {
    core.inner()
        .start_listening(args.them_source, args.mic_source)
        .await
}

#[tauri::command]
pub fn stop_session(core: Core) {
    core.stop_listening();
}

#[tauri::command]
pub fn clear_conversation(core: Core) {
    core.clear_conversation();
}

#[tauri::command]
pub fn suggest_now(core: Core) {
    core.inner().request_suggestions(true);
}

#[tauri::command]
pub async fn list_models(
    core: Core<'_>,
    base_url: String,
    api_key: String,
) -> Result<Vec<String>, String> {
    core.list_models(base_url, api_key).await
}

/// Runs the provider in the Settings form (not yet saved) on a sample turn.
#[tauri::command]
pub async fn try_provider(core: Core<'_>, settings: Settings) -> Result<SuggestResult, String> {
    core.try_provider(settings).await
}

#[tauri::command]
pub fn copy_text(app: AppHandle, text: String) -> Result<(), String> {
    app.clipboard().write_text(text).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_window_size(app: AppHandle, width: f64, height: f64) -> Result<(), String> {
    super::window::resize(&app, width, height)
}

#[tauri::command]
pub fn rename_speaker(core: Core, voice: String, name: String) {
    core.rename_speaker(&voice, &name);
}

#[tauri::command]
pub fn quick_ask(core: Core, text: String) {
    core.inner().quick_ask(text);
}

#[tauri::command]
pub fn use_profile(core: Core, name: String) -> Result<Settings, String> {
    core.use_profile(&name)
}

#[tauri::command]
pub fn save_profile(core: Core, name: String) -> Result<Settings, String> {
    core.save_profile(&name)
}

#[tauri::command]
pub fn delete_profile(core: Core, name: String) -> Result<Settings, String> {
    core.delete_profile(&name)
}

#[tauri::command]
pub fn list_calls(core: Core) -> Vec<CallListItem> {
    core.list_calls()
}

#[tauri::command]
pub fn load_call(core: Core, id: String) -> Result<CallRecord, String> {
    core.load_call(&id)
}

#[tauri::command]
pub fn delete_call(core: Core, id: String) -> Result<(), String> {
    core.delete_call(&id)
}

#[tauri::command]
pub async fn summarize_call(core: Core<'_>, id: String) -> Result<CallRecord, String> {
    core.summarize_call(&id).await
}

/// Write the call as Markdown into Downloads; returns the file path.
#[tauri::command]
pub fn export_call(
    app: AppHandle,
    core: Core,
    id: String,
    started_label: String,
) -> Result<String, String> {
    let record = core.load_call(&id)?;
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    let path = dir.join(format!("lingua-copilot-{id}.md"));
    std::fs::write(&path, record.to_markdown(&started_label))
        .map_err(|e| format!("Không ghi được file: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}
