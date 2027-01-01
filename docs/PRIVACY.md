# Local data

Only selected folders are indexed. Suggestions open a picker. Search is offline. No telemetry, automatic uploads, remote resources or cloud inference. The foundation.sqlite database, WAL and sidecars in application-local storage may contain sensitive paths and text. They are not encrypted by the application. Removal and clearing are logical operations without forensic erasure. Neither modifies original files. Disabled locations lose their own links. Other enabled owners retain theirs.

Default exclusions in crates/search-core/src/extract.rs include system, cache, temporary and build folders, trash, .git, node_modules, application storage, common credential directories and key extensions. Add exact file or folder names in Settings before indexing private material. Defaults are not a complete secret detector. Symbolic links, Windows reparse/offline/recall attributes, macOS dataless files and .icloud stubs are skipped. Provider-specific behavior needs native testing. Do not select remote or synced locations that may implicitly fetch data.

File actions accept only record IDs. Rust checks ownership, canonical path, current metadata and file type. Executables and unsupported open types require manual review via Reveal. Linux reveals the parent folder. Copy sends a validated path to the system clipboard, which can be shared by OS settings. An external viewer has its own privacy and network behavior. Path checks and OS handoff are separate operations. Avoid untrusted trees under active adversarial modification.

File actions recheck the root identity and repeat the authorized database lookup after filesystem checks. Extraction rechecks the path after reading to detect atomic replacements. The interval before OS handoff cannot be eliminated by path validation. Edits that preserve identity, size and modification time can escape a manual rescan. Use Rebuild to force extraction. Live file events check content even with matching metadata. For monitored PDF, DOCX, XLSX and PPTX files the engine compares a local SHA-256 fingerprint before deciding whether to parse again.

Monitoring requires explicit consent for each folder and only runs while the application is open. Pause or turn it off to release watches. Missed changes are checked after resume or restart. Raw native events grant no authority. The engine filters excluded paths and validates ancestors, root identity, location epoch and metadata before publishing changes. Application storage, including sidecars, is excluded. Watch errors show a generic message without exposing native paths. Notifications stay inside the desktop process. No event journal is retained.

Disconnected roots retain their records. Reconnect the original folder and use Sync now. A different root requires removal and a new picker authorization. Windows uses the existing creation-time identity fallback, which can collide. Avoid hostile, remote or virtual filesystems where path identity or event delivery is unreliable. A missed notification with no operating-system loss signal requires Sync now or a manual rebuild.

Advanced search uses the existing read-only index. Location conditions reference membership IDs and path expressions match indexed parent strings. Neither grants access. Suggestions use local indexed names and extensions only. Typed expressions and corrections are neither saved as history nor logged. The desktop receives up to one result page, bounded snippets and small suggestion lists. Displayed content, names and suggestions can be sensitive. The synthetic test harness reports aggregate times and generated-data examples only.

PDF text, page separators and a local content fingerprint can persist in the same unencrypted index. The parser receives one open input handle. It does not request passwords, extract protected text, execute document actions, render pages, open attachments or retrieve external objects. No paths or PDF diagnostics are printed by the worker. It is a crash and resource boundary running with the application's OS privileges. It does not provide a separate OS security principal or general filesystem sandbox. Parser allocation limits cover Rust heap requests and exclude executable mappings, native libraries and stack. Removing indexed files is logical deletion. Opening the original in an external viewer remains a separate explicit action.

## Office content

Enabling text indexing also covers previously indexed DOCX, XLSX and PPTX files. Stored passages can contain sensitive data, including speaker notes, headers, footnotes, worksheet names and cached formula results. They share the local unencrypted database, WAL and deletion limitations of PDF text. Exclude sensitive locations before indexing. Monitoring stays off until enabled for a location.

The worker never unpacks files to disk. It rejects unsafe ZIP paths, links, overlaps, DTDs and unknown entities. External relationships, macros, scripts, attachments and data connections are never invoked. Protected packages are skipped. Editing restrictions on readable XML differ from file encryption. The reader skips identifiable hidden sheets, rows, columns, explicitly hidden text, hidden slides and selected hidden formats. Inherited formatting, custom rendering and application-specific concealment may be indistinguishable from visible content. Hiding a value is insufficient for redaction. Temporary lock files starting with `~$` or `.~lock.` and temporary `.tmp` saves are excluded. Opening an original file delegates to the system viewer with its own security policy.

## Image analysis

The local index can reveal camera make and model, ISO, aperture, exposure time, focal length and the original capture day. It also stores image characteristics, a file fingerprint and up to five colors. GPS, serial numbers, free-form comments, EXIF thumbnails, profiles and raw pixel data are excluded from the stored metadata and UI. The worker reads original file bytes in memory. Only selected fields leave it. Originals remain unchanged. No renderer, network call or external tool is involved.

**Settings → Analyze image colors and camera details** defaults on with text extraction. Existing users with a zero text cap start with analysis off. Changing a positive cap to zero also turns off analysis. You can then explicitly enable image analysis alone. Turning off image analysis drops existing image data from searches and the active database transactionally. SQLite free pages, WAL files and backups can retain prior data. This control does not securely erase storage. Live monitoring still requires separate opt-in.

## Screenshot and scan text

OCR is **off by default**, including after an upgrade. It requires explicit folder and format choices and a positive text cap. A selected folder can contain sensitive messages, account information, receipts or credentials. OCR reads eligible files already in the index. It never captures the desktop. Processing is local and originals remain unchanged. Image color analysis, live monitoring and OCR are independent choices.

Recognized English text, page separators, a digest and status persist in the local unencrypted SQLite database. Pause or cancellation retains completed text. Disable OCR or save a zero text limit to stop work and delete associated searchable text. Removing consent for a folder drops results unless another selected folder still owns the record. As with ordinary indexing, SQLite free space, WAL files and backups may retain deleted data. Secure deletion is not guaranteed. Copying recognized text is explicit and subject to clipboard history and sync settings on your device. The app does not log transcriptions, send them to a service or keep an OCR history.

## Previews

Selecting a result with the inspector open can read that local file, including raster pixels or media headers even when automatic image analysis is off. Hide the panel to stop automatic previews. Only width and visibility persist as UI preferences. Indexed text limits and OCR permissions still apply. Opening an enlarged view never enables OCR or monitoring. Copy actions put data on the system clipboard, where other apps and clipboard history may read it.

Rust accepts a record ID and rechecks an enabled owner, root anchor, excluded components, canonical path and file identity before returning data. Only an active opaque lease can read a media range. CSP permits media from that protocol and transient blobs. There is no general file URL capability. Text stays inert. SVG, external Markdown resources, macros and attachments are never executed. The preview worker has the same crash and resource boundary as the extraction workers. Keep WebView codecs updated. Stop playback and reselect after a long pause if the lease expired. External viewers and clipboard handling remain outside the app's control.

English date interpretation uses the local clock, timezone and indexed metadata. Date choices live in the active search session. No search history, remote date service, new permission or file access is required. Capture dates require available local image metadata. Date searches leave monitoring and OCR preferences unchanged.

## Semantic data

Semantic indexing starts off for new and upgraded installations. Only explicitly selected, enabled roots with text indexing permitted contribute. The encoder consumes the bounded local text index. Enabling it never starts OCR or reads additional files. Recognized text must have an owner with both permissions. Removing the last applicable owner, replacing a source or revoking OCR retires the corresponding vectors and lookup keys. Zero text limit also disables semantic search. Pausing retains existing data. Monitoring is independent. As with keyword search, changes on disk are reflected when the index observes them.

Treat vectors, passage offsets and similarity postings as sensitive. They can reveal information about the source. The same local, unencrypted SQLite file and journal protections apply. Clearing removes logical records and permits page reuse. It cannot guarantee forensic erasure of database pages, backups or swap. The application stores no semantic query history and sends neither descriptions nor passages to a service. The model is bundled and has no update or download client.

## Visual search consent

Visual indexing starts off on both new and upgraded installations. Image analysis and explicit folder selection are required. Choosing Visual alone grants no permission. No OCR or text-embedding consent is inferred or required. Embeddings can disclose image content. Keep the local database and backups private. Neither pixels nor descriptions go to a service. No face identification, captions, model downloads or search history are introduced.

Removing permission from the last eligible owner removes its jobs, vectors and lookup entries. Disabling image analysis or choosing **Disable and clear visual vectors** clears visual consent and data. Pause retains results. As with other SQLite deletions, freed pages, WAL files and backups can retain historical bytes. This is logical removal, not forensic erasure. Preview and thumbnail requests revalidate source access. Closing a row removes pending thumbnail work. No persistent thumbnail cache is written.

## Smart mode

Choosing Smart changes retrieval only. It never enables a watcher, OCR, extraction, image analysis or either embedding index. Each index retains its own folder grants. Standard filename or text matches can appear for a file without visual or semantic consent, but that does not add a vector. An unavailable model cannot bypass an explicit filter. The inspector uses the same bounded passages and authorized image requests as individual search modes.

The frontend stores the selected mode locally. No query text, result history, prompt vectors or ranking feedback are persisted by Smart. The supplementary performance trace uses process identities locally to detect membership changes. Hosted summaries contain aggregates, not the underlying identities or user content.

## Global shortcut

Only a user-enabled chord is registered with the OS. The recorder uses key events on its focused control. There is no general input listener outside the app. Only the binding and enable flag are saved in the app data file `shortcut.v1`. The launcher uses local, authorized data with the same independent indexing permissions as the main window. It starts blank without a recent-file query. Dismissal retires requests, removes results and thumbnail canvases, and clears the input. No launcher history is saved. Explicit handoff places the query in the main search field. Copy path writes to the system clipboard only on request.

The launcher has its own native command allowlist. It cannot configure settings, pick folders, change indexing permissions or pass a path to the file opener. The main window's capabilities and CSP remain unchanged. File actions resolve record IDs against current native authorization. Index and permission changes trigger refresh while active. Clearing the interface does not guarantee immediate reclamation of WebView memory.

## Resource management

The app stores the selected mode, automatic power preference and global pause flag in the local app data file `resources.v1`. It replaces the file atomically. An unreadable or malformed settings file starts paused. Changing these controls does not change folder grants, extraction limits, exclusions, live monitoring, OCR or either embedding permission. Pausing leaves already authorized data searchable. Use the relevant indexing controls to revoke permission or clear data.

Power notifications are reduced to battery, external power or unknown. The app keeps no power history. Linux uses the local system bus without starting a service. Resource diagnostics contain aggregate state. The main window alone can update the policy. Neither window acquires new filesystem capabilities. Cache eviction releases references but cannot guarantee the OS immediately reclaims physical memory.

## Manage the index

**Settings → Privacy & Index Management** shows the total file count, activity, monitoring state and optional grants per location. Text limits and image analysis apply globally. OCR, semantic and visual indexing use separate folder lists. Enabling one never grants another. Stored OCR and its vectors may reveal sensitive screenshot content. A vector derived from OCR requires an owner authorized for both OCR and semantic processing.

### Exclusions

Add one rule per line. Global exclusions apply to every owner. **Folder exclusions** add restrictions for the selected location. Another authorized location can still index the same file. Use global rules to block all routes.

| Rule                   | Effect                                                                              |
| ---------------------- | ----------------------------------------------------------------------------------- |
| `private.txt`          | Exact file or folder name                                                           |
| `ext:pdf`              | All files with that extension                                                       |
| `file:Draft-*.txt`     | File names beginning with Draft- and ending in .txt                                 |
| `folder:Team?`         | Folders such as TeamA and their descendants                                         |
| `path:Finance/tax.pdf` | Exact path components, relative to a selected location or anywhere for global rules |
| `literal:ext:pdf`      | The literal name ext:pdf                                                            |

Matching ignores case. Use / or backslash between path components. Wildcards in file and folder patterns match zero or more characters (\*) or one character (?). No regular expressions, parent traversal or absolute paths. Each list allows 4,096 UTF-8 bytes and 64 patterns. Built-in exclusions always apply. Old global lists keep exact-name behavior until edited. Review prefixes before saving changes. Each line also retains its original literal match.

### Remove or recover data

- Pause stops processing at a safe boundary and leaves previous results accessible. Manage live updates separately. Rescan reuses unchanged work and Rebuild refreshes a selected folder. Removing an exclusion can require a rescan of paused, interrupted or disconnected locations.
- Disable or remove a location to withdraw its grants and remove its links, including when its drive is offline. Remaining owners retain only their authorized data. Revoking image analysis removes palettes and visual indexing. Saving a zero text limit disables OCR, semantic processing and image analysis. You can then enable image analysis separately.
- Clear an optional index in its section. **Clear index** forgets all locations, links, optional grants and indexed data. Global settings, including exclusions, remain. Original files remain untouched. Search and previews lock during cleanup. After interruption, reopen the app to resume. If necessary, free space and use **Resume cleanup**.
- **Measure storage** displays the local directory, document and image counts and two views of storage. File lengths include foundation.sqlite and any WAL, shared memory and rollback journal. They may differ from allocated filesystem blocks. Logical groups divide the database into metadata, filename postings, documents, image analysis, recognized text, vectors with their lookups, reusable and other pages. Never add logical groups to file lengths. Totals may change during indexing.
- **Check integrity** verifies SQLite, foreign keys and full-text postings. It does not repair corruption. Preserve a copy of the closed database and sidecars before recovery. **Reclaim space** rewrites the database on request after free-space checks. Wait for it to finish before quitting. Check free space and retry if busy or interrupted. Neither operation guarantees forensic erasure.

No persistent query history, telemetry or remote crash reporting is added. Native errors use fixed descriptions. Logical deletion may leave bytes in reusable pages, sidecars, backups or operating-system caches. Clipboard data, content already opened in other apps and their network behavior remain outside index control. Protect local storage and backups accordingly.

### Preview exclusions and cancel storage reports

**Preview global rules** and **Preview folder rules** read at most 256 existing indexed ownership links and check one more for overflow. A file with two owners may appear twice in a global sample. The number describes matching links, not how many unique files will disappear. Only the proposed list is evaluated. The sample cannot predict future files, rescan additions or overall impact outside the sample. No paths are returned. Editing the form discards the count.

**Measure storage** shows an indeterminate progress indicator. Cancel discards the pending result immediately. The reader exits cooperatively at SQLite progress checks, which can take time during a large b-tree read. Leaving Settings or changing permissions also retires the report. This action does not stop indexing, cleanup or compaction.

Display choices live locally in the WebView alongside the existing preview and mode preferences. They contain no queries or filenames. Theme continues to use SQLite. A theme-only update writes one column without touching indexing preferences or invalidating authorizations.

## Purchase data

[Offline activation](LICENSING.md) stores a signed, readable receipt under the app-local directory in `licensing/installed.abu-license` for commercial builds, `licensing-sample` in development or a separate verification profile in automated probes. Clearing the index leaves activation intact. Removing a receipt leaves files, permissions and the index intact. No telemetry, hardware binding, browser callback or recurring check. A browser or clipboard has its own privacy policy. A user-saved receipt in a selected folder can be indexed under ordinary rules. Keep it outside those folders.

The private directory uses mode 0700 and staged files use 0600 on Unix. Windows relies on inherited ACLs under the user's local application data directory. Do not place that directory on a shared or permissively configured volume. Directory and file links, Windows reparse points and recall indicators are rejected. An advisory writer lock protects same-directory staging and a synced file replaces the old name atomically. Directory synchronization is best effort on Unix. A crash can leave a pending file. Recovery ignores it and attempts to remove it under the lock. No automatic fallback to a superseded receipt. A small lock file can remain. This is logical removal without encryption or secure erasure. Local administrators, backups and processes running as the user can still read or replace data.
