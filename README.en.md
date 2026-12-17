# Mabiao (码表)

[中文](README.md) · [Website](https://mabiao.dev)

A local desktop app that scans AI coding CLI / IDE session files on your machine, normalizes them into **usage records**, and shows token usage, cost estimates, a work timeline, the full event stream, official quotas, periodic reports, and work notes. **Read-only by default with no uploads**; optionally push redacted records one-way to your own self-hosted remote server for team analytics.

[![CI](https://github.com/qqzhangyanhua/mabiao/actions/workflows/ci.yml/badge.svg)](https://github.com/qqzhangyanhua/mabiao/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/qqzhangyanhua/mabiao)](https://github.com/qqzhangyanhua/mabiao/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

<p align="center">
  <img src="docs/screenshots/app-preview.png" alt="Mabiao overview: local tokens, sessions, and official quota" width="920" />
</p>

| Work timeline | Conversation events | Menubar quota |
|:---:|:---:|:---:|
| <img src="docs/screenshots/timeline-preview.png" alt="Daily work timeline" /> | <img src="docs/screenshots/events-preview.png" alt="Conversation event stream" /> | <img src="docs/screenshots/tray-preview.png" alt="Menubar official quota" /> |

## Supported sources

Mabiao reads local directories. It does not replace vendor dashboards. **The full list of 39 Usage Sources, default paths, and token dimensions is in [`CONTEXT.md`](CONTEXT.md).** Scan roots can be set as absolute paths in Settings, or overridden with environment variables (Settings wins); see [`docs/adr/0005-configurable-source-paths.md`](docs/adr/0005-configurable-source-paths.md). The table below is a summary, not a complete inventory.

| Source | Local tokens | Local cost | Notes |
|------|:---:|:---:|------|
| Claude Code | ✅ | ✅ | Native `costUSD` |
| Codex | ✅ | ❌ | |
| pi | ✅ | ✅ | |
| OMP | ✅ | ✅ | Native `cost.total`; subagent tokens roll into the parent session |
| opencode | ✅ | ✅ | |
| grok | ✅ | ✅ | |
| Hermes | ✅ | ✅ | Native `actual_cost_usd` |
| Antigravity (`agy`) | ✅ | ❌ | Per-session SQLite + protobuf; per-turn token breakdown (CLI + IDE) |
| Crush | ✅ | ✅ | Native `cost`; root sessions only |
| Aider | ✅ | ✅ | Only the JSONL the user enabled with `--analytics-log` |
| kimi / gemini / dsh / copilot | ✅ | ❌ | dsh needs decompress; copilot totals only at session end |
| Zed | ✅ | ❌ | `threads.db` zstd/json threads; remainder tops the per-request map up to cumulative |
| Cherry Studio | ✅ | ✅ | sqlite `ai_usage_record`; USD cost only |
| OpenClaw | ✅ | ✅ | jsonl `agents/*/sessions`; native `usage.cost.total` |
| CodeBuddy IDE | ✅ | ❌ | conversation-level `statsSnapshot` under `CodeBuddyExtension/Data`; credits are not USD |
| Factory / droid | ✅ | ❌ | Session totals; model from settings; subagents merge into parent |
| Cursor | ⚠️ | ❌ | Code volume + account usage (reads the local client's login state) |
| cursor-agent | ⚠️ | ❌ | Tokens only after a wrapper writes them to disk |
| qwen | ✅ | ❌ | |
| Amp | ✅ | ❌ | `threads/*.json`; credits are not USD |
| Roo Code | ✅ | ✅ | VS Code-family `ui_messages.json`; native `cost` (assumed USD) |
| Kilo Code | ✅ | ✅ | Same shape as Roo; skip `usageMissing` |
| Warp | ✅ | ❌ | `warp.sqlite` session totals; credits are not USD |
| Windsurf | ✅ | ❌ | ACP `usage_update` ndjson; no encrypted Cascade |
| Qoder / Qoder CN | ✅ | ✅ | Claude Code shape; native `costUSD` |
| Cline / Cline IDE | ✅ | ✅ | CLI `messages.json` (`metrics.cost`) and VS Code-family `ui_messages.json` (`cost`) |
| Continue | ✅ | ✅ | `~/.continue/sessions/*.json`; native `cost` / `totalCost` / `costUsd` |
| GitHub Copilot Chat | ✅ | ✅ | VS Code-family `chatSessions`; native `costUsd` / `usd` / `cost` |
| Kiro | ✅ | ✅ | `~/.kiro/sessions/cli/*.json`; explicit USD cost only (credits are not USD) |
| Goose | ✅ | ❌ | `sessions.db` session totals; skip `hidden` |
| Trae CLI | ✅ | ❌ | Codex rollout shape; includes jsonl.zst |
| WorkBuddy / ZCode / Alma / CodeBuddy | ✅ | varies | See CONTEXT.md |

Dimensions, default paths, and limits: [`CONTEXT.md`](CONTEXT.md).

## Features

- **Overview and breakdowns**: trends by hour / day / week / month; split by source, model, provider, project, and session; shows response timing estimates, cache savings, and service-tier (`priority` / `fast` / `ultrafast` / `flex`) pricing; export CSV / JSON and save charts as images
- **Work timeline**: lay sessions from local usage sources and local Cursor sessions out into daily swimlanes — duration, turns, and parallel overlap
- **Conversation records & session tools**: split-pane reader and on-demand event stream (prompt / thought / tool / reply), bilingual full-text search, context manifest & session checkup (with parameter tuning replay), cross-agent Session Carry, Session Trash, one-click terminal resume, and session commit attribution; export Markdown / JSON
- **Periodic report studio**: weekly, monthly, annual, and custom ranges up to 366 days (including in-progress periods); five view modes (Story Deck, multi-aspect Card Gallery, Long Poster, Compact Poster, and 8 Classic Posters), 4 built-in Wrapped skins, one-click privacy masking, clipboard / pure-vector SVG / batch PNG export, and optional local-CLI 3-Call narrative enhancement
- **Work notes**: summarize selected session ranges into a shareable recap using your locally installed AI CLI (Codex / Claude / Grok / Cursor Agent / Gemini / OpenCode / Qwen) — Mabiao stores no model API keys
- **Quotas stay separate & multi-account switching**: local 5-hour / 7-day estimate windows (not official caps) vs **official quota**. Nine built-in providers — Claude / Codex / Cursor / Grok / Droid / Antigravity / OpenCode / Copilot / Devin — with plan labels, time-to-100% estimates, multi-account import / isolated dirs / in-app auth, and cross-platform one-click switching; plus 12 built-in custom provider presets. The menubar shows today's spend, the tightest official window, and quick account switching
- **Global instructions & separate Cursor dimensions**: lists and safely edits the user-written instructions each source actually loads; Cursor code volume, cloud account usage, and local session behavior stay separate from local token KPIs
- **Read-only CLI & MCP**: `mabiao quota / stats / search / export / push / mcp` (plus `mabiao-quota`) read local sqlite directly with no local OTLP listener, ready for scripts and external agents
- **Optional team remote server & push**: self-hosted remote server (`server/`) and web dashboard (`server/web/`) in the same repo for unified team pricing, cross-member/project analytics, full-text search, read-only service API keys, and budget webhooks; see [`deploy/README.md`](deploy/README.md)
- **Local cache, dual themes & alerts**: sqlite backup / restore / per-source rebuild with archived history when source files rotate away; Obsidian Dark & Warm Porcelain Light themes with `⌘K` command palette; budget, official quota, and low-balance system notifications

## Data and privacy

- Default scan is read-only with **no uploads by default**. **Push** is the sole outbound channel for local records/bodies — opt-in only, with preview and secret redaction before sending one-way to your self-hosted remote server; see [`docs/adr/0026-push-to-remote-server.md`](docs/adr/0026-push-to-remote-server.md)
- Aggregates live in local sqlite; backup, restore, or rebuild from Settings. Conversation bodies, derived FTS indexes, and credentials are excluded from backups
- Cursor account usage only reads the local client's `state.vscdb` login state. There is no paste path, and it does not write a keychain
- Zero-config official quota reads login state each client already keeps (Cursor falls back to `cursor-agent` keychain / `~/.cursor/auth.json` when encrypted; Droid reads the macOS Keychain before keyfile / `auth.json`; Antigravity reads the OS keyring before local fallback files and `state.vscdb`). Quota account secrets are stored only in `quota_account_secrets.json` (0600, excluded from backup and push). Explicit account switching updates CLI credential files or keyring items via ADR 0010 backup protection while keeping IDE `state.vscdb` strictly read-only; see [`docs/adr/0029-quota-accounts.md`](docs/adr/0029-quota-accounts.md)
- Editing global instructions, explicit PNG / SVG / Markdown exports, and controlled session file operations (Session Carry, Session Trash, Claude project relocation) all go through the single whitelist write entry (mtime check, pre-write backup, atomic rename), never permanently deleting (`rm`) or mutating third-party databases; see [`docs/adr/0010-writing-user-owned-files.md`](docs/adr/0010-writing-user-owned-files.md) and [`docs/adr/0037-controlled-session-file-operations.md`](docs/adr/0037-controlled-session-file-operations.md)

## Install

GitHub Actions attaches installers to [Releases](https://github.com/qqzhangyanhua/mabiao/releases). The current public release is **[v0.1.7](https://github.com/qqzhangyanhua/mabiao/releases/tag/v0.1.7)**.

| Platform | Artifact |
|------|------|
| macOS Apple Silicon | `.dmg` (`aarch64-apple-darwin`) |
| macOS Intel | `.dmg` (`x86_64-apple-darwin`) |
| Linux x64 | `.deb` / AppImage / `.rpm` |
| Windows x64 | NSIS `.exe` / MSI |

Builds are **unsigned**. On first macOS open, right-click → Open in Finder, or:

```bash
xattr -cr "/Applications/Mabiao.app"
```

Windows SmartScreen may block the installer; choose “Run anyway”. The menubar treats macOS as first-class; Linux / Windows differences are in [`docs/platforms.md`](docs/platforms.md).

## Build from source

Prerequisites:

- Node.js 22.22+
- [pnpm](https://pnpm.io/) 9 (pinned to `pnpm@9.15.0`; do not use npm / yarn)
- [Rust](https://rustup.rs/) stable
- Linux also needs WebKitGTK and related system libs; see [`docs/platforms.md`](docs/platforms.md)

```bash
pnpm install
pnpm tauri dev
```

A native window titled 「码表」 should open. Local installer:

```bash
pnpm tauri build
```

Ship cross-platform packages through the GitHub Release workflow. Do not treat a local `pnpm tauri build` as a release.

## Development

```bash
pnpm lint          # ESLint
pnpm lint:fix      # auto-fix
pnpm format        # Prettier
pnpm test          # Vitest (pure functions, hooks, components & CSS guards)
pnpm build         # tsc + vite build
./scripts/check.sh # Root frontend + desktop Rust checks (fmt / clippy / cargo test)
```

For independent checks covering `crates/`, `server/`, and `server/web/`, see [`AGENTS.md`](AGENTS.md).

Re-run local token-field probing (developer machine only):

```bash
cargo run --bin probe --manifest-path src-tauri/Cargo.toml
```

| Doc | What it covers |
|------|------|
| [`CONTEXT.md`](CONTEXT.md) | Domain terms and per-source coverage (all 39 sources) |
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | Module boundaries and dependencies |
| [`docs/agent-layers.md`](docs/agent-layers.md) | Per-layer checklists and verification rules |
| [`docs/platforms.md`](docs/platforms.md) | Cross-platform build and release |
| [`deploy/README.md`](deploy/README.md) | Self-hosted remote server & web dashboard deployment |
| [`docs/adr/`](docs/adr/) | Architecture decisions |
| [`AGENTS.md`](AGENTS.md) | Repo checks, tests, and contributor workflow |
| [`docs/probe/`](docs/probe/) | Local field-probe notes |

## Contributing

Issues and PRs are welcome. See [`AGENTS.md`](AGENTS.md) for adding a source and for the verification steps. Open PRs as drafts and mark ready after CI is green.

## License

[MIT](LICENSE)
