//! 从本机 Cursor 客户端或 cursor-agent CLI 读登录态，免去手动粘贴 cookie。
//!
//! 发现顺序（仅默认本机路径；显式目录/文件只读指定 `state.vscdb`，绝不碰钥匙串）：
//! 1. Cursor 客户端 globalStorage `state.vscdb` 的 `ItemTable`（`cursorAuth/accessToken`）。
//!    旧版是明文 WorkOS JWT；Cursor 3.31+ 启用 Electron `safeStorage` 后写成
//!    `cursor-safe-storage:v1:<base64>`（对应钥匙串条目由 Cursor.app 原生创建，外部读取会弹系统授权框，不强读）。
//! 2. macOS 登录钥匙串里 `cursor-agent` 写入的 `service="cursor-access-token"` / `account="cursor-user"`：
//!    `cursor-agent` 自己走 `/usr/bin/security` 写入，ACL 信任 `/usr/bin/security` 本身，通常不弹窗，并配 5 秒超时。
//! 3. Cursor CLI 文件存储兜底：`~/.cursor/auth.json`、`~/.config/cursor/auth.json` 等。
//!
//! cursor.com 的接口要的是 cookie 值 `<userId>%3A%3A<jwt>`，userId 是 JWT
//! `sub`（形如 `google-oauth|user_01J…`）里 `|` 之后那段。
//!
//! 只读，不写 Cursor 的任何文件。

use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::vscode_state;

const ACCESS_TOKEN_KEY: &str = "cursorAuth/accessToken";
const EMAIL_KEY: &str = "cursorAuth/cachedEmail";
const MEMBERSHIP_KEY: &str = "cursorAuth/stripeMembershipType";
const SAFE_STORAGE_PREFIX: &str = "cursor-safe-storage:v1:";
/// 快到期就当过期，别让一次刷新卡在半路。
const EXPIRY_SKEW_MS: i64 = 60_000;

/// Cursor 3.31+ 默认用 Electron safeStorage 加密保存 `cursorAuth/accessToken`。
pub const ENCRYPTED_STORAGE_ERROR: &str =
    "本机 Cursor 已加密存储登录态，请先运行 cursor-agent login，或在设置页粘贴 Cursor 会话令牌";

#[cfg(target_os = "macos")]
const CLI_KEYCHAIN_SERVICE: &str = "cursor-access-token";
#[cfg(target_os = "macos")]
const CLI_KEYCHAIN_ACCOUNT: &str = "cursor-user";
#[cfg(target_os = "macos")]
const KEYCHAIN_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalCredential {
    /// 拼好的 `WorkosCursorSessionToken` cookie 值。
    pub session_token: String,
    pub email: Option<String>,
    pub membership: Option<String>,
    /// JWT `exp`，毫秒；缺字段则为 None（不当成过期）。
    pub expires_at_ms: Option<i64>,
}

impl LocalCredential {
    pub fn is_expired_at(&self, now_ms: i64) -> bool {
        match self.expires_at_ms {
            Some(exp) => exp <= now_ms + EXPIRY_SKEW_MS,
            None => false,
        }
    }

    pub fn is_expired(&self) -> bool {
        self.is_expired_at(chrono::Utc::now().timestamp_millis())
    }

    pub fn expires_at_rfc3339(&self) -> Option<String> {
        self.expires_at_ms
            .and_then(chrono::DateTime::from_timestamp_millis)
            .map(|dt| dt.to_rfc3339())
    }
}

pub fn global_storage_dir() -> Option<PathBuf> {
    vscode_state::global_storage_dir("Cursor")
}

pub fn cli_auth_paths_in(
    home: &Path,
    config_dir: Option<&Path>,
    xdg_config_home: Option<&Path>,
) -> Vec<PathBuf> {
    let mut paths = vec![
        home.join(".cursor").join("auth.json"),
        home.join(".config").join("cursor").join("auth.json"),
    ];
    if let Some(xdg) = xdg_config_home.filter(|path| !path.as_os_str().is_empty()) {
        let candidate = xdg.join("cursor").join("auth.json");
        if !paths.contains(&candidate) {
            paths.push(candidate);
        }
    }
    if let Some(dir) = config_dir {
        for folder in ["Cursor", "cursor"] {
            let candidate = dir.join(folder).join("auth.json");
            if !paths.contains(&candidate) {
                paths.push(candidate);
            }
        }
    }
    paths
}

/// 读本机登录态。任何一步失败都返回 None：这是「有就用」的加分项，不是必需路径。
pub fn read_local_credential() -> Option<LocalCredential> {
    read_local_credential_result().ok().flatten()
}

/// 读本机默认 Cursor 登录态，保留加密存储等诊断错误供调用方展示。
pub fn read_local_credential_result() -> Result<Option<LocalCredential>, String> {
    let home = crate::ingest::default_home();
    let config_dir = dirs::config_dir();
    let xdg_config_home = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let storage = global_storage_dir();
    let cli_paths = cli_auth_paths_in(&home, config_dir.as_deref(), xdg_config_home.as_deref());
    resolve_default_credential(
        storage.as_deref(),
        &cli_paths,
        macos_cursor_agent_access_token,
        chrono::Utc::now().timestamp_millis(),
    )
}

/// 默认本机发现顺序：`state.vscdb` 明文 JWT → `cursor-agent` 钥匙串 → Cursor CLI `auth.json`。
/// `keychain_token` 按需惰性求值且与 `cli_auth_paths` 一样由调用方注入：
/// 明文 `state.vscdb` 已有效时不派生子进程，单测也不碰宿主机钥匙串或家目录。
pub(crate) fn resolve_default_credential(
    storage_dir: Option<&Path>,
    cli_auth_paths: &[PathBuf],
    keychain_token: impl FnOnce() -> Option<String>,
    now_ms: i64,
) -> Result<Option<LocalCredential>, String> {
    let mut first_expired: Option<LocalCredential> = None;
    let mut storage_error: Option<String> = None;
    let mut storage_meta: (Option<String>, Option<String>) = (None, None);

    if let Some(dir) = storage_dir {
        storage_meta = read_metadata_at(dir);
        match read_credential_at(dir) {
            Ok(Some(cred)) if !cred.is_expired_at(now_ms) => return Ok(Some(cred)),
            Ok(Some(cred)) => {
                first_expired.get_or_insert(cred);
            }
            Ok(None) => {}
            Err(error) => storage_error = Some(error),
        }
    }

    if let Some(token) = keychain_token() {
        let token = token.trim();
        if !token.is_empty() {
            if let Ok(cred) =
                credential_from_access_token(token, storage_meta.0.clone(), storage_meta.1.clone())
            {
                if !cred.is_expired_at(now_ms) {
                    return Ok(Some(cred));
                }
                first_expired.get_or_insert(cred);
            }
        }
    }

    for path in cli_auth_paths {
        let Ok(Some(token)) = read_cli_auth_token_at(path) else {
            continue;
        };
        if let Ok(cred) =
            credential_from_access_token(&token, storage_meta.0.clone(), storage_meta.1.clone())
        {
            if !cred.is_expired_at(now_ms) {
                return Ok(Some(cred));
            }
            first_expired.get_or_insert(cred);
        }
    }

    if let Some(expired) = first_expired {
        return Ok(Some(expired));
    }
    if let Some(error) = storage_error {
        return Err(error);
    }
    Ok(None)
}

pub fn read_credential_at(global_storage: &Path) -> Result<Option<LocalCredential>, String> {
    let Some(conn) = vscode_state::open_read_only(global_storage)? else {
        return Ok(None);
    };
    let Some(access_token) = vscode_state::read_item(&conn, ACCESS_TOKEN_KEY) else {
        return Ok(None);
    };
    if access_token.is_empty() {
        return Ok(None);
    }
    if access_token.starts_with(SAFE_STORAGE_PREFIX) {
        return Err(ENCRYPTED_STORAGE_ERROR.to_string());
    }
    let email = vscode_state::read_item(&conn, EMAIL_KEY).filter(|value| !value.is_empty());
    let membership =
        vscode_state::read_item(&conn, MEMBERSHIP_KEY).filter(|value| !value.is_empty());
    credential_from_access_token(&access_token, email, membership).map(Some)
}

fn read_metadata_at(global_storage: &Path) -> (Option<String>, Option<String>) {
    let Ok(Some(conn)) = vscode_state::open_read_only(global_storage) else {
        return (None, None);
    };
    let email = vscode_state::read_item(&conn, EMAIL_KEY).filter(|value| !value.is_empty());
    let membership =
        vscode_state::read_item(&conn, MEMBERSHIP_KEY).filter(|value| !value.is_empty());
    (email, membership)
}

pub(crate) fn credential_from_access_token(
    access_token: &str,
    email: Option<String>,
    membership: Option<String>,
) -> Result<LocalCredential, String> {
    let access_token = access_token.trim();
    if access_token.is_empty() {
        return Err("本机 Cursor 登录态为空".to_string());
    }
    Ok(LocalCredential {
        session_token: build_session_token(access_token)?,
        email,
        membership,
        expires_at_ms: expires_at_ms(access_token),
    })
}

fn read_cli_auth_token_at(path: &Path) -> Result<Option<String>, String> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("读取 Cursor CLI 登录态失败：{error}")),
    };
    let value: Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(_) => return Ok(None),
    };
    Ok(value
        .get("accessToken")
        .or_else(|| value.get("access_token"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_string))
}

/// 读取 `cursor-agent` 经 `/usr/bin/security` 写入的登录钥匙串 JWT。
/// 与 Droid / Antigravity 走同一条已授权的 `/usr/bin/security` 路径，通常不弹授权框；
/// 带 5 秒超时保护，锁屏或需要交互时主动终止子进程。
#[cfg(target_os = "macos")]
pub(crate) fn macos_cursor_agent_access_token() -> Option<String> {
    use std::io::Read;
    use std::process::Stdio;

    let mut child = std::process::Command::new("/usr/bin/security")
        .args([
            "find-generic-password",
            "-a",
            CLI_KEYCHAIN_ACCOUNT,
            "-s",
            CLI_KEYCHAIN_SERVICE,
            "-w",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let mut stdout = child.stdout.take();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(out) = stdout.as_mut() {
            let _ = out.read_to_end(&mut buf);
        }
        let _ = tx.send(buf);
    });

    match rx.recv_timeout(KEYCHAIN_TIMEOUT) {
        Ok(stdout_bytes) => {
            let status = child.wait().ok()?;
            if !status.success() {
                return None;
            }
            String::from_utf8(stdout_bytes)
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            None
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn macos_cursor_agent_access_token() -> Option<String> {
    None
}

/// 切换 `cursor-agent` CLI 登录态时更新 macOS 登录钥匙串里的 `cursor-access-token` 条目。
/// 通过 `/usr/bin/security -i` 标准输入传递令牌，不把 JWT 暴露到进程命令行参数，也不碰 Cursor 桌面端条目。
#[cfg(target_os = "macos")]
pub(crate) fn write_macos_cursor_agent_access_token(access_token: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;

    let token = access_token.trim();
    if token.is_empty()
        || !token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err("Cursor CLI 令牌格式无效，无法写入钥匙串".to_string());
    }

    let mut child = std::process::Command::new("/usr/bin/security")
        .arg("-i")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("启动钥匙串工具失败：{error}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let line = format!(
            "add-generic-password -U -a {CLI_KEYCHAIN_ACCOUNT} -s {CLI_KEYCHAIN_SERVICE} -w {token}\n"
        );
        stdin
            .write_all(line.as_bytes())
            .map_err(|error| format!("写入钥匙串命令失败：{error}"))?;
    }

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait());
    });

    match rx.recv_timeout(KEYCHAIN_TIMEOUT) {
        Ok(Ok(status)) if status.success() => Ok(()),
        Ok(Ok(_)) => Err("更新 cursor-agent 钥匙串失败，请确认登录钥匙串已解锁".to_string()),
        Ok(Err(error)) => Err(format!("等待钥匙串工具失败：{error}")),
        Err(_) => Err("更新 cursor-agent 钥匙串超时，请确认登录钥匙串已解锁".to_string()),
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn write_macos_cursor_agent_access_token(_access_token: &str) -> Result<(), String> {
    Ok(())
}

/// `<userId>%3A%3A<jwt>` —— cursor.com 认的就是这个形状。
pub fn build_session_token(access_token: &str) -> Result<String, String> {
    let claims = decode_claims(access_token)?;
    let sub = claims
        .get("sub")
        .and_then(Value::as_str)
        .ok_or_else(|| "本机 Cursor 登录态缺少 sub".to_string())?;
    let user_id = sub.rsplit('|').next().unwrap_or(sub).trim();
    if user_id.is_empty() {
        return Err("本机 Cursor 登录态的 sub 里没有用户 ID".to_string());
    }
    Ok(format!("{user_id}%3A%3A{access_token}"))
}

pub fn expires_at_ms(access_token: &str) -> Option<i64> {
    decode_claims(access_token)
        .ok()?
        .get("exp")
        .and_then(Value::as_i64)
        .map(|seconds| seconds * 1000)
}

fn decode_claims(jwt: &str) -> Result<Value, String> {
    let payload = jwt
        .split('.')
        .nth(1)
        .filter(|part| !part.is_empty())
        .ok_or_else(|| "本机 Cursor 登录态不是合法 JWT".to_string())?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .map_err(|error| format!("解析本机 Cursor 登录态失败：{error}"))?;
    serde_json::from_slice(&bytes).map_err(|error| format!("解析本机 Cursor 登录态失败：{error}"))
}
