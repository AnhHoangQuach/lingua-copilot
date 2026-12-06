//! Lingua Copilot core, in four layers. Dependencies point inwards:
//!
//! - `domain`: conversation, history, settings, suggestions, transcript. Pure logic, no I/O.
//! - `app`: the use cases (`Copilot`) and the ports (traits) they need.
//! - `infra`: adapters for the driven ports: OS audio, Soniox, the AI providers
//!   (Claude API, local/OpenAI-compatible models, Claude Code, Codex), settings file and keychain.
//! - `interface`: the Tauri side: commands, shortcuts, and the presenter that emits UI events.
//!
//! `run` is the composition root: the only place that knows every concrete type.

mod app;
mod domain;
mod infra;
mod interface;

use app::{Copilot, Deps};
use infra::{
    audio::SystemAudio, history_store::HistoryFiles, llm::LlmRouter, settings_store::SettingsStore,
    soniox::Soniox,
};
use interface::{commands, presenter::TauriPresenter};
use std::sync::Arc;
use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(interface::shortcuts::plugin())
        .setup(|app| {
            let runtime = tauri::async_runtime::handle().inner().clone();
            let llm = Arc::new(LlmRouter::new(app.path().app_cache_dir()?.join("cli")));
            let copilot = Copilot::new(Deps {
                settings: Arc::new(SettingsStore::new(app.path().app_config_dir()?)),
                audio: Arc::new(SystemAudio::default()),
                stt: Arc::new(Soniox::new(runtime.clone())),
                suggester: llm.clone(),
                summarizer: llm.clone(),
                models: llm,
                history: Arc::new(HistoryFiles::new(
                    app.path().app_data_dir()?.join("history"),
                )),
                presenter: Arc::new(TauriPresenter::new(app.handle().clone())),
                runtime,
            });
            copilot.apply_window_prefs();
            app.manage(copilot);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::list_sources,
            commands::start_session,
            commands::stop_session,
            commands::clear_conversation,
            commands::suggest_now,
            commands::list_models,
            commands::try_provider,
            commands::copy_text,
            commands::set_window_size,
            commands::rename_speaker,
            commands::quick_ask,
            commands::use_profile,
            commands::save_profile,
            commands::delete_profile,
            commands::list_calls,
            commands::load_call,
            commands::delete_call,
            commands::summarize_call,
            commands::export_call,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Lingua Copilot");
}
