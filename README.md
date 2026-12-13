# Typosucker

A grammar coach that lives in the tray (macOS and Linux). Select text in any
app, press a hotkey, and a panel shows each mistake with an explanation, a
corrected version, four rewrites (Casual, Elegant, Fun, Professional, shown as
tabs) and a few learning suggestions. Each part appears as soon as the model
has written it. You can copy a version, or replace the selection where that is
safe. Every check is saved to a local history.

The checking is done by an AI model behind any OpenAI-compatible endpoint, for
example a local [CLIProxyAPI](#connect-cliproxyapi).

## What it does

- Global hotkey (default `⌥⌘G` on macOS, `Ctrl+Alt+G` on Linux) or the tray
  item "Check text".
- Explains mistakes in one or two languages you choose in Settings (English by
  default). The text can be in any language; the model detects it.
- Copy puts a version on the clipboard. Replace pastes it over your selection
  and then restores your clipboard. Replace is not offered for text from a
  terminal, on Wayland, or for text you typed in the panel.
- History window: list, search, open, delete, clear all.
- Text over 4000 characters is not sent.

## Build on macOS

You need Rust (stable), Node 20+ and the Tauri CLI.

```sh
cargo install tauri-cli --version "^2" --locked   # once
npm install
npm run build
```

`npm run build` runs `cargo tauri build`. The unsigned Apple Silicon app lands in:

- `src-tauri/target/release/bundle/macos/Typosucker.app`
- `src-tauri/target/release/bundle/dmg/Typosucker_<version>_aarch64.dmg`

The `.dmg` step asks Finder to lay out the window. In a session where Finder
cannot answer (SSH, some CI), it fails with `AppleEvent timed out`. Run
`CI=true npm run build` there: the `.dmg` is made without the window layout.

The web part alone (`dist/`) is built by `npm run build:ui`.

## Build on Linux

Install the Tauri 2 system packages (Debian/Ubuntu names):

```sh
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev \
  libayatana-appindicator3-dev librsvg2-dev
```

`x11rb` and `wl-clipboard-rs` are pure Rust, so no `libxcb` or Wayland
development packages are needed for them. If the linker still asks for
`libxkbcommon` or `libdbus-1` (pulled in by `enigo` and the GTK stack), install
`libxkbcommon-dev` and `libdbus-1-dev`. Then:

```sh
cargo install tauri-cli --version "^2" --locked   # once
npm install
npm run build
```

The AppImage and the `.deb` land in `src-tauri/target/release/bundle/appimage/`
and `src-tauri/target/release/bundle/deb/`. The Linux bundles are built and
checked by the owner on a Linux machine.

To keep the API key, Linux needs a Secret Service provider (GNOME Keyring or
KWallet). Without one, Settings says the key cannot be saved and the key is
kept in memory until you quit.

## First run

1. Start Typosucker. A tray icon appears (no Dock icon on macOS).
2. Press the hotkey. With no endpoint set, Settings opens with the note "Set the
   AI endpoint to start checking." Fill it in (see below), press Test
   connection to try it, then press **Save**. Test connection does not save
   anything; until you press Save, the hotkey keeps opening Settings. After
   Save, close Settings, select some text in any app and press the hotkey. (With
   nothing selected, the panel opens with an empty box you can type in.)
3. **macOS Accessibility permission.** To read your selection, Typosucker sends
   `Cmd+C` to the app you are in; to Replace, it sends `Cmd+V`. macOS only allows
   that after you grant it: System Settings → Privacy & Security → Accessibility
   → add Typosucker and switch it on. If the permission is missing, the panel
   opens with an empty box and a button "Open System Settings" that goes
   straight to that pane.

## Connect CLIProxyAPI

In Settings:

| Field | Value |
|---|---|
| Base URL | `http://localhost:8317/v1` |
| API key | one of the `api-keys` in CLIProxyAPI's `config.yaml` |
| Model | a model name or alias CLIProxyAPI exposes |

Press **Test connection** to check the three fields, then press **Save**. Only
Save keeps them.

The same three fields work for other OpenAI-compatible services: OpenAI
(`https://api.openai.com/v1`), OpenRouter (`https://openrouter.ai/api/v1`) and
Ollama (`http://localhost:11434/v1`, no key needed). Typosucker calls
`POST <base URL>/chat/completions`.

If you use an HTTP proxy through the `HTTP_PROXY`/`HTTPS_PROXY` environment
variables, add `NO_PROXY=localhost,127.0.0.1` so a local endpoint is not sent
through it.

## Hotkeys

| Platform | Default | Accelerator |
|---|---|---|
| macOS | `⌥⌘G` | `Alt+Command+G` |
| Linux (X11) | `Ctrl+Alt+G` | `Control+Alt+G` |

Change it in Settings. If the new hotkey cannot be registered (taken by another
app), Settings shows the error and the old one stays.

In the panel: `Cmd+Enter` / `Ctrl+Enter` checks the text, `Esc` closes it.

### Linux Wayland

Wayland does not allow global hotkeys, so Typosucker does not register one. Bind
a desktop shortcut to the command `typosucker --check`; it makes the running
app check the current selection (and starts the app if it is not running).

- **GNOME:** Settings → Keyboard → Keyboard Shortcuts → Custom Shortcuts → `+`.
  Name: Typosucker. Command: `typosucker --check`. Set the shortcut.
- **KDE Plasma:** System Settings → Shortcuts → Custom Shortcuts → Edit → New →
  Global Shortcut → Command/URL. Trigger: your keys. Action: `typosucker --check`.

On Wayland, Typosucker reads the PRIMARY selection (the text you just
highlighted) and shows Copy only, no Replace.

## Where data lives

| What | Where |
|---|---|
| Settings (no secrets) | `settings.json` in the app config dir: macOS `~/Library/Application Support/dev.typosucker.app/`, Linux `~/.config/dev.typosucker.app/` |
| History | `history.sqlite3` in the app data dir: macOS `~/Library/Application Support/dev.typosucker.app/`, Linux `~/.local/share/dev.typosucker.app/` |
| API key | the system keyring (macOS Keychain, Linux Secret Service), service `dev.typosucker.app`, user `api-key`. Never in a file or a log. |

"Save history" in Settings turns saving off. Delete one entry or Clear all in
the History window.

## Testing

```sh
npm test
```

Runs the type check (`tsc --noEmit`), the Rust tests (`cargo test`) and the
Vitest UI tests. No test reaches the network: AI calls go to a local fake
server (`wiremock`).

To try the app by hand without a real model, run the fake endpoint and point
Settings at it (any model name, any key):

```sh
node scripts/fake-ai.mjs 8318      # http://localhost:8318/v1
node scripts/fake-ai.mjs 8318 --delay 250   # streams the answer, 250 ms per piece
```

It always answers with the same result, written for the text
`She go to school yesterday`. When a request asks for a stream
(`"stream": true`, as checks do) it answers with an event stream: the answer in
about 40 pieces, `--delay` milliseconds apart.

The checks that need a real selection, the hotkey or another app are listed in
[`docs/owner-checks.md`](docs/owner-checks.md).

## Privacy

The text you check goes only to the endpoint you configured, and nowhere else.
History stays on your machine. The app has no telemetry.
