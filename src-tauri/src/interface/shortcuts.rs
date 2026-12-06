//! Global shortcuts: Cmd/Ctrl+Shift+Space shows or hides the window,
//! Cmd/Ctrl+Shift+Enter asks for suggestions now.

use super::window;
use crate::app::Copilot;
use std::sync::Arc;
use tauri::{plugin::TauriPlugin, Manager, Wry};
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut, ShortcutState};

pub fn plugin() -> TauriPlugin<Wry> {
    let cmd = if cfg!(target_os = "macos") {
        Modifiers::SUPER
    } else {
        Modifiers::CONTROL
    };
    let toggle = Shortcut::new(Some(Modifiers::SHIFT | cmd), Code::Space);
    let suggest = Shortcut::new(Some(Modifiers::SHIFT | cmd), Code::Enter);

    tauri_plugin_global_shortcut::Builder::new()
        .with_shortcuts([toggle, suggest])
        .expect("valid shortcuts")
        .with_handler(move |app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            if shortcut == &toggle {
                window::toggle_main(app);
            } else if shortcut == &suggest {
                if let Some(core) = app.try_state::<Arc<Copilot>>() {
                    core.inner().request_suggestions(true);
                }
            }
        })
        .build()
}
