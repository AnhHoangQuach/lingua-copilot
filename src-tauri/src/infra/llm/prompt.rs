//! What every provider shares: the instructions, the JSON schema of the
//! answer, how the transcript is written out, and how the answer is read back.

use crate::domain::conversation::{Speaker, Turn};
use crate::domain::settings::Settings;
use crate::domain::suggestion::{SuggestRequest, SuggestResult};
use serde_json::{json, Value};

pub const SYSTEM_PROMPT: &str = "You are a live conversation copilot. The user is on a video call with someone who may speak a different language. You receive a rolling transcript produced by speech recognition: lines marked THEM are the other people on the call, lines marked ME are the user. In a group call several people speak; THEM lines then carry a label such as (speaker 2) or the name the user gave that person.

Your job, every time THEM finishes speaking:
1. Translate THEM's latest turn faithfully into the user's language.
2. Decide whether that latest turn is meant for the user (addressed_to_me), and say why in a few words in the user's language (addressed_reason, e.g. \"Tanaka hỏi bạn về tiến độ\" or \"Speaker 2 đang hỏi Mai\").
3. Propose short, natural replies the user can say right away.

Deciding addressed_to_me:
- True when the turn asks the user something, calls the user by name (names may be mis-heard by speech recognition, so accept close spellings), asks \"you\" right after the user spoke, asks the whole group for input, or continues a back-and-forth with the user.
- True when only one other person is on the call (one THEM voice) and they ask or say something that expects an answer.
- False when the turn is addressed to someone else by name, continues a conversation between other people, or is a statement or presentation that expects no reply from the user.
- If you are told to only suggest when addressed and addressed_to_me is false, return an empty suggestions array. Otherwise always give suggestions.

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
            "addressed_to_me": {"type": "boolean", "description": "Whether the latest THEM turn is meant for the user"},
            "addressed_reason": {"type": "string", "description": "Why, in a few words, in the user's language"},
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
        "required": ["heard_language", "heard_translation", "addressed_to_me", "addressed_reason", "suggestions"],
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
            let who = match (t.speaker, &t.name, &t.voice) {
                (Speaker::Me, _, _) => "ME".to_string(),
                (Speaker::Them, Some(n), _) => format!("THEM ({n})"),
                (Speaker::Them, None, Some(v)) => format!("THEM (speaker {v})"),
                (Speaker::Them, None, None) => "THEM".to_string(),
            };
            match &t.language {
                Some(l) => format!("{who} [{l}]: {}", t.text),
                None => format!("{who}: {}", t.text),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn build_user_message(req: &SuggestRequest, s: &Settings) -> String {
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
    if !s.my_name.trim().is_empty() {
        lines.push(format!(
            "My name (what people call me): {}",
            s.my_name.trim()
        ));
    }
    lines.push(format!(
        "Only suggest when addressed to me: {}",
        if s.only_when_addressed { "yes" } else { "no" }
    ));
    lines.push(format!("Tone: {tone}"));
    lines.push(format!("Number of reply options: {n}"));
    lines.push(String::new());
    lines.push("<transcript>".into());
    lines.push(format_transcript(&req.turns));
    lines.push("</transcript>".into());
    if let Some(want) = req.want.as_deref().map(str::trim).filter(|w| !w.is_empty()) {
        lines.push(String::new());
        lines.push(format!("<i_want_to_say>{want}</i_want_to_say>"));
        lines.push(format!(
            "Quick ask: I wrote above, in my own words, what I want to say next. Instead of replying to THEM, give {n} natural ways to say it in the reply language that fit this conversation, from short to fuller. Set addressed_to_me to true and heard_translation to an empty string."
        ));
    }
    lines.join("\n")
}

/// One request to a model: instructions, the message, and the JSON shape of
/// the answer. Every provider takes this and hands back the JSON.
pub struct Prompt {
    pub system: String,
    pub user: String,
    pub schema: Value,
    /// Schema name, for servers that ask for one.
    pub name: &'static str,
}

impl Prompt {
    /// Instructions, schema and message in one text, for tools that take one prompt.
    pub fn single(&self) -> String {
        format!(
            "{}\n\nAnswer with only one JSON object matching this JSON Schema, no other text:\n{}\n\n{}",
            self.system, self.schema, self.user
        )
    }
}

pub fn reply_prompt(req: &SuggestRequest, s: &Settings) -> Prompt {
    Prompt {
        system: SYSTEM_PROMPT.to_string(),
        user: build_user_message(req, s),
        schema: output_schema(),
        name: "reply_suggestions",
    }
}

const SUMMARY_PROMPT: &str = "You summarize a finished call for the user. The transcript comes from speech recognition: THEM lines are the other people (with names or speaker numbers when known), ME lines are the user. Read through obvious mis-hearings. Write in the user's language. Be factual: only what was said, nothing invented.";

pub fn summary_prompt(turns: &[Turn], s: &Settings) -> Prompt {
    let my_lang = lang_name(&s.my_language).unwrap_or("Tiếng Việt");
    let mut user = format!("Write the summary in: {my_lang}\n");
    if !s.persona.trim().is_empty() {
        user.push_str(&format!("About me and this call: {}\n", s.persona.trim()));
    }
    user.push_str(&format!(
        "\n<transcript>\n{}\n</transcript>",
        format_transcript(turns)
    ));
    Prompt {
        system: SUMMARY_PROMPT.to_string(),
        user,
        schema: json!({
            "type": "object",
            "properties": {
                "title": {"type": "string", "description": "A short title for the call, under 8 words"},
                "summary": {"type": "string", "description": "What the call was about and what was decided, 3-6 sentences"},
                "action_items": {"type": "array", "items": {"type": "string"}, "description": "Follow-ups, each starting with who does it; empty if none"}
            },
            "required": ["title", "summary", "action_items"],
            "additionalProperties": false
        }),
        name: "call_summary",
    }
}

/// Pull the JSON object out of a model's text. Tolerates code fences or text
/// around it, which local models sometimes add.
pub fn parse_json(text: &str, who: &str) -> Result<Value, String> {
    let t = text.trim();
    let json = match (t.find('{'), t.rfind('}')) {
        (Some(a), Some(b)) if b > a => &t[a..=b],
        _ => t,
    };
    serde_json::from_str(json).map_err(|e| format!("Kết quả từ {who} không đọc được: {e}"))
}

/// Read a JSON answer into a type.
pub fn read_answer<T: serde::de::DeserializeOwned>(v: Value, who: &str) -> Result<T, String> {
    serde_json::from_value(v).map_err(|e| format!("Kết quả từ {who} không đọc được: {e}"))
}

#[cfg(test)]
pub fn parse_suggestions(text: &str, who: &str) -> Result<SuggestResult, String> {
    read_answer(parse_json(text, who)?, who)
}

/// Read an answer that is still streaming in: everything up to the last
/// complete suggestion, or None while not even one is complete.
pub fn parse_partial(text: &str) -> Option<SuggestResult> {
    let key = text.find("\"suggestions\"")?;
    let open = key + text[key..].find('[')?;
    let (mut depth, mut in_str, mut escaped) = (0i32, false, false);
    let mut last_end = None;
    for (i, c) in text[open + 1..].char_indices() {
        if in_str {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    last_end = Some(open + 1 + i + 1);
                }
            }
            ']' if depth == 0 => break,
            _ => {}
        }
    }
    let end = last_end?;
    let start = text.find('{')?;
    let mut r: SuggestResult = serde_json::from_str(&format!("{}]}}", &text[start..end])).ok()?;
    r.partial = true;
    Some(r)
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
            voice: None,
            name: None,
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
        let m = build_user_message(&SuggestRequest::replies(turns), &s);
        assert!(m.contains("THEM [en]: Can we start?"));
        assert!(m.contains("ME [vi]: Vâng ạ"));
        assert!(m.contains("Reply language: same as THEM"));
        assert!(m.contains("My language (for translations and meanings): Tiếng Việt"));
        assert!(m.starts_with("About me and this call: Tôi là dev."));
        assert!(m.contains("Only suggest when addressed to me: yes"));
        assert!(!m.contains("My name"));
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
    fn group_call_lines_carry_names_or_voices() {
        let mut a = turn(1, Speaker::Them, "Mai, any update?", "en");
        a.voice = Some("2".into());
        a.name = Some("Tanaka".into());
        let mut b = turn(2, Speaker::Them, "Hoang?", "en");
        b.voice = Some("3".into());
        let t = format_transcript(&[a, b]);
        assert!(t.contains("THEM (Tanaka) [en]: Mai, any update?"));
        assert!(t.contains("THEM (speaker 3) [en]: Hoang?"));
        let s = Settings {
            my_name: "Hoàng".into(),
            only_when_addressed: false,
            ..Settings::default()
        };
        let m = build_user_message(&SuggestRequest::default(), &s);
        assert!(m.contains("My name (what people call me): Hoàng"));
        assert!(m.contains("Only suggest when addressed to me: no"));
        assert!(!m.contains("Quick ask"));
        let ask = SuggestRequest {
            turns: vec![],
            want: Some(" xin dời họp sang thứ năm ".into()),
        };
        let m = build_user_message(&ask, &s);
        assert!(m.contains("<i_want_to_say>xin dời họp sang thứ năm</i_want_to_say>"));
        assert!(m.contains("Quick ask"));
    }

    #[test]
    fn schema_is_strict() {
        check_strict(&output_schema());
    }

    #[test]
    fn reads_complete_cards_from_a_half_written_answer() {
        let full = r#"{"heard_language":"en","heard_translation":"Chào","addressed_to_me":true,"addressed_reason":"hỏi bạn","suggestions":[{"intent":"A","reply":"One {x} \"q\"","meaning":"m","pronunciation":""},{"intent":"B","reply":"Two","meaning":"m","pronunciation":""}]}"#;
        assert!(parse_partial(&full[..60]).is_none());
        let cut = full.find(r#",{"intent":"B""#).unwrap() + 12;
        let r = parse_partial(&full[..cut]).unwrap();
        assert!(r.partial);
        assert_eq!(r.suggestions.len(), 1);
        assert_eq!(r.suggestions[0].reply, "One {x} \"q\"");
        assert_eq!(parse_partial(full).unwrap().suggestions.len(), 2);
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
