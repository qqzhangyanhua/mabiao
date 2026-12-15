# 对话正文倒排切换 `unicode61` 与 CJK 2-gram 词元预处理（修订 ADR 0014）

ADR 0014 将 `conversation_events_fts` 收敛至 `content='', contentless_delete=1, detail='none', tokenize='trigram'`，有效控制了索引体积，但留下明确的搜索质量缺口：短于 3 个字符的查询无法走 trigram 倒排，导致中文双字高频词（「登录」「重构」「鉴权」「缓存」）静默降级为仅搜标题。

**决定**：修订 ADR 0014，保持 `content='', contentless_delete=1, detail='none'` 不存原文与位置表，将 `conversation_events_fts` 分词器切换为 `tokenize='unicode61 remove_diacritics 2'`，由 Rust 在写入与查询两侧执行统一词元预处理，召回后继续沿用回表精确子串复核：

1. **统一词元预处理**：对 CJK 字符（汉字/假名/谚文）切出重叠 2-gram 并保留尾字 1-gram，使 2 字中文词直接命中倒排；对 ASCII/数字标识符额外拆分 camelCase 词段（如 `useAuth` 保留原词并补 `use`、`auth`），保住代码标识符内嵌子串召回；对 URL 编码片段同时索引解码词元。
2. **查询护栏**：CJK 关键词达到 `≥ 2` 字符即走正文倒排；ASCII 关键词 `≥ 3` 字符走前缀匹配（`"word"*`），2 字符 ASCII 仅走精确词匹配（不发短前缀通配全扫），1 字符仍仅搜标题。
3. **平滑后台迁移**：迁移判据读取 `sqlite_master` 中 `conversation_events_fts` 建表语句的实际分词器（不依赖已落后于当前库版本的 `FTS_REBUILD_VERSION`）。后台迁移完成前，写入与查询两侧按实表分词器动态分派，保证旧倒排持续可用；迁移灌库时，内联正文事件经 Rust 分批预处理写入（不可纯 SQL `INSERT ... SELECT`），并调用 `mark_referenced_sessions_stale` 让后台补建线程从源文件重灌 ADR 0025 外置正文会话。

## 考虑过的做法

- **保留 `trigram`、另建一张专供 CJK 2-gram 的并行 FTS5 副表**：双表写入、双表维护与删除触发器翻倍，且仍无法利用 `unicode61` 缩小英文倒排体积。
- **使用第三方中文分词器（如 jieba / lindera）**：引入大体积词典与跨平台构建复杂度，且分词边界切错反而导致代码/术语漏召回；重叠 2-gram 对任意连续双字零漏召回且实现极简。
- **纯 SQL `INSERT ... SELECT` 灌新表**：跳过 Rust 预处理会导致 CJK 与 camelCase 词元缺失，使迁移后的内联历史会话仍搜不到双字中文。

## 后果

- 升级后首次启动由后台线程重建 `conversation_events_fts` 并回补 ADR 0025 外置会话倒排，期间旧倒排无缝服务查询，不阻塞主界面。
- 任意长度 `≥ 2` 的中文查询与常见驼峰/URL 片段均可稳定命中已索引正文，同时维持 `content='', detail='none'` 的紧凑稳态磁盘占用。
