Mode: single
Developer model: cliproxy/claude-sonnet-5-5
Reviewer model: gpt-6.1-sol

# Movable and resizable panel Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The panel can be dragged by a grab bar, resized from every edge and corner, and reopens at its last position and size until the app quits.

**Architecture:** A new pure module `src-tauri/src/panel_place.rs` decides where the panel opens (remembered rectangle or centred default, off-screen fallback, shrink to fit). `PanelState` keeps the remembered rectangle in memory. Every place that hides the panel goes through one helper that records the window's rectangle first; `TauriUi::show_panel` asks `panel_place::place` for the rectangle and applies it. The panel page gets a `data-tauri-drag-region` grab bar and a scrolling content area; `tauri.conf.json` makes the panel resizable with a minimum size.

**Tech Stack:** Tauri 2 (Rust), TypeScript, Vite, Vitest. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-24-panel-move-resize-design.md`

## Global Constraints

- No new dependencies (npm or cargo).
- Default panel size 640 × 720 (logical), minimum 400 × 300 (logical), no maximum.
- Grab bar: full width, about 20 px high, at the top, with a small grip mark; the only place that moves the panel.
- Position and size are kept in memory only; nothing is written to disk (FR-008).
- History and Settings windows are unchanged (FR-010).
- Hide-on-blur, Esc, Copy and Replace keep working as today (FR-009).
- Tests: `npm test` from the repo root must exit 0.
- Decisions made without asking go in `docs/superpowers/decisions/`, one file each, format in `AGENTS.md`.

---

## File map

- Create `src-tauri/src/panel_place.rs`: `Rect`, `GRAB_BAR_HEIGHT`, `DEFAULT_SIZE`, `MIN_SIZE`, `place`. Pure functions, unit tests in the same file.
- Modify `src-tauri/src/lib.rs`: `pub mod panel_place;`, the blur and close handlers use `hide_panel_window`.
- Modify `src-tauri/src/hotkey.rs`: `PanelState.geometry`, `hide_panel_window`, `TauriUi::show_panel` uses `place`. The old `centered` moves into `panel_place` (its callers are updated, its tests move with it).
- Modify `src-tauri/src/commands.rs`: `hide_panel` command and `PanelUi::hide_panel` use `hide_panel_window`.
- Modify `src-tauri/tauri.conf.json`: panel `resizable: true`, `minWidth: 400`, `minHeight: 300`.
- Modify `src-tauri/capabilities/default.json`: add `core:window:allow-start-dragging`.
- Modify `src/panel/panel.ts`, `src/panel/panel.css`: grab bar and scrolling content.
- Modify `tests/ui/panel.test.ts`, `tests/ui/packaging.test.ts`: new UI and config tests.
- Modify `docs/owner-checks.md`: owner check 7.

---

### Task 1: Placement logic and remembering the panel's rectangle

**Files:**
- Create: `src-tauri/src/panel_place.rs`
- Modify: `src-tauri/src/lib.rs`, `src-tauri/src/hotkey.rs`, `src-tauri/src/commands.rs`

**Interfaces:**
- Produces:
  - `pub struct Rect { pub x: i32, pub y: i32, pub w: u32, pub h: u32 }` (`Clone, Copy, Debug, PartialEq`), physical pixels.
  - `pub const DEFAULT_SIZE: (f64, f64) = (640.0, 720.0);` `pub const MIN_SIZE: (f64, f64) = (400.0, 300.0);` `pub const GRAB_BAR_HEIGHT: f64 = 20.0;` (logical pixels)
  - `pub fn centered(mon: Rect, win: (u32, u32)) -> (i32, i32)` (same rule as today's `hotkey::centered`).
  - `pub fn place(remembered: Option<Rect>, monitors: &[(Rect, f64)], fallback: (Rect, f64)) -> Rect` — `monitors` is every connected monitor with its scale factor; `fallback` is the monitor under the mouse (else primary).
  - `PanelState.geometry: Mutex<Option<Rect>>`.
  - `pub fn hide_panel_window(w: &tauri::WebviewWindow)` in `hotkey.rs`.

Rules of `place`:
1. With `remembered = Some(r)`: the grab bar strip is `x = r.x .. r.x + r.w`, `y = r.y .. r.y + GRAB_BAR_HEIGHT * scale` (use the scale of the monitor with the biggest overlap; start with 1.0 when testing overlap). If that strip overlaps at least one monitor (overlap area > 0), choose the monitor with the biggest overlap and return `Rect { x: r.x, y: r.y, w: clamp(r.w), h: clamp(r.h) }` where width is `min(r.w, mon.w)` but not below `MIN_SIZE.0 * scale` (rounded), same for height.
2. Otherwise (no memory, or strip on no monitor): size is `DEFAULT_SIZE * fallback scale` (rounded), shrunk to the fallback monitor like above, position from `centered(fallback monitor, size)`.

- [ ] **Step 1: Write the failing tests** in `src-tauri/src/panel_place.rs` (`#[cfg(test)] mod tests`):

```rust
use super::*;
const MAIN: Rect = Rect { x: 0, y: 0, w: 1920, h: 1080 };
const SIDE: Rect = Rect { x: 1920, y: 0, w: 1280, h: 800 };

#[test]
fn no_memory_opens_centred_at_default_size() {
    let r = place(None, &[(MAIN, 1.0)], (MAIN, 1.0));
    assert_eq!(r, Rect { x: 640, y: 180, w: 640, h: 720 });
}

#[test]
fn default_size_follows_the_scale_factor() {
    let hidpi = Rect { x: 0, y: 0, w: 2880, h: 1800 };
    let r = place(None, &[(hidpi, 2.0)], (hidpi, 2.0));
    assert_eq!((r.w, r.h), (1280, 1440));
    assert_eq!((r.x, r.y), (800, 180));
}

#[test]
fn remembered_rect_is_used_as_is() {
    let mem = Rect { x: 100, y: 50, w: 500, h: 400 };
    assert_eq!(place(Some(mem), &[(MAIN, 1.0)], (MAIN, 1.0)), mem);
}

#[test]
fn remembered_rect_on_the_other_monitor_stays_there() {
    let mem = Rect { x: 2000, y: 100, w: 600, h: 500 };
    assert_eq!(place(Some(mem), &[(MAIN, 1.0), (SIDE, 1.0)], (MAIN, 1.0)), mem);
}

#[test]
fn grab_bar_off_every_monitor_falls_back_to_centred_default() {
    // The panel was on SIDE, which is now unplugged.
    let mem = Rect { x: 2000, y: 100, w: 600, h: 500 };
    assert_eq!(place(Some(mem), &[(MAIN, 1.0)], (MAIN, 1.0)), Rect { x: 640, y: 180, w: 640, h: 720 });
}

#[test]
fn grab_bar_partly_on_screen_counts_as_on_screen() {
    let mem = Rect { x: -300, y: 10, w: 600, h: 500 };
    assert_eq!(place(Some(mem), &[(MAIN, 1.0)], (MAIN, 1.0)), mem);
}

#[test]
fn only_the_body_on_screen_is_off_screen() {
    // The grab bar is above the top of the screen, only the body shows.
    let mem = Rect { x: 100, y: -100, w: 600, h: 500 };
    let r = place(Some(mem), &[(MAIN, 1.0)], (MAIN, 1.0));
    assert_eq!(r, Rect { x: 640, y: 180, w: 640, h: 720 });
}

#[test]
fn remembered_size_bigger_than_the_monitor_shrinks_to_fit() {
    let mem = Rect { x: 1950, y: 0, w: 2000, h: 1000 };
    let r = place(Some(mem), &[(MAIN, 1.0), (SIDE, 1.0)], (MAIN, 1.0));
    assert_eq!(r, Rect { x: 1950, y: 0, w: 1280, h: 800 });
}

#[test]
fn shrinking_never_goes_below_the_minimum() {
    let tiny = Rect { x: 0, y: 0, w: 350, h: 250 };
    let mem = Rect { x: 0, y: 0, w: 900, h: 900 };
    let r = place(Some(mem), &[(tiny, 1.0)], (tiny, 1.0));
    assert_eq!((r.w, r.h), (400, 300));
}

#[test]
fn centred_window_bigger_than_the_monitor_starts_at_its_corner() {
    assert_eq!(centered(Rect { x: 10, y: 20, w: 300, h: 200 }, (640, 720)), (10, 20));
}
```

Move the existing `centered` tests from `hotkey.rs` (if any) here, adapted to the `Rect` signature.

- [ ] **Step 2: Run** `cargo test --manifest-path src-tauri/Cargo.toml panel_place` — expected: compile failure (`place` not defined).

- [ ] **Step 3: Implement `panel_place.rs`** with the rules above (add `pub mod panel_place;` to `lib.rs`). Keep it free of Tauri types so it stays unit-testable. Remove `hotkey::centered` and use `panel_place::centered`.

- [ ] **Step 4: Run the tests again** — expected: PASS.

- [ ] **Step 5: Remember on hide.** In `hotkey.rs`:

```rust
/// Hides the panel after remembering its rectangle (in memory only, FR-006).
/// A rectangle the window system will not report is not remembered.
pub fn hide_panel_window(w: &tauri::WebviewWindow) {
    let rect = match (w.outer_position(), w.outer_size()) {
        (Ok(p), Ok(s)) => Some(Rect { x: p.x, y: p.y, w: s.width, h: s.height }),
        _ => None,
    };
    *w.app_handle().state::<PanelState>().geometry.lock().unwrap() = rect;
    let _ = w.hide();
}
```

Add `pub geometry: Mutex<Option<Rect>>` to `PanelState`. Replace every `w.hide()` / `window.hide()` of the **panel** with `hide_panel_window`: the `hide_panel` command and `PanelUi::hide_panel` in `commands.rs`, and in `lib.rs` the blur handler and the `CloseRequested` handler when `window.label() == "panel"` (the History and Settings windows keep `window.hide()`; `on_window_event` gives a `Window`, so look up `app.get_webview_window("panel")`). Only hide a panel that is visible, so a second hide does not overwrite the memory with a stale rectangle: in `hide_panel_window`, return early without changing memory when `w.is_visible()` is `Ok(false)`.

- [ ] **Step 6: Apply on show.** In `TauriUi::show_panel`: collect `available_monitors()` as `(Rect, scale_factor)`, the fallback monitor as today (under the mouse, else primary), read `geometry`, call `place`, then `set_size(PhysicalSize::new(r.w, r.h))` and `set_position(PhysicalPosition::new(r.x, r.y))` before `show()` and `set_focus()`. If no monitor can be read, skip positioning and only show (today's failure behaviour). Every opening path (`run_check` and the Replace re-show in `commands.rs`) already goes through `show_panel`; check this with `git grep -n "show_panel\|\"panel\"" src-tauri/src` and route any other show of the panel through it.

- [ ] **Step 7: Run** `npm test` — expected: exit 0.

- [ ] **Step 8: Commit**

```bash
git add src-tauri/src
git commit -m "feat: panel reopens at its last position and size until the app quits"
```

### Task 2: Grab bar, resizing and scrolling content

**Files:**
- Modify: `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`, `src/panel/panel.ts`, `src/panel/panel.css`
- Test: `tests/ui/panel.test.ts`, `tests/ui/packaging.test.ts`

**Interfaces:**
- Consumes: nothing from Task 1 (can be built in parallel with Task 1).
- Produces: `#grab` element (`data-tauri-drag-region`) as the first child of the panel root, followed by `#content` holding today's panel markup.

- [ ] **Step 1: Write the failing tests.** In `tests/ui/panel.test.ts` (reuse the file's existing setup that calls `initPanel` on a root element):

```ts
describe("grab bar and layout", () => {
  it("puts a drag-region grab bar first, and the panel content after it", async () => {
    const root = document.createElement("div");
    await initPanel(root);
    const grab = root.firstElementChild as HTMLElement;
    expect(grab.id).toBe("grab");
    expect(grab.hasAttribute("data-tauri-drag-region")).toBe(true);
    expect(grab.getAttribute("aria-hidden")).toBe("true");
    const content = root.querySelector("#content")!;
    for (const id of ["input", "check", "notice", "loading", "error", "result"]) {
      expect(content.querySelector(`#${id}`)).not.toBeNull();
      expect(grab.querySelector(`#${id}`)).toBeNull();
    }
  });

  it("keeps the grab bar fixed and scrolls the content", () => {
    expect(panelCss).toMatch(/#grab\s*{[^}]*height:\s*20px/);
    expect(panelCss).toMatch(/#content\s*{[^}]*overflow(-y)?:\s*auto/);
    expect(panelCss).toMatch(/#app\s*{[^}]*height:\s*100vh/);
  });
});
```

Adapt the first test to the existing mocks (`vi.mocked(ipc.getSettings).mockResolvedValue(settings)` etc., as the other tests in the file do). Existing tests that query `#input` and friends through `root` keep working because the elements are only nested one level deeper.

In `tests/ui/packaging.test.ts` (read the JSON files with `fs` like the file already does, or `import ... with { type: "json" }`):

```ts
it("makes the panel resizable with a minimum size", () => {
  const conf = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
  const panel = conf.app.windows.find((w: { label: string }) => w.label === "panel");
  expect(panel).toMatchObject({ resizable: true, minWidth: 400, minHeight: 300, width: 640, height: 720, decorations: false });
  const history = conf.app.windows.find((w: { label: string }) => w.label === "history");
  expect(history.minWidth).toBeUndefined();
});

it("allows the panel to be dragged", () => {
  const cap = JSON.parse(readFileSync("src-tauri/capabilities/default.json", "utf8"));
  expect(cap.permissions).toContain("core:window:allow-start-dragging");
});
```

- [ ] **Step 2: Run** `npx vitest run tests/ui/panel.test.ts tests/ui/packaging.test.ts` — expected: the new tests FAIL.

- [ ] **Step 3: Implement.**
  - `tauri.conf.json` panel window: `"resizable": true, "minWidth": 400, "minHeight": 300` (keep the rest).
  - `capabilities/default.json`: `"permissions": ["core:default", "core:window:allow-start-dragging"]`.
  - `panel.ts`: wrap today's markup: `<div id="grab" data-tauri-drag-region aria-hidden="true"><span class="grip" data-tauri-drag-region></span></div><div id="content"> ...today's markup... </div>`.
  - `panel.css`: `body { margin: 0; padding: 0; overflow: hidden; }`, `#app { display: flex; flex-direction: column; height: 100vh; }`, `#grab { flex: none; height: 20px; cursor: grab; background: var(--line); display: flex; align-items: center; justify-content: center; user-select: none; -webkit-user-select: none; }`, `.grip { width: 36px; height: 4px; border-radius: 2px; background: var(--muted); opacity: .6; pointer-events: none; }`, `#content { flex: 1; min-height: 0; overflow-y: auto; padding: 14px; }` (the 14px padding moves from `body` to `#content`). Note `pointer-events: none` on the grip so a press on it lands on `#grab`.

- [ ] **Step 4: Run** `npm test` — expected: exit 0.

- [ ] **Step 5: Check resizing of the undecorated window.** Run `npm run build:ui` and `cargo build --manifest-path src-tauri/Cargo.toml` to make sure the config and capability are accepted (an unknown permission fails the build). If Tauri does not resize an undecorated window on some platform, write it in a decision record; macOS is the platform that must work (SC-001).

- [ ] **Step 6: Commit**

```bash
git add src-tauri/tauri.conf.json src-tauri/capabilities/default.json src/panel tests/ui
git commit -m "feat: panel grab bar, resizable panel with a minimum size"
```

### Task 3: Owner check for the real drag and resize

**Files:**
- Modify: `docs/owner-checks.md`

- [ ] **Step 1:** Add to the Checklist, after check 6:

```markdown
- [ ] **7. Move and resize the panel.** Press the hotkey. Drag the grey bar at
  the top: the panel follows the mouse. Drag inside the text box and over the
  result text: text is selected and the panel does not move. Drag each edge
  and the bottom-right corner: the panel resizes, cannot go below 400 × 300,
  and a long result scrolls with the bar still at the top. Press Esc, press
  the hotkey: same place and size. Repeat with click-outside and Copy (10
  reopenings in all, SC-002). Quit from the tray, start the app, press the
  hotkey: centred at 640 × 720 (SC-003). With a second monitor: move the
  panel there, unplug it, press the hotkey: centred on the remaining screen.
```

- [ ] **Step 2: Run** `npm test` — expected: exit 0.

- [ ] **Step 3: Commit**

```bash
git add docs/owner-checks.md
git commit -m "docs: owner check for moving and resizing the panel"
```

## Parallel marks

- Task 1 and Task 2 touch different files and can run in parallel.
- Task 3 can run any time.

## Spec coverage

- FR-001, FR-002, FR-003, FR-004, FR-005: Task 2. FR-006, FR-007, FR-008, FR-009: Task 1. FR-010: Task 2 test (history has no min size) and Task 1 (only the panel uses `hide_panel_window`).
- Failure handling rows 1–3: Task 1 (`place` tests, unread rectangle not remembered, no monitors → plain show). Row 4: the drag region simply does nothing when not allowed.
- SC-001 to SC-004: Task 3 owner check. SC-005: Tasks 1 and 2 tests, `npm test`.
