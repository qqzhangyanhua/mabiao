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
#[cfg(any(target_os = "macos", target_os = "linux"))]
const KEYCHAIN_SERVICE: &str = "gemini";
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
const KEYCHAIN_TIMEOUT: Duration = Duration::from_secs(5);
#[cfg(target_os = "macos")]
const MACOS_SECURITY_LINE_LIMIT: usize = 4096;
#[cfg(target_os = "linux")]
const LINUX_SECRET_TOOL_LIMIT: usize = 8191;
#[cfg(target_os = "windows")]
const WINDOWS_CREDMAN_BLOB_LIMIT: usize = 2560;

/// AGY 1.5.30+ 将系统凭据与 CLI 回退文件分成 `legacy` 与 `unified` 两个槽位：
/// - `Legacy`: `gemini` / `antigravity` 与 `~/.gemini/antigravity-cli/antigravity-oauth-token`
/// - `Unified`: `gemini` / `antigravity-unified` 与 `~/.gemini/antigravity-cli/antigravity-oauth-token-unified`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyringSlot {
    Legacy,
    Unified,
}

impl KeyringSlot {
    pub const fn account(self) -> &'static str {
        match self {
            Self::Legacy => "antigravity",
            Self::Unified => "antigravity-unified",
        }
    }

    pub const fn target_uri(self) -> &'static str {
        match self {
            Self::Legacy => "keychain://gemini/antigravity",
            Self::Unified => "keychain://gemini/antigravity-unified",
        }
    }

    #[cfg(target_os = "windows")]
    const fn windows_target(self) -> &'static str {
        match self {
            Self::Legacy => "gemini:antigravity",
            Self::Unified => "gemini:antigravity-unified",
        }
    }
}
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
    /// 明确的账号受限/需验证/限流，不再尝试备用域名也不触发 refresh。
    Terminal(String),
    Other(String),
}

#[derive(Debug, Default, Clone, PartialEq)]
struct CodeAssistMeta {
    plan: Option<String>,
    uses_gcp_tos: bool,
    project: Option<String>,
    available_credits: Option<f64>,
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
            Err(SummaryError::Terminal(error)) | Err(SummaryError::Other(error)) => {
                return Err(error)
            }
            Err(SummaryError::Unauthorized) => {}
        }
    }
    let refresh_token = tokens
        .refresh_token
        .ok_or_else(|| NOT_SIGNED_IN.to_string())?;
    let clients = env.transport.antigravity_oauth_clients()?;
    let refreshed = exchange_refresh_token_via(
        env.transport.as_ref(),
        &env.rebase_url(TOKEN_URL),
        &refresh_token,
        &clients,
    )?;
    call(&refreshed.access_token).map_err(summary_error_message)
}

fn summary_error_message(error: SummaryError) -> String {
    match error {
        SummaryError::Unauthorized => LOGIN_EXPIRED.to_string(),
        SummaryError::Terminal(message) | SummaryError::Other(message) => message,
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
    let parsed_now = DateTime::parse_from_rfc3339(now)
        .map(|value| value.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now());
    let raw = request_summary_at_via(
        transport,
        access_token,
        quota_base,
        meta.uses_gcp_tos,
        meta.project.as_deref(),
        parsed_now,
    )?;
    let mut windows = parse_quota_summary(&raw).map_err(SummaryError::Other)?;
    let summary_has_gemini = windows
        .iter()
        .any(|window| window.kind.starts_with("gemini"));
    if quota_base.is_none() && !summary_has_gemini {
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
    let available_credits = parse_code_assist_available_credits(&raw).or(meta.available_credits);
    Ok(QuotaSnapshot::new(windows, now)
        .with_plan(plan)
        .with_available_credits(available_credits))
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
        match request_summary_url_via(transport, access_token, &url, &body, now) {
            // 200 就停。消费级账号打 prod 也会 200，但数字是假的全剩余，不能接着试。
            Ok(raw) => {
                let windows = parse_model_quota(&raw, now);
                return (!windows.is_empty()).then_some(windows);
            }
            Err(SummaryError::Unauthorized | SummaryError::Terminal(_)) => return None,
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
        available_credits: parse_available_credits(root),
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

/// 解析 `loadCodeAssist` 中的 Google One AI 可用积分余额（`availableCredits`）。
///
/// Proto3 JSON 会省略值为 0 的 `int64 creditAmount`，因此存在带 `creditType` 的条目
/// （例如 `{"creditType":"GOOGLE_ONE_AI","minimumCreditAmountForUsage":"50"}`）但未带
/// `creditAmount` 时，余额为 `Some(0.0)`；没有任何 `availableCredits` 条目时返回 `None`。
pub fn parse_code_assist_available_credits(raw: &str) -> Option<f64> {
    let value: Value = serde_json::from_str(raw).ok()?;
    let root = value.get("response").unwrap_or(&value);
    parse_available_credits(root)
}

fn parse_available_credits(root: &Value) -> Option<f64> {
    let containers = [
        non_null(root.get("paidTier")),
        non_null(root.get("paid_tier")),
        non_null(root.get("currentTier")),
        non_null(root.get("current_tier")),
        Some(root),
    ];
    for container in containers.into_iter().flatten() {
        let Some(entries) = container
            .get("availableCredits")
            .or_else(|| container.get("available_credits"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        if let Some(total) = sum_credit_entries(entries) {
            return Some(total);
        }
    }
    None
}

fn sum_credit_entries(entries: &[Value]) -> Option<f64> {
    let mut google_one_total = 0.0;
    let mut google_one_found = false;
    let mut any_total = 0.0;
    let mut any_found = false;
    for entry in entries {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let credit_type = obj
            .get("creditType")
            .or_else(|| obj.get("credit_type"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty());
        let amount = [
            "creditAmount",
            "credit_amount",
            "remainingAmount",
            "remaining_amount",
            "amount",
        ]
        .into_iter()
        .find_map(|key| obj.get(key).and_then(parse_non_negative_f64));
        if credit_type.is_none() && amount.is_none() {
            continue;
        }
        let value = amount.unwrap_or(0.0);
        any_found = true;
        any_total += value;
        if credit_type.is_some_and(|kind| kind.eq_ignore_ascii_case("GOOGLE_ONE_AI")) {
            google_one_found = true;
            google_one_total += value;
        }
    }
    if google_one_found {
        Some(google_one_total)
    } else if any_found {
        Some(any_total)
    } else {
        None
    }
}

fn parse_non_negative_f64(value: &Value) -> Option<f64> {
    let parsed = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    }?;
    (parsed.is_finite() && parsed >= 0.0).then_some(parsed)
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
    let dirs = env.antigravity_storage_dirs();
    match env.antigravity_active_keyring_slot() {
        KeyringSlot::Legacy => {
            let keychain = env
                .transport
                .antigravity_keychain_blob_for(KeyringSlot::Legacy)
                .and_then(|raw| parse_keyring_blob(&raw));
            let fallbacks = env.antigravity_legacy_fallback_token_paths();
            resolve_local_tokens_with_fallbacks(keychain, &fallbacks, &dirs)
        }
        KeyringSlot::Unified => {
            // Unified 会话激活时：先读 unified 系统凭据，再读 unified CLI 文件（防旧 legacy 钥匙串遮蔽纯文件宿主），
            // 两者皆空时再依次回落到 legacy 系统凭据、桌面/legacy 回退文件与只读 state.vscdb。
            if let Some(tokens) = env
                .transport
                .antigravity_keychain_blob_for(KeyringSlot::Unified)
                .and_then(|raw| parse_keyring_blob(&raw))
            {
                if tokens.signed_in() {
                    return Ok(tokens);
                }
            }
            let unified_file = env.antigravity_unified_cli_token_path();
            if let Some(tokens) = read_fallback_token_file(&unified_file) {
                if tokens.signed_in() {
                    return Ok(tokens);
                }
            }
            let legacy_keychain = env
                .transport
                .antigravity_keychain_blob_for(KeyringSlot::Legacy)
                .and_then(|raw| parse_keyring_blob(&raw));
            let legacy_fallbacks = env.antigravity_legacy_fallback_token_paths();
            resolve_local_tokens_with_fallbacks(legacy_keychain, &legacy_fallbacks, &dirs)
        }
    }
}

fn read_fallback_token_file(path: &Path) -> Option<LocalTokens> {
    let raw = std::fs::read_to_string(path).ok()?;
    parse_keyring_blob(&raw)
}

/// 钥匙串有登录就用它，否则按目录顺序读 `state.vscdb`。`keychain` 由调用方注入，测试不碰真钥匙串。
#[cfg(test)]
pub(crate) fn resolve_local_tokens(
    keychain: Option<LocalTokens>,
    storage_dirs: &[PathBuf],
) -> Result<LocalTokens, String> {
    resolve_local_tokens_with_fallbacks(keychain, &[], storage_dirs)
}

/// 发现顺序：系统钥匙串 → 本地回退凭据文件（`~/.gemini/...`）→ 桌面端只读 `state.vscdb`。
pub(crate) fn resolve_local_tokens_with_fallbacks(
    keychain: Option<LocalTokens>,
    fallback_paths: &[PathBuf],
    storage_dirs: &[PathBuf],
) -> Result<LocalTokens, String> {
    if let Some(tokens) = keychain {
        if tokens.signed_in() {
            return Ok(tokens);
        }
    }
    for path in fallback_paths {
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Some(tokens) = parse_keyring_blob(&raw) {
                if tokens.signed_in() {
                    return Ok(tokens);
                }
            }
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

/// zalando go-keyring：`go-keyring-base64:` / `go-keyring-encoded:` / JSON `{"token":{"access_token","refresh_token"}}`。
pub fn parse_keyring_blob(raw: &str) -> Option<LocalTokens> {
    let value = parse_keyring_json(raw)?;
    let token = value.get("token").unwrap_or(&value);
    let access_token = json_string(token, "access_token");
    let refresh_token = json_string(token, "refresh_token");
    if access_token.is_none() && refresh_token.is_none() {
        return None;
    }
    let email = json_string(token, "email")
        .or_else(|| json_string(&value, "email"))
        .or_else(|| json_string(&value, "id_token_email"))
        .or_else(|| {
            json_string(&value, "id_token")
                .or_else(|| json_string(token, "id_token"))
                .and_then(|jwt| crate::official_quota::identity::jwt_claim(&jwt, "email"))
        });
    Some(LocalTokens {
        access_token,
        refresh_token,
        email,
    })
}

/// 校验钥匙串回读结果是否与本次写入的目标账号一致。
pub(crate) fn readback_matches(
    parsed: &LocalTokens,
    access_token: &str,
    refresh_token: Option<&str>,
    email: Option<&str>,
) -> bool {
    let expected_access = access_token.trim();
    let expected_refresh = refresh_token
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let expected_email = email.map(str::trim).filter(|value| !value.is_empty());
    parsed.access_token.as_deref() == Some(expected_access)
        && parsed.refresh_token.as_deref() == expected_refresh
        && parsed.email.as_deref() == expected_email
}

/// 按 AGY / 2.7+ 的 `go-keyring-base64:` JSON 格式拼装要写入 legacy 槽位钥匙串的凭证。
#[cfg(test)]
pub(crate) fn encode_keyring_blob(
    existing_raw: Option<&str>,
    access_token: &str,
    refresh_token: Option<&str>,
    email: Option<&str>,
    expires_at: Option<&str>,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<String, String> {
    encode_keyring_blob_for_slot(
        KeyringSlot::Legacy,
        existing_raw,
        access_token,
        refresh_token,
        email,
        expires_at,
        now,
    )
}

/// 按指定槽位（`Legacy` / `Unified`）拼装要写入系统凭据库的 `go-keyring-base64:` 凭证。
pub(crate) fn encode_keyring_blob_for_slot(
    slot: KeyringSlot,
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
    match slot {
        KeyringSlot::Unified => {
            root.insert("unified".to_string(), Value::Bool(true));
        }
        KeyringSlot::Legacy => {
            root.remove("unified");
        }
    }
    root.remove("email");
    // 绝不沿用上一个账号遗留在钥匙串里的 id_token。
    root.remove("id_token");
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

/// 同步已存在的 `~/.gemini/jetski-standalone-oauth-token`、`~/.gemini/antigravity-cli/antigravity-oauth-token`
/// 或 `~/.gemini/antigravity-cli/antigravity-oauth-token-unified` 回退文件：
/// 按槽位与原文件格式（`go-keyring-base64:`、嵌套 `token` JSON 或扁平 OAuth JSON）原样更新，
/// 同时移除旧账号残留的 `id_token`，防止回退文件把已切走的旧号复活。
pub(crate) fn encode_fallback_token_file_for_slot(
    slot: KeyringSlot,
    existing_raw: Option<&str>,
    access_token: &str,
    refresh_token: Option<&str>,
    email: Option<&str>,
    expires_at: Option<&str>,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<Vec<u8>, String> {
    let trimmed = existing_raw.map(str::trim).unwrap_or("");
    if trimmed.starts_with("go-keyring-base64:") {
        let mut encoded = encode_keyring_blob_for_slot(
            slot,
            Some(trimmed),
            access_token,
            refresh_token,
            email,
            expires_at,
            now,
        )?;
        encoded.push('\n');
        return Ok(encoded.into_bytes());
    }

    let expiry_dt = expires_at
        .and_then(|raw| chrono::DateTime::parse_from_rfc3339(raw).ok())
        .map(|dt| dt.with_timezone(&chrono::Utc))
        .unwrap_or_else(|| now + chrono::Duration::seconds(3599));
    let expires_in = (expiry_dt - now).num_seconds().max(0);

    let mut existing_obj = (!trimmed.is_empty())
        .then(|| serde_json::from_str::<Value>(trimmed).ok())
        .flatten()
        .and_then(|value| match value {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default();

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

    let use_nested = slot == KeyringSlot::Unified
        || existing_obj
            .get("token")
            .is_some_and(|node| node.is_object());
    let payload = if use_nested {
        existing_obj.insert("token".to_string(), Value::Object(token));
        existing_obj
            .entry("auth_method".to_string())
            .or_insert_with(|| Value::String("oauth-personal".to_string()));
        match slot {
            KeyringSlot::Unified => {
                existing_obj.insert("unified".to_string(), Value::Bool(true));
            }
            KeyringSlot::Legacy => {
                existing_obj.remove("unified");
            }
        }
        existing_obj.remove("email");
        existing_obj.remove("id_token");
        if let Some(email) = email.map(str::trim).filter(|value| !value.is_empty()) {
            existing_obj.insert(
                "id_token_email".to_string(),
                Value::String(email.to_string()),
            );
        } else {
            existing_obj.remove("id_token_email");
        }
        Value::Object(existing_obj)
    } else {
        existing_obj.remove("id_token");
        existing_obj.remove("id_token_email");
        existing_obj.remove("unified");
        for (key, value) in token {
            existing_obj.insert(key, value);
        }
        if let Some(email) = email.map(str::trim).filter(|value| !value.is_empty()) {
            existing_obj.insert("email".to_string(), Value::String(email.to_string()));
        } else {
            existing_obj.remove("email");
        }
        Value::Object(existing_obj)
    };

    let mut bytes = serde_json::to_vec_pretty(&payload)
        .map_err(|error| format!("序列化 Antigravity 回退凭据失败：{error}"))?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn parse_keyring_json(raw: &str) -> Option<Value> {
    let raw = raw.trim();
    if let Some(encoded) = raw.strip_prefix("go-keyring-base64:") {
        let bytes = decode_base64(encoded)?;
        serde_json::from_slice(&bytes).ok()
    } else if let Some(encoded) = raw.strip_prefix("go-keyring-encoded:") {
        let bytes = decode_hex_bytes(encoded)?;
        serde_json::from_slice(&bytes).ok()
    } else if raw.starts_with('{') {
        serde_json::from_str(raw).ok()
    } else {
        let bytes = decode_base64(raw)?;
        serde_json::from_slice(&bytes).ok()
    }
}

fn decode_hex_bytes(encoded: &str) -> Option<Vec<u8>> {
    let (pairs, remainder) = encoded.as_bytes().as_chunks::<2>();
    if pairs.is_empty() || !remainder.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(pairs.len());
    for &[hi, lo] in pairs {
        let hi = hex_nibble(hi)?;
        let lo = hex_nibble(lo)?;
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

fn json_string(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_string)
}

/// 读取跨平台系统凭据库里指定槽位的 AGY / `go-keyring` 条目：
/// - macOS：登录钥匙串 `service="gemini"` / `account="antigravity"` 或 `"antigravity-unified"`
/// - Linux：`secret-tool lookup service gemini username <account>`
/// - Windows：Windows Credential Manager `TargetName="gemini:<account>"`
pub(crate) fn system_keychain_password_for(slot: KeyringSlot) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        macos_keychain_password(slot.account())
    }
    #[cfg(target_os = "linux")]
    {
        linux_secret_tool_password(slot.account())
    }
    #[cfg(target_os = "windows")]
    {
        windows_credman_password(slot)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = slot;
        None
    }
}

/// 显式切换 AGY / 2.7+ 账号时更新当前操作系统的凭据库条目（不暴露令牌到进程参数，也不触碰 `state.vscdb`）。
pub(crate) fn write_system_keychain_password_for(
    slot: KeyringSlot,
    blob: &str,
) -> Result<(), String> {
    let blob = validate_keyring_blob(blob)?;
    #[cfg(target_os = "macos")]
    {
        write_macos_keychain_password(slot.account(), blob)
    }
    #[cfg(target_os = "linux")]
    {
        write_linux_secret_tool_password(slot.account(), blob)
    }
    #[cfg(target_os = "windows")]
    {
        write_windows_credman_password(slot, blob)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = (slot, blob);
        Err(
            "当前系统不支持写入 Antigravity 系统凭据；请使用隔离目录账号并点击「启动实例」多开"
                .to_string(),
        )
    }
}

fn validate_keyring_blob(blob: &str) -> Result<&str, String> {
    let blob = blob.trim();
    if !blob.starts_with("go-keyring-base64:")
        || !blob.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=' | b':' | b'-')
        })
    {
        return Err("AGY 钥匙串凭证编码格式无效".to_string());
    }
    Ok(blob)
}

#[cfg(target_os = "macos")]
fn macos_keychain_password(account: &str) -> Option<String> {
    use std::io::Read;
    use std::process::Stdio;

    let mut child = std::process::Command::new("/usr/bin/security")
        .args([
            "find-generic-password",
            "-a",
            account,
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

fn wait_with_timeout(
    child: &mut std::process::Child,
    timeout: Duration,
) -> Result<Option<std::process::ExitStatus>, std::io::Error> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(target_os = "macos")]
fn write_macos_keychain_password(account: &str, blob: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;

    let line = format!("add-generic-password -U -a {account} -s {KEYCHAIN_SERVICE} -w {blob}\n");
    if line.len() > MACOS_SECURITY_LINE_LIMIT {
        return Err("Antigravity 钥匙串凭证超过 macOS 命令行长度上限".to_string());
    }

    let mut child = std::process::Command::new("/usr/bin/security")
        .arg("-i")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("启动钥匙串工具失败：{error}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(line.as_bytes())
            .map_err(|error| format!("写入钥匙串命令失败：{error}"))?;
    }

    match wait_with_timeout(&mut child, KEYCHAIN_TIMEOUT) {
        Ok(Some(status)) if status.success() => Ok(()),
        Ok(Some(_)) => Err("更新 Antigravity 钥匙串失败，请确认登录钥匙串已解锁".to_string()),
        Ok(None) => Err("更新 Antigravity 钥匙串超时，请确认登录钥匙串已解锁".to_string()),
        Err(error) => Err(format!("等待钥匙串工具失败：{error}")),
    }
}

#[cfg(target_os = "linux")]
fn linux_secret_tool_password(account: &str) -> Option<String> {
    use std::io::Read;
    use std::process::Stdio;

    let mut child = std::process::Command::new("secret-tool")
        .args(["lookup", "service", KEYCHAIN_SERVICE, "username", account])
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

#[cfg(target_os = "linux")]
fn write_linux_secret_tool_password(account: &str, blob: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;

    if blob.len() > LINUX_SECRET_TOOL_LIMIT {
        return Err("Antigravity 凭据超过 Linux 密钥环长度上限".to_string());
    }

    let mut child = std::process::Command::new("secret-tool")
        .args([
            "store",
            "--label=gemini",
            "service",
            KEYCHAIN_SERVICE,
            "username",
            account,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| {
            format!(
                "启动 secret-tool 失败（请确认已安装 libsecret-tools 且桌面密钥环可用）：{error}"
            )
        })?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(blob.as_bytes())
            .map_err(|error| format!("写入 secret-tool 失败：{error}"))?;
    }

    match wait_with_timeout(&mut child, KEYCHAIN_TIMEOUT) {
        Ok(Some(status)) if status.success() => Ok(()),
        Ok(Some(_)) => {
            Err("更新 Linux 密钥环失败，请确认 GNOME Keyring / KWallet 已解锁".to_string())
        }
        Ok(None) => Err("更新 Linux 密钥环超时，请确认桌面密钥环已解锁".to_string()),
        Err(error) => Err(format!("等待 secret-tool 失败：{error}")),
    }
}

#[cfg(target_os = "windows")]
const WINDOWS_CRED_READ_SCRIPT_TEMPLATE: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class MabiaoCred {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct CREDENTIAL {
        public uint Flags;
        public uint Type;
        public string TargetName;
        public string Comment;
        public System.Runtime.InteropServices.ComTypes.FILETIME LastWritten;
        public uint CredentialBlobSize;
        public IntPtr CredentialBlob;
        public uint Persist;
        public uint AttributeCount;
        public IntPtr Attributes;
        public string TargetAlias;
        public string UserName;
    }
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    private static extern bool CredRead(string target, uint type, uint flags, out IntPtr credentialPtr);
    [DllImport("advapi32.dll", SetLastError = true)]
    private static extern void CredFree(IntPtr buffer);
    public static string Read(string target) {
        IntPtr ptr;
        if (!CredRead(target, 1, 0, out ptr)) return null;
        try {
            CREDENTIAL cred = (CREDENTIAL)Marshal.PtrToStructure(ptr, typeof(CREDENTIAL));
            if (cred.CredentialBlobSize == 0 || cred.CredentialBlob == IntPtr.Zero) return null;
            byte[] bytes = new byte[cred.CredentialBlobSize];
            Marshal.Copy(cred.CredentialBlob, bytes, 0, (int)cred.CredentialBlobSize);
            string utf8 = Encoding.UTF8.GetString(bytes);
            if (utf8.IndexOf('\0') >= 0) return Encoding.Unicode.GetString(bytes).TrimEnd('\0');
            return utf8;
        } finally {
            CredFree(ptr);
        }
    }
}
"@
$val = [MabiaoCred]::Read('__TARGET__')
if ($null -ne $val) { [Console]::Out.Write($val) }
"#;

#[cfg(target_os = "windows")]
const WINDOWS_CRED_WRITE_SCRIPT_TEMPLATE: &str = r#"
$ErrorActionPreference = 'Stop'
$blob = [Console]::In.ReadToEnd().Trim()
if ([string]::IsNullOrEmpty($blob)) { exit 1 }
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class MabiaoCredWriter {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct CREDENTIAL {
        public uint Flags;
        public uint Type;
        public string TargetName;
        public string Comment;
        public System.Runtime.InteropServices.ComTypes.FILETIME LastWritten;
        public uint CredentialBlobSize;
        public IntPtr CredentialBlob;
        public uint Persist;
        public uint AttributeCount;
        public IntPtr Attributes;
        public string TargetAlias;
        public string UserName;
    }
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    private static extern bool CredWrite(ref CREDENTIAL userCredential, uint flags);
    public static bool Write(string target, string user, string secret) {
        byte[] bytes = Encoding.UTF8.GetBytes(secret);
        IntPtr mem = Marshal.AllocHGlobal(bytes.Length);
        try {
            Marshal.Copy(bytes, 0, mem, bytes.Length);
            CREDENTIAL cred = new CREDENTIAL();
            cred.Type = 1;
            cred.TargetName = target;
            cred.UserName = user;
            cred.CredentialBlobSize = (uint)bytes.Length;
            cred.CredentialBlob = mem;
            cred.Persist = 2;
            return CredWrite(ref cred, 0);
        } finally {
            Marshal.FreeHGlobal(mem);
        }
    }
}
"@
if (-not [MabiaoCredWriter]::Write('__TARGET__', '__USER__', $blob)) { exit 1 }
"#;

#[cfg(target_os = "windows")]
fn windows_credman_password(slot: KeyringSlot) -> Option<String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;

    let script = WINDOWS_CRED_READ_SCRIPT_TEMPLATE.replace("__TARGET__", slot.windows_target());
    let mut child = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(0x0800_0000)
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

#[cfg(target_os = "windows")]
fn write_windows_credman_password(slot: KeyringSlot, blob: &str) -> Result<(), String> {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;

    if blob.len() > WINDOWS_CREDMAN_BLOB_LIMIT {
        return Err("Antigravity 凭据超过 Windows 凭据管理器长度上限".to_string());
    }

    let script = WINDOWS_CRED_WRITE_SCRIPT_TEMPLATE
        .replace("__TARGET__", slot.windows_target())
        .replace("__USER__", slot.account());
    let mut child = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(0x0800_0000)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("启动 Windows 凭据写入工具失败：{error}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(blob.as_bytes())
            .map_err(|error| format!("写入 Windows 凭据失败：{error}"))?;
    }

    match wait_with_timeout(&mut child, KEYCHAIN_TIMEOUT) {
        Ok(Some(status)) if status.success() => Ok(()),
        Ok(Some(_)) => Err("更新 Windows 凭据管理器中的 Antigravity 条目失败".to_string()),
        Ok(None) => Err("更新 Windows 凭据管理器超时".to_string()),
        Err(error) => Err(format!("等待 Windows 凭据写入工具失败：{error}")),
    }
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoogleTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_in: Option<u64>,
}

/// 用给定的令牌地址和客户端换 access token。轮换出来的 refresh token 与有效期一并返回。
/// 调用方决定写不写、写到哪里——这条函数本身不落盘。
pub(crate) fn exchange_refresh_token_via(
    transport: &dyn QuotaTransport,
    token_url: &str,
    refresh_token: &str,
    clients: &[(String, String)],
) -> Result<GoogleTokens, String> {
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
        let response = transport.http(&request).map_err(|error| {
            crate::net::format_network_error("无法连接 Google 令牌接口，请检查网络后重试", &error)
        })?;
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

fn parse_google_tokens(body: &str) -> Option<GoogleTokens> {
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
    let expires_in = value.get("expires_in").and_then(|node| match node {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    });
    Some(GoogleTokens {
        access_token,
        refresh_token,
        expires_in,
    })
}

fn request_summary_at_via(
    transport: &dyn QuotaTransport,
    access_token: &str,
    quota_base: Option<&str>,
    uses_gcp_tos: bool,
    project: Option<&str>,
    now: DateTime<Utc>,
) -> Result<String, SummaryError> {
    let body = match project.map(str::trim).filter(|value| !value.is_empty()) {
        Some(project) => serde_json::json!({ "project": project }).to_string(),
        None => "{}".to_string(),
    };
    if let Some(base) = quota_base.map(str::trim).filter(|value| !value.is_empty()) {
        let default_url = format!("{DAILY_CLOUDCODE_BASE}{SUMMARY_PATH}");
        let url = super::rebase_quota_url(&default_url, Some(base));
        return request_summary_url_via(transport, access_token, &url, &body, now);
    }
    let bases = if uses_gcp_tos {
        GCP_TOS_BASES
    } else {
        CONSUMER_BASES
    };
    let mut last = SummaryError::Other("无法连接 Antigravity 限额接口，请检查网络后重试".into());
    for base in bases {
        let url = format!("{base}{SUMMARY_PATH}");
        match request_summary_url_via(transport, access_token, &url, &body, now) {
            Ok(raw) => return Ok(raw),
            Err(SummaryError::Unauthorized) => return Err(SummaryError::Unauthorized),
            Err(SummaryError::Terminal(msg)) => return Err(SummaryError::Terminal(msg)),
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
    now: DateTime<Utc>,
) -> Result<String, SummaryError> {
    let request = HttpRequest::post_text(url, body, TIMEOUT)
        .header("Authorization", format!("Bearer {access_token}"))
        .header("User-Agent", USER_AGENT)
        .header("Content-Type", "application/json");
    let response = transport.http(&request).map_err(|error| {
        SummaryError::Other(crate::net::format_network_error(
            "无法连接 Antigravity 限额接口，请检查网络后重试",
            &error,
        ))
    })?;
    match response.status {
        200..=299 => response
            .body_string()
            .map_err(|e| SummaryError::Other(format!("读取 Antigravity 限额响应失败：{e}"))),
        401 => Err(SummaryError::Unauthorized),
        403 => {
            let raw = response.body_string_lossy();
            let (terminal, message) = classify_forbidden_error(&raw);
            if terminal {
                Err(SummaryError::Terminal(message))
            } else {
                Err(SummaryError::Other(message))
            }
        }
        429 => Err(SummaryError::Terminal(super::backoff::format_rate_limited(
            "Antigravity 限额接口被限流，稍后会自动重试",
            response.header("retry-after"),
            now,
        ))),
        code => Err(SummaryError::Other(format!(
            "拉取 Antigravity 限额失败：HTTP {code}"
        ))),
    }
}

/// 区分 403 账号受限/需验证/地区不支持与 401 令牌过期，避免把 403 误当登录失效并白跑 refresh。
pub(crate) fn classify_forbidden_error(body: &str) -> (bool, String) {
    let parsed = serde_json::from_str::<Value>(body).ok();
    let err_node = parsed
        .as_ref()
        .and_then(|value| value.get("error"))
        .or(parsed.as_ref());
    let message = err_node
        .and_then(|node| json_string(node, "message"))
        .unwrap_or_default();
    let details = err_node
        .and_then(|node| node.get("details"))
        .and_then(Value::as_array);
    let reason = details
        .and_then(|items| items.iter().find_map(|item| json_string(item, "reason")))
        .unwrap_or_default();
    let validation_url = details.and_then(|items| {
        items.iter().find_map(|item| {
            let meta = item.get("metadata")?;
            json_string(meta, "validation_url")
                .or_else(|| json_string(meta, "validationUrl"))
                .filter(|url| url.starts_with("https://"))
        })
    });
    let combined = format!("{reason} {message} {body}").to_ascii_uppercase();

    if combined.contains("VALIDATION_REQUIRED")
        || combined.contains("VERIFY YOUR ACCOUNT")
        || validation_url.is_some()
    {
        let text = match validation_url {
            Some(url) => format!("Antigravity 账号需要完成验证后才能查看额度：{url}"),
            None => "Antigravity 账号需要完成验证后才能查看额度，请先在 Antigravity 客户端完成验证"
                .to_string(),
        };
        return (true, text);
    }
    if combined.contains("TOS_VIOLATION")
        || combined.contains("TERMS_OF_SERVICE")
        || combined.contains("ACCOUNT_DISABLED")
        || combined.contains("SUSPENDED")
    {
        return (
            true,
            "Antigravity 账号受限或已停用（服务条款限制），无法拉取额度".to_string(),
        );
    }
    if combined.contains("LOCATION_NOT_SUPPORTED")
        || combined.contains("REGION_NOT_SUPPORTED")
        || combined.contains("COUNTRY_NOT_SUPPORTED")
        || combined.contains("NOT_ELIGIBLE")
        || combined.contains("INELIGIBLE")
    {
        return (
            true,
            "当前账号或所在地区不支持 Antigravity 额度服务".to_string(),
        );
    }
    if combined.contains("NO VALID LICENSE")
        || combined.contains("SUBSCRIPTION_REQUIRED")
        || combined.contains("LICENSE")
    {
        return (
            false,
            "Antigravity 账号暂无可用订阅或授权（HTTP 403）".to_string(),
        );
    }
    let clean_msg = message.trim();
    if !clean_msg.is_empty() && clean_msg.chars().count() <= 120 {
        return (
            false,
            format!("Antigravity 拒绝访问（HTTP 403：{clean_msg}）"),
        );
    }
    (
        false,
        "Antigravity 拒绝访问（HTTP 403），请确认账号权限或重新登录".to_string(),
    )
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
