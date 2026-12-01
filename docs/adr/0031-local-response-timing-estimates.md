# 基于本机会话三锚点估算响应耗时

码表不挂本地反向代理，只能从各来源落盘的会话文件读取时间信息。绝大多数来源每轮只写一个时间戳，或是整块内容生成完才刷盘；直接拿相邻消息时间差充当首字响应时间，会把模型吐字耗时、本机工具执行耗时与人工等待一并算进去。

**决定**：在消耗记录（`UsageRecord` 与 `usage_records`）上仅持久化可空的 `ttft_ms`（触发点 $t_0 \to$ 首块点 $t_1$）与 `decode_ms`（首块点 $t_1 \to$ 完成点 $t_2$），不进入 `usage_rollup` 预聚合表，也不改变原有的 `occurred_at`、token 口径与推送指纹。仅当来源具备真实流式分块或阶段事件（首批为 `dsh`、`codex`、`trae`、`claude`、`qoder`、`qoder_cn`、`opencode`）且单轮满足 $t_0 < t_1 < t_2$ 时填值；同一请求若只有单行落盘或缺少独立分块时间（如 Claude 单块输出、OpenCode v2 内嵌块、`zcode` 及单时间戳来源），宁缺毋滥置空。

Codex 系（`codex`、`trae`）的 rollout 实际不写流式增量。新版在 `item_completed` 里给思考 / 回复项记 `started_at_ms`，更新的版本还在响应结束时写 `token_usage_record`：$t_0$ 取用户消息或工具结果，$t_1$ 取本次请求第一个思考 / 回复项的 `started_at_ms`（思考项写出即完成，所以它落在推理之后），$t_2$ 取 `token_usage_record`，没有就取最后一个模型输出项的写出时刻。`token_count` 常等工具跑完才写，排在下一次请求的起点之后，所以在用量记录或下一个起点处先结算，留给随后的 `token_count` 认领；用量记录与 `token_count` 对不上就不认领，`turn_aborted` 丢弃未结算的窗口。只有流式增量事件的旧格式，首字取第一块增量（含思考），出字窗口从第一块可见回复增量开始。

`agy` 不靠时间戳推算：`gen_metadata` 里每次生成的 `ChatModelMetadata` 自带首字等待（字段 11）与流式时长（字段 12，都是 `google.protobuf.Duration`），按 request id 直接写入 `ttft_ms` / `decode_ms`。

Grok 的 `turn_completed.usage` 按 prompt 记录用量。用 `updates.jsonl` 中同一 prompt 的首个流式块对齐到 `events.jsonl` 中已完成的轮次。首字取第一笔模型调用从 `waiting_for_model` 到 `first_token` 的耗时。单模型轮次且各笔调用均可对齐时，从 `apiDurationMs` 模型总耗时扣除每次首字等待，用整轮生成量算平均出字速度。缺少之后某次调用的首 token 或缺少模型耗时时，只显示可确认的首字。多模型、用量不完整或无法对齐的轮次留空。[Grok 会话事件定义](https://github.com/xai-org/grok-build/blob/2bdd1d6a6369de0e8c68132ea4539e9abd9e14a8/crates/codegen/xai-grok-session-events/src/types.rs) · [模型耗时记录点](https://github.com/xai-org/grok-build/blob/2bdd1d6a6369de0e8c68132ea4539e9abd9e14a8/crates/codegen/xai-grok-shell/src/session/acp_session_impl/turn.rs#L3368-L3395)

输出速度按 `生成量 / (decode_ms / 1000.0)` 派生，生成量按来源取（`Source::speed_uses_output_tokens_only`）：一般来源用 `output_tokens + reasoning_tokens`，补回部分适配器从 `output_tokens` 拆出的推理 token；`agy` 与 Codex 系只用 `output_tokens`。agy 的 thinking 已含在 output 里，且在流式窗口内生成（本机回归：流式时长随 thinking token 增长，首字等待不随它增长）；Codex 系的推理在首字之前就生成完，出字窗口只覆盖可见输出。展示统一加 `≈` 前缀并设防失真护栏：`0 < ttft_ms <= 600_000`；速度仅在 `decode_ms >= 200`、生成量 `>= 100` token 且结果 `<= 10_000 tok/s` 时展示，其余一律显示 `—`。

## 考虑过的做法

- 内置本地 HTTP/SSE 代理网关掐表。能覆盖更多来源，但破坏零配置只读边界，代理故障还会阻断用户正常对话。
- 用相邻两步时间戳差值估算单时间戳来源。一个总耗时无法拆开首字与吐字速度两个未知数，还会混入工具跑命令的耗时。
- Codex 首字直接用 `task_complete.time_to_first_token_ms`。它是整轮口径，从 `task_started` 起算，含会话准备时间，而且只覆盖一轮里的第一次请求。
- 用 Grok 整轮起止估算。整轮可以包含多次模型调用、工具与准备时间，无法据此推算单次速度。

## 后果

- 递增一次 `ADAPTER_VERSION`，本机已有历史会话在下次摄取时自动回填可估算轮次的耗时；加入 agy 自记耗时与 Codex 系 `item_completed` 锚点时再递增一次。
- 缺少计时事件的旧版 Codex 与 Grok 日志、Gemini CLI、Pi 及会话累计型来源在明细表显示 `—`。agy 很短的调用（流式不到 200ms 或不到 100 token）只显示首字、速度显示 `—`。
