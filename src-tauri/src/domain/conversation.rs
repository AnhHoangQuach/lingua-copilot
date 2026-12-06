//! Rolling transcript. Speech-to-text sends interim and final pieces; finals are
//! merged into a pending utterance per speaker and committed when they pause,
//! or when diarization says a different voice took over.

use super::transcript::TokenBatch;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Which of the other people spoke ("1", "2", ...), from diarization.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    /// The name the user gave that voice, filled in when read out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Default, Clone, Debug)]
struct Pending {
    text: String,
    interim: String,
    translation: String,
    interim_translation: String,
    language: Option<String>,
    voice: Option<String>,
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
    pub them_voice: Option<String>,
    pub them_name: Option<String>,
    pub me: String,
}

pub struct Conversation {
    turns: Vec<Turn>,
    them: Pending,
    me: Pending,
    next_id: u64,
    max_turns: usize,
    /// Names the user gave to voices in this session.
    names: HashMap<String, String>,
    /// Every turn of the call, for history (`turns` keeps only the recent ones).
    log: Vec<Turn>,
}

impl Default for Conversation {
    fn default() -> Self {
        Self {
            turns: Vec::new(),
            them: Pending::default(),
            me: Pending::default(),
            next_id: 1,
            max_turns: 40,
            names: HashMap::new(),
            log: Vec::new(),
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

    /// Apply one speech-to-text update. Returns the turns it completed: the
    /// previous voice's turn when someone else starts talking, and the current
    /// one when the speaker paused.
    pub fn handle(&mut self, s: Speaker, b: &TokenBatch) -> Vec<Turn> {
        let mut done = Vec::new();
        let switched = {
            let p = self.pending_mut(s);
            matches!((&p.voice, &b.voice), (Some(a), Some(v)) if a != v)
                && !(p.text.trim().is_empty() && p.translation.trim().is_empty())
        };
        if switched {
            // Interim text belonged to the new voice; keep only what was final.
            let p = self.pending_mut(s);
            p.interim.clear();
            p.interim_translation.clear();
            done.extend(self.commit(s));
        }
        let p = self.pending_mut(s);
        if b.language.is_some() {
            p.language = b.language.clone();
        }
        if b.voice.is_some() && (p.voice.is_none() || switched || p.text.trim().is_empty()) {
            p.voice = b.voice.clone();
        }
        p.text.push_str(&b.final_text);
        p.translation.push_str(&b.final_translation);
        p.interim = b.interim_text.clone();
        p.interim_translation = b.interim_translation.clone();
        if b.endpoint {
            done.extend(self.commit(s));
        }
        done
    }

    pub fn commit(&mut self, s: Speaker) -> Option<Turn> {
        let p = self.pending_mut(s);
        let text = p.joined();
        let translation = p.joined_translation();
        let language = p.language.clone();
        let voice = p.voice.take();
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
            voice,
            name: None,
        };
        self.next_id += 1;
        self.turns.push(turn.clone());
        if self.log.len() < 20_000 {
            self.log.push(turn.clone());
        }
        if self.turns.len() > self.max_turns {
            let drop = self.turns.len() - self.max_turns;
            self.turns.drain(..drop);
        }
        Some(self.named(turn))
    }

    fn name_of(&self, voice: &Option<String>) -> Option<String> {
        voice.as_ref().and_then(|v| self.names.get(v).cloned())
    }

    fn named(&self, mut t: Turn) -> Turn {
        t.name = self.name_of(&t.voice);
        t
    }

    /// Give a voice a name ("Tanaka"); an empty name removes it.
    pub fn rename(&mut self, voice: &str, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            self.names.remove(voice);
        } else {
            self.names.insert(voice.to_string(), name.to_string());
        }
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
                t.translation = Some(translation.clone());
                let id = t.id;
                if let Some(l) = self.log.iter_mut().rev().find(|l| l.id == id) {
                    l.translation = Some(translation);
                }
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
            voice: None,
            name: None,
        }
    }

    pub fn recent(&self, n: usize) -> Vec<Turn> {
        let start = self.turns.len().saturating_sub(n);
        self.turns[start..]
            .iter()
            .map(|t| self.named(t.clone()))
            .collect()
    }

    /// The whole call so far, with names, after committing anything unfinished.
    pub fn finish(&mut self) -> Vec<Turn> {
        self.commit(Speaker::Them);
        self.commit(Speaker::Me);
        self.log.iter().map(|t| self.named(t.clone())).collect()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            turns: self.recent(self.turns.len()),
            pending: PendingView {
                them: self.them.joined(),
                them_translation: self.them.joined_translation(),
                them_voice: self.them.voice.clone(),
                them_name: self.name_of(&self.them.voice),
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
            voice: None,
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
            .is_empty());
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
            .pop()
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

    fn voiced(final_text: &str, voice: &str, endpoint: bool) -> TokenBatch {
        TokenBatch {
            final_text: final_text.into(),
            voice: Some(voice.into()),
            endpoint,
            ..TokenBatch::default()
        }
    }

    #[test]
    fn a_new_voice_commits_the_previous_one_and_names_stick() {
        let mut c = Conversation::default();
        assert!(c
            .handle(Speaker::Them, &voiced("Good morning all.", "1", false))
            .is_empty());
        let done = c.handle(Speaker::Them, &voiced(" Mai, can you share?", "2", true));
        assert_eq!(done.len(), 2);
        assert_eq!(done[0].text, "Good morning all.");
        assert_eq!(done[0].voice.as_deref(), Some("1"));
        assert_eq!(done[1].text, "Mai, can you share?");
        assert_eq!(done[1].voice.as_deref(), Some("2"));

        c.rename("2", " Tanaka ");
        let snap = c.snapshot();
        assert_eq!(snap.turns[1].name.as_deref(), Some("Tanaka"));
        assert_eq!(snap.turns[0].name, None);
        c.handle(Speaker::Them, &voiced("Yes", "2", false));
        assert_eq!(c.snapshot().pending.them_name.as_deref(), Some("Tanaka"));
        c.rename("2", "");
        assert_eq!(c.recent(5)[1].name, None);
    }
}
