# Performance review

Use pnpm perf:smoke for each change and pnpm perf:full for release measurements. Inspect [methodology](BENCHMARKS.md) and [budgets](PERFORMANCE_BUDGETS.md). Run on idle native target hardware before distribution. Preserve regression tests.

The release profile keeps optimized Cargo defaults and strips debug information. No whole-program LTO or single codegen unit penalty during local builds. Check raw executable bytes and startup together when evaluating future profiles. SQLite runs only on launch or explicit refresh. No indexing workers, recurring timers, network calls or caches are needed. Investigate WebView process sharing, graphics backends and settling time before attributing Linux RSS to Rust. Use OS disk tracing to investigate sustained idle writes.

## Initial Linux evidence

The Codex Xvfb baseline at 69f628c recorded 1.18 s first launch and 1.20 s warm, 5 ms diagnostic IPC, 288 ms navigation through rendered status, 197,652 frontend bytes and 13,105,864 executable bytes. A separate first exploratory launch took 3.06 s. No reliable cold-cache guarantee follows from these samples.

Idle CPU 1.78% and summed RSS 469.6 MB missed the 0.5% and 120 MB objectives. Peak summed RSS reached 470.2 MB (upper median across four launches). Investigate on Windows and M1 before expanding background work. These measurements are retained for regression review, not accepted as shipping targets.
