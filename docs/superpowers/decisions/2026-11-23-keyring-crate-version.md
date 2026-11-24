# keyring crate version and features

- **Decision** — `keyring = "4"` with its default features (the `v1` API: `Entry::new`, `get_password`, `set_password`, `delete_credential`).
- **Context** — The spec and plan approve the `keyring` crate. The latest is 4.2; the 3.x line still exists and needs explicit platform features.
- **Options considered** — keyring 3.6 with `apple-native` and `sync-secret-service` (needs libdbus on Linux, or `vendored`); keyring 4 default (chosen); `keyring-core` plus store crates by hand.
- **Reasoning** — The 4.x `v1` feature picks the platform store itself (Keychain on macOS, a pure-Rust Secret Service client on Linux), so there is no libdbus build dependency and no feature list to maintain. It is the same crate the plan named.
- **Impact** — Pulls in `keyring-core` and one store crate per platform as transitive dependencies, plus `zbus` on Linux. On Windows it would also build, but Windows is out of scope.
- **Next steps** — Task 9's README lists Linux packages; no extra system package should be needed for the keyring. The owner checks Linux Secret Service behaviour on a Linux machine.
