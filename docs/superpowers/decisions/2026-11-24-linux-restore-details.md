# Linux Replace restore: backend trait and empty text

- **Decision** — `PluginClipboard` is now generic over a small public trait `TextBackend` (`text`, `put_text`, `clear_text`), defaulting to `AppHandle`, which calls the clipboard plugin's `read_text`, `write_text` and `clear`. A clipboard whose text is the empty string is recorded as "no text" and cleared on restore.
- **Context** — The owner chose option A: restore saved text, otherwise clear. The step 1 tests need a fake text-only backend, and `PluginClipboard` wrapped a concrete `AppHandle`, so nothing could be faked. The plugin can return `Ok("")` for an empty clipboard.
- **Options considered** — Add a `clear` method to the shared `Clipboard` trait; a test-only constructor; a generic backend trait with a default type parameter; write `""` back for an empty text clipboard.
- **Reasoning** — The `Clipboard` trait is also used by macOS and capture, so changing it would widen the change. A default type parameter keeps `PluginClipboard(app.clone())` in `commands.rs` unchanged. FR-032 says an empty clipboard is cleared, so `""` counts as no text.
- **Impact** — No change to `Clipboard`, `commands.rs` or macOS. `TextBackend` is only for Linux text-only clipboards. Real `clear()` and Linux behaviour are not run on this Mac; the logic is tested through the fake.
- **Next steps** — Reviewer checks task 8. Owner can check Replace on Linux X11 by hand.
