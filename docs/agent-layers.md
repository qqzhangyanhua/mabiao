# 层清单

从 `AGENTS.md` 按层跳入。做完该节每一项，节末命令通过，才进入下一层或收工。

## Adapter

新增或改 Usage Source 的消耗记录解析。步骤与 ADR 0001 一致：属于已有品牌时，前端只改额度模块的手排名单；引入新品牌时才补 SVG 和配色。

1. 在 `domain::Source` 加变体（`src-tauri/src/domain/usage.rs`，`domain.rs` re-export）。
2. 给穷举方法补分支，缺一处编译失败：
   - `application_name`：显示名。
   - `brand`：所属品牌。沿用已有品牌即可；新品牌还要在 `Brand` 枚举加成员。
   - `resume_template`：恢复命令模板，`{id}` 占位会话 ID；没有公开命令就返回 `None`。
3. 实现 `src-tauri/src/adapters/<source>.rs`：发现与解析；需要时加 sidecar 指纹或 `prepare_dir` / `prepare_file`。
4. 在 `adapters/mod.rs` 的 `USAGE_ADAPTERS` 加一行，并在 `scan_paths/spec.rs` 的 `SOURCE_PATH_SPECS` 补声明式路径规格含 `path_env`（漏了完备性测试会红）。
5. 脱敏 fixture 放到 `src-tauri/tests/fixtures/`。
6. `tests/adapters.rs` 断言去重与累计口径。
7. **已有**适配器的归一化输出变了才递增 `store.rs::ADAPTER_VERSION`。只加新 Source、旧 parse 不变则沿用现有版本。递增时在 `store::usage_adapter_version_is_current` 登记确认兼容的旧缓存（见 ADR 0003）。
8. 重新生成双端展示身份与品牌图形文件（ADR 0028）。先设 `MABIAO_UPDATE_DISPLAY_IDENTITY=1` 重写，再去掉该环境变量跑同一条测试，第二次必须通过。`cargo test adapters` 匹配不到这条测试。命令：`MABIAO_UPDATE_DISPLAY_IDENTITY=1 cargo test --manifest-path src-tauri/Cargo.toml --lib tests::display_identity::display_identity_file_matches_committed_snapshot -- --exact`，然后不带该环境变量再跑一遍。它会同步写入 `src/generated/{displayIdentity,brandMarks}.ts` 与 `server/web/src/generated/{displayIdentity,brandMarks}.ts`；不要手改这些生成文件，也不要在桌面端或管理网页再写显示名、图标、图表色、恢复命令或无正文来源表。
9. 把新来源加进 `src/lib/overviewLayout.ts` 的 `QUOTA_SOURCE_IDS`（手排顺序，常用项靠前）。`pnpm test` 里的集合断言要求它等于全部来源加上 `cursor`。
10. 引入新品牌时，在 `src-tauri/src/tests/display_identity/marks.rs` 给 `brand_mark_spec` 补矢量路径或指向 `src-tauri/assets/source-icons/` 的位图（漏补时 `cargo test` 编译失败），再执行第 8 步同步双端；桌面端徽章默认回落 `tone-other`，仅当需要专属色板时才在 `src/lib/sourceIcon.ts`（`CUSTOM_BRAND_TONES`）与 `src/styles/shared/tones.css` 增补。已有品牌到此为止，不用改其它前端文件。

来源差异写在 Adapter 表与 `adapters/<source>.rs`。`ingest.rs` 保持来源无关。

完成：`USAGE_ADAPTERS` 有该行，fixture 与去重/累计断言在，展示身份快照测试在未设置 `MABIAO_UPDATE_DISPLAY_IDENTITY` 时通过，`cargo test adapters` 绿；桌面端与 `server/web` 构建均绿。

## 聚合

改 `query.rs` 的费用或时段 SQL。

1. 同步改 `aggregate.rs`。Cursor 账号用量叠加走 crate 根 `cursor_overlay`，不进 `aggregate`。
2. 费用优先级：`native_cost` > 用户价目 > LiteLLM 快照 > unpriced。规则本体在 `crates/pricing/`（价目匹配、`price_usage`），`cost.rs` 只做批量折叠与未定价诊断；改优先级先改那个 crate，再核对 `query.rs` 的 SQL 与 `aggregate.rs` 仍一致。`domain` 里的 `PriceEntry` / `PriceTable` / `PriceOrigin` / `CostSource` / `DerivedCost` 是该 crate 的 re-export，不在 `domain` 另定义。
3. `cargo test --manifest-path crates/pricing/Cargo.toml` 与 `cargo test parity`（`sql_queries_match_in_memory_aggregates`）绿。

## DTO

1. 先改 Rust `domain`（`domain.rs` 全量 re-export），再改 `src/types.ts`，字段 snake_case。来源联合类型 `UsageSource` 不在 `types.ts` 手写，从 `src/generated/displayIdentity.ts` 推导后 re-export（ADR 0028）。
2. 改了 `Source` 的 slug、`application_name`、`brand` 或 `resume_template`，改了 `OfficialQuotaProvider` 的 slug、`display_name` 或 `brand`，或改了 `CONVERSATION_ADAPTERS` 的 `has_conversation_body` 后，重新生成双端展示身份文件。命令见 Adapter 节第 8 步。
3. `pnpm build` 绿。

## 摄取

改摄取、备份或归档。

1. 对账路径：`ingest.rs` → `store::records::reconcile_source` → `archive_records_for_file`。`files_failed > 0` 或目录读取失败则跳过对账。
2. 归档只打 `archived_at`，源文件留在原地。
3. 摄取分两段（ADR 0027）。用量阶段 `ingest_usage`：清理未知来源、消耗记录、Cursor 会话、`sync_rollup`，一个事务，报告不含对话记录问题。对话目录阶段 `refresh_conversation_catalogs`：每个来源单独拿锁、单独事务、提交即释放，全部结束后合并一次倒排。新调用方按这两段接，不要再把对话记录塞回用量事务。命令与托盘共用 `staged::run_usage_then_catalog`（用量阶段在一次持锁里提交，放锁后再接目录阶段，两段不共用一次持锁），补建加倒排维护成对拉起走 `staged::resume_conversation_maintenance`，别在调用点各写一遍。目录阶段在两个来源之间会先为登记了的写锁等待者（`lock_write_priority`，用量阶段用它）让出，所以刷新最多等当前一个来源。后台编排（单飞加补跑、补建优先队列、启动只触发一次）在 `staged.rs`，可测的状态是其中的纯类型，测试放 `tests/staged.rs`；进度事件 `conversation-catalog-progress` 的 DTO 是 `ConversationCatalogProgressDto`，与 `src/types.ts` 同步。
4. `ingest_all` 是两段串行的组合入口（目录走 `CatalogMode::Full`），结果须与拆分前一致；`rebuild_cache` 不分段。托盘 stale 刷新走后台目录阶段，自动推送的本机刷新（`tray::refresh_awaiting_deferred_catalog`）在用量阶段之后同步等目录阶段结束：同一套逐源拿锁、存问题、发进度、单飞机制，已有一轮在跑就等它空闲，不并行跑第二份，也不等事件补建。只开托盘时，启动 60 秒兜底在没有请求过目录阶段的情况下补请求一轮，保证上次中途退出的目录能接着同步。目录阶段的整体失败、线程 panic 都会释放单飞并发出结束事件。阶段耗时看 `IngestPhaseTimings`，`bench_ingest` 分两组输出。
5. 读 ADR 0003、0004、0027。
6. `cargo test ingest` 与 `cargo test backup` 绿。

## 扫描路径

1. 默认根、覆盖叶子、配对子目录与动态发现规则集中在 `scan_paths::SOURCE_PATH_SPECS`（`src-tauri/src/scan_paths/spec.rs`），所有维度（用量、设置页、诊断、对话目录与信任根、Cursor 会话、官方额度默认客户端配置根）统一从单次缓存 WSL 的 `scan_paths::ScanEnv` 投影，由设置页或环境变量覆盖。`ingest.rs` 与各适配器不各自拼 `home.join(...)` 或写路径闭包。
2. 改默认路径或 env 名时同步 fixture、`tests/adapters.rs` 与 `tests/scan_paths.rs`。逗号多路径、Claude Desktop/Cowork、OpenCode `OPENCODE_DB`、WSL 规则见 ADR 0005。
3. `cargo test adapters`、`cargo test scan_paths`、`cargo test wsl` 与 `cargo test ingest` 绿。

## Cursor 账号

独立维度，写入 `cursor_account_*`，与消耗记录分区。

1. 凭证只读本机 Cursor `state.vscdb`。
2. 刷新用独立按钮或设置页自动刷新；不挂 `ingest_all`、不挂启动摄取定时器。
3. fixture 测 parser 与去重。读 ADR 0006。
4. `cargo test cursor` 绿。

## Cursor 会话

1. 行为 KPI 写入 `cursor_sessions`。transcript 正文走对话记录（`source=cursor_agent`，ADR 0011）。
2. 版本哨兵是 `cursor_session_meta.schema_version`，与 `ADAPTER_VERSION` 分开。
3. 读 ADR 0007。`cargo test cursor` 绿。

## 官方额度

1. 内置账号在 `domain::OfficialQuotaProvider::ALL`（`src-tauri/src/domain/quota.rs`）。新增一家：加 `official_quota/<provider>.rs`，并接到 `detect.rs` 与 `fetch.rs`（统一通过 `QuotaEnv` 获取 `ScanEnv` 凭证根 / `profile_dir` 与网络传输）。给 `display_name` 和 `brand` 补穷举分支，再重新生成展示身份文件（命令见 Adapter 节第 8 步）。首页额度开关的提供方 id 来自生成文件的 `OFFICIAL_QUOTA_PROVIDER_SLUGS`，文案经 `officialQuotaProviderLabel` 读 `DISPLAY_NAMES`，不要再手写短名表。
2. 生命周期入口在 `official_quota/lifecycle.rs`：纯只读 `snapshot` / `snapshot_visible`（GUI `get_official_quota` 走读锁、`mabiao-quota` 默认走 `open_readonly`）在内存里叠加更新的本地 Claude statusline 捕获，不写 SQLite、不改告警状态、不弹通知；主动 `refresh_and_notify` / `refresh_target_*`（GUI、托盘 `sync_official_quota`、`mabiao-quota --refresh`）持久化结果与 Claude 捕获、评估一次阈值告警，并由 GUI 与托盘共同广播 `official-quota-updated`。
3. 零配置取数只读各客户端已有登录态；默认客户端根由 `QuotaEnv` 内嵌的 `ScanEnv` 推导（含用户自定义扫描路径与环境变量），隔离 `profile_dir` 额度账号严格只读各自目录。额度账号的应用内授权（Codex PKCE、Copilot 设备码、Antigravity Google 浏览器 OAuth）只写应用密钥文件 `quota_account_secrets.json`，不进备份、不进推送，仓库不存 `client_secret`。仅在用户显式点击切号时，经 ADR 0010 专用入口同步纯 JSON CLI 凭据文件（含 macOS Claude Code / Cursor CLI 钥匙串与跨平台 Antigravity 系统凭据及 `~/.gemini/` 已存在回退文件），IDE 平台 `state.vscdb` 始终只读。退避状态在 `official_quota_backoff.json`（含限流 + `Retry-After`、鉴权失败 15→60 分钟、一般失败三档，支持冷却态单行强制重试），见 ADR 0029。自定义提供商密钥是另一份被备份排除的文件。
4. `official_quota.json` 是主窗口与托盘共享的官方额度可见性（`hidden_providers`）与告警配置唯一权威；修改走原子命令 `patch_official_quota_config`（`official_quota::patch_config`），前端不再把 `officialProviders` 写回 `localStorage`。
5. `tray.rs::sync_official_quota` 在刷新、全量摄取后、每 5 分钟 stale 检查时走 `official_quota::refresh_and_notify`（受退避约束）并广播 `official-quota-updated`。总览额度面板不再自己轮询。最紧一档走 `official_quota::tightest_window`：`kind == balance` 的纯余额，以及无 `resets_at` 的自定义窗口，都不参与；有重置时间的自定义预算窗参与。低余额提醒在 `official_quota/notify.rs`：跌破阈值报一次，余额回到阈值以上才清锁。菜单栏文字偏好在 `tray_prefs.json`，默认关闭（只显示图标）。
6. fixture 与 `QuotaEnv` 集成测试覆盖响应解析、只读纯度、托盘/CLI 同口径及配置原子更新。读 ADR 0008、0012、0013、0029、0033。
7. `cargo test quota` 绿。

## 对话记录

1. 事件 `text`/`name` 进 `conversation_events`（ADR 0011）；目录搜索走 FTS 派生表（ADR 0014）。Codex / Trae / pi / omp 能按行重建的消息、工具结果、计划只存 `line_offset` + `text_hash`，读时回源文件取，对不上就整份解析；库内 `event_id` 存推导形态，直接读列要过 `restore_event_id`；倒排不存原文，写入方显式插入（ADR 0025）。`details` 按需读原文件。正文留在本机索引，备份与上传不含正文。上下文清单度量写入 `conversation_context_metrics`（条目名与数字，不含正文），备份时剔除，与 FTS 同等待遇；只对本轮重新解析过或还没有缓存行的会话重算（ADR 0022）。Claude Code、Codex、OpenCode 没有首轮注入快照，清单不把磁盘文件写成已注入。会话体检 `get_session_checkup` 跟随目录筛选，只返回条目名、次数和定位。参数调优回放是独立命令 `get_parameter_tuning_replay`，按需现算，不进这四条规则，不写 `usage_rollup`。
2. Cursor Agent transcript 走 `conversation/cursor.rs`，`source=cursor_agent`，与 `cursor_sessions`（ADR 0007）分区。
3. 会话行注水只有 `conversation/hydrate.rs` 一条：源文件清单、消耗记录汇总、Cursor 会话补模型、工作纪要打标。目录页、正文搜索、单条详情共用它，别在某一条路上单独补一项。没有价目表时传 `None` 跳过消耗记录汇总。
4. 目录刷新有两种：`refresh` 整份写事件（重建缓存、`ingest_all`）；`refresh_catalog` 只写会话行与文件清单，需整份解析的会话置 `event_index_dirty = 1`，不写事件、不动 `event_index_generation`，事件游标不推进、目录已见指纹照常推进（ADR 0027）。所有来源都是「源文件修订号不变就跳过」。`catalog_writes_events = true` 的来源（OpenCode 整库快照）库一变就整份解析全部会话，`refresh_catalog` 对它仍整份写事件、永不置脏，否则补建要为每个会话各读一遍整库；它的归一化输出变了改 `conversation/opencode.rs` 的 `INDEX_REVISION`。两者共用一套实现，别复制。
5. 就绪判断、权威事件读取（整场 / 分页 / 单条 / 计数 / 导出流式）、ADR 0025 外置正文回水与推导 `event_id` 还原、以及全量刷新 / 未变子集重解析 / 增量追加 / 目录待补建刷新 / 后台补建的原子写入全部集中在 `conversation/event_store/`。就绪只有一条：`adapter_version` 匹配、`event_index_generation` 非空、`event_index_dirty = 0`（读事件时另验可信路径与磁盘修订号）。目录表持久化可空 `event_count` 列，供工作纪要预览在不读正文时判定零星会话。正文搜索与工具筛选仍按 `event_index_generation` 连接事件。补建走 `backfill_event_index_step_prioritized`（优先队列，再 `ended_at` 倒序），成功后清标记；备份把标记置 0。
6. 本机不存对话正文的来源（如 Aider / Warp / Windsurf）在 `CONVERSATION_ADAPTERS` 声明 `has_conversation_body: false`，由展示身份生成器输出 `BODYLESS_CONVERSATION_SOURCES` 驱动桌面端目录空态文案，不在前端手写名单。
7. `cargo test conversation` 与 `cargo test backup` 绿（含增量、回填、待补建、正文搜索）。
8. 用量明细分页经有效价目表补 `cost` / `unpriced` / `cost_source` / `service_tier`；去重键含 `cache_creation_1h_tokens` 与 `service_tier`。`get_conversation_context_series` 返回整场轮次（活跃上下文 = 输入 + 缓存读 + 缓存写，不把 1h 再加一次）和压缩边界。输入上限只读快照 `max_input_tokens`（别名跟着目标），不用 `max_tokens`，也不用用户改过的那条单价上的上限。Claude `compact_boundary`、DSH `compaction/*`、Responses `compact` 只改这三家的 `source_revision`，不改 `CONVERSATION_ADAPTER_VERSION`。索引未就绪时走现成的源文件解析。
9. Claude 会话族谱在 `conversation/lineage.rs`：解析时记 uuid 链（跳过 `isSidechain`，`logicalParentUuid` 记为链接），写入 `conversation_sessions.lineage_json`；刷新末尾在本轮有会话重写或消失时，`refresh_family_links` 在一个保存点里按来源重算 `folded_into`（纯前缀副本，目录与最近会话都排除）与 `branch_parent`；压缩后指回对方链尾、对方没再往下写的是延续，不算分支；同一会话的多个文件按时间接链。折叠副本上的子会话与用量归到它并入的会话，副本详情经 `agent_relations.folded_into` 指回那一场。代理图里 `ConversationAgentLink.kind` 区分 `subagent` / `branch`，缺省为 `subagent` 以兼容旧元数据；分支 / 子代理计数只在 `hydrate.rs` 注水。非人类提示写 `conversation_events.prompt_origin`，人类提问留空。改族谱或提示判定只改 Claude 的 `source_revision`。

## 全局指令

1. 实时读盘。口径是「该 Source 真正会加载的」。
2. 改用户文件走「用户文件」节。
3. 读 ADR 0009。`cargo test instructions` 绿。

## 用户文件

1. 全应用一个写入入口（`src-tauri/src/user_files/`），路径在白名单内，禁止直写第三方数据库（`state.vscdb`、sqlite / leveldb 等）。
2. 覆盖既有文件时同时满足：写入前 mtime 校验、写入前备份到应用数据目录（密钥/钩子/凭据类备份用 0600 且不进用户备份包）、同目录临时文件再原子 `rename`；一次性导出（`.md` / `.json` / `.jsonl` / `.ndjson` / `.csv` / `.png` / `.svg`）与批量 PNG 目录导出以 no-replace 原子创建。
3. 覆盖四类能力：全局指令编辑（ADR 0009 / 0010）、显式切号写 CLI 凭据与回退文件（ADR 0029）、显式导出与批量 PNG 目录（ADR 0032 / 0039）、以及受控会话文件操作（跨 Agent 会话流转 `session_carry`、会话回收站 `session_trash`、Claude 项目目录迁移 `claude_relocate`，严禁永久 `rm` 且保持消耗账本零双计，见 ADR 0037）。
4. 读 ADR 0010、0029、0032、0037、0039。`cargo test instructions`、`cargo test user_files`、`cargo test session_carry`、`cargo test session_trash`、`cargo test claude_relocate` 绿。

## 报告

1. 侧栏一级页面（`#report`），三阶段分层模型（ADR 0039）：Stage 1 消耗记录基底同步原子返回（核心量化指标、按天/按月节奏严格本地 00:00 日切，05:00 逻辑切日仅限 `late_night` 卡凌晨分支）；Stage 2 本机已就绪对话正文确定性统计走异步命令与 SQLite 派生缓存（排除「码表生成」会话、上限 3,000 场抽样、纳入 `backup.rs::strip_conversation_event_index` 备份排除清单）；Stage 3 可选 3-Call 叙事增强默认关闭，仅复用本机 CLI「纪要引擎」与工作纪要互斥闸门，绝不内置模型 API Key 或 HTTP 客户端。
2. 洞察与人格规则写在 Rust `report`；前端 `reportCopy` / `wrapped*Copy` 只把结构化 payload 映射成双语措辞。Cursor 账号用量可另开分区及热力图按日叠加并显式标注口径（ADR 0023 / 0039），不得并进消耗记录总量、活跃天数、来源占比、模型排行或洞察；官方额度与代码量仍不出现。
3. 新增时段聚合同步 `query.rs` 与 `aggregate.rs`，`cargo test parity` 与 `cargo test report` 绿。
4. 视图与样式隔离：支持五种视图模式（故事流 / 卡片墙 `9:16`·`3:4`·`1:1`·`16:9` / 浓缩长图 / 简版单图 / 经典 8 套单图海报），4 套 Wrapped 皮肤（`wrapped-midnight`、`wrapped-daylight`、`wrapped-editorial`、`wrapped-terminal`）与 8 套经典海报全部走 `src/report/` 独立 CSS 并由 `posterCss.test.ts` 门禁校验；纯矢量 SVG 与卡片墙批量 PNG 目录导出走 ADR 0010 / 0039 白名单入口。
5. 读 ADR 0015、0018、0019、0020、0023、0032、0039（有冲突条款以 ADR 0039 为准）。`cargo test report`、`cargo test parity` 与 `pnpm test` 绿。

## 工作纪要

读区间内的对话正文，经本机 CLI 总结成结构化条目。不是报告，不复用 `ReportPeriod`。

1. 入口三个：`work_notes::preview`（只读，收 `&Connection`，不收 `home`）、`work_notes::generate`（区间纪要，收 `home: &Path`）、`work_notes::summarize_session`（单条会话摘要，收 `home: &Path`）。后两个收 `ConnectionSource` 而不是连接——「读连接取输入 → 放开连接调 CLI → 有东西可写才取写连接」这套编排在 `work_notes/pipeline.rs` 与 `session.rs` 里，command 不参与；`home`、`now`、runner、job、应用数据目录仍由调用方注入。`ConnectionSource` 的实现不得同时持有读与写 guard。command 只做 `begin`（互斥闸门，错误要同步回前端）→ spawn → 入口 → `finish`。生成是后台任务，进度写进 AppState，前端轮询。四种区间、60/150 规模闸门、成本预估在 Rust 判定，webview 只呈现。闸门按勾选后的会话数算。`WorkNotesParams.sessions` 为空表示区间内全部合格会话；非空则只处理这些，正文也只拉选中的。预览列出可勾选会话，不读正文，按 `conversation_sessions.event_count`（老库 `NULL` 行回落到仅校验 `total_tokens < 1000`）剔除零星会话；`generate` 与 `summarize_session` 经 `conversation/event_store/` 读取权威事件并对解析结果校验 `events.len() < 3`。
2. runner 边界是「执行一条已经拼好的 `EngineCommand`，回一段 stdout」。argv 拼装（只读、禁审批、不落盘、schema、会落盘引擎的 session id）必须跑在这条缝里。
3. 本机 CLI 只读、禁工具，工作目录固定在应用数据目录下的专用空目录。不自建模型 HTTP 通路，不存密钥。
4. 硬数字只复用现有 `query` 函数，不新增聚合。
5. 读 ADR 0021、0011、0002。`cargo test work_notes` 绿。真 spawn 冒烟 `#[ignore]`，不进 CI。
6. 引擎清单只列 `which` 探测到的。探测只走设置页手动按钮（`which` + `--version`），启动时不 spawn。加引擎只改 `work_notes::engines` 的 profile 表，不改编排。
7. 会落盘的引擎必须可识别：能钉 session id 就钉死，否则靠专用工作目录。识别后只从后续纪要输入剔除、在对话记录打「码表生成」标记；不从 token KPI 扣除，不删改用户会话文件。判定规则与落痕表都在 `work_notes/identity.rs`，对话记录只经 `work_notes::decorate_sessions` 取结果，不自己拼规则。

## 只读命令行

`src-tauri/src/cli/`。`mabiao` 无参数仍进图形界面。`mabiao --open main|today|conversation` 也进图形界面；再次启动把参数转给已经打开的窗口，不另起进程、不创建第二个托盘图标。quota、stats、search、export 与 `mabiao mcp` 只走 `store::open_readonly`，不读 `quota_account_secrets.json`、`custom_quota_credentials.json`、`remote_server_token.json`，不监听端口。`mabiao-quota` 保持 `official_quota::run_cli_in`。`push` 复用 `push::preview` / `push::run`。见 ADR 0034。

1. 不改 `ADAPTER_VERSION`、`CONVERSATION_ADAPTER_VERSION`、`PROTOCOL_VERSION`，不改生成的展示身份。
2. `cargo test cli` 绿。

## 推送协议

`crates/push-protocol/`：推送的线上传输格式，桌面端与远程服务共用。它是传输格式，不是平行数据模型（ADR 0026、0017）。

1. 只依赖 serde / sha2，不依赖 `mabiao`；桌面端把 `domain` 转换成它的类型，不反过来。
2. 改了字段语义或删了字段就递增 `PROTOCOL_VERSION`；只加带 `#[serde(default)]` 的可选字段不用。消耗记录上的 `decode_ms`、`git_remote_url` 和 `service_tier` 就是这种字段：空则省略，不进 `usage_fingerprint`。`service_tier` 的显式空串是标准档，桌面推送不能省。
3. 消耗记录指纹 `usage_fingerprint` 有钉死的期望值测试。改算法等于让历史指纹全部失配，必须同时递增 `FINGERPRINT_TAG`。`decode_ms`、`git_remote_url`、`service_tier`、1 小时缓存拆分都不进指纹。
4. 服务端入口先调 `PushSessionRequest::validate`：版本检查，且只有 `injected` 层可带原文。
5. 它不在 workspace 里，`src-tauri` 的命令不覆盖它，用 `AGENTS.md` 里 `--manifest-path crates/<crate>/Cargo.toml` 那三条。

完成：三条命令绿，且 `cargo test --manifest-path src-tauri/Cargo.toml` 仍绿。

## 推送

桌面端把本机数据单向送到远程服务（ADR 0026）。这是码表唯一的出站数据通道。

1. 只在用户显式发起时发送；成员自己打开的每日自动推送默认关，不复用本机摄取定时器。
2. 不推：Cursor 账号用量、官方额度、代码量、全局指令。其它任何路径都不得把对话正文送出本机。
3. 正文与注入原文推送前按内置规则打码，并套用保存在 `push_redaction.json` 的一条自定义正则（加载失败则这次预览或推送失败）；`injected` 层原文推送时现场读源快照，不落库；`on_disk_possible` 层只推条目、路径与体积。
4. 密码不落盘；token 单独存 0600 文件，不进备份。地址接受 http 与 https，其它协议拒绝。
5. 线上格式在「推送协议」层；费用快照与定价来源用 `crates/pricing`（逐条 `price_usage`，批量用与它逐条等价的 `price_usage_cached`），不另写计价。
6. 读 ADR 0026、0011、0025。

### 远程服务登录与凭证（`src-tauri/src/remote_server/`）

1. 地址校验只有 `address::normalize_base_url` 一份（接受 http 与 https，其它协议拒绝）；设置页提示、登录、之后每次联网都过它，前端不重写。
2. 联网只在 `client.rs`：不跟随重定向（密码与 token 不能被 307 带走），回环地址不走代理，错误一律翻成中文人话。webview 不直接请求远程服务。
3. 配置（`remote_server.json`：地址、账号、设备 ID、设备名）与 token（`remote_server_token.json`，0600，创建即 0600 再 `rename`；0600 仅 Unix 生效，Windows 沿用目录默认权限，与自定义提供商凭证一致）分两份文件；密码不落盘，`LoginInput` 的 Debug 不输出它。
4. 这两份文件都不在备份白名单里，也不被恢复覆盖：设备 ID 是「这台机器」的身份，不能跟着备份换机器。新增备份项时别把它们加进去。
5. token 只有服务端明确回 `token_expired` 才标成 `rejected` 并清掉；断网、5xx 不改本机登录态。
6. 测试：`cargo test remote_server`，对本机回环上的桩服务器跑真实 HTTP。

### 读会话、打码、分批发送（`src-tauri/src/push/`、`conversation/push_source.rs`）

入口是对话记录页的「推送」对话框：选区间 → 预览（`push::preview`，不联网）→ 确认后 `push::run`。

1. 选会话与读正文只在 `conversation::push_source`：区间按**重叠**整场选（结束 ≥ from 且开始 ≤ to，两端含，已归档也列出）；正文走事件索引，ADR 0025 外置正文按 `text_hash` 校验，读不回或对不上就**整场跳过**并给原因，不退回去推旧正文，也不推半截。事件 `details` 不出本机。
2. 上下文清单三层：`injected` 原文推送时现场读源快照（`context_content::injected_contents`），不落库；`on_disk_possible` 只推条目、路径、体积；快照已清理（`metrics_from_cache`）只推缓存度量并标 `from_cache`，不带原文。没有真实注入快照（Cursor 按磁盘重建）不得当注入原文推。
3. 打码只在 `push/redact.rs` 一处（标题、事件正文、注入原文都过它）；路径与项目名不打码。加规则必须同时补「该打」与「不该打」两类用例，并保持幂等。
4. git remote 只读 `<项目>/.git/config`（`push/git_remote.rs`），不跑 git；URL 里的凭据推送前剥掉。
5. 协议转换只在 `push/payload.rs`；`occurred_at` 不是 RFC 3339 的消耗记录本机挡掉（服务端会整批拒收）。
6. 一场会话一个请求；失败（可重试）与跳过（本机读不全）分开列。`token_expired` 立即停，剩下的记为失败并提示重登。同一时刻只允许一次推送（命令层的 `RunGuard`），预览只读本机、不占它。本机历史只记数字，不记正文。
7. 本机推送台账（`push/ledger.rs`）：按「服务地址 + 账号 + 设备」记每场会话上次推成功时的内容指纹（`BuiltSession::content_fingerprint`，打码后、不含设备信息），没变化就不重复发送；失败的不记账。台账只是省流量的优化，缺了、坏了按「没推过」处理（服务端本来就整场覆盖），只记指纹不记正文；`force` 忽略台账。消耗记录另有 `UsageLedger`（`push_usage_ledger.json`，同一范围划分，只存指纹前 24 位）：整批推成功才记账，已推过的不再发送，失败批次下次重发；服务端仍按指纹去重兜底。
8. 测试：`cargo test push`（桩服务器在 `test_support/http_stub.rs`，与 `remote_server` 共用）；前端纯函数在 `src/lib/pushRange.ts`。

### 每日自动推送（`src-tauri/src/push/auto.rs`、`commands/push.rs::spawn_auto_push`）

设置页「远程服务」下的独立开关，**默认关**，开关在成员自己手里（ADR 0026）。

1. 不复用本机摄取定时器：调度是 `spawn_auto_push` 自己的一条线程（启动后 90 秒首检，之后每小时），不挂托盘的 5 分钟刷新。线程醒来先读 `push_auto.json`，关着就直接返回。
2. 编排只在 `auto::run_due`：算出该补的日历日 → 检查凭证 → `prepare`（先把本机摄取跑到最新）→ `push::run_with(.., automatic = true, ..)`。筛选、打码、整场跳过、推送历史全是手动推送那一套，不另写；自动推送不按来源筛，推全部来源，不弹预览。`excluded_prefixes` 只在 `automatic` 时生效：路径等于前缀，或以 `前缀/`、`前缀\` 开头的会话和消耗记录不进入发送集，也不挡 `pushed_through`。手动推送忽略这份前缀。
3. 进度是单个游标 `pushed_through`（本机日历日，含）。只有「没有失败的会话、消耗记录没出错、登录没被拒」才推进；本机读不全而跳过的会话不挡进度。游标落后就一次补齐（最多 `MAX_CATCH_UP_DAYS` 天）。重新打开开关时游标清零，从昨天算起，关着的那些天不补。
4. 未登录、过期、被拒：不联网、不记历史，设置页从 `auto::panel` 读到 `login_notice`。
5. 与手动推送共用 `RunGuard`：正在推就让路，下个小时再看。
6. `push_auto.json` 与 `push_history.json` 一样不在备份白名单里。
7. 测试：`cargo test push_auto`（补推区间、默认关、凭证门、失败不推进游标）；文案纯函数在 `src/lib/pushRange.ts`。

完成：「推送协议」层命令、`cargo test push`、`cargo test remote_server`、`pnpm test` 与 `src-tauri` 全量测试绿。

## 远程服务

`server/`：axum + sqlx + PostgreSQL，独立 Cargo 项目，不在 workspace 里。部署文件在 `deploy/`。

1. **没有注册接口。** 账号只能由命令行 `mabiao-server create-admin` 或管理员接口创建；管理员接口只建成员。账号只停用不删除，停用时立即吊销该账号全部 token。账号运维、登出、改密、令牌/设备吊销、重启用、角色变更、重置密码、服务密钥（只读外部聚合 `AggregateReader`，禁止推送/写操作/读会话正文）与审计日志路由集中在 `server/src/account_routes.rs`。
2. 密码用 argon2id 哈希；token 是 256 位随机数，库里只存 SHA-256，有效期 30 天。登录对「账号不存在 / 密码错 / 已停用」返回同一个错误。
3. 数据隔离只有一个判定：`AuthedAccount::can_access`。每个按账号归属的数据接口先过它；管理员专属 handler 用 `AdminAccount` 参数。新增接口必须配「成员访问别人数据被拒」的测试。
4. 凡是 body 带 `protocol_version` 的请求（登录、两个推送接口）先过 `push_protocol::check_protocol_version`，新增这类接口要补不兼容版本的测试；错误体一律是 `push_protocol::ApiError`。
5. SQL 用运行时的 `sqlx::query`，不用 `query!` 宏，免得编译要连库。迁移在 `server/migrations/`，已有迁移文件不改，改 schema 只加新文件。
6. 测试连真 PostgreSQL（`DATABASE_URL`），`#[sqlx::test]` 每个测试一个临时库，连接用户要能建库。
7. 命令在 `AGENTS.md`；CI 的 `server` 作业同时 `docker build -f server/Dockerfile .`。

### 推送接收

接口：`POST /api/v1/push/session`、`POST /api/v1/push/usage`、`DELETE /api/v1/sessions/{id}`、`GET /api/v1/admin/coverage`。

1. 账号永远取自 token，body 里没有账号字段。会话键是 (账号, 设备, 来源, session_id)，同一个 `session_id` 在不同设备、成员、来源下是不同的行。
2. 会话整场覆盖：同键再推就替换整条（变长、变短都一样），events 存 JSONB，不做增量合并。
3. 消耗记录按 `usage_fingerprint` 去重（账号 + 设备 + 指纹唯一，`ON CONFLICT DO NOTHING`）。费用快照与定价来源按客户端发来的原样存，不改写；统一费用另算另存（见「团队价目与统一费用」）。`decode_ms` 为正才入库，重复指纹可以补上缺着的计时，不会把已有值清掉。`service_tier` 缺键时新行写标准档，冲突不改已存档位；键存在时（含空串）更新该列并按该档重算统一费用，不覆盖本机费用快照。一批里有一条非法就整批拒绝。
4. 项目：优先按规范化 git remote 归并（去凭据、协议、端口、大小写、`.git`，凭据不入库）。会话带 `git_remote_url`，消耗记录也可以带，空则仍按目录兜底，都没有则不挂项目。同一路径原先只有目录兜底、后来拿到 git remote 时，`projects::point_path_at` 把历史会话与用量一并改挂；已归到 git 项目的路径不降级，路径换了 remote 也只影响之后的推送，旧历史留在旧项目。原始路径保留在 `project_paths`。
5. 「最后推送时间」「已覆盖到哪天」由 `coverage.rs` 实时从数据算，不单独存，删除后自动跟着变。
6. 删除：成员删自己的，管理员删任意的（走 `can_access`）；只删会话，不动消耗记录和项目。服务端不自动删任何东西；桌面端本机删除不得触发远端删除。
7. 推送路由单独放宽 body 上限（`PUSH_BODY_LIMIT_BYTES`），消耗记录单批 ≤ `MAX_USAGE_RECORDS_PER_REQUEST`。
8. 收窄测试：`cargo test --manifest-path server/Cargo.toml --test push`。

### 团队价目与统一费用（`server/src/team_pricing.rs`、`usage_query.rs`）

接口：`GET /api/v1/admin/pricing`、`PUT /api/v1/admin/pricing/prices`、`DELETE /api/v1/admin/pricing/prices/{id}`、`POST /api/v1/admin/pricing/recompute`、`POST /api/v1/admin/pricing/snapshot/refresh`、`GET /api/v1/usage`。

1. 计价规则只在 `crates/pricing/`，服务端不另写：逐条一律走 `price_usage_cached`，不开签名模糊匹配（那是 Cursor 账号事件专用）。优先级：来源自带 `native_cost` > 团队价目精确匹配 > 按 model 兜底（团队价目或内置快照）> 未定价。改优先级先改那个 crate。
2. 生效价表 = 团队价目 + LiteLLM 快照，拼法 `effective_table` 与桌面端 `litellm::merge` 同一规则（团队配了某模型的任意单价，该模型就不再引入快照兜底；按 ASCII 小写 model 名排除，与桌面端一致）。快照文件与桌面端共用 `src-tauri/assets/litellm_prices.json`（`include_str!`），所以 Docker 上下文要带它，不要在 `server/` 另放一份。库里没有 `price_snapshot` 行时直接用这份内置快照；管理员 `POST …/snapshot/refresh` 才把它写入那一行，之后计价用库里的这份，直到下次刷新。
3. 统一费用存在 `usage_records.unified_cost` / `unified_pricing_source` / `unified_cost_source` 三列，**不覆盖**客户端的 `cost_snapshot` / `pricing_source`；查询接口两组并列返回。三列全空表示「没算过」。
4. 什么时候算：推送消耗记录入库时算；管理员改 / 删团队价目时，在同一事务里重算同名模型（不分大小写）已入库的记录，并写 `team_price_saved` / `team_price_deleted` 审计；`POST …/snapshot/refresh` 在同一把排他锁里写入内置快照、全量重算，并写 `price_snapshot_refreshed`；`POST …/recompute` 全量重算（不额外记审计）；`serve` 启动时补算「没算过」的旧数据。团队价目含 `cache_creation_1h` 和各口径 `*_above_200k`，重算结果必须与 `crates/pricing` 一致。
5. 推送消耗记录取咨询锁的共享锁，改价目与重算取排他锁（`lock_shared` / `lock_exclusive`）：重算期间进来的推送要等它提交，不会带着旧价目的结果落库后无人再算。新增写 `usage_records` 的路径要先取共享锁、用 `load_table` 读价表。
6. 价目接口全是管理员专属（`AdminAccount`）。`GET /api/v1/usage` 走 `can_access`：成员只看自己、指定别人的 `account_id` 得 403，管理员默认看全体；`from` 含、`to` 不含，`totals` 是过滤条件下的全部合计、不受分页影响。
7. 接口单价是每 token 的价格，范围 0 到 `MAX_PRICE_PER_TOKEN`，挡掉把「每百万 token」直接当每 token 填。管理网页按每百万 token 输入，提交前除以 1_000_000。网页可在价目行里原地修改，并用 `#/pricing?model=` 预填未定价模型。项目列表对管理员补上当前区间没有用量、但仍然有效的项目，方便改名或合并。
8. 收窄测试：`cargo test --manifest-path server/Cargo.toml --test pricing`。

完成：fmt、clippy、`cargo test --manifest-path server/Cargo.toml` 三条绿。

### 网页用的聚合、检索与告警（`server/src/summary.rs`、`sessions::list`、`session_http.rs`、`alerts.rs`）

接口：`GET /api/v1/usage/summary`、`GET /api/v1/usage/composition`、`GET /api/v1/usage`、`GET /api/v1/sessions`、`GET /api/v1/sessions/behavior`、`GET /api/v1/sessions/noise`、`GET /api/v1/sessions/export`、`GET /api/v1/sessions/{id}/export`、`GET /api/v1/work-timeline`、`GET/PUT /api/v1/admin/budgets`、`GET/POST /api/v1/admin/alerts/webhooks`、`DELETE /api/v1/admin/alerts/webhooks/{id}`、`POST /api/v1/admin/alerts/test`。

1. 聚合在服务端做，网页只展示。费用与 token 只对 `usage_records` 求和（统一费用、客户端快照并列），不另算价格；改计价先改 `crates/pricing/` 与 `team_pricing`。按来源另外并上已推送会话：没有消耗记录的来源仍出现，`session_count` 是会话数，token 与费用为 0。
2. 这些接口都走 `scope::Scope::resolve`（经 `AuthedAccount::can_access` 判定账号隔离并统一校验可选 `project_id`）：成员只看自己、指定别人的 `account_id` 得 403，管理员默认看全体；带了不存在、已合并或成员无数据的 `project_id` 一律得 404。新增同类接口要复用它并配越权测试。
3. `from` 含、`to` 不含，RFC 3339。summary 按天的日界由 `tz_offset_minutes`（-720 到 840，东为正）决定，默认 UTC。summary 每个维度最多 `MAX_BREAKDOWN_ROWS` 行，按统一费用从高到低。
4. 会话列表只给目录元数据，永远不带 `events` 与上下文清单；正文属于会话详情。列表时间是 `COALESCE(ended_at, started_at, pushed_at)`。
5. 工作时间线只铺已推送会话：按起止与区间**重叠**选（不是列表那种按结束时间落点），裁到本地日历日；当天 token / 费用只统计该场落在这天的消耗记录。不发明未推送的 Cursor 本机会话，不画账号用量或代码量。可选 `source` 精确匹配。最多 `MAX_SESSIONS` 场，超出标 `truncated`。
6. `GET /api/v1/usage/composition` 与消耗查询同一范围（账号、项目、from、to），一次给出 token 五口径的全量合计，以及按模型、来源、项目拆开。项目键是项目 id 的字符串，没有项目用空串。`unpriced_models` 只含 `unified_cost_source = 'none'`，三列都空的「没算过」不算未定价，最多 200 个模型，不从 `by_model` 的前几行里挑。网页的 token 构成走这个接口，不要把明细分页拉到浏览器里加总。
7. `GET /api/v1/usage` 另收可选精确过滤 `source`、`model`、`unified_cost_source`（`native` / `team` / `snapshot` / `none`）。`totals` 仍是该过滤下的全部合计，不受分页影响。这些过滤不进 summary，避免合计被明细筛选带偏。每行按（账号, 设备, 来源, session_id）左连 `sessions`，对上则带 `session_pk`，对不上为空。
8. `GET /api/v1/sessions/behavior` 统计已推送会话的语义事件，时间与会话列表相同，可按账号、项目过滤，不按消耗记录的 `occurred_at`。工具调用是 `kind = tool_call`；工具失败是 `kind = error` 且 `actor = tool`；失败率是工具失败 ÷ 工具调用，没有调用则为空。其它错误（`kind = error` 且执行者不是工具）单独计数，不进失败率。工具按 `name` 合并，空名字算「未命名」，按调用数、失败数、名字排序，最多 30 个，超出标 `tools_truncated`，合计始终是全量。这不是桌面端 Cursor 会话的失败率（那个是错误数除以轮次）。事件仍在 `sessions.events`，不另建表。
9. 收窄测试：`cargo test --manifest-path server/Cargo.toml --test summary`；时间线 `--test work_timeline`；构成、明细过滤与行为 `--test analytics`；账号运维与服务密钥 `--test account_operations` / `--test account_security`；全文检索、噪音与预算告警 `--test search_alerts` / `--test alert_grain`；权限隔离 `--test scope`。

### 会话详情、项目页与项目合并（`sessions::detail`、`project_admin.rs`）

接口：`GET /api/v1/sessions/{id}`、`GET /api/v1/projects/{id}`、`GET /api/v1/admin/projects`、`PUT /api/v1/admin/projects/{id}`、`POST /api/v1/admin/projects/{id}/merge`；`GET /api/v1/sessions` 另收 `project_id`、`generated_by_work_notes`，`/usage`、`/usage/summary` 另收 `project_id`。

1. 会话详情与删除同一条判定：先 `owner_of` 再 `can_access`，别人的会话 403，响应里不带正文。详情带事件、上下文清单（原样，证据层级与 `from_cache` / `has_injected_snapshot` 不改写）和本场消耗；本场消耗按（账号, 设备, 来源, session_id）对 `usage_records`，不混入别的成员同名 `session_id`。
2. 项目页是团队共享实体，与其它 6 个带 `project_id` 的只读接口共用 `scope::Scope`（`resolve_project` / `resolve`）：成员只看到自己在项目上的那部分，指定别人的 `account_id` 得 403，管理员看全体；成员只能访问自己有会话或消耗记录的项目（`project_admin::has_data_of`），否则 404，免得靠遍历 id 看到别人的仓库名与 remote；已被合并的项目一律返回 404。新增按项目的接口要复用 `Scope` 并补成员越权测试。
3. 合并不删项目行：被合并项目带 `projects.merged_into` 留着，`merged_into` 始终直指最终目标（再次合并时把原来指向被合并项目的别名一并改指新目标）。会话、消耗记录、`project_paths` 在同一事务里改挂目标。`projects::settle` 沿 `merged_into` 解析并对项目行加共享锁，合并对两行按 id 序加排他锁，所以在途推送先提交、之后的推送一定归到目标；归并键没变，同一个 remote 或同名目录再推送不会长出重复项目。
4. 改名只改 `name`，`find_or_create` 冲突时不碰它，再推送不会改回自动名字。已合并的项目不能改名（409）。合并要求双方都未被合并过（409）、不能合并进自己（400）、都存在（404）。三个管理员接口都用 `AdminAccount`。
5. 「码表生成」过滤是 `generated_by_work_notes`（`true` 只看、`false` 排除、不传不过滤），在 `SessionFilter` 里与范围条件一起生效，总数 `total` 也按它算。
6. 收窄测试：`cargo test --manifest-path server/Cargo.toml --test detail`。

### 管理网页（`server/web/`）

React + Vite + Tailwind，独立前端项目（自己的 `package.json` 与 `pnpm-lock.yaml`，不在根 pnpm 里，根 `pnpm lint` 忽略它）。TypeScript strict、禁止 `any`，单文件 ≤ 400 行由 eslint `max-lines` 卡。

1. 响应类型在 `src/api/types.ts`，与 `server/src/api.rs` 一一对应；改了服务端响应就同步改它。
2. 登录后 token 只放 `sessionStorage`。401 一律退回登录页；登录请求自己的 401 不算。
3. hash 路由（`#/overview`、`#/members`、`#/member/:id`、`#/projects`、`#/project/:id`、`#/sources`、`#/sessions`、`#/session/:id`、`#/timeline`、`#/pricing`、`#/alerts`），可带 `?range=&mode=` 查询串。服务端静态托管不做「未知路径回退 index.html」。成员越权的路由被 `lib/route.ts::allowedRoute` 拉回自己页面（项目页、来源页、全部会话、会话页与工作时间线成员也能进，数据范围由服务端判定；总览、成员管理、价目与预算告警只给管理员），真正的拦截仍在服务端。
4. 费用口径（统一价 / 客户端快照）只改展示，不重新请求。导出 CSV 两种费用都带；`lib/csv.ts` 会给以 `= + - @` 开头的文本加 `'`，防公式注入。
5. 会话详情的上下文清单按证据层级分组（`lib/context.ts::tierOf`）：只有 `injected` 层且清单不是来自缓存、有注入快照、条目带原文才写「已注入（原文）」；磁盘可能生效、来自缓存无原文、按磁盘重建都各用自己的说法，不得写成已注入。改说法要同步 `context.test.ts`。项目改名与合并只在项目页对管理员显示，成员不请求 `/admin/` 接口。
6. 服务端用 `--web-dir` / `MABIAO_WEB_DIR` 托管 `dist`（`router_with_web`）；镜像里已设好，镜像只拷贝 `dist`。调试构建（`cargo run -- serve`）若该目录上一级有 `vite.config.ts`，会自动 `vite build --watch`，保存源码后刷新浏览器即可；`MABIAO_WEB_WATCH=0` 关掉。发行构建不监视。静态托管测试：`cargo test --manifest-path server/Cargo.toml --test web`。
7. 在 `server/web/` 下跑：`pnpm install --frozen-lockfile`、`pnpm lint`、`pnpm test`、`pnpm build`。
8. token 构成与缓存命中率走 `GET /api/v1/usage/composition`。总览、成员页、项目页、来源页有消耗明细：按定价来源（全部 / 来源自带 / 团队价目 / 内置快照 / 未定价）、来源、模型筛选，每页 50 条。统一价 KPI 上的「未计入」把筛选设成未定价。未定价模型来自 `unpriced_models`；管理员可去 `#/pricing`，成员只筛到该模型。有 `session_pk` 的时间链到会话详情。成员列在总览始终显示，管理员在项目页和来源页也显示。项目列表只要构成，不铺明细，也不放行为面板。
9. 行为面板在总览、成员页、项目页，和费用 KPI 分开。失败率用行为接口的定义，没有工具调用时显示「—」。文案写明只统计已推送会话的语义事件，不是桌面端 Cursor 会话失败率。来源页和项目列表不放。
10. 成员页在会话列表上方列设备名、首次出现、最后出现，按最后出现从新到旧，不展示设备 ID。没有设备时写「还没有推送过的设备」。这一块自己的错误不替换整页。成员列表继续只显示设备数。接口是已有的 `GET /api/v1/accounts/{id}/devices`。
11. 来源显示名、品牌映射、品牌图形与确定性品牌图表色全部来自 `server/web/src/generated/{displayIdentity,brandMarks}.ts`（由 Rust `tests::display_identity` 同步生成，见 ADR 0028）。不要手改生成文件，不要另写来源/品牌手写表，也不要在 `server/web/src/assets/` 复制品牌位图或写跨目录 `node:fs` 测试。

完成：服务端三条命令绿，且网页四条命令绿。

## 样式

1. 按 `src/styles/` 分层、按域拆文件。入口 `src/styles.css` 只含 `@import`。桌面端支持 Obsidian 深色（默认）与 Warm Porcelain 浅色（`[data-theme="light"]`）双主题，新增颜色令牌需成对定义。
2. 单文件 ≤ 400 行，且样式树不得引用未定义的 CSS 自定义属性。门禁是 `src/lib/cssStructure.ts`（含 `findUndefinedCssVars`）+ Vitest。
3. 海报与 Wrapped 样式走「报告」。读 ADR 0016、0039。`pnpm test` 绿。

## 模型族生成快照

1. 模型族归类规则以 Rust `src-tauri/src/model_family.rs` 为权威，经快照测试生成 `src/generated/modelFamily.ts`（禁止手改）。
2. 改规则后两步刷新：`MABIAO_UPDATE_MODEL_FAMILY=1 cargo test --manifest-path src-tauri/Cargo.toml --lib tests::model_family::model_family_file_matches_committed_snapshot -- --exact`，再去掉环境变量重跑一次确认通过。

## Rust 模块边界

1. 生产代码 800 行软红线。`domain` 子模块全量 re-export。
2. Tauri command 注册列表留在 crate 根。纯重构保持 `store::ADAPTER_VERSION` 与 `CONVERSATION_ADAPTER_VERSION` 不变。
3. 读 ADR 0017。`cargo clippy` 与相关测试绿。
