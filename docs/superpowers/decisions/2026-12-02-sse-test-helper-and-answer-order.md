# Streaming client tests: event-stream body via `set_body_raw`, answer in schema order

- **Decision** — In `src-tauri/tests/ai_client.rs`, the `sse()` helper builds
  its response with `set_body_raw(body, "text/event-stream")` instead of
  `insert_header("content-type", ..).set_body_string(body)`. The test that
  asserts the first part is `language` uses `ordered_answer()` (a string with
  keys in schema order) instead of `valid_answer()`.
- **Context** — The plan's `sse()` helper loses its content type: wiremock's
  `set_body_string` sets the body mime to `text/plain` and replaces the header,
  so the client took the plain-JSON path and the streaming tests failed. Also,
  `valid_answer()` uses `json!`, which sorts keys (`corrected` first), the same
  fixture problem as in `2026-12-01-stream-test-answer-in-schema-key-order.md`.
- **Options considered** — (1) Enable `serde_json/preserve_order`: changes
  production features. (2) Make the client treat `text/plain` bodies as streams:
  hides the real content-type rule of FR-003. (3) Fix the fixtures.
- **Reasoning** — The client follows FR-002/FR-003 as specified; only the
  fixtures were wrong. Assertions and intent of the plan's tests are unchanged.
- **Impact** — Test-only. No interface, dependency or scope change.
- **Next steps** — Task 3's `sse_server` (commands.rs tests) and the fake
  endpoint must send `content-type: text/event-stream` the same way.
