# Extra helpers around SettingsStore

- **Decision** — Besides `load`, `save` and `is_configured`, `SettingsStore` also has `api_key()`, `view() -> SettingsView` and `save_with_key(settings, api_key, clear_key)`. `Settings` has `ai_config(api_key) -> Result<AiConfig, AppError>` (`NotConfigured` when base URL or model is empty). `KeyringStore` talks to the OS through a small private `KeyBackend` trait so the in-memory fallback can be tested.
- **Context** — The plan's tests need `has_key` after set and clear, and the keyring fallback, to be checked without the real Keychain. Task 7 must build an `AiConfig` from settings plus key.
- **Options considered** — Put this logic inside the Tauri commands (untestable without an app handle); hit the real keyring in tests (prompts on macOS, fails in CI); private backend trait (chosen).
- **Reasoning** — The commands stay one-line wrappers and the logic is covered by plain unit tests. These are additions only; no planned signature changed.
- **Impact** — Slightly more surface in `settings.rs`. `Settings::ai_config` is reused by `test_connection` now and by `check_text` in Task 7. An empty typed API key counts as "no new key".
- **Next steps** — Task 6 adds hotkey re-registration inside `save_settings`; Task 7 calls `Settings::ai_config`.
