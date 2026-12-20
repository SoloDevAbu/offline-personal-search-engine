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
