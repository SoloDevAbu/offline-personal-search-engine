# Development

From the root use pnpm dev for Vite or pnpm desktop:dev for Tauri (port 5173). Use cargo test for independent core and storage tests. pnpm lint, pnpm format:check and pnpm typecheck check source quality. Use cargo fmt and pnpm exec prettier --write . before review. pnpm build produces dist. pnpm build:desktop creates the optimized local binary without installers. Rebuild before manual testing after a probe because Cargo shares the executable path. See [testing](TESTING.md).

## Continuing a milestone

Use a meaningful branch commit and the PR body to record the phase, last verified SHA, key files and decisions, validation commands and platform, failures, remaining work and next action. Resume with git status -sb, git log -1 and a focused diff from that SHA. Check toolchain, lockfile and platform changes before reusing prior evidence. Retrieve missing branch commits before reimplementing work. Keep private diagnostics out of Git.

## Public PRs

Use [the public CI policy](CI_COSTS.md). Keep focused development local and consolidate changes before pushing to the feature branch. For shared or platform impact run pnpm verify:full once and compare the resulting report using pnpm perf:compare. Review the three PR checks at the latest SHA and update the PR with failed, blocked and unexecuted work. A first measurement on a new runner class needs review. Never commit it as an approved baseline automatically.
