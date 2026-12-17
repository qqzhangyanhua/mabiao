# 额度账号存在应用自己的密钥文件里

官方额度原先只读各客户端已经写下的登录态。用户还需要把同一台机器上的多个登录分开看，并且给 Codex、Copilot 一个不改客户端文件的授权入口。

**决定**：额度账号 (Quota Account) 是官方额度维度里可单独开关、可改名的一条登录。标识形如 `acct:<slug>:<hex>`。配置在 `quota_accounts.json`，密钥在 `quota_account_secrets.json`（0600）。密钥不进备份，也不进推送。

来源有三种：

- **导入凭证快照**：从当前本机登录、用户显式选择的凭证文件或粘贴的凭证 JSON / 令牌抄一份快照。Antigravity、Droid、Cursor 的默认本机导入路径与零配置取数共用同一条发现顺序（Antigravity 先 macOS 钥匙串再 `state.vscdb`；Droid 先登录钥匙串再 keyfile 再 `auth.json`；Cursor 先 `state.vscdb` 明文 JWT，加密时再回落 `cursor-agent` 登录钥匙串 `cursor-access-token` 与 `~/.cursor/auth.json`）。指定了文件/目录的导入、粘贴导入和隔离目录都不碰钥匙串，报错信息不回显原始密钥。
- **隔离目录**：只登记路径，不把长期密钥复制进应用密钥文件。
- **应用内授权**：支持 Codex PKCE、Copilot 设备码和 Antigravity Google 浏览器 OAuth（PKCE + 本地回环回调）。会话只写应用密钥文件（不存 `id_token`）。仓库不存放 `client_secret`；Antigravity 的 OAuth 客户端始终在运行时从本机安装里扫描（不落盘进密钥文件）。

客户端文件、钥匙串条目和第三方数据库在自动拉取、导入和后台刷新期间保持只读。仅在用户显式点击「设为当前 / 切换 CLI / 切换 AGY / 切换」时，允许通过 ADR 0010 专用入口（mtime 校验 + 0600 写前备份 + 0600 原子替换）覆盖纯 JSON CLI 凭证文件（Codex、Claude 保留 `mcpOAuth` 同级键、Grok、OpenCode 仅合并 `opencode-go`、Cursor CLI；macOS 上 Cursor CLI 同步更新 `cursor-agent` 的 `cursor-access-token` 钥匙串条目，Claude Code 同步更新 `Claude Code-credentials` / 自定义目录哈希对应钥匙串条目并保留 `mcpOAuth`），以及跨平台将 Antigravity 账号切入 AGY / 2.7+ 系统凭据库（legacy 槽位为 macOS 钥匙串 `gemini`/`antigravity`、Linux `secret-tool`、Windows Credential Manager `gemini:antigravity`；当本机启用 `agy 1.5.30+` unified 会话标记 `~/.gemini/antigravity-unified-session` 或 `~/.gemini/antigravity-cli/antigravity-oauth-token-unified-session` 且未被 `AGY_UNIFIED_LOGIN=0` 关闭时，优先读写并切换 `antigravity-unified` 槽位并在 legacy 槽位已存在时同步更新，写后执行回读校验且在已有活跃系统凭据写入失败时禁止降级假成功）并同步更新已存在的 `~/.gemini/jetski-standalone-oauth-token`、`~/.gemini/antigravity-cli/antigravity-oauth-token` 与 `~/.gemini/antigravity-cli/antigravity-oauth-token-unified` 回退文件，且切换前会自动抓拍尚未纳管的原登录态快照以防丢号；第三方数据库（Cursor / Antigravity / Windsurf 的 `state.vscdb` 等）始终只读，IDE 平台多账号通过隔离目录 `--user-data-dir` 多开或复制启动命令支持。指纹用来去重，也用来判断「这就是当前本机登录」：对上了就读现场凭证，不花已保存的 refresh token。access token 会轮换，有稳定主体或 refresh token 时不用它做指纹。

## 后果

- 恢复备份后配置还在，应用内授权的密钥不在，对应行是待办而不是取数失败。
- 零配置取数与后台刷新的只读边界不变。切号写入仅由用户显式触发并受 ADR 0010 备份保护，切号前自动备份原文件并保留未纳管的当前登录态。
