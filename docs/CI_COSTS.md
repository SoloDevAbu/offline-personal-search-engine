# Zero automatic Actions minutes

This private repository shares the account allowance. No active workflows exist. Run pnpm verify and pnpm verify:full in Codex Cloud or locally, even with zero Actions minutes remaining. See [setup](ENVIRONMENT_SETUP.md). Build with pnpm package:windows or pnpm package:macos on matching hardware. No runner, release or remote artifact service is required.

pnpm policy rejects every workflow YAML under .github/workflows and flags risky directives. This is a pre-push review guard. A local script cannot stop a pushed workflow from running or control account billing. Owners can disable Actions per repository and review Billing and licensing budgets, alerts and stop-usage options for Actions and artifact storage. Check current plan behavior before relying on limits.

Only after authorization, review the policy in a dedicated PR, pin reviewed action revisions, confirm standard runner architectures and current rates, and enable the dispatch template on the default branch. Estimate each selected job by rounding duration up to whole minutes and applying current operating-system rates or allowance multipliers. Add storage costs and sum both jobs when selected. Each job times out at 35 minutes. Review remaining shared allowance before dispatch. The inactive template retains installers for one day and never publishes a release.
