# History search and timestamps in the store

- **Decision** — `HistoryStore::list` loads the rows (newest first, by `id DESC`) and matches the query in Rust with `to_lowercase().contains()`. `created_at` is written by SQLite (`strftime('%Y-%m-%dT%H:%M:%SZ','now')` column default). `mistake_count` is a stored column, so `list` never parses the result JSON. `first_line` is the first line of the original cut to 80 chars.
- **Context** — The plan asks for a case-insensitive substring search that also works for non-ASCII text, and for RFC 3339 UTC timestamps, without new dependencies beyond the Tech Stack.
- **Options considered** — SQL `LIKE` (folds case for ASCII only, and `%` / `_` act as wildcards); a custom SQLite function (needs an extra rusqlite feature); `chrono` or `time` for timestamps (not in the Tech Stack).
- **Reasoning** — Matching in Rust is correct for Vietnamese and other scripts and treats `%` and `_` literally. A personal history is small, so scanning it is cheap. SQLite can format UTC time itself, so no date crate is needed.
- **Impact** — `list` is O(rows) per search. Fine for thousands of entries; revisit with a custom function or FTS if history grows very large. Seconds precision on timestamps; ordering uses `id`, so same-second checks keep their order.
- **Next steps** — None.
