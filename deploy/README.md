# 部署远程服务

一个部署对应一个团队（ADR 0026）。

```bash
cp deploy/.env.example deploy/.env      # 改 POSTGRES_PASSWORD
docker compose -f deploy/docker-compose.yml --env-file deploy/.env up -d --build
```

镜像是 `ghcr.io/qqzhangyanhua/mabiao-server`。标签是不带 `v` 的版本号，以及 `latest`。
`MABIAO_VERSION` 决定 compose 拉哪一版，默认 `0.2.0`。`up --build` 仍在本地构建并打上这个名字。
健康检查跑 `mabiao-server health`：它请求本机 `/healthz`，自己不打开数据库。

`POSTGRES_PASSWORD` 可以含 `@ : / # %`。compose 把它放进环境变量，服务再百分号编码后拼连接串。
不要把密码写进 `DATABASE_URL`。设置了 `DATABASE_URL` 时以它为准。

## 建第一个管理员

没有注册接口，第一个管理员只能在服务端命令行建：

```bash
docker compose -f deploy/docker-compose.yml --env-file deploy/.env \
  run --rm server create-admin --account admin
```

终端里会提示输入两遍密码（至少 8 个字符）。非交互时设 `MABIAO_ADMIN_PASSWORD`，或从 stdin 传一行。
之后管理员可在管理网页或通过接口管理成员账号（建成员、停用/重启用、改角色、重置密码）；服务端命令行也提供 `list-accounts`、`reset-password`、`reactivate-account`、`set-account-role` 应急子命令。

## 管理网页

服务镜像自带管理网页（`server/web/`），和 API 同一个端口：浏览器打开服务地址即可，用管理员或成员账号登录。
成员只能看到自己推送的数据，管理员看全员、建 / 停用成员、查看每个成员的最后推送时间与已覆盖到哪天、维护团队价目、检索全部会话，并可配置服务密钥（只读外部看板）与团队/项目预算 Webhook 告警（飞书 / 企业微信 / 钉钉 / Slack）。

网页由 `MABIAO_WEB_DIR` 指向的构建产物目录托管（镜像里已设好）。不设这个变量，服务就只提供 API。
本地 `cargo run -- serve`（调试构建）会监视 `server/web` 并写进该目录，改完刷新浏览器即可，不用每次手动 `pnpm build`。`MABIAO_WEB_WATCH=0` 关掉监视。要热更新就不要设 `MABIAO_WEB_DIR`，另在 `server/web/` 里 `pnpm dev`（把 `/api` 代理到 `127.0.0.1:8080`）。

## TLS

服务只监听明文 HTTP，且 compose 只把端口绑在 `127.0.0.1:8080`。桌面端接受 http 与 https。
要对局域网或公网开放，改端口绑定；需要加密时再在前面放 Caddy / nginx 终结 TLS。

使用反向代理时，可以给 `mabiao-server serve` 传 `--trusted-login-proxy <IP>`，或为服务进程设置 `MABIAO_TRUSTED_LOGIN_PROXY`。填写服务实际看到的代理对端 IP，并让代理覆盖客户端传入的 `X-Forwarded-For`，或在最右端追加真实客户端 IP。服务仅从此代理读取该头部的最右地址，其他连接按 TCP 对端限流。地址维度每 15 分钟最多 25 次失败，账号维度每 15 分钟最多 5 次失败。

## 备份

数据都在 `pgdata` 卷里。用 `pg_dump` 备份：

```bash
docker compose -f deploy/docker-compose.yml exec postgres pg_dump -U mabiao mabiao > mabiao.sql
```
