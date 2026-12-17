//! 用已保存的 access token 取一条额度账号。
//!
//! `fetch_account_row` 不刷新、不把新 token 写回去。已分离的 Codex / Grok / Antigravity
//! 走 `fetch_managed_account`：过期或上游拒绝时在内存里续期，只回写码表自己的凭证文件。
//! 当前本机和隔离目录只读现场登录态，不花 refresh token。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use base64::Engine;
use chrono::{DateTime, Duration, Utc};
use serde_json::Value;

use super::capture;
use super::plan::Placement;
use super::refresh::{self, RefreshFail};
use super::{
    fingerprints_match, LocalLogin, QuotaAccountSource, ResolvedQuotaAccount, LOGIN_EXPIRED,
    MISSING_SECRET_TODO,
};
use crate::domain::OfficialQuotaProvider;
use crate::official_quota::{
    antigravity, builtin, claude, codex, grok, QuotaEnv, QuotaPaths, QuotaSnapshot,
};

/// 提前续期的安全窗口（秒），避免 access token 踩在临界过期点上多打一次注定 401 的请求。
const REFRESH_SAFETY_MARGIN_SECS: i64 = 60;

/// 一次账号取数要带上的材料。`refresh` 只在已分离快照上有值。
#[derive(Debug, Clone)]
pub struct AccountTarget {
    pub id: String,
    pub name: String,
    pub provider: OfficialQuotaProvider,
    pub access_token: String,
    pub account_id: Option<String>,
    /// 有值表示取数时从这里重读 access token：显式目录上的当前本机登录，或隔离目录。
    pub live_root: Option<PathBuf>,
    /// 默认发现：取数时走和零配置相同的读者（含内存续期与回落，不写客户端文件）。
    pub live_default: bool,
    /// 是否对应当前本机登录态。为 true 且 `live_root` 现场凭证过期/被拒时允许走只读回落或内存续期；
    /// 隔离目录（`profile_dir`）始终为 false，严格隔离到该目录。
    pub active_local: bool,
    /// 已分离快照的续期材料。当前本机和隔离目录保持空。
    pub refresh: Option<super::AccountSecret>,
    pub secrets_path: Option<PathBuf>,
}

/// 自动刷新名单用。现场凭证读不到，或者没有能取数的材料，就不放进名单。
pub(crate) fn prepare_auto_target_in(
    env: &QuotaEnv,
    placement: &Placement<'_>,
    logins: &[LocalLogin],
) -> Option<AccountTarget> {
    let account = placement.account;
    let provider = OfficialQuotaProvider::parse(&account.config.provider)?;
    if placement.active_local {
        let login = matching_login(account, logins)?;
        return live_from_login_in(env, account, provider, login, true);
    }
    if account.config.source == QuotaAccountSource::ProfileDir {
        let dir = profile_dir(account)?;
        return Some(live_target(
            account,
            provider,
            String::new(),
            None,
            PathBuf::from(dir),
            false,
        ));
    }
    separated_target(account, provider)
}

#[cfg(test)]
pub(crate) fn prepare_manual_target(
    account: &ResolvedQuotaAccount,
    logins: &[LocalLogin],
) -> Result<AccountTarget, String> {
    prepare_manual_target_in(
        &QuotaEnv::live(crate::official_quota::QuotaPaths::app_data()),
        account,
        logins,
    )
}

pub(crate) fn prepare_manual_target_in(
    env: &QuotaEnv,
    account: &ResolvedQuotaAccount,
    logins: &[LocalLogin],
) -> Result<AccountTarget, String> {
    let provider = OfficialQuotaProvider::parse(&account.config.provider)
        .ok_or_else(|| format!("未知的官方额度账号：{}", account.config.id))?;
    if let Some(login) = matching_login(account, logins) {
        return live_from_login_in(env, account, provider, login, false)
            .ok_or_else(|| MISSING_SECRET_TODO.to_string());
    }
    if account.config.source == QuotaAccountSource::ProfileDir {
        let dir = profile_dir(account).ok_or_else(|| "配置目录不存在".to_string())?;
        return Ok(live_target(
            account,
            provider,
            String::new(),
            None,
            PathBuf::from(dir),
            false,
        ));
    }
    separated_target(account, provider).ok_or_else(|| MISSING_SECRET_TODO.to_string())
}

fn live_from_login_in(
    env: &QuotaEnv,
    account: &ResolvedQuotaAccount,
    provider: OfficialQuotaProvider,
    login: &LocalLogin,
    require_access: bool,
) -> Option<AccountTarget> {
    let Some(root) = login.root.clone() else {
        if !require_access {
            return Some(default_live_target(account, provider, String::new(), None));
        }
        let secret = capture::capture_default_in(env, provider).ok()?;
        if secret.access_token.trim().is_empty() && !super::refreshable_secret(provider, &secret) {
            return None;
        }
        return Some(default_live_target(
            account,
            provider,
            secret.access_token,
            secret.account_id,
        ));
    };
    if !require_access {
        return Some(live_target(
            account,
            provider,
            String::new(),
            None,
            root,
            true,
        ));
    }
    match capture::capture_secret_at(provider, &root, env.now()) {
        Ok(secret) => {
            if secret.access_token.trim().is_empty()
                && !super::refreshable_secret(provider, &secret)
            {
                return None;
            }
            Some(live_target(
                account,
                provider,
                secret.access_token,
                secret.account_id,
                root,
                true,
            ))
        }
        Err(_)
            if provider == OfficialQuotaProvider::Claude && env.paths.claude_capture.exists() =>
        {
            Some(live_target(
                account,
                provider,
                String::new(),
                None,
                root,
                true,
            ))
        }
        Err(_) => None,
    }
}

fn default_live_target(
    account: &ResolvedQuotaAccount,
    provider: OfficialQuotaProvider,
    access_token: String,
    account_id: Option<String>,
) -> AccountTarget {
    AccountTarget {
        id: account.config.id.clone(),
        name: account.config.name.clone(),
        provider,
        access_token,
        account_id,
        live_root: None,
        live_default: true,
        active_local: true,
        refresh: None,
        secrets_path: None,
    }
}

fn live_target(
    account: &ResolvedQuotaAccount,
    provider: OfficialQuotaProvider,
    access_token: String,
    account_id: Option<String>,
    root: PathBuf,
    active_local: bool,
) -> AccountTarget {
    AccountTarget {
        id: account.config.id.clone(),
        name: account.config.name.clone(),
        provider,
        access_token,
        account_id,
        live_root: Some(root),
        live_default: false,
        active_local,
        refresh: None,
        secrets_path: None,
    }
}

fn separated_target(
    account: &ResolvedQuotaAccount,
    provider: OfficialQuotaProvider,
) -> Option<AccountTarget> {
    let secret = account.secret.clone();
    let refreshable = secret.as_ref().is_some_and(|secret| {
        super::refreshable_secret(provider, secret) && account.secrets_path.is_some()
    });
    let access_token = secret
        .as_ref()
        .map(|secret| secret.access_token.clone())
        .unwrap_or_default();
    if access_token.trim().is_empty() && !refreshable {
        return None;
    }
    Some(AccountTarget {
        id: account.config.id.clone(),
        name: account.config.name.clone(),
        provider,
        access_token,
        account_id: secret.and_then(|secret| secret.account_id),
        live_root: None,
        live_default: false,
        active_local: false,
        refresh: if refreshable {
            secret_of(account)
        } else {
            None
        },
        secrets_path: account.secrets_path.clone(),
    })
}

fn secret_of(account: &ResolvedQuotaAccount) -> Option<super::AccountSecret> {
    account.secret.clone()
}

fn profile_dir(account: &ResolvedQuotaAccount) -> Option<&str> {
    account
        .config
        .profile_dir
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
}

fn matching_login<'a>(
    account: &ResolvedQuotaAccount,
    logins: &'a [LocalLogin],
) -> Option<&'a LocalLogin> {
    let provider = OfficialQuotaProvider::parse(&account.config.provider)?;
    logins.iter().find(|login| {
        login.provider == provider
            && fingerprints_match(&account.config.fingerprint, &login.fingerprint)
    })
}

fn live_env_with_base(quota_base: Option<&str>) -> QuotaEnv {
    QuotaEnv::live(QuotaPaths::app_data()).with_quota_base(quota_base.map(str::to_string))
}

/// `live_root` 有值时只认现场 access token。`quota_base` 把额度地址换到本地桩。
/// 不刷新。
pub fn fetch_account_row(
    provider: OfficialQuotaProvider,
    stored_access_token: &str,
    stored_account_id: Option<&str>,
    live_root: Option<&Path>,
    quota_base: Option<&str>,
) -> Result<QuotaSnapshot, String> {
    let env = live_env_with_base(quota_base);
    fetch_account_row_in(
        &env,
        provider,
        stored_access_token,
        stored_account_id,
        live_root,
    )
}

fn fetch_account_row_in(
    env: &QuotaEnv,
    provider: OfficialQuotaProvider,
    stored_access_token: &str,
    stored_account_id: Option<&str>,
    live_root: Option<&Path>,
) -> Result<QuotaSnapshot, String> {
    let (token, account_id) = if let Some(root) = live_root {
        let secret = capture::capture_secret_at(provider, root, env.now())?;
        if secret.access_token.trim().is_empty() {
            return Err(MISSING_SECRET_TODO.to_string());
        }
        (secret.access_token, secret.account_id)
    } else {
        let token = stored_access_token.trim();
        if token.is_empty() {
            return Err(MISSING_SECRET_TODO.to_string());
        }
        (
            token.to_string(),
            stored_account_id
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string),
        )
    };
    dispatch_in(env, provider, &token, account_id.as_deref())
}

/// 已分离快照会在 access token 过期或上游拒绝登录时续期一次。
/// 当前本机和隔离目录（`live_root`）不续期。`quota_base` 只给测试桩。
pub fn fetch_managed_account(
    target: &AccountTarget,
    quota_base: Option<&str>,
) -> Result<QuotaSnapshot, String> {
    let env = live_env_with_base(quota_base);
    fetch_managed_account_in(&env, target)
}

pub fn fetch_managed_account_in(
    env: &QuotaEnv,
    target: &AccountTarget,
) -> Result<QuotaSnapshot, String> {
    if target.live_default {
        // 默认发现的当前本机登录与零配置取数同口径：保留 Antigravity 401 内存续期、
        // Cursor 套餐兜底、Claude statusline 与 Codex app-server 回落，且保持客户端文件只读。
        return (builtin::builtin(target.provider).fetch_default)(env);
    }
    if let Some(root) = target.live_root.as_deref() {
        let primary = fetch_account_row_in(
            env,
            target.provider,
            &target.access_token,
            target.account_id.as_deref(),
            Some(root),
        );
        return match primary {
            Ok(snapshot) => Ok(snapshot),
            Err(error) if target.active_local => {
                fallback_active_local_root(env, target.provider, root, error)
            }
            Err(error) => Err(error),
        };
    }
    if target.refresh.is_none() {
        return fetch_account_row_in(
            env,
            target.provider,
            &target.access_token,
            target.account_id.as_deref(),
            None,
        );
    }
    let mut token = target.access_token.clone();
    let mut refreshed = false;
    if access_needs_refresh(&token, target.refresh.as_ref(), env.now()) {
        token = apply_refresh(target, env, None)?;
        refreshed = true;
    }
    match dispatch_in(env, target.provider, &token, target.account_id.as_deref()) {
        Ok(snapshot) => Ok(snapshot),
        Err(error) if !refreshed && is_auth_failure(&error) => {
            let token = apply_refresh(target, env, Some(&token))?;
            dispatch_in(env, target.provider, &token, target.account_id.as_deref())
        }
        Err(error) => Err(error),
    }
}

/// 显式目录匹配的当前本机登录在现场 access token 过期或 401 时的只读回落/内存续期。
/// 绝不写第三方客户端文件，也不动应用密钥文件。隔离目录不会走进这里。
fn fallback_active_local_root(
    env: &QuotaEnv,
    provider: OfficialQuotaProvider,
    root: &Path,
    primary_error: String,
) -> Result<QuotaSnapshot, String> {
    match provider {
        OfficialQuotaProvider::Claude => claude::refresh_from_capture(&env.paths.claude_capture)
            .map(QuotaSnapshot::from)
            .map_err(|_| primary_error),
        OfficialQuotaProvider::Codex => codex::fetch_rate_limits_in(env)
            .map(QuotaSnapshot::from)
            .map_err(|_| primary_error),
        OfficialQuotaProvider::Grok
            if is_auth_failure(&primary_error) || primary_error.contains("过期") =>
        {
            let Ok(session) = grok::load_session_at(root, env.now()) else {
                return Err(primary_error);
            };
            let Some(refresh) = session.refresh.as_ref() else {
                return Err(primary_error);
            };
            let refreshed = grok::refresh_tokens_via(env.transport.as_ref(), refresh)?;
            dispatch_in(
                env,
                provider,
                &refreshed.access_token,
                session.user_id.as_deref(),
            )
        }
        OfficialQuotaProvider::Antigravity
            if is_auth_failure(&primary_error)
                || primary_error.contains("尚未登录")
                || primary_error == MISSING_SECRET_TODO =>
        {
            let Ok(tokens) = antigravity::read_local_tokens_at(root) else {
                return Err(primary_error);
            };
            let Some(refresh_token) = tokens.refresh_token.as_deref() else {
                return Err(primary_error);
            };
            let clients = env.transport.antigravity_oauth_clients()?;
            let refreshed = antigravity::exchange_refresh_token_via(
                env.transport.as_ref(),
                &env.rebase_url(antigravity::TOKEN_URL),
                refresh_token,
                &clients,
            )?;
            dispatch_in(env, provider, &refreshed.access_token, None)
        }
        _ => Err(primary_error),
    }
}

pub(super) fn account_refresh_lock(id: &str) -> Arc<Mutex<()>> {
    static LOCKS: LazyLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut map = LOCKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Arc::clone(
        map.entry(id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(()))),
    )
}

/// 按账号 ID 单飞续期：同一账号并发触发刷新（例如托盘 5 分钟同步与手动点击撞车）时，
/// 后进入者重读磁盘最新凭证，若已由前一个线程刷出新 token 则直接复用，避免重复消费轮换 refresh token。
fn apply_refresh(
    target: &AccountTarget,
    env: &QuotaEnv,
    rejected_token: Option<&str>,
) -> Result<String, String> {
    let Some(secret) = target.refresh.as_ref() else {
        return Err(MISSING_SECRET_TODO.to_string());
    };
    let Some(path) = target.secrets_path.as_deref() else {
        return Err(MISSING_SECRET_TODO.to_string());
    };
    let lock = account_refresh_lock(&target.id);
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    let latest = super::load_secret(path, &target.id);
    if let Some(latest_secret) = latest.as_ref() {
        let latest_token = latest_secret.access_token.trim();
        let already_rotated = match rejected_token {
            Some(failed) => !latest_token.is_empty() && latest_token != failed.trim(),
            None => {
                !latest_token.is_empty()
                    && latest_token != target.access_token.trim()
                    && !access_needs_refresh(latest_token, Some(latest_secret), env.now())
            }
        };
        if already_rotated {
            return Ok(latest_token.to_string());
        }
    }

    let effective_secret = latest.as_ref().unwrap_or(secret);
    let request = refresh::RefreshRequest {
        provider: target.provider,
        secret: effective_secret,
    };
    let refreshed = refresh::refresh_separated_in(env, &request).map_err(|fail| match fail {
        RefreshFail::Rejected => LOGIN_EXPIRED.to_string(),
        RefreshFail::Other(message) => message,
    })?;
    let access_expires_at = refreshed
        .expires_in
        .and_then(|seconds| i64::try_from(seconds).ok())
        .filter(|seconds| *seconds > 0)
        .map(|seconds| (env.now() + Duration::seconds(seconds)).to_rfc3339());
    super::store_refreshed_tokens(
        path,
        &target.id,
        &refreshed.access_token,
        refreshed.refresh_token.as_deref(),
        access_expires_at.as_deref(),
    )?;
    Ok(refreshed.access_token)
}

pub(super) fn access_needs_refresh(
    token: &str,
    secret: Option<&super::AccountSecret>,
    now: DateTime<Utc>,
) -> bool {
    if token.trim().is_empty() {
        return true;
    }
    if let Some(secret) = secret {
        if stored_expiry_passed(secret.access_expires_at.as_deref(), now) {
            return true;
        }
    }
    jwt_expired(token, now.timestamp())
}

fn stored_expiry_passed(raw: Option<&str>, now: DateTime<Utc>) -> bool {
    let Some(raw) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return false;
    };
    DateTime::parse_from_rfc3339(raw)
        .map(|time| time.with_timezone(&Utc) <= now + Duration::seconds(REFRESH_SAFETY_MARGIN_SECS))
        .unwrap_or(false)
}

fn jwt_expired(token: &str, now_secs: i64) -> bool {
    let Some(payload) = token.split('.').nth(1).filter(|part| !part.is_empty()) else {
        return false;
    };
    let Ok(bytes) =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload.trim_end_matches('='))
    else {
        return false;
    };
    let Ok(claims) = serde_json::from_slice::<Value>(&bytes) else {
        return false;
    };
    claims
        .get("exp")
        .and_then(Value::as_i64)
        .is_some_and(|exp| exp <= now_secs.saturating_add(REFRESH_SAFETY_MARGIN_SECS))
}

fn is_auth_failure(error: &str) -> bool {
    if error.contains("拒绝访问")
        || error.contains("账号受限")
        || error.contains("需要完成验证")
        || error.contains("不支持")
        || error.contains("暂无可用订阅")
    {
        return false;
    }
    error.contains("登录已失效")
        || error.contains("登录已过期")
        || error.contains("HTTP 401")
        || error.contains("Unauthorized")
}

fn dispatch_in(
    env: &QuotaEnv,
    provider: OfficialQuotaProvider,
    token: &str,
    account_id: Option<&str>,
) -> Result<QuotaSnapshot, String> {
    (builtin::builtin(provider).fetch_with_token)(env, token, account_id)
}
