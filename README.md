# Offline Personal Search Engine

Proprietary offline desktop search. Use **Add Folder** to select local files. The index persists across launches. Use Indexed Locations to pause, resume, disable, remove, rescan or rebuild. Live updates are off by default. Turn them on for individual folders under **Indexed Locations** to keep results current while the app is open. Pause updates independently of scans. Resume or use **Sync now** to recover missed changes. If a drive is unavailable, reconnect the original before retrying. The [local index](docs/PRIVACY.md) may include sensitive text.

![Native desktop search](docs/phase1/results.png)

## Search

Ctrl/Cmd + K or F focuses search. Arrow keys select results, Enter opens allowed files and Escape clears the query. Empty input browses recent files. Settings includes diagnostics, appearance and indexing controls.

- Try `report`, `project proposal`, `"distributed systems"` or `ext:txt "distributed systems"`. Terms combine with AND. Quote literal colons and phrases. Unknown filters and unmatched quotes produce errors. Limit queries to eight terms and 512 UTF-8 bytes.
- Combine `ext:pdf`, `type:image`, `type:document`, `modified:today`, `modified:yesterday`, `size:>10MB` or `size:<1GB`. Categories also include video, audio, archive and other. Dates use local midnight. Week and month cover the last 7 and 30 calendar days. Size suffixes use powers of 1024.
- Case-insensitive filenames rank exact, prefix, token boundary then substring, followed by text then parent path. One- and two-character terms use filename prefixes and full text tokens. FTS punctuation is literal in names and tokenized in contents. No general regular expressions or raw FTS syntax. Counts show a page range and + when more exist.
- Plain text includes TXT, Markdown, CSV, JSON, XML and common code. UTF-8 and BOM-marked UTF-16 are supported. The default prefix is 256 KiB, configurable from 0 to 2048 KiB. Binary, malformed and unsupported content retains metadata. No PDF, Office or media parsing.

Start with [environment setup](docs/ENVIRONMENT_SETUP.md). Run `pnpm run setup`, `pnpm verify` and `pnpm desktop:dev` at the repository root. The browser alone cannot access Rust.

See [development](docs/DEVELOPMENT.md), [architecture](docs/ARCHITECTURE.md), [tests](docs/TESTING.md), [performance](docs/PERFORMANCE.md), [packaging](docs/PACKAGING.md), [CI costs](docs/CI_COSTS.md), [privacy](docs/PRIVACY.md), [dependencies](docs/DEPENDENCIES.md) and [roadmap](docs/ROADMAP.md).
