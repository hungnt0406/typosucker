Mode: split
Developer model: cliproxy/claude-sonnet-5-5
Reviewer model: gpt-6.1-sol

# Grammar coach Implementation Plan

> **For agentic workers:** Work one task at a time, test first (red, green,
> commit). Steps use checkbox (`- [ ]`) syntax for tracking. The PM does not
> write code: this plan fixes files, interfaces and the exact test cases; the
> developer writes the code and the tests.

**Goal:** A Tauri 2 tray app for macOS and Linux that checks selected text on a
hotkey, explains mistakes in one or two chosen languages, offers style
rewrites and suggestions, copies or replaces, and keeps a local history.

**Architecture:** Rust core split into single-purpose modules (`settings`,
`ai_client`, `history`, `capture`, `replace`, `hotkey`) tied together by
`commands` (Tauri IPC). A plain TypeScript UI (Vite, no framework) renders
three windows (panel, history, settings) and only talks to `commands`.
Platform code sits behind traits so every module is unit-testable with fakes.

**Tech Stack:** Rust (stable, edition 2021), Tauri 2, TypeScript + Vite +
Vitest, SQLite (`rusqlite` bundled), `reqwest` (rustls), `serde`/`serde_json`,
`tokio`, `keyring`, `enigo`, Tauri plugins `global-shortcut`,
`single-instance`, `clipboard-manager`, `tokio-util` (cancellation). Platform crates: `objc2` /
`objc2-app-kit` (macOS pasteboard and frontmost app), `x11rb` (Linux X11
PRIMARY and active window), `wl-clipboard-rs` (Wayland PRIMARY). Dev only:
`wiremock` (fake HTTP server), `tempfile`, `jsdom`.

**Spec:** `docs/superpowers/specs/2026-11-23-grammar-coach-design.md`

## Global Constraints

- One codebase builds a macOS `.app` (Apple Silicon) and a Linux AppImage and
  `.deb` (FR-001).
- `npm test` from the repo root runs the TypeScript type check
  (`tsc --noEmit`), `cargo test` (in `src-tauri`) and Vitest, exits non-zero
  if any fails, and never reaches the network (FR-060, SC-005).
- Default hotkey: ⌥⌘G on macOS (accelerator `Alt+Command+G`), Ctrl+Alt+G on
  Linux (accelerator `Control+Alt+G`) (FR-010).
- Text limit 4000 characters after trimming (FR-015). Request timeout 45 s
  (FR-044). `temperature` 0.3 (FR-041).
- Capture: clipboard-change wait 300 ms (FR-011). Replace: wait 300 ms after
  paste before restoring (FR-032). "Copied" shows for 2 s (FR-030).
- Style keys exactly `casual`, `elegant`, `fun`, `professional`; labels
  Casual, Elegant, Fun, Professional (FR-025).
- Suggestions: 3 to 6 (FR-026). Explanation languages: 1 or 2 from a list of
  at least 20; default `["English"]` (FR-040).
- API key only in the system keyring, never in a file or log (FR-046).
- The UI never calls the network, keyring or disk directly; only Tauri
  commands (spec, Architecture).
- No dependencies beyond the Tech Stack line without the owner's approval.
- Secrets never go in the repo. Tests use `wiremock`, temp dirs and a fake
  keyring.

## File structure

```
AGENTS.md                         Tests, Branches, Conventions, Records
README.md                         build, permissions, CLIProxyAPI, Wayland
package.json                      scripts: dev, build, test, test:ui, test:rust
vite.config.ts  vitest.config.ts  tsconfig.json
index.html  history.html  settings.html     one entry per window
src/
  ipc.ts                          typed wrappers over invoke() (the only place invoke is called)
  types.ts                        TS mirror of the Rust types below
  panel/{panel.ts, render.ts, highlight.ts, panel.css}
  history/{history.ts, history.css}
  settings/{settings.ts, settings.css}
  shared/{languages.ts, errors.ts}
tests/ui/                         Vitest + jsdom tests, ipc mocked
src-tauri/
  Cargo.toml  tauri.conf.json  capabilities/default.json
  src/main.rs                     calls lib::run()
  src/lib.rs                      builder: plugins, tray, windows, commands
  src/types.rs                    CheckResult, Mistake, Styles, Suggestion, Captured, AppError
  src/settings.rs                 Settings, SettingsStore, SecretStore trait
  src/ai_client/{mod.rs, prompt.rs, parse.rs}
  src/history.rs                  HistoryStore (SQLite)
  src/capture/{mod.rs, macos.rs, linux_x11.rs, linux_wayland.rs, terminals.rs}
  src/replace.rs
  src/hotkey.rs
  src/commands.rs
  tests/                          integration tests (wiremock)
```

## Shared types (defined in Task 1, used by every task)

Rust, in `src-tauri/src/types.rs`. All types except `AppError` are
`Serialize + Deserialize + Clone + Debug + PartialEq`,
`serde(rename_all = "snake_case")`:

- `Mistake { start: usize, end: usize, wrong: String, fix: String, category: String, explanations: BTreeMap<String, String>, located: bool }`
  (`start`/`end` are **character** offsets, not bytes; `located` is false when
  the mistake could not be placed in the text)
- `Styles { casual: String, elegant: String, fun: String, professional: String }`
- `Suggestion { title: String, example: String, explanations: BTreeMap<String, String> }`
- `CheckResult { detected_language: String, mistakes: Vec<Mistake>, corrected: String, styles: Styles, suggestions: Vec<Suggestion> }`
- `Captured { text: String, from_selection: bool, source_app: Option<SourceApp>, replace_allowed: bool, too_long: bool }`
- `SourceApp { id: String, name: String, is_terminal: bool }` (macOS: bundle id;
  X11: WM_CLASS; plus platform window handle kept in Rust only)
- `AppError` enum (`Clone + Debug + PartialEq`, hand-written `Serialize`,
  `Display` and `std::error::Error`; **no** `Deserialize`, errors only travel
  Rust → UI). Variants exactly:
  `NotConfigured`, `Unreachable { url: String }`, `Unauthorized`,
  `NotFound { model: String, message: String }`,
  `RateLimited { status: u16, message: String }`,
  `Server { status: u16, message: String }`, `BadAnswer`, `Timeout`,
  `Cancelled`, `TooLong`, `Keyring(String)`, `Accessibility`,
  `History(String)`, `Hotkey(String)`, `PasteFailed`, `KeysFailed`,
  `Other(String)`. (`KeysFailed` added by the owner in Task 10: the paste
  key press failed and the clipboard was restored.)
  `message` on the three server variants is the server's error text.
  Serialized as one flat object `{ kind, message, url?, model?, status? }`:
  `kind` is the PascalCase variant name, `message` is the `Display` text,
  `url`/`model`/`status` only on the variants that have them.
  `AppError::kind() -> &'static str` returns `kind`. Already built in Task 1
  (see `docs/superpowers/decisions/2026-11-23-app-error-shape.md`, approved
  by the owner).

TypeScript mirror in `src/types.ts` with identical field names.

## Parallel marks

Tasks 2, 3, 4 and 5 depend only on Task 1 and could run in parallel. Task 6
needs 5. Task 7 needs 2, 3 and 6. Task 8 needs 5 and 7. Task 9 needs all. Task 10 (final-review fix) needs 8 and 9.
(The board runs them one at a time, in order.)

---

### Task 1: Scaffold, AGENTS.md, test command, tray shell

**Covers:** FR-001, FR-002, FR-003 (single instance only), FR-060, FR-061.

**Files:**
- Create: `AGENTS.md`, `package.json`, `vite.config.ts`, `vitest.config.ts`,
  `tsconfig.json`, `index.html`, `history.html`, `settings.html`,
  `src/ipc.ts`, `src/types.ts`, `src-tauri/**` (from the layout above, files
  with empty modules where later tasks fill them), `tests/ui/smoke.test.ts`
- Modify: `.gitignore` (keep `.credentials/`; add `node_modules/`, `dist/`,
  `src-tauri/target/`, `src-tauri/gen/`)

**Interfaces:**
- Produces: the shared types above; `lib::run()`; three windows with labels
  `panel`, `history`, `settings` (hidden at start, `panel` is
  `alwaysOnTop`, undecorated, not resizable, 640×720); tray menu items with
  ids `check`, `history`, `settings`, `quit`; `npm test`.

- [ ] **Step 1:** Write `AGENTS.md`: a `## Tests` section saying "Run
  `npm test` from the repo root. It must exit 0." Then copy the `Branches`,
  `Conventions` and `Records` sections word for word from Appendix A at the
  end of this plan (Backroom's `AGENTS.md`). Keep every line.
- [ ] **Step 2:** Scaffold Tauri 2 + Vite vanilla-ts by hand or with
  `cargo tauri init` (do not use a template that adds a UI framework).
  Product name `Typosucker`, identifier `dev.typosucker.app`.
- [ ] **Step 3:** `package.json` scripts: `typecheck` = `tsc --noEmit`,
  `test:rust` = `cargo test --manifest-path src-tauri/Cargo.toml`,
  `test:ui` = `vitest run`, `test` =
  `npm run typecheck && npm run test:rust && npm run test:ui`.
- [ ] **Step 4:** Write failing tests: Rust unit test that a `CheckResult`
  round-trips through `serde_json` with the exact field names above; Vitest
  smoke test that `src/types.ts` exports the style keys
  `["casual","elegant","fun","professional"]` in that order. Run
  `npm test`, see both fail; implement; see both pass.
- [ ] **Step 5:** `lib::run()`: register `single-instance` (second launch
  forwards its argv to the first; for now just log it), tray icon with the
  four menu items (`history`/`settings` show their windows, `quit` exits,
  `check` is a no-op until Task 6), macOS `ActivationPolicy::Accessory`
  (no Dock icon).
- [ ] **Step 6:** `cargo tauri build --debug` succeeds on the Mac; launch it
  and confirm the tray icon and menu appear and there is no Dock icon.
  Note the result in the commit message.
- [ ] **Step 7:** Commit: `feat: scaffold Tauri app, tray shell, npm test`.

**Follow-up (owner-approved, after the first build in commit `d5246bd`):**
Steps 1–7 are already done in `d5246bd` and were reviewed; do not redo them.
The open item is the type check:

- [ ] **Step 8:** Add the `typecheck` script and put it first in `test` as in
  Step 3. Run `npm test` and see it fail: `tsc --noEmit` currently exits 2
  because `vite.config.ts` uses `node:path` and `__dirname` without Node type
  declarations.
- [ ] **Step 9:** Fix `vite.config.ts` without adding any dependency (no
  `@types/node`). For example, give the Rollup inputs as paths relative to the
  project root (`"index.html"`, `"history.html"`, `"settings.html"`) and
  drop the `node:path` import. `npm run build:ui` must still emit all three
  pages into `dist/`.
- [ ] **Step 10:** `npm test` exits 0 (type check, Rust and Vitest), and
  `npm run build:ui` lists `dist/index.html`, `dist/history.html` and
  `dist/settings.html`. Update `AGENTS.md` `## Tests` only if its wording no
  longer matches.
- [ ] **Step 11:** Commit: `fix: type-check config and run tsc in npm test`.

### Task 2: AI client (prompt, request, lenient parsing)

**Covers:** FR-041, FR-042, FR-043, FR-044, FR-045, failure-table rows for
the endpoint.

**Files:**
- Create: `src-tauri/src/ai_client/{mod.rs, prompt.rs, parse.rs}`,
  `src-tauri/tests/ai_client.rs`

**Interfaces:**
- Consumes: `CheckResult`, `Mistake`, `AppError` (Task 1).
- Produces:
  - `pub struct AiConfig { base_url: String, api_key: Option<String>, model: String, explanation_languages: Vec<String>, timeout: Duration }`
  - `pub async fn check(cfg: &AiConfig, text: &str, cancel: CancellationToken) -> Result<CheckResult, AppError>` (`tokio_util::sync::CancellationToken`)
  - `pub async fn test_connection(cfg: &AiConfig) -> Result<(), AppError>`
  - `pub fn build_messages(text: &str, langs: &[String]) -> serde_json::Value`
  - `pub fn parse_answer(raw: &str, original: &str, langs: &[String]) -> Result<CheckResult, AppError>`

- [ ] **Step 1: tests for `build_messages`:** system prompt names the JSON
  schema fields exactly (`detected_language`, `mistakes`, `start`, `end`,
  `wrong`, `fix`, `category`, `explanations`, `corrected`, `styles`,
  `casual`, `elegant`, `fun`, `professional`, `suggestions`, `title`,
  `example`); says offsets are character offsets into the user text; asks
  for explanations keyed by each language name given (test with
  `["Vietnamese","English"]` → both names appear); asks for 3 to 6
  suggestions; tells the model to write styles in the detected language; says
  "Reply with one JSON object only". User message is the text unchanged.
- [ ] **Step 2: tests for `parse_answer`** (each its own test):
  1. plain valid JSON → all fields mapped, `located = true`.
  2. JSON wrapped in ```` ```json … ``` ```` fence, and in a bare ```` ``` ````
     fence, and with leading prose "Here you go:" → parsed.
  3. mistake offsets wrong but `wrong` text appears once in the original →
     offsets corrected to the found position, `located = true`.
  4. `wrong` text not in the original → kept, `located = false`, offsets 0.
  5. Original with non-ASCII ("Tôi đi học hôm qua", Japanese) → offsets are
     char offsets; slicing the original by them gives `wrong`.
  6. overlapping or out-of-range mistakes → out-of-range ones relocated or
     `located = false`; never panics.
  7. missing `styles.fun` or `suggestions` → `AppError::BadAnswer`.
  8. explanations missing one requested language → kept (the panel shows
     what exists); not an error.
  9. not JSON → `AppError::BadAnswer`.
  10. more than 6 suggestions → truncated to 6.
- [ ] **Step 3: integration tests with `wiremock`** (`tests/ai_client.rs`):
  1. request goes to `POST {base}/chat/completions`, base with or without
     trailing slash; body has `model`, `temperature: 0.3`, `messages`;
     `Authorization: Bearer k` present when key set, absent when `None`.
  2. 200 with valid answer in `choices[0].message.content` → `Ok`.
  3. first answer invalid, second valid → `Ok`, exactly 2 requests, the
     second request's messages end with a user note asking for valid JSON in
     the schema.
  4. two invalid answers → `BadAnswer`, exactly 2 requests.
  5. 401 and 403 → `Unauthorized`. 404 → `NotFound { model, message }` with
     the server's error text in `message`. 429 → `RateLimited { status, message }`. 500/502 → `Server { status, message }`.
  6. connection refused (unused port) → `Unreachable { url }`.
  7. server delays past a 200 ms test timeout → `Timeout`.
  8. cancel token fired mid-request → `Cancelled`.
  9. `test_connection` sends one request with a tiny prompt and
     `max_tokens` ≤ 5; 200 → `Ok`, 401 → `Unauthorized`.
- [ ] **Step 4:** Implement until all pass. Default timeout 45 s lives in one
  constant `REQUEST_TIMEOUT`.
- [ ] **Step 5:** Commit: `feat: AI client with lenient parsing and retries`.

### Task 3: Settings, keyring, Settings window

**Covers:** FR-040, FR-045 (UI), FR-046, FR-052 (switch), FR-010 (hotkey
field; registration is Task 6), failure row "Keyring unavailable", story 4.

**Files:**
- Create: `src-tauri/src/settings.rs`, `src/settings/{settings.ts,
  settings.css}`, `src/shared/languages.ts`, `tests/ui/settings.test.ts`
- Modify: `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src/ipc.ts`

**Interfaces:**
- Produces:
  - `pub struct Settings { base_url: String, model: String, explanation_languages: Vec<String>, hotkey: String, save_history: bool }`
    (defaults: `""`, `""`, `["English"]`, platform default hotkey, `true`)
  - `pub trait SecretStore: Send + Sync { fn get(&self) -> Result<Option<String>, AppError>; fn set(&self, key: Option<&str>) -> Result<(), AppError>; }`
    with `KeyringStore` (service `dev.typosucker.app`, user `api-key`) and,
    in tests, `MemoryStore`. If the keyring fails, `KeyringStore` falls back
    to an in-memory value and returns `AppError::Keyring` from `set` so the UI
    can warn.
  - `pub struct SettingsStore { path: PathBuf, secrets: Box<dyn SecretStore> }`
    with `load() -> Settings`, `save(&Settings) -> Result<()>`,
    `is_configured() -> bool` (base URL and model non-empty).
  - Commands: `get_settings() -> SettingsView` (settings plus
    `has_key: bool`, never the key itself), `save_settings(settings,
    api_key: Option<String>, clear_key: bool)`, `test_connection(settings,
    api_key: Option<String>) -> Result<(), AppError>` (uses the saved key
    when `api_key` is `None`).
  - `languages.ts` exports `LANGUAGES: string[]` with at least these 20:
    English, Vietnamese, Japanese, Korean, Chinese (Simplified), Chinese
    (Traditional), French, German, Spanish, Portuguese, Italian, Russian,
    Thai, Indonesian, Hindi, Arabic, Dutch, Polish, Turkish, Swedish.
- [ ] **Step 1: Rust tests:** load with no file → defaults; save then load
  round-trips; the JSON file never contains the key (write a key, read the
  file text, assert the key string is absent); `is_configured` false until
  both base URL and model set; corrupt JSON → defaults, no panic;
  `explanation_languages` with 0 or 3 entries rejected by `save` with
  `AppError::Other("choose one or two languages")`; `get_settings` returns
  `has_key` true after a key is set, false after `clear_key`.
- [ ] **Step 2: UI tests (Vitest, jsdom, ipc mocked):** form shows loaded
  values; key field is a password input, empty, with placeholder "saved" when
  `has_key`; choosing a third language disables further choices; Save calls
  `save_settings` with the form values; Test connection shows "Connected" on
  success and the error message on failure; a `Keyring` error shows "The key
  cannot be saved on this system; it is kept until you quit."; base URL
  placeholder is `http://localhost:8317/v1`; a `notConfigured` flag in the URL
  query shows the note "Set the AI endpoint to start checking."
- [ ] **Step 3:** Implement; settings file is `settings.json` in Tauri's app
  config dir.
- [ ] **Step 4:** Commit: `feat: settings with keyring and settings window`.

### Task 4: History store and History window

**Covers:** FR-050, FR-051, FR-052 (behaviour), story 5, failure row
"History database cannot be opened".

**Files:**
- Create: `src-tauri/src/history.rs`, `src/history/{history.ts,
  history.css}`, `tests/ui/history.test.ts`
- Modify: `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src/ipc.ts`

**Interfaces:**
- Produces:
  - `pub struct HistoryEntry { id: i64, created_at: String /* RFC 3339 UTC */, original: String, detected_language: String, explanation_languages: Vec<String>, model: String, result: CheckResult }`
  - `pub struct HistorySummary { id, created_at, detected_language, first_line: String /* ≤ 80 chars */, mistake_count: usize }`
  - `pub struct HistoryStore` with `open(path) -> Result<Self, AppError>`,
    `add(original, langs, model, &CheckResult) -> Result<i64>`,
    `list(query: Option<&str>) -> Result<Vec<HistorySummary>>` (newest
    first, case-insensitive substring on `original`, including non-ASCII),
    `get(id) -> Result<Option<HistoryEntry>>`, `delete(id)`, `clear()`.
  - Commands: `history_list(query)`, `history_get(id)`, `history_delete(id)`,
    `history_clear()`. If the store failed to open, every command returns
    `AppError::History` with the open error.
  - `src/panel/render.ts` does not exist yet; the History detail view must
    call a `renderResult(container, result, { allowReplace: false })`
    exported from `src/panel/render.ts`. In this task, create
    `render.ts` with a minimal `renderResult` that lists mistakes and
    versions as text; Task 7 replaces its body.
- [ ] **Step 1: Rust tests** (temp dir): add 3, list newest first; search
  "GO" finds "She go to school"; search "học" finds Vietnamese text; `get`
  returns the full `CheckResult` equal to what was added; `delete` removes
  one; `clear` removes all; `open` on a path inside a non-existent read-only
  dir → `AppError::History`; `first_line` truncated to 80 chars on a char
  boundary.
- [ ] **Step 2: UI tests:** list renders date, language, first line, mistake
  count; typing in search calls `history_list` with the text (debounced
  200 ms); clicking an entry renders its result with Copy and no Replace;
  Delete removes the row; Clear all asks `confirm()` and only clears on yes;
  a `History` error shows its message instead of the list.
- [ ] **Step 3:** Implement. DB file `history.sqlite3` in the app data dir;
  `result` stored as JSON text.
- [ ] **Step 4:** Commit: `feat: local history store and window`.

### Task 5: Text capture and source app detection

**Covers:** FR-011, FR-012, FR-014, FR-015, FR-031 (the `replace_allowed`
rule), FR-033 (permission check), failure row "Accessibility permission
missing".

**Files:**
- Create: `src-tauri/src/capture/{mod.rs, macos.rs, linux_x11.rs,
  linux_wayland.rs, terminals.rs}`

**Interfaces:**
- Produces:
  - `pub enum Platform { MacOs, LinuxX11, LinuxWayland }` and
    `pub fn detect_platform() -> Platform` (Linux: Wayland when
    `WAYLAND_DISPLAY` is set **and non-empty**, or `XDG_SESSION_TYPE ==
    "wayland"`; else X11. An empty `WAYLAND_DISPLAY` counts as unset —
    owner-approved)
  - `pub trait Clipboard: Send + Sync { fn snapshot(&self) -> ClipSnapshot; fn restore(&self, s: &ClipSnapshot); fn change_count(&self) -> u64; fn read_text(&self) -> Option<String>; fn write_text(&self, t: &str); }`
    (`ClipSnapshot` keeps every item and type on macOS via `NSPasteboard`)
  - `pub trait Keys: Send + Sync { fn copy(&self); fn paste(&self); }`
    (Cmd on macOS, Ctrl on Linux, via `enigo`)
  - `pub trait Desktop: Send + Sync { fn frontmost(&self) -> Option<SourceApp>; fn primary_selection(&self) -> Option<Selection>; fn accessibility_trusted(&self) -> bool; fn focus(&self, app: &SourceApp) -> Result<(), AppError>; }`
  - `pub fn is_terminal(id: &str) -> bool` in `terminals.rs`, matching
    case-insensitively: `com.apple.Terminal`, `com.googlecode.iterm2`,
    `com.mitchellh.ghostty`, `net.kovidgoyal.kitty`,
    `org.alacritty`/`Alacritty`, `com.github.wez.wezterm`/`org.wezfurlong.wezterm`,
    `dev.warp.Warp-Stable`, `gnome-terminal-server`, `org.gnome.Terminal`,
    `org.gnome.Console`/`kgx`, `konsole`, `xterm`, `kitty`, `Alacritty`,
    `wezterm`, `ghostty`, `tilix`, `terminator`, `xfce4-terminal`, `foot`.
    VS Code, Cursor, Zed and JetBrains ids are **not** terminals.
  - `pub fn capture(p: Platform, clip: &dyn Clipboard, keys: &dyn Keys, desk: &dyn Desktop, wait: Duration) -> Result<Captured, AppError>`
    with `CAPTURE_WAIT = 300 ms`, `MAX_CHARS = 4000` and
    `MAX_SELECTION_BYTES = 1_048_576` (1 MB).
  - `Desktop::primary_selection` returns `Option<Selection>` where
    `pub enum Selection { Text(String), TooLarge(String) }`: `Text` is the
    **whole** selection; `TooLarge` holds the first `MAX_SELECTION_BYTES`
    (cut on a UTF-8 char boundary) when the selection is larger.
    `capture` turns `TooLarge` into `from_selection = true`,
    `too_long = true`, with the kept text trimmed; it never reports
    `TooLarge` as no selection, even when the kept part is only whitespace.
- [ ] **Step 1: tests with fake `Clipboard`/`Keys`/`Desktop`:**
  1. macOS, selection present (fake clipboard changes on `copy()`) → text
     returned trimmed, `from_selection = true`, clipboard restored to the
     snapshot (assert restore called with the original snapshot), `copy`
     called once.
  2. macOS, clipboard does not change within `wait` → `text = ""`,
     `from_selection = false`, clipboard untouched afterwards.
  3. macOS, not trusted → `Err(Accessibility)` and no key sent.
  4. Linux X11 and Wayland → reads `primary_selection`, `Keys` never called,
     `Clipboard` never written or restored.
  5. Linux, empty PRIMARY → empty text, `from_selection = false`.
  6. 4001-char text → `too_long = true`, text kept; exactly 4000 → false;
     count chars, not bytes (4000 Vietnamese chars → false).
  7. `replace_allowed`: true only for macOS or X11, `from_selection`, and a
     non-terminal source; false for every terminal id above, for Wayland, for
     empty text, and when `source_app` is `None`.
  8. `is_terminal` table test over every id above plus
     `com.microsoft.VSCode`, `com.todesktop.230313mzl4w4u92` (Cursor),
     `dev.zed.Zed` → false.
  9. `detect_platform` with env combinations (inject a getter, do not set
     process env in parallel tests): `WAYLAND_DISPLAY="wayland-0"` →
     Wayland; `WAYLAND_DISPLAY=""` with `XDG_SESSION_TYPE=x11` → X11;
     `WAYLAND_DISPLAY` unset with `XDG_SESSION_TYPE=wayland` → Wayland;
     neither → X11.
  10. Linux, PRIMARY of 20000 `a` → `Selection::Text` of all 20000,
      `too_long = true`, text length 20000 chars.
  11. Linux, PRIMARY of 16004 spaces then `hello` → text `hello`,
      `from_selection = true`, `too_long = false`.
  12. Linux, `Selection::TooLarge` of only spaces → `from_selection = true`,
      `too_long = true` (not "no selection").
  13. X11 INCR: unit-test the INCR reassembly as a pure function over a
      sequence of chunks (`assemble_incr(chunks, max_bytes) -> Selection`):
      chunks joined in order; zero-length chunk ends the transfer; exceeding
      `max_bytes` → `TooLarge` with a char-boundary cut; invalid UTF-8 →
      lossy conversion, never a panic.
- [ ] **Step 2:** Implement fakes in `#[cfg(test)]`; implement real
  `macos.rs` (`NSPasteboard` snapshot/restore of all items and types,
  `changeCount`, `NSWorkspace.frontmostApplication` bundle id and name,
  `AXIsProcessTrusted` via `ApplicationServices` extern, `activate` for
  focus), `linux_x11.rs` (`x11rb`: PRIMARY via a hidden window and
  `ConvertSelection`, reading the property in full with `GetProperty`
  in a loop (no fixed 16 KB length), INCR transfers handled via
  `PropertyNotify` and `assemble_incr`, 2 s overall timeout checked on
  every step the selection owner can delay (owner-approved: a single
  blocking X-server reply is not bounded, see
  `need-review/2026-11-24-x11-blocking-replies.md`);
  `_NET_ACTIVE_WINDOW` + `WM_CLASS`, focus via `_NET_ACTIVE_WINDOW` client
  message), `linux_wayland.rs` (`wl-clipboard-rs` primary read, reading the
  pipe to the end up to `MAX_SELECTION_BYTES + 1` to detect `TooLarge`;
  `frontmost` returns `None`). No fixed read cap other than
  `MAX_SELECTION_BYTES`.
  Real platform files are compiled only on their OS (`#[cfg]`).
- [ ] **Step 3:** Keep the `#[ignore]` native tests runnable by hand. The
  TextEdit selection check is an **owner check** (see "Owner checks"); the
  developer and reviewer do not run it and do not block on it.
- [ ] **Step 4:** Commit: `feat: text capture and source app detection`.

### Task 6: Hotkey, `--check`, and opening the panel

**Covers:** FR-003, FR-010, FR-013 (code side), FR-020 (window behaviour),
FR-033 (prompt), SC-001, story 2 scenario 1, story 4 scenario 1, failure row
"Hotkey already taken".

**Files:**
- Create: `src-tauri/src/hotkey.rs`
- Modify: `src-tauri/src/lib.rs`, `src-tauri/src/commands.rs`, `src/ipc.ts`

**Interfaces:**
- Consumes: `capture` (Task 5), `SettingsStore` (Task 3).
- Produces:
  - `pub fn trigger_check(app: &AppHandle)`: one entry point used by the
    hotkey, the tray `check` item and `--check` from a second instance.
    Order: capture → store `Captured` in app state → if not configured, show
    `settings` window with `?notConfigured=1` and stop → show and focus
    `panel` centred on the monitor under the mouse → emit event
    `panel:open` with the `Captured` payload. On `Accessibility` error: open
    the panel with an empty box and emit `panel:notice` with kind
    `Accessibility`.
  - `pub fn register_hotkey(app, accel: &str) -> Result<(), AppError>`:
    unregisters the old one only after the new one registers; on failure
    returns `AppError::Hotkey` and keeps the old one. Skipped (returns `Ok`)
    on Wayland.
  - `pub fn wants_check(argv: &[String]) -> bool` (true when `--check` is
    present).
  - Commands: `current_capture() -> Option<Captured>`,
    `open_accessibility_settings()` (macOS: open
    `x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility`),
    `hide_panel()`.
  - `save_settings` (Task 3) now calls `register_hotkey` when the hotkey
    changed and returns its error.
  - Panel window: hides on `Esc` (handled in UI, Task 7) and on blur unless
    the state flag `request_running` is set (set/cleared by Task 7's `check`
    command).
- [ ] **Step 1: tests:** `wants_check` true for `["typosucker","--check"]`,
  false without; `register_hotkey` with a fake shortcut registrar: new ok →
  old unregistered; new fails → old kept, `Hotkey` error; Wayland → no
  registrar calls; `trigger_check` with fakes: not configured → settings
  shown, panel not shown; configured → panel shown and `panel:open` emitted
  with the captured text; accessibility error → panel shown with empty text
  plus notice. Put the window/event side behind a small `Ui` trait so these
  run without a real window.
- [ ] **Step 2:** Implement; wire tray `check`; wire single-instance argv to
  `trigger_check` when `wants_check`; on first launch with `--check`, run
  `trigger_check` after setup.
- [ ] **Step 3:** Run `Typosucker --check` from a terminal while the app
  runs and confirm (logs or a debug event) that `trigger_check` ran. The
  hotkey press and panel timing are **owner checks** (see "Owner checks");
  do not block on them.
- [ ] **Step 4:** Commit: `feat: global hotkey, --check and panel opening`.

### Task 7: Panel UI and the check command

**Covers:** FR-020 (Esc, blur), FR-021, FR-022, FR-023, FR-024, FR-025,
FR-026, FR-050 (save on success), stories 1 and 2, failure-table UI rows,
SC-004.

**Files:**
- Create/replace: `src/panel/{panel.ts, render.ts, highlight.ts,
  panel.css}`, `src/shared/errors.ts`, `tests/ui/panel.test.ts`,
  `tests/ui/highlight.test.ts`
- Modify: `src-tauri/src/commands.rs`, `src/ipc.ts`

**Interfaces:**
- Consumes: `ai_client::check` (Task 2), `SettingsStore` (Task 3),
  `HistoryStore` (Task 4), `current_capture`/`hide_panel` and events (Task 6).
- Produces:
  - Commands: `check_text(text: String) -> Result<CheckResult, AppError>`
    (sets `request_running`, builds `AiConfig` from settings + key, calls
    `ai_client::check`, saves to history when `save_history` is on and the
    store is open; a history error never fails the check),
    `cancel_check()`.
  - `highlight.ts`: `segments(text: string, mistakes: Mistake[]) -> Array<{ text: string, mistakeIndex: number | null }>`
    using character offsets (iterate with `Array.from(text)`, not UTF-16
    indices); skips `located = false` and overlapping mistakes (first wins).
  - `render.ts`: `renderResult(container, result, opts: { allowReplace: boolean, onCopy(text), onReplace(text) })`.
  - `errors.ts`: `errorMessage(err: AppError, ctx: { baseUrl, model }) -> { text: string, retry: boolean, openSettings: boolean }`
    with exactly these texts: Unreachable → "Cannot reach {baseUrl}";
    Unauthorized → "API key rejected" (openSettings); NotFound → "{message}
    (model: {model})"; RateLimited/Server → "Error {status}: {message}"
    (retry); BadAnswer → "The model returned an unreadable answer" (retry);
    Timeout → "No answer after 45 seconds" (retry); TooLong → "Text is too
    long (max 4000 characters)"; Accessibility → "Typosucker needs the
    Accessibility permission to read your selection." (with an "Open System
    Settings" button); NotConfigured → "Set the AI endpoint to start
    checking." (openSettings).
- [ ] **Step 1: `highlight.ts` tests:** ASCII text with two mistakes → 5
  segments in order; Vietnamese and Japanese text and an emoji before the
  mistake → correct segment text; `located = false` ignored; overlapping →
  first kept; empty mistakes → one segment.
- [ ] **Step 2: panel tests (jsdom, ipc mocked):**
  1. `panel:open` with text → input filled, `check_text` called once, loading
     shown with Cancel.
  2. `panel:open` with empty text → input empty and focused, no call.
  3. Cmd+Enter and Ctrl+Enter and the Check button → `check_text` with the
     current (edited) input.
  4. result → order of sections: detected language, highlighted text,
     mistakes list (wrong → fix, category, one explanation block per
     language in settings order, labelled with the language name),
     corrected, four styles labelled Casual/Elegant/Fun/Professional,
     suggestions (title, example, explanations).
  5. no mistakes → text "No mistakes found" and styles and suggestions
     still shown.
  6. hover a list item → matching highlight gets class `active`, and the
     other way round; click scrolls into view.
  7. Cancel → `cancel_check` called and loading removed; text kept.
  8. each `AppError` kind → the exact text above and the right buttons;
     Retry calls `check_text` again with the same text.
  9. `too_long` capture → message shown, no call made.
  10. Esc → `hide_panel`.
  11. Replace buttons present only when `Captured.replace_allowed` (this
      task renders them and calls `opts.onReplace`; Task 8 implements it).
- [ ] **Step 3: Rust tests** for `check_text` with `wiremock` and a temp
  history: success → result returned and one history row; `save_history =
  false` → no row; history store failed to open → result still returned;
  not configured → `NotConfigured`, no request.
- [ ] **Step 4:** Implement; style the panel (readable, 14–15 px, dark and
  light via `prefers-color-scheme`, mistakes underlined in red, fixes in
  green).
- [ ] **Step 5:** Manual check on the Mac against the owner's CLIProxyAPI is
  **not** possible for the developer (no key). Instead run the app against a
  local fake server script under `scripts/fake-ai.mjs` (Node, no deps) that
  returns a fixed valid answer; document it in the README in Task 9.
- [ ] **Step 6:** Commit: `feat: panel UI and check command`.

### Task 8: Copy and Replace

**Covers:** FR-030, FR-031, FR-032, story 3, SC-002, SC-003, failure row
"Replace fails".

**Files:**
- Create: `src-tauri/src/replace.rs`, `tests/ui/copy_replace.test.ts`
- Modify: `src-tauri/src/commands.rs`, `src/panel/panel.ts`, `src/ipc.ts`

**Interfaces:**
- Consumes: `Clipboard`, `Keys`, `Desktop` traits (Task 5), stored
  `Captured` (Task 6), `hide_panel` (Task 6).
- Produces:
  - `pub fn replace(text: &str, cap: &Captured, clip, keys, desk, ui, wait: Duration) -> Result<(), AppError>`
    with `PASTE_WAIT = 300 ms`: refuses with `AppError::Other("replace not
    allowed")` unless `cap.replace_allowed`; snapshot → write text → hide
    panel → focus source → paste → sleep `wait` → restore snapshot. If focus
    fails: no paste, text left on the clipboard (no restore), return
    `PasteFailed`.
  - Linux clipboard (`PluginClipboard`, text only; owner-approved option A in
    `need-review/2026-11-24-linux-replace-clipboard.md`): `snapshot` records
    whether the clipboard held text; `restore` writes the saved text back, or,
    when no text was saved, **clears** the clipboard (the plugin's `clear`)
    so the version never stays on it. macOS `MacClipboard` is unchanged.
  - Commands: `copy_text(text)` (clipboard write via the clipboard plugin),
    `replace_text(text)`.
- [ ] **Step 1: Rust tests with fakes:** call order exactly snapshot, write,
  hide, focus, paste, (wait), restore; restore receives the original snapshot
  (SC-002); not allowed → no clipboard or key calls; focus fails → no paste,
  no restore, `PasteFailed`; Wayland/terminal `Captured` → refused.
  Linux restore logic, tested through a fake text-only backend: saved text →
  written back; nothing saved (empty or non-text clipboard) → clear called
  and no text written; focus fails → neither restore nor clear.
- [ ] **Step 2: UI tests:** Copy writes via `copy_text` and shows "Copied"
  for 2 s (fake timers) then the label returns; Replace calls `replace_text`
  with that version's text; `PasteFailed` shows "Could not paste; the text is
  on your clipboard" in a small notice (the panel is reopened by the backend
  in that case: emit `panel:notice`, show panel).
- [ ] **Step 3:** Implement and wire the panel buttons and the History
  window's Copy.
- [ ] **Step 4:** The TextEdit Replace check and the Terminal no-Replace
  check are **owner checks** (see "Owner checks"); the fake-backed tests in
  Step 1 are the developer's evidence. Do not block on them.
- [ ] **Step 5:** Commit: `feat: copy and replace with clipboard restore`.

### Task 9: README, packaging, final checks

**Covers:** FR-001 (bundles), FR-013 (docs), FR-062, SC-006.

**Files:**
- Create: `README.md`, `scripts/fake-ai.mjs` (if not yet created)
- Modify: `src-tauri/tauri.conf.json` (bundle targets `app`, `dmg` on macOS;
  `appimage`, `deb` on Linux; icons), `package.json` (`build` script)

- [ ] **Step 1:** README sections: What it does; Build on macOS
  (`npm install`, `npm run build`, where the `.app` lands); Build on Linux
  (apt packages for Tauri 2: `libwebkit2gtk-4.1-dev`, `build-essential`,
  `libxdo-dev`, `libssl-dev`, `libayatana-appindicator3-dev`,
  `librsvg2-dev`; plus `libxcb` dev packages if `x11rb` needs them);
  First run (macOS Accessibility permission, where to grant it, why);
  Connect CLIProxyAPI (base URL `http://localhost:8317/v1`, API key = one of
  `api-keys` in its `config.yaml`, model = a name or alias it exposes; same
  fields work for OpenAI, OpenRouter, Ollama `http://localhost:11434/v1`);
  Hotkeys (defaults, change in Settings); Linux Wayland (bind a custom
  shortcut to `typosucker --check` in GNOME Settings → Keyboard → Custom
  Shortcuts and in KDE System Settings → Shortcuts → Custom); Where data
  lives (settings file, history DB, key in keyring); Testing (`npm test`,
  `node scripts/fake-ai.mjs` for manual runs); Privacy (text goes only to
  the configured endpoint).
- [ ] **Step 2:** `npm test` passes with networking off (run once with
  `HTTP_PROXY`/`HTTPS_PROXY` pointed at a dead port, or on a machine with no
  network) — record that in the commit message.
- [ ] **Step 3:** `npm run build` produces the macOS `.app` (unsigned).
  Linux bundles are built by the owner on Linux; verify `tauri.conf.json`
  lists the targets.
- [ ] **Step 4:** Walk through what an agent can run of spec stories 1–5
  with the fake server (Settings, typed text in the panel, History) and note
  any gap in the commit message. Write `docs/owner-checks.md` listing the
  "Owner checks" below as a checklist with exact steps, so the owner can do
  them after the final review.
- [ ] **Step 5:** Commit: `docs: README and packaging`.

### Task 10: Replace rechecks Accessibility (final-review fix)

**Covers:** FR-033 (Replace part), FR-032, SC-003, failure row "Accessibility
permission missing". Added after the final review found that Replace never
rechecks the macOS Accessibility permission; the owner approved this fix.

**Files:**
- Modify: `src-tauri/src/replace.rs`, `src-tauri/src/capture/mod.rs` (the
  `Keys` trait and `EnigoKeys`), `src-tauri/src/commands.rs`, plus the fakes
  and tests that implement `Keys`.
- Test: the Rust tests in `replace.rs`, and the UI tests in
  `tests/ui/copy_replace.test.ts`.

**Interfaces:**
- Changes: `Keys::copy(&self) -> Result<(), AppError>` and
  `Keys::paste(&self) -> Result<(), AppError>` (they returned nothing before).
  `EnigoKeys` returns `AppError::Other("could not send keys: <error>")` when
  creating enigo or sending a key fails. Capture's `copy` caller treats an
  error as "no selection" and keeps restoring the clipboard as it does now.
- `replace(...)`: on macOS, as the very first step after the
  `replace_allowed` / source check, call `desk.accessibility_trusted()`. When
  it is false, return `AppError::Accessibility` with **no** clipboard
  snapshot, clipboard write, panel hide, focus or paste. If the paste fails,
  restore the clipboard snapshot and return `AppError::KeysFailed`
  (owner-approved option C; `PasteFailed` stays for a failed focus, where
  the version is left on the clipboard).
- `replace_text`: on `Accessibility`, show the panel and emit `panel:notice`
  with that error, so the existing notice with the "Open System Settings"
  button appears (`errors.ts`, Task 7). Also return the error.
- `KeysFailed`: kind `"KeysFailed"`, `Display` and `errors.ts` text exactly
  "Could not paste; your clipboard was left as it was". `src/types.ts` adds
  it to the kind union. `reopens_panel` in `commands.rs` accepts it like
  `PasteFailed`, so the panel reopens with that notice.

- [ ] **Step 1: failing Rust tests (fakes):**
  1. macOS, not trusted → `Err(Accessibility)`. The fake log has no
     snapshot, write, hide, focus or paste entry.
  2. macOS, trusted → the call order is exactly as before (snapshot, write,
     hide, focus, paste, wait, restore).
  3. Paste returns `Err` → the clipboard is restored with the original
     snapshot and the result is `KeysFailed`, never `Ok`.
  4. Linux X11 → `accessibility_trusted` is not consulted. Replace behaves as
     before.
  5. Capture: `copy()` returns `Err` → empty text, `from_selection = false`,
     and the clipboard is restored.
- [ ] **Step 2: failing UI test:** `replace_text` rejects with
  `{kind: "Accessibility"}` → the panel shows the Accessibility text and the
  "Open System Settings" button. Pressing the button calls
  `open_accessibility_settings`. A rejected `replace_text` with `{kind: "KeysFailed"}` shows "Could not
  paste; your clipboard was left as it was", not the "text is on your
  clipboard" notice. `errors.test.ts` covers the `KeysFailed` text.
- [ ] **Step 3:** Implement. Run `npm test`; it must exit 0.
- [ ] **Step 4:** Native check on the Mac, only if it can run: with
  Accessibility granted, a TextEdit Replace still works (its own test
  document, and the clipboard comes back byte for byte). A revoked-permission
  run is an owner check. Never revoke the permission yourself.
- [ ] **Step 5:** Commit: `fix: Replace rechecks Accessibility and reports
  failed key sends`.

---

## Owner checks

Agent runs have no macOS Accessibility permission and cannot press keys in
other apps. These checks are done by the owner by hand after the final
review (owner-approved, `docs/superpowers/need-review/2026-11-23-linux-capture-limits.md`).
Owner instruction: when a check needs macOS Accessibility permission, the
task blocks with a reason starting `needs accessibility: ` that names the
full path of the app or binary needing it and the check. The PM pings the
owner, who grants it; the task is unblocked and the check is run for real.
Checks that cannot be run by an agent even with the permission (visual
ones, Linux) stay owner checks, noted as "not run, owner check".

1. Tray icon and menu (Check text, History, Settings, Quit) appear; no Dock
   icon.
2. TextEdit: select text, press ⌥⌘G → panel shows the text; the clipboard
   afterwards holds what it held before.
3. ⌥⌘G with nothing selected → panel with an empty, focused box, within
   about half a second, on the screen with the mouse.
4. Replace in TextEdit → selection replaced; clipboard restored.
5. Terminal / iTerm2 / Ghostty → no Replace button, Copy works.
6. On Linux: long selection (over 4000 characters) shows "Text is too long";
   Wayland shortcut bound to `typosucker --check` opens the panel.

## Self-review

- Spec coverage: FR-001 (1, 9), FR-002 (1), FR-003 (1, 6), FR-010 (3, 6),
  FR-011/012/014/015 (5), FR-013 (6, 9), FR-020 (6, 7), FR-021–026 (7),
  FR-030–032 (8), FR-033 (5, 6, 7), FR-040/045/046 (3, 2), FR-041–044 (2),
  FR-050–052 (4, 7, 3), FR-060/061 (1), FR-062 (9). Failure table: every row
  maps to 2, 3, 4, 5, 6, 7 or 8. SC-001 (6), SC-002 (5, 8), SC-003 (8),
  SC-004 (7), SC-005 (1, 9), SC-006 (9).
- Names used across tasks: `Captured`, `CheckResult`, `AppError`,
  `trigger_check`, `check_text`, `renderResult`, `Clipboard`/`Keys`/
  `Desktop`, `SettingsStore`, `HistoryStore` — defined once, used the same.

## Appendix A: sections to copy into AGENTS.md (Task 1)

Copy the `## Branches`, `## Conventions` and `## Records` sections verbatim
from Backroom's `AGENTS.md`, reproduced here:

```markdown
## Branches

- Each feature request gets one branch, `feature/<slug>`, created from
  GitHub's `dev`. Its spec, plan, records and every task's commits go on it.
- The reviewer reviews each task on that branch and merges nothing. When the
  last task is done, a final review checks the whole feature; on approval
  the reviewer pushes the feature branch and opens a pull request to `dev`.
- The owner merges pull requests on GitHub. To promote, the PM opens a pull
  request from `dev` to `main`; the owner merges it.
- Agents never push `dev` or `main` and never merge into them. Agents
  never commit to `main` or `dev`; the local `dev` and `main` only fast-forward
  to GitHub's. The developer and PM never push. The reviewer's only push is the
  feature branch, in a final review. See
  `docs/superpowers/specs/2026-11-16-feature-branch-flow-design.md`.

## Conventions

- Shell scripts are bash, use `set -u` and `pipefail`, and must run on the
  bash 3.2 that ships with macOS.
- No new dependencies without the owner's approval.
- Secrets (bot tokens, API keys, user IDs) never go in the repo.
- Stay inside the repo. Do not read or write `~/.ssh` or `~/.hermes`. Running `install.sh` is the only time an agent writes under `~/.hermes`, and only the PM does it, after a promotion.
- An agent asked to install Backroom follows `INSTALL.md`. That is the only case where an agent other than the PM may run `install.sh` and write under `~/.hermes` and `~/.config/opencode`.

## Records

Specs go in `docs/superpowers/specs/`, plans in `docs/superpowers/plans/`.

Decisions are one file each, named `YYYY-MM-DD-<slug>.md`:

- `docs/superpowers/decisions/` for choices made without asking (naming,
  structure, small trade-offs).
- `docs/superpowers/need-review/` for anything the owner should look at.

Every decision file has these entries, in this order:

- **Decision** — exactly what was decided.
- **Context** — the situation or problem.
- **Options considered** — the main alternatives.
- **Reasoning** — why this option.
- **Impact** — benefits, risks, cost.
- **Next steps** — what happens next and who does it.

Files in `need-review/` add three more:

- **Why this needs review** — uncertainty, cost, hard to reverse, security or
  data risk, or "approved verbally, logged for re-review".
- **Trade-off** — the core tension.
- **Alternatives — pros & cons** — each alternative's pros and cons.
```
