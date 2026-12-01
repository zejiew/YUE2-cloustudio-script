#!/usr/bin/env bash
# The studio's service on a Linux box without a desktop: a container, a cloud
# IDE, a server. It serves the page itself (see crates/music-server/src/remote.rs
# and YUE_FRONTEND_DIST), starts the engine it finds, and opens on the address
# the host publishes - no reverse proxy, no CORS, no window.
#
#   scripts/run-cloud-backend.sh
#
# Environment:
#   YUE2_ROOT          where this script's folder and the extracted package are (default: /workspace/yue2)
#   YUE_STUDIO_PORT    the port to listen on (default: 8791)
#   YUE_FRONTEND_DIST  the page's build (default: $YUE2_ROOT/web)
#   YUE_ENGINE_ROOT    the engine's folder (default: discovered under $YUE2_ROOT)
#   YUE_STUDIO_DATA_ROOT  settings, models, library (default: $YUE2_ROOT/data)
#   YUE_NETWORK_ACCESS on = listen on every address and print the key (default: on here)
#   ACCESS_KEY         a key of your own instead of a generated one
#
# The key is printed at start: open https://<host>/?key=<key> once, and the
# browser keeps it as a cookie.
set -euo pipefail

root="${YUE2_ROOT:-/workspace/yue2}"
port="${YUE_STUDIO_PORT:-8791}"
export YUE_STUDIO_PORT="$port"
export YUE_FRONTEND_DIST="${YUE_FRONTEND_DIST:-$root/web}"
export YUE_STUDIO_DATA_ROOT="${YUE_STUDIO_DATA_ROOT:-$root/data}"
export YUE_NETWORK_ACCESS="${YUE_NETWORK_ACCESS:-on}"

say() { printf '[..] %s\n' "$*"; }
die() { printf '[ERROR] %s\n' "$*" >&2; exit 1; }

if [ ! -x "$root/music-server" ]; then
  cat >&2 <<EOF
[ERROR] $root/music-server 不存在 —— 服务还没构建。

这说明 setup 那一步没跑，或者跑到一半失败了。三种处理：

  1. 先跑安装（推荐）：
       bash scripts/setup-cloud-studio.sh

  2. 只差服务这一环（前端和引擎已经好了）：
       cargo build --release -p music-server
       cp target/release/music-server $root/music-server
       chmod +x $root/music-server

  3. 换个位置放的（构建产物在别处）：
       YUE2_ROOT=<那个目录> bash scripts/run-cloud-backend.sh

当前在找的是：$root/music-server
EOF
  exit 1
fi
[ -f "$YUE_FRONTEND_DIST/index.html" ] || die "$YUE_FRONTEND_DIST 里没有 index.html：先构建前端（npm --prefix app run build），或把 YUE_FRONTEND_DIST 指到一个构建好的目录"

# The engine: named, or found where the package put it.
if [ -z "${YUE_ENGINE_ROOT:-}" ]; then
  for guess in \
      "$root/engine" \
      "$root/usr/lib/YuE2 Studio/resources/yue2-cpp" \
      "$root/squashfs-root/usr/lib/YuE2 Studio/resources/yue2-cpp"; do
    if [ -x "$guess/yue-server" ]; then YUE_ENGINE_ROOT="$guess"; break; fi
  done
fi
if [ -n "${YUE_ENGINE_ROOT:-}" ] && [ -x "$YUE_ENGINE_ROOT/yue-server" ]; then
  export YUE_ENGINE_ROOT
  say "engine: $YUE_ENGINE_ROOT/yue-server"
  # The CUDA libraries the engine imports come from NVIDIA's wheels the studio
  # fetches on first start into <data>/engine-runtime/cuda, which the service
  # puts on LD_LIBRARY_PATH itself. Nothing to do here.
else
  say "no engine found under $root: the studio opens, and Settings - Models says what to install"
fi

mkdir -p "$YUE_STUDIO_DATA_ROOT"

# A key of the run's own, so the address is not open to whoever finds it. The
# service makes one when the file has none; naming it here also lets the
# container's operator print it once, without reading a settings file.
if [ -z "${ACCESS_KEY:-}" ] && [ ! -f "$YUE_STUDIO_DATA_ROOT/studio-settings.json" ]; then
  ACCESS_KEY="$(head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')"
fi
if [ -n "${ACCESS_KEY:-}" ]; then
  mkdir -p "$YUE_STUDIO_DATA_ROOT"
  # Written before the start, in the shape the service reads: `network` is the
  # one setting this needs. The rest keeps its defaults.
  python3 - "$YUE_STUDIO_DATA_ROOT/studio-settings.json" "$ACCESS_KEY" <<'PY'
import json, os, sys
path, key = sys.argv[1], sys.argv[2]
try:
    with open(path) as handle:
        settings = json.load(handle)
except (FileNotFoundError, ValueError):
    settings = {}
if not isinstance(settings, dict):
    settings = {}
settings["network"] = {"enabled": True, "key": key}
os.makedirs(os.path.dirname(path), exist_ok=True)
with open(path, "w") as handle:
    json.dump(settings, handle, indent=1)
PY
fi

address="${YUE_PUBLIC_URL:-}"
say "page: $YUE_FRONTEND_DIST"
say "data: $YUE_STUDIO_DATA_ROOT"
say "listening on 0.0.0.0:$port"
if [ -n "$address" ]; then
  say "open: ${address%/}/?key=<the key printed below>"
elif [ -n "${X_IDE_SPACE_KEY:-}" ] && [ -n "${X_IDE_SPACE_REGION:-}" ] && [ -n "${X_IDE_SPACE_HOST:-}" ]; then
  # Cloud Studio's preview address, as its documentation builds it
  say "open: https://${X_IDE_SPACE_KEY}--${port}.${X_IDE_SPACE_REGION}.${X_IDE_SPACE_HOST}/?key=<the key printed below>"
fi

exec "$root/music-server"
