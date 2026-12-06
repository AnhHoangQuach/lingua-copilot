//! User preferences. Persistence lives in `infra::settings_store`.

use serde::{Deserialize, Serialize};

/// Which AI writes the reply suggestions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    /// Claude through the Anthropic API (needs an API key).
    #[default]
    Anthropic,
    /// Any OpenAI-compatible server: Ollama, LM Studio, llama.cpp, vLLM, or a cloud API.
    OpenaiCompatible,
    /// The Claude Code CLI on this computer, signed in with the user's plan.
    ClaudeCode,
    /// The Codex CLI on this computer, signed in with the user's plan.
    Codex,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub provider: Provider,
    pub anthropic_key: String,
    pub soniox_key: String,
    /// Claude model for the Anthropic provider.
    pub model: String,
    /// OpenAI-compatible server, e.g. http://localhost:11434/v1 for Ollama.
    pub local_base_url: String,
    pub local_model: String,
    /// Optional: local servers usually need none.
    pub local_api_key: String,
    /// Model for Claude Code or Codex; empty uses the CLI's own default.
    pub cli_model: String,
    pub my_language: String,
    pub reply_language: String,
    pub persona: String,
    /// Languages the other person usually speaks (helps recognition), e.g. ["ja", "en"].
    pub their_languages: Vec<String>,
    pub tone: String,
    pub num_suggestions: u8,
    pub auto_suggest: bool,
    /// Names people call the user by, e.g. "Hoàng, Hoang". Helps tell
    /// whether a question in a group call is meant for them.
    pub my_name: String,
    /// Names, products and jargon speech recognition should not mis-hear.
    pub vocabulary: Vec<String>,
    /// In group calls, only show suggestions when a turn is meant for the user.
    pub only_when_addressed: bool,
    pub always_on_top: bool,
    pub hide_from_screen_share: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            provider: Provider::Anthropic,
            anthropic_key: String::new(),
            soniox_key: String::new(),
            model: "claude-opus-5-5".into(),
            local_base_url: "http://localhost:11434/v1".into(),
            local_model: String::new(),
            local_api_key: String::new(),
            cli_model: String::new(),
            my_language: "vi".into(),
            reply_language: "auto".into(),
            persona: String::new(),
            their_languages: Vec::new(),
            tone: "tự nhiên, lịch sự".into(),
            num_suggestions: 3,
            auto_suggest: true,
            my_name: String::new(),
            only_when_addressed: true,
            vocabulary: Vec::new(),
            always_on_top: true,
            hide_from_screen_share: true,
        }
    }
}
