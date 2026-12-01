# No placeholder when a stopped check's rewrite tab is opened

- **Decision** — `RenderOptions` gains one more optional field,
  `stopped?: () => boolean`. The rewrite tabs read it on every tab switch: if
  the rewrite has not arrived and the check has stopped, the tab panel is empty
  instead of showing a `.skeleton`. `panel.ts` keeps one `stopped` flag: `run`
  sets it to false, `settle()` (error, timeout, Cancel) sets it to true. Rewrites
  that did arrive stay selectable and show as before.
- **Context** — Review of Task 5: after a timeout or Cancel, `settle()` removed
  the skeletons, but clicking a tab whose rewrite never arrived created a new
  animated skeleton, a false loading state (Task 4 contract: skeletons are
  removed when the stream fails).
- **Options considered** — Re-rendering the partial with `done = true` in
  `settle()` (would also print "No mistakes found" when none were received);
  a CSS class on `#result` that hides `.skeleton` (hides the node but leaves a
  hidden placeholder in the DOM); a boolean in `RenderOptions` (stale after the
  render, because the tab handlers live on after `settle()`).
- **Reasoning** — A getter is read at click time, so it sees the state after
  the render. It is optional with a default of "running", so `renderResult`,
  History and existing callers are unchanged.
- **Impact** — Small: one optional option, two lines in `panel.ts`. A missing
  rewrite after a stop shows an empty tab panel (no extra text added; the error
  box already says why).
- **Next steps** — None. The reviewer checks the three new tests in
  `tests/ui/panel.test.ts` ("switching to a rewrite that never arrived").
