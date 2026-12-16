mod web_watch;

use std::io::{IsTerminal, Read};

use clap::{Parser, Subcommand};
use mabiao_server::account_lifecycle::{self, AccountChange};
use mabiao_server::{accounts, db, router, router_with_web, AppState, TrustedLoginProxy};
use push_protocol::RemoteRole;

#[derive(Parser)]
#[command(name = "mabiao-server", about = "码表远程服务")]
struct Cli {
    /// PostgreSQL 连接串。clap 不许 global 参数同时 required，所以在 `run` 里再检查。
    #[arg(long, env = "DATABASE_URL", global = true, hide_env_values = true)]
    database_url: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 跑迁移并启动 HTTP 服务。
    Serve {
        #[arg(long, env = "MABIAO_BIND", default_value = "0.0.0.0:8080")]
        bind: String,
        /// 只信任这个 TCP 对端转发的 X-Forwarded-For 地址。
        #[arg(long, env = "MABIAO_TRUSTED_LOGIN_PROXY")]
        trusted_login_proxy: Option<std::net::IpAddr>,
        /// 管理网页构建产物（`server/web/dist`）所在目录。不设则只提供 API。
        /// 调试构建下，若该目录上一级是带 vite.config.ts 的网页项目，会执行
        /// `vite build --watch`：保存源码后刷新浏览器即可。`MABIAO_WEB_WATCH=0` 关闭。
        #[arg(long, env = "MABIAO_WEB_DIR")]
        web_dir: Option<std::path::PathBuf>,
    },
    /// 创建管理员账号。唯一的开户入口之一，没有注册接口。
    /// 密码读环境变量 MABIAO_ADMIN_PASSWORD；没有就在终端提示输入，或从 stdin 读一行。
    CreateAdmin {
        #[arg(long)]
        account: String,
    },
    /// 列出远程账号、角色和启用状态。
    ListAccounts,
    /// 重置密码并吊销该账号全部登录令牌。
    ResetPassword {
        #[arg(long)]
        account_id: i64,
    },
    /// 重新启用已停用账号。
    ReactivateAccount {
        #[arg(long)]
        account_id: i64,
    },
    /// 修改账号角色。
    SetAccountRole {
        #[arg(long)]
        account_id: i64,
        #[arg(long, value_enum)]
        role: CliRole,
    },
    /// 请求本机 /healthz。不需要数据库连接串，给容器健康检查用。
    Health,
}

#[derive(Clone, clap::ValueEnum)]
enum CliRole {
    Admin,
    Member,
}

impl From<CliRole> for RemoteRole {
    fn from(value: CliRole) -> Self {
        match value {
            CliRole::Admin => Self::Admin,
            CliRole::Member => Self::Member,
        }
    }
}

fn read_password() -> Result<String, Box<dyn std::error::Error>> {
    if let Ok(password) = std::env::var("MABIAO_ADMIN_PASSWORD") {
        return Ok(password);
    }
    if std::io::stdin().is_terminal() {
        let first = rpassword::prompt_password("新密码：")?;
        let second = rpassword::prompt_password("再输一遍: ")?;
        if first != second {
            return Err("两次输入不一致".into());
        }
        return Ok(first);
    }
    let mut line = String::new();
    std::io::stdin().read_to_string(&mut line)?;
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}

/// 过期 token 不影响鉴权（查询里带了 `expires_at > now()`），只是占行，定期清掉即可。
async fn purge_expired_tokens_hourly(pool: sqlx::PgPool) {
    let mut interval = tokio::time::interval(std::time::Duration::from_secs(3600));
    loop {
        interval.tick().await;
        match mabiao_server::tokens::purge_expired(&pool).await {
            Ok(removed) if removed > 0 => tracing::info!(removed, "已清理过期 token"),
            Ok(_) => {}
            Err(error) => tracing::warn!(%error, "清理过期 token 失败"),
        }
    }
}

async fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    if let Command::Health = &cli.command {
        let bind = std::env::var("MABIAO_BIND").unwrap_or_else(|_| "0.0.0.0:8080".into());
        return mabiao_server::health::probe(&bind).map_err(Into::into);
    }
    let database_url = mabiao_server::database_url::resolve(
        cli.database_url.as_deref(),
        mabiao_server::database_url::parts_from_env().ok(),
    )?;
    let pool = db::connect(&database_url).await?;
    db::migrate(&pool).await?;
    match cli.command {
        Command::Serve {
            bind,
            web_dir,
            trusted_login_proxy,
        } => {
            match mabiao_server::team_pricing::backfill_missing(&pool).await {
                Ok(filled) if filled > 0 => tracing::info!(filled, "已补算统一费用"),
                Ok(_) => {}
                Err(error) => tracing::warn!(%error, "补算统一费用失败，可调用重算接口重试"),
            }
            tokio::spawn(purge_expired_tokens_hourly(pool.clone()));
            let state = AppState::new(pool.clone());
            let (app, _watch) = match web_dir {
                Some(dir) => {
                    // 守到函数结束：服务退出时 Drop 停掉监视进程。构建完成后再监听，
                    // 避免日志已经写「已启动」、浏览器拿到的还是上一次的页面。
                    let watch = web_watch::start(&dir)?;
                    if !dir.join("index.html").is_file() {
                        return Err(format!("网页目录里没有 index.html：{}", dir.display()).into());
                    }
                    tracing::info!(dir = %dir.display(), "托管管理网页");
                    (router_with_web(state, dir), Some(watch))
                }
                None => (router(state), None),
            };
            let app = if let Some(proxy) = trusted_login_proxy {
                app.layer(axum::Extension(TrustedLoginProxy(proxy)))
            } else {
                app
            };
            let listener = tokio::net::TcpListener::bind(&bind).await?;
            tracing::info!(%bind, "mabiao-server 已启动");
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .with_graceful_shutdown(shutdown_signal())
            .await?;
            pool.close().await;
        }
        Command::CreateAdmin { account } => {
            let password = read_password()?;
            let row = accounts::create(&pool, &account, &password, RemoteRole::Admin).await?;
            println!("已创建管理员 {}（id {}）", row.account, row.id);
        }
        Command::ListAccounts => {
            let rows: Vec<mabiao_server::api::AccountView> = accounts::list(&pool)
                .await?
                .into_iter()
                .map(Into::into)
                .collect();
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        Command::ResetPassword { account_id } => {
            let password = read_password()?;
            let row = account_lifecycle::change(
                &pool,
                None,
                account_id,
                AccountChange::ResetPassword(&password),
            )
            .await?;
            println!("已重置 {} 的密码", row.account);
        }
        Command::ReactivateAccount { account_id } => {
            let row = account_lifecycle::change(&pool, None, account_id, AccountChange::Reactivate)
                .await?;
            println!("已启用 {}", row.account);
        }
        Command::Health => {}
        Command::SetAccountRole { account_id, role } => {
            let row = account_lifecycle::change(
                &pool,
                None,
                account_id,
                AccountChange::Role(role.into()),
            )
            .await?;
            println!(
                "{} 的角色为 {}",
                row.account,
                accounts::role_str(row.role())
            );
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    if let Err(error) = run(Cli::parse()).await {
        eprintln!("错误：{error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn subcommands_parse_with_database_url_after_them() {
        let cli = Cli::try_parse_from([
            "mabiao-server",
            "create-admin",
            "--account",
            "root",
            "--database-url",
            "postgres://x",
        ])
        .unwrap();
        assert_eq!(cli.database_url.as_deref(), Some("postgres://x"));
        assert!(matches!(cli.command, Command::CreateAdmin { .. }));
    }

    #[test]
    fn health_parses_without_a_database_url() {
        let cli = Cli::try_parse_from(["mabiao-server", "health"]).unwrap();
        assert!(matches!(cli.command, Command::Health));
    }
}
