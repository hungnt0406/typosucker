# dmg build in a headless session, and the offline test run

**Date:** 2026-11-24 (task 9)

## Decision

- Keep `bundle.targets` as `["app", "dmg", "appimage", "deb"]` in one list
  (Tauri skips the Linux targets on macOS and the macOS targets on Linux) and
  `build` = `cargo tauri build`. `build:ui` stays `vite build`. A new Vitest file
  `tests/ui/packaging.test.ts` pins this; `tsconfig.json` gets
  `resolveJsonModule` so that file type-checks.
- The README tells readers to run `CI=true npm run build` when the `.dmg` step
  fails with `AppleEvent timed out`.
- The "no network" run of `npm test` uses a dead proxy **plus**
  `NO_PROXY=127.0.0.1,localhost,::1`.

## Context

Plan task 9 step 3: `npm run build` must make the unsigned `.app`. In this
agent session `npm run build` makes `Typosucker.app` and then `bundle_dmg.sh`
fails: its AppleScript asks Finder to lay out the window and Finder does not
answer (`-1712`). Tauri's bundler skips that step when `CI` is set; with
`CI=true` both `Typosucker.app` and `Typosucker_0.1.0_aarch64.dmg` are built.
Step 2 asks for `npm test` with `HTTP_PROXY`/`HTTPS_PROXY` at a dead port. With
only that, 7 `commands::tests` fail: `reqwest` sends the loopback calls to the
`wiremock` server through the dead proxy too.

## Options considered

1. Drop `dmg` from the targets so `npm run build` never touches Finder.
2. Keep `dmg` and document `CI=true` (chosen).
3. Make the AI client bypass proxies for loopback.
4. Run the offline test without `NO_PROXY`.

## Reasoning

The plan and spec FR-001 name `dmg` as a macOS bundle, so dropping it changes
scope. The failure is the Finder layout step in a headless session, not the
build; an interactive Mac builds it as is. Option 3 changes product behaviour
(who may use a proxy to reach a local CLIProxyAPI) and is not part of this task.
`NO_PROXY` for loopback is the standard way to say "the network is down but
this machine works" and still proves that no test leaves the machine: any
non-loopback request would go to the dead proxy and fail.

## Impact

`npm test` passes offline: 109 Rust unit tests, 15 integration tests, 93 Vitest
tests, type check clean. Users with `HTTP_PROXY` set and a localhost endpoint
need `NO_PROXY=localhost,127.0.0.1` for the app too (reqwest's proxy
behaviour); the README says so in one line.

## Next steps

Owner: decide whether the AI client should bypass proxies for loopback
(option 3); it would be a small follow-up task. Nothing else is needed.
