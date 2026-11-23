# History window reloads when shown or focused

- **Decision** — `initHistory` reloads the list (with the current search text)
  on the window `focus` event and on `visibilitychange` when the document is
  not hidden. The listeners skip work when the root element is detached.
- **Context** — The History webview is created hidden at startup; closing only
  hides it and the tray only shows/focuses it. The list was fetched once at
  init, so it showed the startup list until the user searched (FR-051, story 5
  scenario 1).
- **Options considered** — (a) DOM `focus` + `visibilitychange` in the page;
  (b) Tauri `onFocusChanged` from `@tauri-apps/api/window`; (c) a backend
  event emitted by the tray handler and after each saved check.
- **Reasoning** — (a) needs no Rust, IPC or interface change, works for every
  way the window reappears (tray, `--check`, focus), and is testable in jsdom
  with real events. (b) is Tauri-specific and needs mocking. (c) changes the
  backend and adds an event contract.
- **Impact** — One extra `history_list` call per show/focus; overlapping calls
  are already dropped by the `latest` guard. The open detail view is left
  as is. If a webview did not fire either event on `show()`, History would be
  stale again; the manual check in Task 9 step 4 covers it.
- **Next steps** — Reviewer re-checks story 5 scenario 1; Task 9 walkthrough
  verifies it in the real app.
