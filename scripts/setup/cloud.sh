#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
export PATH="$HOME/.cargo/bin:$PATH"
if ! command -v rustup >/dev/null; then
  installer=$(mktemp)
  curl -fsSL https://sh.rustup.rs -o "$installer"
  sh "$installer" -y --profile minimal --default-toolchain 1.95.0 --component rustfmt,clippy
fi
if ! command -v cc >/dev/null || ! command -v xauth >/dev/null || ! python3 -c "import psutil" || ! pkg-config --exists webkit2gtk-4.1 gtk+-3.0 openssl || ! command -v Xvfb >/dev/null || ! command -v import >/dev/null; then
  admin=()
  if (( EUID )); then
    command -v sudo >/dev/null || { echo "Install native Debian packages as admin or source scripts/setup/debian-local.sh" >&2; exit 1; }
    admin=(sudo)
  fi
  "${admin[@]}" apt-get update
  "${admin[@]}" apt-get install -y build-essential pkg-config libwebkit2gtk-4.1-dev libssl-dev librsvg2-dev xvfb xauth imagemagick python3-psutil
fi
command -v pnpm >/dev/null || npm install -g pnpm@11.25.0
pnpm run setup
