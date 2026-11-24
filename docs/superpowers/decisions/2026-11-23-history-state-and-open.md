# History store state and opening

- **Decision** — The app manages `HistoryState(Result<HistoryStore, AppError>)`. `HistoryState::store()` returns the store or the open error as `AppError::History`. Every `history_*` command goes through it, and Task 7's `check_text` should too (a failed store means "do not save", never a failed check). `HistoryStore::open` creates missing parent directories, and wraps every SQLite or filesystem failure in `AppError::History`. The store keeps its connection behind a `Mutex`.
- **Context** — The plan says that when the store fails to open, every history command returns `AppError::History` with the open error, and checks must still work. Tauri state must be `Sync`; a `rusqlite::Connection` is not.
- **Options considered** — Not managing the state on failure (commands would fail with a generic "state not managed" panic); a connection per call (more code, repeated schema checks).
- **Reasoning** — Keeping the error in the state gives the exact message in the History window and lets Task 7 test "store failed to open, result still returned" with a plain `HistoryState(Err(..))`.
- **Impact** — One connection for the app's lifetime. A database that breaks after opening surfaces as `History` errors on each call.
- **Next steps** — Task 7 reads `HistoryState` from app state in `check_text`.
