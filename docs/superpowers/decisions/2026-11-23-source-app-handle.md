# SourceApp keeps its platform handle in a skipped field

- **Decision** — `SourceApp` has a fourth field `handle: Option<u64>` marked `#[serde(skip)]`. It is absent from JSON and from `src/types.ts`.
- **Context** — The plan says `SourceApp` keeps "platform window handle kept in Rust only", so `focus()` in Tasks 5 and 8 can return to the exact window.
- **Options considered** — A separate Rust-only struct next to `SourceApp`; a side table keyed by app id; a skipped field.
- **Reasoning** — A skipped field is the smallest way to keep one value and one type. `u64` holds a macOS pid, an X11 window id, or nothing (Wayland).
- **Impact** — `SourceApp` literals in tests must set `handle`. `PartialEq` compares it.
- **Next steps** — Task 5 fills `handle` per platform and `focus()` reads it.
