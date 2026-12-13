# Part finder test answers are written in schema key order

- **Decision** — In `stream.rs` tests, `answer()` and the unreadable-mistake
  sample are written as strings with keys in the schema's order
  (`detected_language`, `mistakes`, `corrected`, `styles`, `suggestions`; in a
  mistake, `explanations` last), instead of `json!(...).to_string()`.
- **Context** — The plan's test code builds the answer with `json!` and
  expects parts in schema order and a `}},` at the end of the first mistake.
  `serde_json` here has no `preserve_order` feature, so `json!` sorts keys
  alphabetically (`corrected` first). Four of the plan's tests then failed for
  a fixture reason, not because the scanner was wrong.
- **Options considered** — (1) Enable `serde_json/preserve_order`: changes
  production serialization and dependency features. (2) Change the finder to
  sort parts: contradicts FR-004 (order the model wrote them). (3) Fix the
  fixtures.
- **Reasoning** — The finder is correct as specified; models write the schema
  in the order the prompt lists it. Only the fixtures were wrong. The tests
  keep the same assertions and the same intent.
- **Impact** — Test-only change. No interface, dependency or scope change.
- **Next steps** — Task 2 and 3 tests that build streamed answers from
  `json!` need the same care if they assert on part order.
