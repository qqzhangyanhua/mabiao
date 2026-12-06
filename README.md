# 码表 (Mabiao)

[English](README.en.md) · [官网](https://mabiao.dev)

本机桌面应用：扫描各 AI 编程 CLI 留在本地的会话数据，归一成「消耗记录」，展示 token 用量、工作时间线与完整事件流。**默认只读、不上传本机消耗记录。**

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
| Cline | ✅ | ✅ | CLI `messages.json`；自带 `metrics.cost` |
| Goose | ✅ | ❌ | `sessions.db` 会话累计；`hidden` 不入账 |
| Trae CLI | ✅ | ❌ | Codex rollout 形态；含 jsonl.zst |
| WorkBuddy / ZCode / Alma / CodeBuddy | ✅ | 视来源 | 见 CONTEXT.md |

口径、默认路径与限制见 [`CONTEXT.md`](CONTEXT.md)。

## 主要能力

- **总览与拆分**：按时 / 日 / 周 / 月看趋势，按来源、模型、Provider、项目、会话拆分；可导出 CSV / JSON，图表可另存图片
- **工作时间线**：按日把各来源会话铺成片段，看当天执行时长、对话轮次与并行强度
- **对话记录**：按需读本机正文与事件流（提问 / 思考 / 工具 / 回复），可导出 Markdown / JSON
- **额度分开展示**：本机 5 小时 / 7 天估计窗（非官方配额）与 **官方额度**分开；内置 Claude / Codex / Cursor / Grok / Droid / Antigravity / OpenCode / Copilot / Devin 九家账号并显示套餐名，设置里还可登记自定义提供商。官方额度行可按连续两次快照估计撞线时间（与本机 5 小时燃烧不是同一口径）。菜单栏显示今日花费和最紧的官方百分比
- **全局指令**：汇总各来源真正会加载的用户手写指令，与用量分区，不进 Token KPI
- **Cursor 代码量**：编辑器 AI 行数独立统计，不并入 Token KPI
- **本机缓存**：sqlite 可备份、恢复、按来源重建；源文件被清理后记录归档仍计入，不会静默消失
- **预算通知**：可设月度预算（美元）；本机估算或官方额度过阈值时各弹一次系统通知

## 数据与隐私

- 默认只读扫描本机各来源会话目录，**不上传本机消耗记录**
- 聚合结果缓存在本机 sqlite，可在设置页备份、恢复或重建
- Cursor 账号用量只读本机客户端 `state.vscdb` 的登录态，没有粘贴通路，也不写入钥匙串
- 官方额度的零配置取数读各客户端已有登录态。Cursor 在 `state.vscdb` 读不到可用凭证时，回落 `cursor-agent` 钥匙串 `cursor-access-token` 与 `~/.cursor/auth.json`。Antigravity 与 Droid 会读 macOS 钥匙串。额度账号另可导入或粘贴凭证，只写入 `quota_account_secrets.json`，不进备份、不进推送。这些取数不改写会话正文，见 [`docs/adr/0029-quota-accounts.md`](docs/adr/0029-quota-accounts.md)
- 编辑全局指令会按白名单写入用户自己的指令文件，见 [`docs/adr/0010-writing-user-owned-files.md`](docs/adr/0010-writing-user-owned-files.md)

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
pnpm lint       # ESLint
pnpm lint:fix   # 自动修复
pnpm format     # Prettier
pnpm test       # Vitest（src/lib 纯函数）
pnpm build      # tsc + vite build
```

复跑本机 token 字段探测（仅开发者机器）：

```bash
cargo run --bin probe --manifest-path src-tauri/Cargo.toml
```

| 文档 | 内容 |
|------|------|
| [`CONTEXT.md`](CONTEXT.md) | 领域词汇、各来源采集现状 |
| [`docs/platforms.md`](docs/platforms.md) | 跨平台构建、GitHub 打包与发版 |
| [`docs/adr/`](docs/adr/) | 架构决策 |
| [`AGENTS.md`](AGENTS.md) | 怎么测、怎么加 Adapter |
| [`docs/probe/`](docs/probe/) | 本机字段探测记录 |

## 贡献

欢迎 Issue 和 PR。新增来源与验证步骤见 [`AGENTS.md`](AGENTS.md)。PR 先开 draft，CI 绿后再 mark ready。

## 许可证

[MIT](LICENSE)
