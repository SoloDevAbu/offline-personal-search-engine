# Desktop visual review

The same synthetic spring campaign files and query appear in the [Phase 18 window](before.png) and the updated [light](light.png) and [dark](dark.png) windows. The search field takes priority. Filters stay in a single strip until more options are requested. File types have distinct folded labels. The selected file, its contents and its actions line up across the workspace.

![Smart results and document preview](light.png)

## Workflows

| Task                    | Screens                                                                                                                 |
| ----------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| Start a library         | [Onboarding](onboarding.png)                                                                                            |
| Search and refine       | [Advanced filters](advanced.png) · [Visual results](visual.png)                                                         |
| Search from another app | [Ready](launcher-empty.png) · [Light](launcher-light.png) · [Dark](launcher-dark.png) · [Actions](launcher-actions.png) |
| Manage the app          | [Appearance](settings.png) · [Privacy](privacy.png) · [Storage](storage.png) · [License](license.png)                   |

![Floating search](launcher-dark.png)

## Evidence and boundaries

Chromium rendered both production frontend builds at 1240 × 800, with a separate 690-pixel-wide launcher sized to its contents. The local test bridge used the accessibility suite’s synthetic library, document passages and license status. Visual results use the original mock interfaces from fixtures/visual, numbers 0 through 6. The captures illustrate layout only. Times, counts, status and sample paths in the test bridge are fixture values. Native verification and performance measurements run separately.

Review at 840 × 620 and 360 × 480 with enlarged text informed the navigation rail, stacked controls and section positioning. For the next visual review, exercise keyboard navigation, long paths, compact density, a contrast override, theme changes and focus in the launcher menu. Keep screenshots outside the installed frontend. Use only synthetic content.
