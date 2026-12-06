# 统一只读 CLI / MCP 子命令，不内置本地 OTLP 监听端口

各大 AI 编程 CLI 陆续支持向本地端口推送 OpenTelemetry 数据，同时用户希望在终端状态栏、脚本与 AI 代理会话中直接查询码表的本机统计。若为采集引入常驻 `127.0.0.1:4318` OTLP HTTP 监听服务，码表就会从「零配置只读扫描落盘文件」变成常驻网络守护进程并要求改写外部客户端配置。

**决定**：

1. **不内置任何本地 OTLP 或代理监听端口**，新来源覆盖继续只走只读本地文件适配器（ADR 0001 / 0002 / 0031）。
2. **在主二进制 `mabiao` 上统一收拢 CLI 子命令**（`statusline | quota | stats | search | export | push | mcp`，保留 `mabiao-quota` 兼容入口）。所有查询类子命令与 `mabiao mcp`（stdio 传输）一律通过 `store::open_readonly` 打开本机 SQLite，物理隔离并不读取任何密钥文件（`quota_account_secrets.json`、自定义提供商密钥、`remote_server_token.json`）。
3. **`mabiao mcp` 默认不暴露会话正文**：默认仅注册聚合用量、官方额度缓存、会话目录元数据与会话体检工具；读取单场对话事件正文的工具须由用户显式传入 `--allow-body` 才予注册。

## 后果

- 终端脚本与外部代理可在主窗口运行期间无锁并发读取同一份 WAL 库，不会触发写入或密钥泄漏。
- 加密库、LevelDB 或仅靠网络监听才能采集的来源不在本机适配器范围内。
