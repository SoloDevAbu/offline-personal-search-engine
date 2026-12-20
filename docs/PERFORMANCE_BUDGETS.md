# Performance budgets

benchmarks/budgets.json v1 gates raw frontend bytes below 300,000, median SQLite open and initialization below 50 ms and simple cached version reads below 0.5 ms. Exceeding a gate fails smoke and full runs. Never relax limits to pass.

Track first startup below 1.5 s, idle CPU below 0.5% of one core and idle RAM below 120 MB. Report misses explicitly. These remain advisory on shared, virtualized machines. Require measurements on dedicated Windows and Apple Silicon before declaring success. Keep idle disk activity minimal.

Phase 1 targets include normal search below 200 MB, smooth 60 FPS scrolling, p95 under 50 ms at 100,000 files and under 150 ms at one million. Bound indexing resources and preserve responsiveness during indexing. See BENCHMARKS.md for the implemented workloads.
