# Movable and resizable panel: design

**Date:** 2026-11-24
**Status:** Draft, awaiting review

## Summary

The pop-up panel that opens on the hotkey is fixed today: it has no title
bar, cannot be resized, and is centred on the screen on every press. This
feature adds a thin grab bar at the top of the panel to drag it by, lets the
owner resize it from any edge or corner, and makes the panel open where it
was last left, at its last size, until the app quits. After a restart it opens
centred at the default size, as now.

## User stories

### 1. Move the panel (P1)

The owner drags the panel by a thin bar across its top to put it somewhere
else on the screen, for example beside the text being checked.

**Independent test:** open the panel with the hotkey, drag the grab bar, and
see the panel follow the mouse and stay where it is dropped.

**Acceptance scenarios**

1. **Given** the panel is open, **when** the owner drags the grab bar,
   **then** the panel moves with the mouse and stays where it is released.
2. **Given** the panel is open, **when** the owner presses the mouse on the
   text box, a button or the result text and drags, **then** the panel does
   not move (text is selected or the control works as before).
3. **Given** a check is running, **when** the owner drags the grab bar,
   **then** the panel moves, stays open, and the check carries on.

### 2. Resize the panel (P1)

The owner makes the panel bigger to read a long result, or smaller to keep
it out of the way.

**Independent test:** open the panel, drag its right edge and its
bottom-right corner, and see the panel change size and its content reflow.

**Acceptance scenarios**

1. **Given** the panel is open, **when** the owner drags any edge or corner,
   **then** the panel resizes and its content fills the new size.
2. **Given** the panel is open, **when** the owner drags it smaller than the
   minimum size, **then** it stops at the minimum size.
3. **Given** a result longer than the panel, **when** the panel is made
   smaller, **then** the result scrolls inside the panel and the grab bar
   stays visible at the top.

### 3. Open where it was left (P1)

The panel opens at the place and size the owner last gave it, for as long
as the app keeps running.

**Independent test:** move and resize the panel, close it (Esc, click
outside, Copy or Replace), press the hotkey again, and see it open at the same
place and size. Quit and reopen the app, press the hotkey, and see it centred
at the default size.

**Acceptance scenarios**

1. **Given** the owner moved or resized the panel and it was hidden, **when**
   the hotkey is pressed again, **then** the panel opens at the same place and
   size.
2. **Given** the panel was never moved or resized since the app started,
   **when** the hotkey is pressed, **then** the panel opens centred on the
   monitor under the mouse at 640 × 720, as it does today.
3. **Given** the owner moved or resized the panel, **when** the app is quit
   and started again and the hotkey is pressed, **then** the panel opens
   centred at 640 × 720.
4. **Given** the panel was left on a monitor that has since been unplugged
   (or the screen layout changed so the panel's grab bar would be off every
   screen), **when** the hotkey is pressed, **then** the panel opens centred on
   the monitor under the mouse at 640 × 720.
5. **Given** the panel opens again after Replace fails (the existing
   "bring the panel back with a notice" path), **then** it opens at the
   remembered place and size too.

## Requirements

- **FR-001** The panel must show a grab bar across its full width at the
  top, about 20 px high, visibly different from the content (a subtle bar
  with a small grip mark), and the panel must move when the owner drags it.
- **FR-002** Only the grab bar moves the panel. Pressing and dragging
  anywhere else must keep today's behaviour (typing, selecting text, clicking
  buttons, hovering mistakes).
- **FR-003** The panel must be resizable from all four edges and all four
  corners.
- **FR-004** The panel must have a minimum size of 400 × 300. It has no
  maximum beyond what the screen allows.
- **FR-005** The panel's content must fill the panel at any size. The grab
  bar stays fixed at the top; when content is taller than the panel, the
  content area scrolls.
- **FR-006** When the panel is hidden, the app must remember its position
  and size in memory (not on disk).
- **FR-007** On every opening (hotkey, `--check`, tray "Check text", and the
  re-show after a failed Replace), if a remembered position and size exist
  and the grab bar would be at least partly on a connected monitor, the panel
  must open at that position and size. Otherwise it opens centred on the
  monitor under the mouse (else the primary monitor) at 640 × 720, as today.
- **FR-008** Nothing about the panel's position or size is written to the
  settings file or anywhere else on disk; a restart always starts from the
  default.
- **FR-009** Moving or resizing the panel must not hide it. Hide-on-blur,
  Esc, Copy and Replace keep working as today.
- **FR-010** The History and Settings windows are unchanged.

## Failure handling

| Failure | Result |
|---|---|
| The remembered place is off every connected screen (monitor unplugged, resolution changed) | The panel opens centred on the monitor under the mouse at 640 × 720, and the stale memory is replaced the next time the panel is hidden. |
| The remembered size is bigger than the monitor the panel opens on | The panel opens at the remembered position, shrunk to fit that monitor (never below the minimum size). |
| The window system refuses to report or set the position or size | The panel opens as it does today (centred, default size); no error is shown. |
| The drag or resize cannot start (the platform does not allow it) | The panel stays where it is and keeps working; no error is shown. |

## Success criteria

- **SC-001** On macOS, the owner can drag the panel by its grab bar to any
  place on the screen and resize it from every edge and corner.
- **SC-002** After moving and resizing, 10 hide-and-reopen cycles in a row
  (Esc, click outside, Copy) all open the panel at the same place and size.
- **SC-003** After quitting and restarting the app, the first panel opening
  is centred at 640 × 720.
- **SC-004** Selecting text in the result and in the text box never moves the
  panel.
- **SC-005** `npm test` exits 0, and the new placement rules (remembered vs
  centred, off-screen fallback, shrink-to-fit) are covered by unit tests.

## Assumptions

- The grab bar is empty apart from a small grip mark; it has no title and no
  buttons (closing stays on Esc and click-outside, as today).
- Dragging the panel to another monitor is allowed; it then opens on that
  monitor, at the remembered place, even if the mouse is on another monitor
  when the hotkey is pressed. Only the never-moved panel follows the mouse's
  monitor.
- "Remembered" means the last position and size when the panel was hidden.
  Moving the panel and then quitting the app without hiding it remembers
  nothing, which is the same as the restart case anyway.
- The minimum size 400 × 300 keeps the text box, the Check button and a few
  result lines visible.
- Drop shadow, rounded corners and transparency stay as they are.
- The change is checked by unit tests for the placement logic and by owner
  checks on the Mac for the real drag and resize (added to
  `docs/owner-checks.md`), because agent runs cannot drive a real window.
- No new dependencies: the window toolkit already in use supports drag
  regions, resizing and minimum sizes; only the panel's window permissions
  may need the start-dragging permission added.

## Out of scope

- Saving position and size across restarts (the owner chose in-memory only).
- A reset button or menu item to put the panel back in the centre (restart
  the app instead).
- Moving or resizing with the keyboard.
- Snapping, docking, or remembering a separate place per monitor.
- Any change to the History or Settings windows.
