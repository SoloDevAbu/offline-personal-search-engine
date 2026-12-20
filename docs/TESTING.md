# Validation

Use pnpm verify before each PR. It runs the workflow ban, ESLint, Prettier, strict TypeScript, Vitest, rustfmt, Clippy, Rust units, persistence and FTS5 integration, production build and performance smoke tests. pnpm verify:full adds the workspace integration suite, browser, native and repeated performance runs. Both return nonzero on failure. Inspect reports/validation.json and console output. Packaging is separate.

Run pnpm test, pnpm test:rust or pnpm test:integration individually. Vitest mocks IPC. Run pnpm build before pnpm test:e2e. Playwright runs Chromium without IPC and rejects external requests. It exercises error handling and offline keyboard controls.

pnpm test:native uses real IPC and a visible release window with a test-only callback. Linux uses Xvfb when DISPLAY is unset. Set OFFLINE_PROBE=1 with bubblewrap to isolate networking (automatic with WEBKIT_OVERLAY). On supported desktops disconnect networking manually for a strict offline run. Proxy settings alone do not prove isolation. Linux captures only the application. On a clean dedicated Windows or macOS test desktop set CAPTURE_TEST_DESKTOP=1 to opt into full-screen capture. Never share unreviewed images.
