# 受控用户会话文件操作边界（修订 ADR 0010）

ADR 0010 仅授权唯一入口写入用户手写全局指令、纯 JSON CLI 凭证、Claude 状态栏钩子与一次性导出，并禁止直接改写第三方数据库。随着用户需要在多 AI 编程工具之间延续对话、清理低价值测试会话或在项目重命名后保留 Claude Code 历史，码表需要支持三类用户显式发起的会话文件操作：跨 Agent 会话流转（Session Carry）、会话回收站清理（Session Trash）与 Claude Code 项目目录迁移（`relocate-claude`）。

**决定**：在 `user_files` 内新增受控会话文件操作入口，修订 ADR 0010 白名单，仅允许操作经 `ScanEnv` 确认受信任的纯文件会话根（Claude / Codex / Grok / Pi / OMP 等 JSONL 或目录型会话源），并强制遵守五条红线：

1. **禁止直写第三方数据库**：Cursor `state.vscdb`、OpenCode / Hermes / Zed / Alma / Crush / Goose 等运行中数据库维持严格只读，不可移入回收站或迁移；跨 Agent 流转以 OpenCode 为目标时，仅在检测到本机 `opencode` 可执行文件的前提下通过官方 `opencode session import` CLI 委托导入。
2. **严禁永久删除（`rm`）**：回收站操作只把文件移入应用数据目录 `<app_data>/session-trash/<source>/<ts>-<id>/` 并写渐进式恢复清单（`session.json`），中途失败全量回滚；界面仅提供「恢复」与「在文件管理器中打开回收站目录」，不提供应用内彻底抹除。
3. **活跃写入保护与预览确认**：任何清理或迁移操作在执行前须通过 60 秒活跃写入窗口检查（`mtime`）与已知原生锁检查（如 `agy` `presence/*.lock`、Codex `thread-writer-locks`），且绝不在后台自动触发。Claude 项目迁移采用两阶段「预览 + SHA-256 文件状态绑定确认 Token」，先留字节级原件备份再原子切换，发布失败自动回滚。
4. **消耗账本零双计**：跨 Agent 流转写出的历史助手消息以 `<synthetic>` 标记且不带计费 token（Grok 目标省略 `usage` 与 `_meta.totalTokens` 字段），下轮摄取不产生重复消耗记录也不触发未定价诊断；移入回收站沿用 ADR 0004 归档语义保留历史用量，恢复原路径后自动对账不双计；Claude 项目迁移改变文件路径后，须在磁盘切换成功的同一 SQLite 事务中同步改键 `ingested_files`、`usage_records`（含 `source_file` / `project` / `canonical_project` 与已归档行）、`conversation_sessions`、`conversation_session_files`、`conversation_files` 五张表并重建 `usage_rollup`。
5. **远程推送指纹告知**：因推送指纹 `usage_fingerprint` 含 `source_file`（ADR 0026 不改算法），若用户已配置远程服务，Claude 项目迁移预览须明确提示「后续重推历史区间可能产生新指纹」。

## 考虑过的做法

- **允许应用内一键清空回收站（`fs::remove_file`）**：用户误删不可逆，与码表「对抗健忘与保守护数据」的设计原则冲突；交给系统文件管理器由用户自决更安全。
- **直接用 SQLite 写入 OpenCode / Cursor 数据库实现流转与删除**：容易在客户端运行期间破坏 WAL/索引或随上游 schema 变动损坏用户数据。
- **Claude 项目迁移只改磁盘、交由下次摄取自动扫描**：会触发 ADR 0004 归档旧路径并重新摄取新路径，导致整个项目的历史消耗被精确双计。

## 后果

- 新增受控会话文件操作必须经 `user_files` 统一入口并校验 `ScanEnv` 信任根，禁止任何命令或模块绕过直写。
- 会话回收站与迁移原件备份留在应用数据目录，不进入用户本机备份包，也不随推送上传。
