use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use push_protocol::{ApiError, ApiErrorCode, PushRequestError, UnsupportedVersion};
use serde::Serialize;

/// 所有非 2xx 响应都是 `push_protocol::ApiError` 的 JSON 体，外加可选的稳定 `reason`。
/// `code` 仍是协议枚举；`reason` 只给管理网页按语言映射，桌面端忽略未知字段。
#[derive(Debug)]
pub struct AppError {
    status: StatusCode,
    body: ApiError,
    reason: Option<&'static str>,
    retry_after: Option<i64>,
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    code: ApiErrorCode,
    message: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
}

impl AppError {
    fn new(status: StatusCode, code: ApiErrorCode, message: impl Into<String>) -> Self {
        Self {
            status,
            reason: None,
            retry_after: None,
            body: ApiError {
                code,
                message: message.into(),
            },
        }
    }

    /// 稳定机器码。中文 `message` 不变，网页英文按这个键映射。
    pub fn with_reason(mut self, reason: &'static str) -> Self {
        self.reason = Some(reason);
        self
    }

    pub fn status(&self) -> StatusCode {
        self.status
    }

    pub fn code(&self) -> ApiErrorCode {
        self.body.code
    }

    /// 账号不存在、密码错、账号被停用都走这一条，不让调用方分辨。
    pub fn invalid_credentials() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            ApiErrorCode::InvalidCredentials,
            "账号或密码错误",
        )
    }

    pub fn rate_limited(retry_after: i64) -> Self {
        let seconds = retry_after.max(1);
        let mut error = Self::new(
            StatusCode::TOO_MANY_REQUESTS,
            ApiErrorCode::InvalidCredentials,
            format!("登录尝试过多，请在 {seconds} 秒后重试"),
        );
        error.retry_after = Some(seconds);
        error
    }

    pub fn token_expired() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            ApiErrorCode::TokenExpired,
            "登录已失效，请重新登录",
        )
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, ApiErrorCode::Forbidden, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, ApiErrorCode::NotFound, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, ApiErrorCode::Conflict, message)
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            ApiErrorCode::InvalidPayload,
            message,
        )
    }

    pub fn internal(error: impl std::fmt::Display) -> Self {
        tracing::error!(%error, "内部错误");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiErrorCode::Internal,
            "服务端内部错误",
        )
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.body.message)
    }
}

impl std::error::Error for AppError {}

impl From<UnsupportedVersion> for AppError {
    fn from(error: UnsupportedVersion) -> Self {
        Self::new(
            StatusCode::UPGRADE_REQUIRED,
            ApiErrorCode::UnsupportedProtocolVersion,
            error.to_string(),
        )
    }
}

impl From<PushRequestError> for AppError {
    fn from(error: PushRequestError) -> Self {
        match error {
            PushRequestError::UnsupportedVersion(version) => version.into(),
            PushRequestError::Manifest(violation) => Self::invalid(violation.to_string()),
        }
    }
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        Self::internal(error)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let Some(seconds) = self.retry_after {
            return (
                self.status,
                [("retry-after", seconds.to_string())],
                Json(serde_json::json!({ "code": "login_rate_limited", "message": self.body.message })),
            ).into_response();
        }
        (
            self.status,
            Json(ErrorBody {
                code: self.body.code,
                message: &self.body.message,
                reason: self.reason,
            }),
        )
            .into_response()
    }
}

/// 请求体解析失败也返回 `ApiError`，不让 axum 默认的纯文本漏出去。
#[derive(axum::extract::FromRequest)]
#[from_request(via(axum::Json), rejection(AppError))]
pub struct ApiJson<T>(pub T);

/// 查询串解析失败同样返回 `ApiError`。
#[derive(axum::extract::FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(AppError))]
pub struct ApiQuery<T>(pub T);

impl From<axum::extract::rejection::QueryRejection> for AppError {
    fn from(rejection: axum::extract::rejection::QueryRejection) -> Self {
        Self::invalid(rejection.body_text())
    }
}

impl From<axum::extract::rejection::JsonRejection> for AppError {
    fn from(rejection: axum::extract::rejection::JsonRejection) -> Self {
        Self::invalid(rejection.body_text())
    }
}
