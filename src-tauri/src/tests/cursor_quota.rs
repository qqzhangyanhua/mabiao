use crate::official_quota;

#[test]
fn cursor_usage_summary_parses_plan_percent() {
    let raw = r#"{
        "billingCycleEnd": "2026-09-02T14:11:55.000Z",
        "membershipType": "pro",
        "individualUsage": { "plan": { "used": 800, "limit": 1000, "totalPercentUsed": 80 } }
    }"#;
    let windows = official_quota::cursor::parse_usage_summary(raw).unwrap();
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].kind, "billing_cycle");
    assert_eq!(windows[0].label, "总量");
    assert_eq!(windows[0].used_percent, Some(80.0));
    assert_eq!(
        official_quota::cursor::parse_membership_type(raw).as_deref(),
        Some("Pro")
    );
}

#[test]
fn cursor_membership_type_maps_known_plans_and_skips_missing() {
    assert_eq!(
        official_quota::cursor::parse_membership_type(r#"{"membershipType":"pro_plus"}"#)
            .as_deref(),
        Some("Pro+")
    );
    assert_eq!(
        official_quota::cursor::parse_membership_type(r#"{"membershipType":"ultra"}"#).as_deref(),
        Some("Ultra")
    );
    assert_eq!(
        official_quota::cursor::parse_membership_type(r#"{"membership_type":"hobby"}"#).as_deref(),
        Some("Free")
    );
    assert!(official_quota::cursor::parse_membership_type(r#"{"ok":true}"#).is_none());
}

#[test]
fn cursor_usage_summary_parses_auto_api_and_on_demand() {
    let raw = r#"{
        "billingCycleEnd": "2026-09-02T14:11:55.000Z",
        "individualUsage": {
            "plan": {
                "enabled": true,
                "used": 940,
                "limit": 1000,
                "autoPercentUsed": 100,
                "apiPercentUsed": 44,
                "totalPercentUsed": 94
            },
            "onDemand": { "enabled": true, "used": 2309, "limit": 5000 }
        }
    }"#;
    let windows = official_quota::cursor::parse_usage_summary(raw).unwrap();
    assert_eq!(windows.len(), 4);
    assert_eq!(windows[0].kind, "billing_cycle");
    assert_eq!(windows[0].used_percent, Some(94.0));
    assert_eq!(windows[1].kind, "auto");
    assert_eq!(windows[1].label, "Auto");
    assert_eq!(windows[1].used_percent, Some(100.0));
    assert_eq!(windows[2].kind, "api");
    assert_eq!(windows[2].used_percent, Some(44.0));
    assert_eq!(windows[3].kind, "on_demand");
    assert_eq!(windows[3].label, "按需");
    assert_eq!(windows[3].used_percent, Some(46.18));
}

#[test]
fn cursor_on_demand_falls_back_to_team_when_individual_has_no_limit() {
    let raw = r#"{
        "billingCycleEnd": "2026-09-02T14:11:55.000Z",
        "individualUsage": {
            "plan": { "totalPercentUsed": 10, "autoPercentUsed": 0, "apiPercentUsed": 20 },
            "onDemand": { "enabled": true, "used": 1840, "limit": null }
        },
        "teamUsage": { "onDemand": { "used": 2500, "limit": 10000 } }
    }"#;
    let windows = official_quota::cursor::parse_usage_summary(raw).unwrap();
    assert_eq!(windows.len(), 4);
    let on_demand = windows
        .iter()
        .find(|window| window.kind == "on_demand")
        .unwrap();
    assert_eq!(on_demand.used_percent, Some(25.0));
}

#[test]
fn cursor_skips_disabled_on_demand_without_limit() {
    let raw = r#"{
        "individualUsage": {
            "plan": { "autoPercentUsed": 12, "apiPercentUsed": 8, "totalPercentUsed": 10 },
            "onDemand": { "enabled": false, "used": 0, "limit": null }
        }
    }"#;
    let windows = official_quota::cursor::parse_usage_summary(raw).unwrap();
    assert_eq!(windows.len(), 3);
    assert!(windows.iter().all(|window| window.kind != "on_demand"));
}

#[test]
fn cursor_usage_summary_keeps_error_on_unknown_shape() {
    assert!(official_quota::cursor::parse_usage_summary(r#"{"ok":true}"#).is_err());
}

#[test]
fn cursor_encrypted_state_db_is_detected_and_uses_keychain_fallback_in_quota_env() {
    use std::sync::{Arc, Mutex};

    use base64::Engine;
    use chrono::TimeZone;
    use rusqlite::Connection;

    use crate::cursor_account;
    use crate::cursor_credentials::ENCRYPTED_STORAGE_ERROR;
    use crate::domain::OfficialQuotaProvider;
    use crate::official_quota::{HttpRequest, HttpResponse, QuotaEnv, QuotaPaths, QuotaTransport};
    use crate::scan_paths::ScanEnv;

    struct StubTransport {
        keychain: Option<String>,
        seen_cookie: Mutex<Option<String>>,
    }

    impl QuotaTransport for StubTransport {
        fn http(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
            let cookie = request
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("Cookie"))
                .map(|(_, v)| v.clone());
            *self.seen_cookie.lock().unwrap() = cookie;
            Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: br#"{
                    "billingCycleEnd": "2026-12-16T13:47:43.000Z",
                    "individualUsage": {
                        "plan": { "enabled": true, "totalPercentUsed": 45.0, "autoPercentUsed": 46.0 }
                    }
                }"#
                .to_vec(),
            })
        }

        fn cursor_agent_keychain_token(&self) -> Option<String> {
            self.keychain.clone()
        }
    }

    let make_jwt = |payload: &str| {
        let enc = |raw: &str| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw);
        format!("{}.{}.sig", enc(r#"{"alg":"HS256"}"#), enc(payload))
    };

    let root = tempfile::tempdir().unwrap();
    let app_data = root.path().join("app");
    let config_dir = root.path().join("config");
    let storage = config_dir.join("Cursor").join("User").join("globalStorage");
    std::fs::create_dir_all(&storage).unwrap();
    let conn = Connection::open(storage.join("state.vscdb")).unwrap();
    conn.execute(
        "CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value TEXT)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO ItemTable (key, value) VALUES (?1, ?2)",
        [
            "cursorAuth/accessToken",
            "cursor-safe-storage:v1:djEwQUJDRA==",
        ],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO ItemTable (key, value) VALUES (?1, ?2)",
        ["cursorAuth/stripeMembershipType", "ultra"],
    )
    .unwrap();
    drop(conn);

    let now = chrono::Utc.with_ymd_and_hms(2026, 11, 30, 3, 0, 0).unwrap();
    let base_env = QuotaEnv::isolated(
        ScanEnv::from_overrides(root.path(), &Default::default()),
        QuotaPaths::in_dir(&app_data),
        now,
    )
    .with_config_dir(&config_dir);

    // 无钥匙串兜底时：探针必须返回 true（不被刷新全部静默跳过），刷新应报明确加密错误而非「未找到」。
    assert!(official_quota::detect::has_local_credentials_in(
        &base_env,
        OfficialQuotaProvider::Cursor
    ));
    let err = official_quota::cursor::fetch_usage_summary_in(&base_env).unwrap_err();
    assert_eq!(err, ENCRYPTED_STORAGE_ERROR);

    // 注入有效 cursor-agent 钥匙串 JWT 后，自动用其取数并继承 state.vscdb 的 Ultra 套餐兜底。
    let valid_jwt = make_jwt(r#"{"sub":"google-oauth2|user_01JKEY","exp":1800000000}"#);
    let stub = Arc::new(StubTransport {
        keychain: Some(valid_jwt.clone()),
        seen_cookie: Mutex::new(None),
    });
    let with_keychain = base_env.clone().with_transport(stub.clone());
    let snap = official_quota::cursor::fetch_usage_summary_in(&with_keychain).unwrap();
    assert_eq!(snap.windows.len(), 2);
    assert_eq!(snap.plan.as_deref(), Some("Ultra"));
    assert_eq!(
        stub.seen_cookie.lock().unwrap().as_deref(),
        Some(format!("WorkosCursorSessionToken=user_01JKEY%3A%3A{valid_jwt}").as_str())
    );

    // 过期 JWT 也不得被探针静默跳过，刷新应报「会话已过期」而非「未找到」。
    let expired_jwt = make_jwt(r#"{"sub":"google-oauth2|user_01JOLD","exp":1700000000}"#);
    let expired_env = base_env.with_transport(Arc::new(StubTransport {
        keychain: Some(expired_jwt),
        seen_cookie: Mutex::new(None),
    }));
    assert!(official_quota::detect::has_local_credentials_in(
        &expired_env,
        OfficialQuotaProvider::Cursor
    ));
    let err = official_quota::cursor::fetch_usage_summary_in(&expired_env).unwrap_err();
    assert_eq!(err, cursor_account::auth_expired_error());
}
