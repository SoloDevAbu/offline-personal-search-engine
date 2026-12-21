# Production inventory

| Component        | Locked version | Role                     | License                            |
| ---------------- | -------------- | ------------------------ | ---------------------------------- |
| react, react-dom | 19.2.4         | view and DOM             | MIT                                |
| scheduler        | 0.27.0         | React scheduling         | MIT                                |
| @tauri-apps/api  | 2.13.0         | typed IPC                | Apache-2.0 OR MIT                  |
| tauri            | 2.13.1         | desktop and WebView      | Apache-2.0 OR MIT                  |
| serde            | 1.0.230        | response serialization   | Apache-2.0 OR MIT                  |
| rusqlite         | 0.37.0         | database bindings        | MIT                                |
| libsqlite3-sys   | 0.35.0         | bundled SQLite with FTS5 | MIT bindings, public domain SQLite |

Review pnpm licenses list --prod --json and cargo tree --locked --workspace --target all --edges normal --prefix none --format '{p} {l}' on lockfile changes. The [Rust graph](rust-licenses.txt) includes platform alternatives and proc macros. tauri-build 2.8.1 (MIT or Apache-2.0) is build tooling.

Preserve MIT and BSD notices, Apache license and applicable NOTICE entries, Unicode terms and other attribution. Choose a permissive option where available. MPL-2.0 appears for cssparser, cssparser-macros, dtoa-short, selectors and option-ext. For distributed covered files retain notices and provide recipients corresponding source including modifications. Keep proprietary code in separate files. Review WebView2 redistribution terms and OS WebView licenses separately. Before shipping, audit actual bundled files per platform and assemble third-party notices. This metadata review is not final distribution clearance. The application remains proprietary.

The infrastructure tests declare the already locked js-yaml 4.3.3 (MIT) directly for parsing reviewed workflow templates. It remains development-only.

Phase 1 uses walkdir 2.5.1 (Unlicense or MIT) for streaming traversal with explicit exclusions, chrono 0.4.46 (MIT or Apache-2.0) for local calendar boundaries, encoding_rs 0.8.44 (MIT or Apache-2.0 plus BSD-3-Clause) for bounded decoding, libc for Unix open flags, GTK 0.19.0 bindings (MIT) on Linux and rfd 0.16.1 (MIT) on Windows/macOS for native folder selection. Preserve attribution and BSD terms. System GTK/WebKit libraries have separate distribution obligations. No new AI or document parsing dependencies.

Phase 1.1 declares the already locked webkit2gtk 3.1.0 bindings (MIT) directly on Linux to set the compositor policy. No new runtime package, plugin permission or WebView redistribution is introduced.
