# Panel streaming render details

- **Decision** — (1) `renderResult` and `renderPartial` share one private
  builder; a flag says whether the answer is final (no placeholders). (2) The
  panel re-renders the whole `#result` on every part; it does not patch the
  DOM. So a "Copied" label, a hover highlight and the scroll offset of
  `#result` are not carried over a re-render; `#content` (the scroller) keeps
  its own scroll position. The "keep the selected rewrite tab" rule has
  nothing to keep yet: tabs arrive in Task 5. (3) The first placeholder render
  happens after Settings has loaded (it needs the explanation languages), not
  at the click. (4) When a check stops (Cancel, Replace, an error) and at
  least one part was shown, the parts stay and only the `.skeleton` nodes are
  removed. If no part was shown, `#result` is cleared. (5) Replace calls
  `cancel()` first only when a check is running. (6) A minimal `.skeleton` rule
  (grey bar, slow pulse) goes in `panel.css` so the placeholders are visible
  now; Task 5 restyles it with the tokens. (7) The detected-language line
  shows only once the language part has arrived. (8) The Mistakes placeholder
  stays under the mistakes shown so far until `corrected` arrives; Rewrites
  keep one placeholder until all four have arrived.
- **Context** — Task 4 of the streaming plan. The plan allows re-rendering the
  whole container and leaves these edges open.
- **Options considered** — Patching the DOM per part (more code, keeps
  Copied/hover state; not needed while parts are infrequent). Showing the
  skeleton at click time (needs a second render once Settings loads). Keeping
  skeletons after Cancel (looks stuck). Always calling `cancelCheck` on Replace
  (a harmless extra call, but it would break the "cancelled nothing" case in
  tests and add noise).
- **Reasoning** — Smallest code that meets FR-011 and FR-012 and the plan's
  behaviour list. About 14 parts arrive per check, so full re-renders are
  cheap.
- **Impact** — A user who presses Copy and then sees another part arrive within
  2 s will see the label go back to "Copy" early. No interface change: the
  plan's `PartialResult`, `emptyPartial`, `applyPart`, `renderPartial` and
  `renderResult` are as written.
- **Next steps** — Task 5 restyles `.skeleton`, adds tabs and must keep the
  selected tab across re-renders (the plan's rule, now live).
