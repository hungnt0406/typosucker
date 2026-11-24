# Owner checks

Checks that need a real selection, the global hotkey, or another app. Agent
runs cannot do them without the macOS Accessibility permission (see
`docs/superpowers/plans/2026-11-23-grammar-coach.md`, "Owner checks"). Do them
once after the final review.

## Setup

1. Build and open the app: `npm run build`, then open
   `src-tauri/target/release/bundle/macos/Typosucker.app`
   (`CI=true npm run build` if the `.dmg` step times out on Finder).
2. System Settings → Privacy & Security → Accessibility → add
   `Typosucker.app` and switch it on.
3. Start the fake endpoint: `node scripts/fake-ai.mjs 8318`.
4. Settings → Base URL `http://localhost:8318/v1`, Model `fake`, no key, Save.

## Checklist

- [ ] **1. Tray and Dock.** The tray icon appears with the menu Check text,
  History, Settings, Quit. There is no Dock icon.
- [ ] **2. Selection capture in TextEdit.** Copy the word `before` (so the
  clipboard holds it). In TextEdit type `She go to school yesterday`, select it,
  press `⌥⌘G`. The panel opens showing that text and the result for it. Paste
  somewhere: the clipboard still holds `before`. TextEdit's text is unchanged.
- [ ] **3. Nothing selected.** Click in TextEdit with nothing selected, press
  `⌥⌘G`. Within about half a second the panel opens with an empty, focused box,
  on the screen where the mouse is. No request is made.
- [ ] **4. Replace in TextEdit.** Repeat check 2, then press Replace on the
  Casual version. The panel closes, TextEdit is focused, the selection is
  replaced by that version, and the clipboard holds `before` again.
- [ ] **5. Terminals.** Select text in Terminal, iTerm2 and Ghostty (each one
  you use) and press `⌥⌘G`. The panel shows Copy buttons and no Replace button.
  Copy works (paste it elsewhere; the button shows "Copied" for 2 s).
- [ ] **6. Linux** (on a Linux machine, with the AppImage or `.deb`):
  - Select more than 4000 characters (X11 PRIMARY) and press `Ctrl+Alt+G`: the
    panel shows "Text is too long (max 4000 characters)" and no request is sent.
  - On Wayland, bind a custom shortcut to `typosucker --check` (README, "Linux
    Wayland"), select text, press it: the panel opens with the text.
  - Build the AppImage and `.deb`: `npm run build`; both are in
    `src-tauri/target/release/bundle/`.

## Results

Record who ran each check, when, and what you saw, in the commit that ticks the
box.
