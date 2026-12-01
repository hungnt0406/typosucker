# Streaming checks and a cleaner UI: design

**Date:** 2026-12-01
**Status:** Draft, awaiting review

## Summary

A check takes 7 to 30 seconds today (CLIProxyAPI log, `claude-haiku-5-5`),
and the panel shows nothing until the model has written the whole answer:
4 to 6 KB of JSON with mistakes, corrected text, four rewrites and up to six
suggestions, each explanation in one or two languages. The proxy itself is
not slow: other clients get answers through it in 1 to 3 seconds. The time
goes into writing a long answer.

This feature streams the answer. Each part (the detected language, each
mistake, the corrected text, each rewrite, each suggestion) appears in the
panel as soon as the model has written it, so the owner starts reading within
a few seconds. The total time does not change. The same feature also gives
the panel, Settings and History a cleaner, neutral look: greys, one muted
accent, thin borders, small section labels, and the four rewrites as tabs.

## Architecture

The panel calls `check_text` as today, but also passes a channel. The backend
sends the request with `stream: true`, reads the server-sent events, adds each
piece of text to the answer so far, and sends every newly complete part to
the panel through the channel. When the stream ends, the backend parses the
whole answer the same way as today (lenient parsing, offset repair, at most
6 suggestions), saves it to history, and the command resolves with the
`CheckResult`. The panel then renders that final result, which replaces the
streamed parts.

If the whole answer cannot be read, the backend sends a `reset` part, the
panel clears what it showed, and the backend retries once with the JSON note,
streaming again.

![Streaming check](images/streaming-check.drawio.svg)

Units:

- **Stream reader** (Rust, `ai_client`): turns the HTTP body into text
  pieces. It handles `data:` lines, `[DONE]`, and a non-streaming JSON body
  (fallback).
- **Part finder** (Rust, `ai_client`, pure function): given the answer so far,
  returns the parts that are complete and were not sent yet. It is testable
  without a network.
- **Panel renderer** (TypeScript, `panel/render.ts`): renders a partial
  result with placeholders, and the final result. History uses the same
  renderer with the final result only.
- **Styles** (CSS): one shared set of design tokens used by all three
  windows.

## User stories

### 1. See the first results within seconds (P1)

The owner selects text, presses the hotkey, and sees the first mistakes
appear in the panel while the model is still writing the rest.

**Independent test:** point the app at a fake endpoint that streams a known
answer slowly (one part every second); the first mistake is shown before the
stream ends.

**Acceptance scenarios**

1. **Given** a streaming endpoint, **when** a check starts, **then** the
   panel shows a "Checking" state with placeholders for the mistakes, the
   corrected text, the rewrites and the suggestions.
2. **Given** the model has written the detected language and the first
   mistake, **when** the backend has read them, **then** the panel shows them
   (the mistake highlighted in the text and listed), while the other
   placeholders stay.
3. **Given** the stream ends with a readable answer, **when** the command
   resolves, **then** the panel shows the complete result, exactly as the
   final parse gives it (repaired offsets included), and the "Checking" state
   ends.
4. **Given** a check is streaming, **when** the owner presses Cancel, Esc, or
   the hotkey again, **then** the request stops at once, nothing more is
   shown for it, and nothing is saved to history.

### 2. Copy or replace while the rest loads (P2)

As soon as the corrected text or a rewrite is complete, its Copy (and, where
allowed, Replace) button works, even if later parts are still loading.

**Independent test:** with the slow fake endpoint, press Copy on the
corrected text before the suggestions arrive; the clipboard holds that text.

**Acceptance scenarios**

1. **Given** the corrected text has arrived and suggestions have not,
   **when** the owner presses Copy on it, **then** the clipboard holds the
   corrected text.
2. **Given** a streamed part is shown, **when** the owner presses Replace,
   **then** the stream is cancelled and the text is pasted, as today.

### 3. A clean, neutral look (P1)

The panel, Settings and History look calm and finished: neutral greys, one
muted accent, a clear hierarchy, and no bright colours except a muted red and
green for wrong and fixed text.

**Independent test:** open each window in light and dark mode and compare it
with the rules in FR-020 to FR-029.

**Acceptance scenarios**

1. **Given** a result with mistakes, **when** it is shown, **then** the
   sections are, in order: the text with highlighted mistakes, Mistakes,
   Corrected, Rewrites (as four tabs: Casual, Elegant, Fun, Professional),
   Suggestions, each under a small uppercase label.
2. **Given** the system is in dark mode, **when** any window opens, **then**
   it uses the dark palette, with the same layout.
3. **Given** the Rewrites tabs, **when** the owner clicks a tab or uses the
   arrow keys on a focused tab, **then** that rewrite is shown with its Copy
   (and Replace) button.

## Requirements

**Streaming**

- **FR-001** Check requests must ask for a streamed answer (`"stream": true`
  in the body of `POST <base URL>/chat/completions`). Test connection stays
  a single, non-streamed request.
- **FR-002** The backend must read the answer as server-sent events: lines
  starting with `data: `, each a JSON chunk whose
  `choices[0].delta.content` is appended to the answer so far; `data:
  [DONE]` or the end of the body ends the answer. Chunks without content
  (role, usage, empty choices) are skipped.
- **FR-003** If the server answers with `Content-Type: application/json`
  instead of an event stream, the backend must read it as a whole answer, as
  today, and send no partial parts.
- **FR-004** While the answer streams, the backend must send each newly
  complete part to the panel, once, in the order the model wrote it. The
  parts are: `language` (the detected language), `mistake` (one object, with
  its index), `corrected`, `style` (the key and the text), and `suggestion`
  (one object, with its index). A part is complete when its JSON value is
  closed (the closing quote, `}` or `]` has arrived). Leading prose or a
  Markdown code fence before the JSON is skipped.
- **FR-005** Streamed mistakes must be placed in the text with the same rules
  as the final parse (FR-043 of the grammar coach spec: offsets checked
  against `wrong`, else first occurrence of `wrong`, else listed without a
  highlight). At most 6 streamed suggestions are shown.
- **FR-006** When the answer has ended, the backend must parse the whole
  answer as today. If it is readable, the result is saved to history (when
  history is on) and the command resolves with it; the panel then renders
  that result in place of the streamed parts.
- **FR-007** If the whole answer is not readable, the backend must send a
  `reset` part, then retry once with the JSON note (as today), streaming
  again. If the retry is not readable either, the command fails with the
  existing "bad answer" error. A part that could not be read while streaming
  is skipped; it does not by itself trigger the retry.
- **FR-008** The 45-second limit is replaced by two limits per request: no
  data for 20 seconds, or 90 seconds in total. Either one ends the request
  with the timeout error, whose message names the limit that was hit.
- **FR-009** Cancel, Esc, a new hotkey press and Replace must stop a
  streaming request at once (the HTTP connection is dropped). No part of a
  cancelled or replaced check may be shown after that, and nothing is saved.
- **FR-010** Only one check streams at a time, as today: a newer check
  cancels the older one, and parts from an older check are ignored.
- **FR-011** The panel must show placeholders (a skeleton line per section)
  for sections that have not arrived, and a small "Checking…" indicator with
  Cancel in the panel header until the check ends.
- **FR-012** Copy and Replace must work on any rewrite or corrected text that
  has fully arrived. Hover-linking between a mistake and its highlight works
  for streamed mistakes too.

**Look (all three windows)**

- **FR-020** All windows must share one set of design tokens (colours,
  spacing, radius, type sizes) in one CSS file imported by each window.
- **FR-021** Palette: neutral greys for background, surfaces, borders and
  text (three text levels: primary, secondary, muted); one muted accent
  (slate blue) used only for focus rings, the primary button and the selected
  tab; a muted red for wrong text and highlights and a muted green for fixes.
  No other colours. Both light and dark palettes, following the system
  setting.
- **FR-022** Type: the system font, a 13 to 14 px base, section labels 11 px
  uppercase with letter spacing in the secondary text colour. Line height
  about 1.5.
- **FR-023** Spacing on a 4 px grid. Borders 1 px in the border grey. Radius
  6 px on inputs, buttons and cards. No shadows inside the windows, no
  gradients.
- **FR-024** Buttons: one primary style (accent fill, used once per view:
  Check in the panel, Save in Settings) and one quiet style (no fill, border
  on hover) for everything else. Visible focus ring on every control for
  keyboard users.
- **FR-025** Panel layout from top: the grab bar (kept, restyled to blend
  with the header), a header row with the "Checking…" indicator and Cancel,
  the text box with Check below it (with the `⌘↩` hint), then the result
  sections of story 3, scenario 1.
- **FR-026** Mistakes are compact rows: `wrong → fix`, the category as a small
  grey tag, the explanations below in the secondary text colour, each
  prefixed by its language name.
- **FR-027** Rewrites are shown as four tabs with one rewrite visible at a
  time, Copy (and Replace) beside it. Casual is selected first. The tabs
  follow the ARIA tabs pattern (arrow keys move between tabs).
- **FR-028** Settings: fields grouped under small section labels
  (Connection, Explanations, Shortcut, History), inputs full width, status
  messages in the secondary text colour (errors in the muted red), the
  missing-endpoint note as a neutral bordered box.
- **FR-029** History: a search field and Clear all at the top, rows with the
  first line, then date, language and mistake count as muted text, a thin
  separator between rows, and the opened entry rendered with the same
  renderer as the panel (no streaming).
- **FR-030** All existing behaviour, element ids that tests depend on,
  keyboard shortcuts and accessibility roles are kept; only the look and the
  rewrites layout change.

## Failure handling

| Failure | Result |
|---|---|
| The endpoint ignores `stream: true` and returns plain JSON | The whole answer is read as today; no partial parts; the result shows at the end. |
| The stream stops sending data for 20 s | The request ends; the panel shows "No answer for 20 seconds" with Retry. Parts already shown stay visible above the error. |
| The answer takes more than 90 s in total | The request ends; the panel shows "No complete answer after 90 seconds" with Retry. Parts shown stay. |
| The connection drops mid-stream | The answer so far is parsed; if it is not readable, the existing "cannot reach" error is shown with Retry. Parts shown stay. |
| A streamed part cannot be read (bad JSON inside a value) | That part is skipped; the final parse decides. |
| The whole answer is unreadable | `reset`, panel clears, one retry (streamed); if still unreadable, the existing bad-answer error. |
| An HTTP error status (401, 404, 429, 5xx) | Same errors as today; nothing is streamed. |
| The panel closes or a new check starts mid-stream | The request is cancelled; late parts are ignored; nothing saved. |

## Success criteria

- **SC-001** With a fake endpoint that streams a 5 KB answer over 10
  seconds, the first mistake is visible in the panel within 2 seconds of the
  first mistake being sent.
- **SC-002** With a real model through CLIProxyAPI, the owner sees the first
  mistake within about 5 seconds for a 200-character text.
- **SC-003** The final result shown after streaming equals the result shown
  today for the same answer (same mistakes, offsets, versions, suggestions),
  and it is the one saved to history.
- **SC-004** A cancelled check never shows a part after Cancel, and never
  writes to history.
- **SC-005** Each window, in light and dark mode, uses only the colours of
  FR-021 (checked by the owner, with screenshots in the final review).
- **SC-006** `npm test` exits 0; the stream reader, the part finder (split at
  every byte position of a sample answer), the timeouts, the fallback and
  the panel's partial rendering are covered by tests that use no network.

## Assumptions

- The owner chose streaming one call over splitting into two calls or asking
  for less. The prompt and the schema stay the same, so answer quality does
  not change.
- The part finder is written in-house (a small scanner that tracks strings,
  escapes and brace depth); no new dependency. Partial strings are not shown
  while they are being written (a part appears only when complete), which
  keeps the panel from flickering.
- Parts reach the panel through a Tauri channel passed to `check_text`; the
  command still resolves with the final `CheckResult`, so History and tests
  keep their shape.
- The final result replaces the streamed view in one render; it should look
  the same, apart from any offset repair.
- 20 s idle and 90 s total replace the 45 s limit because a streaming answer
  that is still arriving should not be cut off; FR-044 of the grammar coach
  spec is superseded.
- `scripts/fake-ai.mjs` learns to stream (a delay per chunk, set by a flag),
  so the owner can try streaming by hand.
- The accent is a muted slate blue; the wrong/fix red and green are toned
  down from today's. No new font files: the system font only.
- The grab bar, sizes and window placement from the panel move/resize
  feature are kept; only their colours change.
- Real-window checks (streaming feel, the look in both modes) are added to
  `docs/owner-checks.md`, because agent runs cannot drive the real windows.

## Out of scope

- Showing text of a part while it is still being written (word-by-word
  typing).
- Changing the prompt, the schema, the model or the number of suggestions.
- Two parallel calls or caching answers.
- A theme switch in Settings (the windows follow the system setting).
- Custom fonts, icons or animations beyond the skeleton placeholders and a
  small spinner.
