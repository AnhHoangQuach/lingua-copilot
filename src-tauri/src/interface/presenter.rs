//! `Presenter` port implemented with Tauri events and window calls.

use super::window;
use crate::app::ports::Presenter;
use crate::domain::conversation::Snapshot;
use crate::domain::settings::Settings;
use crate::domain::suggestion::SuggestResult;
use tauri::{AppHandle, Emitter};

pub struct TauriPresenter {
    app: AppHandle,
}

impl TauriPresenter {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl Presenter for TauriPresenter {
    fn transcript(&self, snapshot: &Snapshot) {
        let _ = self.app.emit("transcript", snapshot);
    }
    fn suggest_loading(&self) {
        let _ = self.app.emit("suggest-loading", ());
    }
    fn suggest_result(&self, result: &SuggestResult) {
        let _ = self.app.emit("suggest-result", result);
    }
    fn suggest_error(&self, message: &str) {
        let _ = self.app.emit("suggest-error", message);
    }
    fn session_error(&self, message: &str) {
        let _ = self.app.emit("session-error", message);
    }
    fn session_state(&self, listening: bool) {
        let _ = self.app.emit("session-state", listening);
    }
    fn apply_window_prefs(&self, settings: &Settings) {
        window::apply_prefs(&self.app, settings);
    }
}
