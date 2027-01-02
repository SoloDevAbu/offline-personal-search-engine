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

## Native monitoring

Reviewed notify 9.0.1 (CC0-1.0) and notify-types 2.3.1 (MIT or Apache-2.0). The maintained Rust implementation exposes loss flags and per-watch options. Its inotify backend maps queue overflow to rescan, Windows maps zero-byte completions and notification enumeration errors to rescan, and FSEvents uses file events, root change tracking and MustScanSubDirs. Apple renames can arrive unpaired. Linux consumes watches per directory and instances per monitored root. Native buffers can overflow and OS quotas may prevent registration. No system limits are changed.

Use the library directly. A second event debouncer would duplicate the bounded queue and would still require per-location cancellation and recovery. Additional locked packages are inotify 0.11.5 and inotify-sys 0.1.8 (ISC), kqueue 1.2.1 and kqueue-sys 1.1.2 (MIT platform alternatives), objc2-core-services 0.3.2 (Zlib, Apache-2.0 or MIT), and xxhash-rust 0.8.21 (Boost Software License 1.0). These allow commercial use. Retain applicable MIT and ISC copyright and permission notices, Boost terms for source redistribution and the chosen licenses in release notices. No polling backend is selected.

Phase 3 uses the already locked strsim 0.11.1 (MIT) directly for optimal string alignment distance with adjacent transpositions. It has no new transitive runtime requirements. Retain the MIT notice for distribution. No frontend libraries, services or extraction engines were added.

## PDF extraction decision

Use [lopdf 0.48.0](https://docs.rs/crate/lopdf/0.48.0/source/) with default features disabled. The MIT-licensed Rust library supports bounded decompression during load and extraction, page-level text chunks, ToUnicode and compressed streams. The [upstream history](https://github.com/J-F-Liu/lopdf/blob/master/CHANGELOG.md) records decompression limits in 0.44 and recursion bounds and fixes for crafted-file crashes in 0.45. Isolation and permanent malformed-file tests remain important. Recheck upstream security fixes on updates.

[PDFium](https://pdfium.googlesource.com/pdfium/+/main/LICENSE) offers broader layout support but adds platform-specific native builds, third-party attribution, packaging and update work. [pdf-extract](https://docs.rs/crate/pdf-extract/0.12.1/source/) is MIT and uses lopdf with additional text processing. Direct lopdf exposes the resource controls used here. The tradeoff is reduced layout reconstruction and incomplete complex-font support. No comparative accuracy claim is based on a commercial corpus.

[cap 0.1.2](https://docs.rs/crate/cap/0.1.2/source/) limits the worker allocator. [sha2 0.11.3](https://docs.rs/crate/sha2/0.11.3/source/) fingerprints local input for monitored reuse. Both offer MIT or Apache-2.0. The all-target Rust graph and published crate manifests and license files were checked for the additions. [PDF notices](../src-tauri/PDF-NOTICES.txt) retain MIT, BSD and applicable Unicode terms, including the shared Dropbox license for alloc-stdlib and alloc-no-stdlib. Tauri bundles these notices. No additional native PDF runtime, separately installed software or copyleft PDF library is required. Retain the wider application distribution review above.

## Office extraction decision

[zip 9.10.0](https://docs.rs/crate/zip/9.10.0/source/LICENSE) and [quick-xml 0.42.0](https://docs.rs/crate/quick-xml/0.42.0/source/LICENSE-MIT.md) are MIT. ZIP defaults are disabled. The selected deflate-flate2 feature reuses the Rust compression stack. The XML event reader and chrono 0.4.46 calendar operations were already locked. This gives all three readers one set of part, expansion, traversal and XML limits on Windows x64, macOS ARM64 and Linux. No added native binary, converter, Java or Office runtime.

[Calamine 0.40.0](https://docs.rs/crate/calamine/0.40.0/source/) offers extensive spreadsheet support and streaming options. The standard rectangular range API can materialize large sparse regions. Direct events allow filtering hidden content before collecting values, retaining cell addresses and enforcing shared archive budgets for all formats. The tradeoff is a smaller set of number formats and no legacy binary extraction.

The all-target normal dependency diff adds zip, nix 0.32.0 (MIT), constant_time_eq 0.6.2 (MIT-0 option), typed-path 0.13.0, zeroize 1.9.2 and zeroize_derive 1.5.0 (MIT options). Build tooling adds cfg_aliases 0.2.2 (MIT). [Office notices](../src-tauri/OFFICE-NOTICES.txt) include upstream texts from the locked crate archives and the build helper's third-party notice. These options allow proprietary redistribution with applicable notices. The parser treats library failures as document failures. Keep both dependencies patched and retest malformed packages and installed extraction on upgrades.

## Image analysis decision

[image 0.25.10](https://docs.rs/crate/image/0.25.10/source/Cargo.toml) supplies portable Rust decoding with defaults disabled. Only JPEG, PNG, GIF, WebP, BMP and TIFF are enabled. We reuse the codec crates [gif](https://docs.rs/crate/gif/0.14.2/source/), [png](https://docs.rs/crate/png/0.18.1/source/) and [image-webp](https://docs.rs/crate/image-webp/0.2.5/source/) for frame information. Each offers MIT. [kamadak-exif](https://docs.rs/crate/kamadak-exif/0.6.2/source/) is BSD-2-Clause. [palette](https://docs.rs/crate/palette/0.7.7/source/) supplies OKLab conversion under the MIT option. SVG uses the existing quick-xml reader.

A separate imagesize reader would duplicate dimension handling for the same codecs. The GIF dependency color_quant implements NeuQuant for indexed output. We need opacity-weighted mass and predictable separation of dominant colors for five slots, so a bounded histogram groups samples using palette's color coordinates. HEIC and AVIF decoding are deferred to avoid adding native runtimes, codec licensing work or extra decoders without platform, security and size validation. The process and size limits apply even for supported codecs.

The locked normal dependency inventory and [bundled notices](../src-tauri/IMAGE-NOTICES.txt) include the transitive codec, color and numeric packages. The added graph has MIT or permissive BSD redistribution options. Preserve the selected license texts, copyrights and disclaimers in each installer. The notices use the published package sources. Pillow is only a developer tool for regenerating committed synthetic fixtures. No new frontend package, platform codec install or binary sidecar is required.

## English OCR decision

- Runtime. [tesseroxide 0.1.0](https://docs.rs/crate/tesseroxide/0.1.0/source/) ports the Tesseract 5 LSTM engine to Rust under Apache-2.0. It accepts grayscale buffers and reads Tesseract trained data. Its port is newer and less field-tested than upstream Tesseract. Pin the version, run it only in the disposable worker and retest fixtures on upgrades. The bundled [notices](../src-tauri/OCR-NOTICES.txt) include the upstream NOTICE, Apache terms, translated component notices, IJG README and dependency terms. This software is based in part on the work of the Independent JPEG Group.
- Model. [English tessdata_fast](https://github.com/tesseract-ocr/tessdata_fast/blob/main/eng.traineddata) is independently distributed under [Apache-2.0](https://github.com/tesseract-ocr/tessdata_fast/blob/main/LICENSE). The unmodified model is 4,113,088 bytes. The notices record the Git blob ID and SHA-256 digest. Both the worker and package checks verify that digest. Review weights and runtime separately on every update.
- Added runtime dependencies include permissive compression, checksum and PNG crates. [arboard](https://docs.rs/crate/arboard/3.7.0/source/) uses the MIT option with default features off on macOS and Windows. clipboard-win and error-code use Boost Software License 1.0. Linux uses existing GTK. The [all-target inventory](rust-licenses.txt) includes conditional backends such as X11 outside the active clipboard dependency graph of those platforms.
- Alternative integrations. Native Vision and Windows OCR differ in API and installed language availability. An ONNX solution such as ocrs needs independent detection and recognition weights and an additional inference runtime. Native Tesseract adds C++ and Leptonica build and packaging dependencies. The Rust port uses the same small English model across targets and reuses existing image decoders. For PDF scans, existing MIT-licensed lopdf can extract a constrained displayed image. This limits layout coverage while avoiding an additional PDF rendering engine.
- Developer comparison on Linux. A one-shot Tesseract 5.5.0 CLI with the same model, one thread and page mode 6 on seven unprocessed screenshots took a median 153 ms. It made 27 character and 13 word edits, mostly on the EXIF-rotated input. The single TIFF scan took 109 ms with zero edits. Our release pipeline with preprocessing made zero edits on these fixtures. This measures the complete paths, including orientation and process setup. It does not isolate engine quality or predict real-world accuracy. The CLI is neither shipped nor required.

## Preview decisions

The existing image stack supplies static decoding. [getrandom 0.3.4](https://docs.rs/crate/getrandom/0.3.4/source/) is now direct for local media tokens. It was already in the locked graph. The MIT option and upstream copyright are included in IMAGE-NOTICES.txt. Media relies on platform WebView decoders. The synthetic WAV tone and VP8 WebM test pattern under fixtures/media are developer test inputs. No playback binary, model or frontend package was added.

lopdf provides indexed text and physical page associations. Visual PDFium integration would require shipping and patching architecture-specific builds and their third-party notices, bounding rasterization and testing an additional parser boundary. Native PDFKit and Windows PDF APIs would need separate implementations with different document handling. This phase uses the existing inert page text. A syntax highlighter with language grammars would add bundle size and parsing work for every source preview. Monospace, numbered lines and bounded query highlights cover the current reader.

## Offline English sentence embeddings

The bundled [all-MiniLM-L6-v2](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2) checkpoint and uncased BERT vocabulary come from [@lat.md/embed-minilm-fp16 0.1.1](https://www.npmjs.com/package/@lat.md/embed-minilm-fp16/v/0.1.1) (Apache-2.0 package metadata and upstream weights, MIT wrapper notice retained). These permissive terms allow commercial redistribution with the applicable license, attribution and modification notices. See [SEMANTIC-NOTICES.txt](../src-tauri/SEMANTIC-NOTICES.txt). No npm runtime, external tokenizer, native ML runtime or remote asset is used.

The developer-only converter in scripts/benchmarks/convert_minilm.py checks the SHA-256 of the source tarball before reading its safetensors and tokenizer data. Run it with NumPy and the pinned tarball path to regenerate. Changes include symmetric signed-byte weights per output row, folding token type zero into position embeddings, dropping unused pooling weights and packing vocabulary in token ID order. The 23,289,915-byte result has SHA-256 `a28827df100c91379721ce30e9446d19c26b427ca3ea8f9dd991673436504158`. Verification covers exactly the bytes parsed. An absent or changed asset fails closed. Recheck provenance, digest, profile, quality and notices on any update.

MiniLM offers a small 384-dimensional English representation. Larger encoders add storage and CPU cost. ONNX Runtime would require platform binaries and notices. A general Rust graph interpreter such as RTen would add operator and graph dependencies. The chosen fixed-shape Rust encoder only accepts this checkpoint. Its CPU path keeps vocabulary rows quantized, expands projection matrices once and uses the maintained matrixmultiply 0.3.11 kernel with std and no internal thread pool. This trades active memory and some model-specific maintenance for a small portable dependency set. Alternatives were assessed for packaging and complexity, without claiming head-to-head speed or quality results.

The new runtime graph adds matrixmultiply 0.3.11, rawpointer 0.2.1 and memmap2 0.9.12 (MIT or Apache-2.0). Existing bytemuck 1.25.2 safely casts aligned anonymous pages. Existing unicode-normalization and sha2 handle accents and integrity. The checkpoint is never mapped as a mutable external file. See the [locked inventory](rust-licenses.txt).

## TinyCLIP

The [TinyCLIP model zoo](https://github.com/wkcn/TinyCLIP-model-zoo/blob/main/LICENSE) distributes the [Microsoft TinyCLIP](https://github.com/microsoft/Cream/tree/main/TinyCLIP) checkpoints under MIT. The [OpenAI CLIP tokenizer](https://github.com/openai/CLIP/blob/main/LICENSE) has a separate MIT notice. Both allow commercial modification and redistribution with notices. Ship `VISUAL-NOTICES.txt` alongside the modified checkpoint. The training corpus is not redistributed. The license grants do not guarantee accuracy or clear third-party rights in model inputs.

- [TinyCLIP-auto-ViT-22M-32-Text-10M-LAION400M.pt](https://github.com/wkcn/TinyCLIP-model-zoo/releases/download/checkpoints/TinyCLIP-auto-ViT-22M-32-Text-10M-LAION400M.pt) as `22.pt`, SHA-256 `fadfe0486c7eb64208d2cfe4dec08120b284a37a11dc2c63cb5dfbac0ed4f018`.
- [CLIP merges](https://raw.githubusercontent.com/openai/CLIP/main/clip/bpe_simple_vocab_16e6.txt.gz), SHA-256 `924691ac288e54409236115652ad4aa250f48203de50a9e4722a6ecd48d6804a`.
- Developer conversion only, using NumPy and `python3 scripts/benchmarks/convert_visual.py 22.pt bpe_simple_vocab_16e6.txt.gz tinyclip.q8`. The converter checks both inputs before reading tensors. Run only on trusted upstream files. Signed int8 rows with per-row scales and merged BPE tables total 58,223,902 bytes. Runtime checks size and SHA-256 `075113627529428243785320ae43a116e5e27d01b4db3bd708a5a5244de75692` on private bytes before reading any weights.

[MobileCLIP model terms](https://github.com/apple/ml-mobileclip/blob/main/LICENSE_MODELS) specify research use. Full CLIP ViT-B/32 has a substantially larger parameter footprint. The smaller 8M TinyCLIP was slower on images here and missed more targets. See [measurements](BENCHMARKS.md#visual-retrieval). Reusing the Rust matrix kernel and digest code avoids a second runtime, GPU requirement or platform binary. Only the fixed architectures are supported. English tokenization is simplified for ordinary descriptions. No new production dependencies. The existing PNG decoder is also used by storage tests.

## Floating search

[global-hotkey 0.11.0](https://docs.rs/crate/global-hotkey/0.11.0/source/) from the Tauri project wraps RegisterHotKey on Windows and RegisterEventHotKey on macOS. We use its Rust API for ordinary chords, with no plugin permission or media event tap. The MIT option permits commercial redistribution. The Windows lockfile additions use the same license option. On Linux the upstream backend polls and cannot reliably report every failed grab. The existing [x11rb](https://docs.rs/crate/x11rb/0.13.2/source/) and Tokio libraries allow checked X11 registrations and event-driven dispatch. xkeysym in the all-target inventory is conditional. tempfile handles atomic settings replacement. Existing Windows and AppKit bindings support focus restoration.

See the [inventory](rust-licenses.txt) and [bundled notices](../src-tauri/LAUNCHER-NOTICES.txt). Installer verification compares the installed notices with the sources. No additional model, frontend package or system service is required.

## Resource notifications

Phase 14 reuses locked dependencies. Windows power and memory APIs use windows-sys 0.61.2 (MIT option). Apple power notifications link to system IOKit and CoreFoundation frameworks. Linux uses the existing gio 0.22.11 Rust bindings (MIT, GLib 2.64 memory monitor API) and dynamic system GLib/GIO libraries. Settings use serde_json 1.0.157 (MIT or Apache-2.0) and tempfile. No additional package versions, native runtimes, bundled models or Tauri permissions. See the [license inventory](rust-licenses.txt).

## Phase 15 database creation

The storage build uses the same bundled SQLite through rusqlite 0.37.0 (MIT), tempfile 3.27.0 (MIT) and flate2 1.1.11 (MIT or Apache-2.0) to generate the compressed, empty schema. At runtime tempfile provides no-clobber publication and flate2 decodes the embedded asset. These versions already ship in the dependency graph. The existing Rust license inventory and notices apply. SQLite's built-in JSON table functions handle bound integer IDs. No loadable SQLite extension, external database file or runtime download is needed.

## Local storage preflight

Storage directly reuses the locked libc 0.2.192 (MIT or Apache-2.0) on Unix for statvfs and windows-sys 0.61.2 (MIT or Apache-2.0) for GetDiskFreeSpaceExW. No additional runtime, permission plugin or model. SQLite dbstat and FTS5 use the existing bundled build.

## Phase 17 development tools

Terser 5.46.1 (BSD-2-Clause) minifies the Vite production build. Its source-map and CLI helpers run at build time. The Playwright adapter @axe-core/playwright 4.11.1 and axe-core 4.11.4 (MPL-2.0) run only in browser tests. These tools and their code are absent from the application runtime. The production dependency set is unchanged. Keep the React and scheduler notices when distributing the minified application.

## Offline license verification

The Rust verifier uses [ed25519-dalek 2.2.0](https://docs.rs/ed25519-dalek/2.2.0/ed25519_dalek/struct.VerifyingKey.html#method.verify_strict) with default features off. It supplies strict Ed25519 verification without a second native crypto runtime, batch verifier or precomputed speed tables. No custom cryptography. The locked release and its curve25519-dalek 4.1.4 dependency use BSD-3-Clause, as does subtle. The locked RustCrypto dependencies, generic-array, derive and conditional fiat-crypto code permit MIT redistribution. Existing base64, chrono, serde, serde_json and tempfile provide encoding, date validation, deserialization and persistence. Tests alone create transient synthetic signing credentials with OS entropy. No new frontend dependency.

Review Cargo.lock and [packaged license notices](../src-tauri/LICENSE-NOTICES.txt) for exact versions and attribution from the registry packages. Preserve copyright notices, license texts, disclaimers and BSD non-endorsement restrictions in source and binary distribution. The installer smoke checks compare installed notices byte for byte. These dependencies permit proprietary redistribution under those conditions. Recheck upstream advisories, notices and compatibility before any commercial release.

## Reproducing application notices

The normal all-target inventory has 481 external package/version pairs at the audit fix. It includes platform alternatives and procedural macros. It is a conservative superset of the Rust code linked into any one binary. No new runtime packages are required.

With the frozen pnpm install and a complete locked Cargo source cache, run `node scripts/packaging/notices.mjs` to compare or add `--write` to regenerate the inventory and both aggregate notices. For dependency maintenance, populate the all-platform cache with `cargo fetch --locked` once if needed. The generator itself is offline. Review diffs and upstream notices before accepting new licenses.

- [Frontend](../src-tauri/FRONTEND-NOTICES.txt) resolves production imports including the nested scheduler and preserves the installed MIT texts for React, React DOM, scheduler and the Tauri API.
- [Rust](../src-tauri/RUST-NOTICES.txt) includes the lock digest, normal graph, grouped top-level license, copyright and notice files and LICENSES directory contents. Existing feature notices remain bundled. Includes all offered options where supplied. Use permissive alternatives where available and satisfy combined terms. Retain the exact MPL-covered sources for recipients.
- For packages without local texts the reviewed workspace copies in [licenses](../scripts/packaging/licenses) come from [Dropbox](https://github.com/dropbox/rust-alloc-no-stdlib/blob/0a81fd6928ea3b33c8cd484aa4575d50ffb98012/LICENSE), [dlopen2](https://github.com/OpenByteDev/dlopen2/blob/cc80e4a0a90d499b677fdf7743699b4b3a43a989/LICENSE), [webview2-rs](https://github.com/wravery/webview2-rs/blob/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE) and [objc2](https://github.com/madsmtm/objc2/blob/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/LICENSE.md). The latter links to the standard MIT grant, included with project attribution for the MIT-only bindings. Review its Apple SDK caveat before commercial release.
- Standard texts are shared with compatible locked packages. Use the BSL-1.0 text for clipboard-win, MPL-2.0 for selectors, Apache-2.0 for the alternative dual or triple licensed platform crates listed in the generator. Recheck any workspace overrides when versions change.

This inventory assists distribution review. It cannot certify SDK terms, nested vendored components, model provenance, proprietary WebView2 redistribution or future release artifacts.
