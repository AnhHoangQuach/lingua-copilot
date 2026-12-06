//! Infrastructure: adapters to the outside world (audio devices, Soniox,
//! the AI providers, the settings file, the OS keychain and call history).

pub mod audio;
pub mod history_store;
pub mod llm;
pub mod settings_store;
pub mod soniox;
