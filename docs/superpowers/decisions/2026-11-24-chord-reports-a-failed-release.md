# A failed modifier release is a failed key send

- **Decision** — `EnigoKeys::chord` now delegates to `chord_with(&mut impl Keyboard, modifier, letter)`. It still always tries the modifier release, but when the press and the click worked and the release fails, it returns `Err("could not send keys: ...")`. An earlier error (press or click) is the one reported. `chord_with` is generic over enigo's `Keyboard` trait so a fake keyboard can test it.
- **Context** — Review of Task 10 found `let _ = enigo.key(modifier, Release)`: a failed release returned `Ok`, so Replace went on as if the paste worked while a modifier could stay held. Task 10 requires `Err` when sending a key fails.
- **Options considered** — (a) Return the release error only when nothing failed before (chosen). (b) Always return the release error, hiding the earlier one. (c) Keep ignoring it.
- **Reasoning** — (a) keeps the always-release behaviour, reports the first cause, and never returns `Ok` after a failed send. (b) hides the root cause; (c) is the bug.
- **Impact** — Four behavioural tests with a fake `Keyboard` (normal order, failed release, failed click, earlier error wins). No change to the `Keys` trait or any public signature.
- **Next steps** — None.
