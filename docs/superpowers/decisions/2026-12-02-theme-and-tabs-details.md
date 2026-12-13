# Theme and rewrite tabs details

- **Decision** — (1) `vitest.config.ts` now processes every CSS file
  (`css.include: [/\.css/]`, was only `panel.css`), because Vitest returns an
  empty string for `?raw` of a CSS file it does not process, and the theme test
  must read `theme.css`, `settings.css` and `history.css`. (2) The theme test
  also rejects `rgb()`, `rgba()`, `hsl()` and `hsla()`, and `text-shadow`, not
  only hex colours and `box-shadow`/gradients, so the palette rule cannot be
  bypassed by another colour syntax. (3) `#status-bar` is the first child of
  `#content` (not a sibling of it), so the existing layout test (loading is
  inside `#content`, not in the grab bar) stays true; it is `position: sticky`
  so Cancel stays visible while the result scrolls. It has no padding of its
  own, so it collapses to nothing while `#loading` is hidden. (4) All four
  rewrite tabs are always shown. A tab whose rewrite has not arrived is still
  selectable and shows a `.skeleton` in the tab panel; the panel gets the
  `version` class only when it shows a rewrite. Casual is selected first and
  stays selected even if a later rewrite arrives first. (5) The selected tab
  lives in `RenderOptions.tabState` (one object per check, like `copyFeedback`);
  without it, each render starts at Casual. A re-render also puts the keyboard
  focus back on the same tab. (6) Arrow keys wrap around (last to first and
  back); Home and End go to the ends. (7) The `Corrected` and rewrite labels
  inside a `.version` row are `<strong hidden>`: the section label already says
  it, and tests find the row by it. (8) The detected language is a `.tag`
  (`.detected-language`) inside the Original label, showing only the language
  name, no "Detected language:" prefix. (9) `settings.css` and `history.css`
  lose their own colours and `:root` font rules and use tokens; the `.note` is
  restyled here because the amber colour would fail the palette test. Their
  layout is Task 6. (10) The hover highlight of a linked mistake uses an
  outline (`--wrong`) on the mark and `--surface-2` on the row, since the old
  orange `--active-bg` is not in the palette. (11) The shortcut hint is `⌘↩` when
  `navigator.platform` contains "mac", else `Ctrl+↩`.
- **Context** — Task 5 of the streaming plan. The plan gives the palette, the
  class names and the tab behaviour, and leaves these edges open.
- **Options considered** — Showing only the tabs that have arrived (tabs appear
  and shift while streaming). Keeping `vitest.config.ts` as it was and reading
  the CSS with `fs` in the test (works, but the plan says `?raw`). Moving
  `#status-bar` outside `#content` (would change an existing test). Not wrapping
  arrow keys.
- **Reasoning** — Four fixed tabs do not jump while parts arrive. The CSS
  config change is one line. The ARIA tabs pattern wraps arrows by default.
- **Impact** — Vitest now runs all CSS through Vite's pipeline; the tests still
  take under a second. `renderResult` and `renderPartial` signatures are
  unchanged; `RenderOptions` gains one optional field. History's detail shows
  one rewrite at a time, as the panel does.
- **Next steps** — Task 6 gives Settings and History their layout and labels,
  and adds the owner checks (screenshots in light and dark mode, tabs with the
  mouse and keys).
