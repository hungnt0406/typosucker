# Resizing of the undecorated panel is not verified by the agent

- **Decision** — Plan Task 2 step 5 was done as far as an agent can: `npm run build:ui` and `cargo build` accept `resizable: true`, `minWidth`, `minHeight` and the `core:window:allow-start-dragging` permission. Whether macOS resizes the undecorated window from its edges and corners, and whether the drag region moves it, is left to owner check 7. No code was added to work around it.
- **Context** — An agent run cannot drive a real window (spec, Assumptions).
- **Options considered** — Add custom resize handles in the page now (extra code and surface, not in the spec); wait for the owner check and add them only if resizing fails.
- **Reasoning** — Tauri 2 resizes undecorated windows on macOS when `resizable` is true; building custom handles without evidence of a problem is YAGNI.
- **Impact** — If macOS does not resize the undecorated panel, SC-001 fails until a follow-up adds resize handles. Linux behaviour may differ by window manager.
- **Next steps** — Owner runs check 7 in `docs/owner-checks.md` on the Mac and reports the result.
