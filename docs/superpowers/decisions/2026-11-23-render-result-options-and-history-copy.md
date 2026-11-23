# renderResult options and the History Copy button

- **Decision** — In `src/panel/render.ts`, `onCopy` and `onReplace` are optional in `RenderOptions` (`allowReplace` is required). The minimal `renderResult` shows the detected language, the mistakes (wrong → fix, category, each explanation) and the corrected text plus the four styles, each with a `Copy` button (class `copy`) and, only when `allowReplace` is true, a `Replace` button (class `replace`). It builds DOM with `textContent`, never `innerHTML`, because the text comes from a model. The History window calls it with `{ allowReplace: false }` and no `onCopy`, so its Copy buttons do nothing yet.
- **Context** — The plan's History call is `renderResult(container, result, { allowReplace: false })`, while Task 7's signature lists `onCopy` and `onReplace` as required. The `copy_text` command is Task 8's, and Task 8 step 3 wires the History window's Copy.
- **Options considered** — Make the callbacks required and pass no-op functions from History; call `navigator.clipboard` from the History window; add the `copy_text` command now.
- **Reasoning** — Optional callbacks match both call sites and stay compatible with Task 7's fuller signature. The clipboard command belongs to Task 8, so adding it here would reach into that task's scope.
- **Impact** — Until Task 8, Copy in the History detail view is visible but inert. Task 7 may tighten the options type when it replaces the body.
- **Next steps** — Task 8 passes `onCopy` (via `copy_text`) from `history.ts` and the panel.
