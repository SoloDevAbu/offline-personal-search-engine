# Measurement protocol v1

Set BENCH_CLASS to identify dedicated hardware or virtualization (Codex uses codex-xvfb). Reports in reports/{smoke,native,full}.json include raw samples, counts, upper medians, build and host provenance. Use pnpm perf:compare after a full run or pass current and reviewed baseline JSON paths explicitly. Comparison refuses mismatched machine keys, sample counts and protocols. It flags bundle growth over 5%, binary growth over 10% and SQLite medians over twice the reviewed value. Inspect other deltas manually. Copy a representative report into benchmarks under its key only after explicit review. Never regenerate a baseline to hide failure.

Smoke measures all uncompressed Vite output and 25 fresh temporary WAL databases in an optimized Rust bench. Each query sample averages 100 schema version reads. FTS5 is a functional prerequisite outside the query timer.

Full also sizes the production executable and launches an instrumented release four times. First process is a cold proxy without flushing OS caches. Warm samples reuse filesystem caches. Startup runs from spawn through a visible window and React reporting after two animation frames. Render time is navigation to this callback including IPC. IPC includes actual storage work. The probe requests normal window close at six seconds. Every launch must exit cleanly.

psutil samples the process and recursive children every 100 ms, including WebView children where visible. Peak is sampled summed RSS. Idle averages RSS and sums positive CPU time changes between 1.5 and 5.5 seconds after readiness. Shared pages can count multiple times, detached helper processes may be absent and short runs have limited CPU resolution. Do not extrapolate these values across OSes.

## Future workloads

Preserve deterministic tiers of 1,000, 10,000, 100,000, 500,000 and 1,000,000 files. Key immutable synthetic fixtures by schema, generator version, seed and size. Verify content hashes before reuse. Keep them under ignored benchmarks/datasets and copy mutable state to isolated temporary databases. Use affected tiers during development and all required tiers for acceptance, including concurrent indexing and search, cancellation, memory bounds and p95 latency. No indexing benchmark is implemented in Phase 0.
