Mode: split
Developer model: cliproxy/claude-sonnet-5-5
Reviewer model: gpt-6.1-sol

# Streaming checks and a cleaner UI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Checks stream: each part of the model's answer appears in the panel as soon as it is complete. All three windows get one neutral, minimal design system.

**Architecture:** A pure Rust `PartFinder` turns the answer-so-far into complete parts. `ai_client::check` reads server-sent events, feeds the finder, and calls an `on_part` callback. It still parses the whole answer at the end, as today. `check_text` takes a Tauri `Channel<Part>` and forwards parts to the panel. The panel renders a partial result with skeleton placeholders, and the final `CheckResult` replaces it. A shared `src/shared/theme.css` holds the design tokens for every window.

**Tech Stack:** Tauri 2 (Rust, reqwest, tokio), TypeScript, Vite, Vitest. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-01-streaming-and-ui-refresh-design.md`

## Global Constraints

- No new dependencies (npm or cargo). Tokio features may be extended only if a feature of an existing crate is needed; record it in a decision file.
- The prompt and the answer schema do not change (spec, Out of scope).
- Check requests send `"stream": true`; Test connection is not streamed (FR-001).
- Timeouts: 20 s without data, or 90 s total, per request (FR-008). The 45 s limit is gone.
- Only complete, finally parsed answers are saved to history (FR-006, SC-004).
- Colours: neutral greys, one muted slate-blue accent (focus ring, primary button, selected tab), a muted red (wrong) and a muted green (fix). No other colours. Light and dark modes follow the system (FR-021).
- 4 px spacing grid, 1 px borders, 6 px radius, no shadows or gradients inside the windows (FR-023).
- Element ids and classes that existing tests use are kept unless a task says otherwise (FR-030).
- Tests: `npm test` from the repo root must exit 0. No test reaches the network.
- Decisions made without asking go in `docs/superpowers/decisions/`, one file each, format in `AGENTS.md`.

---

## File map

- Create `src-tauri/src/ai_client/stream.rs`: `Part`, `PartFinder`, `SseDecoder` (pure, unit tests in the file).
- Modify `src-tauri/src/ai_client/parse.rs`: make `RawMistake` and `place` `pub(crate)`.
- Modify `src-tauri/src/ai_client/mod.rs`: streaming request, timeouts, fallback, reset, `on_part`.
- Modify `src-tauri/src/types.rs`: `AppError::Timeout { idle: bool }`, its message.
- Modify `src-tauri/src/settings.rs`: `ai_config` sets the new timeouts.
- Modify `src-tauri/src/commands.rs`: `check_text` takes `on_part: Channel<Part>`; `run_check_text` takes a callback.
- Modify `src-tauri/tests/ai_client.rs`: streaming tests.
- Modify `src/types.ts`, `src/ipc.ts`, `src/shared/errors.ts`.
- Modify `src/panel/render.ts`, `src/panel/panel.ts`, `src/panel/panel.css`.
- Create `src/shared/theme.css`; modify `src/settings/settings.ts`, `src/settings/settings.css`, `src/history/history.ts`, `src/history/history.css`.
- Modify `scripts/fake-ai.mjs`, `README.md`, `docs/owner-checks.md`.
- Tests: `tests/ui/panel.test.ts`, `tests/ui/copy_replace.test.ts`, `tests/ui/history.test.ts`, `tests/ui/settings.test.ts`, `tests/ui/errors.test.ts`, new `tests/ui/theme.test.ts`.

Parallel marks: Task 1 → Task 2 → Task 3 is the backend chain. Task 4 needs Task 3 (the `Part` type in TS). Task 5 could run beside Tasks 1 to 3. Task 6 needs Task 5. The board runs them one at a time in this order.

---

### Task 1: Part finder and event-stream decoder (pure Rust)

**Files:**
- Create: `src-tauri/src/ai_client/stream.rs`
- Modify: `src-tauri/src/ai_client/mod.rs` (add `mod stream; pub use stream::{Part, PartFinder, SseDecoder, SseEvent};`), `src-tauri/src/ai_client/parse.rs` (make `RawMistake`, its fields and `place` `pub(crate)`)

**Interfaces:**
- Produces:
  ```rust
  #[derive(Serialize, Clone, Debug, PartialEq)]
  #[serde(tag = "kind", rename_all = "snake_case")]
  pub enum Part {
      Language { value: String },
      Mistake { index: usize, mistake: Mistake },
      Corrected { value: String },
      Style { key: String, value: String },   // key: casual|elegant|fun|professional
      Suggestion { index: usize, suggestion: Suggestion },
      Reset,
  }

  pub struct PartFinder { /* answer so far + what was sent */ }
  impl PartFinder {
      pub fn new(original: &str) -> Self;
      /// Appends `piece` and returns the parts that became complete, each once, in answer order.
      pub fn push(&mut self, piece: &str) -> Vec<Part>;
      /// The whole answer text received so far.
      pub fn text(&self) -> &str;
  }

  pub enum SseEvent { Content(String), Done }
  pub struct SseDecoder { /* partial line buffer */ }
  impl SseDecoder {
      pub fn new() -> Self;
      /// Feeds raw body bytes (may split lines and UTF-8 characters anywhere).
      pub fn feed(&mut self, bytes: &[u8]) -> Vec<SseEvent>;
  }
  ```

Rules for `PartFinder` (FR-004, FR-005):
1. Skip everything before the first `{` (prose, a "```json" fence).
2. Track JSON structure with a small scanner: inside or outside a string, escape state, a stack of object and array frames with the current key. No new crate.
3. Emit when a value closes, at these paths only:
   - `detected_language` string → `Language`
   - `mistakes[i]` object → `Mistake { index: i, mistake }`. Deserialize as `parse::RawMistake`, then `parse::place(raw, &original_chars)`. If it does not deserialize (for example a missing `fix`), skip it and do not emit.
   - `corrected` string → `Corrected`
   - `styles.<key>` string, key one of the four style keys → `Style`
   - `suggestions[i]` object → `Suggestion` for `i < 6` only; skip any that do not deserialize.
4. Each part is emitted once. Pushing more text never re-emits.
5. Content after the top-level object closes is ignored.

Rules for `SseDecoder` (FR-002):
- Split on `\n` (strip a trailing `\r`). Keep an incomplete last line, and incomplete UTF-8 bytes, for the next `feed`.
- A line `data: [DONE]` → `Done`.
- A line `data: <json>` → if `choices[0].delta.content` is a non-empty string, `Content(it)`; otherwise nothing.
- Empty lines, `:` comments, `event:`, `id:` lines and unparsable JSON → nothing.

- [ ] **Step 1: Write the failing tests** in `stream.rs` (`#[cfg(test)] mod tests`):

```rust
use super::*;
use serde_json::json;

const TEXT: &str = "She go to school yesterday";

fn answer() -> String {
    json!({
        "detected_language": "English",
        "mistakes": [
            {"start": 4, "end": 6, "wrong": "go", "fix": "went", "category": "verb tense",
             "explanations": {"English": "past \"tense\" {needed}"}},
            {"start": 0, "end": 0, "wrong": "school", "fix": "the school", "category": "article",
             "explanations": {"English": "x"}}
        ],
        "corrected": "She went to school yesterday",
        "styles": {"casual": "c", "elegant": "e", "fun": "f", "professional": "p"},
        "suggestions": (0..8).map(|i| json!({"title": format!("t{i}"), "example": "x", "explanations": {"English": "y"}})).collect::<Vec<_>>()
    }).to_string()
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
    let bad = json!({"detected_language": "English", "mistakes": [{"wrong": "go"}], "corrected": "x"}).to_string();
    assert_eq!(kinds(&PartFinder::new(TEXT).push(&bad)), ["language", "corrected"]);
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
```

Fix the "prose with braces" rule in step 3: when the scanner hits a syntax error before the top-level object closes (for example `{not json`), it drops what it has and restarts at the next `{`. The test above checks this.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --manifest-path src-tauri/Cargo.toml stream::`
Expected: compile errors (types not defined).

- [ ] **Step 3: Implement** `stream.rs` to the rules above. Keep the scanner allocation-light. Answers are at most about 10 KB, so rescanning the buffer from the last safe point on each push is acceptable. Record the scanner's approach in a decision file.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --manifest-path src-tauri/Cargo.toml stream::` then `npm test`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/ai_client docs/superpowers/decisions
git commit -m "feat: part finder and event-stream decoder for streamed answers"
```

---

### Task 2: Streaming AI client with idle and total timeouts

**Files:**
- Modify: `src-tauri/src/ai_client/mod.rs`, `src-tauri/src/types.rs`, `src-tauri/src/settings.rs`, `src-tauri/tests/ai_client.rs`

**Interfaces:**
- Consumes: `Part`, `PartFinder`, `SseDecoder`, `SseEvent` from Task 1.
- Produces:
  ```rust
  pub const IDLE_TIMEOUT: Duration = Duration::from_secs(20);
  pub const TOTAL_TIMEOUT: Duration = Duration::from_secs(90);
  pub struct AiConfig { pub base_url, pub api_key, pub model, pub explanation_languages,
                        pub idle_timeout: Duration, pub total_timeout: Duration }   // `timeout` and REQUEST_TIMEOUT are removed
  pub async fn check(cfg: &AiConfig, text: &str, cancel: CancellationToken,
                     on_part: &(dyn Fn(Part) + Send + Sync)) -> Result<CheckResult, AppError>;
  AppError::Timeout { idle: bool }
  // Display: idle → "No answer for 20 seconds"; total → "No complete answer after 90 seconds"
  ```
  `test_connection(cfg)` keeps its signature, sends no `stream` field, and uses `total_timeout`.

Behaviour (FR-001 to FR-010):
1. The body is today's body plus `"stream": true`.
2. Non-2xx status: map errors as today (read the whole body). Nothing is streamed and there is no retry.
3. 2xx with a `content-type` starting with `text/event-stream`: read with `resp.chunk()` in a loop. Each `chunk()` call is wrapped in `tokio::time::timeout(idle_timeout, ..)`, and the whole attempt in `tokio::time::timeout(total_timeout, ..)` (per attempt). Feed `SseDecoder`, then push `Content` into `PartFinder` and call `on_part` for every returned part. Stop at `Done` or the end of the body.
4. 2xx with any other content type: read the whole body, then take `choices[0].message.content` as today (FR-003). No parts.
5. Then `parse_answer(finder.text() or content, text, langs)`. On `BadAnswer` in the first attempt: call `on_part(Part::Reset)`, then retry with the JSON note as today (FR-007).
6. A transport error mid-stream: parse what arrived. If that is unreadable, return `Unreachable` (no retry; spec, failure table).
7. Cancel works as today via `tokio::select!`; dropping the future drops the connection.
8. Update `settings.rs` `ai_config` to set `idle_timeout: IDLE_TIMEOUT, total_timeout: TOTAL_TIMEOUT`, and update its test.
9. Update the `Display` tests in `types.rs`. The serialized error stays `{kind: "Timeout", message}`.

- [ ] **Step 1: Write the failing tests** in `src-tauri/tests/ai_client.rs`. Change the `cfg()` helper to the new fields (idle 5 s, total 10 s). Change `run()` to pass a no-op `&|_| {}`. Replace `default_timeout_is_45_seconds` with a test of `IDLE_TIMEOUT == 20 s` and `TOTAL_TIMEOUT == 90 s`. Add these:

```rust
fn sse(pieces: &[&str]) -> ResponseTemplate {
    let mut body = String::new();
    for p in pieces {
        body += &format!("data: {}\n\n", json!({"choices": [{"delta": {"content": p}}]}));
    }
    body += "data: [DONE]\n\n";
    ResponseTemplate::new(200).insert_header("content-type", "text/event-stream").set_body_string(body)
}

fn halves(s: &str) -> Vec<&str> { let m = s.len() / 2; let m = (0..=m).rev().find(|i| s.is_char_boundary(*i)).unwrap(); vec![&s[..m], &s[m..]] }

#[tokio::test]
async fn streamed_answer_sends_parts_then_returns_the_parsed_result() {
    let a = valid_answer();
    let s = server_with(sse(&halves(&a))).await;
    let parts = std::sync::Mutex::new(vec![]);
    let r = check(&cfg(&s.uri(), None), TEXT, CancellationToken::new(), &|p| parts.lock().unwrap().push(p)).await.unwrap();
    assert_eq!(r.corrected, "She went to school");
    let kinds: Vec<_> = parts.lock().unwrap().iter().map(|p| serde_json::to_value(p).unwrap()["kind"].clone()).collect();
    assert_eq!(kinds[0], "language");
    assert!(kinds.contains(&json!("mistake")) && kinds.contains(&json!("suggestion")));
    assert_eq!(bodies(&s).await[0]["stream"], true);
}

#[tokio::test]
async fn plain_json_answer_still_works_without_parts() {
    let s = server_with(completion(&valid_answer())).await;
    let n = std::sync::atomic::AtomicUsize::new(0);
    let r = check(&cfg(&s.uri(), None), TEXT, CancellationToken::new(), &|_| { n.fetch_add(1, std::sync::atomic::Ordering::SeqCst); }).await;
    assert!(r.is_ok());
    assert_eq!(n.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn unreadable_stream_sends_reset_and_retries_once() {
    let s = MockServer::start().await;
    Mock::given(method("POST")).respond_with(sse(&["{\"detected_language\": \"English\", oops"])).up_to_n_times(1).mount(&s).await;
    Mock::given(method("POST")).respond_with(sse(&[&valid_answer()])).mount(&s).await;
    let parts = std::sync::Mutex::new(vec![]);
    let r = check(&cfg(&s.uri(), None), TEXT, CancellationToken::new(), &|p| parts.lock().unwrap().push(p)).await;
    assert!(r.is_ok());
    let p = parts.lock().unwrap();
    let reset_at = p.iter().position(|x| *x == typosucker_lib::ai_client::Part::Reset).expect("reset sent");
    assert!(p[..reset_at].iter().any(|x| matches!(x, typosucker_lib::ai_client::Part::Language { .. })));
    assert_eq!(s.received_requests().await.unwrap().len(), 2);
    let b = bodies(&s).await;
    assert_eq!(b[1]["messages"].as_array().unwrap().last().unwrap()["role"], "user");
}

#[tokio::test]
async fn idle_stream_times_out_with_the_idle_message() {
    let s = server_with(sse(&[&valid_answer()]).set_delay(Duration::from_secs(2))).await;
    let mut c = cfg(&s.uri(), None);
    c.idle_timeout = Duration::from_millis(200);
    let e = check(&c, TEXT, CancellationToken::new(), &|_| {}).await.unwrap_err();
    assert_eq!(e, AppError::Timeout { idle: true });
    assert_eq!(e.to_string(), "No answer for 20 seconds");
}

#[tokio::test]
async fn total_limit_times_out_with_the_total_message() {
    let s = server_with(sse(&[&valid_answer()]).set_delay(Duration::from_secs(2))).await;
    let mut c = cfg(&s.uri(), None);
    c.total_timeout = Duration::from_millis(200);
    let e = check(&c, TEXT, CancellationToken::new(), &|_| {}).await.unwrap_err();
    assert_eq!(e, AppError::Timeout { idle: false });
    assert_eq!(e.to_string(), "No complete answer after 90 seconds");
}
```

Note: wiremock delays the whole response. That is enough for these tests, because the idle limit wraps the wait for headers and each chunk. Update `slow_server_times_out` and `cancel_mid_request_is_cancelled` to the new signature, and check that `test_connection`'s body has no `stream` field.

The idle-vs-total rule when both could fire: if the idle limit is shorter, it fires first. `idle_stream_times_out` sets only idle short and `total_limit` sets only total short, so each test is unambiguous.

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test --manifest-path src-tauri/Cargo.toml --test ai_client`
Expected: compile errors / FAIL.

- [ ] **Step 3: Implement** the behaviour above in `ai_client/mod.rs`. Fix every caller of the old `timeout` field and of `check` (`commands.rs` passes `&|_| {}` for now; Task 3 wires the channel).

- [ ] **Step 4: Run** `npm test`. Expected: PASS (the TS errors test still expects the old 45 s text: update `src/shared/errors.ts` `Timeout` to `view(err.message, true)` and its row in `tests/ui/errors.test.ts` to `{ kind: "Timeout", message: "No answer for 20 seconds" }` → `"No answer for 20 seconds"`).

- [ ] **Step 5: Commit**

```bash
git add src-tauri src/shared/errors.ts tests/ui/errors.test.ts docs/superpowers/decisions
git commit -m "feat: stream check answers with idle and total timeouts"
```

---

### Task 3: Send parts to the panel through a channel; streaming fake endpoint

**Files:**
- Modify: `src-tauri/src/commands.rs`, `src/types.ts`, `src/ipc.ts`, `scripts/fake-ai.mjs`, `README.md`

**Interfaces:**
- Consumes: `ai_client::check(.., on_part)`, `Part`.
- Produces:
  - Rust: `pub async fn run_check_text(settings, history, panel, text: &str, on_part: &(dyn Fn(Part) + Send + Sync)) -> Result<CheckResult, AppError>`; `#[tauri::command] pub async fn check_text(.., text: String, on_part: tauri::ipc::Channel<Part>)`. Each part is sent with `on_part.send(p)` (errors ignored).
  - TS `src/types.ts`:
    ```ts
    export type Part =
      | { kind: "language"; value: string }
      | { kind: "mistake"; index: number; mistake: Mistake }
      | { kind: "corrected"; value: string }
      | { kind: "style"; key: StyleKey; value: string }
      | { kind: "suggestion"; index: number; suggestion: Suggestion }
      | { kind: "reset" };
    ```
  - TS `src/ipc.ts`: `export function checkText(text: string, onPart: (p: Part) => void = () => {}): Promise<CheckResult>`. It creates `new Channel<Part>()`, sets `onmessage = onPart`, and calls `call("check_text", { text, onPart: channel })`.

- [ ] **Step 1: Write failing tests.** In `commands.rs` tests, change the fixture's `check` to collect parts:

```rust
async fn check_with_parts(&self, text: &str) -> (Result<CheckResult, AppError>, Vec<Part>) {
    let parts = std::sync::Mutex::new(vec![]);
    let r = run_check_text(&self.settings, &self.history, &self.panel, text, &|p| parts.lock().unwrap().push(p)).await;
    (r, parts.into_inner().unwrap())
}

#[tokio::test]
async fn streamed_check_forwards_parts_and_saves_only_the_final_result() {
    let s = sse_server(Duration::ZERO).await;   // like `server`, but an event-stream body of answer() in 3 pieces
    let f = fixture(&s.uri(), true);
    let (r, parts) = f.check_with_parts("She go to school").await;
    assert!(r.is_ok());
    assert!(!parts.is_empty());
    assert_eq!(f.rows(), 1);
}

#[tokio::test]
async fn a_cancelled_stream_saves_nothing() {
    let s = sse_server(Duration::from_secs(5)).await;
    let f = fixture(&s.uri(), true);
    let (r, _) = tokio::join!(f.check_with_parts("She go"), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        f.panel.cancel_request();
    });
    assert_eq!(r.0, Err(AppError::Cancelled));
    assert_eq!(f.rows(), 0);
}
```

Keep the existing `check` helper (now passing `&|_| {}`) so the other tests stay as they are.

- [ ] **Step 2: Run** `cargo test --manifest-path src-tauri/Cargo.toml commands::` and expect FAIL.
- [ ] **Step 3: Implement** the Rust and TS changes. Existing UI tests mock `ipc.checkText`, so they keep passing. Panel tests that assert `toHaveBeenCalledWith(TEXT)` must change to `toHaveBeenCalledWith(TEXT, expect.any(Function))`, because Task 4 passes a callback. Make that change in Task 4, not here.
- [ ] **Step 4: Fake endpoint.** `scripts/fake-ai.mjs` reads `--delay <ms>` (default 0). When the request body has `stream: true`, it answers `text/event-stream`: the answer JSON cut into about 40 pieces, one `data:` chunk per piece, `delay` ms apart, then `data: [DONE]`. Otherwise it answers as today. Document it in `README.md` under Testing: `node scripts/fake-ai.mjs 8318 --delay 250`. Check it by hand with `curl -N` and paste the first lines of output into the task's decision file.
- [ ] **Step 5: Run** `npm test` and expect PASS.
- [ ] **Step 6: Commit**

```bash
git add src-tauri src/types.ts src/ipc.ts scripts/fake-ai.mjs README.md docs/superpowers/decisions
git commit -m "feat: stream check parts to the panel; fake endpoint can stream"
```

---

### Task 4: Panel renders streamed parts with placeholders

**Files:**
- Modify: `src/panel/render.ts`, `src/panel/panel.ts`, `tests/ui/panel.test.ts`, `tests/ui/copy_replace.test.ts`

**Interfaces:**
- Consumes: `Part`, `checkText(text, onPart)`.
- Produces (in `render.ts`):
  ```ts
  export interface PartialResult {
    detected_language?: string;
    mistakes: (Mistake | undefined)[];   // by index
    corrected?: string;
    styles: Partial<Styles>;
    suggestions: (Suggestion | undefined)[];
  }
  export const emptyPartial = (): PartialResult => ({ mistakes: [], styles: {}, suggestions: [] });
  export function applyPart(p: PartialResult, part: Part): PartialResult;   // `reset` returns emptyPartial()
  /** Renders a partial result: missing sections show `.skeleton` placeholders. */
  export function renderPartial(container: HTMLElement, partial: PartialResult, opts: RenderOptions): void;
  ```
  `renderResult` keeps its signature. Both use the same section builders, so a finished section looks the same in both.

Behaviour (FR-011, FR-012):
- When a check starts, `#result` shows `renderPartial(emptyPartial())`: the original text, and one `.skeleton` block in each of Mistakes, Corrected, Rewrites and Suggestions.
- Each part re-renders the partial. Re-rendering the whole container is fine, but the selected rewrite tab and the scroll position must be kept.
- The Mistakes skeleton stays until `corrected` arrives (mistakes come before it in the schema). Then "No mistakes found" shows if none arrived.
- Parts from an old or cancelled check are ignored (the `mine !== latest` guard also applies in the `onPart` callback).
- When the command resolves, `renderResult` replaces the partial.
- On an error after some parts: the parts stay, and the error shows in `#error` above them. Skeletons are removed.
- Copy and Replace on any shown version work before the check ends. Replace also cancels the running check (call `cancel()` first).
- `#loading` with Cancel stays as is (Task 5 moves it into the header).

- [ ] **Step 1: Write failing tests** in `tests/ui/panel.test.ts`:

```ts
describe("streaming", () => {
  it("shows placeholders, then each part as it arrives, then the final result", async () => {
    let onPart!: (p: Part) => void;
    let finish!: (r: CheckResult) => void;
    vi.mocked(ipc.checkText).mockImplementation((_t, cb) => { onPart = cb!; return new Promise((r) => (finish = r)); });
    const root = await mount();
    await open(root);
    const out = $(root, "#result");
    expect(out.querySelectorAll(".skeleton").length).toBeGreaterThanOrEqual(4);
    onPart({ kind: "language", value: "English" });
    onPart({ kind: "mistake", index: 0, mistake: result.mistakes[0] });
    expect($(out, ".mistakes li").textContent).toContain("go → went");
    expect($(out, "mark.mistake").textContent).toBe("go");
    expect($(out, ".suggestions .skeleton")).toBeTruthy();
    onPart({ kind: "corrected", value: result.corrected });
    expect($(out, ".corrected").textContent).toContain(result.corrected);
    finish(result);
    await flush();
    expect(out.querySelectorAll(".skeleton")).toHaveLength(0);
    expect($(root, "#loading").hidden).toBe(true);
  });

  it("clears shown parts on reset", async () => { /* language, mistake, reset → no .mistakes li, skeletons back */ });

  it("ignores parts that arrive after Cancel", async () => { /* cancel, then onPart(mistake) → no li */ });

  it("keeps shown parts and shows the error when the stream fails", async () => { /* onPart(corrected) then reject Timeout → #error text and .corrected still there */ });
});
```

Write the three short tests fully, following the first one's pattern. In `tests/ui/copy_replace.test.ts`, add: Copy on the Corrected version works while the check is still pending; Replace while pending calls `cancelCheck` before `replaceText`. Update the existing `toHaveBeenCalledWith(TEXT)` to `(TEXT, expect.any(Function))`.

- [ ] **Step 2: Run** `npx vitest run tests/ui/panel.test.ts tests/ui/copy_replace.test.ts` and expect FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `npm test` and expect PASS.
- [ ] **Step 5: Commit**

```bash
git add src/panel tests/ui docs/superpowers/decisions
git commit -m "feat: panel shows streamed parts with placeholders"
```

---

### Task 5: Design tokens and the new panel look, rewrites as tabs

**Files:**
- Create: `src/shared/theme.css`, `tests/ui/theme.test.ts`
- Modify: `src/panel/panel.css`, `src/panel/panel.ts`, `src/panel/render.ts`, `tests/ui/panel.test.ts`, `tests/ui/copy_replace.test.ts`, `tests/ui/history.test.ts` (selectors only)

**Interfaces:**
- Produces: CSS custom properties in `theme.css`, used by every window:
  `--bg, --surface, --surface-2, --border, --text, --text-2, --text-3, --accent, --accent-text, --wrong, --wrong-bg, --fix, --focus` and
  `--space-1 … --space-6` (4, 8, 12, 16, 24, 32 px), `--radius: 6px`, `--font-size: 13.5px`, `--font-size-sm: 12px`, `--font-size-label: 11px`.
  Classes: `.label` (11 px uppercase, letter-spacing 0.06em, `--text-2`), `.btn` (quiet), `.btn.primary`, `.tag`, `.skeleton` (a grey bar with a slow pulse, no colour), `.spinner`.
  Rewrites markup: `<section class="styles"><div role="tablist">` with four `<button role="tab" aria-selected aria-controls>` (labels Casual, Elegant, Fun, Professional), then one `<div role="tabpanel" class="version">` showing the selected rewrite (`<strong hidden>` label kept for tests, text, Copy, Replace).

Palette (copy exactly):
- Light: `--bg #ffffff`, `--surface #fafafa`, `--surface-2 #f4f4f5`, `--border #e4e4e7`, `--text #18181b`, `--text-2 #52525b`, `--text-3 #a1a1aa`, `--accent #475569`, `--accent-text #ffffff`, `--wrong #b42318`, `--wrong-bg #b4231814`, `--fix #15803d`, `--focus #47556966`.
- Dark: `--bg #18181b`, `--surface #1f1f23`, `--surface-2 #27272a`, `--border #34343a`, `--text #f4f4f5`, `--text-2 #a1a1aa`, `--text-3 #71717a`, `--accent #94a3b8`, `--accent-text #18181b`, `--wrong #f87171`, `--wrong-bg #f8717120`, `--fix #4ade80`, `--focus #94a3b866`.

Panel layout (FR-025 to FR-027):
- The grab bar is 20 px, `--surface`, with a bottom border; the grip uses `--text-3`.
- A header row under it, `#status-bar`: `#loading` (spinner + "Checking…" + quiet Cancel) on the left. It is empty and collapsed when idle.
- The textarea gets `--surface` background, a 1 px border, the radius, and an accent focus ring. Below it, on the right: a hint `⌘↩` (`Ctrl+↩` on Linux, from `navigator.platform`) in `--text-3`, then `#check` as `.btn.primary`.
- Result sections, each with a `.label` heading: the original text as a `--surface` card with `mark.mistake` (`--wrong-bg` background, 1 px `--wrong` underline, no wavy line); "Mistakes" (rows: `.wrong` struck in `--wrong`, `→`, `.fix` in `--fix` weight 600, `.category` as `.tag`, explanations in `--text-2` with the language name in `--text-3`); "Corrected" (text plus Copy and Replace as quiet buttons); "Rewrites" (tabs); "Suggestions" (title weight 600, example in `--text-2` italic, explanations).
- The detected language becomes a small `.tag` on the right of the "Original" label, not its own line. Keep the class `detected-language` on it.
- Copy and Replace are `.btn` (quiet). Hover shows a border; the focus ring is `--focus`.
- Tabs: the selected tab has `--text` with a 2 px `--accent` underline, the others `--text-2`. Left and right arrow keys move the selection and focus; Home and End go to the first and last tab.

- [ ] **Step 1: Write failing tests.**
  - `tests/ui/theme.test.ts`: import `theme.css?raw`, and `panel.css?raw`, `settings.css?raw` and `history.css?raw`. Assert:
    (a) every hex colour in all four files is one of the palette values above;
    (b) `theme.css` has a `prefers-color-scheme: dark` block;
    (c) no `box-shadow` and no `gradient` in any of the four files;
    (d) each window's TS file imports `../shared/theme.css`. Read the TS source with `?raw`.
  - `tests/ui/panel.test.ts`: change the section order test to
    `["original", "mistakes", "corrected", "styles", "suggestions"]`, each section having a `.label`. Add a tabs test: four `[role=tab]` with the labels in order, Casual selected, clicking Fun shows the Fun text, ArrowRight from Fun selects Professional, End selects Professional, Home selects Casual.
  - Update `version(root, label)` in `copy_replace.test.ts` and the history test: select the tab first (`[role=tab]` with that text), then use the tabpanel. Corrected keeps its own `.version` row with `<strong>Corrected</strong>`.
- [ ] **Step 2: Run** `npx vitest run` and expect FAIL.
- [ ] **Step 3: Implement.** Theme (a) means Settings and History CSS must already drop their own colours here. Replace their `#d33` / `#8884` etc. with tokens; Task 6 does their layout.
- [ ] **Step 4: Run** `npm test`, then `npm run build:ui`. Expect PASS and a built `dist/`.
- [ ] **Step 5: Commit**

```bash
git add src tests/ui docs/superpowers/decisions
git commit -m "feat: shared design tokens, new panel look, rewrites as tabs"
```

---

### Task 6: Settings and History look; owner checks

**Files:**
- Modify: `src/settings/settings.ts`, `src/settings/settings.css`, `src/history/history.ts`, `src/history/history.css`, `tests/ui/settings.test.ts`, `tests/ui/history.test.ts`, `docs/owner-checks.md`, `README.md`

**Interfaces:**
- Consumes: `theme.css` tokens and classes from Task 5.
- Produces: no new TS API. All existing ids (`base_url`, `api_key`, `clear_key`, `model`, `hotkey`, `save_history`, `save`, `test`, `status`, `search`, `clear_all`, `list`, `detail`, `error`) are kept.

Settings (FR-028):
- Four `<section>`s, each with a `.label` heading: Connection (Base URL, API key, remove-key checkbox, Model), Explanations (language checkboxes in a 3-column grid), Shortcut (Hotkey), History (Save history).
- Each field label sits above its input in `--text-2` 12 px. Inputs are full width, 32 px high, `--surface`, with a border, the radius and the focus ring.
- The missing-endpoint `.note` is a neutral box: `--surface-2` background, a 1 px border and a 3 px `--accent` left border. No amber.
- Footer row: `#test` quiet, `#save` primary, right-aligned. `#status` is `--text-2` and gets the class `error` (`--wrong`) for failures.

History (FR-029):
- Toolbar: the search field with flex 1, and Clear all as a quiet button.
- Rows: the first line in `--text`, then a second line with date · language · "N mistakes" in `--text-3` 12 px. A 1 px `--border` separator, a hover background of `--surface-2`, and the delete button as a quiet icon-less "Delete" shown on row hover or focus.
- Detail: the entry rendered with `renderResult` (Task 5 look) under a `.label` "Entry".
- `#error` uses `--wrong`.

- [ ] **Step 1: Write failing tests.**
  - settings: four sections with labels Connection, Explanations, Shortcut, History in order. A failed save or test adds `class="error"` to `#status`, and a success removes it.
  - history: each row has `.first-line` and `.meta` holding the date, the language and "2 mistakes" (or "1 mistake"). `#detail` has a `.label` "Entry" once an entry is open.
- [ ] **Step 2: Run** `npx vitest run tests/ui/settings.test.ts tests/ui/history.test.ts` and expect FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Owner checks.** Add a section "Streaming and look" to `docs/owner-checks.md`:
  (1) With `node scripts/fake-ai.mjs 8318 --delay 250`, check `She go to school yesterday`. Placeholders show, parts appear one by one over about 10 s, and Copy on Corrected works before the end.
  (2) Cancel mid-stream: nothing more appears, and History has no new row.
  (3) With the real CLIProxyAPI model, the first mistake appears within about 5 s for a 200-character text.
  (4) Panel, Settings and History in light and dark mode: only greys, the slate accent, and the muted red and green; no shadows.
  (5) Rewrites tabs work with the mouse and with the arrow keys.
  In `README.md`, update the timeout text (20 s / 90 s) if it is mentioned, and the panel description (rewrites as tabs).
- [ ] **Step 5: Run** `npm test` and `npm run build:ui`. Expect PASS.
- [ ] **Step 6: Commit**

```bash
git add src tests/ui docs README.md
git commit -m "feat: new Settings and History look; owner checks for streaming and look"
```

---

## Spec coverage

- FR-001 to FR-003: Task 2. FR-004 and FR-005: Task 1. FR-006 to FR-010: Tasks 2 and 3. FR-011 and FR-012: Task 4.
- FR-020 to FR-027: Task 5. FR-028 and FR-029: Task 6. FR-030: every task (existing tests kept).
- SC-001: Task 4 tests plus owner check 1. SC-002: owner check 3. SC-003: Task 2 (the final parse is the same function) and Task 3 (history). SC-004: Tasks 3 and 4. SC-005: Task 5 theme test plus owner check 4. SC-006: Tasks 1 to 4.
