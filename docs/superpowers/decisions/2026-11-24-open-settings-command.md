# A small `open_settings` command for the panel's "Open Settings" button

- **Decision** — Add the Tauri command `open_settings` (calls `show_settings(app, false)`) and `openSettings()` in `src/ipc.ts`. The panel's "Open Settings" button (for `Unauthorized` and `NotConfigured`) calls it.
- **Context** — Task 7 requires a button that opens Settings for these two errors. The UI may only use Tauri commands; no command shows the Settings window (Task 6 only added `current_capture`, `open_accessibility_settings` and `hide_panel`).
- **Options considered** — Use `WebviewWindow` from `@tauri-apps/api` in the UI (needs new capability permissions and breaks "UI only calls commands"); emit an event the backend handles; skip the button.
- **Reasoning** — A one-line command keeps the rule and the existing `show_settings` behaviour (it also removes a stale "not configured" note). It adds no dependency, data or behaviour beyond the plan's listed button.
- **Impact** — One more entry in `generate_handler!`. It is additive; no existing interface changed.
- **Next steps** — None.
