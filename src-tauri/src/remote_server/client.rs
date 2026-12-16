//! 对远程服务的 HTTP 调用。联网只在 Rust 侧发生，webview 从不直接请求远程服务。
//!
//! 所有错误在这里翻成中文人话：用户看到的是「账号或密码不对」「连不上」，不是裸状态码。

use std::time::Duration;

use push_protocol::{
    ApiError, ApiErrorCode, DeviceInfo, LoginRequest, LoginResponse, PushSessionRequest,
    PushSessionResponse, PushUsageRequest, PushUsageResponse, UsageRecordPayload, PROTOCOL_VERSION,
};

const TIMEOUT: Duration = Duration::from_secs(15);
/// 一场长会话的正文可以有几十 MB，服务端要整场写库，15 秒不够。
const PUSH_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, PartialEq, Eq)]
pub enum RemoteError {
    /// 服务端不认这个 token（过期、被吊销、账号被停用）。调用方据此把本机登录态标成需要重登。
    TokenRejected,
    Message(String),
}

impl RemoteError {
    fn message(text: impl Into<String>) -> Self {
        Self::Message(text.into())
    }

    pub fn into_message(self) -> String {
        match self {
            Self::TokenRejected => TOKEN_REJECTED.to_string(),
            Self::Message(text) => text,
        }
    }
}

pub const TOKEN_REJECTED: &str = "登录已失效，请重新登录";

fn agent(timeout: Duration) -> Result<reqwest::blocking::Client, RemoteError> {
    crate::net::http_client(timeout, false).map_err(RemoteError::message)
}

#[derive(serde::Serialize)]
struct PushUsageSliceRequest<'a> {
    protocol_version: u32,
    device: &'a DeviceInfo,
    records: &'a [UsageRecordPayload],
}

/// 可复用连接池的推送客户端：一次推送全程共享同一条 Keep-Alive/TLS 连接池与网络配置，
/// 避免每场会话重复读 `network.json`、解析企业根证书和重建 TLS 握手。
pub struct PushClient {
    http: reqwest::blocking::Client,
}

impl PushClient {
    pub fn new() -> Result<Self, RemoteError> {
        Ok(Self {
            http: agent(PUSH_TIMEOUT)?,
        })
    }

    pub fn push_session(
        &self,
        base_url: &str,
        token: &str,
        request: &PushSessionRequest,
    ) -> Result<PushSessionResponse, RemoteError> {
        self.post_json(base_url, token, "/api/v1/push/session", request)
    }

    /// 直接按切片序列化，免去每批克隆 5000 条 `UsageRecordPayload`。
    pub fn push_usage_slice(
        &self,
        base_url: &str,
        token: &str,
        device: &DeviceInfo,
        records: &[UsageRecordPayload],
    ) -> Result<PushUsageResponse, RemoteError> {
        let body = PushUsageSliceRequest {
            protocol_version: PROTOCOL_VERSION,
            device,
            records,
        };
        self.post_json(base_url, token, "/api/v1/push/usage", &body)
    }

    fn post_json<B: serde::Serialize, R: serde::de::DeserializeOwned>(
        &self,
        base_url: &str,
        token: &str,
        path: &str,
        body: &B,
    ) -> Result<R, RemoteError> {
        let response = self
            .http
            .post(format!("{base_url}{path}"))
            .header("Authorization", format!("Bearer {token}"))
            .json(body)
            .send();
        settle(response)?.json::<R>().map_err(|_| {
            RemoteError::message("这个地址返回的不是码表远程服务的响应，请检查地址是否填对")
        })
    }
}

/// 推一场会话（一个请求）。
pub fn push_session(
    base_url: &str,
    token: &str,
    request: &PushSessionRequest,
) -> Result<PushSessionResponse, RemoteError> {
    PushClient::new()?.push_session(base_url, token, request)
}

/// 推一批消耗记录。
pub fn push_usage(
    base_url: &str,
    token: &str,
    request: &PushUsageRequest,
) -> Result<PushUsageResponse, RemoteError> {
    PushClient::new()?.post_json(base_url, token, "/api/v1/push/usage", request)
}

/// 用密码换 token。密码只存在于这一次请求里。
pub fn login(base_url: &str, account: &str, password: &str) -> Result<LoginResponse, RemoteError> {
    let request = LoginRequest::new(account, password);
    let response = agent(TIMEOUT)?
        .post(format!("{base_url}/api/v1/login"))
        .json(&request)
        .send();
    let response = settle(response)?;
    response.json::<LoginResponse>().map_err(|_| {
        RemoteError::message("这个地址返回的不是码表远程服务的响应，请检查地址是否填对")
    })
}

/// 用 token 访问一个轻量接口，确认服务端还认这次登录。
pub fn check_token(base_url: &str, token: &str) -> Result<(), RemoteError> {
    let response = agent(TIMEOUT)?
        .get(format!("{base_url}/api/v1/me"))
        .header("Authorization", format!("Bearer {token}"))
        .send();
    settle(response).map(|_| ())
}

fn settle(
    result: Result<reqwest::blocking::Response, reqwest::Error>,
) -> Result<reqwest::blocking::Response, RemoteError> {
    let response = result.map_err(transport_error)?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    if status.is_redirection() {
        return Err(RemoteError::message(
            "这个地址发生了跳转，请直接填写最终地址（例如把 http:// 改成 https://）",
        ));
    }
    if status.as_u16() == 429 {
        let retry = response
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok());
        return Err(RemoteError::message(format!(
            "登录尝试过多，请在 {} 秒后重试",
            retry.unwrap_or("900")
        )));
    }
    Err(match response.json::<ApiError>() {
        Ok(error) => api_error(error),
        Err(_) => unrecognized_status(status.as_u16()),
    })
}

fn api_error(error: ApiError) -> RemoteError {
    match error.code {
        ApiErrorCode::TokenExpired => RemoteError::TokenRejected,
        ApiErrorCode::InvalidCredentials => {
            RemoteError::message("账号或密码不对，或者这个账号已被管理员停用")
        }
        ApiErrorCode::UnsupportedProtocolVersion => {
            RemoteError::message("码表与远程服务的版本对不上，请把两边都升级到最新版")
        }
        ApiErrorCode::Forbidden => RemoteError::message("这个账号没有权限执行这个操作"),
        ApiErrorCode::Internal => RemoteError::message("远程服务出错了，请稍后再试或联系管理员"),
        ApiErrorCode::InvalidPayload | ApiErrorCode::NotFound | ApiErrorCode::Conflict => {
            RemoteError::message(format!("远程服务拒绝了请求：{}", error.message))
        }
    }
}

/// 响应体不是 `ApiError`：多半不是码表服务端，而是网关、代理或别的站点。
fn unrecognized_status(status: u16) -> RemoteError {
    RemoteError::message(match status {
        404 => "这个地址上没有找到码表远程服务（404），请检查地址是否填对".to_string(),
        500..=599 => format!("远程服务暂时不可用（HTTP {status}），请稍后再试"),
        _ => format!("远程服务返回了意外的响应（HTTP {status}），请检查地址是否填对"),
    })
}

fn transport_error(error: reqwest::Error) -> RemoteError {
    let kind = if error.is_connect() && !error.is_timeout() {
        ureq::ErrorKind::ConnectionFailed
    } else {
        ureq::ErrorKind::Io
    };
    let detail = format!("{:?}", error.without_url());
    RemoteError::message(transport_failure_message(kind, &detail))
}

pub(crate) fn transport_failure_message(kind: ureq::ErrorKind, detail: &str) -> String {
    let lowered = detail.to_lowercase();
    if let Some(message) = certificate_failure_message(&lowered) {
        return message;
    }
    match kind {
        ureq::ErrorKind::Dns => "找不到这个地址，请检查拼写与网络".to_string(),
        ureq::ErrorKind::ConnectionFailed => "连不上远程服务，请检查地址、端口与网络".to_string(),
        _ if lowered.contains("timed out") || lowered.contains("timeout") => {
            "连接远程服务超时，请检查网络或稍后再试".to_string()
        }
        _ => format!("请求远程服务失败：{detail}"),
    }
}

fn certificate_failure_message(lowered: &str) -> Option<String> {
    if lowered.contains("causedasendentity") || lowered.contains("ca used as end") {
        return Some(
            "远程服务的证书被标成了 CA，不能当网站证书用。请重新签发一张普通服务器证书（不要设 CA:TRUE）。这不是地址或端口问题。"
                .to_string(),
        );
    }
    if lowered.contains("validity period") || lowered.contains("exceeds the maximum") {
        return Some(
            "远程服务的证书有效期超过系统允许的上限（大约 825 天）。请换一张更短的证书。这不是地址或端口问题。"
                .to_string(),
        );
    }
    if lowered.contains("certificate") || lowered.contains("invalid peer") {
        return Some(
            "远程服务的 https 证书不被信任。请使用受信任的公共 CA 签发的证书，或在设置中添加企业 PEM 根证书。"
                .to_string(),
        );
    }
    None
}
