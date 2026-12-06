//! Main window behaviour.

use crate::domain::settings::Settings;
use tauri::{AppHandle, Manager};

pub fn apply_prefs(app: &AppHandle, s: &Settings) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_always_on_top(s.always_on_top);
        // Keeps the overlay out of screen shares and recordings (Windows, macOS).
        let _ = w.set_content_protected(s.hide_from_screen_share);
    }
}

pub fn toggle_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
        } else {
            let _ = w.show();
            let _ = w.set_focus();
        }
    }
}
