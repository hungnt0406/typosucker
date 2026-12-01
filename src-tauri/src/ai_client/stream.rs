//! Streaming helpers: finds complete parts in a growing answer, and decodes
//! server-sent events.

use super::parse::{place, RawMistake};
use crate::types::{Mistake, Suggestion};
use serde::Serialize;

const MAX_SUGGESTIONS: usize = 6;
const STYLE_KEYS: [&str; 4] = ["casual", "elegant", "fun", "professional"];

/// One finished piece of the answer, sent to the panel as it completes.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Part {
    Language { value: String },
    Mistake { index: usize, mistake: Mistake },
    Corrected { value: String },
    Style { key: String, value: String },
    Suggestion { index: usize, suggestion: Suggestion },
    Reset,
}

/// Which part a JSON value turns into once it closes.
#[derive(Clone, Copy, Debug)]
enum Target {
    Language,
    Mistake(usize),
    Corrected,
    Style(&'static str),
    Suggestion(usize),
}

impl Target {
    /// A part is a string or an object; a value of another type is not one.
    fn accepts(self, open: char) -> bool {
        match self {
            Target::Mistake(_) | Target::Suggestion(_) => open == '{',
            _ => open == '"',
        }
    }
}

struct Frame {
    is_obj: bool,
    state: State,
    key: String,
    /// Arrays: number of values closed so far.
    index: usize,
    start: usize,
    target: Option<Target>,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    KeyOrEnd,
    Key,
    Colon,
    Value,
    ValueOrEnd,
    CommaOrEnd,
}

/// Scans `text` from the start and returns every part-shaped value that is
/// closed, in order, as `(target, json slice)`. The result for a longer text
/// always starts with the result for a shorter one.
fn scan(text: &str) -> Vec<(Target, &str)> {
    let mut found = vec![];
    let mut stack: Vec<Frame> = vec![];
    let mut string: Option<(usize, bool, Option<Target>)> = None; // (start, is_key, target)
    let mut escaped = false;
    let mut scalar = false;

    macro_rules! close_value {
        () => {
            if let Some(f) = stack.last_mut() {
                f.index += 1;
                f.state = State::CommaOrEnd;
            }
        };
    }

    for (i, c) in text.char_indices() {
        if let Some((start, is_key, target)) = string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                string = None;
                let slice = &text[start..=i];
                let f = stack.last_mut().expect("a string is always inside a frame");
                if is_key {
                    f.key = serde_json::from_str(slice).unwrap_or_default();
                    f.state = State::Colon;
                } else {
                    if let Some(t) = target {
                        found.push((t, slice));
                    }
                    close_value!();
                }
            }
            continue;
        }
        if scalar {
            if c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.') {
                continue;
            }
            scalar = false;
            close_value!();
        }
        if c.is_whitespace() {
            continue;
        }

        let Some(top) = stack.last() else {
            if c == '{' {
                stack.push(new_frame(true, i, None));
            }
            continue;
        };
        let ok = match (top.is_obj, top.state, c) {
            (true, State::KeyOrEnd | State::Key, '"') => {
                string = Some((i, true, None));
                true
            }
            (true, State::KeyOrEnd, '}') | (true, State::CommaOrEnd, '}') | (false, State::ValueOrEnd | State::CommaOrEnd, ']') => {
                let f = stack.pop().expect("checked above");
                if let Some(t) = f.target {
                    found.push((t, &text[f.start..=i]));
                }
                if stack.is_empty() {
                    break; // the top-level object is closed; the rest is ignored
                }
                close_value!();
                true
            }
            (true, State::Colon, ':') => {
                stack.last_mut().expect("checked above").state = State::Value;
                true
            }
            (true, State::CommaOrEnd, ',') => {
                stack.last_mut().expect("checked above").state = State::Key;
                true
            }
            (false, State::CommaOrEnd, ',') => {
                stack.last_mut().expect("checked above").state = State::Value;
                true
            }
            (true, State::Value, _) | (false, State::Value | State::ValueOrEnd, _) => {
                let target = target_for(&stack).filter(|t| t.accepts(c));
                match c {
                    '"' => {
                        string = Some((i, false, target));
                        true
                    }
                    '{' | '[' => {
                        stack.push(new_frame(c == '{', i, target));
                        true
                    }
                    c if c.is_ascii_alphanumeric() || c == '-' => {
                        scalar = true;
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        if !ok {
            // A syntax error drops the partial object; scanning goes on at the next `{`
            // (this very character, if it is one).
            stack.clear();
            string = None;
            scalar = false;
            if c == '{' {
                stack.push(new_frame(true, i, None));
            }
        }
    }
    found
}

fn new_frame(is_obj: bool, start: usize, target: Option<Target>) -> Frame {
    let state = if is_obj { State::KeyOrEnd } else { State::ValueOrEnd };
    Frame { is_obj, state, key: String::new(), index: 0, start, target }
}

/// The part the next value in the top frame would be, from the path to it.
fn target_for(stack: &[Frame]) -> Option<Target> {
    match stack {
        [root] => match root.key.as_str() {
            "detected_language" => Some(Target::Language),
            "corrected" => Some(Target::Corrected),
            _ => None,
        },
        [root, inner] if !inner.is_obj && root.key == "mistakes" => Some(Target::Mistake(inner.index)),
        [root, inner] if !inner.is_obj && root.key == "suggestions" && inner.index < MAX_SUGGESTIONS => {
            Some(Target::Suggestion(inner.index))
        }
        [root, inner] if inner.is_obj && root.key == "styles" => {
            STYLE_KEYS.iter().find(|k| **k == inner.key).map(|k| Target::Style(k))
        }
        _ => None,
    }
}

/// Collects the answer text and returns each part once, as soon as it is
/// complete.
pub struct PartFinder {
    original: Vec<char>,
    text: String,
    /// How many closed values were already handled (sent or skipped).
    handled: usize,
}

impl PartFinder {
    pub fn new(original: &str) -> Self {
        PartFinder { original: original.chars().collect(), text: String::new(), handled: 0 }
    }

    /// Appends `piece` and returns the parts that became complete, each once, in answer order.
    pub fn push(&mut self, piece: &str) -> Vec<Part> {
        self.text.push_str(piece);
        let found = scan(&self.text);
        let parts = found[self.handled..].iter().filter_map(|(t, json)| self.part(*t, json)).collect();
        self.handled = found.len();
        parts
    }

    /// The whole answer text received so far.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// `None` when the value does not have the shape of its part: it is skipped.
    fn part(&self, target: Target, json: &str) -> Option<Part> {
        Some(match target {
            Target::Language => Part::Language { value: serde_json::from_str(json).ok()? },
            Target::Corrected => Part::Corrected { value: serde_json::from_str(json).ok()? },
            Target::Style(key) => Part::Style { key: key.to_string(), value: serde_json::from_str(json).ok()? },
            Target::Mistake(index) => {
                let raw: RawMistake = serde_json::from_str(json).ok()?;
                Part::Mistake { index, mistake: place(raw, &self.original) }
            }
            Target::Suggestion(index) => Part::Suggestion { index, suggestion: serde_json::from_str(json).ok()? },
        })
    }
}

pub enum SseEvent {
    Content(String),
    Done,
}

/// Turns the bytes of a server-sent event body into events.
pub struct SseDecoder {
    /// Bytes of the line that has not ended yet.
    pending: Vec<u8>,
}

impl SseDecoder {
    pub fn new() -> Self {
        SseDecoder { pending: vec![] }
    }

    /// Feeds raw body bytes (may split lines and UTF-8 characters anywhere).
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<SseEvent> {
        self.pending.extend_from_slice(bytes);
        let mut events = vec![];
        while let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=end).collect();
            // A whole line is whole UTF-8: `\n` never occurs inside a character.
            let line = String::from_utf8_lossy(&line);
            events.extend(decode_line(line.trim_end_matches(['\r', '\n'])));
        }
        events
    }
}

impl Default for SseDecoder {
    fn default() -> Self {
        Self::new()
    }
}

fn decode_line(line: &str) -> Option<SseEvent> {
    let data = line.strip_prefix("data:")?.trim_start();
    if data == "[DONE]" {
        return Some(SseEvent::Done);
    }
    let chunk: serde_json::Value = serde_json::from_str(data).ok()?;
    let content = chunk["choices"][0]["delta"]["content"].as_str().filter(|s| !s.is_empty())?;
    Some(SseEvent::Content(content.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const TEXT: &str = "She go to school yesterday";

    /// Written in the schema's key order: `json!` sorts keys, and the finder
    /// emits parts in the order the model wrote them.
    fn answer() -> String {
        let suggestions: Vec<_> = (0..8)
            .map(|i| json!({"title": format!("t{i}"), "example": "x", "explanations": {"English": "y"}}))
            .collect();
        format!(
            r#"{{"detected_language": "English",
            "mistakes": [
                {{"start": 4, "end": 6, "wrong": "go", "fix": "went", "category": "verb tense",
                 "explanations": {{"English": "past \"tense\" {{needed}}"}}}},
                {{"start": 0, "end": 0, "wrong": "school", "fix": "the school", "category": "article",
                 "explanations": {{"English": "x"}}}}
            ],
            "corrected": "She went to school yesterday",
            "styles": {{"casual": "c", "elegant": "e", "fun": "f", "professional": "p"}},
            "suggestions": {}}}"#,
            json!(suggestions)
        )
    }

    fn kinds(parts: &[Part]) -> Vec<String> {
        parts.iter().map(|p| serde_json::to_value(p).unwrap()["kind"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn whole_answer_gives_every_part_in_order() {
        let parts = PartFinder::new(TEXT).push(&answer());
        assert_eq!(kinds(&parts), [
            "language", "mistake", "mistake", "corrected", "style", "style", "style", "style",
            "suggestion", "suggestion", "suggestion", "suggestion", "suggestion", "suggestion",
        ]);
    }

    #[test]
    fn split_at_every_byte_gives_the_same_parts() {
        let a = answer();
        let whole = PartFinder::new(TEXT).push(&a);
        for cut in 1..a.len() {
            if !a.is_char_boundary(cut) { continue; }
            let mut f = PartFinder::new(TEXT);
            let mut got = f.push(&a[..cut]);
            got.extend(f.push(&a[cut..]));
            assert_eq!(got, whole, "cut at {cut}");
        }
    }

    #[test]
    fn one_character_at_a_time_gives_the_same_parts() {
        let a = answer();
        let mut f = PartFinder::new(TEXT);
        let got: Vec<Part> = a.chars().flat_map(|c| f.push(&c.to_string())).collect();
        assert_eq!(got, PartFinder::new(TEXT).push(&a));
    }

    #[test]
    fn a_part_is_not_sent_before_it_is_closed() {
        let a = answer();
        let end_of_first_mistake = a.find("}},").unwrap() + 2; // after the mistake's closing brace
        let mut f = PartFinder::new(TEXT);
        let early = f.push(&a[..end_of_first_mistake - 1]);
        assert_eq!(kinds(&early), ["language"]);
        assert_eq!(kinds(&f.push(&a[end_of_first_mistake - 1..end_of_first_mistake])), ["mistake"]);
    }

    #[test]
    fn mistakes_are_placed_like_the_final_parse() {
        let parts = PartFinder::new(TEXT).push(&answer());
        let Part::Mistake { index: 1, mistake } = &parts[2] else { panic!("{:?}", parts[2]) };
        assert_eq!((mistake.start, mistake.end, mistake.located), (10, 16, true), "relocated to the first `school`");
    }

    #[test]
    fn prose_and_a_code_fence_before_the_json_are_skipped() {
        let parts = PartFinder::new(TEXT).push(&format!("Here you go {{not json\n```json\n{}\n```", answer()));
        // the first `{` is in prose: the finder must start at the `{` that opens a valid object.
        assert!(kinds(&parts).contains(&"corrected".to_string()));
    }

    #[test]
    fn a_mistake_that_does_not_deserialize_is_skipped() {
        let bad = r#"{"detected_language": "English", "mistakes": [{"wrong": "go"}], "corrected": "x"}"#;
        assert_eq!(kinds(&PartFinder::new(TEXT).push(bad)), ["language", "corrected"]);
    }

    #[test]
    fn sse_decoder_reads_content_and_done_across_splits() {
        let chunk = |s: &str| format!("data: {}\n\n", json!({"choices": [{"delta": {"content": s}}]}));
        let body = format!(": ping\n\ndata: {}\n\n{}{}data: [DONE]\n\n",
            json!({"choices": [{"delta": {"role": "assistant"}}]}), chunk("Hé"), chunk("llo"));
        let bytes = body.as_bytes();
        for cut in 1..bytes.len() {
            let mut d = SseDecoder::new();
            let mut ev = d.feed(&bytes[..cut]);
            ev.extend(d.feed(&bytes[cut..]));
            let text: String = ev.iter().filter_map(|e| match e { SseEvent::Content(s) => Some(s.as_str()), _ => None }).collect();
            assert_eq!(text, "Héllo", "cut at {cut}");
            assert!(matches!(ev.last(), Some(SseEvent::Done)), "cut at {cut}");
        }
    }
}
