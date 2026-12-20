# Measurement protocol v1

Set BENCH_CLASS to identify dedicated hardware or virtualization (Codex uses codex-xvfb). Reports in reports/{smoke,native,full}.json include raw samples, counts, upper medians, build and host provenance. Use pnpm perf:compare after a full run or pass current and reviewed baseline JSON paths explicitly. Comparison refuses mismatched machine keys, sample counts and protocols. It flags bundle growth over 5%, binary growth over 10% and SQLite medians over twice the reviewed value. Inspect other deltas manually. Copy a representative report into benchmarks under its key only after explicit review. Never regenerate a baseline to hide failure.

Smoke measures all uncompressed Vite output and 25 fresh temporary WAL databases in an optimized Rust bench. Each query sample averages 100 schema version reads. FTS5 is a functional prerequisite outside the query timer.

Full also sizes the production executable and launches an instrumented release four times. First process is a cold proxy without flushing OS caches. Warm samples reuse filesystem caches. Startup runs from spawn through a visible window and React reporting after two animation frames. Render time is navigation to this callback including IPC. IPC includes actual storage work. The probe requests normal window close at six seconds. Every launch must exit cleanly.

psutil samples the process and recursive children every 100 ms, including WebView children where visible. Peak is sampled summed RSS. Idle averages RSS and sums positive CPU time changes between 1.5 and 5.5 seconds after readiness. Shared pages can count multiple times, detached helper processes may be absent and short runs have limited CPU resolution. Do not extrapolate these values across OSes.

## Search workloads

pnpm bench:quick uses 1,000 synthetic records. pnpm bench:search covers 1,000, 10,000, 100,000, 500,000 and 1,000,000. Verification already runs the appropriate command. Use Python 3.11+ with psutil. The Rust workload runs in release mode. reports/search.json separates database-only samples from a 1,000-file temporary filesystem scan. The latter includes text extraction, queries during indexing, unchanged and ten-file rescans, and cooperative cancellation. Sampled CPU is process time relative to elapsed time. First/last/peak RSS include allocator retention. Sampling every 10 ms can miss brief peaks.

Immutable synthetic SQLite snapshots live under ignored benchmarks/datasets, keyed by schema, generator revision, seed, OS, architecture and tier. Increment generator revision whenever generation or layout changes. Use only locally trusted caches. SHA-256 detects accidental changes. Each tier copies the verified smaller snapshot and adds the delta. Throughput is cumulative records divided by original generation time excluding copies and checksums. Cached generation timings are historical. Queries run on isolated copies. The dbstat footprint excludes primary file and FTS body pages where available.

Each query family reports nearest-rank p50/p95/p99 of 25 first-page requests. Filename probes vary the numeric term. Other queries repeat to include warm paths. Plans are representative index lookups. SQL latency excludes IPC and painting. Review targetMisses separately from absolute Phase 0 gates.

The original four-launch sample set is unchanged. Supplementary full-processes.json separates backend and child RSS without removing either from the total. A fifth isolated feature run drives React against synthetic files. interaction.json reports input dispatch to observable painted matches (including debounce and observation delay), synthetic scroll frame intervals and process metrics after interaction. It is not physical keyboard or target-device evidence.
