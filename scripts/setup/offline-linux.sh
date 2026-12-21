#!/usr/bin/env bash
# Keep networking isolated even on a hosted image without unprivileged
# user namespaces. Do not change AppArmor policy or run the app as root.
set -eu
args=()
if [[ -n "${WEBKIT_OVERLAY:-}" ]]; then
  lib=/usr/lib/x86_64-linux-gnu
  args=(--overlay-src "$lib" --overlay-src "$WEBKIT_OVERLAY" --ro-overlay "$lib")
elif [[ "${GITHUB_ACTIONS:-}" == true && "${RUNNER_OS:-}" == Linux ]] &&
     ! bwrap --ro-bind / / --unshare-net /usr/bin/true; then
  echo "Using a network-isolated systemd service as the runner user" >&2
  exec sudo -n /usr/bin/systemd-run --quiet --collect --pipe --wait \
    --uid="$(id -u)" --gid="$(id -g)" --working-directory="$PWD" \
    --property=PrivateNetwork=yes --property=NoNewPrivileges=yes \
    --setenv="PATH=$PATH" --setenv="HOME=$HOME" --setenv="BENCH_CLASS=$BENCH_CLASS" \
    /usr/bin/env "$@"
fi
exec bwrap --bind / / "${args[@]}" --dev /dev --unshare-net "$@"
