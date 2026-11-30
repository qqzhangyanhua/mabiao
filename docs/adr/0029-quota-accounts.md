# 额度账号存在应用自己的密钥文件里

官方额度原先只读各客户端已经写下的登录态。用户还需要把同一台机器上的多个登录分开看，并且给 Codex、Copilot 一个不改客户端文件的授权入口。

**决定**：额度账号 (Quota Account) 是官方额度维度里可单独开关、可改名的一条登录。标识形如 `acct:<slug>:<hex>`。配置在 `quota_accounts.json`，密钥在 `quota_account_secrets.json`（0600）。密钥不进备份，也不进推送。

来源有三种：

- **导入凭证快照**：从当前本机登录、用户显式选择的凭证文件或粘贴的凭证 JSON / 令牌抄一份快照。Antigravity、Droid、Cursor 的默认本机导入路径与零配置取数共用同一条发现顺序（Antigravity 先 macOS 钥匙串再 `state.vscdb`；Droid 先登录钥匙串再 keyfile 再 `auth.json`；Cursor 先 `state.vscdb` 明文 JWT，加密时再回落 `cursor-agent` 登录钥匙串 `cursor-access-token` 与 `~/.cursor/auth.json`）。指定了文件/目录的导入、粘贴导入和隔离目录都不碰钥匙串，报错信息不回显原始密钥。
- **隔离目录**：只登记路径，不把长期密钥复制进应用密钥文件。
- **应用内授权**：只有 Codex PKCE 和 Copilot 设备码。会话只写应用密钥文件。仓库不存放 `client_secret`；Antigravity 的 OAuth 客户端仍在运行时从本机安装里扫描。

客户端文件、钥匙串条目和第三方数据库保持只读。指纹用来去重，也用来判断「这就是当前本机登录」：对上了就读现场凭证，不花已保存的 refresh token。access token 会轮换，有稳定主体或 refresh token 时不用它做指纹。

## 后果

- 恢复备份后配置还在，应用内授权的密钥不在，对应行是待办而不是取数失败。
- 零配置取数的只读边界不变。新增的写入只发生在应用自己的密钥文件。
