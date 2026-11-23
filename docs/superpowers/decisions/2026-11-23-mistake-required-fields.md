# Mistake `fix` and `category` are required; offsets and explanations stay optional

- **Decision** — `RawMistake` in `ai_client/parse.rs` requires `wrong`, `fix`
  and `category`. A mistake missing `fix` or `category` makes `parse_answer`
  return `AppError::BadAnswer`, so `check` retries once, then errors. `start`,
  `end` and `explanations` keep `serde(default)`.
- **Context** — A reviewer found that `serde(default)` let a mistake without
  `fix` or `category` through as empty strings (FR-042 schema violation, no
  FR-043 retry).
- **Options considered** — (a) require every mistake field, including
  `start`, `end` and `explanations`; (b) require only `fix` and `category`.
- **Reasoning** — FR-043 explicitly allows wrong offsets to be relocated, and
  the plan keeps answers with only some explanation languages. A missing
  `start`/`end` is treated like wrong offsets (relocated by searching
  `wrong`); a missing `explanations` map is the extreme of a partial one. The
  review finding asked only for `fix` and `category`.
- **Impact** — Stricter schema check costs one extra request when a model
  omits those fields. Offsets and explanations stay lenient.
- **Next steps** — None. Reviewer may ask to make `explanations` required too.
