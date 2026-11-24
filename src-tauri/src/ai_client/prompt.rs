//! Prompt building.

use serde_json::{json, Value};

/// System + user messages. The user message is the text, unchanged.
pub fn build_messages(text: &str, langs: &[String]) -> Value {
    let lang_list = langs.join(", ");
    let keys = langs.iter().map(|l| format!("\"{l}\"")).collect::<Vec<_>>().join(", ");
    let system = format!(
        r#"You are a grammar coach. The user message is a text to check. Find its grammar mistakes, explain them, rewrite the text in several styles and give learning suggestions.

Reply with one JSON object only, no Markdown, no text outside the JSON, in exactly this schema:
{{
  "detected_language": "name of the language of the text, in English",
  "mistakes": [
    {{
      "start": 0,
      "end": 0,
      "wrong": "the wrong part, copied exactly from the text",
      "fix": "the corrected part",
      "category": "short category, for example \"verb tense\" or \"article\"",
      "explanations": {{ <language>: "why it is wrong" }}
    }}
  ],
  "corrected": "the text with only the mistakes fixed",
  "styles": {{
    "casual": "the text rewritten in a casual style",
    "elegant": "the text rewritten in an elegant style",
    "fun": "the text rewritten in a fun style",
    "professional": "the text rewritten in a professional style"
  }},
  "suggestions": [
    {{
      "title": "a better word choice, useful phrase, idiom or natural alternative",
      "example": "an example sentence",
      "explanations": {{ <language>: "why and when to use it" }}
    }}
  ]
}}

Rules:
- "start" and "end" are character offsets (not bytes) into the user text, counted from 0; "end" is exclusive, so the text from "start" to "end" equals "wrong".
- If there are no mistakes, "mistakes" is an empty array.
- Every "explanations" object has one entry for each of these languages, keyed by exactly these names: {keys}. Write each explanation in the language it is keyed by ({lang_list}).
- Write "corrected" and every style in the detected language of the text.
- Give 3 to 6 suggestions about this text."#
    );
    json!([
        {"role": "system", "content": system},
        {"role": "user", "content": text},
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn langs(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    fn system(text: &str, l: &[&str]) -> String {
        build_messages(text, &langs(l))[0]["content"].as_str().unwrap().to_string()
    }

    #[test]
    fn system_prompt_names_every_schema_field() {
        let s = system("hi", &["English"]);
        for f in [
            "detected_language", "mistakes", "start", "end", "wrong", "fix", "category",
            "explanations", "corrected", "styles", "casual", "elegant", "fun", "professional",
            "suggestions", "title", "example",
        ] {
            assert!(s.contains(f), "system prompt misses `{f}`");
        }
    }

    #[test]
    fn system_prompt_rules() {
        let s = system("hi", &["English"]);
        assert!(s.contains("character offsets"));
        assert!(s.contains("3 to 6"));
        assert!(s.contains("detected language"));
        assert!(s.contains("Reply with one JSON object only"));
    }

    #[test]
    fn system_prompt_names_each_explanation_language() {
        let s = system("hi", &["Vietnamese", "English"]);
        assert!(s.contains("Vietnamese") && s.contains("English"));
    }

    #[test]
    fn user_message_is_the_text_unchanged() {
        let m = build_messages("  She go\nto school ", &langs(&["English"]));
        assert_eq!(m[0]["role"], "system");
        assert_eq!(m[1]["role"], "user");
        assert_eq!(m[1]["content"], "  She go\nto school ");
        assert_eq!(m.as_array().unwrap().len(), 2);
    }
}
