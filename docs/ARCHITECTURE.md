# Architecture

## Project map

- src/main.tsx → src/app/App.tsx → src/services/diagnostics.ts owns presentation and typed IPC calls.
- src-tauri/src/main.rs → lib.rs owns command registration, path resolution and lifecycle. Check tauri.conf.json and capabilities before changing permissions.
- crates/search-core owns independent backend logic. crates/storage owns SQLite, migrations and FTS5 checks. No production index exists.
- scripts/{setup,validation,benchmarks,packaging} drive local workflows. Tests live alongside source, in Rust tests directories and tests/e2e. See [validation](TESTING.md).

## Current design

React renders one status view. A typed service calls a single parameterless Tauri command. The adapter resolves the OS app-local directory, reads package metadata and dispatches diagnostics off the UI thread. Only the probe build adds a measurement callback. No plugin permissions are granted.

The UI-independent search-core crate manages validation and redacted failures. Storage owns short-lived bundled SQLite connections with WAL, a two-second busy timeout, immediate migration transactions and a schema version guard. Version 1 reserves the version marker only. A temporary FTS5 table is rolled back after a bound query. Connections close before returning. No polling or background workers remain.

Future million-file support should use bounded worker queues, cancellation, batched writes, incremental migrations, paginated results and virtualized lists. Keep bulk data behind the Rust boundary and validate scalability before enabling each stage.
