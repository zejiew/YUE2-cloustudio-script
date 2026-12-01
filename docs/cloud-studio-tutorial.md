# 在 Cloud Studio 上部署 YuE2 Studio（无显卡也能做歌）

这份教程带你在一台**没有独立显卡**的电脑上，用腾讯云 Cloud Studio 的 GPU 环境
把 YuE2 Studio 跑起来，浏览器打开就能做歌。

**总耗时**：首次约 40–70 分钟（大部分是下载和编译），之后每次开机 2–3 分钟。
**费用**：T4 档约 ¥1.32/小时，一次会话做 5 首约 ¥1 出头。

---

## 目录

- [0. 先搞清楚这套东西怎么分工](#0-先搞清楚这套东西怎么分工)
- [1. 准备工作](#1-准备工作)
- [2. 开一台 Cloud Studio 环境](#2-开一台-cloud-studio-环境)
- [3. 把源码放进去](#3-把源码放进去)
- [4. 一条命令装好](#4-一条命令装好)
- [5. 启动](#5-启动)
- [6. 打开界面](#6-打开界面)
- [7. 下载模型](#7-下载模型)
- [8. 做第一首歌](#8-做第一首歌)
- [9. 再次使用](#9-再次使用)
- [10. 省钱：什么时候关](#10-省钱什么时候关)
- [11. 故障排查](#11-故障排查)
- [附录 A：账单与规格速查](#附录-a账单与规格速查)
- [附录 B：手动命令（脚本失败时）](#附录-b手动命令脚本失败时)
- [附录 C：常用环境变量](#附录-c常用环境变量)
- [附录 D：许可证](#附录-d许可证)

---

## 0. 先搞清楚这套东西怎么分工

YuE2 Studio 本来是 Windows 桌面程序。在云端部署时，它被拆成两部分：

```
你的浏览器  ──HTTPS──▶  Cloud Studio 容器
                        ├─ music-server   提供界面 + 接口（8791）
                        └─ yue-server     真正的推理引擎（18087，只听本机）
                             └─ T4 显卡
```

关键点：

- **界面由 music-server 自己发出来**，不需要 nginx，不需要反向代理，也不会有跨域问题
- **引擎只听 127.0.0.1**，外部访问不到它，安全
- **你只需要记住一个网址 + 一个访问密钥**

> ⚠️ 云端部署和「本机 UI + 云端引擎」是两回事。这份教程做的是前者：
> 整个后端都在云上，你本地什么都不用装。

---

## 1. 准备工作

### 1.1 你需要

| 项目 | 要求 |
| --- | --- |
| 腾讯云账号 | 需绑定，用于计费（Cloud Studio 要绑腾讯云账号才能用机时） |
| 浏览器 | Chrome / Edge 新版 |
| 本地磁盘 | 不需要放模型，都在云上 |

### 1.2 不需要

- ❌ 不需要独显
- ❌ 不需要 Docker
- ❌ 不需要在本地装 Rust / Node / CUDA
- ❌ 不需要 nginx

---

## 2. 开一台 Cloud Studio 环境

### 2.1 进入 Cloud Studio

打开 <https://cloudstudio.net>，用微信或腾讯云账号登录。

### 2.2 新建工作空间

1. 点 **新建工作空间**
2. 模板选 **空模板 / 空白项目**（不要选 Python、Node 之类的预置模板，它们会带一堆用不到的东西）
3. **规格选 GPU：T4（8 核 32G，16G 显存）**

> **为什么选 T4？**
> YuE2 的引擎最低要求 6 GB 显存，T4 的 16 GB 够用。
> 参考速度（官方实测，3 分钟的歌）：
>
> | 卡 | 耗时 |
> | --- | --- |
> | RTX 4090 / 24G+ | 约 1 分钟 |
> | T4（本教程） | 约 5–8 分钟 |
> | 纯 CPU | 约 2.5 小时 |
>
> 想快就用 A10（24G，¥3.63/h），速度约翻倍。**先用 T4 验证流程能跑通，再考虑升级。**

4. 点 **创建**

环境起来后会进入一个 VS Code 风格的界面，底部有终端。

### 2.3 确认 GPU 可用

在底部终端里执行：

```bash
nvidia-smi
```

**必须看到一张卡**（名字里带 Tesla T4 或类似字样）。

如果报 `command not found` 或看不到卡，说明规格选错了 —— 回到工作空间设置里改成 GPU 规格，删掉重建。

> 💡 这一步千万别跳过。没有 GPU 的话后面能装上但出歌要 2 个多小时。

---

## 3. 把源码放进去

云端需要的是**改造过的源码**（带「自己发页面」的能力），不是官方发布的 Windows 安装包。

### 3.1 方式一：从你的电脑上传（推荐，最稳）

在你的 Windows 电脑上，把 `E:\yue2-400\YuE2-Studio-4.0.0` 打包：

```powershell
# 在 Windows PowerShell 里执行
cd E:\yue2-400
# 排除不需要的大目录，压缩包会小很多
tar -czf yue2-src.tar.gz `
  --exclude='YuE2-Studio-4.0.0/target' `
  --exclude='YuE2-Studio-4.0.0/app/node_modules' `
  --exclude='YuE2-Studio-4.0.0/desktop/node_modules' `
  --exclude='YuE2-Studio-4.0.0/desktop/src-tauri/target' `
  --exclude='YuE2-Studio-4.0.0/app/dist' `
  YuE2-Studio-4.0.0
```

然后在 Cloud Studio 的左侧资源管理器里，**右键 → 上传文件**，把 `yue2-src.tar.gz` 传到 `/workspace/`。

在终端里解开：

```bash
cd /workspace
mkdir -p yue2-src
tar -xzf yue2-src.tar.gz -C yue2-src --strip-components=1
ls yue2-src
```

应该看到 `app`、`crates`、`desktop`、`scripts` 这些目录。

### 3.2 方式二：从 Git 拉（只有改造已推送时才行）

```bash
cd /workspace
git clone <你的仓库地址> yue2-src
```

> ⚠️ 官方仓库 `timoncool/YuE2-Studio` **没有**这些改造，直接 clone 官方仓库会
> 得到「能跑但没有界面」的版本 —— 浏览器打开是 404。必须用改造过的源码。

### 3.3 确认源码对不对

```bash
grep -c "YUE_FRONTEND_DIST" /workspace/yue2-src/crates/music-server/src/remote.rs
```

**必须输出大于 0 的数字**。输出 0 或文件不存在，说明源码不对，别往下走了。

---

## 4. 一条命令装好

```bash
cd /workspace/yue2-src
bash scripts/setup-cloud-studio.sh
```

### 4.1 它会做什么

| 步骤 | 内容 | 耗时 |
| --- | --- | --- |
| 1 | 装 `cmake / ninja / gcc / libvulkan1` 等系统依赖 | 3–5 分钟 |
| 2 | 装 Rust（如果没有） | 2–3 分钟 |
| 3 | 装 Node 22（如果没有） | 1–2 分钟 |
| 4 | `npm ci` + 构建前端，产物拷到 `/workspace/yue2/web` | 3–5 分钟 |
| 5 | `cargo build --release` 编译服务，拷到 `/workspace/yue2/music-server` | **8–15 分钟** |
| 6 | 下载 Linux 安装包并解出引擎到 `/workspace/yue2/engine` | 5–10 分钟（看网速） |
| 7 | 生成随机访问密钥，写入 `/workspace/yue2/data/studio-settings.json` | 秒 |

**总耗时约 25–40 分钟**，其中第 5 步最慢，是正常的。

### 4.2 你该看到什么

成功的话，最后会打印类似：

```
[..] engine: /workspace/yue2/engine/yue-server
[..] access key: 3f9a2c7e1b8d4a6f0e5c9b2d7a1f8e3c

Done. Start it with:

  YUE2_ROOT=/workspace/yue2 YUE_STUDIO_PORT=8791 scripts/run-cloud-backend.sh
```

**把那个 access key 记下来**，后面要用。

### 4.3 如果卡在某一步

脚本用了 `set -euo pipefail`，出错会直接停。看最后一行报错：

| 报错 | 原因 | 处理 |
| --- | --- | --- |
| `Permission denied` | 没用 sudo 权限 | 去掉 `apt-get` 那步重跑，或手工装依赖（见附录 B） |
| `no .deb in the latest release` | GitHub API 被限流或没发 Linux 包 | 手动下载 `.deb` 后用 `YUE2_DEB=` 指定（见 4.4） |
| `cargo: command not found` | Rust 装完没进 PATH | `source ~/.cargo/env` 后重跑 |
| 编译 OOM / 卡死 | 内存不够 | 换 16 核 32G 的 CPU 规格先编译，再切 GPU |

### 4.4 手动指定安装包（网络不通时）

先在自己的电脑上下载 Linux 的 `.deb`：

- 打开 <https://github.com/timoncool/YuE2-Studio/releases/latest>
- 找 `YuE2-Studio_4.0.0_amd64.deb`
- 上传到 Cloud Studio 的 `/workspace/`

然后：

```bash
cd /workspace/yue2-src
YUE2_DEB=/workspace/YuE2-Studio_4.0.0_amd64.deb bash scripts/setup-cloud-studio.sh
```

---

## 5. 启动

```bash
cd /workspace/yue2-src
bash scripts/run-cloud-backend.sh
```

### 5.1 正常输出

```
[..] engine: /workspace/yue2/engine/yue-server
[..] page: /workspace/yue2/web
[..] data: /workspace/yue2/data
[..] listening on 0.0.0.0:8791
[studio] access from the network is on; the key is 3f9a2c7e... Open /?key=<key> once
music-server listening on http://0.0.0.0:8791
```

**最后一行出现后，服务就在跑了。** 这个终端不要关。

### 5.2 让它后台跑（推荐）

前台跑的话终端一断服务就没了。改成后台：

```bash
cd /workspace/yue2-src
nohup bash scripts/run-cloud-backend.sh > /workspace/yue2/server.log 2>&1 &
sleep 5
tail -20 /workspace/yue2/server.log
```

在日志末尾找到 key。

---

## 6. 打开界面

### 6.1 拼出访问地址

Cloud Studio 的预览地址格式是固定的：

```
https://${X_IDE_SPACE_KEY}--${PORT}.${X_IDE_SPACE_REGION}.${X_IDE_SPACE_HOST}
```

**不用自己拼**，在终端里直接打印出来：

```bash
echo "https://${X_IDE_SPACE_KEY}--8791.${X_IDE_SPACE_REGION}.${X_IDE_SPACE_HOST}/?key=<你的key>"
```

> 如果这三个变量是空的，说明你所在的 Cloud Studio 版本没注入它们。
> 那就去工作空间的**端口/预览**面板，找到 8791 端口对应的「访问地址」，手工拼上
> `/?key=<你的key>`。

### 6.2 第一次访问

浏览器打开：

```
https://xxxx--8791.ap-shanghai2.cloudstudio.club/?key=3f9a2c7e1b8d4a6f0e5c9b2d7a1f8e3c
```

**带上 `?key=` 访问一次**，服务会把它转成 cookie，之后直接打开根地址就行。

看到工作室界面 = 成功。

### 6.3 如果打不开

| 现象 | 原因 | 处理 |
| --- | --- | --- |
| 401 + 登录页 | key 错了或没带 | 从日志里重新复制 key |
| 403 `Access from the network is off` | 没开网络访问 | 检查启动命令是否设置了 `YUE_NETWORK_ACCESS=on` |
| 404 空白 | 前端没发出来 | 检查 `/workspace/yue2/web/index.html` 是否存在 |
| 一直转圈 | 服务没起来 | `tail -50 /workspace/yue2/server.log` 看报错 |
| 页面能开但功能全报错 | Origin 被拒 | 见 11.4 |

---

## 7. 下载模型

界面能开了，但还不能做歌 —— 需要先下模型。

### 7.1 在界面里下（推荐）

1. 界面会提示首次设置，进 **设置 → 模型**
2. 选一套：
   - **Light (Q5_K_M)** —— 约 4.0 GB，6 GB 显存起，**T4 用这个**
   - Balanced (Q6_K) —— 约 4.3 GB，7 GB 显存起
   - Quality (Q8_0) —— 约 5.1 GB，8 GB 显存起，近无损
3. 点下载，等进度条走完

### 7.2 用命令行下（界面卡住时）

```bash
curl -X POST http://127.0.0.1:8791/setup/download \
  -H 'content-type: application/json' \
  -d '{"profile_id":"light"}'
```

查进度：

```bash
curl -s http://127.0.0.1:8791/setup/status | head -c 800
```

> ⚠️ 下载进行中时 `/setup/status` 可能几十秒不返回（它在读磁盘上的进度），
> 属正常。加 `--max-time 30` 或直接看界面的进度条更省事。

### 7.3 国内网络慢怎么办

Hugging Face 在国内可能很慢。三种办法：

**办法一：开 HF 镜像**（最简单）

```bash
curl -X PUT http://127.0.0.1:8791/v1/network/proxy \
  -H 'content-type: application/json' \
  -d '{"mode":"system","huggingface_mirror":true}'
```

**办法二：配你自己的代理**

```bash
curl -X PUT http://127.0.0.1:8791/v1/network/proxy \
  -H 'content-type: application/json' \
  -d '{"mode":"custom","address":"http://你的代理:端口","kind":"http"}'
```

**办法三：本地下好再传**

在本地用浏览器/迅雷下 `.gguf`，上传到：

```
/workspace/yue2/data/models/yue2-cpp/
```

然后在界面 **设置 → 模型** 里选「使用我已有的模型」指向该目录。

> 💡 每个文件的直链可以在 `/setup/catalog` 里查到（含官方地址和镜像地址）。

---

## 8. 做第一首歌

1. 左侧 **创作**
2. 填 **风格**：`synthwave pop, analog synths, 112 BPM`
3. 填 **歌词**（或留空做纯音乐）
4. **时长**先设 **60 秒**（第一次别贪长，先验证）
5. 点 **生成**

**T4 上 60 秒的歌大约 2–3 分钟。** 进度在界面上能看到：写乐谱 → 音频码 → 声学渲染 → 解码。

出来后可以：
- 播放 / 下载
- 编辑乐谱（MIDI）
- 分轨（HT-Demucs）
- 生成封面

---

## 9. 再次使用

Cloud Studio 的工作空间 `/workspace` 是**持久化**的，重开环境后：

```bash
cd /workspace/yue2-src
nohup bash scripts/run-cloud-backend.sh > /workspace/yue2/server.log 2>&1 &
tail -20 /workspace/yue2/server.log
```

**模型、曲库、设置都还在**，不用重新下。

> 如果 `music-server` 或 `engine` 不见了，重跑一次 `setup-cloud-studio.sh` 即可
> （它会跳过已完成的步骤）。

---

## 10. 省钱：什么时候关

### 10.1 计费规则（重要）

Cloud Studio 按「**机时**」计费，规则是：

- ✅ **只要 IDE 页面开着就扣费**，即使你没在跑任何东西
- ✅ 关掉所有 IDE 标签页后，约 **10 分钟**才释放算力 —— 这 10 分钟**照扣**
- ✅ 多个标签页同时开同一个应用，只算 1 份

### 10.2 实操建议

| 场景 | 做法 |
| --- | --- |
| 做完歌了 | **立刻关掉所有 Cloud Studio 标签页**，别让它挂着 |
| 只是去吃饭 | 关标签页，回来重开（重开比挂 10 分钟便宜） |
| 想让它后台一直跑 | **不划算** —— 睡一晚 8 小时 = ¥10+，够开 10 次 |

### 10.3 一次会话的成本（T4 档 ¥1.32/h）

| 环节 | 耗时 | 费用 |
| --- | --- | --- |
| 环境启动 + 引擎加载 | 3–5 分钟 | ¥0.07–0.11 |
| 做 5 首（每首 3 分钟） | 约 45 分钟 | ¥1.0 |
| 关标签后的释放窗口 | 10 分钟 | ¥0.22 |
| **合计** | 约 1 小时 | **约 ¥1.3** |

> 天天做 20 首的话，一个月约 ¥80–120 —— 这个量级其实不如攒钱买张二手 4090。
> **云端划算的是「一周做一两次」这种低频用法。**

---

## 11. 故障排查

### 11.1 服务起不来

```bash
# 前台跑，直接看报错
cd /workspace/yue2-src
bash scripts/run-cloud-backend.sh
```

常见错误：

| 报错 | 原因 | 处理 |
| --- | --- | --- |
| `music-server is not there` | 没跑 setup | 先跑 `setup-cloud-studio.sh` |
| `has no index.html` | 前端没构建 | 重跑 setup，或手工 `npm --prefix app run build` |
| `Address already in use` | 端口被占 | `pkill music-server` 后重来 |

### 11.2 引擎起不来

```bash
# 直接测引擎，绕过服务
/workspace/yue2/engine/yue-server --help
```

能打印 usage = 二进制没问题。然后看服务日志里引擎那几行：

```bash
grep -i "engine\|cuda\|error" /workspace/yue2/server.log | tail -30
```

| 现象 | 原因 |
| --- | --- |
| `cublas64_13.dll` 类缺失 | Linux 上不会出现，若出现说明拿到了 Windows 包 |
| `CUDA was chosen, but this card...` | 驱动太旧或选了 CUDA 但环境没 GPU |
| `no graphics card` | 规格不是 GPU 档 |
| 引擎反复重启 | 显存不够，换更小的模型集（Q5） |

### 11.3 出歌报错

| 错误 | 处理 |
| --- | --- |
| `out of memory` | 换 Light (Q5) 模型集；或把「每请求曲目数」调成 1 |
| `the engine could not write this score` | 歌词太长，缩短或分段 |
| `CUDA unavailable -> Vulkan` | 正常降级，会慢一些 |

### 11.4 页面能开但操作全 403

这是**反代改写 Host 导致的**（如果你的 Cloud Studio 前面有反代）。

把页面的真实地址加到允许列表：

```bash
curl -X PUT http://127.0.0.1:8791/v1/network \
  -H 'content-type: application/json' \
  -d '{"allowed_origins":".cloudstudio.club"}'
```

或者直接在界面里配：**设置 → 外观 → 网络访问 → 允许驱动它的页面地址**。

设成 `.cloudstudio.club` 表示允许该域名及其所有子域名。

### 11.5 想看实时日志

```bash
tail -f /workspace/yue2/server.log
```

引擎自己的日志：

```bash
# 服务会转发引擎日志（SSE 流）
curl -N http://127.0.0.1:8791/v1/engine/logs
```

---

## 附录 A：账单与规格速查

| 规格 | 显存 | 价格 | 一首 3 分钟歌 | 建议 |
| --- | --- | --- | --- | --- |
| T4 | 16 GB | ¥1.32/h | 5–8 分钟 | ✅ 入门首选 |
| A10 | 24 GB | ¥3.63/h | 2–4 分钟 | 想快一倍 |
| V100 | 32 GB | ¥3.96/h | 2–3 分钟 | 性价比较好 |
| L40 | 48 GB | ¥8.80/h | 约 1.5 分钟 | 批量出歌 |
| A800 | 80 GB | ¥15.40/h | 约 1 分钟 | 没必要 |

**模型集大小**（实测字节数）：

| 部件 | Light (Q5) | Balanced (Q6) | Quality (Q8) |
| --- | --- | --- | --- |
| backbone | 2.44 GB | 2.74 GB | 3.55 GB |
| VAE F32 | 0.49 GB | 0.49 GB | 0.49 GB |
| transcriber Q8 | 0.10 GB | 0.10 GB | 0.10 GB |
| MERT Q8 | 0.84 GB | 0.84 GB | 0.84 GB |
| companion | 0.13 GB | 0.13 GB | 0.13 GB |
| **合计** | **4.01 GB** | **4.30 GB** | **5.11 GB** |

（`/setup/download` 返回的 `total_bytes` 就是这个数，可直接核对。）

---

## 附录 B：手动命令（脚本失败时）

按顺序执行，每步都能单独排查。

### B.1 系统依赖

```bash
export DEBIAN_FRONTEND=noninteractive
apt-get update -q
apt-get install -y --no-install-recommends \
  build-essential pkg-config cmake ninja-build nasm autoconf automake libtool \
  curl ca-certificates git unzip xz-utils libssl-dev libasound2-dev \
  libvulkan1 libgomp1 patchelf file
```

### B.2 Rust 和 Node

```bash
# Rust
curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
source ~/.cargo/env

# Node 22
v=$(curl -s https://nodejs.org/dist/latest-v22.x/ | grep -o 'node-v22[0-9.]*-linux-x64.tar.xz' | head -1)
mkdir -p /usr/local/lib/node
curl -sL "https://nodejs.org/dist/latest-v22.x/$v" | tar -xJ -C /usr/local/lib/node --strip-components=1
ln -sf /usr/local/lib/node/bin/{node,npm,npx} /usr/local/bin/
```

### B.3 构建前端

```bash
cd /workspace/yue2-src
npm --prefix app ci --no-audit --no-fund
npm --prefix app run build
mkdir -p /workspace/yue2
rm -rf /workspace/yue2/web
cp -a app/dist /workspace/yue2/web
```

### B.4 编译服务

```bash
cd /workspace/yue2-src
cargo build --release -p music-server
cp target/release/music-server /workspace/yue2/music-server
chmod +x /workspace/yue2/music-server
```

### B.5 解出引擎

```bash
cd /workspace
# 已有 deb 的话跳过下载
dpkg-deb -x YuE2-Studio_4.0.0_amd64.deb /workspace/unpacked
find /workspace/unpacked -name yue-server -type f
# 假设找到的是 /workspace/unpacked/usr/lib/YuE2 Studio/resources/yue2-cpp
cp -a "/workspace/unpacked/usr/lib/YuE2 Studio/resources/yue2-cpp" /workspace/yue2/engine
```

### B.6 生成密钥

```bash
mkdir -p /workspace/yue2/data
KEY=$(head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')
echo "key: $KEY"
python3 - <<PY
import json
with open("/workspace/yue2/data/studio-settings.json","w") as f:
    json.dump({"network":{"enabled":True,"key":"$KEY"}}, f, indent=1)
PY
```

### B.7 启动

```bash
cd /workspace/yue2-src
bash scripts/run-cloud-backend.sh
```

---

## 附录 C：常用环境变量

| 变量 | 作用 | 默认 |
| --- | --- | --- |
| `YUE2_ROOT` | 所有东西放哪 | `/workspace/yue2` |
| `YUE_STUDIO_PORT` | 监听端口 | `8791` |
| `YUE_FRONTEND_DIST` | 前端构建目录 | `$YUE2_ROOT/web` |
| `YUE_ENGINE_ROOT` | 引擎目录 | 自动查找 |
| `YUE_STUDIO_DATA_ROOT` | 设置/模型/曲库 | `$YUE2_ROOT/data` |
| `YUE_NETWORK_ACCESS` | `on`=绑 0.0.0.0 并打印 key | 云端脚本设为 `on` |
| `YUE_ALLOWED_ORIGINS` | 允许的页面地址 | 无（走设置） |
| `ACCESS_KEY` | 自定密钥 | 随机生成 |

> **优先级**：环境变量 > 界面里的设置。设了环境变量，界面对应项会置灰。

### 界面对应位置

```
设置 → 外观 → 网络访问        ← 页面文件夹、允许的地址
设置 → 本地引擎 → 在哪里做歌   ← 引擎地址（本地/远程）
```

---

## 附录 D：许可证

**这一点请务必看清，它决定了你能不能用这套东西赚钱。**

| 部件 | 许可 | 你能做什么 |
| --- | --- | --- |
| YuE2 Studio 本体 | MIT | 随便改、随便发 |
| yue2.cpp 引擎 | MIT | 同上 |
| **YuE2-3B 权重** | **CC BY-NC 4.0 + 个人创作者许可** | 个人做歌、发布、卖歌 **可以** |
| **YuE2 VAE 权重** | 同上 | 同上 |
| SheetSage2（读谱） | CC BY-NC 4.0 | **仅限非商业** |
| Mothersuperior（解码伴侣） | CC BY-NC 4.0 | **仅限非商业** |
| MuScriptor（MIDI） | CC BY-NC 4.0 | **仅限非商业** |

具体说：

- ✅ **你自己**租 GPU、跑自己的实例、做自己的歌、把歌卖掉 —— 没问题，属于
  「个人创作者」
- ⚠️ **公司**用这些权重做商业用途 —— 需要向权重作者单独取得授权
- ❌ **你搭个网站让别人用、或者收费** —— 这是拿 NC 权重做商业服务，需要授权
- ❌ **把 SheetSage2 / MuScriptor 做成收费功能** —— 没有任何豁免

> 换句话说：**自己用随便用，拿它当生意要先谈授权。**

---

## 一页速查

```bash
# ── 首次 ──────────────────────────────
nvidia-smi                              # 必须有卡
cd /workspace/yue2-src
bash scripts/setup-cloud-studio.sh      # 25–40 分钟，记下 key

# ── 每次 ──────────────────────────────
cd /workspace/yue2-src
nohup bash scripts/run-cloud-backend.sh > /workspace/yue2/server.log 2>&1 &
tail -20 /workspace/yue2/server.log     # 找 key

# ── 打开 ──────────────────────────────
echo "https://${X_IDE_SPACE_KEY}--8791.${X_IDE_SPACE_REGION}.${X_IDE_SPACE_HOST}/?key=<key>"

# ── 下模型 ────────────────────────────
curl -X POST http://127.0.0.1:8791/setup/download \
  -H 'content-type: application/json' -d '{"profile_id":"light"}'

# ── 国内加速 ──────────────────────────
curl -X PUT http://127.0.0.1:8791/v1/network/proxy \
  -H 'content-type: application/json' -d '{"mode":"system","huggingface_mirror":true}'

# ── 用完 ──────────────────────────────
# 关掉所有 Cloud Studio 标签页（10 分钟后才停止计费）
```
