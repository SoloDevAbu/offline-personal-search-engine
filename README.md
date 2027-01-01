# Offline Personal Search Engine

Proprietary offline desktop search. Use **Add Folder** to select local files. The index persists across launches. Use Indexed Locations to pause, resume, disable, remove, rescan or rebuild. Live updates are off by default. Turn them on for individual folders under **Indexed Locations** to keep results current while the app is open. Pause updates independently of scans. Resume or use **Sync now** to recover missed changes. If a drive is unavailable, reconnect the original before retrying. The [local index](docs/PRIVACY.md) may include sensitive text.

![Native desktop search](docs/phase1/results.png)

## Make search comfortable

In **Settings → Display & search**, adjust text size, density, contrast, motion, accent, result details and the preview panel. See the [display guide and keyboard shortcuts](docs/ACCESSIBILITY.md).

## License and purchases

Search stays unlocked in this development edition. Open **Settings → License and purchases** to try offline activation with [synthetic receipts and recovery instructions](docs/LICENSING.md). Live checkout is unavailable.

## Manage local data

Open **Settings → Privacy & Index Management** to review folder access and activity, set exclusions, measure storage or check integrity. Add a global rule such as `ext:bak` before importing a folder, or choose **Folder exclusions** to restrict one owner. Pausing retains existing records. **Clear index** removes every location and its indexed data while keeping original files. Read the [rule examples, removal options and limitations](docs/PRIVACY.md#manage-the-index).

## Background processing

Use **Settings → Background processing** to pause and resume indexing or choose Balanced, Battery Saver or Performance. Search remains available while work waits. Select **Use Battery Saver on battery power** to follow a supported device's power source. See [resource controls and recovery](docs/RESOURCES.md).

## Search

Start with [Smart search](docs/SEARCH.md#smart-search). Try `PDF about distributed systems` or `the presentation I edited last Tuesday`. Inspect **Why this result?** or switch to Keywords for exact control. Semantic text search, Visual search and OCR each require separate permission.

Enable [floating search](docs/SEARCH.md#floating-search) in Settings to search from other apps while this app runs. Press Command + Shift + Space on Mac or Ctrl + Alt + Space on Windows and X11. Escape clears and dismisses it.

Select a result for a [local preview](docs/SEARCH.md#file-previews-and-quick-actions). With the list focused, press Space for Quick Look or Shift + F10 for quick actions. Drag the divider to resize.

Ctrl/Cmd + K or F focuses search. Use the arrow keys and Enter to apply a suggestion or select and open a result. Escape dismisses active controls before clearing the search. Empty input browses recent files.

- To find screenshots and photos by appearance, enable [Visual search](docs/SEARCH.md#visual-search) for specific folders. Search for a scene in English or use **Find similar images** on an indexed result.
- To search by meaning, enable [Semantic text search](docs/SEARCH.md#semantic-text-search) for selected folders in Settings, choose **Semantic** and try `Getting my money back`.
- Try `report`, `project proposal`, `"distributed systems"`, `(invoice OR receipt) ext:pdf`, `name:"annual report" -draft` or `content:review modified:week`.
- Try `presentations edited last Tuesday` or `photos taken yesterday`. Select a [date chip](docs/SEARCH.md#english-dates-and-times) to adjust it, or choose **Search literally** to search the words.
- Use **Advanced** to choose a search scope, indexed location, file categories, extensions, size and date ranges. Chips show visual filters. **?** displays examples. See the [search guide](docs/SEARCH.md) for operators, limits, ranking and optional typo suggestions.
- Plain text includes TXT, Markdown, CSV, JSON, XML and common code. UTF-8 and BOM-marked UTF-16 are supported. The default prefix is 256 KiB, configurable from 0 to 2048 KiB. Binary, malformed and unsupported content retains metadata. Legacy DOC, XLS and PPT files retain metadata only.
- Find [images](docs/SEARCH.md#images) with `color:blue orientation:landscape` or choose **Advanced → Image colors and dimensions**. Select a palette color in the inspector to find similar images. Settings controls local color and camera analysis.
- Search [Word, Excel and PowerPoint](docs/SEARCH.md#office-documents) with `content:"project timeline" ext:docx,pptx` or `ext:xlsx "annual revenue"`. The inspector can identify paragraphs, cells, slides and speaker notes. Existing files upgrade automatically with text indexing enabled.
- Search embedded [PDF text](docs/SEARCH.md#pdf-documents) with `content:"machine learning" ext:pdf`. Page matches open the original document through your system viewer. Encrypted PDFs retain file details only.
- Optional [offline English OCR](docs/SEARCH.md#offline-ocr) finds text in screenshots and simple PDF scans. Choose eligible folders and formats under **Settings** before indexing. Try `ocr:"payment successful"` or `ocr:dashboard width:>=1920`. OCR starts off because recognized text may contain sensitive information.

Start with [environment setup](docs/ENVIRONMENT_SETUP.md). Run `pnpm run setup`, `pnpm verify` and `pnpm desktop:dev` at the repository root. The browser alone cannot access Rust.

See [development](docs/DEVELOPMENT.md), [architecture](docs/ARCHITECTURE.md), [tests](docs/TESTING.md), [performance](docs/PERFORMANCE.md), [packaging](docs/PACKAGING.md), [CI costs](docs/CI_COSTS.md), [privacy](docs/PRIVACY.md), [dependencies](docs/DEPENDENCIES.md) and [roadmap](docs/ROADMAP.md).
