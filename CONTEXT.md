# 码表 (Mabiao)

一个在本机运行的图形界面工具，扫描各类 AI 编程 CLI 工具留在本地的会话数据，聚合并展示 token 消耗（及可选费用）的明细。

## Language

**消耗记录 (Usage Record)**：
统一的标准化用量条目，是所有工具数据归一化后的通用模型。至少包含：时间、来源工具、模型、provider、原始工作目录与工作树归并后的规范主仓库路径、会话 ID（及原始文件定位）、各口径 token（输入/输出/缓存/推理/总量）、可选加速档位、可选费用与可选响应耗时估算。不含会话正文。桌面端聚合与筛选按规范主仓库归并（仅折叠 linked git worktree，不合并普通子目录），原始工作目录保留供读盘、恢复命令与推送使用，见 ADR 0035。
_Avoid_: 日志、log、message（这些是原始数据，不是归一后的记录）

**来源 (Source)**：
一个被统计的 AI 工具。Usage Source 权威名单是 **`domain::Source::ALL`（当前 39 个）**：codex、claude、pi、omp、dsh、opencode、kimi、gemini、grok、qwen、factory、cursor_agent、copilot、hermes、agy、qoder、qoder_cn、cline、workbuddy、zcode、alma、codebuddy、codebuddy_ide、trae、goose、roo、kilo、amp、zed、cherry、openclaw、crush、aider、warp、windsurf、cline_ide、continue_dev、copilot_chat、kiro。每个 Source 有各自的本地存储格式与字段命名。Cursor（代码量/账号/会话）**不是** Source 变体。
_Avoid_: 工具、tool、渠道

**品牌 (Brand)**：
一个 AI 产品。来源 (Source) 和官方额度的内置提供方可以属于同一个品牌，共用图标和配色。权威名单是 `domain::Brand::ALL`（当前 35 个），字符串 ID 为 claude、codex、grok、gemini、kimi、qwen、copilot、opencode、factory、pi、omp、dsh、cursor、hermes、agy、qoder、cline、workbuddy、zcode、alma、codebuddy、trae、goose、roo、kilo、amp、zed、cherry、openclaw、crush、aider、warp、windsurf、continue、kiro。归属由 `Source::brand()` 与 `OfficialQuotaProvider::brand()` 穷举登记：`qoder_cn` 属于 Qoder，`cursor_agent` 属于 Cursor，`codebuddy_ide` 属于 CodeBuddy，`cline_ide` 属于 Cline，`copilot_chat` 属于 Copilot；额度里的 droid 属于 factory、antigravity 属于 agy、cursor 属于 cursor，devin 没有品牌。生产 Rust（`domain::Brand`）保持纯领域枚举，不含 SVG 或 CSS；共享品牌图形（矢量路径与唯一源目录 `src-tauri/assets/source-icons/` 编码的 data URI）和确定性图表色由测试专用生成器 `src-tauri/src/tests/display_identity/` 双端生成到桌面端 `src/generated/` 与管理网页 `server/web/src/generated/`，不编进发布产物。桌面端徽章 CSS 配色 class 留在前端，有独立色板的品牌显式配置，其余统一回落 `tone-other`。重名 slug 的品牌以来源为准。见 ADR 0028。
_Avoid_: 来源 (Source)、官方额度提供方、在生产 Rust 里塞 SVG 或 CSS、在管理网页手写重复映射或复制二进制图标

**适配器 (Adapter)**：
把某个 Source 的原始存储格式解析、归一化成「消耗记录」的模块。新增一个来源要登记适配器表并写一个 Adapter，给 `Source` 补显示名、品牌和恢复命令（以及 `CONVERSATION_ADAPTERS` 的 `has_conversation_body`），新品牌在 `tests/display_identity/marks.rs` 补图形，再运行一次展示身份快照生成器同时更新桌面端与管理网页。属于已有品牌时，前端只改额度模块的手排名单；新品牌默认沿用桌面端 `tone-other` 与确定性图表色，需要专属桌面色板时再补 CSS。统计逻辑不感知原始格式。见 ADR 0001、0028。对话记录不走这张表，见「对话记录适配器」。
_Avoid_: parser、解析器、插件；不要用它指对话正文/事件的解析模块

**Token 口径 (Token Dimension)**：
token 的分类计量：输入 (input)、输出 (output)、缓存读 (cache read)、缓存写/创建 (cache creation)、推理 (reasoning)、总量 (total)。不同工具暴露的口径不完全一致。
_Avoid_: token 类型

**加速档位 (Service Tier)**：
消耗记录上的规范化服务档位。空串是标准档，否则只保留 `priority`、`fast`、`ultrafast`、`flex`。Codex 读用量对象的 `service_tier`，Claude Code 读 `usage.speed` 里的 `fast`；未知值记成空串。没有来源自带费用时按模型、provider 和档位查价，`fast` 没有自己的单价时用 `priority`。仍然没有则按标准价估算，并标明加速档位未命中溢价单价，不写死倍率。加速溢价只在命中档位单价且高于标准价时为正；`flex` 更低时不是负溢价，也不从自带费用里扣。见 ADR 0036。
_Avoid_: 模型名称后缀（如独立模型 `grok-3-fast`）、把未知档位当成另一种费率、把弹性折价记成负溢价、从 `native_cost` 里扣溢价、把 `service_tier` 放进推送指纹

**响应耗时估算 (Response Timing Estimate)**：
单条消耗记录上的首字响应时间与输出速度近似值。多数来源由本机会话时间戳推算。agy 直接读来源自记的首字等待与流式时长。Grok 的用量按轮记录，首字取首个模型调用的等待，速度按扣除各次首字等待的模型总耗时估算。缺少对应证据的指标留空。见 ADR 0031。
_Avoid_: 网络实测延迟、网关 TTFT、把单点整轮总耗时冒充首字响应时间

**只读命令行 (Read-only CLI)**：
`mabiao` 的 quota、stats、search、export 与 `mabiao mcp`。只读打开本机 sqlite，不监听端口，不读额度密钥或远程登录凭证。MCP 默认不含会话正文。推送仍是唯一把本机数据送出的通道。见 ADR 0034。
_Avoid_: 本地网关、OTLP、把 MCP 当成出站通道

**代码量 (Code Volume)**：
Cursor `~/.cursor/ai-tracking/ai-code-tracking.db` 表 `scored_commits` 记录的提交行数：新增/删除/净增、Composer、Tab、人工，以及按天、按分支、提交明细。与 token 无关，是独立维度，**不写 sqlite 缓存**。AI 占比 = Composer 新增 ÷ 新增行，Tab 单独展示、不计入该百分比。面板可附带跨维度 ROI 提示（`total_cost` = 全来源累计费用；`cost_per_thousand_ai_lines` = 该费用 ÷ Composer 行数），**不是** token KPI。
_Avoid_: 用量、消耗（避免与 token 混淆）；不要把 hash 条数当成行数；不要并进报告的 token 总数；不要把非 Cursor 来源的 Git 提交启发式关联并进本词条（见「会话产出归因」）

**会话产出归因 (Session Commit Attribution)**：
按会话工作目录只读扫描本地 `.git` 提交历史，按会话时间窗与工具触达文件路径关联出的提交与增删行估算，用于跨来源观察会话代码产出。独立于消耗记录与 Cursor 代码量，**不写 sqlite 缓存、不随推送上传**，不并入本机 token KPI 或报告七个槽位。展示时标明启发式关联估算。
_Avoid_: 代码量（特指 Cursor `scored_commits` 原生库）、实测 AI 生成行数、并入消耗记录或报告总数

**Cursor 账号用量 (Cursor Account Usage)**：
从 Cursor 云端仪表盘拉回的账号级 token 事件，含全部设备与全时段，self-serve 计划下仅有 token、没有费用。独立于本机消耗记录与代码量，不并入本机 token 总量、不进 `UsageRecord` / `Source` / 5 小时计费窗。凭证只有一个来源：本机 Cursor 客户端写在 globalStorage `state.vscdb` 里的登录态（Cursor 自己续期），没有手动粘贴通路、也不落钥匙串；缓存可在设置页独立清空，不参与本机文件对账。默选手动刷新，不跟本机会话的 1/5/10 分钟定时器；要定时联网须在设置 Cursor 页打开独立开关（**前端** `localStorage` + 10 分钟 interval，不是 Rust 摄取定时器）。界面可翻看已缓存的单条事件（分页），对不上本机会话。概览页单独展示缓存摘要（跟随当前时间/模型筛选），仍不并入本机 token KPI。例外：概览「7 天滚动用量」、来源统计、使用统计、项目统计可挂 Cursor 账号用量，费用按用户价目、缺价时用 LiteLLM 快照按模型估算；来源统计不把该行并进页顶本机效率卡片，使用统计按时间桶叠加进趋势，项目统计单独成一行（账号用量无 cwd）。
_Avoid_: 把它叫成本机用量、消耗记录，或与代码量混称；不要把它并进本机 token KPI、5 小时窗或报告的 token 总数

**Cursor 会话 (Cursor Session)**：
从本机 `~/.cursor/projects/*/agent-transcripts` jsonl 解析的跨会话行为统计（会话数、轮次、工具调用、失败率、提问数、工具分类等）。`subagents/` 子代理并入父会话，不单独计数。并从 `~/.cursor/ai-tracking/ai-code-tracking.db` 的 `ai_code_hashes` enrich 模型/文件/时间/source/扩展名。Cursor IDE Agent 与 `cursor-agent` CLI 写同一套 transcript 目录；`~/.cursor/chats/.../store.db` 仅供 cursor-agent **UsageRecord**，不进 `cursor_sessions`。独立仪表盘只展示聚合，不含对话正文，不进总览 token KPI。单条会话的正文、工具事件、用量、读写路径与 hash 文件走对话记录。工作时间线按 `first_seen_at` / `last_seen_at` 把本机会话铺成当天片段，不进消耗记录、不贡献本机 token KPI。
_Avoid_: 与消耗记录、对话记录、代码量混称；不要把 `~/.cursor-agent-usage` 当成官方会话目录；不要把子代理 jsonl 当成独立会话；不要把账号用量或代码量画进工作时间线

**对话记录 (Conversation Record)**：
本机会话目录：索引元数据，详情按页读事件索引（正文在 `conversation_events`，ADR 0011；Codex / Trae / pi / omp 能按行重建的正文只存源文件位置，ADR 0025）。目录在后台逐来源同步，会话行可先于事件更新：需整份重建的会话标「待补建」，补建前详情走整份解析、搜索命中上一代正文（ADR 0027）。目录搜索可命中标题与已索引正文（FTS 派生缓存，采用 `unicode61` 与 CJK 2-gram / camelCase / URL 解码词元预处理以支持双字中文检索，不进备份、不上传，见 ADR 0014、0038）。Claude Code 会话按消息 uuid 链归族：纯前缀副本折叠进更长的那条（不单列），从同一 `parentUuid` 分叉出去的是「分支」（branch），与子代理（subagent）分开计数和导航；系统提醒、`isMeta`、命令输出等带事件级证据的非人类提示在事件上标 `prompt_origin`（`entrypoint` 只表示接入通道，不作依据），不当标题或首条提问。**已适配 39 个 Usage Source，与 `Source::ALL` 全覆盖**（`conversation::CONVERSATION_ADAPTERS`）：codex、claude、cursor_agent、dsh、factory、kimi、grok、pi、omp、gemini、opencode、qwen、copilot、qoder、qoder_cn、cline、workbuddy、zcode、alma、codebuddy、codebuddy_ide、trae、goose、hermes、agy、roo、kilo、amp、zed、cherry、openclaw、crush、aider、warp、windsurf、cline_ide、continue_dev、copilot_chat、kiro。Goose 读 `sessions.db` 的 `sessions` + `messages`（`session_type = hidden` 不进目录，`subagent` 不算顶层）。Roo Code 读 VS Code 系 `globalStorage/rooveterinaryinc.roo-cline/tasks/<id>/api_conversation_history.json`（`ui_messages.json` 只进消耗记录）。Kilo Code 读 VS Code 系 `globalStorage/kilocode.kilo-code/tasks/<id>/api_conversation_history.json`（`ui_messages.json` 只进消耗记录）。Amp 读 `threads/*.json` 的 `messages`（text / thinking / tool_use / tool_result；当前 CLI 以云端为准，本机文件来自仍落盘的本地优先版本或 `amp threads export`）。Zed 读 `threads.db` 的 zstd/json 线程 blob（`parent_id` 非空不算顶层）。Cherry Studio 读 `cherrystudio.sqlite` 的 `topic` + `message`（`role = root` 与 `deleted_at` 非空不进目录）。OpenClaw 读 `agents/*/sessions/*.jsonl`（含 `.reset` / `.deleted` 归档；checkpoint / bak / trajectory 不进目录）。Crush 读 `projects.json` 指向的各项目 `crush.db`（`parent_session_id` 非空的子会话不进目录）。Aider 只读用户用 `--analytics-log` 主动打开的 JSONL，没有会话正文，目录为空。Warp 读 `warp.sqlite` 的 `agent_conversations`，本机不存助手回复，对话目录为空。Windsurf / Devin Desktop 读 `User/acp-events/*.ndjson` 的 `usage_update`，没有完整会话正文，对话目录为空。Cline IDE 读 VS Code 系 `globalStorage/saoudrizwan.claude-dev/tasks/<id>/api_conversation_history.json`（`ui_messages.json` 只进消耗记录）。Continue 读 `~/.continue/sessions/*.json`（跳过 `sessions.json`）。GitHub Copilot Chat 读 VS Code 家族 `emptyWindowChatSessions` 与已存在的 `workspaceStorage/*/chatSessions`。Kiro 读 `~/.kiro/sessions/cli/<id>.jsonl`（侧车 json 提供标题与 token）。这四个来源首次索引，不递增 `CONVERSATION_ADAPTER_VERSION`。CodeBuddy IDE 读 `CodeBuddyExtension/Data/**/history/**/messages/*.json` 的累计 `statsSnapshot`（`credit` 是积分不是 USD）。Hermes 读 `state.db` 的 `sessions` + `messages`（`active = 0` 的回退消息不收，有 `parent_session_id` 的不算顶层）。agy 一个 `conversations/<id>.db` 一场会话，只解析用户输入、规划器回复、思考与工具调用；工具执行步骤的结果字段没摸清，不解析，有工具调用时声明缺 `tool_result`。两者的库都跑 WAL，修订号只算主文件与 `-wal`、不算 `-shm`（只读打开会刷新它）。Cursor Agent 与其它来源共用同一目录；Cursor 单条行为聚合挂在对话详情上，不另开一份正文索引。Cursor / Grok 对话详情可挂「上下文清单」三层证据：`injected`（会话首轮真实注入；Cursor 读 `~/.cursor/chats/<hash>/<session>/store.db`：blobs 按内容 sha256 寻址，root blob 的 repeated bytes 字段 1 还原有序消息，取下标 1 的 user 消息按 skills / workspace rules / user rules / 动态工具命名空间 / 环境信息 / 子代理类型分段计量，MCP 只计工具名列表、不含 schema，差额以「未识别 N 字符」入账，注入正文不落库；Grok 读 `prompt_context.json` 的 `agents_md_files[]`，按 `file_path` 生成指令条目，`load_mode=always`，体积以字符数为权威值；并读 `events.jsonl` 的 MCP 配置解析 / 连接成功 / 连接失败 / 初始化完成，生成 injected MCP 条目，`injection_status` 为 connected / failed / auth_required / disabled。连上的按工具名列表字符数计量；连上但零调用标红为噪音；未连上的不占 token、不吃红标。噪音差集（injected 减 observed）只对 skill 与 MCP 生效）、`observed`（本会话事件里真实出现的工具 / 系统状态 / skill 引用，含 Cursor `Skill` 工具的 `input.skill`；合成的 `transcript_missing` 不算已观测）与 `on_disk_possible`（磁盘上真实存在且产品口径已确认会加载的指令，标「可能生效 / 磁盘存在」）。Cursor 按会话 `project` 对照项目与用户级指令 / rules / skills / MCP，单独一档列入 `~/.cursor/skills-cursor`（编辑器内置，计入体积、不吃噪音红标）；Grok 扫用户级 `~/.grok` 官方 Project Rules（候选指令文件与 `rules/*.md`）、`~/.grok/skills/`（及 `[skills] paths`，受 `ignore` / `disabled` 约束），以及四条 MCP 加载链（`config.toml` 用户级与 cwd→git root 的 repo 级、最深优先；`~/.claude.json`；用户级与项目级 `.cursor/mcp.json`；项目根 `.mcp.json`），合并优先级 config.toml > Claude > Cursor > `.mcp.json`，并跟随 `[compat.claude]` / `[compat.cursor]` 的 `skills` / `mcps` 开关。不扫项目根 `AGENTS.md`、`.cursor/rules`。Grok 的 `injected` 层可读会话目录注入快照；`injected` 层可表述为已注入，`on_disk_possible` 层仍然不得。Cursor 无注入快照时明确降级为按当前磁盘重建；磁盘项 mtime 晚于会话时标注会话后已改动；`requestContextCompleteness` 仅在含 false 时点名；Cursor 体积标估算。摄取时把度量结果（条目名、字符数、load_mode、injection_status、失败原因类型、工具数量）写入派生缓存，正文 / 用户规则全文 / 指令全文 / MCP 错误全文不落库、不进备份；Cursor 快照被清理后仍可显示缓存度量并标明来自缓存。缓存可删后从仍在的源文件重建，不装不可再生数据。Claude Code、Codex、OpenCode 没有首轮注入快照时 `injected` 留空，并写明该来源未落盘首轮注入快照，磁盘扫描只进可能生效。对话记录页可切到会话体检，按当前筛选检查工具死循环、缓存命中骤降、高推理零改动、跨会话上下文噪音与参数调优回放。
_Avoid_: 消耗记录、Cursor 会话仪表盘；不要把正文送进备份；正文只在用户显式推送时离开本机（见「推送」），其它任何路径都不上传；不要把 on_disk_possible 说成已注入（injected 层可以）；不要在无注入快照时把磁盘重建装成已注入；Cursor 体积必须标估算；不要把规则/指令/MCP 错误全文写入缓存或备份；不要把缓存度量装成现场快照

**会话体检 (Session Checkup)**：
对话记录页里的可切换子视图，不是侧栏入口。跟随当前目录筛选，用四条确定性规则列出工具死循环或连续报错、缓存命中骤降、高推理零改动、跨会话上下文噪音（含白装汇总），点一条打开对应会话并定位事件或上下文条目；并包含按需加载的「参数调优回放」独立分区。
_Avoid_: 洞察

**参数调优回放 (Parameter Tuning Replay)**：
对话记录页会话体检里的按需分区，不是第五条体检规则。跟随当前目录筛选，用本机消耗记录和已索引压缩事件做确定性反事实：Prompt Cache 时长（5 分钟 vs 1 小时，主会话与子代理分开，只覆盖 Claude Code、Qoder、Qoder CN）和自动压缩阈值（按来源与模型）。缓存写权重读共享计价库，对不上就标明 1.25× / 2.0× 回落；输入上限只读价目快照的 `max_input_tokens`。有效调用少于 50 次、或节省低于 3% 时不建议改参数。不改预汇总，不调用模型，不改外部 CLI 配置。
_Avoid_: 会话体检的四条规则、洞察、自动改配置

**会话流转 (Session Carry)**：
从一条既有对话记录出发、在另一目标 AI 工具的受信任会话目录中原子新建一条新会话以继续工作，源会话保持严格只读。转换出的历史消息不携带思考块或厂商加密签名，以 `<synthetic>` 与零计费 token 落盘，避免重复计入消耗记录或触发未定价告警；经受控用户文件入口执行（见 ADR 0010、0037）。
_Avoid_: 同步、会话迁移（后者指同工具更换项目目录）、复制原文件

**会话回收站 (Session Trash)**：
码表应用数据目录下用于暂存用户显式清理的纯文件会话与恢复清单的隔离目录，仅提供恢复与在文件管理器中打开目录，码表不执行永久删除（`rm`）。移入回收站的会话按 ADR 0004 保留历史消耗记录，恢复后由摄取对账自动避免双计；第三方运行中数据库维持只读、不进回收站（见 ADR 0010、0037）。
_Avoid_: 永久删除、清空缓存、归档（归档指源文件在外部消失后的记录保留态）

**推送 (Push)**：
用户在对话记录页发起、把选定时间区间（可按来源筛）内的数据单向送到远程服务的动作，用于团队按人复盘与管理。默认手动；成员可自行打开每日自动推送（默认关），并可用项目路径前缀让自动推送跳过这些项目的会话和消耗记录（手动推送不跳过）。一次推送带：与区间有重叠的对话记录（整场，不切开；含语义事件正文与上下文清单，`injected` 层带注入原文、`on_disk_possible` 层只带条目与体积）、`occurred_at` 落在区间内的消耗记录（带推送当时本机算出的费用快照与定价来源，可另带解码耗时和去掉凭据的 git remote）。正文推送前按内置规则打码常见密钥、数据库连接串和主流令牌，成员可以再存一条自定义正则。Cursor 账号用量、官方额度、代码量、全局指令不推。数据归属发起推送的远程账号与设备。这是码表唯一把本机数据往外送的通道；其它联网维度（Cursor 账号用量、官方额度）都只拉不推。见 `docs/adr/0026-push-to-remote-server.md`。
_Avoid_: 同步（暗示双向）、备份（备份是给人拷走的本机文件，不带正文）、导出（导出是单会话写本机文件）、上传

**远程服务 (Remote Server)**：
接收推送、按远程账号隔离存储并供团队复盘的服务端，代码与桌面端同仓。一个部署对应一个团队。自带网页做按人 / 项目 / 来源 / 模型 / 接口的分析，可切换小时、天、周、月，并给出模型与接口的首字、解码和输出速度均值、P50、P95，以及跨团队上下文噪音（注入后未调用的 MCP / Skill，和磁盘上未使用的白装）。**全部会话**页按中英文关键词、来源和模型检索已推送会话，详情以 Markdown 渲染且不执行原文里的 HTML。管理员可设团队或单个项目的月度预算，并把飞书、企业微信、钉钉、Slack 的群机器人指到公网地址；告警只含聚合费用、Token 和 `#/overview` 或 `#/project/{id}`。以及按已推送会话起止铺开的**工作时间线**（不发明未推送的 Cursor 本机会话，不画账号用量或代码量）。跨人比较费用用**团队价目**按与本机相同的优先级统一重算，成员推上来的本机费用快照只作对照。同一仓库在不同成员机器上路径不同，优先按 git remote 归并成同一项目。不是来源 (Source)，也不是摄取缓存：桌面端不从它读回数据参与本机统计。
_Avoid_: 云端（会和 Cursor 云端账号用量混淆）、后台、同步服务器

**团队价目 (Team Price Table)**：
远程服务上由管理员维护的 model（+ provider）单价，加上内置 LiteLLM 快照兜底，用于**统一费用**：服务端对每条已入库消耗记录按与桌面端相同的优先级（来源自带 > 团队价目精确匹配 > model 兜底 / 快照 > 未定价）重算，跨人对比费用看它。单价含 1 小时缓存创建和超过 20 万 token 的阶梯价，算法与 `crates/pricing` 相同。成员推上来的本机费用快照与定价来源原样保留、并列返回，只作对照。团队价目变更、删除和价目快照刷新后，在同一把排他锁里重算已入库记录。与桌面端的用户价目互不影响。网页按每百万 token 填写。
_Avoid_: 价格表（单说会和桌面端用户价目混淆）、统一定价

**远程账号 (Remote Account)**：
远程服务上的登录身份，推送的数据按它归属。两档角色：**管理员**看全体成员数据（含对话正文）、管账号、维护团队价目；**成员**只看、只删自己推的数据。没有自助注册，账号由管理员创建。与 Cursor 账号、官方额度里的各家账号、自定义提供商无关。
_Avoid_: 账号（单说会和 Cursor 账号用量、官方额度撞名）、用户、Cursor 账号

**服务密钥 (Service API Key)**：
远程服务上由管理员签发、仅供外部看板或脚本只读拉取团队聚合统计与行为汇总的受限凭证。不可用于推送数据、管理写操作或读取任何会话正文详情。与远程账号的交互式登录令牌分开管理。
_Avoid_: 登录 token、模型 API Key、管理员密钥

**对话记录适配器 (Conversation Adapter)**：
把某个 Source 的原始会话文件解析成对话记录（目录行与语义事件）的模块。与把同一来源变成消耗记录的适配器是两回事：各一张表，互不替代。
_Avoid_: parser、解析器、插件；不要省略「对话记录」只叫适配器（那条特指消耗记录）

**官方额度 (Official Quota)**：
账号级订阅限额（已用百分比、重置时间，以及按连续两次官方快照估计的撞线时间）。成员由两部分构成：内置九家账号（Claude / Codex / Cursor / Grok / Droid / Antigravity / OpenCode / Copilot / Devin）与用户自行登记的**自定义提供商**。**注意**：Usage Source `opencode` 与本维度的 OpenCode **官方额度**是不同通道。独立于消耗记录、本机 5 小时/7 天估计窗、Cursor 账号用量与代码量，不并入本机 token KPI。每行可带套餐名（接口原值经 `display_plan_label` 归一）。新鲜度分 official / stale / unavailable；取数失败保留上次正确缓存；连续失败进入退避冷却。本机无凭证且无历史缓存的账号列入 `undetected[]`。零配置取数仍只读各客户端本机已有的登录态，不要求用户粘贴：Claude 首选本机 OAuth 调 `/api/oauth/usage`，失败再回落 statusline 捕获；Codex 首选本机 `auth.json` 调 ChatGPT usage 接口，失败再回落 `codex app-server`；Cursor 读 globalStorage `state.vscdb`（客户端 3.31+ 走 `cursor-safe-storage:v1:` 加密时，默认本机路径回落到 `cursor-agent` 钥匙串 `cursor-access-token` 与 `~/.cursor/auth.json`）；Grok 读 `~/.grok/auth.json`；Antigravity 先读 macOS 钥匙串再回落客户端本机状态；Droid 先读登录钥匙串再回落 keyfile 与 `auth.json`。其余内置账号的凭证探测见 `docs/probe/official-quota.md`。**额度账号 (Quota Account)** 是这一维里可单独开关、可改名的一条登录，标识形如 `acct:<slug>:<hex>`。来源有三种：导入凭证快照（读取当前本机登录、选择已有凭证文件或粘贴凭证 JSON / 令牌）、隔离目录、应用内授权。客户端文件、钥匙串条目和第三方数据库在取数与导入路径保持只读；用户显式点击「设为当前 / 切换 CLI / 切换 AGY」时，仅纯 JSON CLI 凭证（Codex / Claude / Grok / OpenCode / Cursor CLI）经 ADR 0010（0600 备份 + 原子写）原地切换、或 macOS 上切换 AGY `gemini`/`antigravity` 钥匙串条目，并自动抓拍未纳管的原登录态，IDE 平台 `state.vscdb` 始终只读、改用隔离目录 `--user-data-dir` 启动多开。应用内授权支持 Codex PKCE、Copilot 设备码与 Antigravity Google 浏览器 OAuth（运行时扫描本机安装，仓库不存放 `client_secret`），凭证统一只写应用密钥文件 `quota_account_secrets.json`，不进备份、不进推送；仓库不存放 client_secret。见 ADR 0029。托盘每 5 分钟 / 刷新时会 `sync_official_quota` 联网取数（受退避约束）。调试 CLI：`cargo run --bin quota`。预计撞线只由官方前后两拍的百分比差计算，文案写成估计，不和官方进度条混成一根，也不用本机 5 小时燃烧去填官方百分比。具备 `resets_at` 与 `window_seconds` 的内置固定窗口可在卡片上另附独立派生估值行（按当前窗口内本机同品牌消耗 ÷ 已用百分比反推整窗吞吐与等效 API 标价，须 `used_percent >= 5%` 且显式标注「仅基于本机调用估算，多设备共用偏低」；同品牌启用多个账号或 Cursor 时隐藏；上期有效估值仅在联网刷新写库时持久化，不进本机 KPI、报告或托盘）。
_Avoid_: 把它叫成本机计费窗、消耗记录，或与本机 5 小时/7 天估计混成同一根进度条；不要并进报告的 token 总数

**自定义提供商 (Custom Quota Provider)**：
用户在设置页自行登记的、按内置预设类型取数的账号级额度来源（第三方 API 中转站、聚合服务）。属于「官方额度」维度，与消耗记录、本机 5 小时/7 天估计窗、Cursor 账号用量、代码量互不相干，不进本机 token KPI。标识随机生成、带 `custom:` 前缀，与内置账号永不冲突；名称是纯展示标签，改名不改标识，额度缓存与告警去重记录跟着标识走。配置与密钥分两份文件存，密钥不进备份。每条有启用开关：关掉就不取数、不占首页与托盘、不参与额度告警，名称 / 类型 / 地址 / 密钥都留着；自定义提供商不进首页「配置显示」。取数只走内置预设类型的解析器，只打计费/余额接口。已实现全部 12 档：OpenAI 兼容计费、其别名 NewAPI / OneAPI、OpenRouter（已用 / 上限）、LiteLLM Proxy、Kimi Code、MiniMax Coding Plan、GLM / Z.ai Coding Plan、Command Code、火山方舟（AccessKey ID + Secret Access Key），以及 DeepSeek、硅基流动、Moonshot 三家纯余额。纯余额窗口带剩余金额和币种，不画进度条；`kind == balance` 的窗口不参与托盘「最紧一档」。可选低余额阈值：余额跌破时提醒一次，充回去再超过阈值后重新武装。见 `docs/adr/0012-custom-quota-providers.md`、`docs/adr/0013-custom-quota-implemented-presets.md`、`docs/adr/0033-pure-balance-quota-windows.md`。
_Avoid_: 中转站、渠道、来源 (Source)（后者特指有本地会话数据的 AI 工具）

**LiteLLM Proxy**：
用户自建 LiteLLM Proxy 网关上那把 virtual key 的预算窗口，属于官方额度维度的自定义提供商预设。
_Avoid_: 把它和「LiteLLM 价目快照」当成同一个东西。价目快照属于费用维度，是社区维护的公开模型单价、作为费用推导的兜底层。两者语义无关。用户会在设置页的「额度」页和「费用」页各看到一个 LiteLLM。

**LiteLLM 价目快照 (LiteLLM Price Snapshot)**：
社区维护的公开模型单价，属于费用维度，作为来源自带费用、用户价目之后的费用推导兜底层。界面与代码里也常简称「LiteLLM 快照」。快照条目另带只读的 `max_input_tokens`（输入上下文上限），供会话上下文水位使用；没有该字段时上限为空。用户价目可以把自定义模型用 `alias_of` 映射到标准模型：别名只在自身 provider 内命中消耗记录，目标按合并后价目里 provider 为空的条目查找（用户覆盖优先于快照），并继承目标的基础单价、超过 20 万 token 的阶梯价、1 小时缓存写和加速档位费率；快照刷新后别名跟着新单价走。超过 8 跳、成环或目标不存在时是未定价，不算成 $0。
_Avoid_: 把它和「LiteLLM Proxy」当成同一个东西。LiteLLM Proxy 属于官方额度维度，是用户自建网关上那把 virtual key 的预算窗口。两者语义无关。不要把可能表示输出上限的 `max_tokens` 混充输入上下文上限。不要把别名当成另一套单价，也不要在目标缺失时当成免费。

**工作时间线 (Work Timeline)**：
单日会话区间铺开。消耗记录按 `occurred_at` 聚成横条；Cursor 本机会话按起止时间并入同一天，不把账号用量或代码量画上去。Token 与对话轮次仍只统计当天消耗记录。远程服务只读网页用同一套说法，但只铺已推送会话的起止（没有未推的 Cursor 本机会话可并入）。
_Avoid_: 把它当成又一份 token KPI，或把 Cursor 会话伪造成消耗记录

**可分享卡片 (Share Card)**：
海报的转发形态，首选写系统剪贴板，也可经用户显式保存对话框另存 PNG、批量导出卡片 PNG 到新建子目录，或导出纯矢量 SVG（均走 ADR 0010 白名单写入入口，见 ADR 0032、0039）。当前有两种：报告海报（含故事流单卡、浓缩长图与经典单图，见 ADR 0015 / 0019 / 0020 / 0023 / 0039）与工作纪要海报（自然语言，见 ADR 0021）。两张各自成图，不互相引用对方的数字。报告可另开 Cursor 账号用量分区，不得并进消耗记录总量与核心指标；官方额度与代码量仍不得画进报告。再加第三种卡片前先改 ADR 0021 与 0018 的卡片名单。
_Avoid_: 模板、后台自动落盘、把官方额度卡当成分享产物

**报告 (Report)**：
桌面端侧栏一级页面生成的周报 / 月报 / 年报及自选闭区间（最长 366 天）可分享周期回顾，支持历史已结束完整自然周期与标注截至日期的当前进行中周期。不是独立数据维度。核心量化指标、按天/按月节奏只来自消耗记录并严格遵守本地 00:00 日切（05:00 逻辑切日仅限深夜最晚时刻卡片）；Cursor 账号用量另开分区并另标口径，允许在「构建热力图」（`rhythm.heatmap_days`）上叠加按日活跃并显式标注口径，仍不得并进总量、活跃天数、来源占比、模型排行或洞察；代码量与官方额度不出现。在严格分层下，本机确定性统计层可只读已就绪对话记录（排除「码表生成」自生会话）产出高频词、口头禅、探索方向与高光候选，无正文时动态裁剪对应卡片；可选的**报告叙事增强**默认关闭，仅经既有本机 CLI「纪要引擎」执行脱敏 3-Call 润色（绝不内置模型 API Key 或 HTTP 通路），派生缓存不进备份。洞察与人格规则在 Rust 侧产生，前端只做双语措辞、实时隐私打码字段切换与**报告视图模式**（故事流 / 卡片墙 / 浓缩长图 / 简版单图 / 经典单图海报）排版及纯矢量 SVG 生成。口径与演进见 ADR 0015 / 0019 / 0020 / 0023 / 0039。
_Avoid_: 摄取报告（那是 `IngestReport`）；滚动 7 天（那是计费窗）；把报告叫成导出或仪表盘截图；把官方额度或代码量写进报告；把 Cursor 账号用量并进消耗记录总量；与工作纪要混称（那个是独立页的逐会话自然语言工作汇总）；另造「年鉴 / Wrapped」作为平行一级领域词

**洞察 (Insight)**：
报告中的一条结构化事实（`kind` + 数值 payload），由 Rust 规则引擎产生。payload 不含自然语言；措辞不属于洞察本身。
_Avoid_: 评语、文案、headline；不要在 webview 里现算洞察；不要把工作纪要的条目叫成洞察（那是模型写的自然语言，不是规则产生的结构化事实）

**工作纪要 (Work Notes)**：
一段区间内、基于**对话正文**、由**本机已装的 AI CLI** 逐会话总结再汇总的自然语言纪要，形态是一张伸缩长图（3–6 个条目）。不是报告、不是洞察、不是独立数据维度，不写进 `UsageRecord`。周期语义是**至今**（今天 00:00 至今 / 本周一至今 / 本月 1 号至今 / 自选闭区间，最长 31 天），与报告的「已结束自然周期」相反，**不复用 `ReportPeriod`**。生成前可勾选参与的会话，未选的不进 map、也不读正文。应用自身不持有模型密钥、不自建模型 HTTP 通路。海报可叠加同次查询取齐的硬数字（会话数、项目数、活跃天数、区间 token），代码量、官方额度、Cursor 账号用量仍不得并入。显式另存 PNG 与导出 Markdown 走 ADR 0010 白名单入口（见 ADR 0032）。口径见 ADR 0021、ADR 0032。
_Avoid_: 报告（那个只读消耗记录、规则在 Rust）；周报；洞察；把它叫成导出或 AI 总结报告

**纪要引擎 (Summary Engine)**：
被工作纪要调用来做总结的那个本机 AI CLI，一个 CLI 一个 profile：命令名、非交互形态、只读与禁工具开关、是否支持结构化输出、**是否会写回自己的会话目录**。七个：codex（`--ephemeral`，不落盘）、claude 与 qwen（`--no-session-persistence`，不落盘）、grok 与 cursor-agent（**会落盘**，能钉 session id 的钉死）、gemini 与 opencode（**会落盘**，靠专用工作目录识别）。会落盘的引擎必须可识别（优先钉 session id，否则靠专用工作目录），识别后只做两件事：从后续纪要输入里剔除、在对话记录里打「码表生成」标记；**不从 token KPI 扣除**（那笔 token 真的烧了），**不删除或改写用户的会话文件**。设置页「检测」的搜索路径包括 nvm、fnm、mise、asdf 的常见安装目录。输出语言 `zh-CN` / `en` 各用一份主提示词，并进入单会话摘要和成稿两张缓存的复合键。
_Avoid_: 适配器（那指把原始格式解析成消耗记录或对话记录的模块，方向相反）；来源 (Source)；把它当成又一个数据采集通道

**全局指令 (Global Instruction)**：
某个 Source 会跨项目加载的、由用户手写的自定义指令文本。独立于消耗记录、代码量、Cursor 会话与官方额度，不并入本机 token KPI。判定口径是「该 Source 真正会加载的」，不是磁盘上有哪些 markdown。**已扫描 22 个来源**（`instructions/mod.rs::scan`）：claude、codex、gemini、cursor、pi、opencode、kimi、dsh、grok、qwen、factory、cursor_agent、copilot、trae、cline、roo、kilo、zed、windsurf、omp、goose、aider；**未扫描** hermes、amp、agy、qoder、qoder_cn、workbuddy、zcode、alma、codebuddy、codebuddy_ide、cherry、openclaw、crush、warp、cline_ide、continue_dev、copilot_chat、kiro。aider 没有用户级纯 Markdown 加载机制，记为无机制，不读也不写 `.aider.conf.yml`。agy 没有跨项目的用户手写指令文件：产品文档里 rules 只有目录级 `GEMINI.md` / `AGENTS.md`；全局根下无 rules 目录或全局规则文件；用户记忆经 language-server RPC 注入系统提示，不落本机 markdown。实时读盘，不写入 sqlite；可编辑文件走 ADR 0010 唯一写入入口。Cursor 遗留 memories、Claude 自动记忆是机器写的残渣，只可作体检项，不进本词条。
_Avoid_: 规则、rules（会和本仓库的项目规则撞名）；记忆、memory（会和 Claude 自动记忆、Cursor 残留 memories 撞名）；提示词

## 采集源现状

| Source | 存储 | 本机 token | 本机费用 |
|--------|------|:---:|:---:|
| Codex | jsonl / jsonl.zst `~/.codex/sessions` 与 `~/.codex/archived_sessions` | ✅ | ❌ |
| Claude Code | jsonl `~/.claude/projects`（另扫 XDG `~/.config/claude/projects`，以及已存在的 Claude Desktop / Cowork 嵌套 `.claude/projects`） | ✅ | ✅ 自带 `costUSD` |
| pi | jsonl `~/.pi/agent/sessions` | ✅ | ✅ 自带 |
| OMP | jsonl `~/.omp/agent/sessions` | ✅ | ✅ 自带 `cost.total` |
| dsh | zstd jsonl `~/.dsh/sessions` | ✅(需解压) | ❌ |
| opencode | sqlite+json `~/.local/share/opencode`（`OPENCODE_DATA_DIR`，否则 `$XDG_DATA_HOME/opencode`；库文件默认 `opencode.db`，`OPENCODE_DB` 可改）。`message` 与 OpenCode 2 的 `session_v2` / `session_message`。没有库时才读 `storage/session` 旧 JSON | ✅ | ✅ 自带 |
| kimi | jsonl `~/.kimi` 与 `~/.kimi-code` 的 `sessions/**/wire.jsonl` | ✅ | ❌ |
| gemini | json / jsonl `~/.gemini/tmp/*/chats/session-*`（`GEMINI_DATA_DIR` 可覆盖） | ✅ | ❌ |
| grok | `~/.grok/sessions` | ✅（`turn_completed.usage`；input 含 cache、reasoning ⊂ output，入账时拆开；拆完没有可计费 token 的不入账） | ✅ 自带 `costUsdTicks` |
| Hermes | sqlite `~/.hermes/state.db` 与 `~/.hermes/profiles/*/state.db`（`HERMES_HOME` 若在 `profiles/<name>` 则回到根） | ✅（模型级累计） | ✅ 自带 `actual_cost_usd` |
| Antigravity | 每会话一个 SQLite、裸 protobuf BLOB；CLI `~/.gemini/antigravity-cli` + IDE `~/.gemini/antigravity-ide`（各进 `conversations/`；`AGY_DATA_DIR` 可整体覆盖） | ✅（轮级六元组：input / output / cache 读写 / thinking） | ❌（无原生费用，靠价目快照兜底） |
| qwen | jsonl `~/.qwen/projects/**/chats`（`usageMetadata`）；`tmp/*/logs.json` 仅对话 | ✅ | ❌ |
| Factory/droid | `~/.factory/sessions/**/<id>.jsonl` 正文 + `<id>.settings.json` 累计用量；jsonl 有行级 usage 则按行入账，否则累计钉在 jsonl 最后时间戳；`custom:` 走 `~/.factory/settings.json`；子代理并入 `callingSessionId` | ✅（会话累计，有 usage 则轮级） | ❌ |
| Cursor | sqlite（代码量）+ 账号级 token（联网）+ 会话 transcript（行为统计） | ⚠️ 账号级（默选手动，可独立自动刷新） | ❌ |
| cursor-agent | 会话与 IDE 共用 `~/.cursor/chats` + `agent-transcripts`；token 仅无头 stdout（需包装落盘到 `~/.cursor-agent-usage`） | ⚠️（仅包装） | ❌ |
| copilot | jsonl `~/.copilot/session-state/<id>/events.jsonl` | ✅（仅会话结束时，按模型累计） | ❌ |
| Qoder | jsonl `~/.qoder/projects`（Claude Code 形态，`QODER_CONFIG_DIR` 可覆盖） | ✅ | ✅ 自带 `costUSD`（有则取） |
| Qoder CN | jsonl `~/.qoder-cn/projects`（Claude Code 形态，`QODERCN_CONFIG_DIR` 可覆盖） | ✅ | ✅ 自带 `costUSD`（有则取） |
| Cline | JSON `~/.cline/data/sessions/<id>/<id>.messages.json`（`CLINE_SESSION_DATA_DIR` 可覆盖；input 不含 cache） | ✅ | ✅ 自带 `metrics.cost`（有则取） |
| WorkBuddy | jsonl `~/.workbuddy/projects` 和 `~/.workbuddy-ai/projects`（`WORKBUDDY_CONFIG_DIR` 可覆盖；input 不含 cache；同 messageId 取最后一次 usage） | ✅ | ❌ |
| ZCode | sqlite `~/.zcode/cli/db/db.sqlite`（OpenCode 形态；`ZCODE_HOME` 可覆盖；AI SDK input 含 cache，入账时拆出） | ✅ | ✅ 自带 `cost`（有则取） |
| Alma | sqlite Electron `userData`/`alma/chat_threads.db`（Linux `~/.config/alma`，macOS `~/Library/Application Support/alma`，Windows `%APPDATA%/alma`；**不是** `~/.local/share/alma`；`ALMA_HOME` 可覆盖；跳过隐身与 cron；input 不含 cache） | ✅ | ❌ |
| CodeBuddy | jsonl `~/.codebuddy/projects`（`CODEBUDDY_DIR` 可覆盖；OpenAI Responses 形态；`prompt_tokens` 含 cache，入账时拆出；同 messageId 取最后一次 usage） | ✅ | ❌ |
| CodeBuddy IDE | JSON `CodeBuddyExtension/Data/**/history/<session>/<conversation>/messages/*.json`（`CODEBUDDY_IDE_DIR` 可覆盖 Data 根；会话累计 `statsSnapshot` 的 cache-miss input / cached input / output / thinking；`credit` 是积分，不写入 `native_cost`） | ✅ | ❌ |
| Trae CLI | jsonl / jsonl.zst `~/.trae/cli/sessions` 与 `~/.trae/cli/archived_sessions`（`TRAE_HOME` 可覆盖；Codex rollout 形态；IDE 加密库与云端用量不读） | ✅ | ❌ |
| Goose | sqlite `~/.local/share/goose/sessions/sessions.db`（macOS Application Support、Block 旧路径一并扫；`GOOSE_PATH_ROOT` 覆盖根并拼 `data/sessions`；会话级累计 token；`hidden` 不入账） | ✅ | ❌ |
| Roo Code | VS Code 系 `User/globalStorage/rooveterinaryinc.roo-cline/tasks/<id>/ui_messages.json`（`ROO_TASKS_DIR` 直接指向 tasks 目录；另扫 Insiders / VSCodium / Cursor / Windsurf / Trae 与 vscode-server；`tokensIn` 含 cache，入账时拆出；模型来自同目录 `api_conversation_history.json` 的 `<model>` 标签） | ✅ | ✅ 自带 `cost`（有则取） |
| Kilo Code | VS Code 系 `User/globalStorage/kilocode.kilo-code/tasks/<id>/ui_messages.json`（`KILO_TASKS_DIR` 直接指向 tasks 目录；另扫 Insiders / VSCodium / Cursor / Windsurf / Trae 与 vscode-server；`tokensIn` 含 cache，入账时拆出；`usageMissing` 为 true 的轮次跳过；模型来自同目录 `api_conversation_history.json` 的 `<model>` 标签） | ✅ | ✅ 自带 `cost`（有则取） |
| Amp | JSON `~/.local/share/amp/threads/**/*.json`（`AMP_DATA_DIR` 覆盖根并拼 `threads/`；另扫 macOS Application Support 与 Windows AppData；优先 `usageLedger.events`，缺则回落 `messages[].usage`；ledger `tokens.input` 不含 cache，cache 经 `toMessageId` 对助手消息；credits 不是美元，不写 `native_cost`） | ✅ | ❌（credits 非 USD） |
| Zed | sqlite `~/.local/share/zed/threads/threads.db`（macOS Application Support `Zed`、Windows `%LOCALAPPDATA%/Zed`；`ZED_DATA_DIR` 覆盖数据根并拼 `threads/`；zstd/json 线程 blob；`request_token_usage` 轮级，累计大于 map 时补 remainder；input 不含 cache；未知 `data_type` 跳过） | ✅ | ❌ |
| Cherry Studio | sqlite Electron userData `cherrystudio.sqlite`（Linux `~/.config/CherryStudio` 与 `Cherry Studio`，macOS Application Support，Windows `%APPDATA%`；`CHERRY_STUDIO_DATA_DIR` 覆盖 userData 根；轮级 `ai_usage_record`；缺 `no_cache_tokens` 时从 `input_tokens` 拆 cache；非 USD 费用不入 `native_cost`；无模型名跳过） | ✅ | ✅ 自带 `cost`（仅 USD） |
| OpenClaw | jsonl `$OPENCLAW_STATE_DIR/agents/*/sessions`（默认 `~/.openclaw`，另扫 `~/.clawdbot`；含 `.jsonl.reset.*` / `.jsonl.deleted.*`；跳过 compaction checkpoint、`.bak`、trajectory；`usage.input` 已是不含 cache） | ✅ | ✅ 自带 `usage.cost.total`（有则取） |
| Crush | sqlite 各项目 `{data_dir}/crush.db`（先读 `~/.local/share/crush/projects.json` 或 `%LOCALAPPDATA%/crush/projects.json`；`CRUSH_GLOBAL_DATA` 覆盖全局数据目录；只入账 `parent_session_id` 为空的根会话；模型取 messages.model；`cost` 为 USD） | ✅ | ✅ 自带 `cost`（有则取） |
| Aider | jsonl `~/.aider/analytics.jsonl`（仅当用户用 `--analytics-log` 把日志指到这里，或在设置里填 `AIDER_ANALYTICS_LOG`；不读、不写 `.aider.conf.yml`；跳过 `main_model` 为 `None` 或 `*/REDACTED`） | ✅ | ✅ 自带 `cost`（有则取） |
| Warp | sqlite `warp.sqlite` 的 `agent_conversations.conversation_data`（Linux `~/.local/state/warp-terminal`，macOS Group Container Stable/Preview，Windows `%LOCALAPPDATA%/warp/Warp/data`；`WARP_HOME` 可覆盖；会话级按模型总量，无 input/output 拆分，未拆分总量记入 input；`credits_spent` 是 Warp credits 不是 USD，不写入 native_cost） | ✅ | ❌ |
| Windsurf | ndjson `User/acp-events/*.ndjson`（Devin Desktop / Windsurf；`WINDSURF_ACP_HOME` 可覆盖）。只读 `usage_update` 的 `cognition.ai/{input,cachedRead,cachedWrite,output}Tokens`；input 累计含 cache read，入账时拆出；无模型名或 `adaptive` 跳过。不读加密 Cascade `.pb`，额度走已有 Devin 官方额度 | ✅ | ❌ |
| Cline IDE | JSON VS Code 系 `User/globalStorage/saoudrizwan.claude-dev/tasks/<id>/ui_messages.json`（`CLINE_IDE_TASKS_DIR` 直接指向 tasks 目录；另扫 Insiders / VSCodium / Cursor / Windsurf / Trae 与 vscode-server；与 Cline CLI 不是同一来源；`tokensIn` 含 cache，入账时拆出） | ✅ | ✅ 自带 `cost`（有则取） |
| Continue | JSON `~/.continue/sessions/*.json`（跳过索引 `sessions.json`；`CONTINUE_GLOBAL_DIR` 指向 Continue 根并拼 `sessions`；助手轮次 `usage` 入账，没有轮次用量才用文件级累计；`promptTokens` 含 cache，入账时拆出） | ✅ | ✅ 自带 `cost` / `totalCost` / `costUsd`（有则取） |
| GitHub Copilot Chat | JSON / JSONL，VS Code 家族 `emptyWindowChatSessions` 与已存在的 `workspaceStorage/*/chatSessions`（`COPILOT_CHAT_DIR` 替换这组目录；与 Copilot CLI 不是同一来源；JSONL 按变更日志回放，同一 `requestId` 保留最后一条；`prompt_tokens` 含 cache，入账时拆出） | ✅ | ✅ 自带 `costUsd` / `usd` / `cost`（有则取） |
| Kiro | JSON `~/.kiro/sessions/cli/<id>.json`（`KIRO_HOME` 指向 Kiro 根并拼 `sessions`；用量在侧车 `user_turn_metadatas`；有 `uncachedInputTokens` 时 input 不含 cache；credits 不是美元，不读 `data.sqlite3`） | ✅ | ✅ 仅显式 `costUsd` / `usd`（有则取） |

表内 **Factory/droid** 行的 Source slug 是 **`factory`**，界面 application 名是 **Droid**。**Antigravity** 行的 Source slug 是 **`agy`**，界面 application 名是 **Antigravity**。**Cursor** 行汇总代码量 / 账号用量 / 会话三个独立维度，**不是** Usage Source。

以上是各 Source 的默认扫描路径；每个 Source 都可以用设置页绝对路径或环境变量整体覆盖（逗号分隔可指定多个目录，同时扫描），用于非默认安装位置或多份数据目录。设置页优先于环境变量，从 Dock 打开也能生效。默认路径与对应环境变量见 `docs/adr/0005-configurable-source-paths.md`。Claude Code 默认会同时扫 `~/.claude/projects` 和 XDG 路径 `~/.config/claude/projects`；若本机存在 Claude Desktop / Cowork 的嵌套 `local-agent-mode-sessions/*/*/local_*/.claude/projects`，也会追加扫描。Cursor 账号用量见 `docs/adr/0006-cursor-account-usage-network-ingest.md`，Cursor 会话见 `docs/adr/0007-cursor-session-local-ingest.md`。全局指令见 `docs/adr/0009-global-instruction-dimension.md`；写入用户文件的约束见 `docs/adr/0010-writing-user-owned-files.md`。报告口径与洞察见 `docs/adr/0015-report-and-insights.md`、`docs/adr/0023-report-cursor-account-partition.md`；分享入口与周期见 `docs/adr/0020-share-entry-report-only.md`；工作纪要与纪要引擎见 `docs/adr/0021-work-notes-llm-summary.md`。上下文清单加载档位与体积见 `docs/adr/0022-context-manifest-load-modes.md`。
