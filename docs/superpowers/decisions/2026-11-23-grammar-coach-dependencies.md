# Extra dependencies for grammar-coach

- **Decision** — Besides the libraries listed in the approved spec, the plan allows: `tokio-util` (request cancellation), `objc2` / `objc2-app-kit` (macOS pasteboard snapshot and frontmost app), `x11rb` (Linux X11 PRIMARY selection and active window), `wl-clipboard-rs` (Wayland PRIMARY selection), and dev-only `wiremock`, `tempfile`, `jsdom`.
- **Context** — The spec's Assumptions list the main crates and says approving the spec approves them. Writing the plan showed that full clipboard restore on macOS, PRIMARY selection on Linux, cancellation and network-free tests need these smaller libraries.
- **Options considered** — Shell out to `pbpaste` / `xclip` / `wl-paste` instead of the crates; write raw FFI by hand; use the listed crates only and drop full clipboard restore.
- **Reasoning** — Shelling out depends on tools that may not be installed and cannot snapshot every clipboard type; hand FFI is error-prone. These crates are the standard, maintained choice for each job, and the test-only ones never ship.
- **Impact** — A few more build dependencies; no new runtime services. Linux builds may need `libxcb` dev packages (documented in the README, Task 9).
- **Next steps** — The developer uses only the libraries in the plan's Tech Stack line; anything else is a `deviation:` block.
