//! Ports: what the use cases need from the outside world. `infra` implements
//! the driven ports, `interface` implements `Presenter` and drives `Copilot`.

use crate::domain::audio::SourceList;
use crate::domain::conversation::{Snapshot, Turn};
use crate::domain::history::{CallListItem, CallRecord, CallSummary};
use crate::domain::settings::Settings;
use crate::domain::suggestion::{SuggestRequest, SuggestResult};
use crate::domain::transcript::SpeechEvent;
use std::{future::Future, pin::Pin, sync::Arc};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Takes PCM chunks (see `domain::audio::SAMPLE_RATE`). The stream closes
/// when the last clone is dropped.
pub type PcmSink = Arc<dyn Fn(Vec<u8>) + Send + Sync>;
pub type SpeechCallback = Box<dyn Fn(SpeechEvent) + Send + Sync>;
pub type ErrorCallback = Box<dyn Fn(String) + Send>;

pub trait SettingsRepository: Send + Sync {
    fn load(&self) -> Settings;
    fn save(&self, settings: &Settings) -> Result<(), String>;
}

pub trait AudioInput: Send + Sync {
    fn list_sources(&self) -> SourceList;
    /// Blocking: the OS may show a permission prompt.
    fn start(
        &self,
        source_id: &str,
        on_pcm: PcmSink,
        on_error: ErrorCallback,
    ) -> Result<Box<dyn RunningCapture>, String>;
}

pub trait RunningCapture: Send {
    fn stop(&self);
}

pub struct StreamOptions {
    pub api_key: String,
    pub language_hints: Vec<String>,
    /// Live one-way translation target, if any.
    pub translate_to: Option<String>,
    /// Tell different voices apart (for the other people in a group call).
    pub diarize: bool,
    /// Words to recognize exactly: names, products, jargon.
    pub terms: Vec<String>,
    /// Free-form background about the call, to help recognition.
    pub context_text: String,
}

pub trait SpeechToText: Send + Sync {
    fn open(&self, opts: StreamOptions, on_event: SpeechCallback) -> PcmSink;
}

/// Receives replies while they are still being written (first card first).
/// Providers that cannot stream never call it.
pub type PartialSink = Arc<dyn Fn(SuggestResult) + Send + Sync>;

pub trait ReplySuggester: Send + Sync {
    fn suggest<'a>(
        &'a self,
        request: &'a SuggestRequest,
        settings: &'a Settings,
        partial: PartialSink,
    ) -> BoxFuture<'a, Result<SuggestResult, String>>;
}

/// Writes a summary of a finished call.
pub trait Summarizer: Send + Sync {
    fn summarize<'a>(
        &'a self,
        turns: &'a [Turn],
        settings: &'a Settings,
    ) -> BoxFuture<'a, Result<CallSummary, String>>;
}

/// Past calls on this computer.
pub trait HistoryStore: Send + Sync {
    fn save(&self, record: &CallRecord) -> Result<(), String>;
    fn list(&self) -> Vec<CallListItem>;
    fn load(&self, id: &str) -> Result<CallRecord, String>;
    fn delete(&self, id: &str) -> Result<(), String>;
}

/// Models offered by an OpenAI-compatible server (Ollama, LM Studio…).
pub trait ModelCatalog: Send + Sync {
    fn list_models(
        &self,
        base_url: String,
        api_key: String,
    ) -> BoxFuture<'_, Result<Vec<String>, String>>;
}

/// Output to the user interface.
pub trait Presenter: Send + Sync {
    fn transcript(&self, snapshot: &Snapshot);
    fn suggest_loading(&self);
    fn suggest_result(&self, result: &SuggestResult);
    fn suggest_error(&self, message: &str);
    /// A listening problem to show; an empty message clears it.
    fn session_error(&self, message: &str);
    fn session_state(&self, listening: bool);
    fn apply_window_prefs(&self, settings: &Settings);
}
