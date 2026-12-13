//! Types shared by every module and mirrored in `src/types.ts`.

use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;

/// `start` and `end` are character offsets (not bytes). `located` is false
/// when the mistake could not be placed in the text.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Mistake {
    pub start: usize,
    pub end: usize,
    pub wrong: String,
    pub fix: String,
    pub category: String,
    pub explanations: BTreeMap<String, String>,
    pub located: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Styles {
    pub casual: String,
    pub elegant: String,
    pub fun: String,
    pub professional: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub title: String,
    pub example: String,
    pub explanations: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CheckResult {
    pub detected_language: String,
    pub mistakes: Vec<Mistake>,
    pub corrected: String,
    pub styles: Styles,
    pub suggestions: Vec<Suggestion>,
}

/// macOS: `id` is the bundle id. X11: `id` is WM_CLASS.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SourceApp {
    pub id: String,
    pub name: String,
    pub is_terminal: bool,
    /// Platform window or process handle; never leaves Rust.
    #[serde(skip)]
    pub handle: Option<u64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Captured {
    pub text: String,
    pub from_selection: bool,
    pub source_app: Option<SourceApp>,
    pub replace_allowed: bool,
    pub too_long: bool,
}

/// Serialized for the UI as a flat object: `{ kind, message, ...fields }`.
#[derive(Clone, Debug, PartialEq)]
pub enum AppError {
    NotConfigured,
    Unreachable { url: String },
    Unauthorized,
    NotFound { model: String, message: String },
    RateLimited { status: u16, message: String },
    Server { status: u16, message: String },
    BadAnswer,
    /// `idle`: no data for the idle limit; otherwise the total limit was hit.
    Timeout { idle: bool },
    Cancelled,
    TooLong,
    Keyring(String),
    Accessibility,
    History(String),
    Hotkey(String),
    PasteFailed,
    KeysFailed,
    Other(String),
}

impl AppError {
    pub fn kind(&self) -> &'static str {
        match self {
            AppError::NotConfigured => "NotConfigured",
            AppError::Unreachable { .. } => "Unreachable",
            AppError::Unauthorized => "Unauthorized",
            AppError::NotFound { .. } => "NotFound",
            AppError::RateLimited { .. } => "RateLimited",
            AppError::Server { .. } => "Server",
            AppError::BadAnswer => "BadAnswer",
            AppError::Timeout { .. } => "Timeout",
            AppError::Cancelled => "Cancelled",
            AppError::TooLong => "TooLong",
            AppError::Keyring(_) => "Keyring",
            AppError::Accessibility => "Accessibility",
            AppError::History(_) => "History",
            AppError::Hotkey(_) => "Hotkey",
            AppError::PasteFailed => "PasteFailed",
            AppError::KeysFailed => "KeysFailed",
            AppError::Other(_) => "Other",
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::NotConfigured => f.write_str("Set the AI endpoint to start checking."),
            AppError::Unreachable { url } => write!(f, "Cannot reach {url}"),
            AppError::Unauthorized => f.write_str("API key rejected"),
            AppError::NotFound { message, .. }
            | AppError::RateLimited { message, .. }
            | AppError::Server { message, .. } => f.write_str(message),
            AppError::BadAnswer => f.write_str("The model returned an unreadable answer"),
            AppError::Timeout { idle: true } => f.write_str("No answer for 20 seconds"),
            AppError::Timeout { idle: false } => f.write_str("No complete answer after 90 seconds"),
            AppError::Cancelled => f.write_str("Cancelled"),
            AppError::TooLong => f.write_str("Text is too long (max 4000 characters)"),
            AppError::Keyring(m) | AppError::History(m) | AppError::Hotkey(m) | AppError::Other(m) => {
                f.write_str(m)
            }
            AppError::Accessibility => {
                f.write_str("Typosucker needs the Accessibility permission to read your selection.")
            }
            AppError::PasteFailed => f.write_str("Could not paste; the text is on your clipboard"),
            AppError::KeysFailed => f.write_str("Could not paste; your clipboard was left as it was"),
        }
    }
}

impl std::error::Error for AppError {}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(None)?;
        m.serialize_entry("kind", self.kind())?;
        m.serialize_entry("message", &self.to_string())?;
        match self {
            AppError::Unreachable { url } => m.serialize_entry("url", url)?,
            AppError::NotFound { model, .. } => m.serialize_entry("model", model)?,
            AppError::RateLimited { status, .. } | AppError::Server { status, .. } => {
                m.serialize_entry("status", status)?
            }
            _ => {}
        }
        m.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    fn sample() -> CheckResult {
        let mut ex = BTreeMap::new();
        ex.insert("English".to_string(), "Past tense needed.".to_string());
        CheckResult {
            detected_language: "English".into(),
            mistakes: vec![Mistake {
                start: 4,
                end: 6,
                wrong: "go".into(),
                fix: "went".into(),
                category: "verb tense".into(),
                explanations: ex.clone(),
                located: true,
            }],
            corrected: "She went to school yesterday".into(),
            styles: Styles {
                casual: "c".into(),
                elegant: "e".into(),
                fun: "f".into(),
                professional: "p".into(),
            },
            suggestions: vec![Suggestion {
                title: "t".into(),
                example: "x".into(),
                explanations: ex,
            }],
        }
    }

    #[test]
    fn check_result_round_trips_with_exact_field_names() {
        let r = sample();
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(
            v,
            json!({
                "detected_language": "English",
                "mistakes": [{
                    "start": 4, "end": 6, "wrong": "go", "fix": "went",
                    "category": "verb tense",
                    "explanations": {"English": "Past tense needed."},
                    "located": true
                }],
                "corrected": "She went to school yesterday",
                "styles": {"casual": "c", "elegant": "e", "fun": "f", "professional": "p"},
                "suggestions": [{
                    "title": "t", "example": "x",
                    "explanations": {"English": "Past tense needed."}
                }]
            })
        );
        let back: CheckResult = serde_json::from_value(v).unwrap();
        assert_eq!(back, r);
    }

    #[test]
    fn captured_has_the_planned_fields_and_hides_the_window_handle() {
        let c = Captured {
            text: "hi".into(),
            from_selection: true,
            source_app: Some(SourceApp {
                id: "com.apple.TextEdit".into(),
                name: "TextEdit".into(),
                is_terminal: false,
                handle: Some(42),
            }),
            replace_allowed: true,
            too_long: false,
        };
        assert_eq!(
            serde_json::to_value(&c).unwrap(),
            json!({
                "text": "hi",
                "from_selection": true,
                "source_app": {"id": "com.apple.TextEdit", "name": "TextEdit", "is_terminal": false},
                "replace_allowed": true,
                "too_long": false
            })
        );
    }

    #[test]
    fn timeout_names_the_limit_that_was_hit() {
        let v = serde_json::to_value(AppError::Timeout { idle: true }).unwrap();
        assert_eq!(v, json!({"kind": "Timeout", "message": "No answer for 20 seconds"}));
        let v = serde_json::to_value(AppError::Timeout { idle: false }).unwrap();
        assert_eq!(v, json!({"kind": "Timeout", "message": "No complete answer after 90 seconds"}));
    }

    #[test]
    fn app_error_serializes_as_kind_and_message() {
        let v = serde_json::to_value(AppError::Unreachable { url: "http://x/v1".into() }).unwrap();
        assert_eq!(v["kind"], "Unreachable");
        assert_eq!(v["url"], "http://x/v1");
        assert!(v["message"].as_str().unwrap().contains("http://x/v1"));

        let v = serde_json::to_value(AppError::Other("choose one or two languages".into())).unwrap();
        assert_eq!(v["kind"], "Other");
        assert_eq!(v["message"], "choose one or two languages");

        let v = serde_json::to_value(AppError::Server { status: 502, message: "bad gateway".into() }).unwrap();
        assert_eq!(v["kind"], "Server");
        assert_eq!(v["status"], 502);
        assert_eq!(v["message"], "bad gateway");
    }
}
