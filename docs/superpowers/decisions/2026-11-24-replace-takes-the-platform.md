# replace() takes the platform as its first argument

- **Decision** — `replace::replace` gets a new first parameter `p: Platform`,
  like `capture(p, ...)`. The Accessibility recheck runs only when
  `p == Platform::MacOs`. `replace_text` passes `detect_platform()`.
  `OnMain` also gets a private helper `on_main` that returns the `Result` of
  the key call from the main thread. The Accessibility UI test in
  `copy_replace.test.ts` passed the first time it ran, because the panel
  already shows any `Accessibility` error from `replace_text` in its notice
  with the "Open System Settings" button; it stays as a regression test.
- **Context** — Task 10 says `replace` checks `accessibility_trusted()` "on
  macOS" and test 4 says Linux X11 must not consult it. The plan's `replace`
  signature has no platform, so the test cannot pick the platform.
- **Options considered** — (a) `cfg!(target_os = "macos")` inside `replace`:
  the Linux case cannot be tested on the Mac. (b) Call `detect_platform()`
  inside `replace`: same problem. (c) Pass `Platform` in, as `capture` does.
  (d) Ask `Desktop` whether it needs the permission: changes the `Desktop`
  trait, which Task 10 does not list.
- **Reasoning** — (c) is the same pattern `capture` already uses, makes test 4
  possible, and touches no trait. `replace` is a crate-internal function, so
  this is not a public interface change.
- **Impact** — One extra argument at two call sites (`replace_text` and the
  tests). No behaviour change beyond the plan.
- **Next steps** — None. The reviewer may check the signature in the review.
