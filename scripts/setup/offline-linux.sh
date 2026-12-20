#!/usr/bin/env bash
# Execute a local probe without network interfaces. Expose only the missing WebKit helpers.
set -eu
args=()
if [[ -n "${WEBKIT_OVERLAY:-}" ]]; then
  lib=/usr/lib/x86_64-linux-gnu
  args=(--overlay-src "$lib" --overlay-src "$WEBKIT_OVERLAY" --ro-overlay "$lib")
fi
exec bwrap --bind / / "${args[@]}" --dev /dev --unshare-net "$@"
