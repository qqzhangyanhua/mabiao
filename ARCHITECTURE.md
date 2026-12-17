# Architecture

模块职责以现有 ADR、层清单和清单文件为依据；本文只索引边界，不另立领域模型。

<!-- harness:generated:start scan=2026-12-17 -->
## Snapshot

- 核对时间：`2026-12-17`（人工复核仓库当前结构；全仓已跟踪文件约 1,900+，不含 gitignored 构建目录和本机数据）。
- 清单：两份 `package.json`、四份 `Cargo.toml`；各项目独立管理，没有 workspace 成员列表。

## Components

| 路径 | 已确认职责 / 依据 |
| --- | --- |
| `src/`、根 `package.json` | React webview、组件、hooks、双主题展示、周期报告工作台与海报/SVG 渲染；ADR 0002、0016、0019、0039，层清单 |
| `src-tauri/` | Tauri 2 桌面入口、Rust 数据模型、Adapter、扫描路径、摄取、SQLite 缓存、查询、只读 CLI/MCP、受控会话文件操作与 command；ADR 0001、0002、0005、0017、0034、0037 |
| `crates/push-protocol/` | 桌面端与远程服务共用的传输格式；ADR 0026、crate 根文档 |
| `crates/pricing/` | 两端共用的计价规则与匹配，不依赖 SQLite / Tauri；ADR 0026、0036、crate 根文档 |
| `server/` | 独立 axum + sqlx 服务，接收推送、账号隔离、服务密钥、PostgreSQL 存储、团队价目与预算告警；ADR 0026 |
| `server/web/` | 独立 React + Vite + Tailwind 管理网页（双主题），调用远程服务 API；层清单「管理网页」 |
| `deploy/` | Docker Compose 部署远程服务与 PostgreSQL；ADR 0026、`deploy/README.md` |
| `docs/` | ADR、逐层检查、平台差异、probe 证据与试验记录；根 `CONTEXT.md` 是术语权威 |
| `scripts/` | 根检查入口及前端/桌面检查封装，发版清单脚本，本机 probe、用量采集和报告试验脚本；脚本与 README 的 probe 说明 |
| `.github/` | CI 检查、Release 安装包与镜像流水线、以及全仓 Dependabot 依赖更新配置（`ci.yml`、`release.yml`、`dependabot.yml`） |
| `.cursor/` | Cursor 项目规则，按前端、Rust、摄取、Adapter、测试分支加载；`.cursor/rules/*.mdc` |
| `.agents/skills/` | 大型/高风险变更计划和检查失败排查流程；由 AGENTS.md 按条件路由 |

## Flows

- 扫描到的前端入口：桌面端 `src/main.tsx` → `src/App.tsx`；管理网页 `server/web/src/main.tsx` → `server/web/src/App.tsx`。
- 桌面 Rust 入口：`src-tauri/src/main.rs` 调用 `mabiao_lib::run`，command 注册在 `src-tauri/src/lib.rs`（ADR 0017）。
- Adapter 将来源文件归一成消耗记录，摄取写缓存，查询经 Tauri IPC 给 webview（ADR 0001、0002）。
- 用量摄取与对话目录刷新分阶段；共用编排入口在 `staged`，逐来源释放锁（ADR 0027、层清单「摄取」）。
- 推送由桌面端转换传输格式并打码，单向发送至远程服务；管理网页经服务端读取已推送数据（ADR 0026）。

## Ownership

Needs human confirmation：未配置 CODEOWNERS，扫描不能确定各模块负责人。
<!-- harness:generated:end -->

## Dependencies

- 桌面界面通过 Tauri command / IPC 使用 Rust 核心；command 取状态并委托查询/摄取，注册列表留在 crate 根（ADR 0002、0017）。
- 桌面 `src-tauri` 与 `server` 都通过 Cargo path dependency 依赖 `crates/pricing`、`crates/push-protocol`；两个共享 crate 不依赖应用。证据：四份 `Cargo.toml` 与共享 crate 根文档。
- 桌面内部类型归 `domain`，子模块全量 re-export；协议 crate 管传输格式，桌面端负责转换。远程服务不依赖桌面 crate（ADR 0017、0026）。
- `server/web` 通过 HTTP API 使用 `server`；响应类型在其 `src/api/types.ts` 对应服务端 `api.rs`。构建独立，服务端可静态托管网页产物（层清单「管理网页」）。
- 远程数据不回流到桌面统计；统计不感知来源原始格式；共享计价优先级只在 `crates/pricing` 维护（ADR 0001、0026）。
- 目录内更细的边界与例外见 `docs/agent-layers.md` 及其点名 ADR；本文不推断未核实的全仓 import 图。
