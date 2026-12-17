//! Antigravity 浏览器 Google OAuth 2.0 授权（PKCE + 本地回环回调）。
//!
//! 仓库不内嵌任何 Google `client_secret`：运行时从本机 Antigravity 安装目录扫描
//! OAuth 客户端，换到的 `access_token` / `refresh_token` 只落入码表自己的
//! `quota_account_secrets.json`（0600），不存 `id_token`、不存 `client_secret`，
//! 也不改写第三方客户端文件。

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

use super::codex_pkce::email_from_jwt;
use super::{upsert_account, AccountSecret, QuotaAccountPaths, QuotaAccountSource};
use crate::domain::OfficialQuotaProvider;
use crate::official_quota::antigravity::{self, LocalTokens};
use crate::official_quota::identity::identity_from_antigravity_tokens;

const REDIRECT_PATH: &str = "/oauth-callback";
const SCOPES: &str = "https://www.googleapis.com/auth/cloud-platform https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/userinfo.profile https://www.googleapis.com/auth/cclog https://www.googleapis.com/auth/experimentsandconfigs";
const USER_AGENT: &str = "mabiao";

const CANCELLED: &str = "已取消 Google 浏览器授权，没有保存额度账号";
const STATE_MISMATCH: &str = "回调状态对不上，没有保存额度账号";
const NO_CODE: &str = "回调链接里没有授权码，没有保存额度账号";
const NO_STATE: &str = "回调链接里没有状态参数，没有保存额度账号";
const BAD_URL: &str = "回调链接无法识别，没有保存额度账号";
const EMPTY_URL: &str = "请粘贴浏览器地址栏里的回调链接";
const NETWORK: &str = "无法连接 Google 登录服务，没有保存额度账号。请检查网络后重试";
const NO_TOKEN: &str = "Google 没有返回访问令牌，没有保存额度账号";
const NO_REFRESH: &str = "Google 没有返回刷新令牌，请确认同意离线访问后重试";
const DENIED: &str = "Google 授权没有完成，没有保存额度账号";
const NO_LOCAL_CLIENT: &str = "找不到本机 Antigravity 安装目录，无法获取 Google OAuth 客户端信息";
const PORT_FALLBACK_HINT: &str =
    "本地回环监听启动失败。请在浏览器完成登录后，把地址栏里的回调链接粘贴到下面";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AntigravityOauthEndpoints {
    pub authorize_url: String,
    pub token_url: String,
    pub userinfo_url: String,
}

impl AntigravityOauthEndpoints {
    pub fn google() -> Self {
        Self {
            authorize_url: "https://accounts.google.com/o/oauth2/v2/auth".to_string(),
            token_url: antigravity::TOKEN_URL.to_string(),
            userinfo_url: "https://www.googleapis.com/oauth2/v2/userinfo".to_string(),
        }
    }

    pub fn from_base(base: &str) -> Self {
        let base = base.trim_end_matches('/');
        Self {
            authorize_url: format!("{base}/o/oauth2/v2/auth"),
            token_url: format!("{base}/token"),
            userinfo_url: format!("{base}/oauth2/v2/userinfo"),
        }
    }
}

/// 交给界面的授权地址。`code_verifier` 与 `client_secret` 都不在这里。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AntigravityOauthStartDto {
    pub session_id: String,
    pub authorize_url: String,
    pub redirect_uri: String,
    pub listening: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AntigravityOauthPoll {
    Pending,
    Authorized { saved: super::SavedQuotaAccountDto },
}

enum Slot {
    Waiting,
    Ready(String),
    Busy,
    Finished(Result<super::SavedQuotaAccountDto, String>),
}

struct Shared {
    cancelled: AtomicBool,
    stop: AtomicBool,
    slot: Mutex<Slot>,
    join: Mutex<Option<std::thread::JoinHandle<()>>>,
    local_addr: Mutex<Option<SocketAddr>>,
    verifier: String,
    state: String,
    redirect_uri: String,
    client_id: String,
    client_secrets: Vec<String>,
    token_url: String,
    userinfo_url: String,
}

#[derive(Clone)]
pub struct AntigravityOauthLogin {
    authorize_url: String,
    listening: bool,
    paste_hint: Option<String>,
    shared: Arc<Shared>,
}

impl std::fmt::Debug for AntigravityOauthLogin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AntigravityOauthLogin")
            .field("authorize_url", &self.authorize_url)
            .field("listening", &self.listening)
            .field("redirect_uri", &self.shared.redirect_uri)
            .finish()
    }
}

impl AntigravityOauthLogin {
    pub fn authorize_url(&self) -> &str {
        &self.authorize_url
    }

    pub fn redirect_uri(&self) -> &str {
        &self.shared.redirect_uri
    }

    pub fn listening(&self) -> bool {
        self.listening
    }

    pub fn paste_hint(&self) -> Option<&str> {
        self.paste_hint.as_deref()
    }

    pub fn state(&self) -> &str {
        &self.shared.state
    }

    pub fn cancel(&self) {
        self.shared.cancelled.store(true, Ordering::SeqCst);
        self.shutdown();
    }

    pub fn cancelled(&self) -> bool {
        self.shared.cancelled.load(Ordering::SeqCst)
    }

    fn shutdown(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(addr) = *self
            .shared
            .local_addr
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
        {
            let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(200));
        }
        if let Some(handle) = self
            .shared
            .join
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
        {
            let _ = handle.join();
        }
    }
}

pub fn start_antigravity_oauth_login(
    endpoints: &AntigravityOauthEndpoints,
    oauth_clients: &[(String, String)],
) -> Result<AntigravityOauthLogin, String> {
    let Some((client_id, _)) = oauth_clients.first() else {
        return Err(NO_LOCAL_CLIENT.to_string());
    };
    let client_id = client_id.trim().to_string();
    if client_id.is_empty() {
        return Err(NO_LOCAL_CLIENT.to_string());
    }
    let mut client_secrets: Vec<String> = Vec::new();
    for (id, secret) in oauth_clients {
        if id == &client_id {
            let trimmed = secret.trim();
            if !trimmed.is_empty() && !client_secrets.iter().any(|existing| existing == trimmed) {
                client_secrets.push(trimmed.to_string());
            }
        }
    }
    if client_secrets.is_empty() {
        return Err(NO_LOCAL_CLIENT.to_string());
    }

    let verifier = random_verifier();
    let challenge = pkce_challenge(&verifier);
    let state = random_token(24);
    let listener = TcpListener::bind(("127.0.0.1", 0)).ok();
    let local_addr = listener
        .as_ref()
        .and_then(|socket| socket.local_addr().ok());
    let port = local_addr.map_or(51121, |addr| addr.port());
    let redirect_uri = format!("http://127.0.0.1:{port}{REDIRECT_PATH}");
    let authorize_url = build_authorize_url(
        &endpoints.authorize_url,
        &client_id,
        &redirect_uri,
        &challenge,
        &state,
    )?;

    let shared = Arc::new(Shared {
        cancelled: AtomicBool::new(false),
        stop: AtomicBool::new(false),
        slot: Mutex::new(Slot::Waiting),
        join: Mutex::new(None),
        local_addr: Mutex::new(local_addr),
        verifier,
        state,
        redirect_uri,
        client_id,
        client_secrets,
        token_url: endpoints.token_url.clone(),
        userinfo_url: endpoints.userinfo_url.clone(),
    });

    let (listening, paste_hint) = match listener {
        Some(listener) => {
            let thread_shared = Arc::clone(&shared);
            let handle = std::thread::spawn(move || serve_callback(listener, thread_shared));
            *shared
                .join
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(handle);
            (true, None)
        }
        None => (false, Some(PORT_FALLBACK_HINT.to_string())),
    };

    Ok(AntigravityOauthLogin {
        authorize_url,
        listening,
        paste_hint,
        shared,
    })
}

pub fn poll_antigravity_oauth_login(
    login: &AntigravityOauthLogin,
    client: &reqwest::blocking::Client,
    paths: &QuotaAccountPaths,
    backoff_path: &std::path::Path,
) -> Result<AntigravityOauthPoll, String> {
    if login.cancelled() {
        return Err(CANCELLED.to_string());
    }
    let code = {
        let mut slot = login
            .shared
            .slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match std::mem::replace(&mut *slot, Slot::Waiting) {
            Slot::Waiting => return Ok(AntigravityOauthPoll::Pending),
            Slot::Busy => {
                *slot = Slot::Busy;
                return Ok(AntigravityOauthPoll::Pending);
            }
            Slot::Finished(result) => {
                *slot = Slot::Finished(result.clone());
                return result.map(|saved| AntigravityOauthPoll::Authorized { saved });
            }
            Slot::Ready(code) => {
                *slot = Slot::Busy;
                code
            }
        }
    };
    let result = exchange_and_store(login, client, &code, paths, backoff_path);
    finish(login, result.clone());
    result.map(|saved| AntigravityOauthPoll::Authorized { saved })
}

pub fn submit_antigravity_oauth_callback(
    login: &AntigravityOauthLogin,
    client: &reqwest::blocking::Client,
    callback_url: &str,
    paths: &QuotaAccountPaths,
    backoff_path: &std::path::Path,
) -> Result<super::SavedQuotaAccountDto, String> {
    if login.cancelled() {
        return Err(CANCELLED.to_string());
    }
    let code = parse_callback_url(callback_url, &login.shared.state)?;
    let claimed = {
        let mut slot = login
            .shared
            .slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match &*slot {
            Slot::Finished(result) => return result.clone(),
            Slot::Busy => return Err("正在完成授权，请稍候".to_string()),
            Slot::Waiting | Slot::Ready(_) => {
                *slot = Slot::Busy;
                true
            }
        }
    };
    debug_assert!(claimed);
    let result = exchange_and_store(login, client, &code, paths, backoff_path);
    finish(login, result.clone());
    result
}

pub fn open_antigravity_authorize(url: &str) -> Result<(), String> {
    let parsed = Url::parse(url).map_err(|_| "授权地址无法打开".to_string())?;
    let host = parsed.host_str().unwrap_or("");
    if parsed.scheme() != "https" || host != "accounts.google.com" {
        return Err("拒绝打开非 Google 的授权地址".to_string());
    }
    open_url(parsed.as_str())
}

fn finish(login: &AntigravityOauthLogin, result: Result<super::SavedQuotaAccountDto, String>) {
    {
        let mut slot = login
            .shared
            .slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *slot = Slot::Finished(result);
    }
    login.shutdown();
}

fn exchange_and_store(
    login: &AntigravityOauthLogin,
    client: &reqwest::blocking::Client,
    code: &str,
    paths: &QuotaAccountPaths,
    backoff_path: &std::path::Path,
) -> Result<super::SavedQuotaAccountDto, String> {
    if login.cancelled() {
        return Err(CANCELLED.to_string());
    }
    let body = exchange_code_with_candidates(login, client, code)?;
    if login.cancelled() {
        return Err(CANCELLED.to_string());
    }

    let access_token = json_str(&body, "access_token")
        .filter(|token| !token.contains(char::is_whitespace))
        .ok_or_else(|| NO_TOKEN.to_string())?
        .to_string();
    let refresh_token = json_str(&body, "refresh_token")
        .filter(|token| !token.contains(char::is_whitespace))
        .ok_or_else(|| NO_REFRESH.to_string())?
        .to_string();
    let email = json_str(&body, "id_token")
        .and_then(email_from_jwt)
        .or_else(|| fetch_userinfo_email(client, &login.shared.userinfo_url, &access_token));
    let expires_at = json_u64(&body, "expires_in").and_then(expires_at_from_seconds);

    if login.cancelled() {
        return Err(CANCELLED.to_string());
    }
    let tokens = LocalTokens {
        access_token: Some(access_token.clone()),
        refresh_token: Some(refresh_token.clone()),
        email,
    };
    let identity = identity_from_antigravity_tokens(&tokens)?;
    upsert_account(
        paths,
        OfficialQuotaProvider::Antigravity,
        &identity,
        AccountSecret {
            access_token,
            refresh_token: Some(refresh_token),
            access_expires_at: expires_at,
            ..AccountSecret::default()
        },
        QuotaAccountSource::Oauth,
        backoff_path,
    )
}

fn exchange_code_with_candidates(
    login: &AntigravityOauthLogin,
    client: &reqwest::blocking::Client,
    code: &str,
) -> Result<Value, String> {
    let mut last_error: Option<String> = None;
    for secret in &login.shared.client_secrets {
        if login.cancelled() {
            return Err(CANCELLED.to_string());
        }
        let response = client
            .post(&login.shared.token_url)
            .header("Accept", "application/json")
            .header("User-Agent", USER_AGENT)
            .form(&[
                ("grant_type", "authorization_code"),
                ("client_id", login.shared.client_id.as_str()),
                ("client_secret", secret.as_str()),
                ("code", code),
                ("redirect_uri", login.shared.redirect_uri.as_str()),
                ("code_verifier", login.shared.verifier.as_str()),
            ])
            .send();
        match response {
            Ok(resp) => {
                let status = resp.status().as_u16();
                let text = resp
                    .text()
                    .map_err(|_| "Google 返回的登录响应无法解析，没有保存额度账号".to_string())?;
                if (200..300).contains(&status) {
                    return serde_json::from_str(&text).map_err(|_| {
                        "Google 返回的登录响应无法解析，没有保存额度账号".to_string()
                    });
                }
                let err_code = serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|value| json_str(&value, "error").map(str::to_string));
                if matches!(
                    err_code.as_deref(),
                    Some("invalid_client" | "unauthorized_client")
                ) {
                    last_error = Some("Google OAuth 客户端凭证不匹配".to_string());
                    continue;
                }
                if let Some(code) = err_code {
                    return Err(format!("Google 授权没有完成（{code}），没有保存额度账号"));
                }
                return Err(format!(
                    "Google 授权服务返回异常（HTTP {status}），没有保存额度账号"
                ));
            }
            Err(error) => {
                let summary = crate::net::reqwest_error_summary(error);
                return Err(crate::net::format_network_error(NETWORK, &summary));
            }
        }
    }
    Err(last_error.unwrap_or_else(|| NO_LOCAL_CLIENT.to_string()))
}

fn fetch_userinfo_email(
    client: &reqwest::blocking::Client,
    url: &str,
    access_token: &str,
) -> Option<String> {
    let response = client
        .get(url)
        .header("Authorization", format!("Bearer {access_token}"))
        .header("Accept", "application/json")
        .header("User-Agent", USER_AGENT)
        .send()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body: Value = response.json().ok()?;
    json_str(&body, "email").map(str::to_string)
}

fn stopped(shared: &Shared) -> bool {
    shared.cancelled.load(Ordering::SeqCst) || shared.stop.load(Ordering::SeqCst)
}

fn serve_callback(listener: TcpListener, shared: Arc<Shared>) {
    loop {
        if stopped(&shared) {
            break;
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                if stopped(&shared) {
                    break;
                }
                if handle_stream(&mut stream, &shared) {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}

fn handle_stream(stream: &mut TcpStream, shared: &Shared) -> bool {
    let Some(head) = read_head(stream) else {
        return false;
    };
    let Some(target) = request_target(&head) else {
        respond(stream, 404, "没有这个地址");
        return false;
    };
    let Ok(url) = Url::parse(&format!("http://127.0.0.1{target}")) else {
        respond(stream, 400, BAD_URL);
        return false;
    };
    if url.path() != REDIRECT_PATH {
        respond(stream, 404, "没有这个地址");
        return false;
    }
    if let Some(error) = query_first(&url, "error") {
        let message = if error == "access_denied" {
            DENIED.to_string()
        } else {
            format!("Google 授权没有完成（{error}），没有保存额度账号")
        };
        fail_waiting(shared, message.clone());
        respond(stream, 400, &message);
        return true;
    }
    let Some(code) = query_first(&url, "code") else {
        fail_waiting(shared, NO_CODE.to_string());
        respond(stream, 400, NO_CODE);
        return true;
    };
    let Some(state) = query_first(&url, "state") else {
        fail_waiting(shared, NO_STATE.to_string());
        respond(stream, 400, NO_STATE);
        return true;
    };
    if state != shared.state {
        fail_waiting(shared, STATE_MISMATCH.to_string());
        respond(stream, 400, STATE_MISMATCH);
        return true;
    }
    offer_code(shared, code);
    respond(stream, 200, "Google 登录回调已收到，请回到码表。");
    true
}

fn offer_code(shared: &Shared, code: String) {
    let mut slot = shared
        .slot
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if matches!(*slot, Slot::Waiting) {
        *slot = Slot::Ready(code);
    }
}

fn fail_waiting(shared: &Shared, message: String) {
    let mut slot = shared
        .slot
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if matches!(*slot, Slot::Waiting) {
        *slot = Slot::Finished(Err(message));
    }
}

fn parse_callback_url(raw: &str, expected_state: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(EMPTY_URL.to_string());
    }
    let url = Url::parse(trimmed).map_err(|_| BAD_URL.to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(BAD_URL.to_string());
    }
    if let Some(error) = query_first(&url, "error") {
        return Err(if error == "access_denied" {
            DENIED.to_string()
        } else {
            format!("Google 授权没有完成（{error}），没有保存额度账号")
        });
    }
    let code = query_first(&url, "code").ok_or_else(|| NO_CODE.to_string())?;
    let state = query_first(&url, "state").ok_or_else(|| NO_STATE.to_string())?;
    if state != expected_state {
        return Err(STATE_MISMATCH.to_string());
    }
    Ok(code)
}

fn build_authorize_url(
    base: &str,
    client_id: &str,
    redirect_uri: &str,
    challenge: &str,
    state: &str,
) -> Result<String, String> {
    let mut url = Url::parse(base).map_err(|_| "授权地址配置无效".to_string())?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("scope", SCOPES)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("include_granted_scopes", "true")
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state);
    Ok(url.into())
}

fn read_head(stream: &mut TcpStream) -> Option<String> {
    let mut buf = [0u8; 4096];
    let mut raw = Vec::new();
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(count) => {
                raw.extend_from_slice(&buf[..count]);
                if raw.windows(4).any(|window| window == b"\r\n\r\n") || raw.len() >= 16_384 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    if raw.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&raw).into_owned())
}

fn request_target(head: &str) -> Option<&str> {
    let line = head.lines().next()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?;
    if method != "GET" {
        return None;
    }
    parts.next()
}

fn respond(stream: &mut TcpStream, status: u16, message: &str) {
    let reason = if status == 200 {
        "OK"
    } else if status == 400 {
        "Bad Request"
    } else {
        "Not Found"
    };
    let body =
        format!("<!doctype html><meta charset=\"utf-8\"><title>码表</title><p>{message}</p>");
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn query_first(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn json_str<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn json_u64(value: &Value, key: &str) -> Option<u64> {
    value.get(key).and_then(Value::as_u64)
}

fn expires_at_from_seconds(seconds: u64) -> Option<String> {
    let secs = i64::try_from(seconds).ok()?;
    let at = chrono::Utc::now() + chrono::Duration::seconds(secs);
    Some(at.to_rfc3339())
}

fn pkce_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

fn random_verifier() -> String {
    random_token(48)
}

fn random_token(byte_len: usize) -> String {
    let mut bytes = vec![0u8; byte_len];
    if fill_os_random(&mut bytes).is_err() {
        for chunk in bytes.chunks_mut(8) {
            let bits = super::random_bits().to_le_bytes();
            let count = chunk.len();
            chunk.copy_from_slice(&bits[..count]);
        }
    }
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn fill_os_random(bytes: &mut [u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let mut file = std::fs::File::open("/dev/urandom")?;
        file.read_exact(bytes)
    }
    #[cfg(not(unix))]
    {
        let _ = bytes;
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "no urandom",
        ))
    }
}

fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let status = Command::new("open").arg(url).status();
    #[cfg(target_os = "windows")]
    let status = Command::new("cmd").args(["/C", "start", "", url]).status();
    #[cfg(all(unix, not(target_os = "macos")))]
    let status = Command::new("xdg-open").arg(url).status();

    match status {
        Ok(code) if code.success() => Ok(()),
        Ok(_) => Err("无法打开浏览器，请手动复制授权地址打开".to_string()),
        Err(error) => Err(format!("无法打开浏览器：{error}")),
    }
}
