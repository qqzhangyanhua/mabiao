//! 额度账号原地切换（仅纯 JSON CLI 凭证，经 ADR 0010 三重保护）与 IDE 隔离目录启动。
//!
//! 边界：
//! - 仅对纯 JSON 凭证文件的 CLI 平台执行原地切换：Codex、Claude、Grok、OpenCode、Cursor CLI。
//! - 绝不写入任何第三方数据库（`state.vscdb` / sqlite / leveldb）。
//! - 写文件必须经 `user_files::write_quota_auth_file`（mtime 校验、0600 备份、0600 原子 rename）。
//! - 切换前自动检测并抓拍尚未保存的当前本机登录，避免切换后原账号丢失。

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{
    backoff, capture, fingerprints_match, import_default_in, list, load_resolved,
    probe_provider_in, store_refreshed_tokens, AccountSecret, QuotaAccountPanelDto,
    QuotaAccountPaths, QuotaAccountSource, ResolvedQuotaAccount,
};
use crate::cursor_credentials;
use crate::domain::OfficialQuotaProvider;
use crate::official_quota::{antigravity, QuotaEnv};
use crate::user_files;

const GROK_DEFAULT_SCOPE: &str = "https://auth.x.ai";
const OPENCODE_ENTRY: &str = "opencode-go";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchAccountResultDto {
    pub switched_id: String,
    pub provider: String,
    pub account_name: String,
    pub target_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_account_id: Option<String>,
    pub auto_saved_previous: bool,
    pub backed_up_original: bool,
    pub note: String,
    pub panel: QuotaAccountPanelDto,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IsolatedLaunchSpec {
    pub app_label: String,
    pub program: String,
    pub args: Vec<String>,
    pub command_preview: String,
}

pub fn switch_account_in(
    env: &QuotaEnv,
    data_dir: &Path,
    account_id: &str,
) -> Result<SwitchAccountResultDto, String> {
    let _guard = switch_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    let accounts = load_resolved(&env.paths.accounts);
    let target = accounts
        .iter()
        .find(|item| item.config.id == account_id)
        .ok_or_else(|| "找不到这个额度账号".to_string())?;
    if !target.config.enabled {
        return Err("该账号已停用，请先启用后再切换".to_string());
    }
    let provider = OfficialQuotaProvider::parse(&target.config.provider)
        .ok_or_else(|| format!("不支持的提供方：{}", target.config.provider))?;

    if provider == OfficialQuotaProvider::Antigravity {
        return switch_antigravity_keychain(env, &accounts, target);
    }

    let target_path = target_auth_path(env, provider)?;
    let secret = resolve_switch_secret(target, provider, env.now())?;

    let (previous_account_id, auto_saved_previous) =
        preserve_displaced_login(env, &accounts, target, provider);

    let existed = target_path.is_file();
    let expected_mtime = user_files::observe_mtime(&target_path)?;
    let (payload_bytes, cursor_jwt) = match provider {
        OfficialQuotaProvider::Codex => (build_codex_auth_bytes(&secret, env.now())?, None),
        OfficialQuotaProvider::Claude => (build_claude_credentials_bytes(&secret)?, None),
        OfficialQuotaProvider::Grok => (build_grok_auth_bytes(&secret)?, None),
        OfficialQuotaProvider::OpenCode => {
            (build_opencode_auth_bytes(&secret, &target_path)?, None)
        }
        OfficialQuotaProvider::Cursor => {
            let (jwt, bytes) = build_cursor_cli_auth_bytes(&secret, &target_path)?;
            (bytes, Some(jwt))
        }
        _ => unreachable!("target_auth_path already filtered providers"),
    };

    user_files::write_quota_auth_file(
        env.scan_env.home(),
        data_dir,
        &target_path,
        &target_path,
        &payload_bytes,
        expected_mtime.as_deref(),
    )?;

    if let Some(jwt) = cursor_jwt.as_deref() {
        env.transport.write_cursor_agent_keychain_token(jwt)?;
    }

    backoff::clear(&env.paths.backoff, &target.config.id);
    backoff::clear(&env.paths.backoff, provider.as_str());

    let panel = list(&env.paths.accounts);
    let note = build_switch_note(provider, &target.config.name, auto_saved_previous, existed);
    Ok(SwitchAccountResultDto {
        switched_id: target.config.id.clone(),
        provider: provider.as_str().to_string(),
        account_name: target.config.name.clone(),
        target_path: target_path.to_string_lossy().into_owned(),
        previous_account_id,
        auto_saved_previous,
        backed_up_original: existed,
        note,
        panel,
    })
}

pub fn isolated_launch_spec(
    provider: OfficialQuotaProvider,
    profile_dir: &str,
    target_os: &str,
) -> Result<IsolatedLaunchSpec, String> {
    let dir = profile_dir.trim();
    if dir.is_empty() {
        return Err("该账号未配置隔离目录".to_string());
    }
    let (app_label, mac_app, cli_bin) = match provider {
        OfficialQuotaProvider::Cursor => ("Cursor", "Cursor", "cursor"),
        OfficialQuotaProvider::Antigravity => ("Antigravity", "Antigravity", "antigravity"),
        OfficialQuotaProvider::Devin => ("Windsurf", "Windsurf", "windsurf"),
        _ => {
            return Err("该平台为 CLI 工具，请复制隔离环境变量命令在终端中启动".to_string());
        }
    };

    let (program, args, command_preview) = if target_os == "macos" {
        (
            "open".to_string(),
            vec![
                "-n".to_string(),
                "-a".to_string(),
                mac_app.to_string(),
                "--args".to_string(),
                "--user-data-dir".to_string(),
                dir.to_string(),
            ],
            format!(
                "open -n -a {mac_app} --args --user-data-dir {}",
                shell_quote(dir)
            ),
        )
    } else {
        (
            cli_bin.to_string(),
            vec!["--user-data-dir".to_string(), dir.to_string()],
            format!("{cli_bin} --user-data-dir {}", shell_quote(dir)),
        )
    };

    Ok(IsolatedLaunchSpec {
        app_label: app_label.to_string(),
        program,
        args,
        command_preview,
    })
}

pub fn launch_isolated_instance(
    paths: &QuotaAccountPaths,
    account_id: &str,
) -> Result<String, String> {
    let accounts = load_resolved(paths);
    let target = accounts
        .iter()
        .find(|item| item.config.id == account_id)
        .ok_or_else(|| "找不到这个额度账号".to_string())?;
    let provider = OfficialQuotaProvider::parse(&target.config.provider)
        .ok_or_else(|| format!("不支持的提供方：{}", target.config.provider))?;
    let profile_dir = target
        .config
        .profile_dir
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
        .ok_or_else(|| "该账号未配置隔离目录，无法启动独立实例".to_string())?;
    let dir_path = Path::new(profile_dir);
    if !dir_path.is_dir() {
        return Err("配置的隔离目录不存在，请先检查目录路径".to_string());
    }

    let spec = isolated_launch_spec(provider, profile_dir, std::env::consts::OS)?;
    std::process::Command::new(&spec.program)
        .args(&spec.args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|error| format!("启动 {} 隔离实例失败：{error}", spec.app_label))?;

    Ok(format!(
        "已启动 {} 隔离实例（{}）",
        spec.app_label, target.config.name
    ))
}

fn switch_antigravity_keychain(
    env: &QuotaEnv,
    accounts: &[ResolvedQuotaAccount],
    target: &ResolvedQuotaAccount,
) -> Result<SwitchAccountResultDto, String> {
    let provider = OfficialQuotaProvider::Antigravity;
    let secret = resolve_switch_secret(target, provider, env.now())?;

    let mut access_token = secret.access_token.trim().to_string();
    let mut refresh_token = nonempty(secret.refresh_token.as_deref());
    let mut expires_at = nonempty(secret.access_expires_at.as_deref());

    let needs_refresh = access_token.is_empty()
        || expires_at
            .as_deref()
            .and_then(|raw| DateTime::parse_from_rfc3339(raw).ok())
            .is_some_and(|dt| dt.with_timezone(&Utc) <= env.now() + chrono::Duration::seconds(60));
    if needs_refresh {
        if let Some(rt) = refresh_token.as_deref() {
            let clients = env.transport.antigravity_oauth_clients()?;
            let (new_access, rotated_refresh) = antigravity::exchange_refresh_token_via(
                env.transport.as_ref(),
                &env.rebase_url(antigravity::TOKEN_URL),
                rt,
                &clients,
            )?;
            access_token = new_access;
            if let Some(rotated) = rotated_refresh.filter(|value| !value.trim().is_empty()) {
                refresh_token = Some(rotated);
            }
            expires_at = Some((env.now() + chrono::Duration::seconds(3599)).to_rfc3339());
            if let Some(secrets_path) = target.secrets_path.as_deref() {
                let _ = store_refreshed_tokens(
                    secrets_path,
                    &target.config.id,
                    &access_token,
                    refresh_token.as_deref(),
                    expires_at.as_deref(),
                );
            }
        }
    }
    if access_token.is_empty() {
        return Err("该 Antigravity 账号缺少可用的访问令牌或刷新令牌，请重新授权".to_string());
    }

    let existing_blob = env.transport.antigravity_keychain_blob();
    let email = target
        .config
        .hint
        .trim()
        .contains('@')
        .then(|| target.config.hint.trim());
    let encoded = antigravity::encode_keyring_blob(
        existing_blob.as_deref(),
        &access_token,
        refresh_token.as_deref(),
        email,
        expires_at.as_deref(),
        env.now(),
    )?;

    let (previous_account_id, auto_saved_previous) =
        preserve_displaced_login(env, accounts, target, provider);

    env.transport.write_antigravity_keychain_blob(&encoded)?;

    backoff::clear(&env.paths.backoff, &target.config.id);
    backoff::clear(&env.paths.backoff, provider.as_str());

    let panel = list(&env.paths.accounts);
    let mut parts = vec![format!(
        "已将 AGY / Antigravity 钥匙串切换到「{}」（未改动桌面端 state.vscdb）",
        target.config.name
    )];
    if auto_saved_previous {
        parts.push("切换前已自动保存原登录态快照".to_string());
    }
    Ok(SwitchAccountResultDto {
        switched_id: target.config.id.clone(),
        provider: provider.as_str().to_string(),
        account_name: target.config.name.clone(),
        target_path: "keychain://gemini/antigravity".to_string(),
        previous_account_id,
        auto_saved_previous,
        backed_up_original: false,
        note: parts.join("；"),
        panel,
    })
}

fn target_auth_path(env: &QuotaEnv, provider: OfficialQuotaProvider) -> Result<PathBuf, String> {
    match provider {
        OfficialQuotaProvider::Codex => Ok(env.codex_auth_path()),
        OfficialQuotaProvider::Claude => Ok(env.claude_credentials_path()),
        OfficialQuotaProvider::Grok => Ok(env.grok_auth_path()),
        OfficialQuotaProvider::OpenCode => Ok(env.opencode_auth_path()),
        OfficialQuotaProvider::Cursor => env
            .cursor_cli_auth_paths()
            .into_iter()
            .next()
            .ok_or_else(|| "无法确定 Cursor CLI 凭证文件路径".to_string()),
        OfficialQuotaProvider::Devin => Err(
            "桌面端 IDE 的 state.vscdb 按安全边界保持只读；请添加隔离目录账号并使用「启动实例」多开"
                .to_string(),
        ),
        OfficialQuotaProvider::Copilot | OfficialQuotaProvider::Droid => Err(
            "该平台凭证依赖系统钥匙串或外部 CLI 托管，暂不支持原地覆盖切换".to_string(),
        ),
        OfficialQuotaProvider::Antigravity => {
            unreachable!("Antigravity handled by switch_antigravity_keychain")
        }
    }
}

fn resolve_switch_secret(
    account: &ResolvedQuotaAccount,
    provider: OfficialQuotaProvider,
    now: DateTime<Utc>,
) -> Result<AccountSecret, String> {
    if account.config.source == QuotaAccountSource::ProfileDir {
        let dir = account
            .config
            .profile_dir
            .as_deref()
            .map(str::trim)
            .filter(|dir| !dir.is_empty())
            .ok_or_else(|| "该隔离目录账号缺少目录路径".to_string())?;
        return capture::capture_secret_at(provider, Path::new(dir), now);
    }
    let secret = account
        .secret
        .clone()
        .ok_or_else(|| "该账号尚未保存可用凭证，请先重新导入或重新授权".to_string())?;
    let has_refresh = provider == OfficialQuotaProvider::Antigravity
        && nonempty(secret.refresh_token.as_deref()).is_some();
    if secret.access_token.trim().is_empty() && !has_refresh {
        return Err("该账号缺少访问令牌，请先刷新或重新导入凭证".to_string());
    }
    Ok(secret)
}

/// 切换前检查当前本机登录：如果尚未被已有额度账号收录，就自动抓拍成快照，避免切号丢原号。
fn preserve_displaced_login(
    env: &QuotaEnv,
    accounts: &[ResolvedQuotaAccount],
    target: &ResolvedQuotaAccount,
    provider: OfficialQuotaProvider,
) -> (Option<String>, bool) {
    let Some(live) = probe_provider_in(env, provider) else {
        return (None, false);
    };
    if fingerprints_match(&target.config.fingerprint, &live.fingerprint) {
        return (None, false);
    }
    if let Some(existing) = accounts.iter().find(|item| {
        item.config.provider == provider.as_str()
            && fingerprints_match(&item.config.fingerprint, &live.fingerprint)
    }) {
        return (Some(existing.config.id.clone()), false);
    }
    match import_default_in(env, provider) {
        Ok(saved) => (Some(saved.saved_id), true),
        Err(_) => (None, false),
    }
}

fn build_codex_auth_bytes(secret: &AccountSecret, now: DateTime<Utc>) -> Result<Vec<u8>, String> {
    let mut root = Map::new();
    root.insert(
        "auth_mode".to_string(),
        Value::String("chatgpt".to_string()),
    );
    root.insert("OPENAI_API_KEY".to_string(), Value::Null);
    root.insert("last_refresh".to_string(), Value::String(now.to_rfc3339()));

    let mut tokens = Map::new();
    tokens.insert(
        "access_token".to_string(),
        Value::String(secret.access_token.trim().to_string()),
    );
    if let Some(refresh) = nonempty(secret.refresh_token.as_deref()) {
        tokens.insert("refresh_token".to_string(), Value::String(refresh));
    }
    if let Some(account_id) = nonempty(secret.account_id.as_deref()) {
        tokens.insert("account_id".to_string(), Value::String(account_id));
    }
    root.insert("tokens".to_string(), Value::Object(tokens));
    serialize_pretty(&Value::Object(root))
}

fn build_claude_credentials_bytes(secret: &AccountSecret) -> Result<Vec<u8>, String> {
    let mut oauth = Map::new();
    if let Some(meta) = secret.auth_metadata.as_ref().and_then(Value::as_object) {
        for key in ["scopes", "subscriptionType", "rateLimitTier"] {
            if let Some(item) = meta.get(key) {
                oauth.insert(key.to_string(), item.clone());
            }
        }
    }
    oauth.insert(
        "accessToken".to_string(),
        Value::String(secret.access_token.trim().to_string()),
    );
    if let Some(refresh) = nonempty(secret.refresh_token.as_deref()) {
        oauth.insert("refreshToken".to_string(), Value::String(refresh));
    }
    if let Some(expires_at) = secret
        .access_expires_at
        .as_deref()
        .and_then(|raw| DateTime::parse_from_rfc3339(raw).ok())
        .map(|dt| dt.timestamp_millis())
    {
        oauth.insert("expiresAt".to_string(), Value::from(expires_at));
    }
    let mut root = Map::new();
    root.insert("claudeAiOauth".to_string(), Value::Object(oauth));
    serialize_pretty(&Value::Object(root))
}

fn build_grok_auth_bytes(secret: &AccountSecret) -> Result<Vec<u8>, String> {
    let meta = secret.auth_metadata.as_ref().and_then(Value::as_object);
    let scope_key = meta
        .and_then(|map| map.get("scope"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|scope| !scope.is_empty())
        .unwrap_or(GROK_DEFAULT_SCOPE)
        .to_string();
    let uses_key_field = meta
        .and_then(|map| map.get("uses_key_field"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let mut entry = Map::new();
    let token = secret.access_token.trim().to_string();
    if uses_key_field {
        entry.insert("key".to_string(), Value::String(token.clone()));
    }
    entry.insert("access_token".to_string(), Value::String(token));
    if let Some(refresh) = nonempty(secret.refresh_token.as_deref()) {
        entry.insert("refresh_token".to_string(), Value::String(refresh));
    }
    if let Some(issuer) = nonempty(secret.refresh_issuer.as_deref()) {
        entry.insert("oidc_issuer".to_string(), Value::String(issuer));
    }
    if let Some(client_id) = nonempty(secret.refresh_client_id.as_deref()) {
        entry.insert("oidc_client_id".to_string(), Value::String(client_id));
    }
    if let Some(user_id) = nonempty(secret.account_id.as_deref()) {
        entry.insert("user_id".to_string(), Value::String(user_id));
    }
    if let Some(expires_at) = nonempty(secret.access_expires_at.as_deref()) {
        entry.insert("expires_at".to_string(), Value::String(expires_at));
    }
    let mut root = Map::new();
    root.insert(scope_key, Value::Object(entry));
    serialize_pretty(&Value::Object(root))
}

/// OpenCode 的 `auth.json` 可能同时保存其它模型提供商密钥，只合并更新 `opencode-go` 条目。
fn build_opencode_auth_bytes(
    secret: &AccountSecret,
    existing_path: &Path,
) -> Result<Vec<u8>, String> {
    let mut root = if existing_path.is_file() {
        let raw = std::fs::read_to_string(existing_path)
            .map_err(|error| format!("读取现有 OpenCode auth.json 失败：{error}"))?;
        let parsed: Value = serde_json::from_str(&raw)
            .map_err(|_| "现有 OpenCode auth.json 不是合法 JSON，已中止切换以防覆盖".to_string())?;
        match parsed {
            Value::Object(map) => map,
            _ => {
                return Err(
                    "现有 OpenCode auth.json 根结构不是对象，已中止切换以防覆盖".to_string()
                );
            }
        }
    } else {
        Map::new()
    };

    let mut entry = root
        .remove(OPENCODE_ENTRY)
        .and_then(|value| match value {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default();
    entry
        .entry("type".to_string())
        .or_insert_with(|| Value::String("api".to_string()));
    entry.insert(
        "key".to_string(),
        Value::String(secret.access_token.trim().to_string()),
    );
    root.insert(OPENCODE_ENTRY.to_string(), Value::Object(entry));
    serialize_pretty(&Value::Object(root))
}

fn build_cursor_cli_auth_bytes(
    secret: &AccountSecret,
    existing_path: &Path,
) -> Result<(String, Vec<u8>), String> {
    let raw = secret.access_token.trim();
    let jwt = raw
        .split_once("%3A%3A")
        .or_else(|| raw.split_once("::"))
        .map(|(_, token)| token.trim())
        .unwrap_or(raw);
    cursor_credentials::build_session_token(jwt)
        .map_err(|_| "Cursor 凭证不含有效 WorkOS JWT，无法切换到 cursor-agent CLI".to_string())?;

    let mut root = if existing_path.is_file() {
        std::fs::read_to_string(existing_path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|value| match value {
                Value::Object(map) => Some(map),
                _ => None,
            })
            .unwrap_or_default()
    } else {
        Map::new()
    };
    root.insert("accessToken".to_string(), Value::String(jwt.to_string()));
    root.remove("access_token");
    root.remove("refreshToken");
    root.remove("refresh_token");
    Ok((jwt.to_string(), serialize_pretty(&Value::Object(root))?))
}

fn build_switch_note(
    provider: OfficialQuotaProvider,
    account_name: &str,
    auto_saved_previous: bool,
    backed_up_original: bool,
) -> String {
    let mut parts = Vec::new();
    match provider {
        OfficialQuotaProvider::Cursor => {
            parts.push(format!(
                "已将 cursor-agent CLI 切换到「{account_name}」（未改动 Cursor 桌面端 state.vscdb）"
            ));
        }
        OfficialQuotaProvider::Claude => {
            parts.push(format!("已将 Claude Code 凭证文件切换到「{account_name}」"));
            #[cfg(target_os = "macos")]
            parts.push("若 macOS Claude Code 走系统钥匙串，需重启或重新读取文件".to_string());
        }
        _ => {
            parts.push(format!(
                "已将 {} 切换到「{account_name}」",
                provider.display_name()
            ));
        }
    }
    if auto_saved_previous {
        parts.push("切换前已自动保存原登录态快照".to_string());
    }
    if backed_up_original {
        parts.push("原凭证文件已按 ADR 0010 备份".to_string());
    }
    parts.join("；")
}

fn nonempty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn serialize_pretty(value: &Value) -> Result<Vec<u8>, String> {
    let mut bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| format!("序列化凭证 JSON 失败：{error}"))?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn shell_quote(value: &str) -> String {
    if value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b':'))
    {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

fn switch_lock() -> &'static Mutex<()> {
    static LOCK: Mutex<()> = Mutex::new(());
    &LOCK
}
