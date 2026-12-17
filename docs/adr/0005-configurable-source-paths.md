# 数据源扫描路径可配置

摄取路径此前直接写死在 `ingest.rs` 里（`home.join(".codex/sessions")` 之类），完全依赖各工具的默认安装位置。这在两类场景下会漏数据：

- 工具本身支持自定义数据目录（Codex 的 `CODEX_HOME`、Claude Code 的 `CLAUDE_CONFIG_DIR` 等），用户改过之后本工具扫不到；
- Claude Code 在部分安装方式（比如某些包管理器打包、非官方安装脚本）下把会话写到 XDG 目录 `~/.config/claude/projects`，而不是官方默认的 `~/.claude/projects`；写死单一路径的用户会“悄悄”丢失一部分数据且没有任何提示。

## 决定

每个 Source 的扫描根目录都可以用一个专属环境变量整体覆盖，命名尽量对齐 `ccusage` 等同类工具的既有约定（同时装了多个统计工具的用户可以复用同一份配置）：

| Source | 环境变量 | 默认路径 |
|---|---|---|
| Codex | `CODEX_HOME` | `~/.codex`（扫 `sessions/` 与 `archived_sessions/` 下 `*.jsonl` 与 `*.jsonl.zst`；同目录同名明文存在时跳过压缩件） |
| Claude Code | `CLAUDE_CONFIG_DIR` | `~/.claude` **和** `~/.config/claude`（都扫 `projects/`）。另在已存在时追加 Claude Desktop / Cowork 嵌套 `local-agent-mode-sessions/*/*/local_*/.claude/projects`（macOS `~/Library/Application Support/Claude[+ -3p]`、Linux `~/.config/Claude[+ -3p]`、Windows `%APPDATA%` / `%LOCALAPPDATA%` / MSIX `Packages/Claude_*`）。`CLAUDE_CONFIG_DIR` 只替换 Code 根，不关掉 Desktop 发现 |
| Pi | `PI_AGENT_DIR` | `~/.pi/agent/sessions` |
| OMP | `OMP_AGENT_DIR` | `~/.omp/agent/sessions` |
| OpenCode | `OPENCODE_DATA_DIR` | `~/.local/share/opencode`（扫 `opencode.db` 与 `opencode-*.db`；未设置时改用 `$XDG_DATA_HOME/opencode`。`OPENCODE_DB` 可把库文件换成别的名字或绝对路径并覆盖这一发现。库文件不存在时才读 `storage/session/<项目>/<id>.json` 及同级 `message/`、`part/`，库在时不再读这些旧文件） |
| Kimi | `KIMI_DATA_DIR` | `~/.kimi` 与 `~/.kimi-code`（都扫 `sessions/**/wire.jsonl`，旁路 `kimi.json`；新布局另读会话目录里的 `state.json`）。`KIMI_DATA_DIR` 整体替换这两个默认根，不另读 `KIMI_CODE_HOME` |
| dsh | `DSH_HOME` | `~/.dsh`（扫 `sessions/`） |
| Gemini | `GEMINI_DATA_DIR` | `~/.gemini/tmp` |
| Grok | `GROK_HOME` | `~/.grok`（扫 `sessions/`） |
| Qwen | `QWEN_DATA_DIR` | `~/.qwen`（扫 `projects/**/chats/*.jsonl` 的 `usageMetadata`，以及 `tmp/*/logs.json` 对话） |
| Factory/droid | `FACTORY_SESSIONS_DIR` | `~/.factory/sessions` |
| cursor-agent | `CURSOR_AGENT_USAGE_DIR` | token 包装默认 `~/.cursor-agent-usage`（可选）。会话与 IDE 共用 `~/.cursor/chats`、`~/.cursor/projects`，不由此变量改 |
| GitHub Copilot CLI | `COPILOT_HOME` | `~/.copilot`（扫 `session-state/`） |
| Hermes | `HERMES_HOME` | `~/.hermes`（扫 `state.db` 与 `profiles/*/state.db`；指向 `profiles/<name>` 时回到根） |
| Antigravity | `AGY_DATA_DIR` | `~/.gemini/antigravity-cli` **和** `~/.gemini/antigravity-ide`（都扫 `conversations/`） |
| Qoder | `QODER_CONFIG_DIR` | `~/.qoder`（扫 `projects/`） |
| Qoder CN | `QODERCN_CONFIG_DIR` | `~/.qoder-cn`（扫 `projects/`） |
| Cline | `CLINE_SESSION_DATA_DIR` | `~/.cline/data/sessions`（扫 `*.messages.json`） |
| WorkBuddy | `WORKBUDDY_CONFIG_DIR` | `~/.workbuddy` **和** `~/.workbuddy-ai`（都扫 `projects/`；桌面端 `WorkBuddy AI.app` 写在后者） |
| ZCode | `ZCODE_HOME` | `~/.zcode`（扫 `cli/db/db.sqlite`） |
| Alma | `ALMA_HOME` | Electron `userData`/`alma`：Linux `~/.config/alma`、macOS `~/Library/Application Support/alma`、Windows `%APPDATA%/alma`（扫 `chat_threads.db`；不是 `~/.local/share/alma`） |
| CodeBuddy | `CODEBUDDY_DIR` | `~/.codebuddy`（扫 `projects/`） |
| CodeBuddy IDE | `CODEBUDDY_IDE_DIR` | `CodeBuddyExtension/Data`（Linux `~/.config`、macOS Application Support、Windows `%APPDATA%` 与 `%LOCALAPPDATA%`；扫 `history/**/messages/*.json`） |
| Trae CLI | `TRAE_HOME` | `~/.trae`（扫 `cli/sessions/` 与 `cli/archived_sessions/` 下 `*.jsonl` 与 `*.jsonl.zst`） |
| Goose | `GOOSE_PATH_ROOT` | 覆盖时扫 `<root>/data/sessions/sessions.db`；默认扫 `~/.local/share/goose/sessions`、macOS Application Support、以及 Block 旧路径 |
| Roo Code | `ROO_TASKS_DIR` | 覆盖时直接扫该目录（应指向 `…/tasks`）；默认扫 VS Code / Insiders / VSCodium / Cursor / Windsurf / Trae 以及 vscode-server 的 `User/globalStorage/rooveterinaryinc.roo-cline/tasks` |
| Kilo Code | `KILO_TASKS_DIR` | 覆盖时直接扫该目录（应指向 `…/tasks`）；默认扫 VS Code / Insiders / VSCodium / Cursor / Windsurf / Trae 以及 vscode-server 的 `User/globalStorage/kilocode.kilo-code/tasks` |
| Amp | `AMP_DATA_DIR` | 覆盖时扫 `<root>/threads/*.json`；默认扫 `~/.local/share/amp/threads`、macOS Application Support、Windows AppData |
| Zed | `ZED_DATA_DIR` | 覆盖时扫 `<root>/threads/threads.db`；默认扫 `~/.local/share/zed/threads`、macOS `~/Library/Application Support/Zed/threads`、Windows `%LOCALAPPDATA%/Zed/threads` |
| Cherry Studio | `CHERRY_STUDIO_DATA_DIR` | 覆盖 Electron userData 根并扫 `cherrystudio.sqlite`；默认同时扫 `CherryStudio`（package.json `name`）与 `Cherry Studio`（productName）在 Linux `~/.config`、macOS Application Support、Windows `%APPDATA%` |
| OpenClaw | `OPENCLAW_STATE_DIR` | 覆盖状态根并扫 `<root>/agents/*/sessions`；默认 `~/.openclaw/agents` 与升级前的 `~/.clawdbot/agents` |
| Crush | `CRUSH_GLOBAL_DATA` | 覆盖全局数据目录（内含 `projects.json`）；默认扫 `~/.local/share/crush` 与 Windows `%LOCALAPPDATA%/crush`。发现各项目 `{data_dir}/crush.db`，不遍历家目录下的 `.crush` |
| Aider | `AIDER_ANALYTICS_LOG` | 只读 `--analytics-log` 落盘的 JSONL。默认认 `~/.aider/analytics.jsonl`；覆盖可以是该文件或目录。不读、不写 `.aider.conf.yml` |
| Warp | `WARP_HOME` | 指向含 `warp.sqlite` 的目录或该文件本身。默认扫 Linux `~/.local/state/warp-terminal`、macOS Group Container Stable/Preview、Windows `%LOCALAPPDATA%/warp/Warp/data` |
| Windsurf | `WINDSURF_ACP_HOME` | 指向 `User/acp-events` 目录。默认扫 Linux/macOS/Windows 的 Devin 与 Windsurf 客户端路径 |
| Cline IDE | `CLINE_IDE_TASKS_DIR` | 覆盖时直接扫该目录（应指向 `…/tasks`）；默认扫 VS Code / Insiders / VSCodium / Cursor / Windsurf / Trae 以及 vscode-server 的 `User/globalStorage/saoudrizwan.claude-dev/tasks`（与 Cline CLI 不是同一来源） |
| Continue | `CONTINUE_GLOBAL_DIR` | 覆盖时扫 `<root>/sessions/*.json`（跳过索引 `sessions.json`）；默认 `~/.continue/sessions` |
| GitHub Copilot Chat | `COPILOT_CHAT_DIR` | 覆盖时替换扫描目录；默认扫 VS Code 家族 `emptyWindowChatSessions` 与已存在的 `workspaceStorage/*/chatSessions`（与 Copilot CLI 不是同一来源） |
| Kiro | `KIRO_HOME` | 覆盖时扫 `<root>/sessions/`（CLI 会话在 `cli/*.json` / `*.jsonl`）；默认 `~/.kiro/sessions` |

环境变量的值可以是逗号分隔的多个绝对路径，会全部扫描并合并到同一次摄取/对账里（不是相互独立的多份缓存）。覆盖是整体替换默认值，不是追加；默认的多路径（Claude Code 的 XDG 双路径、Antigravity 的 CLI/IDE 双路径、Kimi 的 `~/.kimi` 与 `~/.kimi-code`）在显式设置对应环境变量后也不再自动附加。

路径拼接规则和默认值保持一致：环境变量给的是「根目录」，内部仍然按各 Source 原来的规则拼接子路径（例如 `CODEX_HOME=/x` 实际扫 `/x/sessions` 和 `/x/archived_sessions`）。设置页填的仍是这个根，不把 `archived_sessions` 当成另一个默认根。

设置页的来源健康表始终展示当前实际生效的扫描路径（`root_path`，多个路径用「, 」连接），覆盖后这里会如实反映，不需要用户去猜路径拼接结果对不对。

设置页「扫描路径」可以为每个 Source 填写绝对根目录，语义与环境变量相同（整体替换、逗号分隔、再按原规则拼接叶子路径）。优先级：设置页覆盖 > 环境变量 > 默认路径。从 Dock / Finder 打开时读不到用户 shell 里 export 的值，这是漏数的真实原因；环境变量仍保留给终端启动和脚本，设置页用来给 GUI 一份绝对路径。

Windows 在未覆盖默认路径时，先用短超时查询当前正在运行的 WSL 发行版（结果缓存 30 秒），只对运行中的发行版只读扫描 `\\wsl.localhost` 与 `\\wsl$` 下的 `/home/<user>`，把同一套默认相对路径（`.claude/projects`、`.codex/sessions`、`Cursor` 会话 `.cursor/projects` 等）再扫一遍。查询失败、超时、未安装 WSL，或 UNC 枚举失败时不扫描、不唤醒已停机发行版。设置页/环境变量覆盖某一来源后，该来源不再附加 WSL 家目录（OpenCode 仅设置 `OPENCODE_DB` 时同样抑制 WSL 回退；`CURSOR_AGENT_USAGE_DIR` 只影响包装目录，不影响跨 WSL 的 `~/.cursor/{chats,projects}`）。非 Windows 平台不生效。

## Consequences

- 全部 39 个 Usage Source 的默认根、覆盖叶子（含 Codex / Trae 的配对归档目录、Goose 的覆盖与默认差异）、动态磁盘发现（Claude Desktop / Cowork、OpenCode 库文件、Hermes profiles、Crush `projects.json`、Copilot Chat 已存在的 `workspaceStorage/*/chatSessions`）与展示规则集中在 `scan_paths::SOURCE_PATH_SPECS` 声明式规格表，不再分散在各适配器的闭包里，设置页也不再用哨兵路径或倒推剥离叶子。新增来源只加规格行，不递增全局适配器版本。
- 路径解析统一由不可变快照 `scan_paths::ScanEnv` 驱动：单次捕获主家目录、缓存一次的 WSL 额外家目录、设置页覆盖与环境变量覆盖，向用量摄取、来源诊断、设置页扫描路径面板、对话记录目录与白名单信任根、Cursor 会话摄取与 stale 检测、以及官方额度默认客户端配置根（Claude / Codex / Grok / OpenCode 与 Claude statusline hook）提供一致投影。测试直接构造 `ScanEnv`，不触碰进程级环境变量，避免并行测试互相污染。
- 环境变量只在应用启动/摄取时读取一次性生效；桌面 App 从 Dock/Finder 打开时，用户 shell 里的 export 经常读不到。设置页把绝对路径写进 `scan_paths.json`，不依赖进程环境。
- 多目录合并进同一次对账意味着两个目录中的任意一个文件消失都会被检测到并处理（依据 ADR 0004 归档，不物理删除）；目录之间没有优先级或去重语义，如果用户配置了实际指向同一份数据的重复路径，会重复计入统计。
