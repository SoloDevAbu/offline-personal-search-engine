# Source from bash on Debian 13 amd64 hosts without sudo. Keep APT state private.
phase_zero_deps() {
  local base lib key
  [[ $(dpkg --print-architecture) == amd64 && $(cat /etc/debian_version) == 13.* ]] || { echo "Requires Debian 13 amd64" >&2; return 1; }
  key=$(sha256sum "${BASH_SOURCE[0]}" /var/lib/dpkg/status | sha256sum) || return
  base="${XDG_CACHE_HOME:-$HOME/.cache}/phase-zero/${key%% *}"
  lib="$base/root/usr/lib/x86_64-linux-gnu"
  if [[ ! -f "$base/complete" || ! -x "$lib/webkit2gtk-4.1/WebKitWebProcess" || ! -x "$base/root/usr/bin/Xvfb" && ! -x /usr/bin/Xvfb ]]; then
    mkdir -p "$base"/{lists/partial,archives/partial,root} || return
    echo 'deb https://deb.debian.org/debian trixie main' >"$base/sources.list"
    local -a apt=(apt-get -o "Dir::Etc::sourcelist=$base/sources.list" -o Dir::Etc::sourceparts=- -o "Dir::State::lists=$base/lists" -o "Dir::Cache=$base" -o Debug::NoLocking=true)
    "${apt[@]}" update || return
    "${apt[@]}" -y --no-install-recommends --download-only install libwebkit2gtk-4.1-dev libssl-dev xvfb xauth || return
    local file link name
    for file in "$base"/archives/*.deb; do dpkg-deb -x "$file" "$base/root" || return; done
    sed -i "s|^prefix=/usr|prefix=$base/root/usr|" "$lib"/pkgconfig/*.pc || return
    for link in "$lib"/*.so; do
      if [[ -L "$link" && ! -e "$link" ]]; then
        name=$(basename "$(readlink "$link")")
        if [[ -f "/usr/lib/x86_64-linux-gnu/$name" ]]; then ln -s "/usr/lib/x86_64-linux-gnu/$name" "$lib/$name"; fi
      fi
    done
    touch "$base/complete"
  fi
  mkdir -p "$base/overlay"
  ln -sfn "$lib/webkit2gtk-4.1" "$base/overlay/webkit2gtk-4.1"
  export WEBKIT_OVERLAY="$base/overlay"
  export PATH="$HOME/.cargo/bin:$base/root/usr/bin:$PATH"
  export LIBRARY_PATH="$lib" LD_LIBRARY_PATH="$lib"
  export PKG_CONFIG_PATH="$lib/pkgconfig:$base/root/usr/share/pkgconfig"
  pkg-config --modversion webkit2gtk-4.1
}
phase_zero_deps
