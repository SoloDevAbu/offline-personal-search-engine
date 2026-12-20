# CI policy and cost planning

The Phase 0.1 audit found a **private** repository. GitHub reported zero registered workflows, runs, artifacts and active caches (0 bytes). Main was reported unprotected. Detailed protection and ruleset endpoints returned 403. Account billing, remaining shared allowance, historical storage and Codex metering were unavailable.

## Current policy

Run [local validation](TESTING.md) on the development host or Codex Cloud. Ordinary PRs, full validation, native packaging and candidate checks consume **zero GitHub-hosted minutes and zero Actions storage** under this policy, even with the account allowance exhausted. No additional services are required. Local build caches are separate from Actions storage. No hosted work is authorized.

pnpm policy rejects all active workflow YAML, including manual-only files. This local guard cannot prevent a remote run after a push. Owners can disable Actions for the repository under Settings → Actions → General. The account owner can review Billing and licensing → Budgets and alerts for Actions, enable spending alerts and select stop-usage where supported. Check the account's other repositories and existing budgets before changing anything. Alerts by themselves do not cap charges.

## Future authorization only

Both templates in ci-templates are inactive. Before enabling either, recheck visibility, branch rules, runner labels, pinned action commits and current eligibility. Obtain approval, change the blanket ban and its tests to permit only reviewed workflow contents, then install only the approved template. Verify triggers and required check names before changing any branch rules. Keep all existing required checks and vulnerability scans.

- Public development, if explicitly authorized, uses public-pr.yml on eligible standard runners. Every PR revision receives stable checks including docs and shared changes. Cancel superseded runs for that PR only. Linux runs complete validation including offline isolation. Windows x64 and macOS ARM64 run independent integration, optimized native and performance checks. No push duplicate, signing, write token, privileged PR trigger or PR uploads. Never treat untrusted output as a release input.
- Before switching to private operation, coordinate required check replacements, remove automatic triggers and reinstate the private guard. A visibility condition alone cannot stop all untrusted workflow edits. Keep private validation local. If separately authorized, manual.yml dispatches trusted default-branch jobs for validation or packaging on selected hosts. Candidate mode verifies both platforms, then packages and smoke-tests each installer. No publishing or release cancellation. Review runner logs for failures. Installer retention is one day and candidate JSON evidence seven days. Do not upload screenshots or broad working directories.
- No remote build cache is configured. If justified later, isolate trust domains, repositories, OS/arch, target, toolchain, SDK, package manager, lockfile, features, profile and build flags. Never restore PR binaries into trusted jobs. Measure hits and storage before expanding caches.

## Estimation

See GitHub's [Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions) and [runner pricing](https://docs.github.com/en/billing/reference/actions-runner-pricing). Standard public compute is generally free when eligible. Verify the plan and current rate card. Private compute draws on shared account resources. Artifact and cache usage accrue separately by hour. No hosted durations or installer sizes were available for a credible forecast.

For each OS and stage (PR, full, package, candidate), enter expected monthly runs × jobs per run × billable duration per job × current rate. Sum across platforms including retries, then apply the account's actual remaining allowances. Count candidate jobs once including their package time. Estimate artifact GB-hours as outputs × GB per output × retained hours. Sum hourly cache peaks separately. Reconcile with billing reports before enabling more jobs. Local timings do not predict hosted billing or model consumption.
