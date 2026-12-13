# "Copied" feedback survives re-renders

- **Decision** — The Copy button's "Copied" state is kept outside the DOM, in a
  `CopyFeedback` map (one entry per version: `corrected`, `casual`, `elegant`,
  `fun`, `professional`) holding the copied text, the time "Copied" ends and
  the newest button. `render.ts` exports the type and `RenderOptions` gets one
  optional field, `copyFeedback`. `panel.ts` creates a new map for every
  check and passes it to every `renderPartial` and the final `renderResult`.
  A rebuilt button shows "Copied" for the time that is left (it does not
  restart the 2 s). The entry is dropped when the version's text differs, and
  a new check has a new map. A copy that finishes after a part re-rendered the
  button marks the new button. When the field is absent (History) each render
  has its own map, so History behaves as before.
- **Context** — Review finding: every streamed part re-renders `#result`, so a
  successful Copy went back to "Copy" at once. FR-030 (grammar coach FR-030)
  requires "Copied" for 2 s. The earlier decision accepted the loss; a decision
  record does not waive the requirement.
- **Options considered** — Patch the DOM per part instead of rebuilding
  (much more code, touches every section). Keep the state in a module-level
  `WeakMap` keyed by container (no interface change, but a new check on the
  same container needs an implicit reset). A per-check map passed in options
  (chosen).
- **Reasoning** — The panel already rebuilds everything, so the state has to
  live outside the nodes. An explicit per-check map makes "not kept for a new
  check" obvious. The optional field is backward compatible: `renderResult`,
  `renderPartial` and the plan's other signatures are unchanged.
- **Impact** — Small addition to `RenderOptions` (optional). Tests cover: parts
  arriving during the 2 s, the final render, the exact 2 s end (fake time), a
  different text, a new check, and a copy that resolves after a re-render.
  Task 5 (tabs) must keep passing `copyFeedback` through if it changes how
  versions are built; the keys are the version names.
- **Next steps** — Reviewer re-checks the finding. Task 5 keeps the keys.
