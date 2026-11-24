# Grammar coach (hotkey check, explain, restyle): design

**Date:** 2026-11-23
**Status:** Draft, awaiting review

## Summary

Typosucker is a desktop app for macOS and Linux that helps the owner write
better and learn languages. The owner selects text in any app (browser, Notes,
terminal, Claude Code CLI) and presses a global hotkey. A panel opens. It shows
each grammar mistake, explains why it is wrong in the explanation language(s)
the owner chose, offers rewritten versions in several styles, and adds
learning suggestions. The owner can copy a version, or replace the original
selection where that is safe. The checking is done by an AI model behind any
OpenAI-compatible endpoint (for example a local CLIProxyAPI). Every check is
saved to a local history.

## Architecture

### Components

```mermaid
flowchart TB
    subgraph UI["TypeScript UI (webview)"]
        direction LR
        PANEL["Panel"]
        HWIN["History"]
        SWIN["Settings"]
        TRAY["Tray menu"]
    end

    CMD["commands (Tauri IPC)"]

    subgraph CORE["Rust core (Tauri 2)"]
        direction LR
        HK["hotkey<br/>shortcut,<br/>single instance"]
        CAP["capture<br/>selection, source app,<br/>terminal detection"]
        PASTE["replace<br/>focus, paste,<br/>restore clipboard"]
        SET["settings<br/>JSON + keyring"]
        HIST["history<br/>SQLite"]
        AI["ai_client<br/>prompt, HTTP,<br/>lenient JSON"]
    end

    subgraph OS["Operating system"]
        direction LR
        KEYS["Hotkey, or<br/>typosucker --check"]
        CLIP[("Clipboard /<br/>PRIMARY selection")]
        SRC["Source app<br/>browser, Notes, terminal,<br/>Claude Code CLI"]
        KR[("Keychain /<br/>Secret Service")]
    end

    subgraph NET[" "]
        direction TB
        PROXY["OpenAI-compatible endpoint<br/>e.g. CLIProxyAPI localhost:8317/v1"]
        LLM["Model<br/>Claude, GPT, Gemini..."]
    end

    UI -- "invoke" --> CMD
    CMD -- "calls every module" --> CORE
    KEYS -- "trigger" --> HK
    CAP -- "read selection" --> CLIP
    PASTE -- "put, restore" --> CLIP
    PASTE -. "focus + Cmd/Ctrl+V" .-> SRC
    SET <-- "API key" --> KR
    HIST ~~~ NET
    AI -- "POST /chat/completions" --> PROXY
    PROXY --> LLM
```

Each Rust module has one job and is tested on its own:

| Module | Does | Depends on |
|---|---|---|
| `hotkey` | Registers the global shortcut; handles `--check` from a second instance | Tauri shortcut and single-instance plugins |
| `capture` | Returns `{text, source_app, is_terminal, from_selection}`; platform code behind one trait (macOS, Linux X11, Linux Wayland) | clipboard, key sending |
| `ai_client` | Builds the prompt, calls the endpoint, parses and repairs the answer into a `CheckResult` | `reqwest`, `serde` |
| `replace` | Pastes a version into the source app and restores the clipboard | clipboard, key sending |
| `settings` | Loads and saves settings; reads and writes the key in the keyring | `keyring` |
| `history` | Saves, lists, searches and deletes checks | `rusqlite` |
| `commands` | The Tauri commands the UI calls; ties the modules together | all of the above |

The UI never talks to the network, the keyring or the disk directly; it only
calls `commands`.

### Check flow

```mermaid
%%{init: {"sequence": {"mirrorActors": false}}}%%
sequenceDiagram
    autonumber
    actor U as Owner
    participant S as Source app
    participant C as Rust core
    participant P as Panel (UI)
    participant E as AI endpoint
    participant H as History

    U->>S: select text (optional)
    U->>C: press hotkey
    Note over C: remember source app,<br/>is it a terminal?
    alt macOS
        Note over C: save clipboard
        C->>S: Cmd+C
        Note over C: read clipboard,<br/>restore saved clipboard
    else Linux
        Note over C: read PRIMARY selection<br/>(no keys sent)
    end
    C->>P: open panel with text, or empty box
    opt no text captured
        U->>P: type or paste text, press Check
    end
    P->>C: check(text)
    C->>E: POST /chat/completions
    E-->>C: JSON answer
    Note over C: parse, fix offsets<br/>(one retry if invalid)
    C-)H: save check
    C-->>P: CheckResult or error
    P-->>U: mistakes, explanations,<br/>styles, suggestions
    alt Copy
        U->>P: Copy
        P->>C: copy(version)
        Note over C: put version on clipboard
        P-->>U: "Copied"
    else Replace (selection, not terminal, not Wayland)
        U->>P: Replace
        P->>C: replace(version)
        Note over C: close panel, save clipboard,<br/>put version
        C->>S: focus, Cmd/Ctrl+V
        Note over C: restore clipboard
    end
```

## User stories

### 1. Check selected text and learn from it (P1)

The owner selects text anywhere, presses the hotkey and sees the mistakes with
explanations, the rewritten versions and the suggestions. Nothing in the
original app changes.

**Independent test:** with a fake AI server returning a fixed result, select
text in a text editor, press the hotkey, and check that the panel shows the
selected text, the mistakes, the explanations, the versions and the
suggestions, and that the editor's text is unchanged.

**Acceptance scenarios**

1. **Given** the app runs and settings are filled in, **when** the owner
   selects "She go to school yesterday" and presses the hotkey, **then** the
   panel opens showing that text, a loading state, then each mistake
   highlighted in the text with its explanation.
2. **Given** a result is shown, **then** the panel also shows a minimal
   corrected version, the four style versions (Casual, Elegant, Fun,
   Professional) and a Suggestions section.
3. **Given** the text is Japanese and the explanation languages are
   Vietnamese and English, **then** the panel shows the detected language
   (Japanese) and every explanation in Vietnamese and in English.
4. **Given** the text has no mistakes, **then** the panel says so, and still
   shows the style versions and suggestions.

### 2. Open the panel with nothing selected (P1)

The owner presses the hotkey with nothing selected, types or pastes text in
the panel and checks it.

**Independent test:** with no selection, press the hotkey; the panel opens
with an empty, focused input box; type text and press Check (or Cmd/Ctrl+
Enter); the result appears.

**Acceptance scenarios**

1. **Given** nothing is selected, **when** the owner presses the hotkey,
   **then** the panel opens with an empty, focused input box and no request is
   sent.
2. **Given** text was selected and checked, **when** the owner edits the text
   in the panel and presses Check, **then** the edited text is checked.

### 3. Copy or replace a version (P1)

**Independent test:** after a check, press Copy on a version and paste
elsewhere; in a text editor, press Replace and check that the selection was
replaced and the clipboard holds what it held before.

**Acceptance scenarios**

1. **Given** a result, **when** the owner presses Copy on any version,
   **then** that version is on the clipboard and the panel shows "Copied".
2. **Given** the text came from a selection in a non-terminal app on macOS or
   Linux X11, **when** the owner presses Replace on a version, **then** the
   panel closes, the original app is focused again, the version replaces the
   selection, and the clipboard is restored to what it held before (on Linux:
   its plain text, or empty if it held no text; see FR-032).
3. **Given** the text came from a terminal, from Linux Wayland, or was typed
   in the panel, **then** Replace is not shown, only Copy.

### 4. Set up the AI endpoint (P1)

**Independent test:** open Settings, enter a base URL, key and model, press
Test connection, and see success against the fake server and a clear error
against a wrong URL.

**Acceptance scenarios**

1. **Given** first launch with no settings, **when** the owner presses the
   hotkey, **then** Settings opens with a note that the endpoint must be set.
2. **Given** base URL `http://localhost:8317/v1`, a key and a model, **when**
   the owner presses Test connection, **then** the app sends one short request
   and shows "Connected" or the error.
3. **Given** a key was saved, **then** it is stored in the system keyring
   (macOS Keychain, Linux Secret Service) and not in any file.

### 5. History (P2)

**Independent test:** do two checks, open History, see both newest first,
search for a word from one, open it, delete it, then Clear all.

**Acceptance scenarios**

1. **Given** checks were done, **when** the owner opens History from the tray
   menu, **then** the list shows each check (date, detected language, first
   line of text, number of mistakes), newest first.
2. **Given** the list, **when** the owner types in the search box, **then**
   only checks whose original text contains that text are shown.
3. **Given** an entry, **when** the owner opens it, **then** the full result is
   shown in the same layout as the panel, with Copy (no Replace).
4. **Given** an entry, **when** the owner deletes it or presses Clear all and
   confirms, **then** it is removed from disk.

## Requirements

**App shell**

- **FR-001** The app is one Tauri 2 codebase (Rust core, TypeScript UI) that
  builds a macOS `.app` (Apple Silicon) and a Linux AppImage and `.deb`.
- **FR-002** The app runs in the background with a tray / menu-bar icon whose
  menu has: Check text, History, Settings, Quit. It has no Dock icon on macOS.
- **FR-003** Only one instance runs. Starting `typosucker --check` while the
  app runs triggers a check in the running instance, exactly as the hotkey
  does; if the app is not running, it starts and then checks.

**Hotkey and text capture**

- **FR-010** A global hotkey triggers a check. Default: ⌥⌘G on macOS,
  Ctrl+Alt+G on Linux. It can be changed in Settings; a hotkey that cannot be
  registered shows an error in Settings and the old one stays.
- **FR-011** On macOS, the app captures the selection by saving the full
  clipboard, sending Cmd+C to the focused app, reading the clipboard, then
  restoring the saved clipboard. If the clipboard did not change within
  300 ms, there is no selection.
- **FR-012** On Linux (X11 and Wayland), the app reads the PRIMARY selection
  and does not send any key to the focused app and does not touch the
  clipboard.
- **FR-013** On Linux Wayland, global hotkeys are not registered. The README
  explains how to bind a desktop shortcut (GNOME, KDE) to
  `typosucker --check`.
- **FR-014** The app remembers which app was focused when the check started
  (macOS bundle id; Linux X11 window and WM_CLASS) and whether it is a
  terminal. The terminal list includes at least: Terminal, iTerm2, Ghostty,
  kitty, Alacritty, WezTerm, Warp, GNOME Terminal, Konsole, xterm, and editor
  terminals are not detected (treated as their editor).
- **FR-015** Captured text is trimmed. Text over 4000 characters is not sent;
  the panel shows it with the message "Text is too long (max 4000
  characters)". On Linux the whole PRIMARY selection is read (including X11
  incremental transfers) before trimming and counting, up to a 1 MB safety
  cap. A selection over the cap is reported as too long, never as "no
  selection", and never silently cut to a shorter text that looks complete.

**Panel**

- **FR-020** The panel is a floating, always-on-top window centred on the
  screen with the mouse, and it takes focus. Esc closes it. It closes when it
  loses focus, unless a request is running.
- **FR-021** The panel has an editable input box with the text, a Check button
  (Cmd/Ctrl+Enter), and the result area. With captured text, the check starts
  at once; with no text, the box is empty and focused.
- **FR-022** While waiting, the panel shows a loading state and a Cancel
  button that aborts the request.
- **FR-023** The result shows, in this order: detected language; the original
  text with each mistake highlighted; a list of mistakes, each with the wrong
  part, the fix, a short category (for example "verb tense", "article") and
  the explanation in each chosen explanation language; the minimal corrected
  version; the style versions; the suggestions.
- **FR-024** Hovering or clicking a mistake in the list highlights it in the
  text, and the other way round.
- **FR-025** Style versions are Casual, Elegant, Fun and Professional, each in
  the detected language, each with Copy and (where allowed, FR-031) Replace.
- **FR-026** Suggestions are 3 to 6 learning tips about this text: better
  word choices, useful phrases or idioms, or natural alternatives, each with
  an explanation in each chosen explanation language.

**Copy and replace**

- **FR-030** Copy puts the version on the clipboard and shows "Copied" for
  2 seconds.
- **FR-031** Replace is shown only when the text came from a selection, the
  source app is not a terminal, and the platform is macOS or Linux X11.
- **FR-032** Replace saves the clipboard, puts the version on it, closes the
  panel, focuses the source app, sends Cmd+V (macOS) or Ctrl+V (Linux X11),
  waits 300 ms, and restores the saved clipboard. On macOS every item and
  type is restored. On Linux only plain text is restored: if the clipboard
  held no text (empty, an image, other formats), it is cleared after the
  paste so the version does not stay on it; non-text formats are lost.
- **FR-033** On macOS, if the app lacks the Accessibility permission when it
  needs it (capture or Replace), it shows a message with a button that opens
  the right System Settings pane.

**AI requests**

- **FR-040** Settings hold: base URL, API key (optional), model name,
  explanation languages (one or two, chosen from a list of at least 20
  languages; default English), and hotkey.
- **FR-041** Requests go to `POST <base URL>/chat/completions` with header
  `Authorization: Bearer <key>` when a key is set, `temperature` 0.3, and a
  system prompt that asks for one JSON object in a fixed schema.
- **FR-042** The JSON schema has: `detected_language`, `mistakes[]` (each:
  `start`, `end` as character offsets in the original, `wrong`, `fix`,
  `category`, `explanations` as a map from explanation language to text),
  `corrected`, `styles` (`casual`, `elegant`, `fun`, `professional`),
  `suggestions[]` (each: `title`, `example`, `explanations` map).
- **FR-043** The response is parsed leniently: JSON inside a Markdown code
  fence is accepted. A mistake whose offsets do not match its `wrong` text is
  located by searching for `wrong` in the original; if not found, it is listed
  but not highlighted. If the response is not valid JSON in the schema, the app
  retries once with a note asking for valid JSON, then shows an error.
- **FR-044** A request times out after 45 seconds.
- **FR-045** Test connection sends one minimal request and reports success or
  the error message.
- **FR-046** The API key is stored with the system keyring; settings other
  than the key are stored in a JSON file in the app's config directory.

**History**

- **FR-050** Each successful check is saved in a SQLite database in the app's
  data directory: time, original text, detected language, explanation
  languages, model, and the full parsed result.
- **FR-051** The History window lists, searches (substring of original text,
  case-insensitive), opens, deletes one, and clears all (with confirmation).
- **FR-052** Settings has a "Save history" switch (on by default); when off,
  no new checks are saved.

**Project**

- **FR-060** `npm test` from the repo root runs all Rust tests (`cargo test`)
  and all UI tests (Vitest), and exits non-zero if any fails. Tests use a fake
  OpenAI-compatible HTTP server; no test reaches the network.
- **FR-061** The repo has `AGENTS.md` with `## Tests` naming `npm test`, and
  the Branches, Conventions and Records sections from Backroom's `AGENTS.md`.
- **FR-062** The README covers: building on macOS and Linux, Linux packages
  needed, the macOS Accessibility permission, CLIProxyAPI setup (base URL
  `http://localhost:8317/v1`, key from its `api-keys`), and the Wayland
  shortcut setup.

## Failure handling

| Failure | Result |
|---|---|
| Endpoint not set | Settings opens with a note; no request is sent. |
| Connection refused / DNS / timeout | Panel shows "Cannot reach <base URL>" with a Retry button; text is kept. |
| HTTP 401 / 403 | Panel shows "API key rejected" with a button to open Settings. |
| HTTP 404 or unknown model | Panel shows the server's error message and the model name. |
| HTTP 429 / 5xx | Panel shows the status and server message with Retry. |
| Invalid JSON twice | Panel shows "The model returned an unreadable answer" with Retry. |
| Keyring unavailable (Linux without Secret Service) | Settings shows that the key cannot be saved; the key is kept in memory for this session only. |
| Accessibility permission missing (macOS) | Message with a button to open System Settings; the panel still opens with an empty box. |
| Hotkey already taken | Error in Settings; the previous hotkey stays. |
| Replace fails (source app closed) | Version stays on the clipboard; panel message "Could not paste; the text is on your clipboard". |
| Replace key press fails (after focus) | Clipboard restored to what it held before; panel message "Could not paste; your clipboard was left as it was". |
| History database cannot be opened | Checks still work; History shows the error; nothing is saved. |
| Text over 4000 characters | Not sent; message shown. |

## Success criteria

- **SC-001** The panel appears within 500 ms of the hotkey.
- **SC-002** After capture or Replace, the clipboard holds what it held before,
  in every automated test case.
- **SC-003** The original text in the source app never changes unless the
  owner presses Replace.
- **SC-004** Every field of a valid AI answer appears in the panel; every
  failure in the table above shows its message and never a blank panel or
  crash.
- **SC-005** `npm test` passes without network access.
- **SC-006** The owner can go from installed app to first successful check
  with CLIProxyAPI by following the README alone.

## Assumptions

- Tauri 2 with Rust; UI is plain TypeScript with Vite (no UI framework).
  Expected dependencies: tauri plugins for global shortcut, single instance
  and clipboard; `keyring`, `rusqlite` (bundled SQLite), `reqwest`, `serde`,
  `tokio`, and a key-sending crate (`enigo`) on the Rust side; Vite,
  TypeScript and Vitest on the UI side. Approving this spec approves these.
- Default hotkeys ⌥⌘G (macOS) and Ctrl+Alt+G (Linux).
- Four fixed styles (Casual, Elegant, Fun, Professional) plus the minimal
  correction; no custom styles.
- The AI detects the language; there is no local language detection.
- Explanations use the language names chosen in Settings, passed to the model
  as plain names (for example "Vietnamese").
- The app is built and tested on the owner's Apple Silicon Mac. The Linux
  build is checked by the owner on a Linux machine; automated tests cover the
  Linux-specific logic (terminal detection, Wayland detection) as unit tests.
- Release builds are local and unsigned.
- 4000-character limit and 45-second timeout are fixed, not settings.
- On macOS, Accessibility is needed for both capture (Cmd+C) and Replace.
- Agent runs have no macOS Accessibility permission and cannot press keys in
  other apps, so checks that need a real selection, the hotkey or Replace are
  done by the owner by hand (plan section "Owner checks"), not by the
  developer or reviewer.
- On Linux, an empty `WAYLAND_DISPLAY` counts as unset.
- The Linux X11 selection read gives up after 2 seconds of waiting on the
  selected app; a single answer from the X server itself is not time-limited
  (a hung X server already freezes the desktop).

## Out of scope

- Live checking while typing, and underlines in other apps.
- Automatic correction without the owner pressing Copy or Replace.
- Native Anthropic or Gemini APIs (only OpenAI-compatible endpoints).
- Local or offline models built into the app (an OpenAI-compatible local
  server such as Ollama works through the base URL).
- Mistake statistics, flashcards or spaced repetition.
- Windows, Intel Macs, code signing, notarization, auto-update, app stores.
- Replace in terminals and on Wayland.
- Sync of settings or history between machines.
