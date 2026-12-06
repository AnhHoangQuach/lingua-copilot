//! What speech-to-text hands to the domain: one batch of recognized words.

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TokenBatch {
    /// Newly finalized words of the original speech.
    pub final_text: String,
    /// Newly finalized words of the live translation.
    pub final_translation: String,
    /// Words still being recognized (replaces the previous interim text).
    pub interim_text: String,
    pub interim_translation: String,
    pub language: Option<String>,
    /// Voice label from speaker diarization ("1", "2", ...), when it is on.
    pub voice: Option<String>,
    /// The speaker paused: the utterance is complete.
    pub endpoint: bool,
}

/// What a speech-to-text stream reports.
#[derive(Debug, Clone, PartialEq)]
pub enum SpeechEvent {
    /// One response, already split into its parts.
    Update(TokenBatch),
    Error(String),
    /// The connection dropped; retrying (attempt number).
    Reconnecting(u32),
    /// Back after a drop.
    Reconnected,
    Closed,
}
