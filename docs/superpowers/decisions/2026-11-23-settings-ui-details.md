# Settings window details

- **Decision** — The window is built by `initSettings(root, search)` (exported, auto-run on `#app`). Languages are checkboxes kept in order of choice; the hotkey is a plain text field; a "Remove the saved key" checkbox appears only when a key is saved and sends `clear_key`. `src/ipc.ts` gets typed wrappers `getSettings`, `saveSettings`, `testConnection`. The note is triggered by the `notConfigured` key in the URL query (any value).
- **Context** — The plan lists the behaviour but not the controls. `clear_key` needs some control, and Tauri expects camelCase argument names (`apiKey`, `clearKey`) from JS.
- **Options considered** — A `<select multiple>` for languages (poor for the "disable a third" rule); a hotkey recorder widget (more code, not asked); a separate "Remove key" button.
- **Reasoning** — Checkboxes make the two-language limit simple and keep the pick order, which is the order of explanation blocks in the panel. Everything else is the smallest control that works.
- **Impact** — Typing the accelerator string (for example `Control+Alt+G`) is manual until a recorder is wanted. The window is a hidden persistent one: Task 6, when it opens Settings with `?notConfigured=1`, must reload it so the query is read.
- **Next steps** — Task 6 handles the reload when it shows the window.
