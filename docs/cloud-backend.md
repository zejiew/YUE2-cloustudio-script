# 后端推理：把服务放到云端（Cloud Studio / 容器 / 服务器）

在没有高性能台式机时，让 YuE2 Studio 的服务跑在云端，浏览器打开就能用。
**不需要 nginx，不需要反向代理，不需要处理 CORS** —— 服务自己把前端页面发出去，
页面和 API 同源。

这一套做法参照了 VoiceStudio 的 remote backend：后端 serve 前端 + Bearer key 鉴权 +
容器绑 `0.0.0.0`。

---

## 改动清单

| 文件 | 改动 |
| --- | --- |
| `crates/music-server/src/remote.rs` | 新增磁盘 serve 前端（`start_ui` / `page_file`）、`YUE_NETWORK_ACCESS`、`YUE_ALLOWED_ORIGINS`；`status` 增加 `servesPage` / `pageSource` |
| `crates/music-server/src/lib.rs` | 启动时调用 `remote::start_ui()` |
| `scripts/setup-cloud-studio.sh` | 新增：装依赖、构建前端与服务、解包引擎、生成密钥 |
| `scripts/run-cloud-backend.sh` | 新增：一条命令启动云端后端 |

原有的 `remote.rs` 备份在 `remote.rs.bak-before-cloudserve`。

---

## 快速开始

### 1. 准备

```bash
# 在 Cloud Studio 的终端里，把仓库放到 /workspace/yue2-src
cd /workspace/yue2-src
bash scripts/setup-cloud-studio.sh
```

脚本做四件事：

1. 装 `cmake / ninja / gcc / libvulkan1` 等依赖，没有 Rust 和 Node 就装
2. `npm --prefix app ci && npm run build`，把 `app/dist` 拷到 `/workspace/yue2/web`
3. `cargo build --release -p music-server`，产物拷到 `/workspace/yue2/music-server`
4. 从 GitHub Releases 下 Linux `.deb`，解出引擎到 `/workspace/yue2/engine`
5. 生成随机访问密钥，写进 `/workspace/yue2/data/studio-settings.json`

> 想跳过下载 `.deb`，先自己下载再指定：
> `YUE2_DEB=/path/to/YuE2-Studio_4.0.0_amd64.deb bash scripts/setup-cloud-studio.sh`

### 2. 启动

```bash
bash scripts/run-cloud-backend.sh
```

输出会告诉你：

```
[..] engine: /workspace/yue2/engine/yue-server
[..] page: /workspace/yue2/web
[studio] access from the network is on; the key is 01a22e4a.... Open /?key=<key> once
music-server listening on http://0.0.0.0:8791
```

### 3. 打开

Cloud Studio 的预览地址规则（官方文档）：

```
https://${X_IDE_SPACE_KEY}--8791.${X_IDE_SPACE_REGION}.${X_IDE_SPACE_HOST}/?key=<上面打印的 key>
```

脚本已自动拼好并打印。**带 key 访问一次**，浏览器会把它存成 cookie，之后直接打开即可。

### 4. 下模型

打开页面后进 **Settings → Models** 下载一套（Q5 约 3.1 GB）。
或者在容器里直接调 API：

```bash
curl -X POST localhost:8791/setup/download \
  -H 'content-type: application/json' \
  -d '{"ids":["backbone-q5","vae-f32"]}'
```

---

## 环境变量

环境变量**优先于**设置面板里的值；面板会显示「来源是环境变量」并禁用它。

| 变量 | 作用 | 默认 |
| --- | --- | --- |
| `YUE_FRONTEND_DIST` | 前端构建目录（优先于设置里的「页面文件夹」） | 读设置 |
| `YUE_ALLOWED_ORIGINS` | 允许的页面 Origin（优先于设置里的同名项） | 读设置 |
| `YUE_NETWORK_ACCESS` | `on` = 绑 `0.0.0.0` 并打印 key | 读设置文件 |
| `YUE_STUDIO_PORT` | 监听端口 | `8791` |
| `YUE_STUDIO_DATA_ROOT` | 设置、模型、曲库 | 平台默认 |
| `YUE_ENGINE_ROOT` | 引擎目录 | 自动查找 |

### 设置面板（不用环境变量也能配）

```
设置 → 界面（外观） → 网络访问 → 页面 / 允许的地址
设置 → 本地引擎 → 在哪里做歌
```

| 项 | 存在哪 | 何时生效 |
| --- | --- | --- |
| 页面文件夹 | `network.page_dir` | **重新打开工作室** |
| 允许的页面地址 | `network.allowed_origins` | 立即 |
| 引擎地址 | `engine_address` | 立即 |

页面文件夹写入前会校验是否含 `index.html`，不合格直接 400，不会存进去。


---

## 为什么不需要 nginx

前端 `app/services/apiBase.ts` 的逻辑是：**页面不在 `tauri.localhost` 上就按同源请求**。
服务把页面和 API 发在同一个端口，浏览器看到的是同源，所以：

- 不发 CORS 预检
- 不需要 `X-Forwarded-Host`
- 不存在「三个 Header 缺一个就 403」的问题

对比：如果用 nginx 分两个端口（页面 8080、API 8791），就必须补全
`Host` / `X-Forwarded-For` / `X-Forwarded-Host` 三个头，还要开 network access。
现在这些全部不需要。

---

## 如果确实要挂反代

某些场景（自定义域名、TLS 终止）仍然会用到反代。这时反代会把 `Host` 改写成
`127.0.0.1:8791`，服务就分不清「自己的页面」和「别的网站」，会 403。解法：

```bash
export YUE_ALLOWED_ORIGINS=".your-domain.com"
```

支撑这条规则的测试：`remote::tests::a_listed_origin_is_this_services_own_page`。

---

## 行为细节

### SPA 回退

- `/` → `index.html`
- `/library`（无扩展名、文件不存在）→ `index.html`（前端路由）
- `/assets/main.js`（文件存在）→ 那个文件
- `/assets/gone.js`（有扩展名、文件不存在）→ **404**

最后一条是刻意的：把缺失的 JS 答成 HTML，浏览器会报一个位置完全错误的语法错误，
比 404 难查得多。

### 鉴权

- 本机（loopback）直连：免 key
- 网络访问：`?key=` / cookie / `Authorization: Bearer`
- 首次带 `?key=` 访问 → 303 跳转 + `Set-Cookie`（HttpOnly / SameSite=Strict / 一年）

---

## 已知限制

1. **模型要重新下载**。容器里没有你本地的权重，Q5 那套约 3.1 GB。
   国内访问 Hugging Face 可能慢，建议在 Settings → Network 配代理，或提前把 gguf 传进
   `/workspace/yue2/data/models/yue2-cpp/`。

2. **Cloud Studio 按「机时」计费**，关标签页后还要约 10 分钟才释放算力。
   T4（16G，¥1.32/h）够用；一次会话做 5 首约 ¥1.0。

3. **许可证**：YuE2-3B / VAE 权重是 CC BY-NC 4.0 + 个人创作者许可。
   自己用没问题；做成收费服务需要作者授权。

4. **没做**：远程引擎（本地 UI + 云 GPU 分离）、UI 里的切换面板。
   纯云部署不需要它们。如果以后要「轻薄本 + 家里台式机」，那是另一套改动。

---

## 让桌面版连到云端引擎（「在哪里做歌」）

云端后端跑起来之后，桌面版（或任何本机窗口）可以把它当成推理引擎用 ——
本机只出界面，显卡在云端。这一块做成了设置里的一个面板，不再依赖环境变量。

### 界面位置

```
设置 → 本地引擎 → 最上方「在哪里做歌」
```

- **当前**：显示正在用的地址，标记「这台电脑」或「另一台电脑」
- **引擎地址**：输入 `http://host:port`
- **测试**：只探测，不保存。会区分 `engine` / `other` / `unreachable` /
  `timeout` / `props` / `address` 六种结果
- **使用它**：保存并立即生效
- **用这台电脑**：清空地址，回到本机引擎

### 行为

| 情况 | 行为 |
| --- | --- |
| 填了远端地址 | 停掉本机引擎（避免两张卡同时被占），改向远端发请求 |
| 清空地址 | 恢复本机引擎，监督循环在下一轮把它拉起来 |
| 远端引擎未启动 | `/health` 显示 `reachable: false`，出歌会失败并报原因 |
| 地址不合法 | 400，不写入设置（避免「歌发到空处」） |
| 设置了 `YUE_ENGINE_BASE_URL` | 环境变量优先，面板会提示 |

地址保存在 `studio-settings.json` 的 `engine_address`，重启后仍然生效。

### API

```bash
# 读
curl localhost:8791/v1/engine/address

# 测试一个地址（不保存）
curl -X POST localhost:8791/v1/engine/address/test \
  -H 'content-type: application/json' \
  -d '{"address":"http://192.168.1.5:18087"}'

# 使用远端
curl -X PUT localhost:8791/v1/engine/address \
  -H 'content-type: application/json' \
  -d '{"address":"http://192.168.1.5:18087"}'

# 回到本机
curl -X PUT localhost:8791/v1/engine/address \
  -H 'content-type: application/json' -d '{"address":null}'
```

### MCP 工具

| 工具 | 作用 |
| --- | --- |
| `engine_address_get` | 读当前地址、是否远端、来源 |
| `engine_address_test` | 探测一个地址，不修改 |
| `engine_address_set` | 切换（写入 journal） |

### 尚未处理的一点

远端引擎的**硬件推断**已经不再用本机的数字（`tracks_for_card` 直接返回请求的
轨道数，`start_engine_again` 拒绝在远端模式下启动本机引擎，监督循环也不再拉起）。

仍然没有的是：远端引擎**自报能力**。现在服务不知道那台机器有多少显存、哪套
量化、能不能开 flash attention，所以：
- 轨道数按请求值走的，超出那台卡的能力时由**引擎自己报错**
- KV cache / keep-loaded 这些启动选项在远端模式下不参与决策

要彻底解决，需要让 `yue-server` 在 `/props` 里多返回显存与能力，服务据此调整。
这是下一步，不是当前缺陷。

---

## 验证记录

在本机做的实测（Windows，用 `app/dist` 作前端、`YUE_NETWORK_ACCESS=on`）：

| 检查 | 结果 |
| --- | --- |
| `cargo check -p music-server` | 通过，无警告 |
| `cargo test -p music-server --lib` | **525 passed, 0 failed** |
| `GET /` | 200，`text/html`，2199 字节 |
| `GET /assets/main-*.js` | 200，`text/javascript`，2.5 MB |
| `GET /library`（前端路由） | 200，回退到 `index.html` |
| `GET /assets/does-not-exist.js` | **404**（预期） |
| 局域网无 key | **401**，显示登录页 |
| 局域网带 key | **303** + `Set-Cookie` |
| 反代 Origin（未设白名单） | **403**（预期） |
| 反代 Origin（设了 `.cloudstudio.club`） | **200** |
| 恶意 Origin `evil.example` | **403** |
| `/v1/network` 返回 | `servesPage: true, pageSource: "disk"` |

### 「在哪里做歌」的实测

| 检查 | 结果 |
| --- | --- |
| `cargo test -p music-server --lib` | **528 passed, 0 failed** |
| `npm --prefix app test` | **215 passed, 0 failed**（63 个文件） |
| `tsc --noEmit` | 无错误 |
| `GET /v1/engine/address`（初始） | `url: 127.0.0.1:18087, remote: false, source: "default"` |
| `PUT` 非法地址 `192.168.1.5:18087` | **400**（不写入） |
| `POST /test` 到空端口 | `ok: false, kind: "unreachable"` |
| `PUT` 远端地址 | `remote: true, source: "settings"` |
| `studio-settings.json` | 写入 `engine_address` |
| `/health` 的 `music_engine.base_url` | 跟随变化，`reachable: false` |
| `PUT {address:null}` | 回到本机，字段从文件中移除 |
| 重启后 | 仍读到 `10.0.0.7:18087`，`source: "settings"` |
| MCP `tools/list` | `engine_address_get` / `_test` / `_set` 三个都在 |

### 设置项（不用环境变量）的实测

| 检查 | 结果 |
| --- | --- |
| 无任何环境变量启动 | `servesPage: false, pageSource: "none"` |
| `PUT page_dir` 指向 `app/dist` | 写入 `studio-settings.json` 的 `network.page_dir` |
| 重启（仍无环境变量） | `servesPage: true, pageSource: "disk"`，首页 200 |
| 取主 bundle | 200，2.43 MB |
| `PUT page_dir` 指向无 index.html 的目录 | **400**，不写入 |
| 反代 Origin（未设白名单） | **403** |
| `PUT allowed_origins=".cloudstudio.club"` | 立即生效，同一请求变 **200** |
| 恶意 Origin `evil.example` | 仍 **403** |

### 打包出的 exe

| 检查 | 结果 |
| --- | --- |
| `npx tauri build --no-bundle` | 成功，`YuE2-Studio.exe` 93.25 MB |
| 二进制内含 `YUE_FRONTEND_DIST` / `YUE_ALLOWED_ORIGINS` | 是 |
| 资源清单引用新 bundle `main-_oq1i2mB.js` | 是（旧 bundle 已不在） |
| 实机启动，`/v1/network` | 返回 `servesPage` / `pageDir` / `allowedOrigins` |
| 实机启动，`/v1/engine/address` | 返回 `url` / `saved` / `remote` / `source` |
| 从 exe 取主 bundle | 200，含 `networkPageTitle` / `engineAddressRemote` / `networkOriginsTitle` |

便携版目录里的旧 exe 备份为 `YuE2-Studio.exe.bak-4.0.0-hanhua`。
