use std::sync::{Arc, Mutex};

use chrono::{DateTime, Local, TimeZone, Utc};

use crate::domain::{
    Filter, OfficialQuotaProvider, OfficialQuotaWindow, PriceEntry, PriceOrigin, PriceTable,
    QuotaLocalEstimatePeriod, ReportPeriod, ReportPeriodKind, Source, UsageRecord,
};
use crate::official_quota::{
    self, accounts, custom, HttpRequest, HttpResponse, QuotaEnv, QuotaPaths, QuotaTransport,
    RefreshOptions,
};
use crate::scan_paths::ScanEnv;
use crate::{query, report, store, tray};

use super::cli_support;

fn at(stamp: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(stamp)
        .unwrap()
        .with_timezone(&Utc)
}

fn price_table() -> PriceTable {
    PriceTable {
        prices: vec![
            PriceEntry {
                model: "claude-sonnet-4-6".into(),
                provider: None,
                input: 3e-6,
                output: 15e-6,
                cache_read: 0.3e-6,
                cache_creation: 3.75e-6,
                origin: PriceOrigin::User,
                ..Default::default()
            },
            PriceEntry {
                model: "gpt-5.4".into(),
                provider: None,
                input: 2e-6,
                output: 8e-6,
                cache_read: 0.2e-6,
                cache_creation: 0.0,
                origin: PriceOrigin::User,
                ..Default::default()
            },
        ],
    }
}

fn usage(
    source: Source,
    model: &str,
    occurred_at: &str,
    input_tokens: i64,
    output_tokens: i64,
    native_cost: Option<f64>,
) -> UsageRecord {
    UsageRecord {
        occurred_at: occurred_at.into(),
        source,
        model: model.into(),
        provider: String::new(),
        project: "/tmp/proj".into(),
        session_id: "sess-1".into(),
        source_file: "/tmp/sess-1.jsonl".into(),
        input_tokens,
        output_tokens,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        cache_creation_1h_tokens: 0,
        reasoning_tokens: 0,
        total_tokens: input_tokens + output_tokens,
        native_cost,
        ttft_ms: None,
        decode_ms: None,
        service_tier: String::new(),
    }
}

fn write_file(path: &std::path::Path, body: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, body).unwrap();
}

struct ScriptedTransport {
    claude_body: Mutex<String>,
    codex_body: Mutex<String>,
}

impl ScriptedTransport {
    fn new(claude_body: &str, codex_body: &str) -> Self {
        Self {
            claude_body: Mutex::new(claude_body.to_string()),
            codex_body: Mutex::new(codex_body.to_string()),
        }
    }

    fn set_claude(&self, body: &str) {
        *self.claude_body.lock().unwrap() = body.to_string();
    }
}

impl QuotaTransport for ScriptedTransport {
    fn http(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        let body = if request.url.contains("/api/oauth/usage") {
            self.claude_body.lock().unwrap().clone()
        } else if request.url.contains("/backend-api/wham/usage") {
            self.codex_body.lock().unwrap().clone()
        } else {
            return Err(format!("unexpected url: {}", request.url));
        };
        Ok(HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: body.into_bytes(),
        })
    }
}

#[test]
fn eligible_fixed_window_computes_current_estimate_and_enforces_all_five_prerequisites() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let app_data = dir.path().join("app_data");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&app_data).unwrap();

    let conn = store::open_memory().unwrap();
    // Window: 2026-09-10T07:00:00Z .. 2026-09-10T12:00:00Z (5h = 18_000s), captured at 10:00:00Z.
    // Claude inside window up to captured_at: 200_000 input + 50_000 output = 250_000 tokens.
    // Cost: 200_000 * 3e-6 ($0.60) + 50_000 * 15e-6 ($0.75) = $1.35.
    // At used_percent = 25%: whole window = 1_000_000 tokens, API list price = $5.40.
    // Out-of-window (before 07:00) and post-capture (after 10:00) records must be excluded.
    store::insert_records(
        &conn,
        &[
            usage(
                Source::Claude,
                "claude-sonnet-4-6",
                "2026-09-10T06:59:59Z",
                900_000,
                100_000,
                None,
            ),
            usage(
                Source::Claude,
                "claude-sonnet-4-6",
                "2026-09-10T08:30:00Z",
                200_000,
                50_000,
                None,
            ),
            usage(
                Source::Claude,
                "claude-sonnet-4-6",
                "2026-09-10T10:30:00Z",
                500_000,
                500_000,
                None,
            ),
            // Cursor local usage should never produce an estimate on Cursor quota.
            usage(
                Source::CursorAgent,
                "gpt-5.4",
                "2026-09-10T08:30:00Z",
                200_000,
                50_000,
                None,
            ),
            // Copilot brand spans both copilot CLI and copilot_chat.
            usage(
                Source::Copilot,
                "gpt-5.4",
                "2026-09-10T08:00:00Z",
                100_000,
                0,
                None,
            ),
            usage(
                Source::CopilotChat,
                "gpt-5.4",
                "2026-09-10T09:00:00Z",
                50_000,
                50_000,
                None,
            ),
            // OpenCode usage for testing rolling vs fixed windows.
            usage(
                Source::Opencode,
                "gpt-5.4",
                "2026-09-10T08:00:00Z",
                100_000,
                0,
                Some(1.0),
            ),
        ],
    )
    .unwrap();

    // Seed Claude: one eligible 5h window (25%), one < 5% weekly window (4.9%), one clockless window.
    official_quota::apply_success(
        &conn,
        OfficialQuotaProvider::Claude,
        vec![
            OfficialQuotaWindow {
                kind: "session_5h".into(),
                label: "5 小时".into(),
                used_percent: Some(25.0),
                resets_at: Some("2026-09-10T12:00:00Z".into()),
                window_seconds: Some(18_000),
                ..Default::default()
            },
            OfficialQuotaWindow {
                kind: "weekly".into(),
                label: "7 天".into(),
                used_percent: Some(4.9),
                resets_at: Some("2026-09-17T00:00:00Z".into()),
                window_seconds: Some(604_800),
                ..Default::default()
            },
            OfficialQuotaWindow {
                kind: "extra".into(),
                label: "无时钟".into(),
                used_percent: Some(40.0),
                resets_at: None,
                window_seconds: None,
                ..Default::default()
            },
        ],
        "2026-09-10T10:00:00Z",
    )
    .unwrap();

    // Seed Cursor: must always be excluded (prerequisite 5).
    official_quota::apply_success(
        &conn,
        OfficialQuotaProvider::Cursor,
        vec![OfficialQuotaWindow {
            kind: "billing_cycle".into(),
            label: "月度周期".into(),
            used_percent: Some(25.0),
            resets_at: Some("2026-10-01T00:00:00Z".into()),
            window_seconds: Some(2_592_000),
            ..Default::default()
        }],
        "2026-09-10T10:00:00Z",
    )
    .unwrap();

    // Seed Devin (no brand): must be excluded.
    official_quota::apply_success(
        &conn,
        OfficialQuotaProvider::Devin,
        vec![OfficialQuotaWindow {
            kind: "daily".into(),
            label: "日额度".into(),
            used_percent: Some(20.0),
            resets_at: Some("2026-09-11T00:00:00Z".into()),
            window_seconds: Some(86_400),
            ..Default::default()
        }],
        "2026-09-10T10:00:00Z",
    )
    .unwrap();

    // Seed Copilot: sums both copilot + copilot_chat (200_000 tokens, 150k*2e-6 + 50k*8e-6 = $0.70).
    // At 10%: whole window = 2_000_000 tokens, API list price = $7.00.
    official_quota::apply_success(
        &conn,
        OfficialQuotaProvider::Copilot,
        vec![OfficialQuotaWindow {
            kind: "credits".into(),
            label: "高级请求".into(),
            used_percent: Some(10.0),
            resets_at: Some("2026-10-01T00:00:00Z".into()),
            window_seconds: Some(2_592_000),
            ..Default::default()
        }],
        "2026-09-10T10:00:00Z",
    )
    .unwrap();

    // Seed OpenCode: rolling session window (no window_seconds) excluded; fixed weekly included.
    official_quota::apply_success(
        &conn,
        OfficialQuotaProvider::OpenCode,
        vec![
            OfficialQuotaWindow {
                kind: "session".into(),
                label: "滚动".into(),
                used_percent: Some(20.0),
                resets_at: Some("2026-09-10T15:00:00Z".into()),
                window_seconds: None,
                ..Default::default()
            },
            OfficialQuotaWindow {
                kind: "weekly".into(),
                label: "7 天".into(),
                used_percent: Some(5.0),
                resets_at: Some("2026-09-17T00:00:00Z".into()),
                window_seconds: Some(604_800),
                ..Default::default()
            },
        ],
        "2026-09-10T10:00:00Z",
    )
    .unwrap();

    // Seed Codex with 20% used but ZERO local Codex usage (prerequisite 3).
    official_quota::apply_success(
        &conn,
        OfficialQuotaProvider::Codex,
        vec![OfficialQuotaWindow {
            kind: "session_5h".into(),
            label: "5 小时".into(),
            used_percent: Some(20.0),
            resets_at: Some("2026-09-10T12:00:00Z".into()),
            window_seconds: Some(18_000),
            ..Default::default()
        }],
        "2026-09-10T10:00:00Z",
    )
    .unwrap();

    // Seed a custom provider with fixed window: must never receive a local estimate.
    let paths = QuotaPaths::in_dir(&app_data);
    let saved_custom = custom::panel::save(
        &paths.custom,
        custom::panel::SaveCustomQuotaProvider {
            id: None,
            name: "Kimi Plan".into(),
            preset: custom::CustomQuotaPreset::KimiCode,
            base_url: "https://api.kimi.com/coding".into(),
            secret: Some("sk-kimi".into()),
            access_key_id: None,
            enabled: Some(true),
            low_balance_threshold: None,
        },
    )
    .unwrap();
    store::upsert_official_quota(
        &conn,
        &saved_custom.saved_id,
        &[OfficialQuotaWindow {
            kind: "session_5h".into(),
            label: "5 小时".into(),
            used_percent: Some(30.0),
            resets_at: Some("2026-09-10T12:00:00Z".into()),
            window_seconds: Some(18_000),
            ..Default::default()
        }],
        "2026-09-10T10:00:00Z",
        None,
        None,
    )
    .unwrap();

    let env = QuotaEnv::isolated(ScanEnv::new(&home), paths, at("2026-09-10T10:05:00Z"))
        .with_prices(price_table());

    let dto = official_quota::snapshot(&conn, &env);

    // Claude assertions
    let claude = dto.rows.iter().find(|r| r.provider == "claude").unwrap();
    let est = claude.windows[0]
        .local_estimate
        .as_ref()
        .expect("eligible Claude 5h window should carry local_estimate");
    assert_eq!(est.period, QuotaLocalEstimatePeriod::Current);
    assert_eq!(est.estimated_window_tokens, 1_000_000);
    assert!((est.estimated_api_usd.unwrap() - 5.40).abs() < 1e-6);
    assert!(!est.partial_pricing);
    assert_eq!(est.window_start, "2026-09-10T07:00:00Z");
    assert_eq!(est.window_end, "2026-09-10T12:00:00Z");
    assert_eq!(est.local_tokens, 250_000);
    assert!((est.local_api_usd.unwrap() - 1.35).abs() < 1e-6);
    assert_eq!(est.used_percent, 25.0);

    // < 5% and clockless windows stay None
    assert!(claude.windows[1].local_estimate.is_none());
    assert!(claude.windows[2].local_estimate.is_none());

    // Cursor, Devin, and custom provider are always excluded
    let cursor = dto.rows.iter().find(|r| r.provider == "cursor").unwrap();
    assert!(cursor.windows[0].local_estimate.is_none());
    let devin = dto.rows.iter().find(|r| r.provider == "devin").unwrap();
    assert!(devin.windows[0].local_estimate.is_none());
    let custom_row = dto
        .rows
        .iter()
        .find(|r| r.provider == saved_custom.saved_id)
        .unwrap();
    assert!(custom_row.windows[0].local_estimate.is_none());

    // Copilot aggregates both copilot + copilot_chat
    let copilot = dto.rows.iter().find(|r| r.provider == "copilot").unwrap();
    let copilot_est = copilot.windows[0]
        .local_estimate
        .as_ref()
        .expect("Copilot fixed window should combine same-brand sources");
    assert_eq!(copilot_est.period, QuotaLocalEstimatePeriod::Current);
    assert_eq!(copilot_est.estimated_window_tokens, 2_000_000);
    assert!((copilot_est.estimated_api_usd.unwrap() - 7.0).abs() < 1e-6);

    // OpenCode: rolling excluded, fixed weekly at exact 5.0% included
    let opencode = dto.rows.iter().find(|r| r.provider == "opencode").unwrap();
    assert!(opencode.windows[0].local_estimate.is_none());
    let oc_est = opencode.windows[1]
        .local_estimate
        .as_ref()
        .expect("OpenCode fixed weekly window at exact 5% should be included");
    assert_eq!(oc_est.estimated_window_tokens, 2_000_000);
    assert!((oc_est.estimated_api_usd.unwrap() - 20.0).abs() < 1e-6);

    // Codex with zero local records stays None
    let codex = dto.rows.iter().find(|r| r.provider == "codex").unwrap();
    assert!(codex.windows[0].local_estimate.is_none());
}

#[test]
fn multi_account_brand_hides_both_current_and_saved_estimates_while_single_enabled_account_shows() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let app_data = dir.path().join("app_data");
    let p1 = dir.path().join("codex-a");
    let p2 = dir.path().join("codex-b");
    write_file(
        &p1.join("auth.json"),
        r#"{"tokens":{"access_token":"tok-a","account_id":"acct_a"}}"#,
    );
    write_file(
        &p2.join("auth.json"),
        r#"{"tokens":{"access_token":"tok-b","account_id":"acct_b"}}"#,
    );
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&app_data).unwrap();

    let paths = QuotaPaths::in_dir(&app_data);
    let acct1 = accounts::save_profile_dir(
        &paths.accounts,
        accounts::SaveProfileDirAccount {
            id: None,
            provider: "codex".into(),
            name: "Work".into(),
            profile_dir: p1.to_string_lossy().into_owned(),
        },
        &paths.backoff,
    )
    .unwrap();
    let acct2 = accounts::save_profile_dir(
        &paths.accounts,
        accounts::SaveProfileDirAccount {
            id: None,
            provider: "codex".into(),
            name: "Personal".into(),
            profile_dir: p2.to_string_lossy().into_owned(),
        },
        &paths.backoff,
    )
    .unwrap();

    let conn = store::open_memory().unwrap();
    store::insert_records(
        &conn,
        &[usage(
            Source::Codex,
            "gpt-5.4",
            "2026-09-10T08:30:00Z",
            100_000,
            50_000,
            None,
        )],
    )
    .unwrap();

    let window = OfficialQuotaWindow {
        kind: "session_5h".into(),
        label: "5 小时".into(),
        used_percent: Some(25.0),
        resets_at: Some("2026-09-10T12:00:00Z".into()),
        window_seconds: Some(18_000),
        ..Default::default()
    };
    store::upsert_official_quota(
        &conn,
        &acct1.saved_id,
        std::slice::from_ref(&window),
        "2026-09-10T10:00:00Z",
        None,
        None,
    )
    .unwrap();
    store::upsert_official_quota(
        &conn,
        &acct2.saved_id,
        std::slice::from_ref(&window),
        "2026-09-10T10:00:00Z",
        None,
        None,
    )
    .unwrap();
    // Even if acct1 has a previously persisted estimate, >= 2 enabled accounts must suppress it too.
    store::save_official_quota_local_estimates(
        &conn,
        &acct1.saved_id,
        &std::collections::BTreeMap::from([(
            "session_5h".to_string(),
            store::StoredQuotaLocalEstimate {
                estimated_window_tokens: 500_000,
                estimated_api_usd: Some(2.5),
                partial_pricing: false,
                window_start: "2026-09-10T02:00:00Z".into(),
                window_end: "2026-09-10T07:00:00Z".into(),
                local_tokens: 100_000,
                local_api_usd: Some(0.5),
                used_percent: 20.0,
            },
        )]),
    )
    .unwrap();

    let env = QuotaEnv::isolated(
        ScanEnv::new(&home),
        paths.clone(),
        at("2026-09-10T10:05:00Z"),
    )
    .with_prices(price_table());

    // With 2 enabled Codex accounts: neither row exposes local_estimate.
    let dto_two = official_quota::snapshot(&conn, &env);
    for id in [&acct1.saved_id, &acct2.saved_id] {
        let row = dto_two.rows.iter().find(|r| r.provider == *id).unwrap();
        assert!(
            row.windows[0].local_estimate.is_none(),
            "multi-account brand must hide local_estimate for {id}"
        );
    }

    // Disable acct2 -> now exactly 1 Codex account is enabled -> acct1 shows current estimate!
    accounts::save(
        &paths.accounts,
        accounts::SaveQuotaAccount {
            id: acct2.saved_id.clone(),
            name: Some("Personal".into()),
            enabled: Some(false),
        },
        &paths.backoff,
    )
    .unwrap();

    let dto_one = official_quota::snapshot(&conn, &env);
    let row1 = dto_one
        .rows
        .iter()
        .find(|r| r.provider == acct1.saved_id)
        .unwrap();
    let est = row1.windows[0]
        .local_estimate
        .as_ref()
        .expect("single enabled managed account should compute local_estimate");
    assert_eq!(est.period, QuotaLocalEstimatePeriod::Current);
    // 150_000 tokens / 0.25 = 600_000; cost = 100k*2e-6 + 50k*8e-6 = $0.60 -> / 0.25 = $2.40
    assert_eq!(est.estimated_window_tokens, 600_000);
    assert!((est.estimated_api_usd.unwrap() - 2.40).abs() < 1e-6);
}

#[test]
fn quota_env_lifecycle_persists_previous_only_on_refresh_and_keeps_readonly_strictly_zero_write() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let app_data = dir.path().join("app_data");
    std::fs::create_dir_all(&app_data).unwrap();
    write_file(
        &home.join(".claude/.credentials.json"),
        r#"{"claudeAiOauth":{"accessToken":"claude-tok","scopes":["user:profile"],"expiresAt":0}}"#,
    );

    let db_path = app_data.join("usage.sqlite");
    let db_str = db_path.to_string_lossy().to_string();
    {
        let conn = store::open_db(&db_str).unwrap();
        // Cycle 1: 07:00..12:00 -> 250_000 tokens, $1.35 at 25% -> 1_000_000 tokens, $5.40.
        store::insert_records(
            &conn,
            &[usage(
                Source::Claude,
                "claude-sonnet-4-6",
                "2026-09-10T09:00:00Z",
                200_000,
                50_000,
                None,
            )],
        )
        .unwrap();
        // Seed initial Cycle 1 window before any refresh_and_notify has persisted estimates.
        official_quota::apply_success(
            &conn,
            OfficialQuotaProvider::Claude,
            vec![OfficialQuotaWindow {
                kind: "session_5h".into(),
                label: "5 小时".into(),
                used_percent: Some(25.0),
                resets_at: Some("2026-09-10T12:00:00Z".into()),
                window_seconds: Some(18_000),
                ..Default::default()
            }],
            "2026-09-10T10:00:00Z",
        )
        .unwrap();
    }

    let paths = QuotaPaths::in_dir(&app_data);
    let transport = Arc::new(ScriptedTransport::new(
        r#"{"five_hour":{"utilization":25.0,"resets_at":"2026-09-10T12:00:00Z"}}"#,
        r#"{"rate_limit":{}}"#,
    ));
    let env_cycle1 = QuotaEnv::isolated(
        ScanEnv::new(&home),
        paths.clone(),
        at("2026-09-10T10:05:00Z"),
    )
    .with_transport(transport.clone())
    .with_prices(price_table());

    // 1. Pure snapshot over open_readonly computes Current in memory with STRICT ZERO WRITES.
    {
        let ro_conn = store::open_readonly(&db_str).unwrap();
        let dto = official_quota::snapshot(&ro_conn, &env_cycle1);
        let claude = dto.rows.iter().find(|r| r.provider == "claude").unwrap();
        let est = claude.windows[0].local_estimate.as_ref().unwrap();
        assert_eq!(est.period, QuotaLocalEstimatePeriod::Current);
        assert_eq!(est.estimated_window_tokens, 1_000_000);
        // SQLite still has NO persisted local_estimates!
        let stored = store::load_official_quota_row(&ro_conn, "claude")
            .unwrap()
            .unwrap();
        assert!(
            stored.local_estimates.is_empty(),
            "snapshot() must never persist local estimates"
        );
    }

    // 2. run_cli_in(..., false) also opens open_readonly with STRICT ZERO WRITES.
    {
        let cli_dto = official_quota::run_cli_in(&db_path, &env_cycle1, false).unwrap();
        let claude = cli_dto
            .rows
            .iter()
            .find(|r| r.provider == "claude")
            .unwrap();
        assert_eq!(
            claude.windows[0]
                .local_estimate
                .as_ref()
                .unwrap()
                .estimated_window_tokens,
            1_000_000
        );
        let ro_conn = store::open_readonly(&db_str).unwrap();
        assert!(store::load_official_quota_row(&ro_conn, "claude")
            .unwrap()
            .unwrap()
            .local_estimates
            .is_empty());
    }

    // 3. Network refresh write path (refresh_and_notify) persists Cycle 1's valid estimate.
    let refreshed_cycle1 = official_quota::run_cli_in(&db_path, &env_cycle1, true).unwrap();
    let claude_r1 = refreshed_cycle1
        .rows
        .iter()
        .find(|r| r.provider == "claude")
        .unwrap();
    assert_eq!(
        claude_r1.windows[0].local_estimate.as_ref().unwrap().period,
        QuotaLocalEstimatePeriod::Current
    );
    {
        let ro_conn = store::open_readonly(&db_str).unwrap();
        let stored = store::load_official_quota_row(&ro_conn, "claude")
            .unwrap()
            .unwrap();
        let persisted = stored
            .local_estimates
            .get("session_5h")
            .expect("refresh_and_notify must persist Cycle 1 valid estimate");
        assert_eq!(persisted.estimated_window_tokens, 1_000_000);
        assert_eq!(persisted.window_start, "2026-09-10T07:00:00Z");
        assert_eq!(persisted.window_end, "2026-09-10T12:00:00Z");
    }

    // 4. Window resets into Cycle 2 (12:00..17:00) with used_percent = 2% (< 5%) and 0 local usage.
    transport.set_claude(r#"{"five_hour":{"utilization":2.0,"resets_at":"2026-09-10T17:00:00Z"}}"#);
    let env_cycle2_early = QuotaEnv::isolated(
        ScanEnv::new(&home),
        paths.clone(),
        at("2026-09-10T12:15:00Z"),
    )
    .with_transport(transport.clone())
    .with_prices(price_table());

    let refreshed_cycle2 = official_quota::run_cli_in(&db_path, &env_cycle2_early, true).unwrap();
    let claude_c2 = refreshed_cycle2
        .rows
        .iter()
        .find(|r| r.provider == "claude")
        .unwrap();
    let prev_est = claude_c2.windows[0]
        .local_estimate
        .as_ref()
        .expect("freshly reset window below 5% should show persisted previous estimate");
    assert_eq!(prev_est.period, QuotaLocalEstimatePeriod::Previous);
    assert_eq!(prev_est.estimated_window_tokens, 1_000_000);
    assert!((prev_est.estimated_api_usd.unwrap() - 5.40).abs() < 1e-6);
    assert_eq!(prev_est.window_start, "2026-09-10T07:00:00Z");
    assert_eq!(prev_est.window_end, "2026-09-10T12:00:00Z");

    // 5. Pure snapshot over open_readonly in Cycle 2 sees the persisted Previous estimate with zero writes.
    {
        let ro_conn = store::open_readonly(&db_str).unwrap();
        let snap_c2 = official_quota::snapshot(&ro_conn, &env_cycle2_early);
        let claude_snap = snap_c2
            .rows
            .iter()
            .find(|r| r.provider == "claude")
            .unwrap();
        let snap_prev = claude_snap.windows[0].local_estimate.as_ref().unwrap();
        assert_eq!(snap_prev.period, QuotaLocalEstimatePeriod::Previous);
        assert_eq!(snap_prev.window_end, "2026-09-10T12:00:00Z");
    }

    // 6. In-memory Claude statusline capture overlay on open_readonly preserves persisted previous estimate!
    //    Write a newer capture in Cycle 2 (3% < 5%), assert snapshot returns Previous without writing SQLite.
    write_file(
        &paths.claude_capture,
        r#"{"rate_limits":{"five_hour":{"used_percentage":3.0,"resets_at":"2026-09-10T17:00:00Z"}}}"#,
    );
    let capture_ts = official_quota::claude::file_captured_at(&paths.claude_capture).unwrap();
    let capture_now = at(&capture_ts) + chrono::Duration::seconds(10);
    let env_overlay = QuotaEnv::isolated(ScanEnv::new(&home), paths.clone(), capture_now)
        .with_prices(price_table());
    {
        let ro_conn = store::open_readonly(&db_str).unwrap();
        let overlay_dto = official_quota::snapshot(&ro_conn, &env_overlay);
        let claude_ov = overlay_dto
            .rows
            .iter()
            .find(|r| r.provider == "claude")
            .unwrap();
        assert_eq!(claude_ov.windows[0].used_percent, Some(3.0));
        let ov_est = claude_ov.windows[0]
            .local_estimate
            .as_ref()
            .expect("statusline capture overlay must keep persisted previous estimate");
        assert_eq!(ov_est.period, QuotaLocalEstimatePeriod::Previous);
        assert_eq!(ov_est.window_end, "2026-09-10T12:00:00Z");
        // DB row still has used_percent = 2.0 (zero writes on snapshot).
        let stored = store::load_official_quota_row(&ro_conn, "claude")
            .unwrap()
            .unwrap();
        assert_eq!(stored.windows[0].used_percent, Some(2.0));
    }
    let _ = std::fs::remove_file(&paths.claude_capture);

    // 7. Cycle 2 accumulates local usage & crosses >= 5% (10%): switches to Current and updates DB on refresh.
    {
        let conn = store::open_db(&db_str).unwrap();
        // 100k input * 3e-6 ($0.30) + 50k output * 15e-6 ($0.75) = $1.05, 150k tokens.
        // At 10%: whole window = 1_500_000 tokens, API list price = $10.50.
        store::insert_records(
            &conn,
            &[usage(
                Source::Claude,
                "claude-sonnet-4-6",
                "2026-09-10T13:00:00Z",
                100_000,
                50_000,
                None,
            )],
        )
        .unwrap();
    }
    transport
        .set_claude(r#"{"five_hour":{"utilization":10.0,"resets_at":"2026-09-10T17:00:00Z"}}"#);
    let env_cycle2_ready =
        QuotaEnv::isolated(ScanEnv::new(&home), paths, at("2026-09-10T13:30:00Z"))
            .with_transport(transport)
            .with_prices(price_table());

    let refreshed_c2_ready = official_quota::run_cli_in(&db_path, &env_cycle2_ready, true).unwrap();
    let claude_c2_ready = refreshed_c2_ready
        .rows
        .iter()
        .find(|r| r.provider == "claude")
        .unwrap();
    let curr2 = claude_c2_ready.windows[0]
        .local_estimate
        .as_ref()
        .expect("Cycle 2 at 10% with local usage should switch to Current");
    assert_eq!(curr2.period, QuotaLocalEstimatePeriod::Current);
    assert_eq!(curr2.estimated_window_tokens, 1_500_000);
    assert!((curr2.estimated_api_usd.unwrap() - 10.50).abs() < 1e-6);
    assert_eq!(curr2.window_start, "2026-09-10T12:00:00Z");
    assert_eq!(curr2.window_end, "2026-09-10T17:00:00Z");

    let ro_conn = store::open_readonly(&db_str).unwrap();
    let stored2 = store::load_official_quota_row(&ro_conn, "claude")
        .unwrap()
        .unwrap();
    assert_eq!(
        stored2
            .local_estimates
            .get("session_5h")
            .unwrap()
            .estimated_window_tokens,
        1_500_000
    );
}

#[test]
fn same_cycle_jitter_does_not_misattribute_saved_estimate_as_previous() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let app_data = dir.path().join("app_data");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&app_data).unwrap();

    let conn = store::open_memory().unwrap();
    official_quota::apply_success(
        &conn,
        OfficialQuotaProvider::Claude,
        vec![OfficialQuotaWindow {
            kind: "session_5h".into(),
            label: "5 小时".into(),
            used_percent: Some(3.0),
            // Only +5s jitter vs saved window_end (still same 5h cycle, not a reset!).
            resets_at: Some("2026-09-10T12:00:05Z".into()),
            window_seconds: Some(18_000),
            ..Default::default()
        }],
        "2026-09-10T10:00:00Z",
    )
    .unwrap();
    store::save_official_quota_local_estimates(
        &conn,
        "claude",
        &std::collections::BTreeMap::from([(
            "session_5h".to_string(),
            store::StoredQuotaLocalEstimate {
                estimated_window_tokens: 1_000_000,
                estimated_api_usd: Some(5.40),
                partial_pricing: false,
                window_start: "2026-09-10T07:00:00Z".into(),
                window_end: "2026-09-10T12:00:00Z".into(),
                local_tokens: 250_000,
                local_api_usd: Some(1.35),
                used_percent: 25.0,
            },
        )]),
    )
    .unwrap();

    let env = QuotaEnv::isolated(
        ScanEnv::new(&home),
        QuotaPaths::in_dir(&app_data),
        at("2026-09-10T10:05:00Z"),
    )
    .with_prices(price_table());
    let dto = official_quota::snapshot(&conn, &env);
    let claude = dto.rows.iter().find(|r| r.provider == "claude").unwrap();
    assert!(
        claude.windows[0].local_estimate.is_none(),
        "saved estimate from the same cycle (+5s resets_at jitter) must not display as Previous"
    );
}

#[test]
fn unpriced_and_partial_pricing_records_handle_api_value_honestly() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let app_data = dir.path().join("app_data");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&app_data).unwrap();

    let conn = store::open_memory().unwrap();
    store::insert_records(
        &conn,
        &[
            // Unpriced model for Claude
            usage(
                Source::Claude,
                "unknown-private-model",
                "2026-09-10T08:00:00Z",
                100_000,
                0,
                None,
            ),
            // Mixed priced + unpriced for Codex
            usage(
                Source::Codex,
                "gpt-5.4",
                "2026-09-10T08:00:00Z",
                100_000,
                0,
                None,
            ),
            usage(
                Source::Codex,
                "unknown-codex-model",
                "2026-09-10T08:30:00Z",
                100_000,
                0,
                None,
            ),
        ],
    )
    .unwrap();
    official_quota::apply_success(
        &conn,
        OfficialQuotaProvider::Claude,
        vec![OfficialQuotaWindow {
            kind: "session_5h".into(),
            label: "5 小时".into(),
            used_percent: Some(10.0),
            resets_at: Some("2026-09-10T12:00:00Z".into()),
            window_seconds: Some(18_000),
            ..Default::default()
        }],
        "2026-09-10T10:00:00Z",
    )
    .unwrap();
    official_quota::apply_success(
        &conn,
        OfficialQuotaProvider::Codex,
        vec![OfficialQuotaWindow {
            kind: "session_5h".into(),
            label: "5 小时".into(),
            used_percent: Some(20.0),
            resets_at: Some("2026-09-10T12:00:00Z".into()),
            window_seconds: Some(18_000),
            ..Default::default()
        }],
        "2026-09-10T10:00:00Z",
    )
    .unwrap();

    let env = QuotaEnv::isolated(
        ScanEnv::new(&home),
        QuotaPaths::in_dir(&app_data),
        at("2026-09-10T10:05:00Z"),
    )
    .with_prices(price_table());
    let dto = official_quota::snapshot(&conn, &env);

    let claude_est = dto
        .rows
        .iter()
        .find(|r| r.provider == "claude")
        .unwrap()
        .windows[0]
        .local_estimate
        .as_ref()
        .unwrap();
    assert_eq!(claude_est.estimated_window_tokens, 1_000_000);
    assert!(claude_est.estimated_api_usd.is_none());
    assert!(claude_est.partial_pricing);

    let codex_est = dto
        .rows
        .iter()
        .find(|r| r.provider == "codex")
        .unwrap()
        .windows[0]
        .local_estimate
        .as_ref()
        .unwrap();
    // 200k tokens / 0.20 = 1_000_000; priced portion = 100k * 2e-6 = $0.20 / 0.20 = $1.00
    assert_eq!(codex_est.estimated_window_tokens, 1_000_000);
    assert!((codex_est.estimated_api_usd.unwrap() - 1.00).abs() < 1e-6);
    assert!(codex_est.partial_pricing);
}

#[test]
fn readonly_snapshot_handles_legacy_db_without_local_estimates_column() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let app_data = dir.path().join("app_data");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&app_data).unwrap();
    let db_path = app_data.join("legacy.sqlite");
    let db_str = db_path.to_string_lossy().to_string();

    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE official_quota (
                provider TEXT PRIMARY KEY,
                windows_json TEXT NOT NULL,
                captured_at TEXT NOT NULL,
                error TEXT,
                plan TEXT,
                prev_windows_json TEXT,
                prev_captured_at TEXT
            );
            CREATE TABLE usage_records (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                occurred_at TEXT NOT NULL,
                source TEXT NOT NULL,
                model TEXT NOT NULL,
                provider TEXT NOT NULL,
                project TEXT NOT NULL,
                session_id TEXT NOT NULL,
                source_file TEXT NOT NULL,
                input_tokens INTEGER NOT NULL,
                output_tokens INTEGER NOT NULL,
                cache_read_tokens INTEGER NOT NULL,
                cache_creation_tokens INTEGER NOT NULL,
                reasoning_tokens INTEGER NOT NULL,
                total_tokens INTEGER NOT NULL,
                native_cost REAL
            );
            INSERT INTO official_quota(provider, windows_json, captured_at)
            VALUES('claude', '[{"kind":"session_5h","label":"5 小时","used_percent":20.0,"resets_at":"2026-09-10T12:00:00Z"}]', '2026-09-10T10:00:00Z');
            INSERT INTO usage_records(occurred_at, source, model, provider, project, session_id, source_file, input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens, reasoning_tokens, total_tokens, native_cost)
            VALUES('2026-09-10T08:00:00Z', 'claude', 'claude-sonnet-4-6', '', '/p', 's1', '/p/s1.jsonl', 100000, 0, 0, 0, 0, 100000, NULL);
            "#,
        )
        .unwrap();
    }

    let ro_conn = store::open_readonly(&db_str).unwrap();
    let env = QuotaEnv::isolated(
        ScanEnv::new(&home),
        QuotaPaths::in_dir(&app_data),
        at("2026-09-10T10:05:00Z"),
    )
    .with_prices(price_table());

    let dto = official_quota::snapshot(&ro_conn, &env);
    let claude = dto.rows.iter().find(|r| r.provider == "claude").unwrap();
    let est = claude.windows[0].local_estimate.as_ref().expect(
        "legacy DB without local_estimates_json column should still compute Current cleanly",
    );
    assert_eq!(est.period, QuotaLocalEstimatePeriod::Current);
    assert_eq!(est.estimated_window_tokens, 500_000);
    assert!((est.estimated_api_usd.unwrap() - 1.50).abs() < 1e-6);
}

#[test]
fn derived_estimate_never_pollutes_usage_records_local_kpi_report_or_tray() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let app_data = dir.path().join("app_data");
    std::fs::create_dir_all(&app_data).unwrap();
    write_file(
        &home.join(".claude/.credentials.json"),
        r#"{"claudeAiOauth":{"accessToken":"claude-tok","scopes":["user:profile"],"expiresAt":0}}"#,
    );

    let conn = store::open_memory().unwrap();
    store::insert_records(
        &conn,
        &[usage(
            Source::Claude,
            "claude-sonnet-4-6",
            "2026-09-10T09:00:00Z",
            200_000,
            50_000,
            None,
        )],
    )
    .unwrap();
    let prices = price_table();
    let before_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM usage_records", [], |r| r.get(0))
        .unwrap();
    let before_overview = query::overview(&conn, &Filter::default(), &prices).unwrap();
    let report_now = Local.with_ymd_and_hms(2026, 9, 12, 12, 0, 0).unwrap();
    let report_period = ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        from: Some("2026-09-10".into()),
        to: Some("2026-09-10".into()),
        include_current: false,
    };
    let before_report = report::build(&conn, &prices, report_period.clone(), report_now).unwrap();

    let transport = Arc::new(ScriptedTransport::new(
        r#"{"five_hour":{"utilization":25.0,"resets_at":"2026-09-10T12:00:00Z"}}"#,
        r#"{"rate_limit":{}}"#,
    ));
    let env = QuotaEnv::isolated(
        ScanEnv::new(&home),
        QuotaPaths::in_dir(&app_data),
        at("2026-09-10T10:05:00Z"),
    )
    .with_transport(transport)
    .with_prices(prices.clone());
    let conns = crate::test_support::TestConnection::new(conn);

    let dto = official_quota::refresh_and_notify(&conns, &env, RefreshOptions::silent()).unwrap();
    let claude = dto.rows.iter().find(|r| r.provider == "claude").unwrap();
    assert!(claude.windows[0].local_estimate.is_some());

    // Local usage_records, overview KPI, and 7-slot report must remain bit-for-bit identical.
    let conn = conns.get();
    let after_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM usage_records", [], |r| r.get(0))
        .unwrap();
    assert_eq!(after_count, before_count);
    let after_overview = query::overview(&conn, &Filter::default(), &prices).unwrap();
    assert_eq!(after_overview, before_overview);
    assert_eq!(after_overview.total_tokens, 250_000);
    let after_report = report::build(&conn, &prices, report_period, report_now).unwrap();
    assert_eq!(after_report, before_report);

    // Tray tightest window and title contain only official percentage & today's spend, never local estimate.
    let tightest = official_quota::tightest_window(&dto).unwrap();
    let tray_title = tray::format_title_with_quota(before_overview.cost, false, Some(&tightest));
    assert_eq!(tray_title, "$1.35 · Claude 5h 25%");
    assert!(!tray_title.contains("1,000,000") && !tray_title.contains("5.40"));
}

#[test]
fn readonly_cli_quota_and_mcp_return_estimates_with_zero_writes_and_respect_multi_account() {
    let scratch = cli_support::scratch();
    let conn = cli_support::open_db(&scratch.env);
    store::insert_records(
        &conn,
        &[usage(
            Source::Claude,
            "claude-sonnet-4-6",
            "2026-09-10T09:00:00Z",
            200_000,
            50_000,
            None,
        )],
    )
    .unwrap();
    official_quota::apply_success(
        &conn,
        OfficialQuotaProvider::Claude,
        vec![OfficialQuotaWindow {
            kind: "session_5h".into(),
            label: "5 小时".into(),
            used_percent: Some(25.0),
            resets_at: Some("2026-09-10T12:00:00Z".into()),
            window_seconds: Some(18_000),
            ..Default::default()
        }],
        "2026-09-10T10:00:00Z",
    )
    .unwrap();
    drop(conn);

    write_file(
        &scratch.env.app_data.join("prices.json"),
        &serde_json::to_string(&price_table()).unwrap(),
    );

    // 1. `mabiao quota` returns local_estimate cleanly over open_readonly without writing DB.
    let (outcome, stdout, stderr) =
        cli_support::run(&["quota", "--provider", "claude"], &scratch.env);
    assert_eq!(cli_support::code(outcome), 0, "{stderr}");
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let est = &dto["rows"][0]["windows"][0]["local_estimate"];
    assert_eq!(est["period"], "current", "{stdout}");
    assert_eq!(est["estimated_window_tokens"], 1_000_000);
    assert_eq!(est["window_start"], "2026-09-10T07:00:00Z");
    assert_eq!(est["window_end"], "2026-09-10T12:00:00Z");

    // 2. `mabiao mcp` `mabiao_quota` also exposes the read-only estimate without writing DB.
    let stdin = format!(
        "{}\n",
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "mabiao_quota", "arguments": { "provider": "claude" } }
        })
    );
    let (outcome, stdout, stderr) = cli_support::run_stdin(&["mcp"], &stdin, &scratch.env);
    assert_eq!(cli_support::code(outcome), 0, "{stderr}");
    let rpc_msg: serde_json::Value = serde_json::from_str(stdout.lines().next().unwrap()).unwrap();
    let payload: serde_json::Value =
        serde_json::from_str(rpc_msg["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        payload["rows"][0]["windows"][0]["local_estimate"]["estimated_window_tokens"],
        1_000_000
    );

    // 3. Verify zero writes occurred in SQLite.
    let ro = store::open_readonly(&scratch.env.db.to_string_lossy()).unwrap();
    assert!(store::load_official_quota_row(&ro, "claude")
        .unwrap()
        .unwrap()
        .local_estimates
        .is_empty());
    drop(ro);

    // 4. Adding >= 2 enabled Claude accounts in quota_accounts.json suppresses local_estimate
    //    in read-only CLI even when filtering to a single provider row.
    write_file(
        &scratch.env.app_data.join("quota_accounts.json"),
        r#"{"accounts":[
            {"id":"acct:claude:0000000000000001","provider":"claude","name":"A","hint":"","fingerprint":"fp1","source":"local_snapshot","enabled":true},
            {"id":"acct:claude:0000000000000002","provider":"claude","name":"B","hint":"","fingerprint":"fp2","source":"local_snapshot","enabled":true}
        ]}"#,
    );
    let (outcome, stdout, stderr) =
        cli_support::run(&["quota", "--provider", "claude"], &scratch.env);
    assert_eq!(cli_support::code(outcome), 0, "{stderr}");
    let dto_multi: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(
        dto_multi["rows"][0]["windows"][0]
            .get("local_estimate")
            .is_none(),
        "multi-account brand must omit local_estimate in read-only CLI: {stdout}"
    );
}

#[test]
fn zero_percent_reset_shows_previous_and_cli_omits_estimate_on_disabled_account_rows() {
    let scratch = cli_support::scratch();
    let conn = cli_support::open_db(&scratch.env);
    let enabled_id = "acct:claude:0000000000000001";
    let disabled_id = "acct:claude:0000000000000002";

    store::insert_records(
        &conn,
        &[usage(
            Source::Claude,
            "claude-sonnet-4-6",
            "2026-09-10T09:00:00Z",
            200_000,
            50_000,
            None,
        )],
    )
    .unwrap();

    // Enabled account just reset to 0% in Cycle 2 with persisted Cycle 1 estimate.
    store::upsert_official_quota(
        &conn,
        enabled_id,
        &[OfficialQuotaWindow {
            kind: "session_5h".into(),
            label: "5 小时".into(),
            used_percent: Some(0.0),
            resets_at: Some("2026-09-10T17:00:00Z".into()),
            window_seconds: Some(18_000),
            ..Default::default()
        }],
        "2026-09-10T12:01:00Z",
        None,
        None,
    )
    .unwrap();
    store::save_official_quota_local_estimates(
        &conn,
        enabled_id,
        &std::collections::BTreeMap::from([(
            "session_5h".to_string(),
            store::StoredQuotaLocalEstimate {
                estimated_window_tokens: 1_000_000,
                estimated_api_usd: Some(5.40),
                partial_pricing: false,
                window_start: "2026-09-10T07:00:00Z".into(),
                window_end: "2026-09-10T12:00:00Z".into(),
                local_tokens: 250_000,
                local_api_usd: Some(1.35),
                used_percent: 25.0,
            },
        )]),
    )
    .unwrap();

    // Disabled account still has a stale 25% cached row in SQLite.
    store::upsert_official_quota(
        &conn,
        disabled_id,
        &[OfficialQuotaWindow {
            kind: "session_5h".into(),
            label: "5 小时".into(),
            used_percent: Some(25.0),
            resets_at: Some("2026-09-10T12:00:00Z".into()),
            window_seconds: Some(18_000),
            ..Default::default()
        }],
        "2026-09-10T10:00:00Z",
        None,
        None,
    )
    .unwrap();
    drop(conn);

    write_file(
        &scratch.env.app_data.join("prices.json"),
        &serde_json::to_string(&price_table()).unwrap(),
    );
    write_file(
        &scratch.env.app_data.join("quota_accounts.json"),
        r#"{"accounts":[
            {"id":"acct:claude:0000000000000001","provider":"claude","name":"Enabled","hint":"","fingerprint":"fp1","source":"local_snapshot","enabled":true},
            {"id":"acct:claude:0000000000000002","provider":"claude","name":"Disabled","hint":"","fingerprint":"fp2","source":"local_snapshot","enabled":false}
        ]}"#,
    );

    let (outcome, stdout, stderr) = cli_support::run(&["quota"], &scratch.env);
    assert_eq!(cli_support::code(outcome), 0, "{stderr}");
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let rows = dto["rows"].as_array().unwrap();

    let enabled_row = rows
        .iter()
        .find(|r| r["provider"] == enabled_id)
        .expect("enabled row present");
    let enabled_est = &enabled_row["windows"][0]["local_estimate"];
    assert_eq!(enabled_est["period"], "previous");
    assert_eq!(enabled_est["estimated_window_tokens"], 1_000_000);
    assert_eq!(enabled_est["window_end"], "2026-09-10T12:00:00Z");

    let disabled_row = rows
        .iter()
        .find(|r| r["provider"] == disabled_id)
        .expect("disabled cached row present");
    assert!(
        disabled_row["windows"][0].get("local_estimate").is_none(),
        "disabled account row must never receive local_estimate: {stdout}"
    );
}

#[test]
fn throttled_cooldown_refresh_performs_zero_writes() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let app_data = dir.path().join("app_data");
    std::fs::create_dir_all(&app_data).unwrap();
    write_file(
        &home.join(".claude/.credentials.json"),
        r#"{"claudeAiOauth":{"accessToken":"claude-tok","scopes":["user:profile"],"expiresAt":0}}"#,
    );

    let conn = store::open_memory().unwrap();
    store::insert_records(
        &conn,
        &[usage(
            Source::Claude,
            "claude-sonnet-4-6",
            "2026-09-10T09:00:00Z",
            200_000,
            50_000,
            None,
        )],
    )
    .unwrap();
    official_quota::apply_success(
        &conn,
        OfficialQuotaProvider::Claude,
        vec![OfficialQuotaWindow {
            kind: "session_5h".into(),
            label: "5 小时".into(),
            used_percent: Some(25.0),
            resets_at: Some("2026-09-10T12:00:00Z".into()),
            window_seconds: Some(18_000),
            ..Default::default()
        }],
        "2026-09-10T10:00:00Z",
    )
    .unwrap();

    let paths = QuotaPaths::in_dir(&app_data);
    // Record an active backoff cooldown so refresh_target_throttled takes the Cooldown branch.
    official_quota::backoff::save_state(
        &paths.backoff,
        &official_quota::backoff::BackoffState {
            entries: std::collections::BTreeMap::from([(
                "claude".to_string(),
                official_quota::backoff::Entry {
                    failures: 1,
                    retry_at: "2026-09-10T11:00:00Z".into(),
                },
            )]),
        },
    )
    .unwrap();

    let env = QuotaEnv::isolated(ScanEnv::new(&home), paths, at("2026-09-10T10:05:00Z"))
        .with_prices(price_table());
    let conns = crate::test_support::TestConnection::new(conn);

    let dto =
        official_quota::refresh_target_throttled(&conns, &env, "claude", RefreshOptions::silent())
            .unwrap();
    assert_eq!(
        conns.write_locks(),
        0,
        "cooldown branch must take zero write locks"
    );
    let claude = dto.rows.iter().find(|r| r.provider == "claude").unwrap();
    assert_eq!(
        claude.windows[0]
            .local_estimate
            .as_ref()
            .unwrap()
            .estimated_window_tokens,
        1_000_000
    );
    let stored = store::load_official_quota_row(&conns.get(), "claude")
        .unwrap()
        .unwrap();
    assert!(
        stored.local_estimates.is_empty(),
        "cooldown branch must not persist local_estimates"
    );
}
