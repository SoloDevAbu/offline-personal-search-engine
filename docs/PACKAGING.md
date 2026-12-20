# Native packaging

Use [setup](ENVIRONMENT_SETUP.md) first. Packaging may need downloads of bundling tools and WebView2. Runtime works locally.

- Windows x64 Developer Prompt with MSVC and Windows SDK, run pnpm package:windows. Target x86_64-pc-windows-msvc. Generates NSIS with offline WebView2 installer. Checks PE architecture and NSIS marker.
- Apple Silicon including M1, run pnpm package:macos. Target aarch64-apple-darwin. Checks lipo architecture and hdiutil verify on DMG.

Both require native hosts, build optimized binaries with Cargo locked and report size plus SHA-256 sidecars in target/{triple}/release/bundle. Verify installation, offline launch and removal on clean machines. Before commercial distribution review licenses, Authenticode signing, Developer ID signing, hardened runtime, notarization and stapling. No publication or signing credentials are configured.

On disposable, clean native test hosts only, set RELEASE_TEST_HOST=1 and run pnpm release:check. It selects the matching package command, verifies the fresh installer and runs an installed-window smoke test. Windows installs silently into a temporary directory and may modify user registry state. macOS mounts the DMG read-only, copies the app, detaches the image, checks ARM64 and observes the window using Swift. Require a graphical session. Discard the test host after the run. This checks launch and shutdown separately from the instrumented IPC tests. Neither path was executed in Linux. Require independent native evidence before distribution.
