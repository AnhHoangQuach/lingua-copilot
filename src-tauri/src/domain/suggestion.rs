//! Reply suggestions shown to the user.

use super::conversation::Turn;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Suggestion {
    pub intent: String,
    pub reply: String,
    pub meaning: String,
    pub pronunciation: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SuggestResult {
    pub heard_language: String,
    pub heard_translation: String,
    /// Whether the latest turn was meant for the user (a question to them,
    /// their name, a request for their input). Older models may leave it out.
    #[serde(default = "yes")]
    pub addressed_to_me: bool,
    /// Short why, in the user's language, e.g. "Tanaka hỏi Mai".
    #[serde(default)]
    pub addressed_reason: String,
    pub suggestions: Vec<Suggestion>,
    /// The turn this answers; set by the app, not by the model.
    #[serde(default)]
    pub turn_id: u64,
    /// Milliseconds from the request to the answer; set by the app.
    #[serde(default)]
    pub latency_ms: u64,
    /// More replies are still being written.
    #[serde(default)]
    pub partial: bool,
}

fn yes() -> bool {
    true
}

/// What the reply writer gets: the recent turns and, for "quick ask", what
/// the user wants to say in their own words.
#[derive(Clone, Debug, Default)]
pub struct SuggestRequest {
    pub turns: Vec<Turn>,
    pub want: Option<String>,
}

impl SuggestRequest {
    pub fn replies(turns: Vec<Turn>) -> Self {
        Self { turns, want: None }
    }
}
