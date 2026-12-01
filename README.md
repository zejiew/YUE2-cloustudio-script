# YuE2 Studio — Cloud Studio 部署包

在**没有高性能显卡**的电脑上，用腾讯云 Cloud Studio 的 GPU 环境跑 YuE2 Studio：
浏览器打开就能做歌，本地不需要装任何东西。

这个仓库不是 YuE2 Studio 的分支发行版，而是**一份可直接部署的源码树 + 部署脚本 + 中文教程**。

---

## 这是什么

上游项目：[timoncool/YuE2-Studio](https://github.com/timoncool/YuE2-Studio)（MIT）

这个仓库在它的基础上加了**一层能力**，让服务能在没有桌面窗口的情况下自己把界面发出去：

| 能力 | 上游 | 本仓库 |
| --- | --- | --- |
| 服务自己 serve 前端页面 | ❌ 只由 Tauri 壳注入 | ✅ `YUE_FRONTEND_DIST` / 设置项 |
| 无窗口环境绑 `0.0.0.0` | ❌ 只能 UI 里点，且要求本机 | ✅ `YUE_NETWORK_ACCESS=on` |
| 反代场景放行自己的页面 | ❌ Host 被改写后 403 | ✅ `YUE_ALLOWED_ORIGINS` / 设置项 |
| 引擎指向另一台电脑 | ❌ 只有环境变量 | ✅ 设置面板 + API + MCP 工具 |
| 远端引擎不用本机显卡推断 | — | ✅ 跳过本机 `nvidia-smi` |

一句话：**上游只能跑在 Windows 桌面上，这个仓库可以跑在 Linux 容器里。**

---

## 快速开始

```bash
# 在 Cloud Studio 的 Linux 环境里
cd /workspace/yue2-src
bash scripts/setup-cloud-studio.sh     # 约 25–40 分钟
bash scripts/run-cloud-backend.sh      # 记下打印出来的 key
```

然后浏览器打开：

```
https://${X_IDE_SPACE_KEY}--8791.${X_IDE_SPACE_REGION}.${X_IDE_SPACE_HOST}/?key=<key>
```

**完整教程见 [docs/cloud-studio-tutorial.md](docs/cloud-studio-tutorial.md)** —— 含规格选择、
成本核算、故障排查、许可证说明。

---

## 目录

```
├─ crates/               Rust 工作区
│  ├─ music-core/         共享类型
│  ├─ music-server/       服务（Axum，界面 + 接口 + MCP）
│  ├─ music-engine/       yue-server 进程监管
│  └─ audio-post/         音频后处理
├─ app/                  前端（React + Vite）
├─ desktop/              Tauri 桌面壳（云端部署不需要）
├─ scripts/
│  ├─ setup-cloud-studio.sh    装依赖、构建、解出引擎
│  ├─ run-cloud-backend.sh     启动
│  └─ ...                      上游其余脚本
├─ docs/
│  ├─ cloud-studio-tutorial.md Cloud Studio 部署教程  ← 先看这个
│  ├─ cloud-backend.md         改动说明与验证记录
│  └─ mcp-skill.md             MCP 工具清单（构建期引用）
├─ config/               模型与适配器目录（构建期引用）
├─ engines/              引擎源码钉版本（构建期引用）
└─ licenses/             第三方许可
```

---

## 环境要求

| 项目 | 要求 |
| --- | --- |
| 系统 | Linux x86-64（Cloud Studio / 容器 / 服务器） |
| 显卡 | **NVIDIA 6 GB 显存起**（T4 够用） |
| 磁盘 | 约 15 GB（源码 + 依赖 + 模型） |
| 内存 | 8 GB 起，建议 16 GB |

没有显卡也能装，但出歌要 2 个多小时 —— 不实用。

---

## 关键环境变量

| 变量 | 作用 | 默认 |
| --- | --- | --- |
| `YUE2_ROOT` | 产物放哪 | `/workspace/yue2` |
| `YUE_STUDIO_PORT` | 监听端口 | `8791` |
| `YUE_FRONTEND_DIST` | 前端构建目录 | `$YUE2_ROOT/web` |
| `YUE_ENGINE_ROOT` | 引擎目录 | 自动查找 |
| `YUE_STUDIO_DATA_ROOT` | 设置/模型/曲库 | `$YUE2_ROOT/data` |
| `YUE_NETWORK_ACCESS` | `on`=绑 0.0.0.0 并打印 key | 脚本设为 `on` |
| `YUE_ALLOWED_ORIGINS` | 允许的页面地址 | 走设置项 |

环境变量**优先于**界面里的设置；设了变量，界面对应项会置灰。

---

## 注意

### 模型不在仓库里

权重是运行时下载的用户数据，不随源码分发。首次运行后进
**设置 → 模型** 下载（Light 档约 4.0 GB）。

国内网络慢可以开 HF 镜像：

```bash
curl -X PUT http://127.0.0.1:8791/v1/network/proxy \
  -H 'content-type: application/json' \
  -d '{"mode":"system","huggingface_mirror":true}'
```

### 许可证

| 部件 | 许可 |
| --- | --- |
| YuE2 Studio / yue2.cpp | MIT |
| **YuE2-3B / VAE 权重** | **CC BY-NC 4.0 + 个人创作者许可** |
| SheetSage2 / Mothersuperior / MuScriptor | CC BY-NC 4.0（无豁免） |
| audioMotion-analyzer | AGPL-3.0 |
| A320U SoundFont | GPL-2.0 |

**自己用、卖自己做的歌：可以。**
**做成收费服务、或公司商业使用：需要向权重作者取得授权。**

详见 [LICENSE](LICENSE) 与上游 MODEL_LICENSE。

---

## 上游同步

这个仓库基于上游某一时刻的源码。合并上游更新时注意：
你在 `crates/music-server/src/remote.rs`、`lib.rs`、`mcp.rs` 和
`app/components/SettingsModal.tsx` 有本地改动，冲突多半在这四处。

改动说明见 [docs/cloud-backend.md](docs/cloud-backend.md)。
