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
- `content:"distributed systems"` searches extracted text with the existing Unicode word tokenizer. Punctuation may separate tokens. No access to original documents is required. Legacy DOC, XLS and PPT documents remain metadata-only.
- `path:"Projects/Client"` searches the parent directory string. Both slash directions work. This never adds a folder or reads an unindexed path.
- `ext:jpg,png,webp` matches any listed extension without the dot. `type:image,video` matches either category. Other categories are document, audio, archive and other. Independent filters intersect. Use a single comma list or an explicit OR to request alternatives.
- Use **Advanced → Indexed location** to restrict results by the folder's numeric membership, equivalent to `location:1` for location 1. A file can belong to multiple locations.
- `size:0B`, `size:>100KB`, `size:>=1MB`, `size:<2GB`, `size:<=500MB` and `size:1MB..50MB` use whole numbers. Units are case insensitive and use powers of 1024. Bare values are bytes. Both range endpoints are inclusive.
- `modified:today`, `modified:yesterday`, `modified:week` and `modified:month` use local calendar days. Week and month cover seven and thirty days including today. Use `created:` for the same filters on available creation dates. Missing timestamps do not satisfy a positive creation filter.
- `modified:2026-12-15`, `created:>=2026-12-01`, `modified:<2026-12-15` and `modified:2026-12-01..2026-12-15` use whole days. Inclusive ends include the last second before the next local day. Daylight-saving days can be shorter or longer than 24 hours.

**Advanced** applies a default scope to ordinary terms. Explicit fields take precedence. The selected sidebar category, quick filters and visual constraints narrow the entire typed expression. The typed text is preserved. The corresponding quick control and custom size, category or modified range replace one another. Remove individual chips or choose **Clear filters** to reset visual restrictions. Sidebar selection and typed constraints remain in place. **?** opens syntax help.

## English dates and times

Type dates directly in the search bar. The chips show the resolved dates in your local timezone. Select a date chip to replace its range with whole days. Either end can be open. Remove individual chips with ×. **Clear automatic filters** removes inferred restrictions, keeping other keywords, explicit fields and visual filters. **Search literally** treats the words as search terms, retaining normal operators and explicit fields. **Restore interpretation** undoes those choices. Editing the search text starts a new interpretation.

| Try                                                | Meaning                                                                      |
| -------------------------------------------------- | ---------------------------------------------------------------------------- |
| `presentations edited last Tuesday`                | PPT and PPTX files modified on the most recent Tuesday strictly before today |
| `PDFs created last month`                          | PDFs with a known creation timestamp in the previous calendar month          |
| `photos taken yesterday`                           | Images with yesterday's recorded EXIF day                                    |
| `invoices from December 2025`                      | The keyword invoices and a December modification date                        |
| `color:blue images from last week`                 | Blue images modified in the preceding Monday–Sunday week                     |
| `(invoice OR receipt) from last weekend`           | Either keyword, modified on the preceding week's Saturday or Sunday          |
| `documents changed within the last 3 days`         | Today and the preceding two local calendar days                              |
| `Excel files modified this year`                   | XLS and XLSX modified in the current calendar year                           |
| `ocr:"payment successful" from last month`         | Recognized phrase with a modification-date restriction                       |
| `content:"distributed systems" modified this year` | Content match in the current calendar year                                   |

Modification time is the default, including **from**, **edited**, **changed** and **updated**. **Created** requires creation metadata. **Taken**, **photographed** and **captured** require a capture date. That field has day precision, so time restrictions give an error. Missing creation and capture dates never fall back to modification. File access and download history are unavailable.

- Use **today**, **yesterday**, **this week/month/year**, **last week/month/year** or **last** with a full weekday name. Weeks start Monday. Calendar periods include complete days, including any future part of the current period. **3 days ago** is a single day. **2 weeks ago** is the complete week two weeks back.
- **Last seven days** includes today, as does **in the past 30 days**. These match `modified:week` and `modified:month`. **Last 24 hours** is elapsed time ending at the search instant, excluding the instant 24 hours earlier. Use 1–9,999 in digits or one through ten or thirty in words.
- **December 15, 2025** and **15 December 2025** mean the same day. **Before January 2025** excludes January and later. **After March 2025** starts April 1. **Since last Monday** includes that day through today. **Between January and March 2025** includes all three months. Spell out both years across year changes.
- **This morning** covers 06:00 up to noon. Afternoon runs from noon to 18:00, evening from 18:00 to 22:00. End times are exclusive. Combine with one day, as in **yesterday evening**, **today before 10 AM**, **yesterday after 5 PM** (starts 17:00:01) and **last Friday between 2 PM and 6 PM** (14:00 through 17:59:59). Minutes are optional. Skipped clock times give an error and a repeated time uses its first occurrence. Local days can span 23 or 25 hours.
- File aliases apply immediately before a recognized date or date verb. Documents, images/photos, videos, audio files and archives select their existing categories. PDFs, Excel files and presentations select extensions. Spreadsheets include XLS, XLSX, ODS, CSV and TSV. Extension selection does not imply content extraction.
- Standalone **May**, **March**, **Friday** and arbitrary nouns stay keywords. Quote phrases like `"last Tuesday"` or use `name:"December report"`, `content:"last month"` and `path:"Projects/May"` to keep words literal. A recognized phrase including its optional alias acts as one operand. Group alternatives explicitly. Existing filters combine with inferred ones and can yield no results.

## Order and corrections

Exact names and stems generally come first, followed by prefixes, word boundaries, substrings, extracted contents and parent matches. Matching multiple meaningful terms can raise a file's rank. Explicit sorting overrides relevance. Ties are deterministic for a given index. Live commits may move a record to a different page. A plus sign means at least one more result is available.

An empty first page for one unquoted filename or everything term of 4–32 letters or digits may offer up to three corrections from matching filenames. Simple metadata filters still apply. An adjacent transposition, insertion, deletion or substitution costs one edit. Words of eight or more characters allow up to two edits. Indexed sampling is intentionally incomplete. No query changes until a suggestion is accepted.

The combined request allows 512 UTF-8 bytes, eight text terms, 24 total operands, 64 lexical tokens, eight nested groups or negations and 12 values per list. Quoted phrases count as one text term. Use fewer filters or a narrower expression if a limit is reached.

## PDF documents

Embedded text in local PDFs participates in ordinary search, the file contents scope, Boolean expressions, ranking and filters. Try `ext:pdf "distributed systems"`, `content:"machine learning" ext:pdf`, `ext:pdf -draft`, `ext:pdf modified:month size:<10MB` or `path:"Research" content:"database architecture"`. Use `name:` or the filenames scope to exclude content matches.

Results show one matching excerpt and its physical page or page span when available. Printed page labels may differ. The inspector lists the total when known. **Open file** uses your normal viewer and may open at its default page. **Reindex PDF** retries one eligible file when the indexer is idle. Use a rescan for a removed or renamed file.

Existing indexed PDFs are upgraded automatically. See **Indexed Locations** to monitor, pause, resume or cancel the upgrade for this session. The next launch checks unfinished records. Setting the extraction cap to zero keeps only metadata. Changing it clears the current index and queues fresh scans, as for plain text.

- Indexed means embedded text was read. Partial means some streams or fonts could not be decoded. Truncated means a text or page limit stopped extraction.
- Protected documents are skipped even if a viewer opens them without prompting. Image-only pages have no embedded text. You can opt into [offline OCR](#offline-ocr) for eligible scans.
- Unsupported documents, damaged or unfinished files, input over 32 MiB, resource limits and inaccessible files retain file details where possible. Finish saving, reconnect the drive or replace a damaged original before retrying.
- Fonts without useful mappings, text drawn as outlines, nested form content, unusual spacing and multi-column layouts can produce missing, joined, reordered or incorrect text. A successful parse cannot guarantee transcription accuracy.

## Office documents

| Format          | Search example                           | Indexed content and match label                                                                                                                             |
| --------------- | ---------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Word DOCX       | `ext:docx "employment agreement"`        | Paragraph text including headings, lists, table cells and text boxes. Document paragraph ordinal or header, footer, footnote or endnote. No page estimates. |
| Excel XLSX      | `(invoice OR receipt) ext:xlsx`          | Visible sheet names, shared and inline strings, numbers, booleans and cached formula values. Sheet and cell, for example **Sheet Q4 · B17**.                |
| PowerPoint PPTX | `content:"distributed systems" ext:pptx` | Titles, bullets, grouped shapes, tables and speaker notes. Slide position in presentation order and a separate notes label.                                 |

Try `content:"project timeline" ext:docx,pptx` or `ext:docx,xlsx,pptx modified:month`. File names and paths retain their own scopes. A result shows one passage. A phrase can cross structural boundaries. In that case the location is omitted. **Open file** opens the original in your associated application.

In **Indexed Locations**, pause, resume or cancel the shared document upgrade. Unfinished files are eligible again on restart. Select **Reindex DOCX**, **Reindex XLSX** or **Reindex PPTX** to retry an available document while indexing is idle. A zero text budget keeps only file details. Partial means a part or string could not be resolved. Truncated means only the initial text fit the budget. Protected, damaged, unsupported or over-limit inputs retain file details when available.

- Word paragraph numbers include empty paragraphs. Section material follows the main text. Visual layout, floating shapes, tracked changes, inherited styles and automatic numbering can differ from the authoring application.
- Excel uses stored values. Common date and date-time formats use calendar dates. Other formats may show raw numbers. Cached results can be stale. Formulas without cached results contribute no value. Counts refer to visible sheet entries. Hidden slides retain their positions in the presentation count.
- Legacy DOC, XLS and PPT, macro-enabled formats and embedded objects have no content extraction. Images, charts, masters, animations and visual layout are outside text search. No Office installation is required.

## Images

Open **Advanced → Image colors and dimensions** to pick a swatch, enter a six-digit hex value, change tolerance and select image attributes. Choose **Taken** in the date field for capture dates. Applied filters appear as removable chips and narrow the entire typed expression. In the inspector, choose a color to search or **Copy** to copy its hex value. The first color has the largest estimated share.

| Example                                       | Meaning                                                               |
| --------------------------------------------- | --------------------------------------------------------------------- |
| `type:image color:blue,green`                 | Either color in any palette slot                                      |
| `dominant:purple`                             | Largest estimated color only                                          |
| `color:#FF5733~0`                             | Exact stored RGB. Omit ~0 for similarity                              |
| `(color:red OR color:orange) ext:jpg`         | Combine color with existing Boolean filters                           |
| `color:blue width:>=1920 height:<1080`        | Display dimensions in pixels after EXIF orientation                   |
| `dimensions:1920x1080` or `ratio:16:9`        | Exact dimensions or exact proportions                                 |
| `orientation:portrait -grayscale:true`        | Also supports landscape and square                                    |
| `ext:png transparent:true`                    | Some transparency on the sampled canvas                               |
| `animated:true brightness:dark`               | Animated with average brightness below 50%. Use light for 50% or more |
| `camera:"Canon" taken:2026-01-01..2026-12-31` | Camera make or model substring and inclusive capture days             |

Color tolerance defaults to 12. Values 1 through 30 represent hundredths of OKLab distance. Larger values broaden the search. Relevance favors closer and more prevalent shades. Try red, orange, yellow, green, teal, cyan, aqua, blue, navy, purple, violet, pink, magenta, brown, black, gray, grey or white. Commas mean alternatives. Two separate color filters require both. An unknown image attribute does not match a positive true or false test.

| Input                                     | Local analysis                                                                                                                                                              |
| ----------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| JPG, JPEG, PNG, WebP, GIF, BMP, TIF, TIFF | Detect actual format, read dimensions and supported metadata, analyze the first canvas, poster or TIFF page. Report GIF, WebP and PNG frame counts up to 256 when available |
| SVG                                       | Explicit positive integer dimensions in pixels or unitless. No layout, script execution, external resources or palette                                                      |
| HEIC, HEIF, AVIF and unsupported inputs   | Filesystem details only                                                                                                                                                     |

EXIF capture day uses the camera's recorded calendar date without timezone conversion. Only supported tags are shown. Missing EXIF, large images, damaged files and fully transparent images can leave some details unavailable. Use **Reindex image** on an eligible result to retry. Existing images upgrade in the background, with shared pause and cancel controls in **Indexed Locations**.

## Offline OCR

In **Settings → Offline text recognition (OCR)** choose the indexed folders and formats, then **Enable OCR and index text**. A positive text limit is required. Both new installations and existing indexes start with OCR off. You can enable screenshots and images, PDF scans or both. English recognition uses a model distributed with the app. It works without a network connection or an installed OCR engine.

| Query                                         | Purpose                                         |
| --------------------------------------------- | ----------------------------------------------- |
| `ocr:"payment successful"`                    | A recognized phrase                             |
| `ocr:"GitHub Actions" color:blue`             | Combine screenshot text with an indexed palette |
| `ocr:invoice ext:pdf`                         | Find text read from a scan                      |
| `ocr:error ext:png`                           | PNG errors                                      |
| `ocr:dashboard width:>=1920`                  | Wide screenshots                                |
| `(ocr:invoice OR ocr:receipt) modified:month` | Either word and the existing date filter        |

**Recognized text (OCR)** in Advanced applies the same scope. Ordinary searches and `content:` also find OCR text. Filename and path scopes remain independent. Palette and pixel filters require image analysis. An **OCR** label identifies a recognized excerpt. Physical PDF page numbers can differ from printed page labels. Check the original before relying on names, amounts, punctuation or code.

- PNG, JPEG, WebP, BMP, TIFF and GIF use the first decodable canvas. A transparent background is composited over white. Very small, stylized, rotated without orientation metadata, handwritten or multi-column text may be missed.
- PDF pages with embedded alphanumeric text keep the native extraction. OCR can read simple, upright single-image pages within the first 32 pages. Image layers sharing a page with native text, protected documents, forms, masks, annotations, tiles and unsupported encodings such as CCITT and JBIG2 are skipped. Some scans will be unavailable.
- **No text** means no sufficiently confident words were found. **Partial** means some pages could not be read. **Truncated** indicates a page or text limit. **Embedded text** means native text covers the pages. A failed or oversized input keeps its ordinary index entry.
- **Pause OCR** preserves the queue. **Cancel OCR** discards pending work and keeps completed results. **Resume OCR** rechecks unfinished work. **Retry recognition** replaces that file's previous reading. **Copy recognized text** copies its bounded recognized portion to the system clipboard. **Disable and remove OCR text** clears consent and removes OCR results from search. Regular file indexing and live monitoring have separate controls.

## File previews and quick actions

Select a row to read the preview. Drag the divider or focus it and use Left and Right. The panel button beside Next remembers visibility. With the results focused, Space toggles Quick Look. Use the arrow keys to change files, Enter to open and Escape to return. Ctrl/Cmd + K or F focuses search. Right-click a row, press Shift + F10 on the results or use the three dots for actions. Select text inside a passage to copy it. Open and Reveal use the OS. Use Reveal if opening that file type directly is restricted.

| Selection                                                  | What you can inspect                                                                                                                                                                     |
| ---------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| PNG, JPEG, WebP, GIF, BMP, TIFF                            | Oriented static first image with a checkerboard, drag to pan at zoom, Fit and Actual size up to a 2,048 px longest edge. Palette actions require indexed colors.                         |
| Text, Markdown, JSON, delimited text, XML, HTML, code      | Indexed prefix as inert monospaced text. Toggle Lines and Wrap. Step through up to 200 highlights per part.                                                                              |
| PDF                                                        | Indexed text by physical page, starting at the known match. A scan shows stored OCR only when authorized. Pages without indexed text can be blank. No visual rendering.                  |
| DOCX                                                       | Headings when identified on extraction, paragraphs, table text and other indexed sections. No invented page numbers.                                                                     |
| XLSX                                                       | Worksheet and cell labels from indexed values, grouped by sheet.                                                                                                                         |
| PPTX                                                       | Slide and speaker-note text in presentation order. Long slides and sheets can span multiple views.                                                                                       |
| WAV, MP3, FLAC, M4A, Ogg, MP4, MOV, WebM, MKV, AVI         | Local audio or video controls where the OS WebView supports the container, codec and stream transport. Playback requires user action. Large clips require custom protocol range support. |
| SVG, HEIC, AVIF, legacy Office and other unsupported files | Available metadata and file actions only.                                                                                                                                                |

**Search in folder** starts a new parent-path search using the selected folder. Existing path substring semantics include descendants and similarly named paths. **Find same extension** starts a new extension search. Choosing a color applies a palette filter. Use the inspector to reindex a file, copy an available swatch, copy authorized OCR or retry recognition. Previewing never triggers extraction of missing document text.

## Semantic text search

For English descriptions, open **Settings → Semantic text search**, choose indexed folders and select **Enable semantic indexing**. A nonzero text limit is required. Keep the app open for the initial pass. You can search completed passages while it runs. Progress counts ordinary text and recognized text separately, so one PDF can have two sources. **Pause** keeps the existing index searchable. **Rebuild vectors** starts over with the same permissions. **Disable and clear vectors** removes semantic data and turns off this mode.

Choose **Semantic** beside the search box. Try these descriptions.

| Description                                         | What to look for                                                  |
| --------------------------------------------------- | ----------------------------------------------------------------- |
| `Getting my money back`                             | Returns or refund policies                                        |
| `employee compensation ext:pdf modified last month` | Payroll and benefits PDFs modified in the previous calendar month |
| `making websites faster path:Guides`                | Web performance notes in matching parent paths                    |
| `managing remote teams (ext:md OR ext:docx)`        | Distributed workforce notes                                       |

The description becomes one meaning query. Quotation marks protect words from date interpretation and do not require an exact phrase in this mode. Metadata filters are mandatory. Use **Advanced** for folder, type, extension, size or date filters, or edit a date chip. Use **Keywords** for exact wording, Boolean alternatives or exclusions between text terms, field-specific text, palette colors, custom sorts, or browsing without a description.

Results show the closest passage in each matching file. Highlighting identifies the source passage. Words may differ. The score measures cosine similarity, not a probability. Select a result to inspect the passage and its available page, worksheet, paragraph or slide in the existing preview. Open launches the original file. Approximation in larger indexes and the minimum score can omit matches, especially with narrow filters.

Coverage follows extracted text, including plain text, Markdown, supported source code, PDFs, DOCX, XLSX and PPTX. Existing truncation and exclusions apply. Scans and screenshots require separate OCR permission for the same location. English descriptions work best with a few specific words. Rare identifiers, code, other languages and very short fragments may work better with Keywords.

![A synthetic refund policy matched with an editable date filter](phase10/semantic.png)

## Visual search

In Settings, turn on image analysis, choose the folders under **Visual image search** and select **Enable visual indexing**. Existing images are processed locally. You can pause and resume, measure database space, rebuild after an error, or disable and clear the visual index. A paused index still allows searches of completed images.

Choose **Visual**. Try these English descriptions.

- `a screenshot containing a blue dashboard modified last week`
- `dark-themed code editor ext:png width:>=1200`
- `mountain landscape taken last year`
- `a red car parked outside color:red`

“Blue” describes a scene. Only an explicit color filter requires palette evidence. Metadata filters and the Advanced folder selector are mandatory. Natural dates produce the same editable chips as keyword searches. Capture dates require available metadata. Use quotes to keep a date phrase literal. Use one description up to 75 model tokens, Everything scope and relevance order. Switch to Keywords for Boolean text, fielded text, exact identifiers or filters alone.

Choose **Find similar images** in the inspector or context menu for an indexed image. The reference replaces the description, excludes itself and can be removed. You can add filters. The score is cosine similarity within this mode. Higher means closer. It is not a probability. Check the preview before relying on a result.

PNG, JPEG, GIF, BMP, WebP and TIFF use the first supported frame or page. Small text, wide screenshots, material near edges, similar colors and subtle interface differences can be missed. Use OCR search for exact visible words. No embedded document images or video frames are searched. Unreadable files count as unavailable. Rebuild after reconnecting storage or correcting a decoding problem.

![Visual search on original synthetic dashboard fixtures](phase11/visual.png)

![Using an indexed dashboard as reference](phase11/similar.png)

## Smart search

Smart is recommended when you add your first folder. Existing libraries keep Keywords until you select another mode. The dropdown remembers your explicit choice on this device. You can use Smart without enabling a model. It searches filenames, paths and indexed text, including permitted OCR. If you enable Semantic or Visual for a folder, Smart can also find related passages or images by appearance.

| Try                                              | How Smart interprets it                                                         |
| ------------------------------------------------ | ------------------------------------------------------------------------------- |
| `The presentation I edited last Tuesday`         | PPT or PPTX, modified on the previous Tuesday                                   |
| `The PDF where I read about distributed systems` | PDF files about distributed systems                                             |
| `Amazon invoice from last month`                 | The description within the previous calendar month                              |
| `That screenshot containing a blue dashboard`    | Prefer visual matches for the scene. No screenshot tag or blue palette required |
| `Screenshot of a dark-themed code editor`        | Prefer a screenshot, with text matches still eligible                           |
| `Documents about employee compensation`          | Documents, with related passages when permitted                                 |
| `Photos of mountains taken last year`            | Images with a recorded capture date in the prior calendar year                  |
| `blue dashboard ext:png width:>=1200 color:blue` | Restrict to matching PNG dimensions and palette                                 |

Recognized file requests begin with a noun or an article and noun, followed by a connector such as “about”, “containing” or “of”, or a date cue. This is a limited English grammar. No access history, inferred downloads or image labels are stored. Use the chips to remove inferred restrictions or adjust dates. To replace a type, remove its chip and choose another under Advanced. **Search literally** restores the original words. Explicit filters remain mandatory even if they conflict.

Quotes, Boolean operators, exclusions, grouping, text field scopes and explicit sorting keep the keyword engine's rules. An explicit path can restrict a description. Choose **Keywords** for exact syntax or **Semantic** or **Visual** for a dedicated ranking. Dates, terms and query limits follow the rules above.

Expand **Why this result?** for evidence from one or more sources. The top results use the order within each source. No probability of correctness is implied. Only indexed and authorized material is available. Pausing leaves completed entries searchable. A message may indicate that one source is unavailable. Check Settings for folder permissions and progress. For a reference image, use **Find similar images**, which switches to Visual.

![Synthetic Smart search with an inferred date and a visual preference](phase12/smart.png)

![A matching passage without shared query terms](phase12/smart-text.png)

## Floating search

Open **Settings → Floating search** and turn on **Enable global shortcut**. While the app is running, press **Command + Shift + Space** on macOS or **Ctrl + Alt + Space** on Windows and X11. The shortcut is off by default. Select the key combination to record a new one, then press a modified letter, digit or Space. Escape cancels recording. **Reset shortcut** restores the suggestion. A failed change leaves the current working binding in place. If another app claims the shortcut before startup, choose another or free the binding and enable it again. Linux requires X11.

The launcher starts empty each time. It uses the main theme and search mode. Switch modes in the launcher or type a query with filters such as `report ext:pdf modified:month`. All four modes have the same indexing requirements as the main window. The compact list shows up to eight matches.

| Keys or action                | Result                                                                |
| ----------------------------- | --------------------------------------------------------------------- |
| ↑ / ↓ in the search field     | Select a match                                                        |
| Enter or double-click         | Open the selected file                                                |
| Ctrl / Command + Enter        | Reveal in the file manager                                            |
| Ctrl / Command + Shift + C    | Copy the full path                                                    |
| Tab / Shift + Tab             | Move between controls                                                 |
| Actions or right-click        | Choose a file action                                                  |
| View all results              | Bring the main window forward with this search and its inline filters |
| Escape                        | Close the action menu, then dismiss                                   |
| Shortcut again or switch away | Dismiss and clear the launcher                                        |

View all starts a fresh results view. Filters set only in the main window stay there during independent searches and are replaced on explicit handoff. Use the main window for detailed previews, editing date chips and additional actions. Closing the main window quits the app and releases the shortcut.

## Opening an existing profile

Only one copy of the app can manage the same local index. If the app says it is already open, switch to the running copy or quit it before restarting. Leave the empty lock file in place. After a crash, open Indexed Locations and rescan any interrupted folders. Changing image analysis preserves a document upgrade paused or cancelled for this session. Use Resume index upgrade to continue.
