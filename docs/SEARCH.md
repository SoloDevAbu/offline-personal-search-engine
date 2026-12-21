# Advanced search

Search reads only the local index. An empty search shows recent files. **Ctrl/Cmd + K** or **Ctrl/Cmd + F** focuses search. Type part of a field, such as `mod`, or a filter prefix such as `type:` or `ext:`. Arrow keys and Enter select and apply a suggestion. Escape dismisses suggestions or an open panel before clearing the search. When suggestions are closed, arrows navigate the results and Enter requests the selected file through the normal authorization checks.

## Combining conditions

| Query                              | Matches                                                       |
| ---------------------------------- | ------------------------------------------------------------- |
| `project proposal`                 | Both terms, possibly in different fields                      |
| `"distributed systems"`            | An adjacent phrase                                            |
| `invoice AND payment`              | Both conditions                                               |
| `invoice OR receipt`               | Either condition                                              |
| `report -draft`                    | Report without draft, equivalent to `report NOT draft`        |
| `(invoice OR receipt) ext:pdf`     | Only indexed PDFs satisfying either term                      |
| `(ext:jpg OR ext:png) -screenshot` | Either image extension, excluding screenshot                  |
| `NOT (type:archive OR type:video)` | Everything outside both categories                            |
| `"OR" name:"say \"yes\""`          | The literal word OR and a filename containing the quoted text |

Use uppercase AND, OR and NOT. Lowercase words remain literal for compatibility. Parentheses bind first, then unary NOT or a leading hyphen, then explicit or implicit AND, then OR. A hyphen within a word stays literal. Quote punctuation and literal operators. A backslash escapes quotes, parentheses, a colon or a leading hyphen outside quotes. Backslashes before ordinary letters are preserved. Inside quotes use `\"` and `\\` for a quote and a backslash. Unmatched quotes, unknown fields and dangling operators give errors. There are no user-defined regexes or FTS expressions.

## Fields and visual filters

- `name:"annual report"` restricts matching to filenames. One- and two-character queries use a filename prefix. Longer terms use substring matches.
- `content:"distributed systems"` searches extracted text with the existing Unicode word tokenizer. Punctuation may separate tokens. No access to original documents is required. Unsupported formats such as Office documents remain metadata-only.
- `path:"Projects/Client"` searches the parent directory string. Both slash directions work. This never adds a folder or reads an unindexed path.
- `ext:jpg,png,webp` matches any listed extension without the dot. `type:image,video` matches either category. Other categories are document, audio, archive and other. Independent filters intersect. Use a single comma list or an explicit OR to request alternatives.
- Use **Advanced → Indexed location** to restrict results by the folder's numeric membership, equivalent to `location:1` for location 1. A file can belong to multiple locations.
- `size:0B`, `size:>100KB`, `size:>=1MB`, `size:<2GB`, `size:<=500MB` and `size:1MB..50MB` use whole numbers. Units are case insensitive and use powers of 1024. Bare values are bytes. Both range endpoints are inclusive.
- `modified:today`, `modified:yesterday`, `modified:week` and `modified:month` use local calendar days. Week and month cover seven and thirty days including today. Use `created:` for the same filters on available creation dates. Missing timestamps do not satisfy a positive creation filter.
- `modified:2026-12-15`, `created:>=2026-12-01`, `modified:<2026-12-15` and `modified:2026-12-01..2026-12-15` use whole days. Inclusive ends include the last second before the next local day. Daylight-saving days can be shorter or longer than 24 hours.

**Advanced** applies a default scope to ordinary terms. Explicit fields take precedence. The selected sidebar category, quick filters and visual constraints narrow the entire typed expression. The typed text is preserved. The corresponding quick control and custom size, category or modified range replace one another. Remove individual chips or choose **Clear filters** to reset visual restrictions. Sidebar selection and typed constraints remain in place. **?** opens syntax help.

## Order and corrections

Exact names and stems generally come first, followed by prefixes, word boundaries, substrings, extracted contents and parent matches. Matching multiple meaningful terms can raise a file's rank. Explicit sorting overrides relevance. Ties are deterministic for a given index. Live commits may move a record to a different page. A plus sign means at least one more result is available.

An empty first page for one unquoted filename or everything term of 4–32 letters or digits may offer up to three corrections from matching filenames. Simple metadata filters still apply. An adjacent transposition, insertion, deletion or substitution costs one edit. Words of eight or more characters allow up to two edits. Indexed sampling is intentionally incomplete. No query changes until a suggestion is accepted.

The combined request allows 512 UTF-8 bytes, eight text terms, 24 total operands, 64 lexical tokens, eight nested groups or negations and 12 values per list. Quoted phrases count as one text term. Use fewer filters or a narrower expression if a limit is reached.

## PDF documents

Embedded text in local PDFs participates in ordinary search, the file contents scope, Boolean expressions, ranking and filters. Try `ext:pdf "distributed systems"`, `content:"machine learning" ext:pdf`, `ext:pdf -draft`, `ext:pdf modified:month size:<10MB` or `path:"Research" content:"database architecture"`. Use `name:` or the filenames scope to exclude content matches.

Results show one matching excerpt and its physical page or page span when available. Printed page labels may differ. The inspector lists the total when known. **Open file** uses your normal viewer and may open at its default page. **Reindex PDF** retries one eligible file when the indexer is idle. Use a rescan for a removed or renamed file.

Existing indexed PDFs are upgraded automatically. See **Indexed Locations** to monitor, pause, resume or cancel the upgrade for this session. The next launch checks unfinished records. Setting the extraction cap to zero keeps only metadata. Changing it clears the current index and queues fresh scans, as for plain text.

- Indexed means embedded text was read. Partial means some streams or fonts could not be decoded. Truncated means a text or page limit stopped extraction.
- Protected documents are skipped even if a viewer opens them without prompting. Image-only documents have no extractable text. Mixed documents contribute only their text. OCR is unavailable.
- Unsupported documents, damaged or unfinished files, input over 32 MiB, resource limits and inaccessible files retain file details where possible. Finish saving, reconnect the drive or replace a damaged original before retrying.
- Fonts without useful mappings, text drawn as outlines, nested form content, unusual spacing and multi-column layouts can produce missing, joined, reordered or incorrect text. A successful parse cannot guarantee transcription accuracy.
