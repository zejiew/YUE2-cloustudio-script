#!/usr/bin/env bash
# Installs the music engine alone, into an installation the setup step has
# already built the service for: the page and music-server are there, and no
# yue-server is.
#
#   scripts/install-engine.sh
#
# The setup step takes the engine out of the studio's own Linux package, which
# it finds through GitHub's API - and that API answers an unauthenticated
# caller 60 times an hour, so a machine that has already set up a few times
# gets nothing back and skips the engine without failing loudly. This script
# builds the download address from the version instead: the releases name their
# assets `YuE2-Studio-<version>-linux-amd64.deb`, so no API is asked at all.
#
# Environment:
#   YUE2_ROOT      where everything is (default: /workspace/yue2)
#   YUE2_VERSION   the release to take (default: the checkout's own version)
#   YUE2_DEB       a .deb already on disk, downloaded by hand
set -euo pipefail

root="${YUE2_ROOT:-/workspace/yue2}"
repo="$(cd "$(dirname "$0")/.." && pwd)"
engine_dir="$root/engine"

say() { printf '[..] %s\n' "$*"; }
die() { printf '[ERROR] %s\n' "$*" >&2; exit 1; }

if [ -x "$engine_dir/yue-server" ]; then
  say "engine: already at $engine_dir/yue-server"
  "$engine_dir/yue-server" --help >/dev/null 2>&1 && say "engine: it runs" || say "engine: it does not start; look at the error below"
  exit 0
fi

version="${YUE2_VERSION:-}"
if [ -z "$version" ]; then
  # The engine has to speak the protocol this source speaks: the package of a
  # newer studio may hold an engine that asks for fields this build never sends.
  version="$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$repo/desktop/src-tauri/tauri.conf.json" | head -1)"
  [ -n "$version" ] || version="4.0.0"
fi

if [ -z "${YUE2_DEB:-}" ]; then
  url="https://github.com/timoncool/YuE2-Studio/releases/download/v${version}/YuE2-Studio-${version}-linux-amd64.deb"
  YUE2_DEB="$root/YuE2-Studio-${version}-linux-amd64.deb"
  if [ -f "$YUE2_DEB" ] && [ "$(stat -c%s "$YUE2_DEB" 2>/dev/null || echo 0)" -gt 100000000 ]; then
    say "engine: the package is already downloaded"
  else
    say "engine: downloading v$version ($(basename "$YUE2_DEB"), about 486 MB)"
    say "         $url"
    # -C - resumes: a dropped connection 400 MB in is worth keeping
    curl -fL -C - --retry 3 --retry-delay 2 -o "$YUE2_DEB" "$url" || {
      size="$(stat -c%s "$YUE2_DEB" 2>/dev/null || echo 0)"
      die "the download failed after ${size} bytes; run this again to resume, or download by hand and set YUE2_DEB to the file"
    }
  fi
fi
[ -f "$YUE2_DEB" ] || die "$YUE2_DEB is not a file"

say "engine: unpacking $(basename "$YUE2_DEB")"
rm -rf "$root/unpacked"
mkdir -p "$root/unpacked"
# `dpkg-deb` comes with Debian's dpkg, which a slim container may not have;
# `ar` and `tar` take the same bytes out of a .deb.
if command -v dpkg-deb >/dev/null 2>&1; then
  dpkg-deb -x "$YUE2_DEB" "$root/unpacked"
else
  ( cd "$root" && ar x "$(basename "$YUE2_DEB")" )
  data="$(ls "$root"/data.tar.* 2>/dev/null | head -1)"
  [ -n "$data" ] || die "the package holds no data.tar; unpack $(basename "$YUE2_DEB") by hand"
  tar -xf "$data" -C "$root/unpacked"
  rm -f "$root"/data.tar.*
fi

found="$(dirname "$(find "$root/unpacked" -name yue-server -type f -print -quit 2>/dev/null)")"
[ -n "$found" ] && [ -x "$found/yue-server" ] || die "the package carries no yue-server; look under $root/unpacked"
cp -a "$found" "$engine_dir"
say "engine: $engine_dir/yue-server"

# The engine is built against libraries the package carries beside it and
# against the display driver; a missing one is why it would refuse to start.
missing="$(ldd "$engine_dir/yue-server" 2>/dev/null | grep 'not found' || true)"
if [ -n "$missing" ]; then
  say "engine: libraries it needs are not on this machine:"
  printf '%s\n' "$missing" | sed 's/^/         /'
  say "         a slim container often lacks libgomp1 and libvulkan1:"
  say "         apt-get install -y libgomp1 libvulkan1"
fi

if "$engine_dir/yue-server" --help >/dev/null 2>&1; then
  say "engine: it runs"
else
  say "engine: it does not start - the error above is what to fix"
  "$engine_dir/yue-server" --help 2>&1 | head -5 | sed 's/^/         /'
fi

rm -rf "$root/unpacked"

cat <<EOF

The engine is in place. Now restart the service:

  bash scripts/run-cloud-backend.sh

It will stop looking for an engine and start one on its own.
EOF
