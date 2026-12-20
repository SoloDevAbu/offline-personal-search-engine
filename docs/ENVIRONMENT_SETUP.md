# Setup

Use Node 24.22.3, pnpm 11.25.0, rustup, Git and Python 3 with psutil (tested 7.2.2). Use a virtual environment and `python -m pip install psutil==7.2.2` if missing. Install rustup from rustup.rs. Cargo uses rust-toolchain.toml. Windows needs x64 Visual Studio C++ Build Tools, Windows SDK and WebView2. Use an x64 developer prompt. Apple Silicon needs native ARM64 Node, Xcode command line tools and a graphical session.

From the repository root on Debian Codex Cloud run `bash scripts/setup/cloud.sh`. On other supported systems run `pnpm run setup`. Include **run** for setup and doctor because pnpm reserves both names. The project checks pinned tools, installs locked dependencies and uses system Chromium on Linux or installs Playwright Chromium. Run `pnpm run doctor` for prerequisite checks and `pnpm verify:full` for actual readiness. Development downloads require internet. Runtime uses embedded assets.

On Debian 13 amd64 without sudo, with compiler, pkg-config, ImageMagick, bubblewrap and Python already installed, use a writable home and run the following in bash. The signed APT packages are extracted locally. Re-source the helper in each new shell. Native probes need permission to create user and network namespaces.

```bash
source scripts/setup/debian-local.sh
bash scripts/setup/cloud.sh
pnpm verify:full
```

For interactive use with local WebKit libraries, start Vite and Tauri in the same namespace with networking available, or use a system WebKit installation. The headless probe wraps only the packaged executable. On systems with managed read-only homes set writable CARGO_HOME and XDG_CACHE_HOME before setup. Keep setup variables out of the application.

## Reuse between Cloud tasks

Use the setup command above at initial provisioning or after prerequisite changes. Start subsequent tasks with the SDK environment active and pnpm run doctor. No development server, compilation, installer or full suite is needed at initialization. For this rootless Debian host the install script first sources scripts/setup/debian-local.sh. The helper keys the SDK by its own contents and Debian package state. Use a fresh cache when the SDK or base image changes. Check availability again after restoring a snapshot.

Keep pnpm's integrity-checked content store, Cargo registry and Playwright's versioned browser cache in the development account. Frozen installation with --prefer-offline permits missing registry metadata to be verified. Never bypass supply-chain checks to force offline setup. Let the pinned rustup toolchain and Cargo fingerprints manage compatible incremental work within a trusted checkout. Keep target and node_modules local to one environment. Change build directories on incompatible native SDK or compiler changes. Do not routinely clean, share compiled outputs or assume any cache persists across machines.
