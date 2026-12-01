#!/usr/bin/env bash
# Puts the studio's service and its engine on a Linux box without a desktop:
# a cloud IDE (Cloud Studio), a container, a server. The page is built with it
# and served by the service itself, so the address opens the studio in a
# browser - no window, no reverse proxy, no CORS.
#
#   scripts/setup-cloud-studio.sh
#
# Then start it:
#   scripts/run-cloud-backend.sh
#
# Environment:
#   YUE2_ROOT   where everything is put (default: /workspace/yue2)
#   YUE2_DEB    a downloaded .deb of the Linux build (skips the download)
#   YUE2_REPO   the checkout to build the service from (default: the script's parent)
#
# The engine and the CUDA libraries it imports come with the package; the
# models are fetched later, from the studio's own Setup screen or its API.
set -euo pipefail

root="${YUE2_ROOT:-/workspace/yue2}"
repo="${YUE2_REPO:-$(cd "$(dirname "$0")/.." && pwd)}"
port="${YUE_STUDIO_PORT:-8791}"

say() { printf '[..] %s\n' "$*"; }
die() { printf '[ERROR] %s\n' "$*" >&2; exit 1; }

[ "$(uname -s)" = "Linux" ] || die "this puts the service on Linux; on Windows the studio is its own window"

mkdir -p "$root"

# ── 1. The tools the service is built with ──────────────────────────────────
say "packages"
if command -v apt-get >/dev/null 2>&1; then
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -q >/dev/null
  apt-get install -y -q --no-install-recommends \
    build-essential pkg-config cmake ninja-build nasm autoconf automake libtool \
    curl ca-certificates git unzip xz-utils libssl-dev libasound2-dev \
    libvulkan1 libgomp1 patchelf file >/dev/null
else
  say "not apt-get: make sure cmake, ninja, a C compiler and libvulkan1 are installed"
fi

# The toolchain the lockfile needs. `sysinfo 0.40` and its neighbours ask for
# 1.95; a distribution's own rustc is often far behind (Cloud Studio ships
# 1.93), and having *a* cargo is not the same as having a new enough one.
MSRV=1.95

# Whether the rustc in use is at least `MSRV`, compared number by number.
rustc_is_new_enough() {
  local have
  have="$(rustc --version 2>/dev/null | awk '{print $2}')"
  [ -n "$have" ] || return 1
  # 1.93.0 / 1.95.0 / 1.100.2 - the minor decides, the patch never hurts
  local major minor
  major="$(echo "$have" | cut -d. -f1)"
  minor="$(echo "$have" | cut -d. -f2)"
  local want_major want_minor
  want_major="$(echo "$MSRV" | cut -d. -f1)"
  want_minor="$(echo "$MSRV" | cut -d. -f2)"
  [ "$major" -gt "$want_major" ] 2>/dev/null && return 0
  [ "$major" -lt "$want_major" ] 2>/dev/null && return 1
  [ "$minor" -ge "$want_minor" ] 2>/dev/null
}

# rustup, not a distribution package: only rustup can move a toolchain forward
# on a box nobody logged into.
if ! command -v rustup >/dev/null 2>&1; then
  say "rustup"
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable >/dev/null
fi
# shellcheck disable=SC1091
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
export PATH="$HOME/.cargo/bin:$PATH"

# `rust-toolchain.toml` names a channel, and rustup obeys it over the default.
# The file used to pin `stable-x86_64-pc-windows-msvc`, which is not a channel
# on Linux at all: cargo stopped with "target triple in channel name". The file
# says plain "stable" now, and this export keeps an older checkout working too -
# the same override upstream's Linux build uses.
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable}"

if ! rustc_is_new_enough; then
  say "rustc $(rustc --version 2>/dev/null | awk '{print $2}') is older than $MSRV: updating stable"
  rustup update stable >/dev/null 2>&1 || rustup toolchain install stable --profile minimal >/dev/null
  rustup default stable >/dev/null 2>&1
  hash -r
  if ! rustc_is_new_enough; then
    die "rustc is still $(rustc --version 2>/dev/null | awk '{print $2}') after updating; the lockfile needs $MSRV or newer. A rustc from a distribution package shadows rustup in PATH: remove it (apt remove rustc cargo), or put \$HOME/.cargo/bin first"
  fi
fi
say "rustc $(rustc --version | awk '{print $2}')"
if ! command -v node >/dev/null 2>&1; then
  say "node 22"
  version="$(curl -s https://nodejs.org/dist/latest-v22.x/ | grep -o 'node-v22[0-9.]*-linux-x64.tar.xz' | head -1)"
  [ -n "$version" ] || die "the node release list could not be read"
  mkdir -p /usr/local/lib/node
  curl -sL "https://nodejs.org/dist/latest-v22.x/$version" | tar -xJ -C /usr/local/lib/node --strip-components=1
  ln -sf /usr/local/lib/node/bin/node /usr/local/bin/node
  ln -sf /usr/local/lib/node/bin/npm /usr/local/bin/npm
  ln -sf /usr/local/lib/node/bin/npx /usr/local/bin/npx
fi

# ── 2. The page, built with the checkout ────────────────────────────────────
say "page: npm --prefix app ci && npm --prefix app run build"
(cd "$repo" && npm --prefix app ci --no-audit --no-fund && npm --prefix app run build)
rm -rf "$root/web"
cp -a "$repo/app/dist" "$root/web"
[ -f "$root/web/index.html" ] || die "the page built no index.html"

# ── 3. The service ──────────────────────────────────────────────────────────
say "service: cargo build --release -p music-server"
(cd "$repo" && cargo build --release -p music-server)
cp "$repo/target/release/music-server" "$root/music-server"
chmod +x "$root/music-server"

# ── 4. The engine ───────────────────────────────────────────────────────────
# The packaged Linux build already holds the engine and the CUDA libraries it
# imports; taking them from it is faster and more faithful than a fresh build
# of yue2.cpp, and it is the same binary the release ships.
engine_dir="$root/engine"
if [ -x "$engine_dir/yue-server" ]; then
  say "engine: already at $engine_dir"
else
  if [ -z "${YUE2_DEB:-}" ]; then
    # The engine has to speak the protocol this source speaks: the release tag
    # is the studio's own version, and a newer package's engine may ask for
    # fields this build never sends. YUE2_VERSION overrides.
    version="${YUE2_VERSION:-$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$repo/desktop/src-tauri/tauri.conf.json" | head -1)}"
    [ -n "$version" ] || version="4.0.0"
    # Built from the version, not looked up through the API: an unauthenticated
    # caller gets 60 API requests an hour, and a machine that had already set
    # up a few times got an empty answer, took it for "no such asset" and left
    # the engine out without failing. The releases name their assets
    # `YuE2-Studio-<version>-linux-amd64.deb`, so the address is known.
    url="https://github.com/timoncool/YuE2-Studio/releases/download/v${version}/YuE2-Studio-${version}-linux-amd64.deb"
    YUE2_DEB="$root/$(basename "$url")"
    say "engine: downloading v$version"
    say "         $url"
    # -C - resumes, so a dropped connection 400 MB in is not lost
    curl -# -fL -C - --retry 3 --retry-delay 2 -o "$YUE2_DEB" "$url" || true
    if [ ! -s "$YUE2_DEB" ]; then
      say "engine: the download brought nothing; asking the releases API for the asset"
      api="https://api.github.com/repos/timoncool/YuE2-Studio/releases/tags/v$version"
      url="$(curl -sSL "$api" | grep -o 'https://[^"]*-amd64\.deb' | head -1)"
      [ -n "$url" ] || die "no linux-amd64 .deb for v$version; check https://github.com/timoncool/YuE2-Studio/releases, or download one and set YUE2_DEB to its path"
      YUE2_DEB="$root/$(basename "$url")"
      curl -# -fL -C - --retry 3 -o "$YUE2_DEB" "$url"
    fi
  fi
  [ -f "$YUE2_DEB" ] || die "$YUE2_DEB is not a file"
  say "engine: unpacking $(basename "$YUE2_DEB")"
  rm -rf "$root/unpacked"
  mkdir -p "$root/unpacked"
  # `dpkg-deb` comes with Debian's dpkg, which a slim container may not have;
  # `ar` and `tar` are enough to take the same bytes out of a .deb.
  if command -v dpkg-deb >/dev/null 2>&1; then
    dpkg-deb -x "$YUE2_DEB" "$root/unpacked"
  else
    ( cd "$root" && ar x "$YUE2_DEB" )
    data="$(ls "$root"/data.tar.* 2>/dev/null | head -1)"
    [ -n "$data" ] || die "the package holds no data.tar; unpack $(basename "$YUE2_DEB") by hand"
    tar -xf "$data" -C "$root/unpacked"
    rm -f "$root"/data.tar.*
  fi
  found=""
  for guess in "$root/unpacked/usr/lib/YuE2 Studio/resources/yue2-cpp" "$root/unpacked/usr/lib/"*/resources/yue2-cpp "$root/unpacked/opt/"*/resources/yue2-cpp; do
    if [ -x "$guess/yue-server" ]; then found="$guess"; break; fi
  done
  if [ -z "$found" ]; then
    say "engine: not at the usual place; looking for yue-server"
    found="$(dirname "$(find "$root/unpacked" -name yue-server -type f -print -quit 2>/dev/null)")"
  fi
  [ -n "$found" ] && [ -x "$found/yue-server" ] || die "the package carries no yue-server; look under $root/unpacked"
  cp -a "$found" "$engine_dir"
  say "engine: $engine_dir/yue-server"
fi

# ── 5. A key, and the settings file the service reads ───────────────────────
mkdir -p "$root/data"
if [ ! -f "$root/data/studio-settings.json" ]; then
  key="$(head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  python3 - "$root/data/studio-settings.json" "$key" <<'PY'
import json, os, sys
path, key = sys.argv[1], sys.argv[2]
os.makedirs(os.path.dirname(path), exist_ok=True)
with open(path, "w") as handle:
    json.dump({"network": {"enabled": True, "key": key}}, handle, indent=1)
PY
  say "access key: $key"
else
  say "settings kept: $root/data/studio-settings.json"
fi

cat <<EOF

Done. Start it with:

  YUE2_ROOT=$root YUE_STUDIO_PORT=$port scripts/run-cloud-backend.sh

The key is printed at start; open the published address with ?key=<key> once.
EOF
