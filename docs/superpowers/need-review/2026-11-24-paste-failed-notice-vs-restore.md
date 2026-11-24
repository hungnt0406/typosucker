# A failed key send restores the clipboard, but the notice says the text is on it

- **Decision** — Followed Task 10 as written: when `keys.paste()` fails,
  `replace` restores the clipboard snapshot at once (no 300 ms wait) and
  returns `PasteFailed`. The `PasteFailed` text and the failure-table row were
  not changed.
- **Context** — The spec's failure table says: "Replace fails (source app
  closed): Version stays on the clipboard; panel message 'Could not paste; the
  text is on your clipboard'". `errors.ts` shows exactly that text for
  `PasteFailed`. There are now two causes of `PasteFailed`: focus fails (the
  text stays on the clipboard, the notice is true) and the key send fails (the
  clipboard is restored, so the text is not on it and the notice is wrong).
- **Options considered** — (a) Keep the plan: restore on a failed paste, same
  notice. (b) On a failed paste leave the version on the clipboard, as for a
  failed focus (contradicts Task 10 step 1 test 3). (c) Add a new error or a
  second notice text for a failed key send (changes the `AppError` variants
  and the spec's text: not allowed without the owner).
- **Reasoning** — Task 10 is owner-approved and states the restore and test 3
  explicitly, so (a) was done. (b) and (c) change approved text or interfaces.
- **Impact** — After a failed key send the owner sees "the text is on your
  clipboard" but it holds the old content, so a manual paste gives the wrong
  text. This needs a failed key send, which normally means the Accessibility
  permission or enigo failed after the check passed; it is rare.
- **Next steps** — Owner decides between (a), (b) and (c). If (b) or (c), the
  PM adds a task; the change is a few lines in `replace.rs` (and `errors.ts`
  for (c)).
- **Why this needs review** — The plan and the spec disagree about what the
  clipboard holds after a failed paste, and the user-visible message can be
  false.
- **Trade-off** — Never lose the owner's clipboard (SC-002) against telling
  the truth about where the new text is (the failure table).
- **Alternatives — pros & cons**
  - (a) Restore, same notice. Pro: matches Task 10; clipboard never lost. Con:
    the notice can be wrong.
  - (b) Keep the version on the clipboard. Pro: the notice is true, the owner
    can paste by hand. Con: the owner's old clipboard is lost, against
    SC-002 and Task 10.
  - (c) Restore and show a different notice ("Could not paste"). Pro: both
    true and safe. Con: new error variant or text, so a spec and interface
    change.
