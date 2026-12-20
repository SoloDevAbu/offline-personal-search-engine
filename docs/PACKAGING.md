# Native packaging

Use [setup](ENVIRONMENT_SETUP.md) first. Packaging may need downloads of bundling tools and WebView2. Runtime works locally.

- Windows x64 Developer Prompt with MSVC and Windows SDK, run pnpm package:windows. Target x86_64-pc-windows-msvc. Generates NSIS with offline WebView2 installer. Checks PE architecture and NSIS marker.
- Apple Silicon including M1, run pnpm package:macos. Target aarch64-apple-darwin. Checks lipo architecture and hdiutil verify on DMG.

Both require native hosts, build optimized binaries with Cargo locked and report size plus SHA-256 sidecars in target/{triple}/release/bundle. Verify installation, offline launch and removal on clean machines. Before commercial distribution review licenses, Authenticode signing, Developer ID signing, hardened runtime, notarization and stapling. No publication or signing credentials are configured.
