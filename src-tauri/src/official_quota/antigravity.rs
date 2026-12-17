//! Antigravity 官方额度：读本机 Antigravity 客户端的 Google 登录态，
//! 打 `POST /v1internal:retrieveUserQuotaSummary`。摘要没有 Gemini 组时，
//! 再打 `POST /v1internal:retrieveUserQuota`，把 Gemini 模型合成 5 小时和周窗口。
//!
//! 登录态有两条，macOS 上 **AGY / 2.7+ 走钥匙串**：service=`gemini`、
//! account=`antigravity`，值是 zalando go-keyring 的 `go-keyring-base64:` + JSON。
//! 旧 VSCode 壳仍写 `state.vscdb`（`Antigravity` / `Antigravity IDE`），作兜底。
//! access token（`ya29.`）只活约 1 小时，401 了再用 refresh token 现刷。
//! 旧壳的 refresh token 埋在 `antigravityUnifiedStateSync.oauthToken` 的嵌套
//! protobuf 里（外层 base64 → protobuf → 内层 base64 → protobuf）。
//!
//! 刷新要用 Antigravity 自己的 OAuth 客户端。**我们不内嵌它的 client secret**——
//! 那是 Google 发给 Antigravity 的凭证，不该进本仓库，GitHub 的 secret scanning 也会拦。
//! 运行时从本机安装里扫：老版本在 `out/main.js`，macOS 2.7+ 把客户端打进
//! `language_server` 二进制；`Antigravity IDE.app` 仍是旧布局。Google 轮换密钥时能跟上。
//!
//! cloudcode-pa 按 **User-Agent** 判定 Code Assist 权限与功能开关：
//! 不带 `antigravity/` 标记会 403「no valid license」；缺少 `aidev_client`
//! 或 `cl=<changelist>` 时，`retrieveUserQuotaSummary` 会裁掉 `Gemini Models`
//! 组（进而丢失 `gemini-weekly` 周额度）。

use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::domain::OfficialQuotaWindow;
use crate::official_quota::{
    display_plan_label, parse_resets_at, sanitize_percent, HttpRequest, QuotaEnv, QuotaPaths,
    QuotaSnapshot, QuotaTransport,
};
use crate::vscode_state;

/// 新版客户端目录叫 `Antigravity`，旧 macOS 包叫 `Antigravity IDE`，两边都可能有登录态。
pub(crate) const APP_DIRS: [&str; 2] = ["Antigravity", "Antigravity IDE"];
/// AGY CLI / 2.7+ Hub 用 zalando go-keyring 写下的条目。
#[cfg(target_os = "macos")]
const KEYCHAIN_SERVICE: &str = "gemini";
#[cfg(target_os = "macos")]
const KEYCHAIN_ACCOUNT: &str = "antigravity";
#[cfg(target_os = "macos")]
const KEYCHAIN_TIMEOUT: Duration = Duration::from_secs(5);
const AUTH_STATUS_KEY: &str = "antigravityAuthStatus";
const OAUTH_TOKEN_KEY: &str = "antigravityUnifiedStateSync.oauthToken";
pub(crate) const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
/// 必须带 `antigravity/`（否则 403），且 `retrieveUserQuotaSummary` 需同时带
/// `aidev_client` 与 `cl=<changelist>` 才会返回 `Gemini Models`（含 `gemini-weekly`）。
const USER_AGENT: &str = "antigravity/1.5.32 (aidev_client; cl=1042562424)";
/// Antigravity 消费级账号（Free / Google AI Pro / Ultra）实际落在 `daily-cloudcode-pa`；
/// `cloudcode-pa` 仅对应 GCP ToS / 企业账号。消费级账号打 `cloudcode-pa` 也会回 200，
/// 但全是 `remainingFraction: 1`（0% 已用）与随请求漂移的假 `resetTime`。
const DAILY_CLOUDCODE_BASE: &str = "https://daily-cloudcode-pa.googleapis.com";
const PROD_CLOUDCODE_BASE: &str = "https://cloudcode-pa.googleapis.com";
const SANDBOX_CLOUDCODE_BASE: &str = "https://daily-cloudcode-pa.sandbox.googleapis.com";
const SUMMARY_PATH: &str = "/v1internal:retrieveUserQuotaSummary";
/// 摘要里的 Gemini 组被拿掉之后，各模型的剩余额度在这里。同一窗口的模型合成一条。
const MODEL_QUOTA_PATH: &str = "/v1internal:retrieveUserQuota";
const CODE_ASSIST_PATH: &str = "/v1internal:loadCodeAssist";
const CONSUMER_BASES: [&str; 3] = [
    DAILY_CLOUDCODE_BASE,
    PROD_CLOUDCODE_BASE,
    SANDBOX_CLOUDCODE_BASE,
];
const GCP_TOS_BASES: [&str; 3] = [
    PROD_CLOUDCODE_BASE,
    DAILY_CLOUDCODE_BASE,
    SANDBOX_CLOUDCODE_BASE,
];
/// Gemini CLI / Antigravity 都认这组枚举；`ideType: ANTIGRAVITY` 不在协议里，会空响应。
const CODE_ASSIST_BODY: &str = r#"{"metadata":{"ideType":"IDE_UNSPECIFIED","platform":"PLATFORM_UNSPECIFIED","pluginType":"GEMINI"}}"#;
const TIMEOUT: Duration = Duration::from_secs(15);
const NOT_SIGNED_IN: &str = "尚未登录 Antigravity，请先打开 Antigravity 客户端并登录 Google 账号";
const LOGIN_EXPIRED: &str = "Antigravity 登录已失效，请重新打开客户端登录";

#[derive(Debug, Default, Clone, PartialEq)]
pub struct LocalTokens {
    /// `ya29.` 开头，约 1 小时过期。
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    /// `antigravityAuthStatus.email`，或钥匙串 JSON 里的 email。不是密钥。
    pub email: Option<String>,
}

impl LocalTokens {
    pub(crate) fn signed_in(&self) -> bool {
        token_present(&self.access_token) || token_present(&self.refresh_token)
    }
}

fn token_present(value: &Option<String>) -> bool {
    value
        .as_deref()
        .is_some_and(|token| !token.trim().is_empty())
}

enum SummaryError {
    Unauthorized,
    Other(String),
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct CodeAssistMeta {
    plan: Option<String>,
    uses_gcp_tos: bool,
    project: Option<String>,
}

enum CodeAssistResult {
    Ok(String),
    Unauthorized,
    Unavailable,
}

pub fn fetch_rate_limits() -> Result<QuotaSnapshot, String> {
    fetch_rate_limits_in(&QuotaEnv::live(QuotaPaths::app_data()))
}

pub fn fetch_rate_limits_in(env: &QuotaEnv) -> Result<QuotaSnapshot, String> {
    let now = env.now().to_rfc3339();
    with_local_token_in(env, |token| {
        fetch_snapshot_with_token_via(
            env.transport.as_ref(),
            token,
            env.quota_base.as_deref(),
            &now,
        )
    })
}

/// 只用 access token 取摘要。401 直接报登录失效，不走 refresh。
pub(crate) fn fetch_with_access_token_in(
    env: &QuotaEnv,
    token: &str,
) -> Result<QuotaSnapshot, String> {
    let token = token.trim();
    if token.is_empty() {
        return Err(NOT_SIGNED_IN.to_string());
    }
    let now = env.now().to_rfc3339();
    fetch_snapshot_with_token_via(
        env.transport.as_ref(),
        token,
        env.quota_base.as_deref(),
        &now,
    )
    .map_err(summary_error_message)
}

/// 用本机登录态执行请求：先试现成 access token，401/403 时再用 refresh token 现刷一次。
fn with_local_token_in<T>(
    env: &QuotaEnv,
    call: impl Fn(&str) -> Result<T, SummaryError>,
) -> Result<T, String> {
    let tokens = load_local_tokens_in(env)?;
    if let Some(token) = tokens.access_token.as_deref() {
        match call(token) {
            Ok(value) => return Ok(value),
            Err(SummaryError::Other(error)) => return Err(error),
            Err(SummaryError::Unauthorized) => {}
        }
    }
    let refresh_token = tokens
        .refresh_token
        .ok_or_else(|| NOT_SIGNED_IN.to_string())?;
    let clients = env.transport.antigravity_oauth_clients()?;
    let (access_token, _) = exchange_refresh_token_via(
        env.transport.as_ref(),
        &env.rebase_url(TOKEN_URL),
        &refresh_token,
        &clients,
    )?;
    call(&access_token).map_err(summary_error_message)
}

fn summary_error_message(error: SummaryError) -> String {
    match error {
        SummaryError::Unauthorized => LOGIN_EXPIRED.to_string(),
        SummaryError::Other(message) => message,
    }
}

fn fetch_snapshot_with_token_via(
    transport: &dyn QuotaTransport,
    access_token: &str,
    quota_base: Option<&str>,
    now: &str,
) -> Result<QuotaSnapshot, SummaryError> {
    let quota_base = quota_base.map(str::trim).filter(|value| !value.is_empty());
    // 桩只回答摘要：不打生产 loadCodeAssist，套餐档若在摘要里就直接读。
    let meta = if quota_base.is_some() {
        CodeAssistMeta::default()
    } else {
        match request_code_assist_via(transport, access_token) {
            CodeAssistResult::Ok(raw) => parse_code_assist_meta(&raw),
            CodeAssistResult::Unauthorized => return Err(SummaryError::Unauthorized),
            CodeAssistResult::Unavailable => CodeAssistMeta::default(),
        }
    };
    let raw = request_summary_at_via(
        transport,
        access_token,
        quota_base,
        meta.uses_gcp_tos,
        meta.project.as_deref(),
    )?;
    let mut windows = parse_quota_summary(&raw).map_err(SummaryError::Other)?;
    let summary_has_gemini = windows
        .iter()
        .any(|window| window.kind.starts_with("gemini"));
    if quota_base.is_none() && !summary_has_gemini {
        let parsed_now = DateTime::parse_from_rfc3339(now)
            .map(|value| value.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());
        if let Some(mut extra) = request_model_quota_via(
            transport,
            access_token,
            meta.uses_gcp_tos,
            meta.project.as_deref(),
            parsed_now,
        ) {
            extra.extend(windows);
            windows = extra;
        }
    }
    let plan = parse_code_assist_tier(&raw).or(meta.plan);
    Ok(QuotaSnapshot::new(windows, now).with_plan(plan))
}

/// `retrieveUserQuota` 失败不影响已经拿到的 Claude / GPT 窗口。
fn request_model_quota_via(
    transport: &dyn QuotaTransport,
    access_token: &str,
    uses_gcp_tos: bool,
    project: Option<&str>,
    now: DateTime<Utc>,
) -> Option<Vec<OfficialQuotaWindow>> {
    let body = match project.map(str::trim).filter(|value| !value.is_empty()) {
        Some(project) => serde_json::json!({ "project": project }).to_string(),
        None => "{}".to_string(),
    };
    let bases = if uses_gcp_tos {
        GCP_TOS_BASES
    } else {
        CONSUMER_BASES
    };
    for base in bases {
        let url = format!("{base}{MODEL_QUOTA_PATH}");
        match request_summary_url_via(transport, access_token, &url, &body) {
            // 200 就停。消费级账号打 prod 也会 200，但数字是假的全剩余，不能接着试。
            Ok(raw) => {
                let windows = parse_model_quota(&raw, now);
                return (!windows.is_empty()).then_some(windows);
            }
            Err(SummaryError::Unauthorized) => return None,
            Err(SummaryError::Other(_)) => {}
        }
    }
    None
}

/// 诊断用：吐出 `loadCodeAssist` 的原始 JSON，核对套餐档位字段到底叫什么。
/// 不进生产取数路径，只给 `antigravity_debug_dump_plan_fields` 那个忽略测试用。
pub fn debug_fetch_code_assist_raw() -> Result<String, String> {
    let env = QuotaEnv::live(QuotaPaths::app_data());
    with_local_token_in(&env, |token| {
        match request_code_assist_via(env.transport.as_ref(), token) {
            CodeAssistResult::Ok(raw) => Ok(raw),
            CodeAssistResult::Unauthorized => Err(SummaryError::Unauthorized),
            CodeAssistResult::Unavailable => Err(SummaryError::Other(
                "loadCodeAssist 没有返回内容，或者鉴权失败".to_string(),
            )),
        }
    })
}

fn parse_code_assist_meta(raw: &str) -> CodeAssistMeta {
    let plan = parse_code_assist_tier(raw);
    let Ok(value) = serde_json::from_str::<Value>(raw) else {
        return CodeAssistMeta {
            plan,
            ..Default::default()
        };
    };
    let root = value.get("response").unwrap_or(&value);
    CodeAssistMeta {
        plan,
        uses_gcp_tos: parse_uses_gcp_tos(root),
        project: json_string(root, "cloudaicompanionProject")
            .or_else(|| json_string(root, "cloudaicompanion_project")),
    }
}

/// 判定该账号是否走 GCP ToS（`cloudcode-pa.googleapis.com`）；消费级账号返回 `false`
/// （走 `daily-cloudcode-pa.googleapis.com`）。对齐 Antigravity IDE 的 `paidTier?.usesGcpTos ?? false`，
/// 无 `paidTier` 时再看 `currentTier.usesGcpTos`。
pub fn parse_code_assist_uses_gcp_tos(raw: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(raw) else {
        return false;
    };
    let root = value.get("response").unwrap_or(&value);
    parse_uses_gcp_tos(root)
}

fn parse_uses_gcp_tos(root: &Value) -> bool {
    let active_tier = non_null(root.get("paidTier"))
        .or_else(|| non_null(root.get("paid_tier")))
        .or_else(|| non_null(root.get("currentTier")))
        .or_else(|| non_null(root.get("current_tier")));
    active_tier
        .and_then(|tier| tier.get("usesGcpTos").or_else(|| tier.get("uses_gcp_tos")))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn non_null(node: Option<&Value>) -> Option<&Value> {
    node.filter(|value| !value.is_null())
}

pub fn parse_code_assist_tier(raw: &str) -> Option<String> {
    let value: Value = serde_json::from_str(raw).ok()?;
    let root = value.get("response").unwrap_or(&value);
    // 真机验证过（Google AI Pro 账号）：`currentTier` 停留在 `free-tier`——那是 Code
    // Assist 自己的 GCP 项目档位，跟消费者订阅是两套体系，个人账号基本永远是它。
    // `paidTier` 才是账号实际生效的 Google AI 订阅档（Pro/Ultra），其
    // `availableCredits` 挂着真实的 Google One 额度，`upgradeSubscriptionText`
    // 说的是「往上升到 Ultra」而不是「开通这一档」。没有 `paidTier` 才落回
    // `currentTier`——那时才真的是免费账号。
    tier_label(root.get("paidTier"))
        .or_else(|| tier_label(root.get("paid_tier")))
        .or_else(|| tier_label(root.get("currentTier")))
        .or_else(|| tier_label(root.get("current_tier")))
        .or_else(|| string_label(root.get("planType")))
        .or_else(|| string_label(root.get("plan_tier")))
        .or_else(|| default_allowed_tier(root))
}

fn default_allowed_tier(root: &Value) -> Option<String> {
    let tiers = root
        .get("allowedTiers")
        .or_else(|| root.get("allowed_tiers"))?
        .as_array()?;
    let chosen = tiers
        .iter()
        .find(|tier| tier.get("isDefault").and_then(Value::as_bool) == Some(true))
        .or_else(|| tiers.first())?;
    tier_label(Some(chosen))
}

fn tier_label(node: Option<&Value>) -> Option<String> {
    let node = node?;
    // `name` 对 Antigravity 是产品品牌（两个档都叫 "Antigravity"），档次在 `id`。
    string_label(node.get("id"))
        .or_else(|| string_label(node.get("name")).filter(|label| !is_product_brand(label)))
        .or_else(|| string_label(Some(node)).filter(|label| !is_product_brand(label)))
}

fn is_product_brand(label: &str) -> bool {
    matches!(
        label.trim().to_ascii_lowercase().as_str(),
        "antigravity" | "gemini" | "gemini code assist" | "code assist"
    )
}

fn string_label(node: Option<&Value>) -> Option<String> {
    node.and_then(Value::as_str).and_then(display_plan_label)
}

/// `groups[].buckets[]` → 每个桶一个窗口。`remainingFraction` 是「剩余」，取反才是已用。
pub fn parse_quota_summary(raw: &str) -> Result<Vec<OfficialQuotaWindow>, String> {
    let value: Value =
        serde_json::from_str(raw).map_err(|e| format!("Antigravity 限额 JSON 解析失败：{e}"))?;
    let groups = value
        .get("groups")
        .and_then(Value::as_array)
        .ok_or_else(|| "Antigravity 限额响应里没有 groups".to_string())?;

    let mut windows = Vec::new();
    for group in groups {
        let group_label = group
            .get("displayName")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        for bucket in group
            .get("buckets")
            .and_then(Value::as_array)
            .unwrap_or(&Vec::new())
        {
            if bucket.get("disabled").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let Some(percent) = bucket
                .get("remainingFraction")
                .and_then(Value::as_f64)
                .map(|remaining| (1.0 - remaining) * 100.0)
                .and_then(sanitize_percent)
            else {
                continue;
            };
            let Some(kind) = bucket
                .get("bucketId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
            else {
                continue;
            };
            windows.push(OfficialQuotaWindow {
                kind: kind.replace('-', "_"),
                label: bucket_label(group_label, bucket),
                used_percent: Some(percent),
                resets_at: bucket.get("resetTime").and_then(parse_resets_at),
                window_seconds: bucket_window_seconds(bucket.get("window").and_then(Value::as_str)),
                ..Default::default()
            });
        }
    }

    if windows.is_empty() {
        return Err("Antigravity 限额响应里没有可用的额度桶".to_string());
    }
    Ok(crate::domain::stamp_quota_windows("antigravity", windows))
}

fn bucket_window_seconds(window: Option<&str>) -> Option<u64> {
    match window {
        Some("weekly") => Some(crate::domain::ONE_WEEK),
        Some("5h") => Some(crate::domain::FIVE_HOURS),
        _ => None,
    }
}

/// 官方给的是「Weekly Limit Remaining」这种剩余口径的名字，我们展示的是已用，
/// 直接沿用会读反，所以按窗口自己起名，group 名做前缀区分模型池。
fn bucket_label(group_label: &str, bucket: &Value) -> String {
    let gemini = is_gemini_group(group_label);
    let window = match bucket.get("window").and_then(Value::as_str) {
        Some("weekly") => "周",
        Some("5h") if gemini => "5h",
        Some("5h") => "5 小时",
        Some(other) if !other.is_empty() => {
            return if gemini {
                format!("Gemini · {other}")
            } else {
                format!("{group_label} {other}").trim().into()
            };
        }
        _ => "额度",
    };
    if gemini {
        format!("Gemini · {window}")
    } else {
        format!("{group_label} {window}").trim().to_string()
    }
}

fn is_gemini_group(label: &str) -> bool {
    let key = label.trim().to_ascii_lowercase();
    key == "gemini" || key == "gemini models"
}

/// `retrieveUserQuota` 把同一池子拆到每个模型上。Gemini 合成 5 小时和周两条。
/// 重置时间在 12 小时内算 5 小时窗，更远的算周窗。
pub fn parse_model_quota(raw: &str, now: DateTime<Utc>) -> Vec<OfficialQuotaWindow> {
    let Ok(value) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(buckets) = value.get("buckets").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut five_hour: Option<ModelWindow> = None;
    let mut weekly: Option<ModelWindow> = None;
    for bucket in buckets {
        let model = bucket
            .get("modelId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if !model.to_ascii_lowercase().starts_with("gemini") {
            continue;
        }
        let Some(percent) = bucket
            .get("remainingFraction")
            .and_then(Value::as_f64)
            .map(|remaining| (1.0 - remaining) * 100.0)
            .and_then(sanitize_percent)
        else {
            continue;
        };
        let resets_at = bucket.get("resetTime").and_then(parse_resets_at);
        let Some(reset_at) = resets_at
            .as_deref()
            .and_then(|text| DateTime::parse_from_rfc3339(text).ok())
            .map(|value| value.with_timezone(&Utc))
        else {
            continue;
        };
        let short = (reset_at - now).num_hours() <= 12;
        let slot = if short { &mut five_hour } else { &mut weekly };
        let keep = slot
            .as_ref()
            .is_some_and(|existing| existing.used_percent >= percent);
        if !keep {
            *slot = Some(ModelWindow {
                used_percent: percent,
                resets_at,
            });
        }
    }
    let mut windows = Vec::new();
    if let Some(window) = weekly {
        windows.push(model_window("gemini_weekly", "Gemini · 周", window));
    }
    if let Some(window) = five_hour {
        windows.push(model_window("gemini_5h", "Gemini · 5h", window));
    }
    crate::domain::stamp_quota_windows("antigravity", windows)
}

struct ModelWindow {
    used_percent: f64,
    resets_at: Option<String>,
}

fn model_window(kind: &str, label: &str, window: ModelWindow) -> OfficialQuotaWindow {
    OfficialQuotaWindow {
        kind: kind.to_string(),
        label: label.to_string(),
        used_percent: Some(window.used_percent),
        resets_at: window.resets_at,
        ..Default::default()
    }
}

pub(crate) fn load_local_tokens() -> Result<LocalTokens, String> {
    load_local_tokens_in(&QuotaEnv::live(QuotaPaths::app_data()))
}

pub(crate) fn load_local_tokens_in(env: &QuotaEnv) -> Result<LocalTokens, String> {
    let keychain = env
        .transport
        .antigravity_keychain_blob()
        .and_then(|raw| parse_keyring_blob(&raw));
    let dirs = env.antigravity_storage_dirs();
    resolve_local_tokens(keychain, &dirs)
}

/// 钥匙串有登录就用它，否则按目录顺序读 `state.vscdb`。`keychain` 由调用方注入，测试不碰真钥匙串。
pub(crate) fn resolve_local_tokens(
    keychain: Option<LocalTokens>,
    storage_dirs: &[PathBuf],
) -> Result<LocalTokens, String> {
    if let Some(tokens) = keychain {
        if tokens.signed_in() {
            return Ok(tokens);
        }
    }
    let mut last_error = None;
    for dir in storage_dirs {
        match read_local_tokens_at(dir) {
            Ok(tokens) if tokens.signed_in() => return Ok(tokens),
            Ok(_) => {}
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| NOT_SIGNED_IN.to_string()))
}

/// zalando go-keyring：`go-keyring-base64:` + `{"token":{"access_token","refresh_token"}}`。
pub fn parse_keyring_blob(raw: &str) -> Option<LocalTokens> {
    let raw = raw.trim();
    let value: Value = if let Some(payload) = raw.strip_prefix("go-keyring-base64:") {
        let bytes = decode_base64(payload)?;
        serde_json::from_slice(&bytes).ok()?
    } else if raw.starts_with('{') {
        serde_json::from_str(raw).ok()?
    } else {
        let bytes = decode_base64(raw)?;
        serde_json::from_slice(&bytes).ok()?
    };
    let token = value.get("token").unwrap_or(&value);
    let access_token = json_string(token, "access_token");
    let refresh_token = json_string(token, "refresh_token");
    if access_token.is_none() && refresh_token.is_none() {
        return None;
    }
    let email = json_string(token, "email")
        .or_else(|| json_string(&value, "email"))
        .or_else(|| json_string(&value, "id_token_email"));
    Some(LocalTokens {
        access_token,
        refresh_token,
        email,
    })
}

/// 按 AGY / 2.7+ 的 `go-keyring-base64:` JSON 格式拼装要写入 macOS 钥匙串的凭证。
pub(crate) fn encode_keyring_blob(
    existing_raw: Option<&str>,
    access_token: &str,
    refresh_token: Option<&str>,
    email: Option<&str>,
    expires_at: Option<&str>,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<String, String> {
    let mut root = existing_raw
        .and_then(parse_keyring_json)
        .and_then(|value| match value {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default();

    let expiry_dt = expires_at
        .and_then(|raw| chrono::DateTime::parse_from_rfc3339(raw).ok())
        .map(|dt| dt.with_timezone(&chrono::Utc))
        .unwrap_or_else(|| now + chrono::Duration::seconds(3599));
    let expires_in = (expiry_dt - now).num_seconds().max(0);

    let mut token = serde_json::Map::new();
    token.insert(
        "access_token".to_string(),
        Value::String(access_token.trim().to_string()),
    );
    token.insert(
        "token_type".to_string(),
        Value::String("Bearer".to_string()),
    );
    if let Some(refresh) = refresh_token
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        token.insert(
            "refresh_token".to_string(),
            Value::String(refresh.to_string()),
        );
    }
    token.insert("expiry".to_string(), Value::String(expiry_dt.to_rfc3339()));
    token.insert("expires_in".to_string(), Value::from(expires_in));

    root.insert("token".to_string(), Value::Object(token));
    root.entry("auth_method".to_string())
        .or_insert_with(|| Value::String("oauth-personal".to_string()));
    root.entry("writer_id".to_string())
        .or_insert_with(|| Value::String("mabiao".to_string()));
    root.remove("email");
    if let Some(email) = email.map(str::trim).filter(|value| !value.is_empty()) {
        root.insert(
            "id_token_email".to_string(),
            Value::String(email.to_string()),
        );
    } else {
        root.remove("id_token_email");
    }

    let json_bytes = serde_json::to_vec(&Value::Object(root))
        .map_err(|error| format!("序列化 AGY 凭证失败：{error}"))?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(json_bytes);
    Ok(format!("go-keyring-base64:{encoded}"))
}

fn parse_keyring_json(raw: &str) -> Option<Value> {
    let raw = raw.trim();
    if let Some(encoded) = raw.strip_prefix("go-keyring-base64:") {
        let bytes = decode_base64(encoded)?;
        serde_json::from_slice(&bytes).ok()
    } else if raw.starts_with('{') {
        serde_json::from_str(raw).ok()
    } else {
        let bytes = decode_base64(raw)?;
        serde_json::from_slice(&bytes).ok()
    }
}

fn json_string(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_string)
}

#[cfg(target_os = "macos")]
pub(crate) fn macos_keychain_password() -> Option<String> {
    use std::io::Read;
    use std::process::Stdio;

    let mut child = std::process::Command::new("/usr/bin/security")
        .args([
            "find-generic-password",
            "-a",
            KEYCHAIN_ACCOUNT,
            "-s",
            KEYCHAIN_SERVICE,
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
pub(crate) fn macos_keychain_password() -> Option<String> {
    None
}

/// 显式切换 AGY / 2.7+ 账号时更新 macOS 登录钥匙串的 `service="gemini"` / `account="antigravity"` 条目。
/// 经 `/usr/bin/security -i` 标准输入传值，不暴露令牌到进程参数，也不触碰 `state.vscdb`。
#[cfg(target_os = "macos")]
pub(crate) fn write_macos_keychain_password(blob: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;

    let blob = blob.trim();
    if !blob.starts_with("go-keyring-base64:")
        || !blob.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=' | b':' | b'-')
        })
    {
        return Err("AGY 钥匙串凭证编码格式无效".to_string());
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
            "add-generic-password -U -a {KEYCHAIN_ACCOUNT} -s {KEYCHAIN_SERVICE} -w {blob}\n"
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
        Ok(Ok(_)) => Err("更新 Antigravity 钥匙串失败，请确认登录钥匙串已解锁".to_string()),
        Ok(Err(error)) => Err(format!("等待钥匙串工具失败：{error}")),
        Err(_) => Err("更新 Antigravity 钥匙串超时，请确认登录钥匙串已解锁".to_string()),
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn write_macos_keychain_password(_blob: &str) -> Result<(), String> {
    Err("AGY 钥匙串一键切号目前仅支持 macOS；请使用隔离目录账号并点击「启动实例」多开".to_string())
}

/// 探针：本机有没有 Antigravity 的登录态（access token 或 refresh token 任一即可）。
pub fn has_local_tokens() -> bool {
    load_local_tokens().is_ok()
}

pub fn read_local_tokens_at(global_storage: &Path) -> Result<LocalTokens, String> {
    let Some(conn) = vscode_state::open_read_only(global_storage)? else {
        return Ok(LocalTokens::default());
    };
    let status = vscode_state::read_item(&conn, AUTH_STATUS_KEY)
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok());
    let access_token = status
        .as_ref()
        .and_then(|value| json_string(value, "apiKey"));
    let email = status
        .as_ref()
        .and_then(|value| json_string(value, "email"));
    let refresh_token = vscode_state::read_item(&conn, OAUTH_TOKEN_KEY)
        .as_deref()
        .and_then(extract_refresh_token);
    Ok(LocalTokens {
        access_token,
        refresh_token,
        email,
    })
}

/// 外层 base64 → protobuf，里面某个字符串字段又是一层 base64 → protobuf，
/// refresh token 是内层的一个 `1//` 开头的字符串。字段号不稳定，所以按形状找。
pub fn extract_refresh_token(encoded: &str) -> Option<String> {
    let blob = decode_base64(encoded.trim())?;
    proto_strings(&blob, 0)
        .into_iter()
        .filter(|value| value.len() > 40)
        .filter_map(|value| decode_base64(&value))
        .flat_map(|inner| proto_strings(&inner, 0))
        .find(|value| value.starts_with("1//"))
}

/// 内层那段 base64 是从 protobuf 里切出来的，padding 未必齐，按无 padding 解。
fn decode_base64(value: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(value.trim_end_matches('='))
        .ok()
}

/// 极简 protobuf 遍历：只收 wire type 2 里能当 UTF-8 打印的字段，其余递归下钻。
fn proto_strings(buf: &[u8], depth: u8) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < buf.len() {
        let Some((tag, next)) = crate::proto_wire::read_varint(buf, i) else {
            break;
        };
        i = next;
        match tag & 7 {
            0 => match crate::proto_wire::read_varint(buf, i) {
                Some((_, next)) => i = next,
                None => break,
            },
            1 => i += 8,
            5 => i += 4,
            2 => {
                let Some((len, next)) = crate::proto_wire::read_varint(buf, i) else {
                    break;
                };
                let len = len as usize;
                if next + len > buf.len() {
                    break;
                }
                let value = &buf[next..next + len];
                i = next + len;
                match std::str::from_utf8(value) {
                    Ok(text) if text.chars().all(|c| c.is_ascii_graphic() || c == ' ') => {
                        out.push(text.to_string());
                    }
                    _ if depth < 5 => out.extend(proto_strings(value, depth + 1)),
                    _ => {}
                }
            }
            _ => break,
        }
    }
    out
}

/// 从本机安装的 Antigravity 里找 OAuth 客户端。`main.js` / `language_server` 里
/// 同时有多个 id 和多个 secret，配对关系看不出来，所以全组合都留着，由令牌
/// 接口来筛（错配返回 `invalid_client`，很快失败）。
pub fn parse_oauth_clients(source: &str) -> Vec<(String, String)> {
    parse_oauth_clients_bytes(source.as_bytes())
}

/// 文本和二进制都能扫：兼容 `out/main.js`（有引号分隔）和 macOS 2.7+ 的 Go `language_server`
/// 二进制（`.rodata` 字符串首尾紧贴、无 NUL 截断）。优先保留源码中相邻的 `(id, secret)` 配对。
pub fn parse_oauth_clients_bytes(source: &[u8]) -> Vec<(String, String)> {
    const ID_SUFFIX: &[u8] = b".apps.googleusercontent.com";
    const SECRET_PREFIX: &[u8] = b"GOCSPX-";
    const GOOGLE_SECRET_LEN: usize = 35;

    let id_hits = find_client_ids(source, ID_SUFFIX);
    let secret_hits = find_client_secrets(source, SECRET_PREFIX, GOOGLE_SECRET_LEN);
    if id_hits.is_empty() || secret_hits.is_empty() {
        return Vec::new();
    }

    let mut pairs: Vec<(String, String)> = Vec::new();
    // 1. 若 id 和 secret 在源码里紧邻出现（如 JS 里的 `clientId:"...",clientSecret:"..."`），优先排在前面。
    for (id_end, id) in &id_hits {
        for (secret_start, secret) in &secret_hits {
            if *secret_start >= *id_end && secret_start - id_end <= 80 {
                let pair = (id.clone(), secret.clone());
                if !pairs.contains(&pair) {
                    pairs.push(pair);
                }
            }
        }
    }

    // 2. 其余按排序去重后的 id / secret 做兜底笛卡尔积（Go 二进制里两者不在相邻偏移）。
    let mut ids: Vec<String> = id_hits.into_iter().map(|(_, id)| id).collect();
    ids.sort();
    ids.dedup();
    let mut secrets: Vec<String> = secret_hits.into_iter().map(|(_, secret)| secret).collect();
    secrets.sort();
    secrets.dedup();
    for id in &ids {
        for secret in &secrets {
            let pair = (id.clone(), secret.clone());
            if !pairs.contains(&pair) {
                pairs.push(pair);
            }
        }
    }
    pairs
}

fn find_client_ids(source: &[u8], suffix: &[u8]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut offset = 0;
    while offset + suffix.len() <= source.len() {
        let Some(rel) = find_subslice(&source[offset..], suffix) else {
            break;
        };
        let suffix_start = offset + rel;
        let suffix_end = suffix_start + suffix.len();
        offset = suffix_end;

        // 从 `.apps.googleusercontent.com` 向前扫 `[a-z0-9]`、单个 `-`、以及 8..=15 位项目数字。
        let mut cursor = suffix_start;
        while cursor > 0 && is_client_id_hash_byte(source[cursor - 1]) {
            cursor -= 1;
        }
        if suffix_start - cursor < 12 || cursor == 0 || source[cursor - 1] != b'-' {
            continue;
        }
        let dash_pos = cursor - 1;
        let mut digits_start = dash_pos;
        while digits_start > 0 && source[digits_start - 1].is_ascii_digit() {
            digits_start -= 1;
        }
        let digit_len = dash_pos - digits_start;
        if !(8..=15).contains(&digit_len) {
            continue;
        }
        if let Ok(id) = std::str::from_utf8(&source[digits_start..suffix_end]) {
            out.push((suffix_end, id.to_string()));
        }
    }
    out
}

fn find_client_secrets(source: &[u8], prefix: &[u8], fixed_len: usize) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut offset = 0;
    while offset + prefix.len() <= source.len() {
        let Some(rel) = find_subslice(&source[offset..], prefix) else {
            break;
        };
        let start = offset + rel;
        let mut end = start + prefix.len();
        while end < source.len() && is_secret_byte(source[end]) {
            end += 1;
        }
        offset = start + prefix.len();
        let run_len = end - start;
        if run_len < 14 {
            continue;
        }
        let slice_end = if run_len >= fixed_len {
            start + fixed_len
        } else {
            end
        };
        if let Ok(secret) = std::str::from_utf8(&source[start..slice_end]) {
            out.push((start, secret.to_string()));
        }
    }
    out
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    let first = needle[0];
    let mut i = 0;
    let limit = haystack.len() - needle.len();
    while i <= limit {
        if haystack[i] == first && &haystack[i..i + needle.len()] == needle {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn is_client_id_hash_byte(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit()
}

fn is_secret_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')
}

pub(crate) fn local_oauth_clients() -> Result<Vec<(String, String)>, String> {
    for path in oauth_source_files() {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let clients = parse_oauth_clients_bytes(&bytes);
        if !clients.is_empty() {
            return Ok(clients);
        }
    }
    Err("找不到本机 Antigravity 安装目录，无法取得刷新登录所需的客户端信息".to_string())
}

/// 按安装根目录优先：先当前 `Antigravity.app`（含 `language_server`），再旧的 IDE。
/// 同一根目录里先扫小 JS，没有再读大二进制。
pub(crate) fn oauth_source_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    for root in install_roots() {
        let js = [
            root.join("out").join("main.js"),
            root.join("resources")
                .join("app")
                .join("out")
                .join("main.js"),
            root.join("dist").join("main.js"),
        ];
        let binaries = [
            root.join("bin").join("language_server"),
            root.join("bin").join("language_server.exe"),
            root.join("resources").join("bin").join("language_server"),
            root.join("resources")
                .join("bin")
                .join("language_server.exe"),
        ];
        files.extend(js.into_iter().filter(|path| path.is_file()));
        files.extend(binaries.into_iter().filter(|path| path.is_file()));
    }
    for name in ["agy", "language_server", "language_server.exe"] {
        if let Some(bin) = which_named(name) {
            if bin.is_file() && !files.contains(&bin) {
                files.push(bin);
            }
        }
    }
    files
}

/// 默认安装位置优先于 PATH：macOS 上先认当前 `Antigravity.app`，避免扫到旧 IDE。
fn install_roots() -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("/Applications/Antigravity.app/Contents/Resources"),
        PathBuf::from("/Applications/Antigravity.app/Contents/Resources/app"),
        PathBuf::from("/Applications/Antigravity IDE.app/Contents/Resources"),
        PathBuf::from("/Applications/Antigravity IDE.app/Contents/Resources/app"),
    ];
    if let Some(local) = dirs::data_local_dir() {
        roots.push(local.join("Programs").join("Antigravity"));
        roots.push(local.join("Programs").join("Antigravity IDE"));
    }
    roots.push(PathBuf::from("/usr/share/antigravity"));
    roots.push(PathBuf::from("/opt/Antigravity"));
    for name in [
        "agy",
        "antigravity",
        "antigravity-ide",
        "antigravity.cmd",
        "antigravity.exe",
    ] {
        if let Some(bin) = which_named(name) {
            if let Some(parent) = bin.parent() {
                roots.push(parent.to_path_buf());
                if let Some(grand) = parent.parent() {
                    roots.push(grand.to_path_buf());
                }
            }
        }
    }
    roots
}

fn which_named(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// 用给定的令牌地址和客户端换 access token。轮换出来的 refresh token 一并返回。
/// 调用方决定写不写、写到哪里——这条函数本身不落盘。
pub(crate) fn exchange_refresh_token_via(
    transport: &dyn QuotaTransport,
    token_url: &str,
    refresh_token: &str,
    clients: &[(String, String)],
) -> Result<(String, Option<String>), String> {
    if clients.is_empty() {
        return Err(
            "找不到本机 Antigravity 安装目录，无法取得刷新登录所需的客户端信息".to_string(),
        );
    }
    let mut last = "Antigravity 登录已失效，请重新打开客户端登录".to_string();
    for (client_id, client_secret) in clients {
        let request = HttpRequest::post_form(
            token_url,
            vec![
                ("client_id".into(), client_id.clone()),
                ("client_secret".into(), client_secret.clone()),
                ("refresh_token".into(), refresh_token.to_string()),
                ("grant_type".into(), "refresh_token".into()),
            ],
            TIMEOUT,
        );
        let response = transport
            .http(&request)
            .map_err(|_| "无法连接 Google 令牌接口，请检查网络后重试".to_string())?;
        match response.status {
            200..=299 => {
                let body = response
                    .body_string()
                    .map_err(|e| format!("读取 Antigravity 令牌响应失败：{e}"))?;
                if let Some(tokens) = parse_google_tokens(&body) {
                    return Ok(tokens);
                }
                last = "Antigravity 令牌响应里没有 access_token".to_string();
            }
            // 配错客户端会是 400/401，换下一组再试。
            400 | 401 => {}
            code => {
                let body = response.body_string_lossy();
                if body.contains("invalid_grant") {
                    continue;
                }
                last = format!("刷新 Antigravity 登录失败：HTTP {code}");
            }
        }
    }
    Err(last)
}

fn parse_google_tokens(body: &str) -> Option<(String, Option<String>)> {
    let value: Value = serde_json::from_str(body).ok()?;
    let access_token = value
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_string)?;
    let refresh_token = value
        .get("refresh_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_string);
    Some((access_token, refresh_token))
}

fn request_summary_at_via(
    transport: &dyn QuotaTransport,
    access_token: &str,
    quota_base: Option<&str>,
    uses_gcp_tos: bool,
    project: Option<&str>,
) -> Result<String, SummaryError> {
    let body = match project.map(str::trim).filter(|value| !value.is_empty()) {
        Some(project) => serde_json::json!({ "project": project }).to_string(),
        None => "{}".to_string(),
    };
    if let Some(base) = quota_base.map(str::trim).filter(|value| !value.is_empty()) {
        let default_url = format!("{DAILY_CLOUDCODE_BASE}{SUMMARY_PATH}");
        let url = super::rebase_quota_url(&default_url, Some(base));
        return request_summary_url_via(transport, access_token, &url, &body);
    }
    let bases = if uses_gcp_tos {
        GCP_TOS_BASES
    } else {
        CONSUMER_BASES
    };
    let mut last = SummaryError::Other("无法连接 Antigravity 限额接口，请检查网络后重试".into());
    for base in bases {
        let url = format!("{base}{SUMMARY_PATH}");
        match request_summary_url_via(transport, access_token, &url, &body) {
            Ok(raw) => return Ok(raw),
            Err(SummaryError::Unauthorized) => return Err(SummaryError::Unauthorized),
            Err(error) => last = error,
        }
    }
    Err(last)
}

fn request_summary_url_via(
    transport: &dyn QuotaTransport,
    access_token: &str,
    url: &str,
    body: &str,
) -> Result<String, SummaryError> {
    let request = HttpRequest::post_text(url, body, TIMEOUT)
        .header("Authorization", format!("Bearer {access_token}"))
        .header("User-Agent", USER_AGENT)
        .header("Content-Type", "application/json");
    let response = transport.http(&request).map_err(|_| {
        SummaryError::Other("无法连接 Antigravity 限额接口，请检查网络后重试".into())
    })?;
    match response.status {
        200..=299 => response
            .body_string()
            .map_err(|e| SummaryError::Other(format!("读取 Antigravity 限额响应失败：{e}"))),
        401 | 403 => Err(SummaryError::Unauthorized),
        code => Err(SummaryError::Other(format!(
            "拉取 Antigravity 限额失败：HTTP {code}"
        ))),
    }
}

fn request_code_assist_via(transport: &dyn QuotaTransport, access_token: &str) -> CodeAssistResult {
    for base in [DAILY_CLOUDCODE_BASE, PROD_CLOUDCODE_BASE] {
        let url = format!("{base}{CODE_ASSIST_PATH}");
        let request = HttpRequest::post_text(&url, CODE_ASSIST_BODY, TIMEOUT)
            .header("Authorization", format!("Bearer {access_token}"))
            .header("User-Agent", USER_AGENT)
            .header("Content-Type", "application/json")
            .header("Client-Metadata", CODE_ASSIST_BODY);
        match transport.http(&request) {
            Ok(response) if response.is_success() => {
                if let Ok(body) = response.body_string() {
                    return CodeAssistResult::Ok(body);
                }
            }
            // 401 说明 access token 过期，立即走 refresh；
            // 403/5xx 可能是环境差异（如 GCP 账号被 daily 拒），切到 prod 再试。
            Ok(response) if response.status == 401 => return CodeAssistResult::Unauthorized,
            Ok(_) => {}
            // 断网 / 超时不继续逐个超时，交回主摘要请求统一报错。
            Err(_) => break,
        }
    }
    CodeAssistResult::Unavailable
}
