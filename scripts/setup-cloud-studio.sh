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

if ! command -v cargo >/dev/null 2>&1; then
  say "rust stable"
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable >/dev/null
  # shellcheck disable=SC1091
  . "$HOME/.cargo/env"
fi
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
    say "engine: fetching the Linux package from GitHub releases"
    url="$(curl -sSfL https://api.github.com/repos/timoncool/YuE2-Studio/releases/latest \
      | grep -o 'https://[^"]*_amd64\.deb' | head -1)"
    [ -n "$url" ] || die "no .deb in the latest release; download one and set YUE2_DEB to its path"
    YUE2_DEB="$root/$(basename "$url")"
    curl -sSfL -o "$YUE2_DEB" "$url"
  fi
  [ -f "$YUE2_DEB" ] || die "$YUE2_DEB is not a file"
  say "engine: unpacking $(basename "$YUE2_DEB")"
  rm -rf "$root/unpacked"
  dpkg-deb -x "$YUE2_DEB" "$root/unpacked"
  found=""
  for guess in "$root/unpacked/usr/lib/YuE2 Studio/resources/yue2-cpp" "$root/unpacked/opt/"*/resources/yue2-cpp; do
    if [ -x "$guess/yue-server" ]; then found="$guess"; break; fi
  done
  [ -n "$found" ] || die "the package carries no yue-server; look in $root/unpacked/usr/lib"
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
