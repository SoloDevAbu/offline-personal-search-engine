# Phase 1 architecture

## Project map

- React in src/app/App.tsx manages onboarding, locations, preferences and diagnostics. Results.tsx owns input debounce, latest-response checks, keyboard navigation and a window of up to 24 rows within one 60-record page. src/services defines IPC shapes.
- src-tauri/src/lib.rs resolves app-local paths, hosts native pickers and file actions, and sends sequenced snapshots through one Tauri channel. No plugin permissions. Probe-only commands are excluded from production.
- crates/search-core/src/engine.rs coordinates scans and user controls independently of Tauri. extract.rs handles file classification and bounded decoding.
- crates/storage/src/schema.sql and lib.rs own SQLite migration, prepared statements and file identity. search.rs constructs ranked, parameterized queries. See [search syntax](../README.md).
- scripts/{setup,validation,benchmarks,packaging} drive local workflows. See [testing](TESTING.md).

## Persistence and concurrency

foundation.sqlite migrates schema 0 or 1 transactionally to version 2. Unknown versions are rejected. One mutex serializes production writes. A separate read-only connection searches committed WAL snapshots, with SQLite progress interrupting superseded queries. Diagnostics use a short independent connection. Search results are ordered deterministically for an unchanged index. Concurrent commits can shift offset pages.

Stored path keys are Unix bytes or little-endian UTF-16 on Windows. Display conversions can be lossy. One file row per path links to multiple locations. Unlinking the final owner removes metadata and both FTS postings. Content is stored only in docs. The external-content names index uses trigrams for substrings of at least three characters. Ordered rank groups let common single terms stop after one page. Multi-term queries intersect candidates and sort by first-term relevance. Explicit sorts and broad intersections can cost more.

## Scan lifecycle

Native selection queues up to 128 distinct locations. A single on-demand worker streams walkdir entries without following links. It commits at 128 items, about 2 MiB of text or 250 ms between entries, then reports progress at most four times per second plus transitions. Generation checks reject obsolete batches. No polling or monitoring runs at idle.

Rescan reuses size, nanosecond modification timestamp and identity (Unix device/inode or Windows creation time fallback). Rebuild forces extraction. Resume restarts traversal, reusing committed rows unless rebuilding. Pausing stops at a cooperative boundary. After unexpected exit active jobs become Interrupted. Rescan manually to resume. Only a complete error-free walk of the original accessible root reconciles missing links using temporary SQLite IDs. Changing exclusions or the text cap clears existing links and queues fresh scans. See [privacy](PRIVACY.md).

## Phase 1.1 interactive work

Results uses a 24 ms initial delay, 72 ms for edits less than 110 ms apart, immediate empty browsing and 60 ms for background refreshes. Each dispatched search has a monotonically increasing client ID. Both cancellation and dispatch advance a high-water mark. The reader rejects delayed requests before execution and checks for supersession during SQLite work. React also discards obsolete responses. Native searches, file actions and potentially large location and preference writes run on the blocking pool. The writer remains serialized.

Scroll updates move in four-row steps within the existing 24-row window. Rows and the inspector are memoized. A stable keyboard listener reads committed state. Progress revisions use changed-file batches and transitions. Refreshes keep the selected ID if present and preserve the page and scroll position. The selected record can move outside the page when other files change.

For simple ASCII words without metadata predicates, an FTS check can establish that the leading term occurs only in document text. In that case deep single-term relevance searches skip postings before joining file records. For the first two pages of supported ordered queries, try 384 candidates in index order. Intersect by row ID where IDs are close, otherwise probe individual documents for a single term. Use the general plan unless the ordered prefix contains the page plus lookahead. The proof, lookups and fallback use one read transaction. Narrowing work never limits the set of eligible matches. For long documents with a complete single word near the start, show the matching opening excerpt. Other matches keep FTS snippet scoring.

On Linux without a DRM render node or /dev/nvidia0, prefer WebKit software painting to accelerated compositing on software rasterizers. Respect WEBKIT_FORCE_COMPOSITING_MODE. A virtual display may expose a primary card without any render node. This device check is a heuristic. Keep the compositor default on directory read errors except a missing directory. Windows and macOS graphics settings are unchanged.
