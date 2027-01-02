# Validation

1. **Targeted development.** For UI use pnpm typecheck and pnpm exec vitest run src/app/App.test.tsx. For core use cargo check --locked -p search-core and cargo test --locked -p search-core. For storage add cargo test --locked -p storage. For IPC include UI, workspace and pnpm test:native. Expand for shared changes or uncertain dependencies.
2. **Routine PR.** pnpm verify checks workflow policy, infrastructure tests, CSP and permissions, ESLint, Prettier, strict TypeScript, Vitest, rustfmt, Clippy, all workspace units and integrations (including real WAL/FTS5 persistence), Vite and smoke budgets plus the quick search workload.
3. **Full acceptance.** pnpm verify:full replaces the routine command for shared or native impact. One optimized desktop build supplies production assets for Playwright and size measurement. One full benchmark includes all smoke checks plus four real native launches, each requiring IPC, storage, visible window and clean exit. The first captures a screenshot on Linux. A separate feature run covers real indexing and search through React, then the search suite measures all five tiers. The browser readiness test uses no IPC and checks offline controls and external requests. Accessibility tests inject synthetic IPC fixtures. Vitest mocks IPC. For standalone browser checks build before pnpm test:e2e.
4. **Release.** Require full validation on supported hosts, dependency and security review, baseline comparisons and [installer checks](PACKAGING.md). Independent authorized CI must still run its required checks.

Both verification commands return nonzero for failed or blocked steps. Inspect reports/validation.json for per-step times and exit codes. Review benchmark JSON separately for advisory target misses. Preserve stderr and the exit code when saving logs. Classify application, configuration, tool, infrastructure and platform failures, fix the cause and rerun affected gates. Never reuse old reports as fresh evidence.

Linux probes use Xvfb without DISPLAY. Set OFFLINE_PROBE=1 with bubblewrap for network isolation (automatic with WEBKIT_OVERLAY). On hosted Ubuntu where bubblewrap cannot allocate a user namespace, systemd runs the probe as the runner user with PrivateNetwork and NoNewPrivileges. There is no connected fallback. A strict offline run on other platforms requires isolated networking. Proxy settings alone do not prove isolation. Linux captures only the application. Use CAPTURE_TEST_DESKTOP=1 only on a clean dedicated Windows or macOS desktop for full-screen capture. Never upload unreviewed images.

Run actionlint .github/workflows/\*.yml docs/ci-templates/\*.yml after template changes. pnpm test:infra checks parsed triggers, permissions, concurrency, public runner allowlists, private-mode rejection and desktop policy. Static checks cannot establish runner behavior.

The native feature run injects a temporary root only in the probe build. It exercises the real index, channel, query and inspector, bypassing the interactive picker. Screenshots in reports are local. Check privacy before sharing. Verify the real picker, clipboard and external applications separately on target hosts. Rust tests generate temporary paths and include Unix permission and symlink checks, Linux non-UTF-8 checks.

Full validation includes the supplementary [desktop and sustained search profiles](BENCHMARKS.md). Check reports/desktop.json alongside the four-launch measurements. Tests compare optimized and general query results across commits, interrupt real batched writes, verify read-time replacement, and check delayed cancellations and selection retention. Exercise Windows junction and cloud-provider behavior on matching hosts. A synthetic placeholder filename test cannot establish real provider behavior.

[Public CI](CI_COSTS.md) checks native SDKs before full validation. Keep browser, IPC probe, production executable and installed application outcomes separate. The production gate inspects every built JS file and the optimized binary for probe markers. The probe-only profile runs against 1,200 generated files and verifies a restart including settings. It also exercises live IPC, type filters, synthetic key events, scrolling, selection, pause and cancel. Browser mocks cannot establish platform behavior. A headless display may lack window management. Only count minimization where the OS confirms it.

Verify volume-dependent filename aliases, long paths, rapid replacement and stale action denial on each native host. Windows adds a junction, exclusive lock, denied traversal ACL and read-only directory attribute tests. The attribute alone does not enforce an ACL. macOS APFS requires valid UTF-8 names. Use disposable test directories for denied traversal, never protected personal folders. Disconnected storage is approximated by moving a root. iCloud and OneDrive hydration require separate provider tests.

On disposable Windows and Apple jobs only, OS_INTERACTIONS=1 enables a separate post-measurement process. It requests copy of a generated text path through the inspector and checks the system clipboard without logging it. It submits authorized reveal and open requests for that same generated file. Successful request submission alone does not prove the resulting Explorer, Finder or editor selection. A separate Windows process tests cancellation of the native folder dialog by process ID and window title or dialog class using UI Automation. If unavailable, record the blocked interaction. No automation permission is granted by the harness. macOS picker control remains manual.

## Live changes

Run `cargo test --locked -p search-core --lib --test live` during development. Synthetic event tests cover reordering, unpaired renames, coalescing, deadlines, overflow and epoch retirement. Temporary real directories exercise native creation, text invalidation with restored timestamps, atomic replacement, subtree moves and deletion, overlapping owners, recovery during scans, pause, reboot, inaccessible roots and teardown. Assertions wait for observable search and database state with deadlines. The Unix permission case runs where permissions are enforced. The Windows case creates a junction. Linux also checks registration count. The standard PR matrix runs these tests with inotify, ReadDirectoryChangesW and Apple Silicon FSEvents.

Full validation also exercises desktop controls through the instrumented release and checks ten search, edit and deletion cycles through the real channel. See [benchmarks](BENCHMARKS.md) for resource sampling. No public test artifact uploads are needed.

## Advanced search

Run `cargo test --locked -p storage --lib --test advanced` for grammar limits, injection-like literals, local dates, metadata, scopes, correction bounds, BM25, and real FTS5 result sets. On Unix, run the calendar fixture with `TZ=America/New_York` for the spring DST transition. The fixture calculates expected matches independently and compares consecutive pages, including duplicate hits across fields. The existing index suite checks accelerated and fallback paths and request cancellation. The live suite mutates a monitored folder while querying OR, NOT, path, location and extracted phrases.

Run `pnpm exec vitest run src/app/App.test.tsx` for chips, grouping, hints, keyboard handling, scope, errors and stale responses. Full acceptance drives native filter controls, correction acceptance and ten timed advanced queries. Five extra live cycles retain a visual category and a grouped content, filename, exclusion and location expression. Native screenshots are limited to generated fixtures. The full runner includes the routine verification gates.

## PDF checks

Run `cargo test --locked -p search-core --test pdf --test pdf_interrupt` for real extraction, compressed multi-page Unicode, encrypted and restricted documents, image and mixed pages, malformed streams and input, caps, page spans, filtered searches, upgrades, ownership, live changes, cancellation and replacement during extraction. The integration binaries register the Cargo-built parser entry point. `python3 scripts/benchmarks/pdf_fixture.py` regenerates the original synthetic fixtures. No downloaded fonts or third-party documents are needed.

The native probe adds two PDFs and three Office documents only to the feature run and checks the inspector, highlighted match, page number and image-only state before restoring the original 1,200-file workload. The production worker is tested separately. Windows and macOS installed checks feed the same compressed PDF and image-only document into the installed executable, verify the bundled notices and retain the existing window, shutdown and cleanup tests.

## Office checks

Run `cargo test -p search-core --test office --test pdf_interrupt` for real process, FTS5, upgrade and native event checks and `cargo test -p search-core --lib` for malformed archive, XML and termination checks. Regenerate original synthetic packages with `python3 scripts/benchmarks/office_fixture.py`. The stored pair has equal lengths for timestamp-preserving edit tests.

The desktop feature probe checks three content queries, marks and inspector references before removing these fixtures for resource profiling. The production worker check also runs against the installed Windows and macOS executable with the packaged notices. It checks compressed Word text, sparse cells, hidden value suppression, slide text and notes. No authoring suite, user files or network access are required.

## Image checks

- Run `cargo test -p search-core --test images --test image_interrupt` to decode the checked-in fixtures, interrupt a real worker, verify batching, reindex, upgrade and exercise native file events. The photo unit tests cover alpha weighting and color accents. `cargo test -p storage --test colors --test persistence` checks migration, explicit ordering, pagination and the indexed result against exhaustive fixture scoring.
- The fixtures are original synthetic images. To regenerate them run `python3 scripts/benchmarks/image_fixture.py` with Pillow available. Tests and acceptance use the committed bytes. EXIF includes sentinel privacy tags that must stay out of results.
- The desktop feature run searches for a rotated synthetic JPEG by camera and date and clicks an inspector color. React tests check copy, accessible names, grouped filters and chip removal. The production and installed executable checks send all six raster formats and an SVG through the binary worker channel.

## OCR checks

- `cargo test --locked -p search-core --test ocr` covers actual worker output, clipped and mixed scans, source-specific search, ranking, snippets, overlap, consent removal, cap zero, interruption, restart and live replacement. The schema 4 fixture in `crates/storage/tests/persistence.rs` verifies the upgrade retains image descriptors without enabling OCR. The React test checks affirmative consent.
- The desktop probe indexes only synthetic files. It selects a folder and scans, checks a screenshot phrase combined with a blue palette, checks the scan on physical page 2, then disables OCR. The existing desktop soak uses the original fixture count.
- The production and installed worker checks compare eight raster inputs and three PDFs against `fixtures/ocr/truth.json`. They use case-sensitive Levenshtein distance after whitespace normalization, divide by the number of reference characters or words and check page separators independently. Maximum CER and WER per fixture are 4% and 20%. Code, faint text and the small GIF allow 10% and 34%. There is no aggregate waiver. The corpus repeats some text in PDF containers. These are controlled regressions, not an estimate of accuracy on personal documents.
- Regenerate the original synthetic files with `python3 scripts/benchmarks/ocr_fixture.py` using Pillow and DejaVu fonts only for development. CI uses the checked-in bytes. Review changes to the corpus, model digest, expectations and thresholds individually.

## Previews

Run `cargo test --locked -p search-core --test preview` for real isolated decoding, Office and PDF passage navigation, OCR enable and revocation, bounded ranges, stale requests, removal, live invalidation and LRU eviction. The app tests exercise stale completion, inert rendering, typing, modal shortcuts, context actions and persisted visibility and sizing. `TEST_INTERFACE=1 pnpm test:native` runs the synthetic interaction probe on Linux. Full acceptance includes the same native sequence and installed worker checks on packaging hosts. The probe records codec availability separately from successful playback. A muted synthetic test can be blocked by WebView playback policy. Manually verify sound, seeking and large-file playback on each target OS with output devices.

## English date search

Run `cargo test --locked -p storage` for frozen-clock parser, SQLite, pagination, missing timestamp and plan equivalence tests. Unix subprocesses isolate TZ changes for UTC, Asia/Kolkata, America/New_York and Europe/Berlin. Fixed-offset and UTC fixtures also run on Windows. The search-core live preview test checks date-constrained image edits and deletion. App tests exercise suggestion keys, literal mode, editing and removing filters, revision updates and a simulated midnight. The native probe stamps a synthetic presentation at local noon on December 15, 2025, verifies its preview and date editor, then excludes it with the next day's query.

## Local semantic search

Use `cargo test --locked -p semantic`, `cargo test --locked -p storage --lib multi_probe -- --nocapture` and `cargo test --locked -p search-core --test semantic` for focused coverage. The real model must distinguish difficult negatives, and corrupt or missing resources must fail. A deterministic comparison checks top-1 agreement against exhaustive cosine for the labeled passages plus 4,096 random distractors. Native interaction uses a synthetic returns policy with a fixed timestamp and editable date filter. The production worker check compares bundled bytes and runs `--check-semantic-model` from the executable, including installed copies on Windows and macOS. All inference tests use committed local assets. No test downloads weights.

## Visual search

Use `cargo test --locked -p search-core --test vision -- --nocapture` for real decoding, ranking, structured filters, consent, cancellation, incremental changes and pause across restart. Use `cargo test --locked -p storage --lib search::meaning -- --nocapture` for selective search, missing or corrupt weights, approximation and cancellation. The evaluation checks at least 11 of 13 targets in the top three and MRR above 0.8. Approximate top-one agreement must be at least 75% on the noise fixture. See [benchmark methodology](BENCHMARKS.md#visual-retrieval).

The native interaction run selects a folder, searches a synthetic dashboard with a calendar filter, waits for a thumbnail and requests similar images. Existing production and installer checks verify the installed model against the source resource, decode a dashboard through the installed preview worker, and feed only the 224-pixel RGB buffer into the installed visual inference command. It must rank the dashboard description above coffee. This runs alongside MiniLM. Neither command uses a network or model cache. A successful command alone does not establish OS-level network isolation.

## Smart search and supplementary sampling

- `python3 scripts/benchmarks/test_samples.py` reproduces disappearing processes, inaccessible counters, changed group membership and an incomplete sequence. It runs from the existing benchmark command on all platforms.
- `cargo test --locked -p storage --test advanced smart_` checks routing without inference, paging across a fused head, failure of a provider, evidence, filters and deterministic deduplication.
- `cargo test --locked -p search-core --test smart -- --nocapture` exercises real extraction and both models on an isolated library, then changes files, removes OCR and visual consent, checks cancellation and disables the root.
- Frontend tests cover first-folder selection, explanations and independent permissions. The native release probe uses actual IPC, models, dates, thumbnails and previews. Existing installed binary and model checks remain in the public PR matrix.

Machine-readable results include reports/smart.json, reports/smart-visible.json and the smartMs fields of reports/search.json. Do not publish local raw traces or installers.

## Launcher regression checks

Rust tests exercise registration rollback, invalid and conflicting bindings, persistence, release, display bounds and independent engine cancellation. Frontend tests simulate input, IME composition, navigation, action errors, delayed responses, refresh, empty states and handoff. The full native probe runs both WebViews against synthetic files, restarts after saving a binding, opens six times plus one recreation, checks selection and concurrent main searches, dismisses, hands off and verifies teardown. Linux on a private Xvfb display sends the registered chord and a printable key through XTEST. Hosted Windows uses keybd_event for the chord when OS interactions are enabled. macOS and other sessions register natively and dispatch the activation through the probe command without requiring input automation privileges.

On physical Windows and Apple Silicon devices, check external foreground apps, reserved shortcuts, repeat while holding the chord, minimized main window, Escape, switching apps, IME, copying, reveal, file opening, closing the main window with the panel open, lock and wake, spaces, mixed DPI and unplugging the active display. Check that the input takes actual keystrokes and that outside clicks never refocus the old foreground app. Verify permission changes clear old matches. Simulated DOM events alone cannot verify these behaviors.

## Resource controls

Focused tests include `cargo test --locked -p search-core --lib resources`, `cargo test --locked -p search-core --test live pause`, the real-model Smart test, preview tests, native settings persistence and the frontend ResourceSettings and App tests. These cover FIFO ordering, starvation bounds, shutdown wakeup, simulated power and memory pressure, suspended imports, event overflow, independent pauses, removal, interruption and recovery, model reload, cache release and visibility changes. The native launcher test verifies the second disposal after a real recreation with background processing paused.

On battery-powered Windows and Apple Silicon hardware, toggle automatic mode, unplug, reconnect, sleep and wake during an import. Verify the effective mode and pending jobs, external file changes, individual pauses and shortcut focus. Repeat with permissions revoked, then close with queued work. A hosted virtual power supply cannot validate those physical transitions.

## Desktop lifetime checks

Use `pnpm exec vitest run src/app/Lifecycle.test.tsx src/app/Results.test.tsx` for progress, focus, scrolling, highlights, stale thumbnail requests and canvas cleanup. Run `cargo test --locked -p offline-search --lib controller_retries` for the visibility transition policy and `python3 -m unittest discover -s scripts/benchmarks -p test_samples.py` for accounting and incomplete samples.

The full release probe checks repeated search and clear, preview reopening, settings diagnostics, a monitored insertion during a minimize request and the restored query and selected preview. Inspect the visibility and controller counters alongside OS minimization confirmation. A headless display without a window manager cannot verify real minimization. On hardware repeat minimize and restore with a scrolled list, filters, selection and keyboard focus, then hand off a launcher search while minimized. Confirm the main window returns, scroll position survives ordinary restores, the launcher stays independent and no revoked content reappears. Check the existing launcher recreation and concurrent-search measurements separately.

## Database and concurrency regression checks

Run these focused checks when changing the relevant module. Full acceptance includes the integration suite.

```sh
cargo test --locked -p storage --test startup --test query_scale --test write_batch
cargo test --locked -p storage --lib search::meaning -- --nocapture
cargo test --locked -p search-core --test import_live -- --nocapture
```

- Compare fresh creation with migration from an empty file, including schema definitions, default rows, FTS shadow tables and synchronization. Race first opens and recover after abrupt subprocess termination.
- Check sorted and ranked pages against fixture expectations with ties, sparse IDs, trigram collisions, rare intersections, OCR and revoked content. Compare vector results against exhaustive cosine ranking and exercise cancellation and large integer IDs.
- Hold a reader snapshot across metadata changes, rollback, text replacement and removal. Check FTS integrity and committed visibility from a second connection.
- During a real nested import, require an unrelated watch to commit before the parent scan exits. Verify overlapping ownership, independent launcher and main request cancellation, and unchanged metadata-only rescans. Timing is diagnostic. The ordering and ownership assertions determine correctness.

Use synthetic fixtures only. These tests complement the existing migration, live overflow, interrupted scan, consent, models, resource mode, native interaction and packaged application suites.

## Index privacy

Use `cargo test --locked -p search-core --test privacy --test consent` for nested grants, real-model consent interactions, interrupted cleanup, scans, disconnected storage, authorization and both search surfaces. Use `cargo test --locked -p storage --test persistence --test maintenance` for migration, page accounting, integrity and busy readers. Storage library tests inject low space. The React App tests cover interruption, stale responses, on-demand measurement and confirmation. Launcher tests cover immediate row retirement on refresh. All inputs are synthetic. Full verification also records [privacy operation timings](BENCHMARKS.md#privacy-operations).

## Display and accessibility checks

Use [the keyboard guide](ACCESSIBILITY.md) while testing. The App tests cover display restoration, interrupted cleanup, confirmation, stale samples and measurement cancellation. The search-core privacy integration test checks cancellation before admission, the next report, folder and global samples, invalid input and unchanged consent. The existing native theme scenario switches densities and checks actual row height, position and selection before restoring comfortable density.

Run `pnpm test:e2e` against a production build. The synthetic browser suite exercises the minified code with fixture IPC, long Unicode paths, narrow layouts, keyboard focus restoration, 150% compact rows, forced colors and launcher settings. Axe scans use the WCAG 2.0, 2.1 and 2.2 A/AA tags available in the pinned engine. Any reported violation fails the test. Browser fixtures cannot certify native OS behavior or WCAG compliance.

Manual release checks on Windows x64 and Apple Silicon remain necessary.

- Use Narrator and VoiceOver to inspect the search field, suggestions, list positions, filters, action dialogs, date editor and keyboard-only Settings navigation. Confirm useful announcements without repeated progress chatter.
- Cancel then accept destructive confirmations on disposable folders with overlapping owners. Revoke access during a storage measurement. Check focus, announcements and the launcher for stale content.
- Move both windows between monitors at different scale factors, including Retina. Test the 360 × 480 minimum, large displays, larger OS fonts, forced colors, increased contrast and reduced motion. Check IME composition, focus rings, text selection, preview divider, zoomed panning, long filenames and mixed-direction text.

## Offline activation

- Run `cargo test --locked -p licensing` for the signed fixture matrix, malformed and substituted fields, synthetic issuer rotation, wrong scope, interrupted staging, competing writer, restart, removal and link protection. The tests generate any signing material in memory only. Never add signing secrets or a customer receipt to fixtures.
- Run `cargo test --locked -p offline-search --lib license` for status masking, trusted URL validation, development admission and preservation of consent with a populated SQLite index. With the intentionally empty public key table, `cargo check --locked -p offline-search --features commercial` must fail with the configuration error. Never supply production secrets for these tests.
- Use `pnpm exec vitest run src/app/License.test.tsx` for configured action routing, invalid storage and oversized input. After a production frontend build, `pnpm test:e2e` uses synthetic IPC and offline Chromium to test keyboard activation, file input, rejection, confirmation and recovery focus. Actual signatures are verified by Rust and the offline native probe. It installs a signed sample bundle and removes it before the existing Settings exercise. The normal application must not embed fixture receipts.
- For final verification run `pnpm verify:full` and `pnpm perf:compare`. Inspect installed notices, platform file permissions and recovery behavior. On real Windows and Apple Silicon machines, test the native file chooser, screen reader announcements, configured browser destinations and offline restart in a controlled distribution before release. No payment is needed.

## Audit regression checks

Run `cargo test --locked -p search-core --test profile --test images --test pdf --test office` for duplicate ownership, crash recovery and shared upgrade holds. The process test uses its own executable and synthetic profile. On native hosts, also open the installed app twice while a synthetic folder is queued, dismiss the second launch alert, verify the original job completes, quit and reopen. Check that no second shortcut or worker survives.

Run `pnpm test:infra` to verify ruleset intent, lock digest, inventory inclusion, production JavaScript notices and missing or altered resource failures. Standard and full verification also check the current native Cargo graph offline after setup. The installed NSIS and DMG checks compare all ten notice resources with the sources. Run the [all-target generator check](DEPENDENCIES.md#reproducing-application-notices) for any dependency refresh.
