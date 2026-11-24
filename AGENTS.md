# Typosucker

## Tests

Run `npm test` from the repo root. It must exit 0.

## Branches

- Each feature request gets one branch, `feature/<slug>`, created from
  GitHub's `dev`. Its spec, plan, records and every task's commits go on it.
- The reviewer reviews each task on that branch and merges nothing. When the
  last task is done, a final review checks the whole feature; on approval
  the reviewer pushes the feature branch and opens a pull request to `dev`.
- The owner merges pull requests on GitHub. To promote, the PM opens a pull
  request from `dev` to `main`; the owner merges it.
- Agents never push `dev` or `main` and never merge into them. Agents
  never commit to `main` or `dev`; the local `dev` and `main` only fast-forward
  to GitHub's. The developer and PM never push. The reviewer's only push is the
  feature branch, in a final review. See
  `docs/superpowers/specs/2026-11-16-feature-branch-flow-design.md`.

## Conventions

- Shell scripts are bash, use `set -u` and `pipefail`, and must run on the
  bash 3.2 that ships with macOS.
- No new dependencies without the owner's approval.
- Secrets (bot tokens, API keys, user IDs) never go in the repo.
- Stay inside the repo. Do not read or write `~/.ssh` or `~/.hermes`. Running `install.sh` is the only time an agent writes under `~/.hermes`, and only the PM does it, after a promotion.
- An agent asked to install Backroom follows `INSTALL.md`. That is the only case where an agent other than the PM may run `install.sh` and write under `~/.hermes` and `~/.config/opencode`.

## Records

Specs go in `docs/superpowers/specs/`, plans in `docs/superpowers/plans/`.

Decisions are one file each, named `YYYY-MM-DD-<slug>.md`:

- `docs/superpowers/decisions/` for choices made without asking (naming,
  structure, small trade-offs).
- `docs/superpowers/need-review/` for anything the owner should look at.

Every decision file has these entries, in this order:

- **Decision** — exactly what was decided.
- **Context** — the situation or problem.
- **Options considered** — the main alternatives.
- **Reasoning** — why this option.
- **Impact** — benefits, risks, cost.
- **Next steps** — what happens next and who does it.

Files in `need-review/` add three more:

- **Why this needs review** — uncertainty, cost, hard to reverse, security or
  data risk, or "approved verbally, logged for re-review".
- **Trade-off** — the core tension.
- **Alternatives — pros & cons** — each alternative's pros and cons.
