//! 从登录态抄一份密钥。显式目录只读文件，不写第三方客户端文件，也不走钥匙串。
//! 没指定目录时走和零配置取数相同的发现顺序；Antigravity 与 Droid 会先读钥匙串。

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::AccountSecret;
use crate::domain::OfficialQuotaProvider;
use crate::official_quota::{
    antigravity, claude_usage, codex_usage, copilot, devin, droid, grok, opencode, QuotaEnv,
};

pub fn capture_secret_at(
    provider: OfficialQuotaProvider,
    root: &Path,
    now: DateTime<Utc>,
) -> Result<AccountSecret, String> {
    (crate::official_quota::builtin::builtin(provider).capture)(root, now)
}

pub(crate) fn claude(root: &Path, now: DateTime<Utc>) -> Result<AccountSecret, String> {
    let path = file_or_join(root, ".credentials.json");
    let raw = std::fs::read_to_string(&path)
        .map_err(|_| "未找到 Claude Code 登录态，请先运行 claude 并登录".to_string())?;
    let parsed: Value = serde_json::from_str(&raw)
        .map_err(|_| "Claude 登录态文件结构变了，读不到 claudeAiOauth".to_string())?;
    let oauth = parsed
        .get("claudeAiOauth")
        .ok_or_else(|| "Claude 登录态文件结构变了，读不到 claudeAiOauth".to_string())?;
    if let Some(scopes) = oauth.get("scopes").and_then(Value::as_array) {
        if !scopes
            .iter()
            .any(|scope| scope.as_str() == Some(claude_usage::USAGE_SCOPE))
        {
            return Err(
                "当前 Claude 登录态没有读用量的权限，请运行 claude 重新登录一次".to_string(),
            );
        }
    }
    let refresh_token = oauth
        .get("refreshToken")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_string);
    if claude_usage::is_expired(oauth, now.timestamp_millis()) && refresh_token.is_none() {
        return Err("Claude 登录态已过期，请打开一次 Claude Code 以刷新".to_string());
    }
    let access_token = oauth
        .get("accessToken")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .or_else(|| refresh_token.is_some().then(String::new))
        .ok_or_else(|| "Claude 登录态里没有 accessToken".to_string())?;
    let access_expires_at = oauth
        .get("expiresAt")
        .and_then(Value::as_i64)
        .filter(|ms| *ms > 0)
        .and_then(DateTime::from_timestamp_millis)
        .map(|dt| dt.to_rfc3339());
    let auth_metadata = claude_non_secret_metadata(&parsed);
    Ok(AccountSecret {
        access_token,
        refresh_token,
        access_expires_at,
        auth_metadata,
        ..AccountSecret::default()
    })
}

pub(crate) fn codex(root: &Path, _now: DateTime<Utc>) -> Result<AccountSecret, String> {
    let path = file_or_join(root, "auth.json");
    let auth = codex_usage::load_auth(&path)?;
    let refresh_token = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|value| {
            value
                .pointer("/tokens/refresh_token")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|token| !token.is_empty())
                .map(str::to_string)
        });
    Ok(AccountSecret {
        access_token: auth.access_token,
        refresh_token,
        account_id: auth.account_id,
        ..AccountSecret::default()
    })
}

pub(crate) fn cursor(root: &Path, _now: DateTime<Utc>) -> Result<AccountSecret, String> {
    let credential = crate::cursor_credentials::read_credential_at(root)?
        .ok_or_else(|| "未找到 Cursor 登录态".to_string())?;
    Ok(cursor_secret_from_credential(&credential))
}

pub(crate) fn cursor_secret_from_credential(
    credential: &crate::cursor_credentials::LocalCredential,
) -> AccountSecret {
    AccountSecret {
        access_token: credential.session_token.clone(),
        ..AccountSecret::default()
    }
}

pub(crate) fn grok_secret(root: &Path, now: DateTime<Utc>) -> Result<AccountSecret, String> {
    let session = grok::load_session_at(root, now)?;
    let file = file_or_join(root, "auth.json");
    let auth_metadata = std::fs::read_to_string(&file)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .as_ref()
        .and_then(grok_non_secret_metadata);
    let refresh = session.refresh;
    Ok(AccountSecret {
        access_token: session.token,
        refresh_token: refresh.as_ref().map(|item| item.refresh_token.clone()),
        refresh_issuer: refresh.as_ref().map(|item| item.oidc_issuer.clone()),
        refresh_client_id: refresh.as_ref().map(|item| item.client_id.clone()),
        account_id: session.user_id,
        access_expires_at: session.expires_at,
        auth_metadata,
        ..AccountSecret::default()
    })
}

/// 提取 Claude 凭证里的非敏感元数据（权限范围、套餐档位），绝不保留任何令牌字段。
pub(crate) fn claude_non_secret_metadata(value: &Value) -> Option<Value> {
    let scope = value
        .get("claudeAiOauth")
        .filter(|node| node.is_object())
        .unwrap_or(value);
    let mut meta = serde_json::Map::new();
    for key in ["scopes", "subscriptionType", "rateLimitTier"] {
        if let Some(item) = scope.get(key) {
            meta.insert(key.to_string(), item.clone());
        }
    }
    (!meta.is_empty()).then_some(Value::Object(meta))
}

/// 提取 Grok `auth.json` 的非敏感 scope 键与字段习惯，绝不保留令牌原文。
pub(crate) fn grok_non_secret_metadata(value: &Value) -> Option<Value> {
    let obj = value.as_object()?;
    let valid_scopes: Vec<(&String, &serde_json::Map<String, Value>)> = obj
        .iter()
        .filter_map(|(scope, node)| {
            let entry = node.as_object()?;
            let is_api_key = scope == "xai::api_key"
                || entry.get("auth_mode").and_then(Value::as_str) == Some("api_key");
            let is_blocked = matches!(
                entry.get("auth_mode").and_then(Value::as_str),
                Some("web_login" | "grok")
            );
            (!is_api_key && !is_blocked).then_some((scope, entry))
        })
        .collect();
    let (scope, entry) = valid_scopes
        .iter()
        .find(|(scope, _)| scope.starts_with("https://auth.x.ai"))
        .or_else(|| valid_scopes.first())?;
    Some(serde_json::json!({
        "scope": scope,
        "uses_key_field": entry.contains_key("key"),
    }))
}

pub(crate) fn droid_secret(root: &Path, _now: DateTime<Utc>) -> Result<AccountSecret, String> {
    let plain = droid::read_auth_plaintext_at(root)?
        .ok_or_else(|| "尚未登录 Droid，请先运行 droid 并登录 app.factory.ai".to_string())?;
    droid_secret_from_plaintext(&plain)
}

pub(crate) fn droid_secret_from_plaintext(plain: &str) -> Result<AccountSecret, String> {
    let value: Value =
        serde_json::from_str(plain).map_err(|_| "Droid 登录态不是合法 JSON".to_string())?;
    let access_token = value
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .ok_or_else(|| "Droid 登录态里没有 access_token".to_string())?
        .to_string();
    let refresh_token = value
        .get("refresh_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_string);
    Ok(AccountSecret {
        access_token,
        refresh_token,
        ..AccountSecret::default()
    })
}

pub(crate) fn antigravity_secret(
    root: &Path,
    _now: DateTime<Utc>,
) -> Result<AccountSecret, String> {
    antigravity_secret_from_tokens(&antigravity::read_local_tokens_at(root)?)
}

pub(crate) fn antigravity_secret_from_tokens(
    tokens: &antigravity::LocalTokens,
) -> Result<AccountSecret, String> {
    let access_token = tokens.access_token.clone().unwrap_or_default();
    if access_token.trim().is_empty() && tokens.refresh_token.is_none() {
        return Err(
            "尚未登录 Antigravity，请先打开 Antigravity 客户端并登录 Google 账号".to_string(),
        );
    }
    Ok(AccountSecret {
        access_token,
        refresh_token: tokens.refresh_token.clone(),
        ..AccountSecret::default()
    })
}

/// 没传目录时和零配置取数读同一份登录。显式目录仍走 `capture_secret_at`，不进这里。
pub(crate) fn capture_default_in(
    env: &QuotaEnv,
    provider: OfficialQuotaProvider,
) -> Result<AccountSecret, String> {
    match provider {
        OfficialQuotaProvider::Antigravity => {
            antigravity_secret_from_tokens(&antigravity::load_local_tokens_in(env)?)
        }
        OfficialQuotaProvider::Droid => {
            let plain = droid::load_default_auth_plaintext_in(env)?.ok_or_else(|| {
                "尚未登录 Droid，请先运行 droid 并登录 app.factory.ai".to_string()
            })?;
            droid_secret_from_plaintext(&plain)
        }
        OfficialQuotaProvider::Cursor => {
            let credential = crate::official_quota::cursor::load_default_credential_in(env)?;
            Ok(cursor_secret_from_credential(&credential))
        }
        other => {
            let mut last = "未找到本机登录态，请先在客户端登录".to_string();
            for root in env.default_roots(other) {
                match capture_secret_at(other, &root, env.now()) {
                    Ok(secret) => return Ok(secret),
                    Err(error) => last = error,
                }
            }
            Err(last)
        }
    }
}

pub(crate) fn opencode_secret(root: &Path, _now: DateTime<Utc>) -> Result<AccountSecret, String> {
    let key = opencode::load_api_key(&file_or_join(root, "auth.json"))?
        .ok_or_else(|| "尚未登录 OpenCode Zen，请先运行 opencode 并登录".to_string())?;
    Ok(AccountSecret {
        access_token: key,
        ..AccountSecret::default()
    })
}

pub(crate) fn copilot_secret(root: &Path, _now: DateTime<Utc>) -> Result<AccountSecret, String> {
    let login = copilot::load_login_at(root).ok_or_else(|| {
        "未找到 GitHub Copilot 登录态，请先在编辑器里登录 Copilot 或运行 gh auth login".to_string()
    })?;
    Ok(AccountSecret {
        access_token: login.token,
        account_id: login.user,
        ..AccountSecret::default()
    })
}

pub(crate) fn devin_secret(root: &Path, _now: DateTime<Utc>) -> Result<AccountSecret, String> {
    let key = devin::read_api_key_at(root)?
        .ok_or_else(|| "尚未登录 Devin / Windsurf，请先打开客户端并登录".to_string())?;
    Ok(AccountSecret {
        access_token: key,
        ..AccountSecret::default()
    })
}

fn file_or_join(root: &Path, name: &str) -> PathBuf {
    if root.is_file() {
        root.to_path_buf()
    } else {
        root.join(name)
    }
}
