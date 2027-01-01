# Performance review

Use pnpm perf:smoke for each change and pnpm perf:full for release measurements. Inspect [methodology](BENCHMARKS.md) and [budgets](PERFORMANCE_BUDGETS.md). Run on idle native target hardware before distribution. Preserve regression tests.

The release profile keeps optimized Cargo defaults and strips symbols from the desktop binary. No whole-program LTO or single codegen unit penalty during local builds. Check raw executable bytes and startup together when evaluating future profiles. The scan worker exits when its queue drains. Search uses a short one-shot debounce and idle React does not poll. Investigate WebView process sharing, graphics backends and settling time before attributing Linux RSS to Rust. Use OS disk tracing to investigate sustained idle writes.

## Initial Linux evidence

The Codex Xvfb baseline at 69f628c recorded 1.18 s first launch and 1.20 s warm, 5 ms diagnostic IPC, 288 ms navigation through rendered status, 197,652 frontend bytes and 13,105,864 executable bytes. A separate first exploratory launch took 3.06 s. No reliable cold-cache guarantee follows from these samples.

Idle CPU 1.78% and summed RSS 469.6 MB missed the 0.5% and 120 MB objectives. Peak summed RSS reached 470.2 MB (upper median across four launches). Investigate on Windows and M1 before expanding background work. These measurements are retained for regression review, not accepted as shipping targets.

## Phase 1 Linux release measurements

Measured at 90921af on codex-xvfb, Linux x64, 5 visible cores and 33 GiB RAM. Preserve the reviewed Phase 0 comparison separately from the Phase 0.1 observation.

| Metric                   | Reviewed Phase 0 | Phase 0.1 |    Phase 1 |
| ------------------------ | ---------------: | --------: | ---------: |
| First launch ms          |             1178 |      1240 |       1206 |
| Warm launch ms           |             1199 |      1152 |       1269 |
| Idle CPU %               |             1.78 |      1.28 |       1.78 |
| Idle RSS MB              |            469.6 |     468.7 |      493.4 |
| Peak RSS MB              |            470.2 |         — |      494.1 |
| IPC ms                   |                5 |         — |          9 |
| Render ms                |              288 |         — |        328 |
| SQLite initialization ms |             4.83 |      4.63 |       5.95 |
| Schema lookup ms         |          0.00149 |         — |    0.00147 |
| Frontend bytes           |          197,652 |   197,652 |    216,630 |
| Executable bytes         |       13,105,864 |         — | 10,905,864 |

The absolute gates and startup target passed. **pnpm perf:compare failed** on frontend growth of 9.60% against the 5% limit. The 18,978 additional bytes cover the React workspace, virtual list, settings, IPC, inline icons and styles. Production totals include 209,581 JS, 6,636 CSS and 413 HTML bytes. A separate Terser experiment on an earlier Phase 1 build saved about 2.9 KB of JS, short of the roughly 9.1 KB reduction required. No dependency or gate changed for that experiment. Profile React and application output separately and test shared UI primitives and icon simplification before independent baseline review. Stripping symbols reduced executable size by 16.8%.

Idle CPU and memory missed targets. In the 493.4 MB sample the host used 137.8 MB and its descendants 355.5 MB. The synthetic feature run peaked at 622.8 MB and averaged 591.7 MB after interaction with 129% CPU in that short window. This warrants a longer trace of WebKit, graphics and post-scan activity. The desktop already exceeds the 200 MB search objective at idle. The feature run includes indexing, screenshots and theme changes, so it cannot isolate search memory. Synthetic input to painted results took 163 ms with debounce. Scroll frames averaged 25.8 ms, missing 60 FPS. Profile frame work on native hardware before adding continuous monitoring.

### Synthetic database

The benchmark reused verified snapshots. Generation timing is cumulative, with peak memory and CPU for the increment. Search memory covers the standalone repeated query process. See [protocol](BENCHMARKS.md) for index overhead and sampling limits.

|   Records | Records/s |  DB MB | Index MB | Build peak MB | Build CPU % | Search peak MB | Search last MB |
| --------: | --------: | -----: | -------: | ------------: | ----------: | -------------: | -------------: |
|     1,000 |    13,105 |   0.63 |     0.46 |          4.64 |        63.7 |           4.75 |           4.75 |
|    10,000 |     9,507 |   5.28 |     3.61 |          9.60 |        93.9 |           6.44 |           6.44 |
|   100,000 |     9,297 |  55.08 |    36.70 |         12.97 |        93.9 |           6.87 |           6.86 |
|   500,000 |     8,543 | 278.69 |   188.93 |         12.79 |        92.3 |           7.31 |           7.23 |
| 1,000,000 |     7,876 | 557.66 |   378.91 |         12.84 |        88.5 |           7.39 |           7.39 |

First-page database latency in ms per family, shown as p50 / p95 / p99 over 25 searches.

|   Records |             Filename |            Substring |            Content |           Combined |                Common |             Browse |
| --------: | -------------------: | -------------------: | -----------------: | -----------------: | --------------------: | -----------------: |
|     1,000 |   0.92 / 1.64 / 3.44 |   0.91 / 1.00 / 1.11 | 0.43 / 0.50 / 0.61 | 0.76 / 1.04 / 1.04 |    1.47 / 1.76 / 1.83 | 0.08 / 0.12 / 0.13 |
|    10,000 |   1.36 / 1.68 / 4.30 |   1.19 / 1.37 / 1.52 | 0.46 / 0.54 / 0.64 | 1.54 / 2.83 / 4.23 |    5.50 / 6.60 / 6.78 | 0.09 / 0.12 / 0.21 |
|   100,000 |   4.22 / 5.15 / 8.53 | 2.46 / 32.26 / 56.67 | 1.69 / 2.23 / 9.84 | 3.14 / 4.04 / 8.96 | 10.00 / 12.10 / 15.15 | 0.10 / 0.20 / 0.44 |
|   500,000 | 7.84 / 27.07 / 51.58 |   1.46 / 2.08 / 2.47 | 2.81 / 3.88 / 4.97 | 3.09 / 3.80 / 8.64 |    6.36 / 6.78 / 7.70 | 0.08 / 0.13 / 0.16 |
| 1,000,000 | 8.37 / 10.49 / 44.81 |   1.44 / 1.62 / 1.71 | 3.39 / 5.26 / 5.36 | 4.56 / 5.88 / 6.33 |  9.20 / 10.00 / 10.07 | 0.09 / 0.17 / 0.20 |

Representative plans used the filename and extension indexes and FTS5 virtual indexes. A preliminary 10,000-row sizing exercise grew from 737,280 to 1,970,176 bytes with trigrams and added about 29 ms of work. Indexed substring lookup justified the space. Streaming ordered matches removed a global sort on common single-term searches. All measured p95 values at 100,000 and 1,000,000 met their respective limits. Broad intersections, explicit sorts and deep offsets require separate profiling.

### Filesystem

1,000 generated Markdown files took 314.3 ms (about 3,182 files/s) with concurrent queries. Query p50 was 1.15 ms and p95 and p99 reached 127.69 ms over only 11 requests. Unchanged rescan took 23.8 ms with zero re-extractions. A ten-change rescan took 16.5 ms. These single durations are noisy. Cancellation took 1.48 ms. Process CPU reached 144% on average including the reader, sampled peak RSS was 11.30 MB and the final sample was 8.43 MB. Measure write contention and longer workloads on both supported platforms before Phase 2.

## Phase 1.1 measurements

Linux x64 release on codex-xvfb, AMD EPYC 7763, five visible CPUs, 33 GiB. The original four-launch and feature results compare 90921af with 60bba0a. New workloads compare Phase 1 at 8997e84 with probe instrumentation against 60bba0a for the desktop and a3bb0a9 for the engine. See [protocol](BENCHMARKS.md) for sampling and limitations. The hardware key, raw output definition, budgets and reviewed baseline are unchanged.

| Original protocol          |    Phase 1 |  Phase 1.1 |
| -------------------------- | ---------: | ---------: |
| First launch ms            |   1,205.96 |   1,364.55 |
| Warm ms                    |   1,269.15 |   1,150.59 |
| Diagnostic IPC ms          |       9.00 |      21.00 |
| Rendered status ms         |     328.00 |     240.00 |
| Idle CPU %                 |       1.78 |       1.81 |
| Idle summed RSS MB         |     493.38 |     374.74 |
| Startup peak MB            |     494.07 |     375.48 |
| SQLite initialization ms   |       5.95 |       4.83 |
| Frontend bytes             |    216,630 |    216,486 |
| Executable bytes           | 10,905,864 | 11,003,464 |
| Version read µs            |       1.47 |       1.45 |
| Input to painted result ms |     163.00 |      75.00 |
| Mean frame ms              |      25.79 |      11.33 |
| Feature peak MB            |     622.84 |     416.76 |
| Post-interaction MB        |     591.67 |     414.91 |
| Post-interaction CPU %     |     129.43 |      14.70 |

The v1 idle sample comprises 139.0 MB host and 235.7 MB descendants, previously 137.8 and 355.5 MB. Shared pages remain included. Both idle objectives and the 200 MB search objective remain open. First launch slowed while remaining below 1.5 seconds. Diagnostic IPC samples ranged from 5 to 36 ms. This small set does not establish the cause of the higher median. The first aggregate run before the keyboard fix also missed the CPU and memory targets at 2.33% and 374.8 MB.

### CPU and memory

Before the changes, the five seconds after indexing and scrolling averaged 166% CPU, including 158% in the WebView. This session took no screenshots. The subsequent ten seconds averaged 0.72%. No React result render or search dispatch occurred during the final recovery. Its last four seconds averaged 0.25%. Active llvmpipe threads and a diagnostic run with compositing disabled (post-index CPU 0.20%, fresh RSS 333 MB, scroll mean 8.4 ms) implicate graphics work in the short-lived spike. The control was separate from acceptance. We cannot assign the whole original 129% to one cause.

| Phase          | Samples | CPU % | Host MB | Web MB | Other MB | RSS MB | PSS MB | USS MB |
| -------------- | ------: | ----: | ------: | -----: | -------: | -----: | -----: | -----: |
| Fresh          |      39 |  0.64 |   138.6 |  182.7 |     53.0 |  374.3 |  253.6 |  187.7 |
| First 5 s      |      24 | 11.19 |   160.8 |  198.1 |     53.1 |  412.0 |  283.6 |  210.0 |
| Next 10 s      |      48 |  0.31 |   160.6 |  195.6 |     53.1 |  409.4 |  280.8 |  207.1 |
| Scroll         |       4 | 52.28 |   160.4 |  197.3 |     53.1 |  410.7 |  284.4 |  210.5 |
| Search 1       |       3 | 48.18 |   161.0 |  206.5 |     53.1 |  420.6 |  294.5 |  220.6 |
| Search 2       |       3 | 83.01 |   161.5 |  222.1 |     53.1 |  436.7 |  311.4 |  237.0 |
| Search 3       |       3 | 55.36 |   161.8 |  218.0 |     53.1 |  432.9 |  303.3 |  228.8 |
| Recovery 15 s  |      73 |  2.69 |   161.8 |  222.5 |     53.1 |  437.4 |  307.9 |  233.3 |
| Reindex 1 idle |      19 |  0.00 |   163.7 |  221.3 |     53.1 |  438.0 |  308.5 |  234.0 |
| Reindex 2 idle |      19 |  0.00 |   163.6 |  221.3 |     53.1 |  438.1 |  308.6 |  234.0 |
| Reindex 3 idle |      20 |  0.77 |   163.7 |  218.1 |     53.1 |  434.9 |  305.4 |  230.8 |
| Restart        |      49 |  5.75 |   138.7 |  188.1 |     53.2 |  380.0 |  258.5 |  191.2 |
| Hidden         |      34 |  0.59 |   139.0 |  186.8 |     53.2 |  379.1 |  257.6 |  190.2 |

In the ten-second post-index window the host used 0.10% CPU, WebView 0.21% and other descendants 0%. The same groups used 9.80%, 42.48% and 0% during scrolling. No writes were recorded in the fresh, post-index or recovery windows. The host ended fresh idle and the third reindex idle with 29 threads. Summed RSS increased through the first search rounds, then held within a 3.2 MB range across the three reindex windows.

The last four seconds of the 15 s recovery averaged 0.26% CPU. The probe recorded no search dispatch or result render in the recovery windows. The scanner returns after draining. Blocking pool threads may stay available. Short-term stability across reindex cycles does not establish a long-session memory bound. RSS includes file-backed pages and retained allocations. No forced collection or cache trimming was used.

### Interactive response

Synthetic input to observable results, 24 samples, p50 / p95 / p99 in ms. The component intervals overlap the Rust submeasurements. Percentiles do not add.

| Stage                   |                   Before |                   After |
| ----------------------- | -----------------------: | ----------------------: |
| Input to dispatch       |   95.00 / 98.00 / 100.00 |   73.00 / 74.00 / 74.00 |
| IPC round trip          |     5.00 / 16.00 / 28.00 |      3.00 / 7.00 / 8.00 |
| Rust handler            |       1.21 / 1.94 / 2.68 |      1.12 / 1.72 / 2.44 |
| Rust overhead and queue |                        — |      0.12 / 0.32 / 0.34 |
| Serialization estimate  |                        — |      0.02 / 0.06 / 0.26 |
| Database                |       1.20 / 1.93 / 2.67 |      0.98 / 1.40 / 2.28 |
| Return to presentation  |    36.00 / 47.00 / 49.00 |   19.00 / 33.00 / 34.00 |
| Total                   | 137.00 / 159.00 / 175.00 | 92.00 / 111.00 / 114.00 |

Each row below covers 96 frame intervals. The scan starts before scrolling and can finish mid-run. The static control shows why a callback interval below 16.7 ms cannot establish physical refresh rate.

| Run                    | Mean ms |     p50 / p95 / p99 ms | >25 ms | >50 ms | Result renders | Highlight calls |
| ---------------------- | ------: | ---------------------: | -----: | -----: | -------------: | --------------: |
| Before control         |   16.15 |  16.00 / 17.00 / 18.00 |      0 |      0 |              0 |               0 |
| After control          |   16.12 |  16.00 / 17.00 / 18.00 |      0 |      0 |              0 |               0 |
| Before indexing scroll |   27.53 |  25.00 / 42.00 / 66.00 |     46 |      2 |             99 |            4628 |
| After indexing scroll  |   12.66 |  16.00 / 17.00 / 26.00 |      1 |      0 |             24 |             240 |
| Before scroll          |   26.10 | 24.00 / 36.00 / 144.00 |     35 |      2 |             95 |            4414 |
| After scroll           |    7.25 |   6.00 / 14.00 / 15.00 |      0 |      0 |             22 |             160 |

Sixty arrow events triggered 360 highlight calls versus 2,864. The three eight-edit typing bursts dispatched 1, 1, 1 requests respectively. Late cancellation and keyboard bursts are also covered by automated tests.

### Database and storage

First-page p95 in ms, 25 requests per family. Generation rates are historical from the five verified cached fixtures. The scan and lifecycle workloads below use physical files.

| Records   | Filename | Substring | Content | Combined | Common | Browse |  DB MB | Records/s |
| --------- | -------: | --------: | ------: | -------: | -----: | -----: | -----: | --------: |
| 1,000     |     1.25 |      1.26 |    0.47 |     0.99 |   1.87 |   0.19 |   0.63 |    13,105 |
| 10,000    |     1.49 |      1.38 |    1.62 |     2.00 |   6.15 |   0.19 |   5.28 |     9,507 |
| 100,000   |     6.56 |      1.43 |    1.66 |     3.56 |  40.33 |   0.24 |  55.08 |     9,297 |
| 500,000   |    15.60 |      2.62 |    6.23 |     4.47 |   8.04 |   0.20 | 278.69 |     8,543 |
| 1,000,000 |    25.86 |      1.93 |    5.98 |     7.05 |  10.98 |   0.18 | 557.66 |     7,876 |

At 100k the common term rose from 12.10 to 40.33 ms p95. At 1M filename p95 rose from 10.49 to 25.86 ms while p50 moved from 8.37 to 9.51 ms. Both tiers passed their limits. Track the tails on dedicated hardware. With 25 requests the second slowest observation sets p95. The million-row search process peaked at 7.52 MB versus 7.39 MB.

Extended queries use seven repetitions. The table shows median before and after in ms. At this sample size p95 is the maximum.

| Case                  | Before p50 | After p50 | After p95 |
| --------------------- | ---------: | --------: | --------: |
| 100k broad            |     140.84 |     19.52 |     25.50 |
| 100k filtered         |      12.30 |      9.65 |     13.08 |
| 100k size sort        |      33.30 |      5.60 |      6.46 |
| 100k date sort        |      56.08 |      9.59 |     10.54 |
| 100k deep             |      14.14 |      2.58 |      3.51 |
| 100k short            |       0.71 |      1.64 |      2.31 |
| 100k absent           |       0.37 |      0.41 |      1.46 |
| 100k substring repeat |       1.10 |      1.13 |      2.29 |
| 1M broad              |   1,246.62 |     20.96 |     25.33 |
| 1M filtered           |       9.77 |      9.31 |     10.42 |
| 1M size sort          |     290.17 |      6.49 |      7.89 |
| 1M date sort          |     541.60 |     10.39 |     11.33 |
| 1M deep               |     131.93 |     12.54 |     15.01 |
| 1M short              |       0.92 |      0.90 |      1.21 |
| 1M absent             |       0.37 |      0.47 |      0.85 |
| 1M substring repeat   |       1.48 |      1.38 |      2.11 |

Plans confirmed the filename and extension indexes and trigram and text posting lookups. The broad query previously grouped and sorted large candidate sets. A bounded ordered prefix and posting skips avoid most of that work for eligible terms. At offset 200,000, skipping document postings reduced the need for cursor pagination. Mixed path and text queries and sparse explicit sorts can still use the general plan. Offset drift remains possible during commits.

The unchanged 557.66 MB database includes 155.62 MB of file rows, 56.51 MB for native path uniqueness, 153.21 MB of trigram data and 11.06 MB of trigram document sizes. Full positional postings support substring accuracy. Removing document sizes or normalizing parent paths would require migration and write-cost evaluation. No new index, startup maintenance or duplicate text store was added.

### Indexing and contention

The original 1,000-file Markdown scan took 205.9 ms (4,858 files/s) versus 314.3 ms. Concurrent p95 fell from 127.69 ms over 11 requests to 3.60 ms over 40. Unchanged rescans improved from 23.8 to 15.3 ms. Ten edits took 19.5 versus 16.5 ms and cancellation took 1.96 versus 1.48 ms. Process RSS peaked at 11.59 MB and ended at 5.98 MB. A focused experiment on 60 repetitive documents spent about 45 ms scoring snippets versus about 1 ms reading opening text. The production shortcut still verifies the FTS match and requires an early complete word.

Sustained reader distributions in ms alongside worker durations. Counts vary with scan time. Worker values are nearest-rank p50, including the lower of two when there are only two runs.

| Stage      | Requests before / after | Before p95 | After p50 / p95 / p99 | Worker before | Worker after |
| ---------- | ----------------------: | ---------: | --------------------: | ------------: | -----------: |
| metadata   |               414 / 361 |       1.37 |    0.45 / 1.05 / 1.36 |        150.69 |       122.30 |
| text       |               273 / 505 |      16.30 |    1.33 / 5.08 / 7.78 |        517.02 |       672.53 |
| unchanged  |                85 / 109 |      12.84 |    0.88 / 1.90 / 2.02 |         78.52 |        74.57 |
| modified   |                93 / 146 |      16.16 |    1.86 / 4.99 / 7.85 |        242.26 |       193.10 |
| multiple   |               249 / 439 |      14.72 |    1.37 / 4.14 / 5.93 |        550.59 |       574.21 |
| rebuild    |               198 / 281 |      17.61 |    1.55 / 5.59 / 7.80 |        523.10 |       426.87 |
| pause      |                 85 / 85 |      16.90 |  1.46 / 10.62 / 17.22 |         82.83 |        80.16 |
| cancel     |                 88 / 88 |      17.27 |   1.71 / 7.34 / 15.79 |         87.62 |        81.86 |
| checkpoint |               181 / 321 |      15.29 |    1.21 / 4.03 / 8.39 |        448.18 |       421.54 |
| delete     |                 81 / 89 |      15.40 |   1.61 / 6.39 / 11.30 |         90.23 |       100.35 |

The sustained process peaked at 15.48 MB and ended at 5.90 MB. Average CPU was 125.4% including the reader. Sampled WAL size reached 7.72 MB versus 9.74 MB. Six explicit passive checkpoint calls had median 0.53 ms. Pause and cancel control calls had p95 of 9.52 and 10.67 ms over four requests each. Text, multi-location and deletion worker p50 increased while concurrent search p95 improved. The text stage served 505 queries versus 273. Reader load varies with response speed, so worker timings include contention. The 128-record batch limit and serialized writer were retained.

### Frontend comparison

The measured production output is 216,486 bytes (209,555 JS, 6,518 CSS, 413 HTML). A source map analysis attributed roughly 192 KB to React, React DOM and scheduling, 12.4 KB to the two main components and 2.4 KB to icons. The diagnostic wrapper contributed about 0.1 KB. No second React copy or probe workload was present in production. The preload polyfill was unnecessary for the single production entry. Removing it saved 714 bytes. Consolidated controls, shared border styles and simpler icon paths reduced the rest. The intermediate build was 217,567 bytes before those changes and the last keyboard correction.

The final build is 144 bytes smaller than Phase 1 but 9.53% above 197,652, exceeding the 5% limit by 8,952 whole bytes. The 300,000-byte gate passes. The prior minifier experiment could not close this gap. Private framework property mangling and framework replacement carry compatibility risks. Review a feature-complete baseline independently after native verification. No approval or baseline change is implied.

## Phase 1.2 Linux acceptance

At 831f2e8 the same codex-xvfb v1 key passed all 14 full validation stages in 339 s under Linux network isolation. The independent comparison **FAILED** on frontend bytes alone. See the [separate proposal](FRONTEND_BASELINE_PROPOSAL.md). The optimized executable remained 11,003,464 bytes. See the PR for hosted measurements and verification status.

| Metric                               |           Phase 1.1 |           Phase 1.2 |
| ------------------------------------ | ------------------: | ------------------: |
| First / warm launch ms               | 1,364.55 / 1,150.59 | 1,411.59 / 1,037.22 |
| Idle CPU, % of one core              |                1.81 |                0.77 |
| Idle summed RSS MB                   |              374.74 |              373.77 |
| Interaction peak RSS MB              |              416.76 |              413.74 |
| Input to paint ms, feature run       |                  75 |                  73 |
| Mean scroll interval ms, feature run |               11.33 |               11.88 |
| 100K common p95 ms                   |               40.33 |               10.21 |
| 1M filename / content p95 ms         |        25.86 / 5.98 |        14.29 / 3.45 |
| 1M broad median ms                   |               20.96 |               19.42 |
| Concurrent physical search p95 ms    |                3.60 |                3.45 |

There was no production search or graphics change. All six standard families met p95 targets at both tiers. Across 175 additional queries, common p95 was 11.56 ms (windows 9.28–18.98) and filename p95 was 9.61 ms (8.78–21.75). Filename p99 was 39.34 ms. The original 25-query p95 is sensitive to two slow samples. The earlier spikes were not sustained. These runs cannot isolate VM contention from individual query costs. The text stage took 396 and 684 ms serving 452 searches (p95 3.27 ms), versus a previous lower sample of 673 ms serving 505 across two runs. Load varies as the reader issues queries faster or slower. No ranking, checkpoint or batch changes are justified by this spread.

The feature run and separate profile have different workloads. In the profile, 24 inputs reached the next frame in 90 ms median and 110 ms p95. The post-index phase summed to 412.68 MB RSS (160.90 host, 197.78 web, 53.99 other), 283.83 MB PSS and 209.72 MB USS. CPU was 0.501% with no observed I/O counter changes. Search round two used 440.42 MB RSS. Hidden after restart used 380.14 MB and 0.73% CPU. Xvfb did not confirm minimization. Session, restart and soak close observations took 175, 183 and 79 ms. Idle CPU and memory and normal search memory remain above target.

Six recovery windows measured 414.74, 419.14, 423.01, 422.82, 420.27 and 423.36 MB RSS. The host rose from 161.28 to 163.53 MB and web from 200.22 to 206.58 MB. Most growth occurred in the first two repeats. The final four windows span 3.09 MB. Descriptors rose from 83 to 85 and held. Threads ended at 70 vs 74 initially. Each recovery had three processes, two tracked DB connections, 1,200 records and a 15,151,104-byte database. WAL length increased in steps from 5.85 to 7.14 MB and held across the last two cycles. File length alone does not measure uncheckpointed work. CPU was still elevated at 10.9–14.7% during the short recovery windows, declining to about 1–4% over their last second. A longer dedicated-host soak is warranted. The short plateau is consistent with retained allocations and does not establish leak freedom. Keep all targets and the Linux-only graphics condition.

## Phase 2 review

Live updates remain disabled by default. Review added settled CPU below 0.1 percentage points, memory below 15 MB for typical locations, no idle database churn, normally subsecond visibility, burst query responsiveness and resource recovery after repeated toggles. These are measurement objectives. All existing absolute gates and comparisons still apply. Compare the same host with monitoring disabled and enabled using the [physical workload](BENCHMARKS.md).

Phase 1.2 measured Windows search RSS around 441 MB and macOS around 272 MB. Initial idle CPU was about 2.46% and 1.22% respectively. Apple first launch was about 2.62 seconds. WebView memory retention needs longer investigation. The approved frontend reference remains 197,652 bytes, the comparison allowance 5% and the absolute ceiling 300,000 bytes. Phase 1.2 produced 216,486 bytes. The proposal remains unapproved.

## Advanced search review

Phase 3 keeps schema 3 and reuses the existing filename, category, extension, size, date, ownership and FTS5 indexes. On the same synthetic million-record Linux fixture, the first broad two-name OR plan took 6.67 s. EXPLAIN showed a candidate list followed by a temporary ranking sort. A disjoint posting-list check and ordered filename buckets reduced the next three observations to 42–49 ms. A nested OR with extension and negative content constraints went from 1.21 s to 44–53 ms. These diagnostic observations include different cache warmth and do not establish new baselines. Overlapping Boolean arms can still need the more expensive general ranking plan.

The local production frontend measured 227,916 bytes, 9,690 above Phase 2. It remains below 300,000 bytes and above the 5% comparison against 197,652 bytes. No threshold or baseline changed. Keep live monitoring disabled by default pending the existing desktop resource review.

PDF extraction applies to indexed folders with a positive text cap, independent of live monitoring. See the [physical workload](BENCHMARKS.md#physical-pdf-workload). No parser process remains resident between documents. A frequent opening word uses a bounded excerpt to avoid highlighting every occurrence. Later matches may still require scanning the capped text. Treat process launch overhead, installer and executable growth, scan throughput and the existing desktop memory and bundle misses separately. No performance reference changed.

The [Office workload](BENCHMARKS.md#physical-office-workload) shares the disposable parser and reports physical document throughput separately. Reuse of unchanged documents is checked with the worker start counter. The five database tiers, all existing budgets and the unresolved frontend comparison remain in force.

## Phase 6 image analysis

Adding the selected codecs initially produced a 15,752,776-byte Linux release executable in the local build, above the original relative limit. Package-level size optimization for the desktop shell and decoders and one codegen unit for the desktop crate brought the first acceptance build to 14,266,600 bytes. Phase 5 on this host measured 13,869,848. SQLite and search-core retain their normal optimization. The web bundle rose from 231,440 to 239,645 bytes. This passes the 300,000-byte ceiling and still fails the reviewed comparison to 197,652 bytes. No replacement baseline is approved.

Individual requests share a short-lived worker to amortize startup for icons. See [image workloads](BENCHMARKS.md#image-workloads) for the first and warm samples, tree versus worker RSS and unchanged scans. Desktop launch uses no image fixture. The native interaction run adds synthetic images and removes them before the historical 1,200-record desktop soak. Keep desktop idle and WebView retention findings separate from decoder memory.

The first macOS million-record palette query series reached 840 ms p95. SQLite bytecode showed a primary key lookup per candidate despite the virtual bucket index. Including RGB makes this a covering index even for exact color matches. When color supplies the entire score, stream ranked IDs before fetching paths and testing remaining file predicates. On a local copy of the same million-record data, the two changes reduced the median of 15 palette searches from 67.7 ms to 15.2 ms and the combined filter median from 67.4 ms to 16.2 ms. File cache state can vary. The reference test also checks for a covering search and verifies pagination against exhaustive scoring.

## OCR resource limits

With no consent the app loads no model, creates no recognition thread and installs no file-change OCR triggers. Recognition runs at reduced child priority, one request at a time. The engine reuses the worker for at most 16 files, 128 MiB of input and a 30-second age check before each request. It retires the child when the queue drains or normal indexing takes priority. During Linux smoke measurement loading took about 15 ms against 88 ms for a warm screenshot. Six files shared one process. This amortizes setup while releasing the model between workloads.

Each input is limited to 32 MiB. Decode is limited to 24 million pixels, 32,768 per edge, 80 MiB decoded and a 96 MiB decoder allocation request. The worker has a 192 MiB Rust heap ceiling. Recognition downsamples large scans toward six megapixels. PDF work examines at most 32 pages and bounds Flate output at 24 MiB per scan. Text is capped at 256 KiB or the remaining user budget after embedded text, whichever is smaller. Responses are bounded at 2 MiB. The parent terminates and reaps a worker on cancellation, malformed output or a 10-second image or 25-second PDF timeout. An orphan watchdog exits after 65 seconds. These are process safeguards, not an OS security sandbox or a hard limit on total resident memory.

## Semantic search resource policy

Semantic indexing is off by default. No semantic worker or weight allocation is needed for ordinary startup. The model resource adds 23,289,915 installed bytes plus notices and executable code. Enabling costs CPU during backfill and local disk space proportional to passages. Settings can measure allocated SQLite pages on demand. A broad corpus with many worksheet cells or short paragraphs may generate far more vectors than files. Estimate time from passage count and measured throughput on the intended device. Pause or narrow eligible folders during heavy work.

One worker yields between small commits. A foreground request takes priority. The 20-second idle timeout avoids repeated cold starts while typing. Anonymous memory mappings return large weight buffers to the OS on eviction. See [semantic measurements](BENCHMARKS.md#semantic-retrieval-and-encoding) for the separate quality, scale and real inference protocols. Existing keyword, startup, memory and size gates still apply.

## Phase 10 checkpoint and visual costs

PR #14 recorded 1.41% Windows idle CPU and a 4.03 s hosted Linux cold launch versus 929 ms warm. The Linux engine fell to 10.86 MB after MiniLM eviction and Windows to 10.33 MB. Desktop totals include the WebView and prior interaction. Engine numbers alone cannot explain the desktop excess. Keep cold launch, post-workload recovery and idle process-tree budgets open. The previous Windows NSIS was 326,527,796 bytes. No Phase 10 macOS installer measurement was available because runner acquisition failed.

Phase 11 keeps model loading off startup, retains MiniLM's 20-second eviction and uses 10 seconds for TinyCLIP. Background encoders and OCR share admission. An indexed selective predicate can now route either vector query to exact scoring of a bounded subset. Broad filters can still miss neighbors. Track candidate quality separately from [physical inference](BENCHMARKS.md#visual-retrieval). No platform threshold or comparison baseline changes.

## Phase 12

Phase 11 Windows installed-application verification passed, but the later supplementary desktop profile failed. While reading thread counts, a disappearing process could leave RSS and CPU in a group without a process count. The summary then indexed a missing key. The collector now commits a group only after required reads succeed for its members. Unavailable optional metrics are omitted for the whole group on that tick. A missing group makes its interval unavailable. Equal counts with different PID and creation-time sets, decreasing counters and missing measurements cannot produce cumulative deltas. Sparse detailed memory samples still use observed values only. Mandatory workload checks remain in force.

The Phase 11 local mixed-model peak was 160.51 MB. Smart reuses the same workers, admission and 10/20 second eviction deadlines. Both models can be resident for unrestricted descriptions. Metadata queries and explicit syntax avoid model initialization. No additional model assets are installed. Existing startup, idle, active WebView memory and historical relative size issues remain open. Compare [separate engine and desktop measures](BENCHMARKS.md#combined-search).

## Floating search

The suggested warm activation goal is 100 ms to visibility and input readiness. Report cold activation separately. See the [workload](BENCHMARKS.md#floating-search-workload) for measurement boundaries. Shortcut registration does not construct the second WebView, open a second index or initialize a model. The launcher debounces typed keywords by 55 ms and other modes by 145 ms. An empty field starts no query. One serial thumbnail loop serves at most eight displayed results with a maximum of 200 KiB of raw display pixels, excluding WebView and decoder overhead.

A hidden WebView still costs substantial process memory. The mode-dependent one-shot eviction trades repeat activation latency for recovery, including on systems that retain WebKit processes. Measure the main application, short reuse interval and post-destruction plateau separately. The existing desktop budget and comparative baseline issues remain open.

## Phase 14 resource management

Local Linux x64 release runs on the same Codex Xvfb machine (AMD EPYC 9V74, five visible cores, 33 GiB). Phase 13 uses ba0f895 and the matched launcher profile at 369f22a. Phase 14 uses 81fac21. See [resource modes](RESOURCES.md) and the [benchmark protocol](BENCHMARKS.md#resource-modes). Initial figures use the protocol median. First-session figures use a single interval. CPU is percent of one core. RSS counts shared pages more than once across processes. Linux PSS apportions them. Missing samples are dashes. Single runs include host and cache variability.

### Where the memory went

The Phase 13 [hosted review](https://github.com/SoloDevAbu/offline-personal-search-engine/pull/17) found 337 MB Windows and 447 MB Ubuntu idle RSS, 450 and 511 MB while searching, and 818 MB peak with the Ubuntu launcher. The first Windows fresh sample attributed about 35 MB to the host and 305 MB to child processes. Locally, WebKit accounted for about 68 MB of the 84 MB increase from the first session to active search. Process accounting cannot split the React heap from native WebView allocations. The initial high footprint predates loading any optional weights. Adding model, OCR child, parser or monitor measurements to these desktop numbers would double count separate experiments.

The floating WebView previously missed the main window's software painting policy on GPU-less Linux. With the same guard on both, two Phase 14 runs peaked at 586 and 587 MB versus 699 MB in Phase 13. Both fell back to about 402–403 MB after disposal. Balanced kept the window for about 7.94 seconds after the last hide marker. Median warm input readiness was 39 ms. Recreation took 491 ms. This supports keeping a short reuse interval for repeated invocations. It does not establish an optimal interval on hardware with a GPU.

Initial CPU and second-round search RSS fell in this run. The main idle footprint barely changed, and six-cycle cooldown RSS increased by about 7 MB. The 120 MB idle and 200 MB search targets remain open even with proportional accounting. Populated restart and shortcut samples exceeded the 0.5% CPU goal. Hidden CPU covers a shorter, less settled interval and increased. Xvfb did not confirm minimization. True minimized behavior, physical battery transitions, sleep/wake, OS pressure signals and sustained frame rates require device evaluation.

| Local Linux release                               |                  Phase 13 |                  Phase 14 |
| ------------------------------------------------- | ------------------------: | ------------------------: |
| Cold / warm launch ms                             |       1,333.66 / 1,052.36 |       1,299.05 / 1,111.71 |
| SQLite initialization ms                          |                      5.81 |                      4.73 |
| Initial idle CPU % / RSS MB                       |             0.77 / 384.88 |             0.26 / 385.02 |
| First session host / WebKit / other RSS MB        |   148.24 / 182.75 / 54.20 |   148.72 / 182.96 / 54.09 |
| First session CPU % / RSS / PSS MB                |    1.17 / 385.19 / 257.46 |    0.39 / 385.78 / 258.45 |
| Second active search host / WebKit / other RSS MB |   164.28 / 250.69 / 54.25 |   165.01 / 228.85 / 54.15 |
| Second active search CPU % / RSS / PSS MB         |   73.28 / 469.22 / 332.63 |   74.98 / 448.01 / 320.35 |
| Populated restart CPU % / RSS / PSS MB            |    9.35 / 397.21 / 269.66 |    5.26 / 397.33 / 270.33 |
| After six cycles CPU % / RSS / PSS MB             |    0.55 / 429.19 / 299.35 |    0.37 / 436.30 / 306.00 |
| Minimize request CPU % / RSS / PSS MB             |    7.52 / 431.46 / 301.52 |    6.90 / 438.70 / 308.50 |
| Minimization confirmed                            |                     False |                     False |
| Scroll p95 / p99 ms                               |                   13 / 24 |                   14 / 15 |
| Launcher off / on startup ms                      |       1,312.06 / 1,177.94 |       1,056.00 / 1,132.00 |
| Launcher cold / median warm visible ms            |            663.73 / 54.44 |            326.64 / 28.34 |
| Launcher cold / median / worst warm ready ms      |   676.17 / 65.26 / 170.45 |    338.26 / 38.91 / 50.08 |
| Launcher cold / median warm to results ms         |           454.50 / 195.66 |           241.71 / 185.34 |
| Concurrent main median / max ms                   |            41.00 / 126.00 |             40.00 / 63.00 |
| Shortcut off / on / peak RSS MB                   |  391.42 / 391.06 / 698.78 |  391.45 / 391.37 / 586.98 |
| Hidden / recovered RSS MB                         |           693.44 / 403.14 |           586.09 / 402.98 |
| Off / on / hidden / recovered CPU %               | 8.14 / 8.30 / 2.41 / 1.44 | 5.28 / 7.08 / 6.08 / 0.78 |
| Observed hidden lifetime / recreated focus ms     |                     — / — |         7,940.12 / 490.84 |
| Filename p95 at 100K / 1M ms                      |              4.28 / 30.43 |              6.56 / 18.07 |
| Live 1K / 10K additions per second                |       1,801.24 / 3,743.79 |       2,126.07 / 4,463.17 |
| Live search p95 ms / idle CPU % / idle DB changes |           5.62 / 0.00 / 0 |           3.44 / 0.00 / 0 |
| Preview peak / closed MB                          |              15.53 / 9.23 |              15.24 / 9.41 |
| OCR batch files/s / keyword p95 ms / peak MB      |       9.57 / 1.38 / 29.81 |      12.39 / 0.85 / 30.00 |
| Semantic per second / concurrent keyword p95 ms   |              20.49 / 0.50 |              19.73 / 0.65 |
| Semantic warm p95 ms / active / unloaded MB       |      15.22 / 66.44 / 9.68 |      12.92 / 69.24 / 9.70 |
| Vision per second / concurrent keyword p95 ms     |              10.47 / 0.99 |              11.17 / 1.45 |
| Vision warm p95 ms / active / unloaded MB         |      9.58 / 73.28 / 15.39 |     10.76 / 73.63 / 15.74 |
| Smart warm p95 ms / active / unloaded MB          |    20.76 / 143.87 / 29.29 |    23.45 / 142.85 / 28.27 |
| Frontend / executable bytes                       |         289530 / 18311424 |         291957 / 18416832 |

| Policy       | Rebuild files/s |  CPU % | Keyword p95 ms | Searches | Pause sample ms |
| ------------ | --------------: | -----: | -------------: | -------: | --------------: |
| Balanced     |       14,494.95 |  90.53 |           2.93 |     7.00 |            5.15 |
| BatterySaver |        1,058.57 |  23.96 |           3.01 |    85.00 |            5.12 |
| Performance  |       13,555.27 | 105.80 |           4.25 |     7.00 |            5.19 |

### How to read the results

All five database tiers ran. Both gated scales reported empty keyword and advanced miss lists. Compared to the previous run, 100K filename, visual and Smart warm p95 increased and text embedding throughput decreased. Background keyword latency remained under 1.5 ms during each isolated inference workload. Smart active memory fell to 28.27 MB after eviction in the standalone engine. These separate measurements cannot predict desktop memory under continuous mixed use.

The new rebuild test uses 1,281 real files with concurrent search in a fixed order. The pause column times admission into the waiting state, including the test's observation delay. Saver lowered average CPU demand and throughput. Energy use was not measured. Performance's shorter inference delays offer no inherent benefit on this text-only rebuild. Balanced and Performance finished with only seven search samples each. Treat their p95 as the observed maximum. Do not extrapolate the difference to long imports.

Local `pnpm verify:full` passed all 15 stages at 81fac21. The frontend grew by 2,427 bytes and the Linux executable by 105,408 bytes. The 300,000-byte frontend and 50 ms SQLite initialization gates held. `pnpm perf:compare` exited 1 because `benchmarks/linux-x64-e9bbe607f0ac-full.json` is absent. Historical relative comparisons against 197,652 frontend bytes (+5%) and 13,105,864 executable bytes (+10%) still exceed limits. No new baseline is approved.

### Native verification follow-up

The first Windows run at 4667c1b took 51.025 ms for SQLite initialization against the 50 ms limit. [Phase 13](https://github.com/SoloDevAbu/offline-personal-search-engine/pull/17) reached 49.045 ms on a different machine key. This isolated benchmark opens 25 fresh databases without the scheduler. Fresh creation now defines the four later columns up front, eliminating table alterations and their schema parsing. Existing databases still use the same migrations. The schema, journal and synchronous policies are unchanged. Three consecutive local release benchmark medians before the change were 5.45, 5.06 and 5.19 ms. The first rebuilt run was 5.25 ms, followed by 4.27, 3.98 and 4.44 ms. These Linux timings do not predict the Windows gate.

Two macOS attempts returned only 19 real idle readings in a four-second interval. One occurred on the feature run, one on startup. Both processes reported ready and exited cleanly. The old logs do not distinguish timer drift from collection delay. The test harness now requests periodic kernel wakeups and records the longest sampling gap and tree read. The 100 ms cadence, measurement window and minimum of 20 samples remain unchanged.

## Desktop resource measurements for Phase 14.1

Local Linux release measurements use the same `linux-x64-e9bbe607f0ac-full` key, EPYC 9V74, 5 logical cores, 33 GiB class, private Xvfb, v1 protocol and 1,200 physical desktop fixtures. The Phase 14 measurement commit `5c382c8` has the same tree as merge `bad8388`. The Phase 14.1 application is `2551799`. Changes are signed relative to Phase 14 with positive numbers indicating increases. These are individual observations on shared hardware. No new baseline is approved.

| Local release metric               |   Phase 14 | Phase 14.1 |  Change |
| ---------------------------------- | ---------: | ---------: | ------: |
| Frontend bytes                     |    291,957 |    292,892 |   +0.3% |
| Executable bytes                   | 18,417,088 | 18,419,840 |   +0.0% |
| Cold start ms                      |   1,274.66 |   1,472.06 |  +15.5% |
| Warm start ms                      |   1,065.64 |   1,184.76 |  +11.2% |
| IPC ms                             |      12.00 |      25.00 | +108.3% |
| Second frame ms                    |     187.00 |     228.00 |  +21.9% |
| SQLite ms                          |       5.22 |       7.05 |  +35.0% |
| Idle CPU %                         |       0.26 |       1.00 | +291.6% |
| Idle RSS MB                        |     384.45 |     380.79 |   -1.0% |
| Empty host RSS MB                  |     148.79 |     142.67 |   -4.1% |
| Empty WebKit RSS MB                |     184.13 |     184.17 |   +0.0% |
| Search RSS MB                      |     443.74 |     438.49 |   -1.2% |
| Search USS MB                      |     235.81 |     227.37 |   -3.6% |
| Search PSS MB                      |     310.81 |     303.18 |   -2.5% |
| Search host RSS MB                 |     165.98 |     166.88 |   +0.5% |
| Search other RSS MB                |      53.81 |      54.74 |   +1.7% |
| Search WebKit RSS MB               |     223.95 |     216.87 |   -3.2% |
| Populated RSS MB                   |     397.02 |     394.91 |   -0.5% |
| Hidden RSS MB                      |     398.48 |     401.10 |   +0.7% |
| Minimize request RSS MB            |     429.72 |     432.79 |   +0.7% |
| Cooldown RSS MB                    |     431.25 |     431.63 |   +0.1% |
| Early recovery RSS MB              |     434.42 |     430.86 |   -0.8% |
| Late recovery RSS MB               |     435.21 |     433.49 |   -0.4% |
| Scroll p95 ms                      |      14.00 |      14.00 |   +0.0% |
| Interaction p95 ms                 |      95.00 |     116.00 |  +22.1% |
| 100K filename p95 ms               |       4.42 |       6.88 |  +55.7% |
| 1M filename p95 ms                 |      11.26 |       8.31 |  -26.2% |
| Launcher warm visibility median ms |      12.65 |      20.21 |  +59.7% |
| Launcher cold focus ms             |     382.18 |     418.91 |   +9.6% |
| Launcher warm focus worst ms       |      41.55 |      43.59 |   +4.9% |
| Launcher warm focus median ms      |      23.56 |      34.81 |  +47.8% |
| Concurrent main search median ms   |      37.00 |      43.00 |  +16.2% |
| Launcher peak RSS MB               |     584.99 |     592.27 |   +1.2% |
| Launcher hidden RSS MB             |     583.42 |     589.43 |   +1.0% |
| Launcher recovered RSS MB          |     402.09 |     406.23 |   +1.0% |

### What accounts for the cost

With the same engine and window, the minimal probe and empty app measured 358.75 and 380.79 MB RSS, 235.04 and 256.22 MB PSS, 167.01 and 188.05 MB USS, and 0.26% CPU each. Of the 22.04 MB RSS difference, 21.02 MB was in WebKit. The control already exceeded both desktop memory targets even by PSS. The Rust host process also contains native UI libraries. Process RSS is distinct from engine allocations and can double count shared pages.

The first full launch spent 262 ms reaching native setup, 10.9 ms opening the engine and under 1 ms combined on resource policy, listeners and shortcuts. The WebView reached module entry at 60 ms, mount at 171 ms and the second frame at 243 ms on its own clock. These intervals overlap. The control's second frame was earlier than the empty app's (69 vs 223 ms), yet its process-to-ready time was longer (1,280 vs 1,175 ms). A single cold start cannot isolate JS cost.

In 31 alternating empty-database checks, reusing the writer reduced readiness p50 from 0.600 to 0.243 ms and p95 from 0.848 to 0.451 ms. This saves connection work without increasing the engine's connection count. It cannot explain hundreds of milliseconds of startup variance. Twenty progress updates now cause zero redundant renders of both navigation and input, previously 20 each. In a 200-line fixture with 96 scroll events, selected-preview reads fell from 22 to zero, elements inside code from 202 to two, and both highlights remained. A re-entering thumbnail issued one request instead of two. These are deterministic React tests. The native trace still updated the virtual list 22 times and scroll p95 stayed at 14 ms. Interaction p95 rose, including presentation p95 from 19 to 36 ms, with IPC p95 unchanged at 11 ms.

To investigate the slower startup, a separate fresh-profile experiment alternated order across six pairs of Phase 14 and Phase 14.1 release probes on the same isolated display. Conventional paired-run medians were 1,133.66 vs 1,102.71 ms to ready (−2.7%), 387.13 vs 380.14 MB idle RSS (−1.8%) and 0.000 vs 0.514% initial CPU. The OS counter resolution was about 0.26 percentage points over these short windows. The startup slowdown did not reproduce consistently. CPU still missed the target. The supplemental results do not replace the full run.

### Recovery and unresolved costs

The six-window early-to-late RSS change rose from +0.79 to +2.64 MB. Phase 14.1 PSS grew 2.28 MB and USS 1.85 MB. Live DOM counts ended unchanged across both the six recoveries and three preview cycles. No JS heap reading was available on WebKitGTK. The launcher received native focus seven times and returned from 589.43 MB hidden to 406.23 MB after disposal. The 100 ms warm target held. Retain Phase 14's disposal timing. Xvfb accepted minimize requests without confirming a minimized window. The monitored index reached 1,201 records before restore and the selected preview and query survived.

Restored idle averaged 3.10% of one core over 21.65 s (host 1.11%, WebKit 1.99%). The first half measured 6.19% and the second had no measurable CPU delta. There were zero app, result or list renders, snapshot deliveries, dispatched searches or measured writes over this interval. This separates transient native or rendering work from recurring React work. The initial idle CPU and memory targets remain open. The evidence does not justify destroying the WebView, changing acceleration or suspending the main event loop. Recheck native composition and process-private allocations on dedicated hosts before considering a lighter native shell. For Phase 15, first separate query scheduling, serialization and presentation under concurrent indexing, then profile SQLite cache and retrieval costs at scale.

## Phase 15 database experiments

Local release probes on Linux x64, alternating binaries on the same host. The following are medians and do not replace any reviewed baseline. Negative time or byte changes are reductions.

| Operation                                    |      Before |       After | Change |
| -------------------------------------------- | ----------: | ----------: | -----: |
| Fresh SQLite open, 4 × 25 trials             |   13.115 ms |    4.513 ms | −65.6% |
| 512 inserts, 7 pairs                         |    92.16 ms |    68.92 ms | −25.2% |
| 512 timestamp edits, 7 pairs                 |    61.32 ms |    24.29 ms | −60.4% |
| Timestamp edits, WAL                         | 2,117,712 B |   383,192 B | −81.9% |
| 512 changed bodies, 7 pairs                  |    61.99 ms |    66.77 ms |  +7.7% |
| Changed bodies, WAL                          | 2,039,432 B | 2,105,352 B |  +3.2% |
| Unrelated live update during import, 5 pairs |    1,354 ms |      191 ms | −85.9% |
| 1,600-file import with live event            |    1,339 ms |    1,555 ms | +16.1% |
| 96 unchanged metadata-only images            |    2,062 ms |      109 ms | −94.7% |

The storage comparisons isolate each change. Linux tracing found separate rollback journal and WAL commits during bootstrap. Publishing the empty schema reduced observed synchronization calls from seven to two. A header-only experiment was inconclusive. Fresh-open p95 changed from 56.526 to 53.165 ms and p99 from 147.232 to 303.114 ms during variable storage stalls. The 50 ms gate uses the original 25-sample median. A faster median does not bound filesystem stalls or establish Windows performance.

Equal-body checks avoid tearing down unchanged FTS postings. Comparing existing bodies costs time on full replacements. An experimental FTS replace statement increased replacement time from 51 to 74 ms in an earlier paired run and was dropped. The Battery Saver import test measures a real live write after the first batch. Sharing admission shortens the delay for an unrelated root at some cost to import completion. Overlapping roots still serialize.

On a million-row synthetic copy, clustered snippet retrieval changed from repeated FTS row-ID probes to one bounded FTS range with residual membership. An ordered index walk can now satisfy broad recent sorts. Sparse required terms avoid materializing a broad first posting list. Broad mixed-field intersections with relevance scoring and overlapping OR branches can still take hundreds of milliseconds or longer. Preserve exact scoring and complete pagination when evaluating further work. See [benchmark methods](BENCHMARKS.md) for stage and storage definitions.

## Privacy operations

The storage inventory runs only on request using an independent read-only connection. Aggregate dbstat accounting can read many database pages. It is serialized separately from searches and interrupted when privacy changes. No per-file list crosses IPC. During revocation, both search surfaces temporarily lose index access until all cleanup batches commit. See the [measurement protocol](BENCHMARKS.md#privacy-operations). Integrity and compaction are manual and can take longer than ordinary search. The existing initialization, latency, memory and bundle gates remain unchanged.

## Phase 17 display costs

Measure the sum of every production file in dist, including the launcher and shared assets. Phase 16 recorded 298,864 bytes. The first Terser-only build on the same source measured 295,534 bytes. To make room for accessibility controls, the production build also shortens an explicit allow-list of private React DOM reconciler properties. Public hooks, DOM attributes and IPC keys must stay unchanged. Recheck the allow-list whenever updating React and verify minified interactions in both WebViews. Private field names in production debugging tools can differ. Development builds retain the original fields. The Phase 17 Linux production build measured 299,024 bytes (+160 bytes, 976 bytes below the absolute gate). The original relative comparison is still exceeded.

Appearance controls mount only in Settings. Resizing uses the existing list and displayed page. No startup storage report, model, extra query or indexing restart is required. A rule sample is bounded independently of library size. Cancellation latency for a storage report depends on the next SQLite progress boundary. Keep all desktop resource, scrolling, launcher, storage, query and bundle comparisons visible.

## Offline verification cost

Run `cargo run --locked --release -p licensing --example activation_cost` on an idle host. It measures 200 missing checks, 1,000 signature and payload verifications, 100 synced atomic installs and 1,000 reopens of one synthetic bundle in a temporary directory. JSON reports first, median and p95 in microseconds. Record process CPU and peak RSS separately from desktop startup and renderer memory. Cache state and sync costs vary. The developer build skips the startup receipt read. The commercial path performs one read and verification and reuses the result across searches. No license model, service or polling.

Production JSX imports bind the existing React runtime functions once so Rollup can shorten repeated call sites. On Phase 17 source this reduced the full raw asset sum from 299,024 to 296,469 bytes. The Phase 18 UI brought the sum to 298,854 bytes. Include both windows and every shared file. The absolute gate is 300,000 bytes and the original relative baseline remains exceeded.
