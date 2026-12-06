//! What every provider shares: the instructions, the JSON schema of the
//! answer, how the transcript is written out, and how the answer is read back.

use crate::domain::conversation::{Speaker, Turn};
use crate::domain::settings::Settings;
use crate::domain::suggestion::SuggestResult;
use serde_json::{json, Value};

pub const SYSTEM_PROMPT: &str = "You are a live conversation copilot. The user is on a video call with someone who may speak a different language. You receive a rolling transcript produced by speech recognition: lines marked THEM are the other person, lines marked ME are the user.

Your job, every time THEM finishes speaking:
1. Translate THEM's latest turn faithfully into the user's language.
2. Propose short, natural replies the user can say right away.

Rules for replies:
- Write each reply in the reply language you are given. If the reply language is \"same as THEM\", use the language THEM last spoke.
- Keep replies spoken-length: one to two sentences, the way people actually talk on calls. No emojis, no markdown.
- Make the options genuinely different (for example: agree / ask a clarifying question / give a detailed answer / politely decline), chosen to fit the moment.
- Stay consistent with what ME has already said. Never invent facts about the user; where a reply needs a detail you do not know, use a short placeholder like [ngày] or [số tiền] in the user's language.
- Speech recognition makes mistakes. Read through obvious mis-hearings using context.
- Match the tone requested by the user.";

pub fn output_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "heard_language": {"type": "string", "description": "BCP-47 code of the language the other person last spoke"},
            "heard_translation": {"type": "string", "description": "Translation of the other person's latest turn into the user's language"},
            "suggestions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "intent": {"type": "string", "description": "2-4 word label in the user's language, e.g. 'Đồng ý', 'Hỏi lại'"},
                        "reply": {"type": "string", "description": "The reply, ready to say out loud, in the reply language"},
                        "meaning": {"type": "string", "description": "What the reply means, in the user's language"},
                        "pronunciation": {"type": "string", "description": "Simple pronunciation guide if the reply language uses a script or sounds unfamiliar to the user; empty string otherwise"}
                    },
                    "required": ["intent", "reply", "meaning", "pronunciation"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["heard_language", "heard_translation", "suggestions"],
        "additionalProperties": false
    })
}

pub fn lang_name(code: &str) -> Option<&'static str> {
    if code.is_empty() || code == "auto" {
        return None;
    }
    let base = code.split('-').next().unwrap_or(code).to_lowercase();
    Some(match base.as_str() {
        "vi" => "Tiếng Việt",
        "en" => "English",
        "ja" => "日本語",
        "ko" => "한국어",
        "zh" => "中文",
        "fr" => "Français",
        "de" => "Deutsch",
        "es" => "Español",
        "pt" => "Português",
        "it" => "Italiano",
        "ru" => "Русский",
        "th" => "ไทย",
        "id" => "Bahasa Indonesia",
        "hi" => "हिन्दी",
        "nl" => "Nederlands",
        _ => return None,
    })
}

pub fn format_transcript(turns: &[Turn]) -> String {
    turns
        .iter()
        .map(|t| {
            let who = if t.speaker == Speaker::Me {
                "ME"
            } else {
                "THEM"
            };
            match &t.language {
                Some(l) => format!("{who} [{l}]: {}", t.text),
                None => format!("{who}: {}", t.text),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn build_user_message(turns: &[Turn], s: &Settings) -> String {
    let my_lang = lang_name(&s.my_language).unwrap_or("Tiếng Việt");
    let reply_lang = lang_name(&s.reply_language).unwrap_or("same as THEM");
    let n = s.num_suggestions.clamp(1, 5);
    let tone = if s.tone.trim().is_empty() {
        "natural, polite"
    } else {
        s.tone.trim()
    };
    let mut lines = Vec::new();
    if !s.persona.trim().is_empty() {
        lines.push(format!("About me and this call: {}", s.persona.trim()));
    }
    lines.push(format!(
        "My language (for translations and meanings): {my_lang}"
    ));
    lines.push(format!("Reply language: {reply_lang}"));
    lines.push(format!("Tone: {tone}"));
    lines.push(format!("Number of reply options: {n}"));
    lines.push(String::new());
    lines.push("<transcript>".into());
    lines.push(format_transcript(turns));
    lines.push("</transcript>".into());
    lines.join("\n")
}

/// Read the model's JSON answer. Tolerates code fences or text around the
/// object, which local models sometimes add.
pub fn parse_suggestions(text: &str, who: &str) -> Result<SuggestResult, String> {
    let t = text.trim();
    let json = match (t.find('{'), t.rfind('}')) {
        (Some(a), Some(b)) if b > a => &t[a..=b],
        _ => t,
    };
    serde_json::from_str(json).map_err(|e| format!("Kết quả từ {who} không đọc được: {e}"))
}

/// The instructions plus the schema, for providers that only take one prompt.
pub fn single_prompt(turns: &[Turn], s: &Settings) -> String {
    format!(
        "{SYSTEM_PROMPT}\n\nAnswer with only one JSON object matching this JSON Schema, no other text:\n{}\n\n{}",
        output_schema(),
        build_user_message(turns, s)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(id: u64, speaker: Speaker, text: &str, lang: &str) -> Turn {
        Turn {
            id,
            speaker,
            text: text.into(),
            language: Some(lang.into()),
            translation: None,
        }
    }

    #[test]
    fn user_message_has_transcript_and_languages() {
        let turns = vec![
            turn(1, Speaker::Them, "Can we start?", "en"),
            turn(2, Speaker::Me, "Vâng ạ", "vi"),
        ];
        let s = Settings {
            persona: "Tôi là dev.".into(),
            ..Settings::default()
        };
        let m = build_user_message(&turns, &s);
        assert!(m.contains("THEM [en]: Can we start?"));
        assert!(m.contains("ME [vi]: Vâng ạ"));
        assert!(m.contains("Reply language: same as THEM"));
        assert!(m.contains("My language (for translations and meanings): Tiếng Việt"));
        assert!(m.starts_with("About me and this call: Tôi là dev."));
        assert_eq!(lang_name("ja-JP"), Some("日本語"));
    }

    fn check_strict(node: &Value) {
        match node["type"].as_str() {
            Some("object") => {
                assert_eq!(node["additionalProperties"], json!(false));
                let mut req: Vec<_> = node["required"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap().to_string())
                    .collect();
                let mut props: Vec<_> = node["properties"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .cloned()
                    .collect();
                req.sort();
                props.sort();
                assert_eq!(req, props);
                node["properties"]
                    .as_object()
                    .unwrap()
                    .values()
                    .for_each(check_strict);
            }
            Some("array") => check_strict(&node["items"]),
            _ => {}
        }
    }

    #[test]
    fn schema_is_strict() {
        check_strict(&output_schema());
    }

    #[test]
    fn parses_json_wrapped_in_fences() {
        let text = "Here you go:\n```json\n{\"heard_language\":\"en\",\"heard_translation\":\"Chào\",\"suggestions\":[]}\n```";
        assert_eq!(
            parse_suggestions(text, "test").unwrap().heard_language,
            "en"
        );
        assert!(parse_suggestions("no json", "test").is_err());
    }
}
