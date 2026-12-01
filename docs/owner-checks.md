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
- [ ] **7. Move and resize the panel.** Press the hotkey. Drag the grey bar at
  the top: the panel follows the mouse. Drag inside the text box and over the
  result text: text is selected and the panel does not move. Drag each edge
  and the bottom-right corner: the panel resizes, cannot go below 400 × 300,
  and a long result scrolls with the bar still at the top. Press Esc, press
  the hotkey: same place and size. Repeat with click-outside and Copy (10
  reopenings in all, SC-002). Quit from the tray, start the app, press the
  hotkey: centred at 640 × 720 (SC-003). With a second monitor: move the
  panel there, unplug it, press the hotkey: centred on the remaining screen.

## Streaming and look

Agent runs cannot drive the real windows, so these are for the owner.

- [ ] **S1. Streaming with the fake endpoint.** Start
  `node scripts/fake-ai.mjs 8318 --delay 250`. Check
  `She go to school yesterday`. Placeholders show, parts appear one by one over
  about 10 s, and Copy on Corrected works before the end.
- [ ] **S2. Cancel mid-stream.** Start a check as in S1 and press Cancel (also
  try Esc and the hotkey). Nothing more appears, and History has no new row.
- [ ] **S3. Real model.** With the real CLIProxyAPI model, the first mistake
  appears within about 5 s for a 200-character text.
- [ ] **S4. Look, light and dark.** Open the panel, Settings and History in
  light and in dark mode (System Settings → Appearance). Only greys, the slate
  accent, and the muted red and green show; there are no shadows. Take
  screenshots for the final review.
- [ ] **S5. Rewrites tabs.** The four tabs (Casual, Elegant, Fun,
  Professional) work with the mouse and with the arrow keys, Home and End.

## Agent run, 2026-11-24 (task 9)

Run on the Apple Silicon Mac against the release build
`src-tauri/target/release/bundle/macos/Typosucker.app/Contents/MacOS/typosucker`
(launched from the agent's shell, which has the Accessibility permission),
with a throwaway `HOME` so the owner's settings and history were not touched.
The AI endpoint was `scripts/fake-ai.mjs` behind a logging proxy. Keys were
pressed with System Events; panel contents were read through the accessibility
tree.

| # | Result |
|---|---|
| 1 | Ran. Status item present in the menu bar; the app's `ApplicationType` is `UIElement` (no Dock icon). The menu labels could not be read through the accessibility tree; they match `lib.rs` (Check text, History, Settings, Quit). Seeing the menu is **not run, owner check**. |
| 2 | Ran, passes. TextEdit text `She go to school yesterday` selected, `⌥⌘G`: the request's user message was exactly that text, the clipboard held `before` afterwards, TextEdit's text was unchanged, the panel showed the full result. |
| 3 | Ran, passes. Nothing selected, `⌥⌘G`: panel window seen 468 ms after the key press (includes the 300 ms wait and the script's own overhead), no request sent, panel centred on the screen with the mouse, keystrokes went into the panel's box (typing `zzq` and `Cmd+Enter` sent a check of `zzq`). |
| 4 | Ran, passes. Replace on the Elegant version: TextEdit now read `She attended school yesterday`, the panel closed, TextEdit was focused, the clipboard held `before`. |
| 5 | Ran for Terminal.app, passes: Copy buttons only, no Replace; Copy put the Elegant text on the clipboard and the button read "Copied". iTerm2 and Ghostty are not installed: **not run, owner check**. |
| 6 | Linux: **not run, owner check**. |

Side effect: a first Apple event to Terminal hung and left the macOS prompt
"osascript wants access to control Terminal.app" on screen. The agent did not
answer it; the owner can dismiss it (Don't Allow is fine, nothing needs it).

Also seen: five checks saved to the history database (stories 1, 2, 5 data).
Gaps against spec stories 1–5: the Settings window (story 4) and the History
window (story 5) were not opened by hand; their behaviour is covered by the
Vitest tests, and the settings were pre-written to `settings.json`. The
"Test connection" button and the first-launch note were not clicked. The
visual look of the panel (dark and light) is **not run, owner check**.

## Results

Record who ran each check, when, and what you saw, in the commit that ticks the
box.
