//! Past calls kept on this computer (only when the user turns history on).

use super::conversation::{Speaker, Turn};
use serde::{Deserialize, Serialize};

/// What the AI writes about a finished call.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CallSummary {
    pub title: String,
    pub summary: String,
    pub action_items: Vec<String>,
}

/// One saved call.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallRecord {
    /// Also the file name; sortable by time.
    pub id: String,
    /// Unix milliseconds.
    pub started_at: u64,
    pub ended_at: u64,
    /// Profile in use, if any.
    #[serde(default)]
    pub profile: String,
    pub turns: Vec<SavedTurn>,
    #[serde(default)]
    pub summary: Option<CallSummary>,
}

/// A turn as stored: who spoke by display name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedTurn {
    pub speaker: Speaker,
    pub who: String,
    pub text: String,
    #[serde(default)]
    pub translation: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
}

/// A line in the history list.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallListItem {
    pub id: String,
    pub started_at: u64,
    pub ended_at: u64,
    pub title: String,
    pub turns: usize,
    pub has_summary: bool,
}

impl SavedTurn {
    pub fn from_turn(t: &Turn) -> Self {
        let who = match (t.speaker, &t.name, &t.voice) {
            (Speaker::Me, _, _) => "Tôi".to_string(),
            (Speaker::Them, Some(n), _) => n.clone(),
            (Speaker::Them, None, Some(v)) => format!("Người {v}"),
            (Speaker::Them, None, None) => "Người kia".to_string(),
        };
        Self {
            speaker: t.speaker,
            who,
            text: t.text.clone(),
            translation: t.translation.clone(),
            language: t.language.clone(),
        }
    }

    /// Back to a turn, for the summarizer.
    pub fn to_turn(&self, id: u64) -> Turn {
        Turn {
            id,
            speaker: self.speaker,
            text: self.text.clone(),
            language: self.language.clone(),
            translation: self.translation.clone(),
            voice: None,
            name: (self.speaker == Speaker::Them).then(|| self.who.clone()),
        }
    }
}

impl CallRecord {
    pub fn new(started_at: u64, ended_at: u64, profile: &str, turns: &[Turn]) -> Self {
        Self {
            id: format!("call-{started_at}"),
            started_at,
            ended_at,
            profile: profile.to_string(),
            turns: turns.iter().map(SavedTurn::from_turn).collect(),
            summary: None,
        }
    }

    pub fn list_item(&self) -> CallListItem {
        let title = match &self.summary {
            Some(s) if !s.title.is_empty() => s.title.clone(),
            _ if !self.profile.is_empty() => self.profile.clone(),
            _ => self
                .turns
                .iter()
                .find(|t| t.speaker == Speaker::Them)
                .map(|t| t.translation.clone().unwrap_or_else(|| t.text.clone()))
                .map(|t| t.chars().take(60).collect())
                .unwrap_or_else(|| "Cuộc gọi".into()),
        };
        CallListItem {
            id: self.id.clone(),
            started_at: self.started_at,
            ended_at: self.ended_at,
            title,
            turns: self.turns.len(),
            has_summary: self.summary.is_some(),
        }
    }

    /// The call as Markdown, for export.
    pub fn to_markdown(&self, started_label: &str) -> String {
        let title = self.list_item().title;
        let mut out = format!("# {title}\n\n{started_label}\n\n");
        if let Some(s) = &self.summary {
            out.push_str(&format!("## Tóm tắt\n\n{}\n\n", s.summary));
            if !s.action_items.is_empty() {
                out.push_str("## Việc cần làm\n\n");
                for a in &s.action_items {
                    out.push_str(&format!("- [ ] {a}\n"));
                }
                out.push('\n');
            }
        }
        out.push_str("## Hội thoại\n\n");
        for t in &self.turns {
            out.push_str(&format!("**{}:** {}\n", t.who, t.text));
            if let Some(tr) = &t.translation {
                out.push_str(&format!("> {tr}\n"));
            }
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::conversation::Conversation;

    #[test]
    fn record_keeps_names_and_exports_markdown() {
        let mut them = Conversation::sample_turn("Can we start?", "en");
        them.name = Some("Tanaka".into());
        them.translation = Some("Mình bắt đầu nhé?".into());
        let mut me = Conversation::sample_turn("Yes", "en");
        me.speaker = Speaker::Me;
        let mut r = CallRecord::new(1000, 2000, "", &[them, me]);
        assert_eq!(r.id, "call-1000");
        assert_eq!(r.turns[0].who, "Tanaka");
        assert_eq!(r.turns[1].who, "Tôi");
        assert_eq!(r.list_item().title, "Mình bắt đầu nhé?");
        r.summary = Some(CallSummary {
            title: "Họp khởi động".into(),
            summary: "Bắt đầu dự án.".into(),
            action_items: vec!["Tôi gửi lịch".into()],
        });
        let md = r.to_markdown("6/12/2026 10:00");
        assert!(md.starts_with("# Họp khởi động"));
        assert!(md.contains("- [ ] Tôi gửi lịch"));
        assert!(md.contains("**Tanaka:** Can we start?\n> Mình bắt đầu nhé?"));
        assert_eq!(r.turns[0].to_turn(1).name.as_deref(), Some("Tanaka"));
    }
}
