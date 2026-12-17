# AGENTS.md — Cloud / CI

Tauri 2（Rust 核心 + React webview）。Cloud / CI 没有本机 AI CLI 数据，也没有 GUI。

## Runtime

<!-- harness:generated:start scan=2026-11-02T07:18:50Z -->
- Node.js 22.22+、pnpm 9.15.0（只用 pnpm），Rust stable；依据 `README.md`、两份 `package.json` 与 CI。
- 桌面端：根 `package.json` + `src-tauri/Cargo.toml`。独立项目：`server/Cargo.toml`、`server/web/package.json`、`crates/{pricing,push-protocol}/Cargo.toml`，没有 Cargo / pnpm workspace。
- harness 扫描与文档校验工具需要 Python >= 3.11，不是应用运行时依赖。扫描产物 `.agent/` 不提交。
<!-- harness:generated:end -->

## Commands

### Verified

每次改代码跑以下根项目检查，也可在根执行 `./scripts/check.sh`（从其它目录用该脚本的绝对路径）。以下保留已有项目约定，本次通过情况另行报告。

```bash
pnpm install --frozen-lockfile   # lockfile 变了才跑
pnpm lint
pnpm test
pnpm build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

改 `crates/push-protocol/` 或 `crates/pricing/` 时另跑（它们不在 workspace 里，上面的命令不覆盖；把 `<crate>` 换成目录名）：

```bash
cargo fmt --manifest-path crates/<crate>/Cargo.toml -- --check
cargo clippy --manifest-path crates/<crate>/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path crates/<crate>/Cargo.toml
```

改 `server/` 时另跑（独立 Cargo 项目，测试要一个能建库的 PostgreSQL，如
`docker run -d -p 5432:5432 -e POSTGRES_PASSWORD=postgres postgres:16`）：

```bash
cargo fmt --manifest-path server/Cargo.toml -- --check
cargo clippy --manifest-path server/Cargo.toml --all-targets -- -D warnings
DATABASE_URL=postgres://postgres:postgres@localhost:5432/postgres \
  cargo test --manifest-path server/Cargo.toml
```

改 `server/web/` 时另跑（独立前端项目，不在根 pnpm 里；Cloud 不需要 PostgreSQL）：

```bash
cd server/web
pnpm install --frozen-lockfile   # lockfile 变了才跑
pnpm lint
pnpm test
pnpm build
```

根检查不覆盖上述独立项目；相关命令全部通过才算改完。不得把文档中的命令当成本次已通过。迭代时在 `src-tauri/` 下收窄 Rust 测试（或显式加 `--manifest-path src-tauri/Cargo.toml`）：

| 层 | 命令 |
|----|------|
| Adapter | `cargo test adapters` |
| 扫描路径 | `cargo test scan_paths` |
| 聚合 / 报告时段 | `cargo test parity` |
| 报告 / Wrapped / 叙事 | `cargo test report` |
| 摄取 | `cargo test ingest` |
| Cursor 会话 / 账号 | `cargo test cursor` |
| 官方额度 | `cargo test quota` |
| 对话记录 | `cargo test conversation` |
| 全局指令 / 用户文件 | `cargo test instructions` / `cargo test user_files` |
| 受控会话文件操作 | `cargo test session_carry` / `cargo test session_trash` / `cargo test claude_relocate` |
| 只读命令行 / MCP | `cargo test cli` |
| 备份 | `cargo test backup` |
| 远程服务登录与凭证 | `cargo test remote_server` |
| 推送（读会话、打码、分批发送） | `cargo test push` |
| 工作纪要 | `cargo test work_notes` |
| 远程服务 | 在仓库根执行上面的 `DATABASE_URL=… cargo test --manifest-path server/Cargo.toml` |

<!-- harness:generated:start scan=2026-11-02T07:18:50Z -->
### Candidates

- 根 `package.json`：`pnpm dev`、`pnpm preview`、`pnpm lint:fix`、`pnpm format`、`pnpm tauri`；前两项启动服务，`lint:fix` 和 `format` 修复/格式化会写文件，不加入检查脚本。
- `server/web/package.json`：在该目录执行 `pnpm dev`；lint、test、build 已有项目检查约定，见上。
- `.github/workflows/ci.yml`：生产依赖审计 `pnpm audit --prod --audit-level high`（根及 `server/web/`）；`src-tauri/`、`server/`、`crates/push-protocol/` 与 `crates/pricing/` 下 `cargo audit`；`docker build -f server/Dockerfile -t mabiao-server:ci .`。未纳入根检查脚本；Docker 构建留在 CI。
- `.github/workflows/release.yml`：安装包与发布操作仅走发版流程，不加入本地检查。
- 测试：`src/**/*.test.{ts,tsx}`、`src-tauri/src/tests/`、`src-tauri/src/conversation/*_test.rs`、`src-tauri/tests/fixtures/`；辅助在 `src-tauri/src/test_support/`。独立测试在 `server/tests/`、`server/web/src/**/*.test.{ts,tsx}`、`crates/push-protocol/tests/` 及共享 crate 的内联 Rust 测试。
- 检查封装：`scripts/check-frontend.sh`、`scripts/check-desktop.sh`，由 `scripts/check.sh` 顺序调用。前端 typecheck 包含在 build 中；Not configured：未发现 pre-commit hook。
<!-- harness:generated:end -->

## Cloud 跳过

- 桌面与安装包：不跑 `pnpm tauri dev` / `pnpm tauri build`。安装包由 `.github/workflows/release.yml` 打，平台差异见 `docs/platforms.md`。
- 会话数据用 `src-tauri/tests/fixtures/` + `tempfile`（`ingest_all_fixtures_is_stable_on_refresh`），不读 `~/.codex`、`~/.claude` 等家目录。
- Cursor 账号与官方额度只跑 fixture。Probe（`cargo run --bin probe`）只在开发者机器跑，结果在 `docs/probe/`。

## Forbidden

- 生成文件走生成器；构建输出不手改。密钥与真实 `.env` 文件不读取、不修改、不提交，环境变量只记录名称。

<!-- harness:generated:start scan=2026-11-02T07:18:50Z -->
- 已确认生成文件：`src/generated/displayIdentity.ts`、`src/generated/brandMarks.ts`、`src/generated/modelFamily.ts`，以及 `server/web/src/generated/displayIdentity.ts` 与 `server/web/src/generated/brandMarks.ts`。展示身份与品牌图形按 ADR 0028 生成，模型族按 `modelFamily.ts` 文件头的命令生成。根 `cargo test` 包含快照比对。检查时保持 `MABIAO_UPDATE_DISPLAY_IDENTITY` 与 `MABIAO_UPDATE_MODEL_FAMILY` 未设置。
- 构建输出：`src-tauri/gen/`、`**/target/`、`**/node_modules/`、`**/dist/`。
- 扫描候选经核对属于可维护文档/源码：`docs/adr/0028-frontend-display-identity-generated-file.md`、`server/web/src/components/GeneratedFilter.tsx`、两份 `src/vite-env.d.ts`（根及 `server/web/`）、`src/report/node-fs.d.ts`；不因名称或扩展名禁止修改。
- 本地环境文件：`server/.env`、`deploy/.env`；示例 `deploy/.env.example` 仅列出键名 `POSTGRES_PASSWORD`，不记录真实值。
<!-- harness:generated:end -->

## Security

变更认证、权限、计价、迁移、部署、密钥或公开协议前先完成计划；缺少对应任务授权时请求审阅。写用户拥有的文件只走 ADR 0010（mtime 校验、写前备份、原子 rename、白名单），其它用户数据路径只读。已有迁移不改，只新增迁移。推送是唯一将本机数据送出的通道，边界以 ADR 0026 为准。

<!-- harness:generated:start scan=2026-11-02T07:18:50Z -->
- auth or authentication / permissions：`crates/push-protocol/src/auth.rs`、`server/src/auth.rs`、`server/web/src/auth.tsx`。
- billing：`src-tauri/src/billing_window.rs`、`src-tauri/src/domain/billing.rs`、`src-tauri/src/query/billing.rs`、`src-tauri/src/tests/billing.rs`、`src/components/BillingWindows.tsx`、`src/styles/views/billing.css`；共享计价另见 `crates/pricing/` 与层清单。
- database migrations：`server/migrations/0001_accounts_devices_tokens.sql`、`0002_push_store.sql`、`0003_team_prices.sql`、`0004_project_merge.sql`、`0005_usage_cache_creation_1h.sql`、`0006_usage_response_timing.sql`、`0007_account_operations.sql`、`0008_team_price_tiers_and_snapshot.sql`、`0009_session_search_behavior_alerts.sql`、`0010_usage_service_tier.sql`、`0011_performance_indexes.sql`。
- deployment：`deploy/.env.example`、`deploy/README.md`、`deploy/docker-compose.yml`；CI / 安装包还涉及 `.github/workflows/`、`server/Dockerfile`。
- public API or generated clients：`src-tauri/src/proto_wire.rs`；共享传输格式另见 `crates/push-protocol/`。
- generated files：已确认项与名称误报见 Forbidden；扫描标签是检查线索，不自动扩大禁改范围。
- Not configured：仓库未配置 `SECURITY.md`。
<!-- harness:generated:end -->

## Read

| 路径 | 读取条件 |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | 改模块边界或新增依赖前 |
| [CONTEXT.md](CONTEXT.md) | 涉及推送、远程服务/账号、消耗记录、来源、Adapter、代码量、官方额度、Cursor 会话、对话记录、全局指令、工作时间线、报告、洞察、工作纪要或纪要引擎时，先核对词条 |
| [docs/adr/](docs/adr/) | 动手前读层清单点名的 ADR；约束原因不明时查决策 |
| [docs/agent-layers.md](docs/agent-layers.md) | 改 Adapter、聚合、DTO、摄取、扫描路径、Cursor 账号/会话、官方额度、对话记录、全局指令、用户文件、报告、工作纪要、推送/协议、远程服务、样式或 Rust 模块边界时，逐项完成对应层并跑测试 |
| docs/specs/ | Not configured：没有独立规格目录，现有约束见层清单与 ADR |
| TASKS.md | Not configured：未配置统一工作记录；不从扫描生成 |
| [.agents/skills/](.agents/skills/) | 大型/高风险改动读 harness-plan；检查失败且原因不在 diff 中读 harness-debug |
| [docs/platforms.md](docs/platforms.md) | 涉及平台差异时 |

## 分支、PR、发版

- 功能分支：`cursor/<描述>-eedd`，`git push -u origin <branch>`
- PR 先 draft，CI 绿再 mark ready
- 发版：同步 `package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml` 的 version → 推 `v*` tag 或 Actions 手动 **Release** → 检查 draft 的 macOS / Linux / Windows 产物后 Publish。安装包只由这条流水线打。

Issue 在 GitHub `qqzhangyanhua/mabiao`（`gh`），操作前读 `docs/agents/issue-tracker.md`；分流标签以 `docs/agents/triage-labels.md` 为准（`needs-triage`、`needs-info`、`ready-for-agent`、`ready-for-human`、`wontfix`）。整理领域文档前读 `docs/agents/domain.md`，唯一上下文入口仍是根 `CONTEXT.md` + `docs/adr/`。
