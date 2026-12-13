//! Lenient parsing of the model's answer.

use crate::types::{AppError, CheckResult, Mistake, Styles, Suggestion};
use serde::Deserialize;
use std::collections::BTreeMap;

const MAX_SUGGESTIONS: usize = 6;

#[derive(Deserialize)]
pub(crate) struct RawMistake {
    #[serde(default)]
    pub(crate) start: i64,
    #[serde(default)]
    pub(crate) end: i64,
    pub(crate) wrong: String,
    pub(crate) fix: String,
    pub(crate) category: String,
    #[serde(default)]
    pub(crate) explanations: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct RawAnswer {
    detected_language: String,
    mistakes: Vec<RawMistake>,
    corrected: String,
    styles: Styles,
    suggestions: Vec<Suggestion>,
}

/// Parses the model's answer. `original` is the text that was checked; the
/// offsets of each mistake are verified against it (character offsets).
pub fn parse_answer(raw: &str, original: &str, _langs: &[String]) -> Result<CheckResult, AppError> {
    // shortcut: takes first `{` to last `}`, so prose with braces around the
    // JSON breaks it; upgrade if models start doing that (it costs a retry).
    let (open, close) = (raw.find('{'), raw.rfind('}'));
    let json = match (open, close) {
        (Some(o), Some(c)) if o < c => &raw[o..=c],
        _ => return Err(AppError::BadAnswer),
    };
    let answer: RawAnswer = serde_json::from_str(json).map_err(|_| AppError::BadAnswer)?;

    let chars: Vec<char> = original.chars().collect();
    Ok(CheckResult {
        detected_language: answer.detected_language,
        mistakes: answer.mistakes.into_iter().map(|m| place(m, &chars)).collect(),
        corrected: answer.corrected,
        styles: answer.styles,
        suggestions: answer.suggestions.into_iter().take(MAX_SUGGESTIONS).collect(),
    })
}

/// Keeps the model's offsets when they point at `wrong`; otherwise looks for
/// `wrong` in the text; otherwise keeps the mistake unlocated.
pub(crate) fn place(m: RawMistake, chars: &[char]) -> Mistake {
    let wrong: Vec<char> = m.wrong.chars().collect();
    let claimed = usize::try_from(m.start).ok().zip(usize::try_from(m.end).ok());
    let found = match claimed {
        Some((s, e)) if s <= e && e <= chars.len() && chars[s..e] == wrong[..] => Some(s),
        _ => chars.windows(wrong.len().max(1)).position(|w| w == &wrong[..]),
    };
    let (start, end, located) = match found {
        Some(s) if !wrong.is_empty() => (s, s + wrong.len(), true),
        _ => (0, 0, false),
    };
    Mistake {
        start,
        end,
        wrong: m.wrong,
        fix: m.fix,
        category: m.category,
        explanations: m.explanations,
        located,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn langs() -> Vec<String> {
        vec!["English".to_string()]
    }

    /// A valid answer with one mistake; tests override parts of it.
    fn answer(mistakes: Value) -> Value {
        json!({
            "detected_language": "English",
            "mistakes": mistakes,
            "corrected": "fixed",
            "styles": {"casual": "c", "elegant": "e", "fun": "f", "professional": "p"},
            "suggestions": [
                {"title": "t", "example": "x", "explanations": {"English": "why"}}
            ]
        })
    }

    fn mistake(start: i64, end: i64, wrong: &str) -> Value {
        json!({"start": start, "end": end, "wrong": wrong, "fix": "went",
               "category": "verb tense", "explanations": {"English": "past"}})
    }

    fn parse(v: &Value, original: &str) -> Result<CheckResult, AppError> {
        parse_answer(&v.to_string(), original, &langs())
    }

    fn chars(s: &str, a: usize, b: usize) -> String {
        s.chars().skip(a).take(b - a).collect()
    }

    #[test]
    fn plain_json_maps_every_field() {
        let r = parse(&answer(json!([mistake(4, 6, "go")])), "She go to school").unwrap();
        assert_eq!(r.detected_language, "English");
        assert_eq!(r.corrected, "fixed");
        assert_eq!(r.styles.fun, "f");
        assert_eq!(r.suggestions[0].title, "t");
        let m = &r.mistakes[0];
        assert_eq!((m.start, m.end, m.wrong.as_str(), m.fix.as_str()), (4, 6, "go", "went"));
        assert_eq!(m.category, "verb tense");
        assert_eq!(m.explanations["English"], "past");
        assert!(m.located);
    }

    #[test]
    fn fenced_and_prefaced_json_is_accepted() {
        let body = answer(json!([mistake(4, 6, "go")])).to_string();
        for raw in [
            format!("```json\n{body}\n```"),
            format!("```\n{body}\n```"),
            format!("Here you go:\n{body}"),
        ] {
            let r = parse_answer(&raw, "She go to school", &langs()).unwrap();
            assert_eq!(r.mistakes.len(), 1, "raw: {raw}");
        }
    }

    #[test]
    fn wrong_offsets_are_corrected_by_searching_for_the_text() {
        let r = parse(&answer(json!([mistake(0, 2, "go")])), "She go to school").unwrap();
        let m = &r.mistakes[0];
        assert_eq!((m.start, m.end, m.located), (4, 6, true));
    }

    #[test]
    fn text_not_in_the_original_is_kept_but_not_located() {
        let r = parse(&answer(json!([mistake(4, 6, "xyz")])), "She go to school").unwrap();
        let m = &r.mistakes[0];
        assert_eq!((m.start, m.end, m.located, m.wrong.as_str()), (0, 0, false, "xyz"));
    }

    #[test]
    fn offsets_are_character_offsets_for_non_ascii_text() {
        for (original, wrong) in [("Tôi đi học hôm qua", "học"), ("私は昨日学校に行く", "行く")] {
            let start = original.find(wrong).map(|b| original[..b].chars().count()).unwrap();
            let end = start + wrong.chars().count();
            // Right offsets stay; byte offsets from a sloppy model get fixed.
            let b = original.find(wrong).unwrap() as i64;
            for (s, e) in [(start as i64, end as i64), (b, b + wrong.len() as i64)] {
                let r = parse(&answer(json!([mistake(s, e, wrong)])), original).unwrap();
                let m = &r.mistakes[0];
                assert!(m.located);
                assert_eq!(chars(original, m.start, m.end), wrong);
            }
        }
    }

    #[test]
    fn out_of_range_and_overlapping_mistakes_never_panic() {
        let original = "She go to school";
        let r = parse(
            &answer(json!([
                mistake(100, 200, "school"), // out of range, relocatable
                mistake(100, 200, "nope"),   // out of range, not found
                mistake(6, 4, "go"),         // end before start
                mistake(-3, 2, "She"),       // negative
                mistake(4, 6, "go"),
                mistake(5, 8, "o t"),        // overlaps the previous one
            ])),
            original,
        )
        .unwrap();
        assert_eq!(r.mistakes.len(), 6);
        assert_eq!((r.mistakes[0].start, r.mistakes[0].located), (10, true));
        assert!(!r.mistakes[1].located);
        for m in r.mistakes.iter().filter(|m| m.located) {
            assert_eq!(chars(original, m.start, m.end), m.wrong);
        }
    }

    #[test]
    fn empty_wrong_text_is_not_located() {
        let r = parse(&answer(json!([mistake(0, 0, "")])), "abc").unwrap();
        assert!(!r.mistakes[0].located);
    }

    #[test]
    fn missing_fun_style_or_suggestions_is_a_bad_answer() {
        let mut a = answer(json!([]));
        a["styles"].as_object_mut().unwrap().remove("fun");
        assert_eq!(parse(&a, "x"), Err(AppError::BadAnswer));

        let mut a = answer(json!([]));
        a.as_object_mut().unwrap().remove("suggestions");
        assert_eq!(parse(&a, "x"), Err(AppError::BadAnswer));
    }

    #[test]
    fn mistake_missing_fix_or_category_is_a_bad_answer() {
        for field in ["fix", "category"] {
            let mut m = mistake(4, 6, "go");
            m.as_object_mut().unwrap().remove(field);
            assert_eq!(
                parse(&answer(json!([m])), "She go to school"),
                Err(AppError::BadAnswer),
                "missing {field}"
            );
        }
    }

    #[test]
    fn mistake_missing_offsets_or_explanations_is_still_accepted() {
        let mut m = mistake(4, 6, "go");
        let o = m.as_object_mut().unwrap();
        o.remove("start");
        o.remove("end");
        o.remove("explanations");
        let r = parse(&answer(json!([m])), "She go to school").unwrap();
        assert_eq!((r.mistakes[0].start, r.mistakes[0].located), (4, true));
    }

    #[test]
    fn missing_explanation_language_is_kept() {
        let r = parse_answer(
            &answer(json!([mistake(4, 6, "go")])).to_string(),
            "She go to school",
            &["Vietnamese".to_string(), "English".to_string()],
        )
        .unwrap();
        assert_eq!(r.mistakes[0].explanations.len(), 1);
    }

    #[test]
    fn not_json_is_a_bad_answer() {
        for raw in ["", "I cannot help with that.", "{ not json", "[1, 2]"] {
            assert_eq!(parse_answer(raw, "x", &langs()), Err(AppError::BadAnswer), "raw: {raw}");
        }
    }

    #[test]
    fn more_than_six_suggestions_are_cut_to_six() {
        let mut a = answer(json!([]));
        let s = a["suggestions"][0].clone();
        a["suggestions"] = Value::Array(vec![s; 9]);
        assert_eq!(parse(&a, "x").unwrap().suggestions.len(), 6);
    }
}
