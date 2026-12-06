//! Reply suggestions shown to the user.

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
    pub suggestions: Vec<Suggestion>,
}
