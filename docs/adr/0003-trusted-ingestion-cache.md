# 可信摄取与可重建缓存

本地会话文件可能在写入中被截断、因工具升级改变格式，或在用户清理历史后消失。缓存若把解析失败当作成功，统计会在无提示的情况下少计；缓存若不对账，已删除会话又会永久留在统计中。

**决定**：摄取缓存采用“最后一次正确结果”语义。文件只有在完整读取和结构校验成功后，才替换该文件的旧消耗记录并更新缓存标记；失败文件保留旧记录并作为来源级诊断返回。每个 Source 扫描成功后，按本轮实际看到的路径对账：`ingest.rs` 调 `store::reconcile_source`，**已缓存但本轮未见的路径不再物理删除**，而是给对应 `usage_records` 打 `archived_at` 并清 `ingested_files` 指纹（见 ADR 0004）。缓存键除主文件元数据外，还包含适配器版本以及影响归一化结果的辅助输入指纹。

辅助输入目前包括：

- Kimi：`wire.jsonl` + `kimi.json`；新布局会话目录下的 `state.json`（文件存在时才进入指纹）
- Grok：`updates.jsonl` + `summary.json`，可选的 `events.jsonl` 使用文件元数据指纹，供响应计时
- OpenCode：`opencode.db` / `opencode-*.db` + 对应 `-wal`。没有库、改读 `storage/` 旧 JSON 时，辅助指纹是该会话的 `message/` 与 `part/` 文件元数据
- OMP：子代理 jsonl + 同名父会话 `{stem}.jsonl`（存在与否改变 `session_id` / `is_top_level`）
- dsh：旧版 `session.jsonl.zstd` 同目录是否存在 v4 副本 `session.v4.jsonl.zstd`（存在则旧文件解析为空，避免重复计数）
- Hermes、agy、Alma、Goose、Zed、Cherry Studio、Crush、Warp、ZCode：SQLite 主库 + `-wal`（`source_sqlite::wal_fingerprint`）。不算 `-shm`：它只是 WAL 索引，每次只读打开都会刷新它的 mtime，算进来就会让摄取自己的读取把下一轮判成已变化、每轮整份重解析
- Codex / Trae CLI：分叉 rollout（首条 `session_meta` 的 `forked_from_id`，否则 `parent_thread_id`）把同一扫描根里父 rollout 的元数据指纹算进侧车。父文件变化会让子文件重解析。非分叉文件侧车仍为空

设置页暴露来源健康信息，并提供单来源或全部缓存重建。重建通过使缓存标记过期来强制重解析；只有新结果验证成功后才替换旧记录，不修改任何来源文件，也不会先清空最后一次正确缓存。

## Consequences

- JSONL 任一非空行无效时，本次文件更新失败，不以残缺结果覆盖旧缓存。
- 单文件失败不会阻断其他文件和来源；报告标记为部分成功。该来源本轮只要出现失败，就**跳过归档对账**（`files_failed > 0` 时不调 `reconcile_source`），避免把「解析失败」误判成「文件已消失」。
- 来源扫描发生目录读取错误时不得做归档对账，避免把“无法读取”误判成“文件已删除”。
- 追加型日志在与当前解析规则兼容的缓存版本下若解析记录数下降，视为截断/异常并保留旧缓存。旧缓存版本与当前解析规则不兼容时，允许条数变少的成功解析覆盖（归一化规则升级的预期结果）。Kimi/Grok 辅助元数据损坏仍保留旧缓存。
- 主文件指纹包含大小、纳秒级修改时间及平台可用的 inode/ctime；辅助小文件使用稳定内容哈希，OpenCode 与上面各 SQLite 来源的 `-wal` 使用元数据指纹。
- 启动摄取与“重建全部”都会清理未知 Source 的可重建缓存，避免旧版本或损坏数据让所有统计查询失效。
- 修改**已有**适配器的归一化输出时必须递增 `ADAPTER_VERSION`，触发受影响来源旧缓存的自动重摄取。只加新 Source 时沿用现有版本。仍共用一个全局写入版本，各来源可以在 `store::usage_adapter_version_is_current` 接受已确认兼容的旧版本。v44 → v45 仅 Codex、Claude 和 Copilot Chat 需要重新解析，其他来源沿用未变化的缓存。v45 → v46 仅 Codex 与 Trae CLI 需要重新解析（分叉头部去重）；仍写着 v44 的缓存里，Codex、Claude、Copilot Chat、Trae CLI 不兼容，其余来源继续接受。Grok 零值过滤在该文件下次重解析时生效，v45 的 Grok 缓存仍视为当前。
- `usage.sqlite` 是可重建缓存；`prices.json` 是用户配置，不属于缓存重建范围。
