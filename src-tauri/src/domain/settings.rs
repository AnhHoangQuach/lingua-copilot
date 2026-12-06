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

/// A saved call setup ("Phỏng vấn công ty Nhật", "Họp khách Hàn"): the
/// context, tone and languages that change from one kind of call to another.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub name: String,
    pub persona: String,
    pub tone: String,
    pub reply_language: String,
    pub their_languages: Vec<String>,
    pub vocabulary: Vec<String>,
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
    /// Keep each finished call (transcript, later a summary) on this computer.
    pub save_history: bool,
    pub profiles: Vec<Profile>,
    /// Name of the profile in use; empty when none.
    pub active_profile: String,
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
            save_history: false,
            profiles: Vec::new(),
            active_profile: String::new(),
            always_on_top: true,
            hide_from_screen_share: true,
        }
    }
}

impl Settings {
    /// The current call setup under a name.
    pub fn to_profile(&self, name: &str) -> Profile {
        Profile {
            name: name.trim().to_string(),
            persona: self.persona.clone(),
            tone: self.tone.clone(),
            reply_language: self.reply_language.clone(),
            their_languages: self.their_languages.clone(),
            vocabulary: self.vocabulary.clone(),
        }
    }

    /// Switch to a saved profile. False if there is no profile by that name.
    pub fn use_profile(&mut self, name: &str) -> bool {
        let Some(p) = self.profiles.iter().find(|p| p.name == name).cloned() else {
            return false;
        };
        self.persona = p.persona;
        self.tone = p.tone;
        self.reply_language = p.reply_language;
        self.their_languages = p.their_languages;
        self.vocabulary = p.vocabulary;
        self.active_profile = p.name;
        true
    }

    /// Save the current setup as a profile (replacing one of the same name)
    /// and make it the active one.
    pub fn save_profile(&mut self, name: &str) -> Result<(), String> {
        let profile = self.to_profile(name);
        if profile.name.is_empty() {
            return Err("Hồ sơ cần có tên.".into());
        }
        match self.profiles.iter_mut().find(|p| p.name == profile.name) {
            Some(p) => *p = profile.clone(),
            None => self.profiles.push(profile.clone()),
        }
        self.active_profile = profile.name;
        Ok(())
    }

    pub fn delete_profile(&mut self, name: &str) {
        self.profiles.retain(|p| p.name != name);
        if self.active_profile == name {
            self.active_profile.clear();
        }
    }

    /// Edits to the call setup while a profile is active go into that profile.
    pub fn sync_active_profile(&mut self) {
        if self.profiles.iter().any(|p| p.name == self.active_profile) {
            let name = self.active_profile.clone();
            let _ = self.save_profile(&name);
        } else {
            self.active_profile.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_switch_the_call_setup() {
        let mut s = Settings {
            persona: "Phỏng vấn backend".into(),
            their_languages: vec!["ja".into()],
            ..Settings::default()
        };
        assert!(s.save_profile("  ").is_err());
        s.save_profile("Nhật").unwrap();
        s.persona = "Họp khách Hàn".into();
        s.their_languages = vec!["ko".into()];
        s.save_profile("Hàn").unwrap();
        assert_eq!(s.active_profile, "Hàn");

        assert!(s.use_profile("Nhật"));
        assert_eq!(s.persona, "Phỏng vấn backend");
        assert_eq!(s.their_languages, vec!["ja".to_string()]);
        assert!(!s.use_profile("Không có"));

        // Editing while "Nhật" is active updates it.
        s.tone = "rất lịch sự".into();
        s.sync_active_profile();
        assert_eq!(s.profiles[0].tone, "rất lịch sự");

        s.delete_profile("Nhật");
        assert_eq!(s.profiles.len(), 1);
        assert!(s.active_profile.is_empty());
    }
}
