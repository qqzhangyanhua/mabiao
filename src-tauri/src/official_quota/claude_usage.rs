//! Claude 官方额度的首选来源：直接问 `GET /api/oauth/usage`，凭证用 Claude Code
//! 自己存的登录态。
//!
//! 这条比 statusline hook 好在零配置——不用改用户的 `settings.json`，也不用等他
//! 打开一次 Claude Code。读不到就由调用方回落到 statusline 捕获文件。
//!
//! 凭证在 Claude 配置根下的 `.credentials.json` 的 `claudeAiOauth`：`accessToken` +
//! `expiresAt`（毫秒）。候选顺序：`CLAUDE_CONFIG_DIR`（设置页 / 环境变量，可逗号多路径）
//! → `~/.claude` → `~/.config/claude`。只读已有文件，不回写。macOS 上 Claude Code
//! 以钥匙串为准、文件为镜像。零配置这条不写第三方文件，也不主动刷新（见 ADR 0010），
//! 过期就提示用户打开一次 Claude Code。已导入的额度账号若应用密钥文件里已有
//! refresh token，续期只更新那份应用自己的文件。
//!
//! 接口要求登录态带 `user:profile` scope；`claude setup-token` 生成的纯推理 token
//! 没有这个 scope，会被拒，所以先在本地筛掉，给一句能照做的提示。

use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::domain::{OfficialQuotaWindow, Source};
#[cfg(test)]
use crate::ingest::PathOverrides;
use crate::official_quota::{
    parse_resets_at, sanitize_percent, HttpRequest, QuotaEnv, QuotaPaths, QuotaTransport,
};
use crate::scan_paths::ScanEnv;

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const OAUTH_BETA: &str = "oauth-2025-04-20";
const USER_AGENT: &str = "claude-code/2.1.69";
const USAGE_SCOPE: &str = "user:profile";
const TIMEOUT: Duration = Duration::from_secs(12);
/// 顶层的固定窗口：键名 → (kind, 中文标签)。
const WINDOWS: [(&str, &str, &str); 3] = [
    ("five_hour", "session_5h", "5 小时"),
    ("seven_day", "weekly", "7 天"),
    ("seven_day_sonnet", "weekly_sonnet", "7 天 Sonnet"),
];

pub fn fetch_usage() -> Result<(Vec<OfficialQuotaWindow>, String), String> {
    fetch_usage_in(&QuotaEnv::live(QuotaPaths::app_data()))
}

pub fn fetch_usage_in(env: &QuotaEnv) -> Result<(Vec<OfficialQuotaWindow>, String), String> {
    let token = load_access_token_at(&env.claude_credentials_path(), env.now())?;
    fetch_with_access_token_in(env, &token)
}

/// 用调用方给的 access token 取用量。不读本机文件，也不刷新。
pub(crate) fn fetch_with_access_token_in(
    env: &QuotaEnv,
    token: &str,
) -> Result<(Vec<OfficialQuotaWindow>, String), String> {
    let url = env.rebase_url(USAGE_URL);
    let now = env.now();
    let raw = request_usage_via(env.transport.as_ref(), token, &url, now)?;
    Ok((parse_usage(&raw)?, now.to_rfc3339()))
}

pub fn credentials_path() -> PathBuf {
    first_existing_credentials_in(&ScanEnv::capture_for_home(&crate::ingest::default_home()))
}

pub(crate) fn first_existing_credentials_in(env: &ScanEnv) -> PathBuf {
    env.client_credential_path(Source::Claude, ".credentials.json")
}

#[cfg(test)]
pub(crate) fn first_existing_credentials(home: &Path, overrides: &PathOverrides) -> PathBuf {
    first_existing_credentials_in(&ScanEnv::from_overrides(home, overrides))
}

/// 顶层三个固定窗口用 `utilization`，按模型拆的周窗口在 `limits[]` 里用 `percent`。
/// 两边都是 0–100，缺哪个跳哪个，全缺才算结构异常。
pub fn parse_usage(raw: &str) -> Result<Vec<OfficialQuotaWindow>, String> {
    let value: Value =
        serde_json::from_str(raw).map_err(|e| format!("Claude 用量 JSON 解析失败：{e}"))?;

    let mut windows = Vec::new();
    for (key, kind, label) in WINDOWS {
        let Some(node) = value.get(key) else { continue };
        let Some(percent) = node
            .get("utilization")
            .and_then(Value::as_f64)
            .and_then(sanitize_percent)
        else {
            continue;
        };
        windows.push(OfficialQuotaWindow {
            kind: kind.to_string(),
            label: label.to_string(),
            used_percent: Some(percent),
            resets_at: node.get("resets_at").and_then(parse_resets_at),
            ..Default::default()
        });
    }
    windows.extend(scoped_weekly_windows(&value));

    if windows.is_empty() {
        return Err("Claude 用量响应里没有可用的已用百分比".to_string());
    }
    Ok(crate::domain::stamp_quota_windows("claude", windows))
}

/// Anthropic 把按模型的周窗口从 `seven_day_<model>` 挪进了 `limits[]`（老键现在返回
/// null），条目形如 `{kind: "weekly_scoped", percent, scope.model.display_name}`。
/// 模型名不写死，接口给谁就展示谁。
fn scoped_weekly_windows(value: &Value) -> Vec<OfficialQuotaWindow> {
    let Some(entries) = value.get("limits").and_then(Value::as_array) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter(|entry| entry.get("kind").and_then(Value::as_str) == Some("weekly_scoped"))
        .filter_map(|entry| {
            let model = entry
                .pointer("/scope/model/display_name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())?;
            let percent = entry
                .get("percent")
                .and_then(Value::as_f64)
                .and_then(sanitize_percent)?;
            Some(OfficialQuotaWindow {
                kind: format!("weekly_{}", model.to_lowercase().replace(' ', "_")),
                label: format!("7 天 {model}"),
                used_percent: Some(percent),
                resets_at: entry.get("resets_at").and_then(parse_resets_at),
                ..Default::default()
            })
        })
        .collect()
}

pub fn load_access_token(path: &Path) -> Result<String, String> {
    load_access_token_at(path, Utc::now())
}

pub fn load_access_token_at(path: &Path, now: DateTime<Utc>) -> Result<String, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|_| "未找到 Claude Code 登录态，请先运行 claude 并登录".to_string())?;
    let oauth = serde_json::from_str::<Value>(&raw)
        .ok()
        .and_then(|value| value.get("claudeAiOauth").cloned())
        .ok_or_else(|| "Claude 登录态文件结构变了，读不到 claudeAiOauth".to_string())?;

    if let Some(scopes) = oauth.get("scopes").and_then(Value::as_array) {
        if !scopes
            .iter()
            .any(|scope| scope.as_str() == Some(USAGE_SCOPE))
        {
            return Err(
                "当前 Claude 登录态没有读用量的权限，请运行 claude 重新登录一次".to_string(),
            );
        }
    }
    if is_expired(&oauth, now.timestamp_millis()) {
        return Err("Claude 登录态已过期，请打开一次 Claude Code 以刷新".to_string());
    }
    oauth
        .get("accessToken")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "Claude 登录态里没有 accessToken".to_string())
}

/// `expiresAt` 缺失或为 0 时不当成过期——第三方代理会把它写成 0，让接口自己判。
pub fn is_expired(oauth: &Value, now_ms: i64) -> bool {
    match oauth.get("expiresAt").and_then(Value::as_i64) {
        Some(expires_at) if expires_at > 0 => expires_at <= now_ms,
        _ => false,
    }
}

fn request_usage_via(
    transport: &dyn QuotaTransport,
    token: &str,
    url: &str,
    now: DateTime<Utc>,
) -> Result<String, String> {
    let request = HttpRequest::get(url, TIMEOUT)
        .header("Authorization", format!("Bearer {token}"))
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .header("anthropic-beta", OAUTH_BETA)
        .header("User-Agent", USER_AGENT);
    let response = transport.http(&request).map_err(|error| {
        crate::net::format_network_error("无法连接 Claude 用量接口，请检查网络后重试", &error)
    })?;
    match response.status {
        200..=299 => response
            .body_string()
            .map_err(|e| format!("读取 Claude 用量响应失败：{e}")),
        401 | 403 => Err("Claude 登录已失效，请打开一次 Claude Code 重新登录".to_string()),
        // Anthropic 对这个端点限流较紧，手动狂刷会更糟，提示里说清楚。
        429 => Err(super::backoff::format_rate_limited(
            "Claude 用量接口被限流，稍后会自动恢复，别反复手动刷新",
            response.header("retry-after"),
            now,
        )),
        code => Err(format!("拉取 Claude 用量失败：HTTP {code}")),
    }
}

const KEYCHAIN_SERVICE_PREFIX: &str = "Claude Code-credentials";
#[cfg(target_os = "macos")]
const KEYCHAIN_TIMEOUT: Duration = Duration::from_secs(5);

/// 计算 Claude Code 在 macOS 钥匙串里的 service 名：
/// 默认 `~/.claude` 用 `"Claude Code-credentials"`，自定义配置目录追加目录路径 SHA-256 前 8 位十六进制。
pub fn keychain_service_name(credentials_path: &Path, home: &Path) -> String {
    let default_dir = home.join(".claude");
    let Some(dir) = credentials_path.parent() else {
        return KEYCHAIN_SERVICE_PREFIX.to_string();
    };
    if dir == default_dir {
        return KEYCHAIN_SERVICE_PREFIX.to_string();
    }
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(dir.to_string_lossy().as_bytes());
    format!(
        "{KEYCHAIN_SERVICE_PREFIX}-{:02x}{:02x}{:02x}{:02x}",
        digest[0], digest[1], digest[2], digest[3]
    )
}

/// 解析 macOS 钥匙串返回的 Claude Code JSON 负载，同时兼容明文 JSON 与新版 macOS 返回的十六进制编码。
pub(crate) fn decode_keychain_json_payload(raw: &str) -> Option<Value> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        return Some(value);
    }
    let bytes = decode_hex(trimmed)?;
    serde_json::from_slice::<Value>(&bytes).ok()
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() < 2 || !text.len().is_multiple_of(2) {
        return None;
    }
    let bytes = text.as_bytes();
    let (pairs, remainder) = bytes.as_chunks::<2>();
    if !remainder.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(pairs.len());
    for &[hi_byte, lo_byte] in pairs {
        let hi = hex_nibble(hi_byte)?;
        let lo = hex_nibble(lo_byte)?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn macos_keychain_credentials(service: &str) -> Option<String> {
    use std::io::Read;
    use std::process::Stdio;

    let mut child = std::process::Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", service, "-w"])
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
pub(crate) fn macos_keychain_credentials(_service: &str) -> Option<String> {
    None
}

/// 显式切换 Claude Code 账号时同步更新 macOS 登录钥匙串条目。
/// 使用 `/usr/bin/security -i` 配合 `-X <hex>` 标准输入写入，不将令牌暴露在进程参数中，也避免 JSON 引号转义问题。
#[cfg(target_os = "macos")]
pub(crate) fn write_macos_keychain_credentials(
    service: &str,
    payload_json: &str,
) -> Result<bool, String> {
    use std::io::Write;
    use std::process::Stdio;

    if service.is_empty()
        || service
            .bytes()
            .any(|b| matches!(b, b'"' | b'\n' | b'\r' | b'\\') || b < 0x20)
    {
        return Err("Claude 钥匙串服务名无效".to_string());
    }
    let account = std::env::var("USER")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| {
            !value.is_empty()
                && !value
                    .bytes()
                    .any(|b| matches!(b, b'"' | b'\n' | b'\r' | b'\\') || b < 0x20)
        })
        .unwrap_or_else(|| "claude".to_string());
    let hex_payload = encode_hex(payload_json.as_bytes());

    let mut child = std::process::Command::new("/usr/bin/security")
        .arg("-i")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("启动钥匙串工具失败：{error}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let line =
            format!("add-generic-password -U -a \"{account}\" -s \"{service}\" -X {hex_payload}\n");
        stdin
            .write_all(line.as_bytes())
            .map_err(|error| format!("写入钥匙串命令失败：{error}"))?;
    }

    let deadline = std::time::Instant::now() + KEYCHAIN_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(true),
            Ok(Some(_)) => return Err("请确认 macOS 登录钥匙串已解锁".to_string()),
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("更新钥匙串超时".to_string());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(error) => return Err(format!("等待钥匙串工具失败：{error}")),
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn write_macos_keychain_credentials(
    _service: &str,
    _payload_json: &str,
) -> Result<bool, String> {
    Ok(false)
}
