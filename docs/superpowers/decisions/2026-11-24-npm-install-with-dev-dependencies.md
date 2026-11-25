# Installing the locked dev dependencies in the worktree

- **Decision** — The worktree had no `node_modules`; they were installed with `NODE_ENV=development npm ci --include=dev`, and `npm test` was run with `NODE_ENV=development`. Nothing in the repo changed (`package.json` and the lock file are untouched).
- **Context** — The shell has `NODE_ENV=production`, so a plain `npm ci` skipped the dev dependencies (TypeScript, Vitest) and `npm test` failed with `tsc: command not found`.
- **Options considered** — Edit `package.json` or add an `.npmrc` (changes the repo); install globally (outside the repo).
- **Reasoning** — The lock file already lists these packages, so this adds no dependency, and the fix stays in the local environment.
- **Impact** — None on the repo. Anyone running in a shell with `NODE_ENV=production` hits the same thing.
- **Next steps** — None.
