//! 从显式凭证文件路径或粘贴的 JSON / 令牌导入额度账号。
//!
//! 外部文件严格只读；粘贴文本只在内存中解析，不写临时文件，
//! 最终只落入应用自己的 `quota_accounts.json` 与 `quota_account_secrets.json`（0600）。
//! 任何报错信息都不回显粘贴的原始密钥或文件内容。

use std::path::Path;

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::codex_pkce::{account_id_from_jwt, email_from_jwt};
use super::{
    capture, import_local_login_at, save, upsert_account, AccountSecret, QuotaAccountPaths,
    QuotaAccountSource, SaveQuotaAccount, SavedQuotaAccountDto,
};
use crate::domain::OfficialQuotaProvider;
use crate::official_quota::identity::{
    self, identity_from_antigravity_tokens, identity_from_droid_plaintext,
};
use crate::official_quota::{antigravity, copilot, grok, QuotaIdentity};

pub struct PastedImportOutcome {
    pub saved: SavedQuotaAccountDto,
    pub saved_ids: Vec<(String, bool)>,
}

pub fn apply_optional_name(
    paths: &QuotaAccountPaths,
    saved: SavedQuotaAccountDto,
    name: Option<&str>,
    backoff_path: &Path,
) -> Result<SavedQuotaAccountDto, String> {
    let Some(trimmed) = name.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(saved);
    };
    save(
        paths,
        SaveQuotaAccount {
            id: saved.saved_id,
            name: Some(trimmed.to_string()),
            enabled: None,
        },
        backoff_path,
    )
}

pub fn import_path_at(
    paths: &QuotaAccountPaths,
    provider: OfficialQuotaProvider,
    target: &Path,
    name: Option<&str>,
    backoff_path: &Path,
    now: DateTime<Utc>,
) -> Result<SavedQuotaAccountDto, String> {
    if target.as_os_str().is_empty() {
        return Err("请选择登录凭证文件或配置目录".to_string());
    }
    if !target.exists() {
        return Err("所选文件或配置目录不存在".to_string());
    }
    let saved = import_local_login_at(paths, provider, target, backoff_path, now)?;
    apply_optional_name(paths, saved, name, backoff_path)
}

pub fn import_pasted(
    paths: &QuotaAccountPaths,
    provider: OfficialQuotaProvider,
    content: &str,
    name: Option<&str>,
    backoff_path: &Path,
) -> Result<PastedImportOutcome, String> {
    import_pasted_at(paths, provider, content, name, backoff_path, Utc::now())
}

pub fn import_pasted_at(
    paths: &QuotaAccountPaths,
    provider: OfficialQuotaProvider,
    content: &str,
    name: Option<&str>,
    backoff_path: &Path,
    now: DateTime<Utc>,
) -> Result<PastedImportOutcome, String> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err("请粘贴登录凭证内容".to_string());
    }
    let entries = parse_entries(provider, trimmed, now)?;
    let custom_name = name.map(str::trim).filter(|text| !text.is_empty());
    let total = entries.len();
    let mut last_saved: Option<SavedQuotaAccountDto> = None;
    let mut saved_ids: Vec<(String, bool)> = Vec::new();
    for (index, (identity, secret)) in entries.into_iter().enumerate() {
        let saved = upsert_account(
            paths,
            provider,
            &identity,
            secret,
            QuotaAccountSource::LocalSnapshot,
            backoff_path,
        )?;
        let item_name = custom_name.map(|base| {
            if total == 1 {
                base.to_string()
            } else {
                format!("{base} {}", index + 1)
            }
        });
        let saved = apply_optional_name(paths, saved, item_name.as_deref(), backoff_path)?;
        if let Some(existing) = saved_ids.iter_mut().find(|(id, _)| *id == saved.saved_id) {
            existing.1 = saved.enabled;
        } else {
            saved_ids.push((saved.saved_id.clone(), saved.enabled));
        }
        last_saved = Some(saved);
    }
    let saved = last_saved.ok_or_else(|| "没有可导入的账号凭证".to_string())?;
    Ok(PastedImportOutcome { saved, saved_ids })
}

fn parse_entries(
    provider: OfficialQuotaProvider,
    raw: &str,
    now: DateTime<Utc>,
) -> Result<Vec<(QuotaIdentity, AccountSecret)>, String> {
    match provider {
        OfficialQuotaProvider::Codex => parse_json_or_token(raw, "Codex", codex_object, codex_bare),
        OfficialQuotaProvider::Claude => {
            parse_json_or_token(raw, "Claude", claude_object, claude_bare)
        }
        OfficialQuotaProvider::Droid => parse_json_or_token(raw, "Droid", droid_object, droid_bare),
        OfficialQuotaProvider::Antigravity => parse_antigravity(raw),
        OfficialQuotaProvider::Cursor => {
            parse_json_or_token(raw, "Cursor", cursor_object, cursor_bare)
        }
        OfficialQuotaProvider::Grok => parse_grok(raw, now),
        OfficialQuotaProvider::Copilot => parse_copilot(raw),
        OfficialQuotaProvider::OpenCode => parse_opencode(raw),
        OfficialQuotaProvider::Devin => parse_json_or_token(raw, "Devin", devin_object, devin_bare),
    }
}

fn parse_json_or_token(
    raw: &str,
    label: &str,
    on_object: fn(&Value) -> Result<(QuotaIdentity, AccountSecret), String>,
    on_bare: fn(&str) -> Result<(QuotaIdentity, AccountSecret), String>,
) -> Result<Vec<(QuotaIdentity, AccountSecret)>, String> {
    if raw.starts_with('{') || raw.starts_with('[') {
        let value: Value =
            serde_json::from_str(raw).map_err(|_| format!("{label} 登录凭证不是合法 JSON"))?;
        return match value {
            Value::Array(items) => {
                if items.is_empty() {
                    return Err("粘贴的 JSON 数组里没有账号".to_string());
                }
                items.iter().map(on_object).collect()
            }
            other => Ok(vec![on_object(&other)?]),
        };
    }
    if !is_single_token(raw) {
        return Err(format!(
            "{label} 凭证格式无法识别，请粘贴合法 JSON 或单行令牌"
        ));
    }
    Ok(vec![on_bare(raw)?])
}

fn codex_object(value: &Value) -> Result<(QuotaIdentity, AccountSecret), String> {
    let Some(outer) = value.as_object() else {
        return Err("Codex 登录凭证需要是 JSON 对象".to_string());
    };
    let inner = value.get("tokens").filter(|node| node.is_object());
    let scope = inner.unwrap_or(value);
    let access = first_str(scope, &["access_token", "accessToken"])
        .or_else(|| first_str(value, &["access_token", "accessToken"]));
    let Some(access_token) = access else {
        if outer.contains_key("OPENAI_API_KEY") && inner.is_none() {
            return Err("当前 Codex 用的是 API key，没有订阅额度".to_string());
        }
        return Err("Codex 登录态里没有 access_token".to_string());
    };
    if !is_single_token(access_token) {
        return Err("Codex access_token 格式无效".to_string());
    }
    let refresh_token = first_str(scope, &["refresh_token", "refreshToken"])
        .or_else(|| first_str(value, &["refresh_token", "refreshToken"]))
        .filter(|token| is_single_token(token))
        .map(str::to_string);
    let id_token = first_str(scope, &["id_token", "idToken"])
        .or_else(|| first_str(value, &["id_token", "idToken"]));
    let account_id = first_str(scope, &["account_id", "accountId", "chatgpt_account_id"])
        .or_else(|| first_str(value, &["account_id", "accountId", "chatgpt_account_id"]))
        .map(str::to_string)
        .or_else(|| id_token.and_then(account_id_from_jwt))
        .or_else(|| account_id_from_jwt(access_token));
    let email = first_str(scope, &["email"])
        .or_else(|| first_str(value, &["email"]))
        .map(str::to_string)
        .or_else(|| id_token.and_then(email_from_jwt))
        .or_else(|| email_from_jwt(access_token));
    Ok(build_codex(
        access_token.to_string(),
        refresh_token,
        account_id,
        email,
    ))
}

fn codex_bare(token: &str) -> Result<(QuotaIdentity, AccountSecret), String> {
    let account_id = account_id_from_jwt(token);
    let email = email_from_jwt(token);
    Ok(build_codex(token.to_string(), None, account_id, email))
}

fn build_codex(
    access_token: String,
    refresh_token: Option<String>,
    account_id: Option<String>,
    email: Option<String>,
) -> (QuotaIdentity, AccountSecret) {
    let identity = match account_id.as_deref() {
        Some(id) => identity::stable_identity(id, email.as_deref().or(Some(id)), &access_token),
        None => identity::login_identity(
            &access_token,
            refresh_token.as_deref(),
            email.as_deref(),
            email.as_deref(),
        ),
    };
    let secret = AccountSecret {
        access_token,
        refresh_token,
        account_id,
        ..AccountSecret::default()
    };
    (identity, secret)
}

fn claude_object(value: &Value) -> Result<(QuotaIdentity, AccountSecret), String> {
    if !value.is_object() {
        return Err("Claude 登录凭证需要是 JSON 对象".to_string());
    }
    let scope = value
        .get("claudeAiOauth")
        .filter(|node| node.is_object())
        .unwrap_or(value);
    let access_token = first_str(scope, &["accessToken", "access_token"])
        .or_else(|| first_str(value, &["accessToken", "access_token"]))
        .ok_or_else(|| "Claude 登录态里没有 accessToken".to_string())?;
    if !is_single_token(access_token) {
        return Err("Claude accessToken 格式无效".to_string());
    }
    let refresh_token = first_str(scope, &["refreshToken", "refresh_token"])
        .or_else(|| first_str(value, &["refreshToken", "refresh_token"]))
        .filter(|token| is_single_token(token))
        .map(str::to_string);
    let access_expires_at = scope
        .get("expiresAt")
        .and_then(Value::as_i64)
        .filter(|ms| *ms > 0)
        .and_then(DateTime::from_timestamp_millis)
        .map(|dt| dt.to_rfc3339());
    let auth_metadata = capture::claude_non_secret_metadata(value);
    let email = first_str(scope, &["email"]).or_else(|| first_str(value, &["email"]));
    let subject = first_str(scope, &["accountUuid", "accountId", "userId"])
        .or_else(|| first_str(value, &["accountUuid", "accountId", "userId"]))
        .or(email);
    let identity = identity::login_identity(access_token, refresh_token.as_deref(), subject, email);
    Ok((
        identity,
        AccountSecret {
            access_token: access_token.to_string(),
            refresh_token,
            access_expires_at,
            auth_metadata,
            ..AccountSecret::default()
        },
    ))
}

fn claude_bare(token: &str) -> Result<(QuotaIdentity, AccountSecret), String> {
    Ok((
        identity::login_identity(token, None, None, None),
        AccountSecret {
            access_token: token.to_string(),
            ..AccountSecret::default()
        },
    ))
}

fn droid_object(value: &Value) -> Result<(QuotaIdentity, AccountSecret), String> {
    let normalized = if value.get("access_token").is_some() {
        serde_json::to_string(value).map_err(|_| "Droid 登录态不是合法 JSON".to_string())?
    } else if let Some(access) = first_str(value, &["accessToken", "token"]) {
        let mut map = serde_json::Map::new();
        map.insert("access_token".into(), Value::String(access.to_string()));
        if let Some(refresh) = first_str(value, &["refresh_token", "refreshToken"]) {
            map.insert("refresh_token".into(), Value::String(refresh.to_string()));
        }
        if let Some(org) = first_str(value, &["active_organization_id", "organizationId"]) {
            map.insert(
                "active_organization_id".into(),
                Value::String(org.to_string()),
            );
        }
        serde_json::to_string(&Value::Object(map))
            .map_err(|_| "Droid 登录态不是合法 JSON".to_string())?
    } else {
        return Err("Droid 登录态里没有 access_token".to_string());
    };
    let identity = identity_from_droid_plaintext(&normalized)?;
    let secret = capture::droid_secret_from_plaintext(&normalized)?;
    Ok((identity, secret))
}

fn droid_bare(token: &str) -> Result<(QuotaIdentity, AccountSecret), String> {
    let plain = serde_json::json!({ "access_token": token }).to_string();
    Ok((
        identity_from_droid_plaintext(&plain)?,
        capture::droid_secret_from_plaintext(&plain)?,
    ))
}

fn parse_antigravity(raw: &str) -> Result<Vec<(QuotaIdentity, AccountSecret)>, String> {
    let value: Value =
        serde_json::from_str(raw).map_err(|_| "Antigravity 登录凭证需要是合法 JSON".to_string())?;
    let items = match value {
        Value::Array(items) => {
            if items.is_empty() {
                return Err("粘贴的 JSON 数组里没有账号".to_string());
            }
            items
        }
        other => vec![other],
    };
    items
        .iter()
        .map(|item| {
            if !item.is_object() {
                return Err("Antigravity 登录凭证需要是 JSON 对象".to_string());
            }
            let tokens = antigravity::LocalTokens {
                access_token: first_str(item, &["access_token", "accessToken"]).map(str::to_string),
                refresh_token: first_str(item, &["refresh_token", "refreshToken"])
                    .map(str::to_string),
                email: first_str(item, &["email"]).map(str::to_string),
            };
            Ok((
                identity_from_antigravity_tokens(&tokens)?,
                capture::antigravity_secret_from_tokens(&tokens)?,
            ))
        })
        .collect()
}

fn cursor_object(value: &Value) -> Result<(QuotaIdentity, AccountSecret), String> {
    let token = first_str(
        value,
        &[
            "sessionToken",
            "session_token",
            "accessToken",
            "access_token",
            "token",
        ],
    )
    .ok_or_else(|| "Cursor 登录凭证里没有会话令牌".to_string())?;
    if !is_single_token(token) {
        return Err("Cursor 会话令牌格式无效".to_string());
    }
    let email = first_str(value, &["email"]);
    build_cursor(token, email)
}

fn cursor_bare(token: &str) -> Result<(QuotaIdentity, AccountSecret), String> {
    build_cursor(token, None)
}

fn build_cursor(
    token: &str,
    email: Option<&str>,
) -> Result<(QuotaIdentity, AccountSecret), String> {
    let (user_id, session_token) = if let Some((id, rest)) = token.split_once("%3A%3A") {
        let id = id.trim();
        let rest = rest.trim();
        if id.is_empty() || rest.is_empty() {
            return Err("Cursor 会话令牌格式无效".to_string());
        }
        (id.to_string(), format!("{id}%3A%3A{rest}"))
    } else if let Some((id, rest)) = token.split_once("::") {
        let id = id.trim();
        let rest = rest.trim();
        if id.is_empty() || rest.is_empty() {
            return Err("Cursor 会话令牌格式无效".to_string());
        }
        (id.to_string(), format!("{id}%3A%3A{rest}"))
    } else {
        let built = crate::cursor_credentials::build_session_token(token).map_err(|_| {
            "Cursor 会话令牌格式无效，请粘贴含用户 ID 的 sessionToken 或完整 JWT".to_string()
        })?;
        let user_id = built
            .split_once("%3A%3A")
            .map(|(id, _)| id.to_string())
            .filter(|id| !id.is_empty())
            .ok_or_else(|| "Cursor 会话令牌格式无效".to_string())?;
        (user_id, built)
    };
    let identity = identity::stable_identity(&user_id, email, &session_token);
    Ok((
        identity,
        AccountSecret {
            access_token: session_token,
            ..AccountSecret::default()
        },
    ))
}

fn parse_grok(
    raw: &str,
    now: DateTime<Utc>,
) -> Result<Vec<(QuotaIdentity, AccountSecret)>, String> {
    let parsed: Value =
        serde_json::from_str(raw).map_err(|_| "Grok 登录凭证不是合法 JSON".to_string())?;
    let auth_metadata = capture::grok_non_secret_metadata(&parsed);
    let session = grok::parse_auth_json(raw, now)?;
    let identity = match session
        .user_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        Some(user_id) => identity::stable_identity(user_id, Some(user_id), &session.token),
        None => identity::opaque_identity(&session.token),
    };
    let refresh = session.refresh;
    let secret = AccountSecret {
        access_token: session.token,
        refresh_token: refresh.as_ref().map(|item| item.refresh_token.clone()),
        refresh_issuer: refresh.as_ref().map(|item| item.oidc_issuer.clone()),
        refresh_client_id: refresh.as_ref().map(|item| item.client_id.clone()),
        account_id: session.user_id,
        access_expires_at: session.expires_at,
        auth_metadata,
        ..AccountSecret::default()
    };
    Ok(vec![(identity, secret)])
}

fn parse_copilot(raw: &str) -> Result<Vec<(QuotaIdentity, AccountSecret)>, String> {
    if raw.starts_with('{') {
        if let Some((token, user)) = copilot::parse_copilot_config_login(raw) {
            return build_copilot(&token, user).map(|pair| vec![pair]);
        }
        let value: Value =
            serde_json::from_str(raw).map_err(|_| "Copilot 登录凭证不是合法 JSON".to_string())?;
        let token = first_str(
            &value,
            &["oauth_token", "access_token", "accessToken", "token"],
        )
        .ok_or_else(|| "Copilot 登录凭证里没有令牌".to_string())?;
        let user = first_str(&value, &["user", "login"]).map(str::to_string);
        return build_copilot(token, user).map(|pair| vec![pair]);
    }
    if raw.contains(':') && raw.contains('\n') {
        let (token, user) = copilot::parse_gh_hosts_login(raw)
            .ok_or_else(|| "Copilot hosts.yml 里没有找到 github.com 的 oauth_token".to_string())?;
        return build_copilot(&token, user).map(|pair| vec![pair]);
    }
    if !is_single_token(raw) {
        return Err("Copilot 凭证格式无法识别，请粘贴 apps.json、hosts.yml 或单行令牌".to_string());
    }
    build_copilot(raw, None).map(|pair| vec![pair])
}

fn build_copilot(
    token: &str,
    user: Option<String>,
) -> Result<(QuotaIdentity, AccountSecret), String> {
    let token = token.trim();
    if !is_single_token(token) {
        return Err("Copilot 令牌格式无效".to_string());
    }
    let user = user
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string);
    let identity = match user.as_deref() {
        Some(name) => identity::stable_identity(name, Some(name), token),
        None => identity::opaque_identity(token),
    };
    Ok((
        identity,
        AccountSecret {
            access_token: token.to_string(),
            account_id: user,
            ..AccountSecret::default()
        },
    ))
}

fn parse_opencode(raw: &str) -> Result<Vec<(QuotaIdentity, AccountSecret)>, String> {
    if raw.starts_with('{') {
        let value: Value =
            serde_json::from_str(raw).map_err(|_| "OpenCode 登录凭证不是合法 JSON".to_string())?;
        let key = value
            .get("opencode-go")
            .and_then(|entry| first_str(entry, &["key"]))
            .or_else(|| {
                first_str(
                    &value,
                    &["apiKey", "api_key", "key", "access_token", "token"],
                )
            })
            .ok_or_else(|| "OpenCode 凭证里没有可用 API Key".to_string())?;
        return opencode_bare(key).map(|pair| vec![pair]);
    }
    if !is_single_token(raw) {
        return Err("OpenCode 凭证格式无法识别，请粘贴 auth.json 或 API Key".to_string());
    }
    opencode_bare(raw).map(|pair| vec![pair])
}

fn opencode_bare(key: &str) -> Result<(QuotaIdentity, AccountSecret), String> {
    if !is_single_token(key) {
        return Err("OpenCode API Key 格式无效".to_string());
    }
    Ok((
        identity::opaque_identity(key),
        AccountSecret {
            access_token: key.to_string(),
            ..AccountSecret::default()
        },
    ))
}

fn devin_object(value: &Value) -> Result<(QuotaIdentity, AccountSecret), String> {
    let key = first_str(value, &["apiKey", "api_key", "access_token", "token"])
        .ok_or_else(|| "Devin 凭证里没有可用令牌".to_string())?;
    devin_bare(key)
}

fn devin_bare(key: &str) -> Result<(QuotaIdentity, AccountSecret), String> {
    if !is_single_token(key) {
        return Err("Devin 令牌格式无效".to_string());
    }
    Ok((
        identity::opaque_identity(key),
        AccountSecret {
            access_token: key.to_string(),
            ..AccountSecret::default()
        },
    ))
}

fn first_str<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    })
}

fn is_single_token(raw: &str) -> bool {
    !raw.is_empty() && !raw.chars().any(char::is_whitespace)
}
