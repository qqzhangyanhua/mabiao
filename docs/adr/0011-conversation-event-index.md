# 对话事件正文进入本地索引

截至 ADR 0003，本应用的性格是：消耗记录进可重建的 sqlite 缓存，对话正文只留在各 Source 的源文件里。打开会话时现场解析源文件，目录索引只存会话行和父子关系摘要。这条原则挡住了「把用户的对话全文写进库」——备份、设置页的「重建缓存」、以及「缓存丢了可以再扫一遍」都建立在「库里没有正文」之上。

会话详情分页把这条原则推翻了。一条本机最大的 Codex 会话：源文件 114 MB，解析出约 8 万条事件，整份序列化超过 150 MB。继续「正文只留在源文件」意味着每次打开、每次跟随、每次点「加载全文」都把整份文件重新解析一遍。要按页读取，就必须在摄取时把归一化后的事件写进本地索引。

**决定**：对话事件的正文进入 `usage.sqlite` 的事件索引表。每条存 `text`、种类、参与者、时间、附件元数据和能力/内容状态，**不存** `details`。`details` 实测是正文的两倍体积，却只在用户展开折叠块时才看。索引是纯派生缓存：源文件仍是权威，库可以删掉后按可信摄取语义重建。

本决定只改缓存里装什么，不改「谁的文件能写」：

- **ADR 0003（可信摄取）**：仍然适用。某会话有源文件解析失败时，该会话保留上一代索引，不用残缺结果覆盖。索引行带 `index_generation` 代次标记；全部源文件都无阻塞性问题之后，才把该会话的上一代删掉。
- **ADR 0010（写用户文件）**：不适用。事件索引写的是本应用自己的 `usage.sqlite`，不是用户主目录里由其它 Source 维护的文件。对话正文不会因为进了索引就被写回源文件，也不会进入用户拥有的任何路径。

备份产物不携带 `conversation_events` 表，并清空 `event_index_generation`。事件索引是纯派生缓存，恢复后由 `open_db` 建空表、再由渐进补建重建；回退路径保证补建期间详情仍可用。备份因此仍只装消耗记录与短标题，不含对话正文。

## Consequences

- 数据库体积会明显上升（本机全量约从 125 MB 到 1 GB 量级）。这是按页读取必须付的代价。
- 递增对话适配器版本会使既有索引按会话失效；启动摄取不再因此重解析全部源文件，改由后台按 `ended_at` 倒序补建。`adapter_version = 0` 仍是「重建缓存」的强制重解析哨兵。
- 详情读取按会话就绪分流：已索引走索引（不带 `details`），未索引回退整份解析；回退路径长期保留，因此索引出错时有降级开关。
- 目录索引继续只留会话行和父子关系，不在扫描阶段囤积整份 `ParsedConversation`。

## 修订：事件行不再逐行存路径与工具名索引

上面「约从 125 MB 到 1 GB 量级」的估计对事件表本身是准的（真实库 106 万行、1.1 GB），但里面有两块是数据结构问题，不是「对话太多」：

- 每行都存一条会话源文件的绝对路径。真实库里 `source_file` 一列 123 MB，而路径的去重基数只有 4124 条、平均 123 字符。**改为 `conversation_files(file_id, path)` 字典 + 事件行只存 `file_id`**，123 MB 降到 580 KB。
- 目录「按工具名筛选」靠事件表上一条 `(source, session_id, generation, kind, actor, name)` 的宽索引回答，在百万行上要 83 MB。这个查询问的其实是「这个会话用过哪个工具」，是每会话每工具一行的事实。**改为 `conversation_session_tools` 汇总表**，真实库 13672 行、868 KB，`EXISTS` 直接查小表。

汇总表的语义只写一份 SQL（`store::conversation_session_tools_sql`），迁移、整份重建、增量追加都调它，聚合始终覆盖该代次的全部事件，所以重跑是幂等的。三个标志位对应目录的三种筛法：`is_tool_event`（tool_call/tool_result）、`is_call`（工具名下拉）、`is_failure`（kind=error 且 actor=tool）。

迁移是对既有缓存原地做的，不重新解析源文件，因此**不**递增 `CONVERSATION_ADAPTER_VERSION`；事件内容与顺序逐条不变。事件表要整份复制、外置 content 的倒排 `rowid` 会全部重排，所以倒排在同一个事务里连带重建，提交之前读连接看到的仍是完整的旧快照。真实库上迁移约 83 秒、随后一次性 VACUUM 约 17 秒，整库 4.6 GB → 1.5 GB（含 ADR 0014 修订的倒排瘦身）。

**没有做**（决策当时）：`event_id` 仍是 `base64url(绝对路径):行号`，在真实库里占 156 MB（79% 的行是这个形态）。改成路径哈希能省约 120 MB，但那是适配器输出变了，按本仓库的规矩要递增 `CONVERSATION_ADAPTER_VERSION`、重新解析每一个会话的源文件——为 120 MB 去重读几个 GB 源文件不划算。下次某个适配器改动本来就要强制重索引时，顺路带上即可，那时它是免费的。

> **2026-12-06 修订**：上文的库内 `event_id` 全文存储已被 ADR 0025 取代。对外 ID 仍是同一个字符串；能由 `file_id` 与行号推导的部分不再重复存全文。适配器输出没变，因此没有为这件事递增 `CONVERSATION_ADAPTER_VERSION`。

## 对话记录适配来源（2026-09）

`conversation::CONVERSATION_ADAPTERS` 覆盖 **39 个** Usage Source（与 `Source::ALL` 一致）：codex、claude、cursor_agent、dsh、factory、kimi、grok、pi、omp、gemini、opencode、qwen、copilot、qoder、qoder_cn、cline、workbuddy、zcode、alma、codebuddy、codebuddy_ide、trae、goose、hermes、agy、roo、kilo、amp、zed、cherry、openclaw、crush、aider、warp、windsurf、cline_ide、continue_dev、copilot_chat、kiro。Cline IDE、Continue、GitHub Copilot Chat 与 Kiro 是新来源首次索引，不递增版本号。新增 hermes 与 agy 是新来源首次索引，不递增版本号。Roo Code / Kilo Code 读 VS Code 系 `globalStorage/rooveterinaryinc.roo-cline/tasks/<id>/api_conversation_history.json`，同样是新来源首次索引，不递增版本号。Amp 读 `threads/*.json` 的 `messages`，同样是新来源首次索引，不递增版本号。Zed 读 `threads.db` 的 zstd/json 线程 blob（`parent_id` 非空不算顶层），同样是新来源首次索引，不递增版本号。Cherry Studio 读 `cherrystudio.sqlite` 的 `topic` + `message`（`role = root` 与已删除行不进目录），同样是新来源首次索引，不递增版本号。OpenClaw 读 `agents/*/sessions/*.jsonl`（含 reset/deleted 归档），同样是新来源首次索引，不递增版本号。CodeBuddy 读 `~/.codebuddy/projects/**/*.jsonl`（OpenAI Responses 形态），子代理不进目录；同样是新来源首次索引，不递增版本号。CodeBuddy IDE 读 `CodeBuddyExtension/Data/**/history/**/messages/*.json`，同样是新来源首次索引，不递增版本号。Crush 读 `projects.json` 指向的各项目 `crush.db`（`parent_session_id` 非空的子会话不进目录），同样是新来源首次索引，不递增版本号。Trae CLI 读 `~/.trae/cli/sessions` 与 `archived_sessions` 的 Codex rollout（含 `.jsonl.zst`），同样是新来源首次索引，不递增版本号。Goose 读 `sessions.db` 的 Codex 无关 SQLite 会话（`hidden` 不进目录），同样是新来源首次索引，不递增版本号。Warp 读 `warp.sqlite` 的 `agent_conversations`，本机不存助手回复，目录为空；同样是新来源首次索引，不递增版本号。Windsurf / Devin Desktop 读 `User/acp-events/*.ndjson`，没有完整会话正文，目录为空；同样是新来源首次索引，不递增版本号。agy 的 `step_payload` 字段号来自本机真实库的结构探测，不是官方 schema；工具结果未解析。索引版本哨兵为 **`CONVERSATION_ADAPTER_VERSION` = 20**（独立于 `store::ADAPTER_VERSION`）；本代补 Gemini `type: compression` 压缩边界与 `inlineData` 本机图片（远程 http 标为不支持、不加载），以及既有的 Qwen `projects/**/chats/*.jsonl`，以及既有的 OpenCode 2 / Gemini `session-*.jsonl` / Codex `.jsonl.zst`，并把 Droid `callingSessionId` 子代理挂到父会话；dsh v4 的 `session/end-seed` 是写盘时刻而非会话活动，不再计入会话起止时间（只改 dsh 的 `revision`，不递增版本号，避免全部来源整库重索引）；Kimi Code 的 wire 用毫秒 `time`（metadata 用 `created_at`）以及 `turn.prompt` / `context.append_loop_event` 的 `content.part`，对话记录按这套投影用户原话、思考和回复，注入与记账行不入正文（只给 kimi 的 `source_revision` 加 `:wire-v2`，不递增版本号）；OpenCode 正文跳过 `synthetic` / `ignored` 文本，工具结果在 `state.output` 为空时补上 `state.content`，并且没有库时改读 `storage/` 旧 JSON。OpenCode 整库快照当时每轮都重写事件，因此这处归一化不递增版本号，避免把其它来源整库重索引；现在库不变就跳过（ADR 0027），OpenCode 归一化输出再变时改 `conversation/opencode.rs` 的 `INDEX_REVISION`（只进 OpenCode 修订号），同样不递增本版本号；纯重构不得改动，改动意味着事件归一化输出变了。

## 修订：启动摄取不再同步写事件（ADR 0027）

摄取拆成用量阶段与对话目录阶段后，启动摄取、托盘刷新、自动推送的本机刷新都不再同步写事件。对话目录阶段遇到需要整份解析的会话，只写会话行与会话文件清单，并置 `event_index_dirty = 1`；事件由后台补建重建，用户打开过的会话优先。就绪定义因此加一条：`event_index_dirty = 0`。代次语义、回退路径和「重建缓存」一次性写事件不变。备份产物把该列置 0。详见 ADR 0027。
