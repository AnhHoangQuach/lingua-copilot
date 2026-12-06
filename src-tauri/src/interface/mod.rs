//! Interface layer: the Tauri side. Commands and shortcuts drive the
//! `Copilot`; `TauriPresenter` turns its output into events for the webview.

pub mod commands;
pub mod presenter;
pub mod shortcuts;
mod window;
