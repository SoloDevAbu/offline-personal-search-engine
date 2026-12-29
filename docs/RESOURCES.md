# Background processing

In **Settings → Background processing**, choose how much work the app should do while you search. You can keep the app open and continue searching in either window.

| Choice             | Background work                                                                                                                        | Hidden launcher |
| ------------------ | -------------------------------------------------------------------------------------------------------------------------------------- | --------------- |
| Balanced (default) | Share time between scans, live updates, document upgrades and authorized recognition or embedding jobs. Yield to interactive searches. | 8 seconds       |
| Battery Saver      | Process smaller scan batches with a longer break between turns. Defer background OCR and text and image embeddings.                    | 2 seconds       |
| Performance        | Use the normal maximum batch size and omit the usual delay between embedding turns. Keep the same safety limits.                       | 15 seconds      |

**Use Battery Saver on battery power** temporarily overrides the selected mode when the operating system reports battery power. Plugging in restores the selected mode. If the power source is unavailable, the selected mode applies. Select Battery Saver directly to keep it active regardless of the power source.

**Pause background indexing** stops new work at cooperative boundaries. An in-progress file or transaction may finish. Live monitoring remains registered only where enabled. Changes can accumulate while paused, so new or changed results may be out of date. The bounded event queue schedules reconciliation when needed. **Resume background indexing** lets the existing workers continue. It preserves individual pauses, disabled folders and all permissions. Searches and previews remain available, including searches against already indexed OCR and embedding data. As during a running import, a targeted reindex may need to wait until the scan releases its slot.

The status is a snapshot. Counts for scans, queued paths and optional jobs describe different work and may overlap. An in-progress reconciliation can cover many files. Open Settings to refresh model residency. A foreground query can load an authorized model even in Battery Saver.

On quit, scans that did not finish can appear as **Interrupted**. Use **Rescan** under Indexed Locations to finish them. Committed rows remain available. Optional processing resumes from its stored jobs under the saved permissions and policy. No background service remains after closing the main window.

Minimizing a window can discard temporary preview pixels and release idle models. Returning to a preview or reopening a disposed launcher can therefore take longer. Queries and filters remain in the main window. A dismissed launcher always starts empty.
