# 探测结果：各来源 token 字段与 Usage Record 映射

实测时间：2026-08-16。Hermes 行于 2026-09-02 补入（详见 [`hermes.md`](hermes.md)）。只记录元数据字段位置，不摘录会话正文。

## 消耗记录 (Usage Record) 定稿

| 字段 | 类型 | 说明 |
|------|------|------|
| `occurred_at` | RFC3339 | 该轮发生时间 |
| `source` | 文本 | 来源：codex / claude / pi / omp / opencode / kimi / dsh / gemini / grok / qwen / factory / cursor_agent / copilot / hermes |
| `model` | 文本 | 模型 ID |
| `provider` | 文本 | 官方或中转；未知则为空 |
| `project` | 文本 | 工作目录（解码后的路径） |
| `session_id` | 文本 | 会话 ID |
| `source_file` | 文本 | 原始文件定位 |
| `input_tokens` | i64 | 输入 |
| `output_tokens` | i64 | 输出 |
| `cache_read_tokens` | i64 | 缓存读 |
| `cache_creation_tokens` | i64 | 缓存写/创建（5m+1h 合计，KPI 口径） |
| `cache_creation_1h_tokens` | i64 | 1h 缓存创建，已含在上一行；计价时单独乘 1h 单价 |
| `reasoning_tokens` | i64 | 推理 |
| `total_tokens` | i64 | 总量；来源未给时按各口径之和 |
| `native_cost` | f64? | 来源自带费用（pi / opencode / hermes 等） |

不含会话正文。

复跑探测：

```bash
cargo run --bin probe --manifest-path src-tauri/Cargo.toml
```

## sqlite schema

```sql
CREATE TABLE IF NOT EXISTS usage_records (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    occurred_at TEXT NOT NULL,
    source TEXT NOT NULL,
    model TEXT NOT NULL,
    provider TEXT NOT NULL,
    project TEXT NOT NULL,
    session_id TEXT NOT NULL,
    source_file TEXT NOT NULL,
    input_tokens INTEGER NOT NULL,
    output_tokens INTEGER NOT NULL,
    cache_read_tokens INTEGER NOT NULL,
    cache_creation_tokens INTEGER NOT NULL,
    cache_creation_1h_tokens INTEGER NOT NULL DEFAULT 0,
    reasoning_tokens INTEGER NOT NULL,
    total_tokens INTEGER NOT NULL,
    native_cost REAL,
    archived_at TEXT
);

CREATE TABLE IF NOT EXISTS ingested_files (
    path TEXT PRIMARY KEY,
    mtime_ms INTEGER NOT NULL,
    size INTEGER NOT NULL,
    source TEXT NOT NULL DEFAULT '',
    fingerprint TEXT NOT NULL DEFAULT '',
    adapter_version INTEGER NOT NULL DEFAULT 0
);
```

## 字段映射

| Source | 本机路径 | 是否含 token | 口径映射 | 模型 / provider / 项目 / 会话 | 去重口径 |
|--------|----------|:---:|----------|------------------------------|----------|
| Codex | `~/.codex/sessions` 与 `~/.codex/archived_sessions` 下 `**/*.jsonl`（及无明文孪生的 `*.jsonl.zst`） | 是 | 优先 `last_token_usage`。`input_tokens` 含缓存：入账 input = 原 input − cache read − cache write。cache read 取 `cached_input_tokens` 或 `cache_read_input_tokens`，不超过原 input；cache write 取 `cache_write_input_tokens`，不超过剩余，写入 cache_creation。output / reasoning / 厂商 total 原样。无 last 时先对 `total_token_usage` 做高水位差分，再拆输入 | 模型：`turn_context.payload.model` 或 `info.model`；provider：`session_meta.payload.model_provider`；项目：`session_meta.cwd`；会话：`session_meta.id` | 优先单轮 last；相同快照去重；全零跳过。分叉 rollout 在首个新 `turn_id` 之前，丢掉与同一扫描根父 rollout 检查点一致的复制 `token_count`；父文件元数据进侧车指纹 |
| Claude Code | `~/.claude/projects/<dashed-cwd>/<session>.jsonl` | 是 | assistant `message.usage`：input_tokens / output_tokens / cache_read_input_tokens / cache_creation_input_tokens（KPI 仍是 5m+1h 合计）；嵌套 `cache_creation.ephemeral_1h_input_tokens` 写入 `cache_creation_1h_tokens` 单独按 1h 单价计。费用：事件根级 `costUSD`（>0 才作 native_cost） | 模型：`message.model`；项目：目录名解码；会话：`sessionId` 或文件名 | `(message.id, requestId)` 一条（流式块收成一条；不同 requestId 分开；跨 transcript 同键只留路径更前的文件）；无 requestId 仍按 message.id。sidechain 回放另丢。全零跳过 |
| pi | `~/.pi/agent/sessions/<dashed-cwd>/*.jsonl` | 是 | assistant `message.usage`：input / output / cacheRead / cacheWrite / reasoning / totalTokens；费用：`usage.cost.total` | 模型：`message.model`；provider：`message.provider` 或最近的 `model_change.provider`；项目：session.cwd 或目录名；会话：session.id | 每条 assistant 一条；采用自带 cost |
| OMP | `~/.omp/agent/sessions/<dashed-cwd>/*.jsonl`（含子代理子目录 jsonl） | 是 | 同 Pi：assistant `message.usage`；费用：`usage.cost.total`。子代理 token 计入父会话 `session_id` | 模型：`message.model`；provider：`message.provider` 或 `model_change.model` 的 `/` 前缀；项目：session.cwd；会话：父会话 `session.id` | 每条 assistant 一条；全零跳过；对话目录不单独列子代理 |
| opencode | `~/.local/share/opencode/opencode.db` 与 `opencode-*.db` 的 `message.data`（数据目录：`OPENCODE_DATA_DIR` > `$XDG_DATA_HOME/opencode` > 默认；库文件可被 `OPENCODE_DB` 替换。没有库时读 `storage/message/<会话>/*.json`，字段相同） | 是 | assistant `tokens.input/output/reasoning`，`tokens.cache.read/write`；费用：`cost`（>0 才作 native_cost） | 模型：`modelID`；provider：`providerID`；项目：`path.root` 或 `path.cwd`；会话：`session_id` | 仅已完成 assistant（有 `time.completed`）；`session_v2.fork_session_id` 非空时丢掉 `seq ≤ fork_boundary` 的继承行；全零跳过 |
| kimi | `~/.kimi` 与 `~/.kimi-code` 的 `sessions/**/wire.jsonl`。旧布局 `sessions/<hash>/<uuid>/wire.jsonl`；新布局 `sessions/<工作区>/<会话>/agents/<agent>/wire.jsonl` | 是 | 旧：`StatusUpdate.payload.token_usage`（蛇形 input_other / output / input_cache_read / input_cache_creation），无模型。新：顶层 `usage.record` 的 `usage.inputOther` / `output` / `inputCacheRead` / `inputCacheCreation`（已经分开，不再减缓存），`time` 为毫秒，`model` 入账（含 `magpie/`）。零或负用量跳过 | 模型：旧记录空；新记录取 `model`。项目：`state.json` 的 `cwd` 或 `workDir`，否则 `kimi.json` 的 `work_dirs`，再否则旧布局用 hash 目录、新布局用工作区目录。会话：旧布局是 wire 父目录；新布局是 `agents` 的父目录，子代理文件共用 | 同一 `message_id` 的 StatusUpdate 只保留最后一次。`usage.record` 逐条入账。`state.json` 的 `forkedFrom` 非空时，只计最后一条顶层 `{"type":"forked"}` 之后的 `usage.record`；没有标记则只计 `createdAt` 之后的。StatusUpdate 不截断 |
| dsh | `~/.dsh/sessions/<dashed-cwd>/**/session.jsonl.zstd` 或 `session.v4.jsonl.zstd` | 是 | 解压后 `assistant/message.data.usage`：inputTokens / outputTokens / cacheReadTokens / reasoningTokens。忽略流式 `assistant/chunk` | 模型/provider：`data.message.source` 或最近 `request/header.config`；项目：session.cwd；会话：session.id | 只用最终 `assistant/message` |
| gemini | `~/.gemini/tmp/*/chats/session-*.json` | 是 | 消息 `type=gemini` 的 `tokens`：input / output / cached→cache_read / thoughts→reasoning / total。`logs.json` 无 token | 模型：`message.model`；项目：tmp 子目录名或 `projectHash`；会话：`sessionId` | 只收 `type=gemini`；全零跳过 |
| grok | `~/.grok/sessions/<url-encoded-cwd>/<session-id>/updates.jsonl` | 是 | 优先 `sessionUpdate=turn_completed` 的 `usage`：`inputTokens` 含 cache，入账 input = 原 input − cache read − cache write；`reasoningTokens` ⊆ `outputTokens`，入账 output = 原 output − reasoning。cache / reasoning 仍单独入账；`totalTokens` 原样；`costUsdTicks`（1 tick=1e-10 USD）→native_cost，不按拆后分项重算。无 `turn_completed.usage` 时才回退 `_meta.totalTokens`（仅上下文占用，total ≤ 0 跳过） | 模型：`usage.modelUsage` 的键，或 summary `current_model_id`；项目：url-decode 目录名；会话：目录 uuid | 每 prompt_id+model 一条（最后一次 turn_completed），不按 chunk / 上下文占用累加。拆分后没有可计费 token 的轮次不入账；见过 `turn_completed.usage` 就不再回退上下文占用 |
| qwen | `~/.qwen/projects/**/chats/*.jsonl`（`QWEN_DATA_DIR` 覆盖根）；`tmp/*/logs.json` 仍作对话源、无 token | 是（chats jsonl） | assistant `usageMetadata`：`promptTokenCount` 含 `cachedContentTokenCount` 时拆成裸 input；`candidatesTokenCount`→output；`thoughtsTokenCount`→reasoning；`totalTokenCount`→total。logs.json 仍空 | 模型：`model`；项目：`projects/<encoded>` 目录解码；会话：`sessionId` | 只收带 usageMetadata 的行；全零跳过 |
| factory | 优先 `<id>.jsonl` 行级 `tokenUsage`/`usage`；否则 `~/.factory/sessions/**/<id>.settings.json` 的 `tokenUsage` | 是（jsonl 有 usage 则轮级，否则会话累计） | 本机实测 jsonl 通常无 per-turn usage。有则按行入账（inputTokens / outputTokens / cacheCreationTokens / cacheReadTokens / thinkingTokens），不再叠 settings 累计。无则仍用 settings `tokenUsage`，`occurred_at` 取 jsonl 最后一条时间戳，缺时间戳才回落 `providerLockTimestamp` | provider：`providerLock`；项目：dashed 目录名解码；会话：`callingSessionId` 或文件名前缀 uuid | jsonl 有 usage 时按行拆时间；否则整场钉在最后一条 jsonl 时间（不是 provider lock）。jsonl 指纹进 sidecar，正文变更会重摄取 |
| Cursor | `~/.cursor/ai-tracking/ai-code-tracking.db` 的 `scored_commits` | 否（代码量） | `linesAdded`/`linesDeleted` / `composer*` / `tab*` / `human*` / `v2AiPercentage`。**不进入 Usage Record**。AI 占比只用 composer÷added | — | 独立代码量面板 |
| cursor-agent | 无头 stdout `stream-json`；本机 `store.db` / transcript 无 token | 是（仅 stdout） | `result.usage`：inputTokens / outputTokens / cacheReadTokens / cacheWriteTokens。reasoning / 费用：无 | 模型：`system.model`；项目：`system.cwd`；会话：`session_id` | 只取 `type=result`；同一 `request_id` 留 output 更大的一条。hook / 本机文件不可用 |
| copilot | `~/.copilot/session-state/<session-id>/events.jsonl` | 是（仅会话结束时，按模型累计） | `session.shutdown.data.modelMetrics.<model>.usage`：inputTokens / outputTokens / cacheReadTokens→cache_read、cacheWriteTokens→cache_creation。reasoning：无 | 模型：`modelMetrics` 的键；项目：`session.start.data.context.cwd`；会话：`session.start.data.sessionId`（缺失时退回父目录名） | 只取文件里时间最晚的一次 `session.shutdown`（会话续接会写多次，均为累计值，不能叠加）。详见 `docs/probe/copilot.md` |
| Hermes | `~/.hermes/state.db` 的 `session_model_usage` JOIN `sessions` | 是（模型级累计） | `input_tokens` / `output_tokens` / `cache_read_tokens` / `cache_write_tokens`→cache_creation / `reasoning_tokens`。费用：`cost_source` 非空且非 `none` 且 `actual_cost_usd > 0` 时取 `actual_cost_usd`。`estimated_cost_usd` 不用 | 模型：`session_model_usage.model`；provider：`billing_provider`；项目：`sessions.cwd`，空则 `git_repo_root`；会话：`session_id`；时间：`sessions.started_at`（unix 秒） | 主键六元组每行一条，同 session 多模型拆行。详见 `docs/probe/hermes.md` |
| Roo Code | VS Code 系 `User/globalStorage/rooveterinaryinc.roo-cline/tasks/<id>/ui_messages.json`（`ROO_TASKS_DIR` 可覆盖 tasks 目录） | 是（轮级） | `say=api_req_started` 的 `text` 嵌套 JSON：`tokensIn` 含 cache，入账 input = tokensIn − cacheReads − cacheWrites；`tokensOut`→output；`cacheReads`→cache_read；`cacheWrites`→cache_creation。费用：`cost > 0` 才作 native_cost | 模型：同目录 `api_conversation_history.json` 用户消息 `<model>` 标签按请求顺序配对；provider：`apiProtocol` 的 `/` 前缀；项目：`history_item.json` 的 `workspace`/`cwd`；会话：任务目录名；时间：消息 `ts`（毫秒） | 每条 `api_req_started` 一条；无模型名跳过；全零跳过 |
| Kilo Code | VS Code 系 `User/globalStorage/kilocode.kilo-code/tasks/<id>/ui_messages.json`（`KILO_TASKS_DIR` 可覆盖 tasks 目录） | 是（轮级） | `say=api_req_started` 的 `text` 嵌套 JSON：`tokensIn` 含 cache，入账 input = tokensIn − cacheReads − cacheWrites；`usageMissing=true` 跳过。费用：`cost > 0` 才作 native_cost | 模型：同目录 `api_conversation_history.json` 用户消息 `<model>` 标签按请求顺序配对；provider：`apiProtocol`，缺则 `inferenceProvider`；项目：`history_item.json` 的 `workspace`/`cwd`；会话：任务目录名 | 每条有效 `api_req_started` 一条；无模型名跳过；全零跳过 |
| amp | `~/.local/share/amp/threads/**/*.json`（`AMP_DATA_DIR` 覆盖根并拼 `threads/`） | 是（轮级） | 优先 `usageLedger.events`：`tokens.input` / `tokens.output`（input 已不含 cache）；cache 经 `toMessageId` 对助手 `usage.cacheCreationInputTokens` / `cacheReadInputTokens`。无 ledger 时回落 `messages[].usage` 的 inputTokens / outputTokens / cacheCreationInputTokens / cacheReadInputTokens。仅有 `total` / `totalTokens` 时写入 output。credits 不是美元，不写 native_cost | 模型：ledger `model` 或 `usage.model`；项目：`env.initial.trees[0].uri` 的 `file://`；会话：线程 `id`；时间：ledger / usage `timestamp` | 有 `usageLedger.events` 数组时只用 ledger。缺模型或时间戳跳过。空 `usageLedger: {}` 回落 messages |
| Zed | sqlite `threads.db`（`ZED_DATA_DIR` 覆盖数据根并拼 `threads/`；默认 Linux `~/.local/share/zed/threads`、macOS Application Support `Zed`、Windows `%LOCALAPPDATA%/Zed`） | 是（轮级；累计大于 map 时补 remainder） | `request_token_usage` 与 `cumulative_token_usage`：`input_tokens`（不含 cache）/ `output_tokens` / `cache_creation_input_tokens`→cache_creation / `cache_read_input_tokens`→cache_read。未知 `data_type` 跳过。费用：无 | 模型：`model.model`；provider：`model.provider`；项目：`initial_project_snapshot` 的 worktree `abs_path`；会话：线程 `id`；时间：行 `updated_at` | 每用户消息键一条；累计大于 map 求和时补 `cumulative-remainder`。全零跳过 |
| Cherry Studio | Electron userData `cherrystudio.sqlite` 的 `ai_usage_record` | 是（轮级） | 优先 `no_cache_tokens`，否则 `input_tokens − cache_read − cache_write`。`output_tokens` / `reasoning_tokens` / `cache_read_tokens` / `cache_write_tokens`→cache_creation。费用：`cost > 0` 且 `cost_currency` 为 USD | 模型：`model_id` 或 `model_name`；provider：`provider_id` 或 `provider_name`；项目：`source_name`；会话：`message_id` 或 `request_id`；时间：`created_at`（unix 毫秒） | 每行一条；无模型名跳过；全零跳过 |
| OpenClaw | `$OPENCLAW_STATE_DIR/agents/*/sessions/*.jsonl`（默认 `~/.openclaw`，另扫 `~/.clawdbot`；含 reset/deleted 归档） | 是（轮级） | assistant `message.usage`：`input` 已不含 cache；`output` / `cacheRead` / `cacheWrite` / `reasoningTokens`。费用：`usage.cost.total > 0` | 模型：`message.model`；provider：`message.provider`；项目：session `cwd`；会话：session `id` 或文件名 | 每条 assistant 一条；全零与 `delivery-mirror` 跳过；checkpoint / bak / trajectory 不发现 |
| CodeBuddy IDE | `CodeBuddyExtension/Data/**/history/<session>/<conversation>/messages/*.json` | 是（会话累计） | 最新助手消息 `extra.statsSnapshot`：`cacheMissTokens`→input、`cachedInputTokens`→cache_read、`lastOutputTokens`→output、`thinkingTokens`→reasoning、`cacheWriteTokens`→cache_creation。`credit` 是积分，不进 native_cost | 模型：`extra.modelId`；项目：用户消息 `Workspace Folder`；会话：conversation 目录名 | 每会话一条；无 modelId 或全零跳过 |
| Crush | `{data_dir}/crush.db`；项目清单 `~/.local/share/crush/projects.json`（`CRUSH_GLOBAL_DATA` 可覆盖） | 是（会话累计） | `sessions.prompt_tokens`→input，`completion_tokens`→output。无 cache / reasoning 拆分。费用：根会话 `cost > 0` 写入 `native_cost`。子会话（`parent_session_id` 非空）不入账 | 模型 / provider：该会话 `messages` 里最近一条非空 `model` 的 assistant；项目：`projects.json` 的 `path`；会话：`sessions.id`；时间：`updated_at` unix 秒 | 每个根会话一条。无模型名跳过 |
| Aider | 用户 `--analytics-log` 的 JSONL（默认只认 `~/.aider/analytics.jsonl`；`AIDER_ANALYTICS_LOG` 可覆盖）。不读 conf | 是（仅 `message_send`） | `properties.prompt_tokens`→input，`completion_tokens`→output，`total_tokens`→total。无 cache / reasoning。费用：`properties.cost > 0`（不是累计 `total_cost`） | 模型：`main_model`；空 / `None` / `*/REDACTED` 跳过；provider：模型 `/` 前缀；会话：`user_id`；时间：`time` unix 秒 | 每条 `message_send` 一条 |
| Warp | `warp.sqlite` 的 `agent_conversations.conversation_data`（Linux `~/.local/state/warp-terminal`；macOS Group Container Stable/Preview；Windows `%LOCALAPPDATA%/warp/Warp/data`；`WARP_HOME` 可覆盖） | 是（会话累计） | `conversation_usage_metadata.token_usage[]`：`warp_tokens`（旧字段 `total_tokens` 别名）+ `byok_tokens` + `custom_endpoint_tokens` 之和。无 input/output/cache/reasoning 拆分，未拆分总量记入 input 与 total。`credits_spent` 是 Warp credits，不是 USD，不写入 native_cost | 模型：`model_id`（空则跳过）；provider：`warp` / `byok` / `custom` 取最大桶；会话：`conversation_id`；时间：`last_modified_at` | 每会话每模型一条。空 `token_usage` 跳过 |
| Windsurf | `User/acp-events/*.ndjson`（Devin Desktop / Windsurf；`WINDSURF_ACP_HOME` 可覆盖） | 是（会话累计） | `notification.sessionUpdate=usage_update` 的 `_meta`：`cognition.ai/inputTokens`（累计，含 cache read）→ 入账 input = 原 input − cachedRead；`cachedReadTokens`→cache_read；`cachedWriteTokens`→cache_creation；`outputTokens` 逐步相加。无 reasoning。native_cost 无 | 模型：`_meta["cognition.ai/model"]` 或 `generation_model`；空 / `adaptive` 整文件跳过；provider：`cognition`；会话：文件名；时间：`created_at` | 每个 ndjson 一条。不读加密 Cascade `.pb` |

## dsh 解压后结构

`session.jsonl.zstd` 为 zstd 压缩 jsonl。首行 `type=session`（id / cwd / createdAt）。后续事件含 `request/header`（provider/model）、流式 `assistant/chunk`（带 usage）、最终 `assistant/message`（`data.usage` + `data.message.source`）。统计只取最终 message。

新版 dsh 把会话写成 `session.v4.jsonl.zstd`（首行 `session.version=4`），字段与上面一致；`assistant/attempt` 里的 usage 块恒为 0，不取。旧版升级后同目录会同时留着 `session.jsonl.zstd`，内容是 v4 的旧副本：适配器仍发现旧文件，但同目录有 v4 时把旧文件解析为空，避免与 v4 重复计数（旧记录已归档仍计数，见 ADR 0004）。2026-09-21 之后的会话只有 v4 文件。
