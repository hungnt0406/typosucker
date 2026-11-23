# No real Linux Clipboard in Task 5; capture_system uses a no-op one

- **Decision** — Task 5 implements `Desktop` for X11 (`X11Desktop`) and Wayland (`WaylandDesktop`), and `Keys` for every platform (`EnigoKeys`). It does not implement a real `Clipboard` for Linux. `capture_system()` passes a `NoClipboard` stub there, which is never called because Linux capture reads PRIMARY only.
- **Context** — The plan's file list has no Linux clipboard file. Only Replace on X11 (Task 8) needs the CLIPBOARD selection (snapshot, write, restore). On X11 the app that writes the clipboard must stay the selection owner and answer requests, which is a different job from reading PRIMARY. Task 8 already names the clipboard plugin for `copy_text`.
- **Options considered** — Write an x11rb CLIPBOARD owner thread now; use the clipboard plugin now (needs an `AppHandle` and a plugin not yet in `Cargo.toml`); leave it for Task 8.
- **Reasoning** — Nothing in Task 5 uses it, and the right place to decide is where Replace is built and tested.
- **Impact** — Linux Replace cannot work until Task 8 adds a `Clipboard` for Linux. The trait is already in place, so Task 8 only adds an implementation.
- **Next steps** — Task 8 developer: implement `Clipboard` for Linux X11 (text only) and replace `NoClipboard` in `capture_system`.
