# Public CI and cost control

GitHub reported this repository public, with main as its default branch, before Phase 1.2 activation. The owner authorized public standard GitHub-hosted verification. No branch rules, visibility, billing or account settings changed. Settings access is separate from read access to runs. Confirm current eligibility and runner images before changing this arrangement.

## Allowed compute

GitHub's [standard runner table](https://github.com/github/docs/blob/main/data/reusables/actions/supported-github-runners.md) lists these public jobs as free and unlimited. See [runner reference](https://docs.github.com/en/actions/reference/runners/github-hosted-runners) and [Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions).

| Standard label | Target                   |  CPU |   RAM |   SSD |
| -------------- | ------------------------ | ---: | ----: | ----: |
| ubuntu-24.04   | x86_64-unknown-linux-gnu |    4 | 16 GB | 14 GB |
| windows-2025   | x86_64-pc-windows-msvc   |    4 | 16 GB | 14 GB |
| macos-15       | aarch64-apple-darwin     | 3 M1 |  7 GB | 14 GB |

Only these exact labels are authorized. Check runner kind, OS, architecture, Node, Rust and native SDKs on the host. Reject translation. No larger runner, group, paid service, shared build cache, release, update, signing input or artifact upload. Installer files and synthetic data die with the VM. Report only reviewed aggregate evidence. Actions logs and summaries are public. No personal data, screenshots or secrets.

## Execution

- Public verification runs once per opened, reopened, ready or synchronized PR, with independent verify (ubuntu-24.04), verify (windows-2025) and verify (macos-15) checks. Cancel superseded revisions per PR. No push or scheduled runs. Jobs have a 60-minute ceiling. An unrelated platform failure preserves the other results.
- Compare the test merge with its verified base. Only README.md and Markdown under docs receive lightweight checks. Run full validation on everything else, including unknown changes. Only isolated frontend or browser checks can skip installers during full PR validation. The Phase 1.2 branch and a full-acceptance label force all checks on each revision.
- Once manual.yml reaches main, trusted default-branch dispatch supports windows, macos, both or acceptance. Select package to include the installers. Acceptance always covers all three hosts and both installers. Production releases require independent authorization, builds and review.
- PR jobs have only contents read, checkout without stored credentials and SHA-pinned actions. Never feed PR output to privileged jobs. Keep external contributor review controls enabled. Review workflow changes, action sources, dependency scripts and policy together. Match the review copies in docs/ci-templates exactly. Run pnpm policy, pnpm test:infra and actionlint on both sets. Repository tests and job conditions cannot keep an untrusted workflow edit from running before validation.
- No cache restoration from untrusted contexts. Any future cache proposal needs measured benefit and isolation by trust, repository, OS, architecture, target, SDK, lockfiles, Node, pnpm, Rust, profile, features and flags. Use actual runs × summed job minutes × current rates for cost planning. Account for retries, remaining shared limits and hourly storage separately. Local tool caches consume no Actions storage.

## Before a private transition

1. Obtain separate owner authorization. Inventory required checks and protection rules. Verify local replacements using pnpm verify, pnpm verify:full, pnpm perf:compare and disposable native [packaging](PACKAGING.md). Coordinate branch protection so reviews and required validation continue.
2. Disable Actions in repository settings, drain outstanding runs and remove both active workflow files on a reviewed branch. Set .github/ci-mode to private. Keep review copies. Run pnpm policy and pnpm test:infra with CI_VISIBILITY=private. A missing mode defaults to private. Any active workflow, including manual-only, must fail this check.
3. Review organization policies, fork approvals, usage, account spending limits, remaining minutes, budgets and stop-usage controls. Alerts alone do not cap charges. Confirm the transition landed on main and review other active branches before changing visibility. The public-only job guard alone is insufficient.
4. Keep private validation local. To restore public CI later, reverify actual public visibility, eligibility, action pins and approval. Restore only the two reviewed files and public mode, verify protections and check actual PR runs.

## Main branch merge rules

[Reviewed ruleset](main-ruleset.json) requires a PR, resolved review discussions, an up-to-date test merge and all three existing checks from GitHub Actions (app 15368). No bypass actors. No new workflows or paid compute. It leaves mandatory approval count at zero for the single-maintainer repository. Arrange independent review of sensitive changes before distribution. Never treat a cancelled runner allocation as success. Retry only the affected jobs.

The JSON and infrastructure test check the intended configuration. Only a repository administrator with ruleset write permission can enable it. Inspect existing rules first to avoid duplicates. On the public repository, if missing, import the JSON under **Settings → Rules → Rulesets** or run the following from a reviewed checkout using the administrator’s own GitHub CLI session.

```sh
gh api --method POST repos/SoloDevAbu/offline-personal-search-engine/rulesets --input docs/main-ruleset.json
```

Read back the effective rules with the following command. Confirm a pull request rule and all three required checks with the expected app ID, then inspect the saved ruleset for enforcement and bypass settings. Do not grant the public PR workflow administration access.

```sh
gh api repos/SoloDevAbu/offline-personal-search-engine/rules/branches/main
```

Before retiring public workflows for an authorized private transition, replace their required checks with the reviewed alternative in coordination with the owner to avoid a permanently blocked branch.
