# All phases

Start with [architecture](docs/ARCHITECTURE.md), git status and targeted searches. Reuse existing work. Inspect relevant sections and dependencies, extending scope for correctness, security or unknown impact. Skip generated trees, unchanged history and duplicate investigations. Avoid redundant agents. Keep reasoning rigorous for concurrency, integrity, security and performance.

- Preserve the [roadmap](docs/ROADMAP.md), compatibility and platforms (Windows x64 MSVC/NSIS, macOS Apple Silicon/DMG). No simulated production features.
- Keep all data local. No telemetry, external AI, remote assets, sensitive logs or automatic uploads. Minimize permissions. Prefer mature maintained libraries over custom algorithms. Review direct and transitive commercial redistribution rights and notices.
- Minimize CPU, RAM, I/O, battery, rerenders and background work. Never block UI or load bulk data into React. Use lazy incremental processing and bounded concurrency, queues and caches. Preserve [budgets](docs/PERFORMANCE_BUDGETS.md) and permanent regression tests. Never relax gates.
- Work in verifiable milestones on a feature branch. Test affected code first, expand on uncertainty. Reuse compatible installs and builds. Run pnpm verify before PRs and pnpm verify:full for native/shared impact. Preserve native and installer checks. Review architecture and performance within scope each phase. Report failures and unrun checks honestly. Never bypass gates.
- Resume from branch and PR. Check HEAD, diff and environment against recorded results before continuing. Record milestone, decisions, files, commands, blockers and next action in the PR for interruptions. Never rely on temporary files.
- Open a detailed PR. No direct main pushes, auto-merge, visibility changes, automatic releases, paid infrastructure or hosted runs without authorization. Verify visibility against [CI policy](docs/CI_COSTS.md). Never commit secrets, logs, user data or installers.

Public PR verification is authorized under [CI policy](docs/CI_COSTS.md) only on eligible standard GitHub hosts. Keep workflows synchronized with review copies. Never publish or upload installers. Remove active workflows and restore private policy before any separately authorized private transition.
