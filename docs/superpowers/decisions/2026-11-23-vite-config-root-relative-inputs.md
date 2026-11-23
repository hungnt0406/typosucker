# Vite config: root-relative Rollup inputs

- **Decision** — In `vite.config.ts`, the Rollup inputs are the plain strings
  `"index.html"`, `"history.html"` and `"settings.html"`. The `node:path`
  import and `__dirname` are removed. `package.json` gets a `typecheck` script
  (`tsc --noEmit`) that runs first in `npm test`.
- **Context** — `tsc --noEmit` exited 2 on `vite.config.ts`: no type
  declarations for `node:path` or `__dirname`. Task 1 follow-up forbids adding
  a dependency, so `@types/node` is out.
- **Options considered** — (a) add `@types/node` (needs owner approval);
  (b) `new URL("index.html", import.meta.url)` with `fileURLToPath` (still
  needs `node:url` types); (c) drop `vite.config.ts` from the tsconfig
  `include` (hides the problem); (d) root-relative paths.
- **Reasoning** — Vite resolves Rollup inputs relative to the project root, so
  (d) needs no Node API and no new dependency, and keeps the config
  type-checked.
- **Impact** — Smaller config. `npm run build:ui` still emits
  `dist/index.html`, `dist/history.html` and `dist/settings.html`. Risk: the
  paths assume Vite is run from the repo root, which `npm run` scripts do.
- **Next steps** — None.
