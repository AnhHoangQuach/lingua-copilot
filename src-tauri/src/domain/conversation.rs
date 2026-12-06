//! Rolling transcript. Speech-to-text sends interim and final pieces; finals are
//! merged into a pending utterance per speaker and committed when they pause.

use super::transcript::TokenBatch;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Speaker {
    Them,
    Me,
}

#[derive(Clone, Debug, Serialize)]
pub struct Turn {
    pub id: u64,
    pub speaker: Speaker,
    pub text: String,
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
}

#[derive(Default, Clone, Debug)]
struct Pending {
    text: String,
    interim: String,
    translation: String,
    interim_translation: String,
    language: Option<String>,
}

impl Pending {
    fn joined(&self) -> String {
        format!("{}{}", self.text, self.interim).trim().to_string()
    }
    fn joined_translation(&self) -> String {
        format!("{}{}", self.translation, self.interim_translation)
            .trim()
            .to_string()
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Snapshot {
    pub turns: Vec<Turn>,
    pub pending: PendingView,
}

#[derive(Clone, Debug, Serialize)]
pub struct PendingView {
    pub them: String,
    pub them_translation: String,
    pub me: String,
}

pub struct Conversation {
    turns: Vec<Turn>,
    them: Pending,
    me: Pending,
    next_id: u64,
    max_turns: usize,
}

impl Default for Conversation {
    fn default() -> Self {
        Self {
            turns: Vec::new(),
            them: Pending::default(),
            me: Pending::default(),
            next_id: 1,
            max_turns: 40,
        }
    }
}

impl Conversation {
    fn pending_mut(&mut self, s: Speaker) -> &mut Pending {
        match s {
            Speaker::Them => &mut self.them,
            Speaker::Me => &mut self.me,
        }
    }

    /// Apply one speech-to-text update. Returns the committed turn when the speaker paused.
    pub fn handle(&mut self, s: Speaker, b: &TokenBatch) -> Option<Turn> {
        let p = self.pending_mut(s);
        if b.language.is_some() {
            p.language = b.language.clone();
        }
        p.text.push_str(&b.final_text);
        p.translation.push_str(&b.final_translation);
        p.interim = b.interim_text.clone();
        p.interim_translation = b.interim_translation.clone();
        if b.endpoint {
            self.commit(s)
        } else {
            None
        }
    }

    pub fn commit(&mut self, s: Speaker) -> Option<Turn> {
        let p = self.pending_mut(s);
        let text = p.joined();
        let translation = p.joined_translation();
        let language = p.language.clone();
        let keep_language = p.language.take();
        *p = Pending {
            language: keep_language,
            ..Pending::default()
        };
        if text.is_empty() {
            return None;
        }
        let translation = if translation.is_empty() {
            None
        } else {
            Some(translation)
        };
        let turn = Turn {
            id: self.next_id,
            speaker: s,
            text,
            language,
            translation,
        };
        self.next_id += 1;
        self.turns.push(turn.clone());
        if self.turns.len() > self.max_turns {
            let drop = self.turns.len() - self.max_turns;
            self.turns.drain(..drop);
        }
        Some(turn)
    }

    /// Fill in Claude's translation, unless the live translation already gave one.
    pub fn attach_translation(&mut self, translation: String) {
        if let Some(t) = self
            .turns
            .iter_mut()
            .rev()
            .find(|t| t.speaker == Speaker::Them)
        {
            if t.translation.is_none() {
                t.translation = Some(translation);
            }
        }
    }

    /// A one-off turn from the other person, outside any conversation.
    pub fn sample_turn(text: &str, language: &str) -> Turn {
        Turn {
            id: 0,
            speaker: Speaker::Them,
            text: text.into(),
            language: Some(language.into()),
            translation: None,
        }
    }

    pub fn recent(&self, n: usize) -> Vec<Turn> {
        let start = self.turns.len().saturating_sub(n);
        self.turns[start..].to_vec()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            turns: self.turns.clone(),
            pending: PendingView {
                them: self.them.joined(),
                them_translation: self.them.joined_translation(),
                me: self.me.joined(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn batch(
        final_text: &str,
        final_tr: &str,
        interim: &str,
        lang: Option<&str>,
        endpoint: bool,
    ) -> TokenBatch {
        TokenBatch {
            final_text: final_text.into(),
            final_translation: final_tr.into(),
            interim_text: interim.into(),
            interim_translation: String::new(),
            language: lang.map(String::from),
            endpoint,
        }
    }

    #[test]
    fn merges_finals_and_commits_on_endpoint() {
        let mut c = Conversation::default();
        assert!(c
            .handle(
                Speaker::Them,
                &batch("", "", "Hello how", Some("en"), false)
            )
            .is_none());
        assert_eq!(c.snapshot().pending.them, "Hello how");
        c.handle(
            Speaker::Them,
            &batch(
                "Hello, how are you?",
                "Chào, bạn khoẻ không?",
                "",
                None,
                false,
            ),
        );
        let t = c
            .handle(
                Speaker::Them,
                &batch(" Can we start?", " Mình bắt đầu nhé?", "", None, true),
            )
            .unwrap();
        assert_eq!(t.text, "Hello, how are you? Can we start?");
        assert_eq!(
            t.translation.as_deref(),
            Some("Chào, bạn khoẻ không? Mình bắt đầu nhé?")
        );
        assert_eq!(t.language.as_deref(), Some("en"));
        assert_eq!(c.snapshot().pending.them, "");
        // Live translation wins over Claude's.
        c.attach_translation("khác".into());
        assert_eq!(
            c.recent(1)[0].translation.as_deref(),
            Some("Chào, bạn khoẻ không? Mình bắt đầu nhé?")
        );
    }

    #[test]
    fn empty_commit_is_ignored_and_claude_fills_missing_translation() {
        let mut c = Conversation::default();
        assert!(c.commit(Speaker::Me).is_none());
        c.handle(Speaker::Them, &batch("Hi", "", "", Some("en"), true));
        c.attach_translation("Chào".into());
        assert_eq!(c.recent(5)[0].translation.as_deref(), Some("Chào"));
    }
}
