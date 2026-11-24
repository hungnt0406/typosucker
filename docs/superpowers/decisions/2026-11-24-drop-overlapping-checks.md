# Drop a check trigger while another check is running

- **Decision** — `trigger_check` runs its capture and panel opening under an
  in-flight flag (`run_exclusive` on a static `AtomicBool` in `hotkey.rs`). A
  trigger that arrives while a check is running is dropped (logged), not
  queued.
- **Context** — Every hotkey press, tray `check` and second-instance `--check`
  spawned its own capture thread. On macOS two overlapping captures corrupt the
  clipboard: capture 2 snapshots the selection text, then reads capture 1's
  restore as its selection, and restores the wrong snapshot last. The reviewer
  traced this through `capture_system`.
- **Options considered** — (1) Drop the second trigger (coalesce). (2) Queue
  it behind a mutex so it runs after the first. (3) Put the lock inside
  `capture_system` only.
- **Reasoning** — A queued check would run after the first one opened the
  panel, so its Cmd+C would go to the panel, not the source app, and replace
  the stored capture with an empty one. Dropping matches what the owner sees:
  a second press during the same half second is a repeat. The flag lives where
  the threads are spawned, so it also covers the panel opening, and it is
  released by a drop guard if the capture panics. No new dependency.
- **Impact** — No clipboard corruption from overlapping triggers. A press
  during the capture window (up to about 300 ms plus panel show) does nothing;
  the owner presses again. The flag is process-wide, which is right: there is
  one clipboard.
- **Next steps** — Reviewer re-reviews. The regression test is
  `a_trigger_during_a_capture_cannot_corrupt_the_clipboard` in `hotkey.rs`.
