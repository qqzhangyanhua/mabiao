use chrono::{DateTime, Utc};

use crate::domain::{
    OfficialQuotaConfig, OfficialQuotaConfigPatch, OfficialQuotaDisplayMode, OfficialQuotaDto,
    OfficialQuotaFreshness, OfficialQuotaRow, OfficialQuotaWindow,
};
use crate::official_quota;
use crate::official_quota::custom::{parse_quota, CustomQuotaPreset};
use crate::store as db;

#[test]
fn old_official_quota_json_defaults_display_mode_to_used() {
    let parsed: crate::domain::OfficialQuotaConfig = serde_json::from_str(
        r#"{"alerts_enabled":false,"hidden_providers":["claude"],"alert_thresholds":[70,95],"reset_reminder_hours":6,"reset_reminder_max_used_percent":30}"#,
    )
    .unwrap();
    assert_eq!(parsed.display_mode, OfficialQuotaDisplayMode::Used);
    assert!(!parsed.alerts_enabled);
    assert_eq!(parsed.hidden_providers, vec!["claude".to_string()]);
    assert_eq!(parsed.alert_thresholds, vec![70, 95]);
    assert_eq!(parsed.reset_reminder_hours, 6);
    assert_eq!(parsed.reset_reminder_max_used_percent, 30);
}

#[test]
fn patch_display_mode_persists_remaining_and_leaves_alert_fields() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(official_quota::CONFIG_NAME);
    std::fs::write(
        &path,
        r#"{"alerts_enabled":false,"hidden_providers":["claude"],"alert_thresholds":[70,95],"reset_reminder_hours":6,"reset_reminder_max_used_percent":30}"#,
    )
    .unwrap();

    let updated = official_quota::patch_config(
        &path,
        &OfficialQuotaConfigPatch {
            display_mode: Some(OfficialQuotaDisplayMode::Remaining),
            ..Default::default()
        },
    )
    .unwrap();

    assert_eq!(updated.display_mode, OfficialQuotaDisplayMode::Remaining);
    assert!(!updated.alerts_enabled);
    assert_eq!(updated.hidden_providers, vec!["claude".to_string()]);
    assert_eq!(updated.alert_thresholds, vec![70, 95]);
    assert_eq!(updated.reset_reminder_hours, 6);
    assert_eq!(updated.reset_reminder_max_used_percent, 30);
    assert_eq!(official_quota::load_config(&path), updated);
}

#[test]
fn load_dto_copies_display_mode_onto_the_snapshot() {
    let conn = db::open_memory().unwrap();
    let config = OfficialQuotaConfig {
        display_mode: OfficialQuotaDisplayMode::Remaining,
        ..Default::default()
    };
    let dto = official_quota::load_dto(&conn, &config, &[], Utc::now());
    assert_eq!(dto.display_mode, OfficialQuotaDisplayMode::Remaining);
    assert_eq!(dto.alerts_enabled, config.alerts_enabled);
}

#[test]
fn remaining_tray_title_says_left_percent() {
    let quota = official_quota::TightestQuota {
        provider: "Claude".into(),
        label: "5 小时".into(),
        used_percent: 80.0,
        stale: false,
    };
    assert_eq!(
        crate::tray::format_title_with_quota_in(
            Some(1.50),
            false,
            Some(&quota),
            OfficialQuotaDisplayMode::Remaining,
        ),
        "$1.50 · Claude 5 小时 剩 20%"
    );
    assert_eq!(
        crate::tray::format_title_with_quota(Some(1.50), false, Some(&quota)),
        "$1.50 · Claude 5 小时 80%"
    );
    let stale = official_quota::TightestQuota {
        stale: true,
        ..quota
    };
    assert_eq!(
        crate::tray::format_title_with_quota_in(
            Some(1.50),
            false,
            Some(&stale),
            OfficialQuotaDisplayMode::Remaining,
        ),
        "$1.50 · Claude 5 小时 剩 20%*"
    );
    let full = official_quota::TightestQuota {
        used_percent: 110.0,
        stale: false,
        ..stale
    };
    assert_eq!(
        crate::tray::format_title_with_quota_in(
            Some(1.50),
            false,
            Some(&full),
            OfficialQuotaDisplayMode::Remaining,
        ),
        "$1.50 · Claude 5 小时 剩 0%"
    );
}

#[test]
fn remaining_display_mode_does_not_retune_alert_thresholds() {
    let now = DateTime::parse_from_rfc3339("2026-08-18T12:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let config = OfficialQuotaConfig {
        display_mode: OfficialQuotaDisplayMode::Remaining,
        alert_thresholds: vec![80, 100],
        ..Default::default()
    };
    let (_, alerts) = official_quota::notify::prepare_notifications_with(
        official_quota::notify::NotifyState::default(),
        &alert_row(82.0),
        &config,
        now,
    );
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].threshold, 80);
    assert_eq!(alerts[0].used_percent, 82.0);

    let (_, quiet) = official_quota::notify::prepare_notifications_with(
        official_quota::notify::NotifyState::default(),
        &alert_row(25.0),
        &config,
        now,
    );
    assert!(quiet.is_empty());
}

#[test]
fn old_sqlite_cache_fills_known_periods_and_skips_rolling() {
    let conn = db::open_memory().unwrap();
    insert_windows(
        &conn,
        "claude",
        r#"[
            {"kind":"weekly_sonnet","label":"7 天 Sonnet","used_percent":10,"resets_at":"2026-08-25T00:00:00Z"},
            {"kind":"session_5h","label":"5 小时","used_percent":40,"resets_at":"2026-08-18T16:00:00Z"},
            {"kind":"session_5h","label":"无重置","used_percent":40}
        ]"#,
    );
    insert_windows(
        &conn,
        "opencode",
        r#"[
            {"kind":"session","label":"滚动","used_percent":10,"resets_at":"2026-08-18T16:00:00Z"},
            {"kind":"rolling","label":"滚动","used_percent":10,"resets_at":"2026-08-18T16:00:00Z"},
            {"kind":"weekly","label":"周","used_percent":20,"resets_at":"2026-08-25T00:00:00Z"}
        ]"#,
    );
    insert_windows(
        &conn,
        "acct:claude:ab",
        r#"[{"kind":"weekly_opus","label":"7 天 Opus","used_percent":8,"resets_at":"2026-08-25T00:00:00Z"}]"#,
    );

    let claude = db::load_official_quota_row(&conn, "claude")
        .unwrap()
        .unwrap();
    assert_eq!(claude.windows[0].window_seconds, Some(604_800));
    assert_eq!(claude.windows[1].window_seconds, Some(18_000));
    assert_eq!(claude.windows[2].window_seconds, None);

    let opencode = db::load_official_quota_row(&conn, "opencode")
        .unwrap()
        .unwrap();
    assert_eq!(opencode.windows[0].window_seconds, None);
    assert_eq!(opencode.windows[1].window_seconds, None);
    assert_eq!(opencode.windows[2].window_seconds, Some(604_800));

    let account = db::load_official_quota_row(&conn, "acct:claude:ab")
        .unwrap()
        .unwrap();
    assert_eq!(account.windows[0].window_seconds, Some(604_800));
}

#[test]
fn parsers_fill_fixed_periods_and_keep_upstream_seconds() {
    let codex = official_quota::codex_usage::parse_usage(
        r#"{"rate_limit":{
            "primary_window":{"used_percent":25.5,"limit_window_seconds":18000,"reset_at":1787500000},
            "secondary_window":{"used_percent":10,"limit_window_seconds":604800,"reset_at":1787500000}
        }}"#,
        &[],
        1_787_000_000,
    )
    .unwrap();
    assert_eq!(codex[0].window_seconds, Some(18_000));
    assert_eq!(codex[1].window_seconds, Some(604_800));

    let day = official_quota::codex_usage::parse_usage(
        r#"{"rate_limit":{"primary_window":{"used_percent":10,"limit_window_seconds":86400,"reset_at":1787500000}}}"#,
        &[],
        0,
    )
    .unwrap();
    assert_eq!(day[0].kind, "primary");
    assert_eq!(day[0].window_seconds, Some(86_400));

    let no_reset = official_quota::codex_usage::parse_usage(
        r#"{"rate_limit":{"primary_window":{"used_percent":10,"limit_window_seconds":18000}}}"#,
        &[],
        0,
    )
    .unwrap();
    assert_eq!(no_reset[0].window_seconds, None);

    let kimi = parse_quota(
        CustomQuotaPreset::KimiCode,
        &[r#"{"limits":[{"window":{"duration":300,"timeUnit":"TIME_UNIT_MINUTE"},"detail":{"limit":100,"used":20,"resetTime":"2026-08-18T16:00:00Z"}}]}"#],
    )
    .unwrap();
    assert_eq!(kimi[0].window_seconds, Some(18_000));

    let minimax = parse_quota(
        CustomQuotaPreset::MiniMaxCoding,
        &[r#"{"model_remains":[{
            "model_name":"general",
            "current_interval_status":1,
            "current_interval_remaining_percent":60,
            "start_time":1770000000,
            "end_time":1770018000,
            "current_weekly_status":1,
            "current_weekly_remaining_percent":80,
            "weekly_start_time":1769900000,
            "weekly_end_time":1770504800
        }]}"#],
    )
    .unwrap();
    assert_eq!(minimax[0].window_seconds, Some(18_000));
    assert_eq!(minimax[1].window_seconds, Some(604_800));

    let odd = parse_quota(
        CustomQuotaPreset::MiniMaxCoding,
        &[r#"{"model_remains":[{
            "model_name":"odd",
            "current_interval_status":1,
            "current_interval_remaining_percent":50,
            "start_time":1770000000,
            "end_time":1770000150
        }]}"#],
    )
    .unwrap();
    assert!(odd[0].kind.ends_with("allowance"));
    assert_eq!(odd[0].window_seconds, Some(150));

    let glm = parse_quota(
        CustomQuotaPreset::ZhipuCoding,
        &[r#"{"data":{"limits":[
            {"type":"TOKEN","unit":3,"number":5,"percentage":10,"nextResetTime":1772323200},
            {"type":"TOKEN","unit":6,"number":1,"percentage":20,"nextResetTime":1772323200},
            {"type":"TIME_LIMIT","percentage":5,"nextResetTime":1772323200}
        ]}}"#],
    )
    .unwrap();
    assert_eq!(glm[0].window_seconds, Some(18_000));
    assert_eq!(glm[1].window_seconds, Some(604_800));
    assert_eq!(glm[2].kind, "mcp_month");
    assert_eq!(glm[2].window_seconds, Some(2_419_200));

    let cursor = official_quota::cursor::parse_usage_summary(
        r#"{"billingCycleEnd":"2026-03-01T00:00:00Z","individualUsage":{"plan":{"totalPercentUsed":12},"onDemand":{"enabled":true,"used":20,"limit":100}}}"#,
    )
    .unwrap();
    assert_eq!(cursor[0].kind, "billing_cycle");
    assert_eq!(cursor[0].window_seconds, Some(2_419_200));
    assert_eq!(cursor[1].kind, "on_demand");
    assert_eq!(cursor[1].window_seconds, Some(2_419_200));

    let grok = official_quota::grok::parse_credits(
        r#"{"onDemandUsed":1,"onDemandCap":4,"currentPeriod":{"end":"2026-09-01T00:00:00Z"}}"#,
    )
    .unwrap();
    assert_eq!(grok[0].kind, "on_demand");
    assert_eq!(grok[0].window_seconds, Some(604_800));

    let copilot = official_quota::copilot::parse_usage(
        r#"{"quota_reset_date":"2026-09-01","quota_snapshots":{"premium_interactions":{"percent_remaining":20,"entitlement":100}}}"#,
    )
    .unwrap();
    assert_eq!(copilot[0].kind, "credits");
    assert_eq!(copilot[0].window_seconds, Some(2_678_400));

    let opencode = official_quota::opencode::parse_usage(
        r#"{"usage":{
            "rolling":{"percent":10,"resetsAt":"2026-08-18T16:00:00Z"},
            "weekly":{"percent":20,"resetsAt":"2026-08-25T00:00:00Z"},
            "monthly":{"percent":30,"resetsAt":"2026-03-01T00:00:00Z"}
        }}"#,
    )
    .unwrap();
    assert_eq!(opencode[0].kind, "session");
    assert_eq!(opencode[0].window_seconds, None);
    assert_eq!(opencode[1].window_seconds, Some(604_800));
    assert_eq!(opencode[2].window_seconds, Some(2_419_200));

    let claude = official_quota::claude::parse_statusline(
        r#"{"rate_limits":{"five_hour":{"used_percentage":40,"resets_at":"2026-08-18T16:00:00Z"},"seven_day":{"used_percentage":10,"resets_at":"2026-08-25T00:00:00Z"}}}"#,
    )
    .unwrap()
    .0;
    assert_eq!(claude[0].window_seconds, Some(18_000));
    assert_eq!(claude[1].window_seconds, Some(604_800));

    let devin = official_quota::devin::parse_user_status(
        r#"{"userStatus":{"planStatus":{"dailyQuotaRemainingPercent":50,"dailyQuotaResetAtUnix":1787500000,"weeklyQuotaRemainingPercent":80,"weeklyQuotaResetAtUnix":1787500000}}}"#,
    )
    .unwrap();
    assert_eq!(devin[0].window_seconds, Some(86_400));
    assert_eq!(devin[1].window_seconds, Some(604_800));
}

fn insert_windows(conn: &rusqlite::Connection, provider: &str, json: &str) {
    conn.execute(
        "INSERT INTO official_quota(provider, windows_json, captured_at, error)
         VALUES(?1, ?2, '2026-08-18T11:00:00Z', NULL)",
        [provider, json],
    )
    .unwrap();
}

fn alert_row(used: f64) -> OfficialQuotaDto {
    OfficialQuotaDto {
        rows: vec![OfficialQuotaRow {
            provider: "claude".into(),
            application: "Claude".into(),
            windows: vec![OfficialQuotaWindow {
                kind: "weekly".into(),
                label: "7 天".into(),
                used_percent: Some(used),
                resets_at: Some("2026-09-01T00:00:00Z".into()),
                ..Default::default()
            }],
            freshness: OfficialQuotaFreshness::Official,
            captured_at: Some("2026-08-18T12:00:00Z".into()),
            error: None,
            todo: None,
            plan: None,
            base_provider: None,
            account_label: None,
            is_active_local: false,
            has_profile_dir: false,
            last_switched_at: None,
            available_credits: None,
        }],
        alerts_enabled: true,
        stale_after_minutes: 10,
        undetected: Vec::new(),
        hidden_providers: Vec::new(),
        display_mode: OfficialQuotaDisplayMode::Remaining,
    }
}
