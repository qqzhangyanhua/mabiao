use std::sync::{Arc, Mutex};

use chrono::{TimeZone, Utc};

use crate::official_quota::{
    antigravity, HttpBody, HttpRequest, HttpResponse, QuotaEnv, QuotaPaths, QuotaTransport,
};
use crate::scan_paths::ScanEnv;

/// 真机响应的形状：两个模型组，各有 weekly + 5h 两个桶。
const LIVE_SHAPE: &str = r#"{
    "groups": [
        {
            "displayName": "Gemini Models",
            "description": "Models within this group: Gemini Flash, Gemini Pro",
            "buckets": [
                { "bucketId": "gemini-weekly", "window": "weekly", "remainingFraction": 0.9995217,
                  "resetTime": "2026-08-28T16:21:14Z", "displayName": "Weekly Limit Remaining" },
                { "bucketId": "gemini-5h", "window": "5h", "remainingFraction": 0.99713,
                  "resetTime": "2026-08-21T21:21:14Z", "displayName": "Five Hour Limit Remaining" }
            ]
        },
        {
            "displayName": "Claude and GPT models",
            "buckets": [
                { "bucketId": "3p-weekly", "window": "weekly", "remainingFraction": 1,
                  "resetTime": "2026-08-28T17:15:00Z" }
            ]
        }
    ]
}"#;

/// 真机抓包：Google AI Pro 账号，`currentTier` 仍停在 `free-tier`（Code Assist 自己
/// 的 GCP 项目档位），实际生效的 Pro 订阅在 `paidTier`。字段做了脱敏（去掉邮箱/项目名），
/// 结构原样保留。
const LIVE_PRO_ACCOUNT_CODE_ASSIST: &str = r#"{
    "currentTier": {
        "id": "free-tier",
        "name": "Antigravity",
        "upgradeSubscriptionUri": "https://codeassist.google.com/upgrade?referrer=cli",
        "upgradeSubscriptionType": "GDP_HELIUM"
    },
    "allowedTiers": [
        { "id": "free-tier", "name": "Antigravity", "isDefault": true },
        { "id": "standard-tier", "name": "Antigravity", "usesGcpTos": true }
    ],
    "cloudaicompanionProject": "redacted-project",
    "gcpManaged": false,
    "paidTier": {
        "id": "g1-pro-tier",
        "name": "Google AI Pro",
        "description": "Google AI Pro",
        "upgradeSubscriptionUri": "https://accounts.google.com/AccountChooser?continue=https://antigravity.google/g1-upgrade",
        "upgradeSubscriptionText": "You can upgrade to a Google AI Ultra plan to receive higher rate limits.",
        "availableCredits": [
            { "creditType": "GOOGLE_ONE_AI", "minimumCreditAmountForUsage": "50" }
        ]
    }
}"#;

#[test]
fn antigravity_code_assist_reads_current_tier_name() {
    // 真机：free-tier / standard-tier 的 name 都是产品名 "Antigravity"，档次只在 id。
    // Google AI Pro 账号：currentTier 停在 free-tier（Code Assist 自己的 GCP 项目档
    // 位，跟消费者订阅无关），paidTier 才是真正生效的订阅档，必须优先取它。
    assert_eq!(
        antigravity::parse_code_assist_tier(LIVE_PRO_ACCOUNT_CODE_ASSIST).as_deref(),
        Some("Pro")
    );
    assert_eq!(
        antigravity::parse_code_assist_tier(
            r#"{"currentTier":{"id":"standard-tier","name":"Antigravity"}}"#
        )
        .as_deref(),
        Some("Standard")
    );
    assert_eq!(
        antigravity::parse_code_assist_tier(r#"{"currentTier":{"id":"g1-pro-tier"}}"#).as_deref(),
        Some("Pro")
    );
    assert_eq!(
        antigravity::parse_code_assist_tier(r#"{"paidTier":{"id":"standard-tier"}}"#).as_deref(),
        Some("Standard")
    );
    // 没有 paidTier 才真的是免费账号，落回 currentTier。
    assert_eq!(
        antigravity::parse_code_assist_tier(r#"{"response":{"currentTier":{"id":"free-tier"}}}"#)
            .as_deref(),
        Some("Free")
    );
    assert_eq!(
        antigravity::parse_code_assist_tier(r#"{"plan_tier":"Pro"}"#).as_deref(),
        Some("Pro")
    );
    assert_eq!(
        antigravity::parse_code_assist_tier(r#"{"planType":"enterprise"}"#).as_deref(),
        Some("Enterprise")
    );
    assert!(antigravity::parse_code_assist_tier(r#"{"ok":true}"#).is_none());
}

#[test]
fn antigravity_quota_converts_remaining_fraction_to_used_percent() {
    let windows = antigravity::parse_quota_summary(LIVE_SHAPE).unwrap();
    let kinds: Vec<&str> = windows.iter().map(|w| w.kind.as_str()).collect();
    assert_eq!(kinds, ["gemini_weekly", "gemini_5h", "3p_weekly"]);

    // 接口给的是「剩余」，展示的是「已用」，必须取反。
    assert!((windows[0].used_percent.unwrap() - 0.04783).abs() < 1e-6);
    assert!((windows[1].used_percent.unwrap() - 0.287).abs() < 1e-6);
    assert_eq!(windows[2].used_percent, Some(0.0));
    assert_eq!(
        windows[0].resets_at.as_deref(),
        Some("2026-08-28T16:21:14Z")
    );
}

#[test]
fn antigravity_quota_labels_by_window_not_by_remaining_wording() {
    let windows = antigravity::parse_quota_summary(LIVE_SHAPE).unwrap();
    // 官方 displayName 是「Weekly Limit Remaining」，照抄会和已用口径读反。
    assert_eq!(windows[0].label, "Gemini · 周");
    assert_eq!(windows[1].label, "Gemini · 5h");
    assert_eq!(windows[2].label, "Claude and GPT models 周");
}

#[test]
fn antigravity_model_quota_folds_gemini_into_five_hour_and_week() {
    let now = at_utc("2026-12-01T16:00:00Z");
    let raw = r#"{
        "buckets": [
            {"modelId":"claude-opus-5-5-high","tokenType":"WTUS","remainingFraction":1,"resetTime":"2026-12-01T21:00:00Z"},
            {"modelId":"gemini-3-flash","tokenType":"WTUS","remainingFraction":0.6,"resetTime":"2026-12-01T20:00:00Z"},
            {"modelId":"gemini-2.5-flash","tokenType":"WTUS","remainingFraction":0.4,"resetTime":"2026-12-01T20:00:00Z"},
            {"modelId":"gemini-3-pro","tokenType":"WTUS","remainingFraction":0.2,"resetTime":"2026-12-08T16:00:00Z"},
            {"modelId":"tab_flash_lite_preview","tokenType":"WTUS","remainingFraction":1}
        ]
    }"#;
    let windows = antigravity::parse_model_quota(raw, now);
    assert_eq!(
        windows
            .iter()
            .map(|window| window.label.as_str())
            .collect::<Vec<_>>(),
        ["Gemini · 周", "Gemini · 5h"]
    );
    assert_eq!(windows[0].kind, "gemini_weekly");
    assert!((windows[0].used_percent.unwrap() - 80.0).abs() < 1e-6);
    assert_eq!(
        windows[0].resets_at.as_deref(),
        Some("2026-12-08T16:00:00Z")
    );
    assert_eq!(windows[1].kind, "gemini_5h");
    assert!((windows[1].used_percent.unwrap() - 60.0).abs() < 1e-6);
}

#[test]
fn antigravity_model_quota_fills_gemini_when_summary_has_only_claude() {
    let transport = Arc::new(MockAntigravityTransport {
        keychain: None,
        oauth_clients: Vec::new(),
        requests: Mutex::new(Vec::new()),
        handler: Box::new(|req| {
            if req.url.contains("loadCodeAssist") {
                return Ok(json_response(200, LIVE_PRO_ACCOUNT_CODE_ASSIST));
            }
            if req.url.contains("retrieveUserQuotaSummary") {
                return Ok(json_response(
                    200,
                    r#"{"groups":[{"displayName":"Claude and GPT models","buckets":[
                        {"bucketId":"3p-weekly","window":"weekly","remainingFraction":0.5,"resetTime":"2026-12-06T00:00:00Z"},
                        {"bucketId":"3p-5h","window":"5h","remainingFraction":0.9,"resetTime":"2026-11-29T13:30:00Z"}
                    ]}]}"#,
                ));
            }
            if req.url == "https://daily-cloudcode-pa.googleapis.com/v1internal:retrieveUserQuota" {
                return Ok(json_response(
                    200,
                    r#"{"buckets":[
                        {"modelId":"claude-opus-5-5","remainingFraction":0,"resetTime":"2026-11-29T12:00:00Z"},
                        {"modelId":"gemini-3-flash","remainingFraction":0.4,"resetTime":"2026-11-29T12:00:00Z"},
                        {"modelId":"gemini-3-pro","remainingFraction":0.2,"resetTime":"2026-12-06T08:30:00Z"}
                    ]}"#,
                ));
            }
            Err(format!("unexpected url: {}", req.url))
        }),
    });
    let (_dir, env) = test_env(transport.clone());

    let snapshot = antigravity::fetch_with_access_token_in(&env, "ya29.consumer-live").unwrap();
    assert_eq!(snapshot.plan.as_deref(), Some("Pro"));
    assert_eq!(
        snapshot
            .windows
            .iter()
            .map(|window| window.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Gemini · 周",
            "Gemini · 5h",
            "Claude and GPT models 周",
            "Claude and GPT models 5 小时",
        ]
    );
    assert!((snapshot.windows[0].used_percent.unwrap() - 80.0).abs() < 1e-6);
    assert!((snapshot.windows[1].used_percent.unwrap() - 60.0).abs() < 1e-6);

    let requests = transport.requests.lock().unwrap();
    let model = requests
        .iter()
        .find(|req| req.url.contains("retrieveUserQuota") && !req.url.contains("Summary"))
        .unwrap();
    assert_eq!(
        model.url,
        "https://daily-cloudcode-pa.googleapis.com/v1internal:retrieveUserQuota"
    );
    assert_eq!(
        model.body,
        HttpBody::Text(r#"{"project":"redacted-project"}"#.to_string())
    );
    assert!(requests
        .iter()
        .all(|req| { !req.url.starts_with("https://cloudcode-pa.googleapis.com/") }));
}

#[test]
fn antigravity_model_quota_failure_keeps_claude_windows() {
    let transport = Arc::new(MockAntigravityTransport {
        keychain: None,
        oauth_clients: Vec::new(),
        requests: Mutex::new(Vec::new()),
        handler: Box::new(|req| {
            if req.url.contains("loadCodeAssist") {
                return Ok(json_response(200, LIVE_PRO_ACCOUNT_CODE_ASSIST));
            }
            if req.url.contains("retrieveUserQuotaSummary") {
                return Ok(json_response(
                    200,
                    r#"{"groups":[{"displayName":"Claude and GPT models","buckets":[
                        {"bucketId":"3p-5h","window":"5h","remainingFraction":0.9,"resetTime":"2026-11-29T13:30:00Z"}
                    ]}]}"#,
                ));
            }
            Err("model quota down".to_string())
        }),
    });
    let (_dir, env) = test_env(transport);

    let snapshot = antigravity::fetch_with_access_token_in(&env, "ya29.consumer-live").unwrap();
    assert_eq!(
        snapshot
            .windows
            .iter()
            .map(|window| window.label.as_str())
            .collect::<Vec<_>>(),
        ["Claude and GPT models 5 小时"]
    );
}

fn at_utc(raw: &str) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339(raw)
        .unwrap()
        .with_timezone(&chrono::Utc)
}

#[test]
fn antigravity_quota_skips_bad_buckets_and_reports_structure_change() {
    assert!(antigravity::parse_quota_summary("not json").is_err());
    assert!(antigravity::parse_quota_summary(r#"{"ok":true}"#).is_err());
    assert!(antigravity::parse_quota_summary(r#"{"groups":[]}"#).is_err());

    // 缺 remainingFraction、缺 bucketId 或 disabled=true 的桶跳过，不当成 0%。
    let partial = r#"{"groups":[{"displayName":"G","buckets":[
        {"bucketId":"a","window":"weekly"},
        {"window":"5h","remainingFraction":0.5},
        {"bucketId":"off","window":"weekly","remainingFraction":0.5,"disabled":true},
        {"bucketId":"good","window":"5h","remainingFraction":0.25}
    ]}]}"#;
    let windows = antigravity::parse_quota_summary(partial).unwrap();
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].kind, "good");
    assert_eq!(windows[0].used_percent, Some(75.0));
}

#[test]
fn antigravity_code_assist_detects_gcp_tos_vs_consumer() {
    // Google AI Pro 消费级账号：allowedTiers 里虽有 standard-tier(usesGcpTos=true)，
    // 但生效的 paidTier 不是 GCP ToS，必须走 daily-cloudcode-pa。
    assert!(!antigravity::parse_code_assist_uses_gcp_tos(
        LIVE_PRO_ACCOUNT_CODE_ASSIST
    ));
    assert!(!antigravity::parse_code_assist_uses_gcp_tos(
        r#"{"currentTier":{"id":"free-tier","name":"Antigravity"}}"#
    ));
    assert!(!antigravity::parse_code_assist_uses_gcp_tos(
        r#"{"paidTier":{"id":"g1-ultra-tier","usesGcpTos":false},"currentTier":{"id":"standard-tier","usesGcpTos":true}}"#
    ));
    assert!(antigravity::parse_code_assist_uses_gcp_tos(
        r#"{"paidTier":{"id":"standard-tier","usesGcpTos":true}}"#
    ));
    assert!(antigravity::parse_code_assist_uses_gcp_tos(
        r#"{"paidTier":null,"currentTier":{"id":"standard-tier","usesGcpTos":true}}"#
    ));
    assert!(antigravity::parse_code_assist_uses_gcp_tos(
        r#"{"response":{"current_tier":{"id":"standard-tier","uses_gcp_tos":true}}}"#
    ));
}

type HttpHandler = Box<dyn Fn(&HttpRequest) -> Result<HttpResponse, String> + Send + Sync>;

struct MockAntigravityTransport {
    keychain: Option<String>,
    oauth_clients: Vec<(String, String)>,
    requests: Mutex<Vec<HttpRequest>>,
    handler: HttpHandler,
}

impl QuotaTransport for MockAntigravityTransport {
    fn http(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        self.requests.lock().unwrap().push(request.clone());
        (self.handler)(request)
    }

    fn antigravity_keychain_blob(&self) -> Option<String> {
        self.keychain.clone()
    }

    fn antigravity_oauth_clients(&self) -> Result<Vec<(String, String)>, String> {
        if self.oauth_clients.is_empty() {
            Err("missing stub oauth clients".to_string())
        } else {
            Ok(self.oauth_clients.clone())
        }
    }
}

fn json_response(status: u16, body: &str) -> HttpResponse {
    HttpResponse {
        status,
        headers: Vec::new(),
        body: body.as_bytes().to_vec(),
    }
}

fn test_env(transport: Arc<MockAntigravityTransport>) -> (tempfile::TempDir, QuotaEnv) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let app_data = dir.path().join("app_data");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&app_data).unwrap();
    let now = Utc.with_ymd_and_hms(2026, 11, 29, 8, 30, 0).unwrap();
    let env = QuotaEnv::isolated(ScanEnv::new(&home), QuotaPaths::in_dir(&app_data), now)
        .with_transport(transport);
    (dir, env)
}

#[test]
fn antigravity_consumer_fetch_routes_summary_to_daily_cloudcode_with_project() {
    let keychain = r#"{"token":{"access_token":"ya29.consumer-live","refresh_token":"1//r"},"auth_method":"consumer"}"#.to_string();
    let transport = Arc::new(MockAntigravityTransport {
        keychain: Some(keychain),
        oauth_clients: Vec::new(),
        requests: Mutex::new(Vec::new()),
        handler: Box::new(|req| {
            if req.url.contains("loadCodeAssist") {
                return Ok(json_response(200, LIVE_PRO_ACCOUNT_CODE_ASSIST));
            }
            if req.url.starts_with(
                "https://daily-cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary",
            ) {
                return Ok(json_response(
                    200,
                    r#"{"groups":[{"displayName":"Gemini Models","buckets":[
                        {"bucketId":"gemini-5h","window":"5h","remainingFraction":0.85,"resetTime":"2026-11-29T13:17:32Z"}
                    ]}]}"#,
                ));
            }
            // prod 端点对消费级账号也会返回 200 和全 0%（remainingFraction: 1），不得命它。
            if req.url.starts_with(
                "https://cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary",
            ) {
                return Ok(json_response(
                    200,
                    r#"{"groups":[{"displayName":"Gemini Models","buckets":[
                        {"bucketId":"gemini-5h","window":"5h","remainingFraction":1.0,"resetTime":"2026-11-29T13:30:00Z"}
                    ]}]}"#,
                ));
            }
            Err(format!("unexpected url: {}", req.url))
        }),
    });
    let (_dir, env) = test_env(transport.clone());

    let builtin = antigravity::fetch_rate_limits_in(&env).unwrap();
    assert_eq!(builtin.plan.as_deref(), Some("Pro"));
    assert!((builtin.windows[0].used_percent.unwrap() - 15.0).abs() < 1e-6);
    assert_eq!(
        builtin.windows[0].resets_at.as_deref(),
        Some("2026-11-29T13:17:32Z")
    );

    let managed = antigravity::fetch_with_access_token_in(&env, "ya29.consumer-live").unwrap();
    assert_eq!(managed.plan.as_deref(), Some("Pro"));
    assert!((managed.windows[0].used_percent.unwrap() - 15.0).abs() < 1e-6);

    let requests = transport.requests.lock().unwrap();
    let summaries: Vec<&HttpRequest> = requests
        .iter()
        .filter(|req| req.url.contains("retrieveUserQuotaSummary"))
        .collect();
    assert_eq!(summaries.len(), 2);
    for req in summaries {
        assert!(
            req.url
                .starts_with("https://daily-cloudcode-pa.googleapis.com/"),
            "消费级账号应打 daily-cloudcode-pa，实际：{}",
            req.url
        );
        assert_eq!(
            req.body,
            HttpBody::Text(r#"{"project":"redacted-project"}"#.to_string())
        );
        let ua = req
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
            .map(|(_, v)| v.as_str())
            .unwrap_or("");
        assert!(
            ua.to_ascii_lowercase().contains("antigravity/")
                && ua.contains("aidev_client")
                && ua.contains("cl="),
            "User-Agent 必须同时包含 antigravity/、aidev_client 和 cl=，否则服务端裁掉 Gemini 周额度：{ua}"
        );
    }
}

#[test]
fn antigravity_gcp_tos_fetch_routes_summary_to_prod_cloudcode() {
    let keychain = r#"{"token":{"access_token":"ya29.gcp-live"}}"#.to_string();
    let transport = Arc::new(MockAntigravityTransport {
        keychain: Some(keychain),
        oauth_clients: Vec::new(),
        requests: Mutex::new(Vec::new()),
        handler: Box::new(|req| {
            if req
                .url
                .starts_with("https://daily-cloudcode-pa.googleapis.com/v1internal:loadCodeAssist")
            {
                return Ok(json_response(403, "gcp-only"));
            }
            if req
                .url
                .starts_with("https://cloudcode-pa.googleapis.com/v1internal:loadCodeAssist")
            {
                return Ok(json_response(
                    200,
                    r#"{"paidTier":{"id":"standard-tier","name":"Antigravity","usesGcpTos":true},"cloudaicompanionProject":"corp-proj"}"#,
                ));
            }
            if req.url.starts_with(
                "https://cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary",
            ) {
                return Ok(json_response(
                    200,
                    r#"{"groups":[{"displayName":"Gemini Models","buckets":[
                        {"bucketId":"gemini-weekly","window":"weekly","remainingFraction":0.6,"resetTime":"2026-12-06T00:00:00Z"}
                    ]}]}"#,
                ));
            }
            Err(format!("unexpected url: {}", req.url))
        }),
    });
    let (_dir, env) = test_env(transport.clone());

    let snapshot = antigravity::fetch_rate_limits_in(&env).unwrap();
    assert_eq!(snapshot.plan.as_deref(), Some("Standard"));
    assert!((snapshot.windows[0].used_percent.unwrap() - 40.0).abs() < 1e-6);

    let requests = transport.requests.lock().unwrap();
    let summary = requests
        .iter()
        .find(|req| req.url.contains("retrieveUserQuotaSummary"))
        .unwrap();
    assert!(summary
        .url
        .starts_with("https://cloudcode-pa.googleapis.com/"));
    assert_eq!(
        summary.body,
        HttpBody::Text(r#"{"project":"corp-proj"}"#.to_string())
    );
}

#[test]
fn antigravity_401_on_load_code_assist_triggers_refresh_before_summary() {
    let keychain =
        r#"{"token":{"access_token":"ya29.expired","refresh_token":"1//refresh-ok"}}"#.to_string();
    let transport = Arc::new(MockAntigravityTransport {
        keychain: Some(keychain),
        oauth_clients: vec![("stub-client-id".into(), "stub-client-secret".into())],
        requests: Mutex::new(Vec::new()),
        handler: Box::new(|req| {
            if req.url == antigravity::TOKEN_URL {
                return Ok(json_response(200, r#"{"access_token":"ya29.fresh"}"#));
            }
            let auth = req
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
                .map(|(_, v)| v.as_str());
            if auth == Some("Bearer ya29.expired") {
                return Ok(json_response(401, "expired"));
            }
            if req.url.contains("loadCodeAssist") {
                return Ok(json_response(200, LIVE_PRO_ACCOUNT_CODE_ASSIST));
            }
            if req.url.starts_with(
                "https://daily-cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary",
            ) {
                return Ok(json_response(
                    200,
                    r#"{"groups":[{"displayName":"Gemini Models","buckets":[
                        {"bucketId":"gemini-5h","window":"5h","remainingFraction":0.7,"resetTime":"2026-11-29T13:17:32Z"}
                    ]}]}"#,
                ));
            }
            Err(format!("unexpected url: {}", req.url))
        }),
    });
    let (_dir, env) = test_env(transport.clone());

    let snapshot = antigravity::fetch_rate_limits_in(&env).unwrap();
    assert_eq!(snapshot.plan.as_deref(), Some("Pro"));
    assert!((snapshot.windows[0].used_percent.unwrap() - 30.0).abs() < 1e-6);

    let requests = transport.requests.lock().unwrap();
    assert!(requests.iter().any(|req| req.url == antigravity::TOKEN_URL));
    assert!(requests
        .iter()
        .filter(|req| req.url.contains("retrieveUserQuotaSummary"))
        .all(|req| req
            .headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("authorization") && v == "Bearer ya29.fresh")));
}

#[test]
fn antigravity_refresh_token_comes_from_nested_protobuf() {
    use base64::Engine;
    let engine = base64::engine::general_purpose::STANDARD;

    fn field2(bytes: &[u8]) -> Vec<u8> {
        let mut out = vec![0x0a];
        let mut len = bytes.len();
        while len >= 0x80 {
            out.push((len as u8) | 0x80);
            len >>= 7;
        }
        out.push(len as u8);
        out.extend_from_slice(bytes);
        out
    }

    let refresh = "1//06fXXAV0iAfMbCgYIARAAGAYSNwF-L9IrGUwE3Z7N2TE";
    // 内层 protobuf：access token、"Bearer"、refresh token 三个字符串字段。
    let mut inner = field2(b"ya29.a0AT3oNZ8z7pqAZ0ZHvEq6pExJXbks8XH2Hp4GMijbMPjr3");
    inner.extend(field2(b"Bearer"));
    inner.extend(field2(refresh.as_bytes()));
    // 外层把内层的 base64 文本再包一层 protobuf。
    let outer = field2(engine.encode(&inner).as_bytes());

    assert_eq!(
        antigravity::extract_refresh_token(&engine.encode(&outer)).as_deref(),
        Some(refresh)
    );
    assert_eq!(antigravity::extract_refresh_token("not base64!!"), None);
    assert_eq!(
        antigravity::extract_refresh_token(&engine.encode(field2(b"nothing useful here at all"))),
        None
    );
}

#[test]
fn antigravity_credentials_absent_when_state_db_missing() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        antigravity::read_local_tokens_at(dir.path()).unwrap(),
        antigravity::LocalTokens::default()
    );
}

#[test]
fn antigravity_oauth_clients_come_from_the_local_install() {
    // main.js 里 id 和 secret 各有多个，配对关系看不出来，所以全组合都要留。
    //
    // 用的是编造的占位值——Antigravity 的真实凭证不该进本仓库，运行时从本机安装里取。
    // 但 GitHub 的 secret scanning 只认形状不认真假，写成完整字面量会拦下推送，
    // 所以在这里拼出来。这两个片段正是解析器要识别的特征。
    let id_suffix = ".apps.googleusercontent.com";
    let secret_prefix = "GOCSPX-";
    let source = format!(
        r#"...oauthConfig={{clientId:"111111111111-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa{id_suffix}",
        clientSecret:"{secret_prefix}AAAAAAAAAAAAAAAAAAAAAAAAAAAA"}},alt={{clientId:"222222222222-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb{id_suffix}",
        clientSecret:"{secret_prefix}BBBBBBBBBBBBBBBBBBBBBBBBBBBB"}}..."#
    );
    let pairs = antigravity::parse_oauth_clients(&source);
    assert_eq!(pairs.len(), 4);
    assert!(pairs
        .iter()
        .all(|(id, secret)| id.ends_with(id_suffix) && secret.starts_with(secret_prefix)));
    assert!(pairs.iter().any(|(id, _)| id.starts_with("111111111111-")));
    assert!(pairs.iter().any(|(id, _)| id.starts_with("222222222222-")));

    assert!(antigravity::parse_oauth_clients("no credentials in here").is_empty());
}

#[test]
fn antigravity_oauth_clients_can_be_scanned_from_binary_blob() {
    let id_suffix = ".apps.googleusercontent.com";
    let secret_prefix = "GOCSPX-";
    let id = format!("111111111111-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa{id_suffix}");
    let secret = format!("{secret_prefix}AAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    let mut blob = vec![0u8, 1, 2, 255];
    blob.extend_from_slice(id.as_bytes());
    blob.push(0);
    blob.extend_from_slice(secret.as_bytes());
    blob.extend_from_slice(&[0, 9, 10]);

    let pairs = antigravity::parse_oauth_clients_bytes(&blob);
    assert_eq!(pairs, vec![(id, secret)]);

    // 模拟 Go language_server 二进制里 .rodata 紧贴打包（前后均无 NUL，紧接其它 ASCII 词）。
    let packed_id = format!("1071006060591-tmhssin2h21lcre235vtolojh4g403ep{id_suffix}");
    let packed_secret = format!("{secret_prefix}ABCDEFGHIJKLMNOPQRSTUVWXYZ01");
    let mut go_rodata = Vec::new();
    go_rodata.extend_from_slice(b"runtime");
    go_rodata.extend_from_slice(packed_id.as_bytes());
    go_rodata.extend_from_slice(b"nextStringLiteral");
    go_rodata.extend_from_slice(b"horize");
    go_rodata.extend_from_slice(packed_secret.as_bytes());
    go_rodata.extend_from_slice(b"https://cloudcode-pa.googleapis.com");

    let packed_pairs = antigravity::parse_oauth_clients_bytes(&go_rodata);
    assert_eq!(packed_pairs, vec![(packed_id, packed_secret)]);
}

#[test]
fn antigravity_keyring_blob_reads_go_keyring_json() {
    use base64::Engine;
    let json = r#"{"token":{"access_token":"ya29.example","refresh_token":"1//example","token_type":"Bearer"},"auth_method":"consumer","id_token_email":"agy@example.com"}"#;
    let encoded = format!(
        "go-keyring-base64:{}",
        base64::engine::general_purpose::STANDARD.encode(json.as_bytes())
    );
    let tokens = antigravity::parse_keyring_blob(&encoded).unwrap();
    assert_eq!(tokens.access_token.as_deref(), Some("ya29.example"));
    assert_eq!(tokens.refresh_token.as_deref(), Some("1//example"));
    assert_eq!(tokens.email.as_deref(), Some("agy@example.com"));

    // 编码回写后可无损再解出，并保留 auth_method。
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 5, 0, 0).unwrap();
    let reencoded = antigravity::encode_keyring_blob(
        Some(&encoded),
        "ya29.next",
        Some("1//next"),
        Some("next@example.com"),
        None,
        now,
    )
    .unwrap();
    assert!(reencoded.starts_with("go-keyring-base64:"));
    let round_trip = antigravity::parse_keyring_blob(&reencoded).unwrap();
    assert_eq!(round_trip.access_token.as_deref(), Some("ya29.next"));
    assert_eq!(round_trip.refresh_token.as_deref(), Some("1//next"));
    assert_eq!(round_trip.email.as_deref(), Some("next@example.com"));

    assert_eq!(
        antigravity::parse_keyring_blob(json)
            .unwrap()
            .access_token
            .as_deref(),
        Some("ya29.example")
    );
    let hex_encoded: String = json
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        antigravity::parse_keyring_blob(&format!("go-keyring-encoded:{hex_encoded}"))
            .unwrap()
            .access_token
            .as_deref(),
        Some("ya29.example")
    );
    assert_eq!(antigravity::parse_keyring_blob("not-a-token"), None);
}

#[test]
fn antigravity_looks_at_both_macos_client_data_dirs() {
    assert_eq!(antigravity::APP_DIRS, ["Antigravity", "Antigravity IDE"]);
}

#[test]
fn antigravity_macos_prefers_current_app_over_legacy_ide() {
    let files = antigravity::oauth_source_files();
    let server = std::path::PathBuf::from(
        "/Applications/Antigravity.app/Contents/Resources/bin/language_server",
    );
    let ide = std::path::PathBuf::from(
        "/Applications/Antigravity IDE.app/Contents/Resources/app/out/main.js",
    );
    if server.is_file() && ide.is_file() {
        let server_at = files.iter().position(|path| path == &server);
        let ide_at = files.iter().position(|path| path == &ide);
        assert!(
            server_at.is_some() && ide_at.is_some() && server_at < ide_at,
            "当前 Antigravity.app 的 language_server 应先于旧 IDE：{files:?}"
        );
    }
}

#[test]
#[ignore = "需要本机已登录 Antigravity，且会请求 Google"]
fn antigravity_live_fetch_rate_limits() {
    let snapshot = antigravity::fetch_rate_limits().expect("本机 Antigravity 额度拉取失败");
    assert!(!snapshot.windows.is_empty());
    assert!(
        snapshot
            .windows
            .iter()
            .any(|window| window.kind == "gemini_weekly"),
        "实机 Antigravity 额度应包含 gemini_weekly：{:?}",
        snapshot.windows
    );
    if let Some(plan) = &snapshot.plan {
        assert_ne!(plan, "Antigravity", "档次不该是产品名");
    }
}

/// 诊断用：打印 `loadCodeAssist` 原始 JSON，核对 Pro/Ultra 账号的套餐档位到底放在哪个字段。
/// 只有 tier 元数据，没有 token，贴出来排查是安全的。
#[test]
#[ignore = "需要本机已登录 Antigravity，且会请求 Google；用于核对套餐档位字段"]
fn antigravity_debug_dump_plan_fields() {
    let raw = antigravity::debug_fetch_code_assist_raw().expect("拉取 loadCodeAssist 原始响应失败");
    println!("loadCodeAssist raw = {raw}");
    println!(
        "parsed plan = {:?}",
        antigravity::parse_code_assist_tier(&raw)
    );
}

#[test]
fn antigravity_local_install_yields_oauth_clients_when_present() {
    let files = antigravity::oauth_source_files();
    if files.is_empty() {
        return;
    }
    let found = files.iter().find_map(|path| {
        let bytes = std::fs::read(path).ok()?;
        let clients = antigravity::parse_oauth_clients_bytes(&bytes);
        (!clients.is_empty()).then_some(clients)
    });
    let clients = found
        .unwrap_or_else(|| panic!("本机有 Antigravity 安装文件但扫不到 OAuth 客户端：{files:?}"));
    assert!(clients.iter().all(|(id, secret)| {
        id.ends_with(".apps.googleusercontent.com") && secret.starts_with("GOCSPX-")
    }));
}

#[test]
fn antigravity_403_validation_tos_and_region_do_not_trigger_token_refresh() {
    let cases = [
        (
            r#"{"error":{"code":403,"message":"Account verification required","details":[{"reason":"VALIDATION_REQUIRED","metadata":{"validation_url":"https://accounts.google.com/verify"}}]}}"#,
            "需要完成验证",
            Some("https://accounts.google.com/verify"),
        ),
        (
            r#"{"error":{"code":403,"message":"User suspended","details":[{"reason":"TOS_VIOLATION"}]}}"#,
            "账号受限",
            None,
        ),
        (
            r#"{"error":{"code":403,"message":"Not available in your country","details":[{"reason":"LOCATION_NOT_SUPPORTED"}]}}"#,
            "不支持",
            None,
        ),
    ];

    for (body, expected_phrase, expected_url) in cases {
        let keychain =
            r#"{"token":{"access_token":"ya29.valid","refresh_token":"1//refresh-unused"}}"#
                .to_string();
        let body_owned = body.to_string();
        let transport = Arc::new(MockAntigravityTransport {
            keychain: Some(keychain),
            oauth_clients: vec![("stub-client-id".into(), "stub-client-secret".into())],
            requests: Mutex::new(Vec::new()),
            handler: Box::new(move |req| {
                if req.url.contains("loadCodeAssist") {
                    return Ok(json_response(200, LIVE_PRO_ACCOUNT_CODE_ASSIST));
                }
                if req.url.contains("retrieveUserQuotaSummary") {
                    return Ok(json_response(403, &body_owned));
                }
                Err(format!("unexpected url: {}", req.url))
            }),
        });
        let (_dir, env) = test_env(transport.clone());

        let err = antigravity::fetch_rate_limits_in(&env).unwrap_err();
        assert!(err.contains(expected_phrase), "err={err}");
        if let Some(url) = expected_url {
            assert!(err.contains(url), "err={err}");
        }
        assert!(
            !err.contains("登录已失效"),
            "403 不应误报为登录已失效：{err}"
        );
        let requests = transport.requests.lock().unwrap();
        assert!(
            requests.iter().all(|req| req.url != antigravity::TOKEN_URL),
            "403 不应浪费一次 refresh token 交换"
        );
    }
}

#[test]
fn antigravity_429_preserves_retry_after_and_network_error_keeps_reason() {
    let transport_429 = Arc::new(MockAntigravityTransport {
        keychain: None,
        oauth_clients: Vec::new(),
        requests: Mutex::new(Vec::new()),
        handler: Box::new(|req| {
            if req.url.contains("loadCodeAssist") {
                return Ok(json_response(200, LIVE_PRO_ACCOUNT_CODE_ASSIST));
            }
            Ok(HttpResponse {
                status: 429,
                headers: vec![("retry-after".into(), "180".into())],
                body: b"{}".to_vec(),
            })
        }),
    });
    let (_dir1, env1) = test_env(transport_429);
    let err_429 = antigravity::fetch_with_access_token_in(&env1, "ya29.live").unwrap_err();
    assert!(err_429.contains("限流"), "err={err_429}");
    assert!(err_429.contains("建议 3 分钟后重试"), "err={err_429}");

    let transport_timeout = Arc::new(MockAntigravityTransport {
        keychain: None,
        oauth_clients: Vec::new(),
        requests: Mutex::new(Vec::new()),
        handler: Box::new(|_| Err("operation timed out".to_string())),
    });
    let (_dir2, env2) = test_env(transport_timeout);
    let err_net = antigravity::fetch_with_access_token_in(&env2, "ya29.live").unwrap_err();
    assert!(
        err_net.contains("无法连接 Antigravity 限额接口"),
        "err={err_net}"
    );
    assert!(err_net.contains("请求超时"), "err={err_net}");
}

#[test]
fn antigravity_parses_and_persists_available_credits_without_affecting_windows() {
    // Proto3 JSON 省略 0 值 creditAmount：存在 GOOGLE_ONE_AI 条目即解析为 0。
    assert_eq!(
        antigravity::parse_code_assist_available_credits(LIVE_PRO_ACCOUNT_CODE_ASSIST),
        Some(0.0)
    );
    assert_eq!(
        antigravity::parse_code_assist_available_credits(
            r#"{"paidTier":{"availableCredits":[{"creditType":"GOOGLE_ONE_AI","creditAmount":"1250","minimumCreditAmountForUsage":"50"},{"creditType":"OTHER","creditAmount":"99"}]}}"#
        ),
        Some(1250.0)
    );
    assert_eq!(
        antigravity::parse_code_assist_available_credits(
            r#"{"currentTier":{"availableCredits":[{"creditType":"GOOGLE_ONE_AI","creditAmount":500}]}}"#
        ),
        Some(500.0)
    );
    assert_eq!(
        antigravity::parse_code_assist_available_credits(
            r#"{"currentTier":{"id":"free-tier","name":"Antigravity"}}"#
        ),
        None
    );

    // 端到端拉取并落库：available_credits 透传到 OfficialQuotaRow，不污染 windows。
    let code_assist_with_credits = r#"{
        "paidTier": {
            "id": "g1-pro-tier",
            "name": "Google AI Pro",
            "availableCredits": [
                { "creditType": "GOOGLE_ONE_AI", "creditAmount": "1250", "minimumCreditAmountForUsage": "50" }
            ]
        }
    }"#;
    let transport = Arc::new(MockAntigravityTransport {
        keychain: Some(r#"{"token":{"access_token":"ya29.ok"}}"#.into()),
        oauth_clients: Vec::new(),
        requests: Mutex::new(Vec::new()),
        handler: Box::new(move |req| {
            if req.url.contains("loadCodeAssist") {
                return Ok(json_response(200, code_assist_with_credits));
            }
            if req.url.contains("retrieveUserQuotaSummary") {
                return Ok(json_response(200, LIVE_SHAPE));
            }
            Err(format!("unexpected url: {}", req.url))
        }),
    });
    let (_dir, env) = test_env(transport);
    let snapshot = antigravity::fetch_rate_limits_in(&env).unwrap();
    assert_eq!(snapshot.available_credits, Some(1250.0));
    assert_eq!(snapshot.windows.len(), 3);

    let conn = crate::store::open_memory().unwrap();
    crate::official_quota::apply_fetch_results(
        &conn,
        [(
            crate::domain::OfficialQuotaProvider::Antigravity,
            Ok(snapshot.clone()),
        )],
    )
    .unwrap();
    let stored = crate::store::load_official_quota_row(&conn, "antigravity")
        .unwrap()
        .expect("stored antigravity row");
    assert_eq!(stored.available_credits, Some(1250.0));

    let dto = crate::official_quota::snapshot(&conn, &env);
    let row = dto
        .rows
        .iter()
        .find(|item| item.provider == "antigravity")
        .expect("antigravity row");
    assert_eq!(row.available_credits, Some(1250.0));
    assert_eq!(row.windows.len(), 3);

    // 后续 loadCodeAssist 偶发不可用（None）时保留上次已知积分；真正消耗到 Some(0.0) 时正确覆盖为 0。
    crate::official_quota::apply_fetch_results(
        &conn,
        [(
            crate::domain::OfficialQuotaProvider::Antigravity,
            Ok(snapshot.clone().with_available_credits(None)),
        )],
    )
    .unwrap();
    assert_eq!(
        crate::store::load_official_quota_row(&conn, "antigravity")
            .unwrap()
            .unwrap()
            .available_credits,
        Some(1250.0)
    );
    crate::official_quota::apply_fetch_results(
        &conn,
        [(
            crate::domain::OfficialQuotaProvider::Antigravity,
            Ok(snapshot.with_available_credits(Some(0.0))),
        )],
    )
    .unwrap();
    assert_eq!(
        crate::store::load_official_quota_row(&conn, "antigravity")
            .unwrap()
            .unwrap()
            .available_credits,
        Some(0.0)
    );
}
