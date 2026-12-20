# Architecture

React renders one status view. A typed service calls a single parameterless Tauri command. The adapter resolves the OS app-local directory, reads package metadata and dispatches diagnostics off the UI thread. Only the probe build adds a measurement callback. No plugin permissions are granted.

The UI-independent search-core crate manages validation and redacted failures. Storage owns short-lived bundled SQLite connections with WAL, a two-second busy timeout, immediate migration transactions and a schema version guard. Version 1 reserves the version marker only. A temporary FTS5 table is rolled back after a bound query. Connections close before returning. No polling or background workers remain.

Future million-file support should use bounded worker queues, cancellation, batched writes, incremental migrations, paginated results and virtualized lists. Keep bulk data behind the Rust boundary and validate scalability before enabling each stage.
