# 码表 (Mabiao)

[English](README.en.md) · [官网](https://mabiao.dev)

本机桌面应用：扫描各 AI 编程 CLI / IDE 留在本地的会话数据，归一成「消耗记录」，展示 token 用量、费用估算、工作时间线、完整事件流、官方额度、周期报告与工作纪要。**默认只读扫描、不上传本机数据**；如需团队复盘，可选显式推送至同仓自建的远程服务。

[![CI](https://github.com/qqzhangyanhua/mabiao/actions/workflows/ci.yml/badge.svg)](https://github.com/qqzhangyanhua/mabiao/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/qqzhangyanhua/mabiao)](https://github.com/qqzhangyanhua/mabiao/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

<p align="center">
  <img src="docs/screenshots/app-preview.png" alt="码表总览：本机 Token、会话数与官方额度" width="920" />
</p>

| 工作时间线 | 对话记录 | 菜单栏额度 |
|:---:|:---:|:---:|
| <img src="docs/screenshots/timeline-preview.png" alt="按日铺开的工作时间线" /> | <img src="docs/screenshots/events-preview.png" alt="对话记录完整事件流" /> | <img src="docs/screenshots/tray-preview.png" alt="菜单栏官方额度" /> |

## 支持的来源

码表扫的是本机目录，不代替各家官方仪表盘。**完整 39 个 Usage Source 名单、默认路径与口径见 [`CONTEXT.md`](CONTEXT.md)**。路径可在设置页填写绝对路径，也可用环境变量覆盖（设置页优先），详见 [`docs/adr/0005-configurable-source-paths.md`](docs/adr/0005-configurable-source-paths.md)。下表是摘要，不是完备清单。

| 来源 | 本机 Token | 本机费用 | 说明 |
|------|:---:|:---:|------|
| Claude Code | ✅ | ✅ | 自带 `costUSD` |
| Codex | ✅ | ❌ | |
| pi | ✅ | ✅ | |
| OMP | ✅ | ✅ | 自带 `cost.total`；子代理计入父会话 |
| opencode | ✅ | ✅ | |
| grok | ✅ | ✅ | |
| Hermes | ✅ | ✅ | 自带 `actual_cost_usd` |
| Antigravity (`agy`) | ✅ | ❌ | 每会话 SQLite + protobuf；轮级六元组（CLI + IDE） |
| Crush | ✅ | ✅ | 自带 `cost`；只计根会话 |
| Aider | ✅ | ✅ | 只读用户 `--analytics-log` 的 JSONL |
| kimi / gemini / dsh / copilot | ✅ | ❌ | dsh 需解压；copilot 仅会话结束时累计 |
| Zed | ✅ | ❌ | `threads.db` 的 zstd/json 线程；累计大于 per-request map 时补 remainder |
| Cherry Studio | ✅ | ✅ | sqlite `ai_usage_record`；仅 USD 费用 |
| OpenClaw | ✅ | ✅ | jsonl `agents/*/sessions`；自带 `usage.cost.total` |
| CodeBuddy IDE | ✅ | ❌ | `CodeBuddyExtension/Data` 会话累计 `statsSnapshot`；积分不当美元 |
| Factory / droid | ✅ | ❌ | 会话累计（jsonl 有 usage 则轮级）；模型名来自 settings，子代理并入父会话 |
| Cursor | ⚠️ | ❌ | 代码量 + 账号级用量（读本机客户端登录态） |
| cursor-agent | ⚠️ | ❌ | Token 仅在包装落盘后可读 |
| qwen | ✅ | ❌ | |
| Amp | ✅ | ❌ | `threads/*.json`；credits 不是美元 |
| Roo Code | ✅ | ✅ | VS Code 系 `ui_messages.json`；自带 `cost`（假定 USD） |
| Kilo Code | ✅ | ✅ | 与 Roo 同形；`usageMissing` 跳过 |
| Warp | ✅ | ❌ | `warp.sqlite` 会话总量；credits 不是美元 |
| Windsurf | ✅ | ❌ | ACP `usage_update` ndjson；不读加密 Cascade |
| Qoder / Qoder CN | ✅ | ✅ | Claude Code 形态；自带 `costUSD` |
| Cline / Cline IDE | ✅ | ✅ | CLI `messages.json`（`metrics.cost`）与 VS Code 系 `ui_messages.json`（`cost`） |
| Continue | ✅ | ✅ | `~/.continue/sessions/*.json`；自带 `cost` / `totalCost` / `costUsd` |
| GitHub Copilot Chat | ✅ | ✅ | VS Code 系 `chatSessions`；自带 `costUsd` / `usd` / `cost` |
| Kiro | ✅ | ✅ | `~/.kiro/sessions/cli/*.json`；仅显式 USD 费用，credits 不当美元 |
| Goose | ✅ | ❌ | `sessions.db` 会话累计；`hidden` 不入账 |
| Trae CLI | ✅ | ❌ | Codex rollout 形态；含 jsonl.zst |
| WorkBuddy / ZCode / Alma / CodeBuddy | ✅ | 视来源 | 见 CONTEXT.md |

口径、默认路径与限制见 [`CONTEXT.md`](CONTEXT.md)。

## 主要能力

- **总览与多维分析**：按时 / 日 / 周 / 月看趋势，按来源、模型、Provider、项目、会话拆分；展示响应耗时估算、缓存节省与加速档位（`priority` / `fast` / `ultrafast` / `flex`）溢价；可导出 CSV / JSON，图表可另存图片
- **工作时间线**：按日把各来源会话与 Cursor 本机会话铺成泳道片段，看当天执行时长、对话轮次与并行强度
- **对话记录与会话工具**：双栏阅读与按需加载事件流（提问 / 思考 / 工具 / 回复）、中英文全文搜索、上下文清单与会话体检（含参数调优回放）、跨 Agent 会话流转、会话回收站、终端一键恢复与会话产出归因；可导出 Markdown / JSON
- **周期报告工作台**：支持周报 / 月报 / 年报及最长 366 天自选区间（含进行中周期）；内置故事流、卡片墙（多画幅）、浓缩长图、简版单图与经典 8 套海报五种视图、4 套 Wrapped 皮肤、一键隐私打码、剪贴板 / 纯矢量 SVG / 批量 PNG 导出，以及可选的本机 CLI 3-Call 叙事增强
- **工作纪要**：基于选定区间的对话正文，调用本机已装 AI CLI（Codex / Claude / Grok / Cursor Agent / Gemini / OpenCode / Qwen）逐会话总结并汇总成长图，应用自身不持有模型 API Key
- **额度分开展示与多账号切换**：本机 5 小时 / 7 天估计窗（非官方配额）与**官方额度**严格分区；内置 Claude / Codex / Cursor / Grok / Droid / Antigravity / OpenCode / Copilot / Devin 九家账号，支持套餐名、预计撞线时间、多账号导入 / 隔离目录 / 应用内授权与跨平台一键切号；设置里还可登记 12 档内置预设的自定义提供商。菜单栏显示今日花费、最紧官方额度并支持快捷切号
- **全局指令与 Cursor 独立维度**：汇总各来源真正会加载的用户手写指令并支持白名单编辑；Cursor 代码量、云端账号用量与本机会话行为各自独立统计，不并入本机 Token KPI
- **只读 CLI 与 MCP**：主命令支持 `mabiao quota / stats / search / export / push / mcp`（保留 `mabiao-quota` 兼容入口），只读打开本机 sqlite、不监听本地 OTLP 端口，方便脚本与外部 Agent 查询
- **团队远程服务与可选推送**：同仓提供自托管远程服务（`server/`）与管理网页（`server/web/`），支持团队统一价目重算、跨人 / 项目复盘、全文检索、服务密钥与预算 Webhook 告警，部署见 [`deploy/README.md`](deploy/README.md)
- **本机缓存、双主题与预算通知**：sqlite 可备份、恢复、按来源重建，源文件清理后记录归档仍计入；支持 Obsidian 深色 / Warm Porcelain 浅色双主题与 `⌘K` 命令面板；可设月度预算、官方额度与低余额系统通知

## 数据与隐私

- 默认只读扫描本机各来源会话目录，**默认不上传任何数据**；**推送 (Push)** 是唯一把本机数据送出的通道，仅在用户显式发起（或自行开启每日自动推送）时脱敏后单向发送至用户自建的远程服务，详见 [`docs/adr/0026-push-to-remote-server.md`](docs/adr/0026-push-to-remote-server.md)
- 聚合结果缓存在本机 sqlite，可在设置页备份、恢复或重建；对话正文、派生搜索索引与各类密钥均不进入备份包
- Cursor 账号用量只读本机客户端 `state.vscdb` 的登录态，没有粘贴通路，也不写入钥匙串
- 官方额度的零配置取数只读各客户端已有登录态（Cursor 在加密时回落 `cursor-agent` 钥匙串与 `~/.cursor/auth.json`；Droid 读 macOS 钥匙串再回落 keyfile / `auth.json`；Antigravity 读系统凭据库再回落本地文件与 `state.vscdb`）。额度账号密钥仅写入 `quota_account_secrets.json`（0600，不进备份、不进推送）；仅当用户显式点击切号时，才经 ADR 0010 备份保护同步更新 CLI 凭据文件或系统凭据条目，IDE `state.vscdb` 始终只读，详见 [`docs/adr/0029-quota-accounts.md`](docs/adr/0029-quota-accounts.md)
- 编辑全局指令、显式导出 PNG / SVG / Markdown 及受控会话文件操作（会话流转、会话回收站、Claude 项目迁移）统一走白名单写入入口（mtime 校验、写前备份、原子替换），不执行永久删除，不改写第三方数据库，详见 [`docs/adr/0010-writing-user-owned-files.md`](docs/adr/0010-writing-user-owned-files.md) 与 [`docs/adr/0037-controlled-session-file-operations.md`](docs/adr/0037-controlled-session-file-operations.md)

## 下载安装

安装包由 GitHub Actions 打好后挂在 [Releases](https://github.com/qqzhangyanhua/mabiao/releases)。当前公开版是 **[v0.1.7](https://github.com/qqzhangyanhua/mabiao/releases/tag/v0.1.7)**。

| 平台 | 产物 |
|------|------|
| macOS Apple Silicon | `.dmg`（`aarch64-apple-darwin`） |
| macOS Intel | `.dmg`（`x86_64-apple-darwin`） |
| Linux x64 | `.deb` / AppImage / `.rpm` |
| Windows x64 | NSIS `.exe` / MSI |

当前构建**未做代码签名**。macOS 首次打开若提示无法验证开发者，在访达中右键 → 打开，或：

```bash
xattr -cr "/Applications/Mabiao.app"
```

Windows 可能被 SmartScreen 拦截，选择「仍要运行」即可。托盘以 macOS 为一等公民，Linux / Windows 差异见 [`docs/platforms.md`](docs/platforms.md)。

## 从源码构建

前置：

- Node.js 22.22+
- [pnpm](https://pnpm.io/) 9（仓库钉在 `pnpm@9.15.0`，请勿用 npm / yarn）
- [Rust](https://rustup.rs/) stable
- Linux 还需 WebKitGTK 等系统库，见 [`docs/platforms.md`](docs/platforms.md)

```bash
pnpm install
pnpm tauri dev
```

开发时会弹出原生窗口，标题为「码表」。本机打安装包：

```bash
pnpm tauri build
```

跨平台安装包请走 GitHub Release 流水线，不要用本机 `pnpm tauri build` 代替发版。

## 开发

```bash
pnpm lint          # ESLint
pnpm lint:fix      # 自动修复
pnpm format        # Prettier
pnpm test          # Vitest（工具函数、Hooks、组件与样式门禁）
pnpm build         # tsc + vite build
./scripts/check.sh # 根前端 + 桌面 Rust 全套检查（fmt / clippy / cargo test）
```

改 `crates/`、`server/` 或 `server/web/` 时对应的独立检查命令见 [`AGENTS.md`](AGENTS.md)。

复跑本机 token 字段探测（仅开发者机器）：

```bash
cargo run --bin probe --manifest-path src-tauri/Cargo.toml
```

| 文档 | 内容 |
|------|------|
| [`CONTEXT.md`](CONTEXT.md) | 领域词汇、39 个来源采集现状与口径 |
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | 仓库模块边界与依赖关系 |
| [`docs/agent-layers.md`](docs/agent-layers.md) | 按层修改与验证清单 |
| [`docs/platforms.md`](docs/platforms.md) | 跨平台构建、GitHub 打包与发版 |
| [`deploy/README.md`](deploy/README.md) | 远程服务与管理网页 Docker Compose 部署 |
| [`docs/adr/`](docs/adr/) | 架构决策 |
| [`AGENTS.md`](AGENTS.md) | 全仓检查命令、测试与协作规范 |
| [`docs/probe/`](docs/probe/) | 本机字段探测记录 |

## 贡献

欢迎 Issue 和 PR。新增来源与验证步骤见 [`AGENTS.md`](AGENTS.md)。PR 先开 draft，CI 绿后再 mark ready。

## 许可证

[MIT](LICENSE)
