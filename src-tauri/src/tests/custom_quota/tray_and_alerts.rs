//! #88：自定义提供商接入托盘额度面板与额度告警。
//!
//! 接缝是 #81 预定好的：`visible_rows`（托盘瘦身）、`notify::prepare_notifications`
//! （80% / 100% 告警）、`tightest_window`（标题最紧一档，断言在 `rows.rs`）。
//! 喂 DTO / 配置，断言行的有无和告警的有无，不联网。

use super::resolved;
use crate::domain::{
    OfficialQuotaConfig, OfficialQuotaDto, OfficialQuotaFreshness, OfficialQuotaProvider,
    OfficialQuotaRow, OfficialQuotaWindow,
};
use crate::official_quota::custom::{self, CustomQuotaPreset};
use crate::official_quota::notify;
use crate::official_quota::{self as quota};
use crate::store as db;

fn percent_window(percent: f64, resets_at: Option<&str>) -> OfficialQuotaWindow {
    OfficialQuotaWindow {
        kind: "billing_cycle".into(),
        label: "总量".into(),
        used_percent: Some(percent),
        resets_at: resets_at.map(str::to_string),
        used_amount: Some(45.0),
        limit_amount: Some(50.0),
        currency: Some("USD".into()),
        ..Default::default()
    }
}

fn amount_only_window() -> OfficialQuotaWindow {
    OfficialQuotaWindow {
        kind: "billing_cycle".into(),
        label: "总量".into(),
        used_percent: None,
        resets_at: None,
        used_amount: Some(12.34),
        limit_amount: None,
        currency: Some("USD".into()),
        ..Default::default()
    }
}

fn custom_row(windows: Vec<OfficialQuotaWindow>) -> OfficialQuotaRow {
    OfficialQuotaRow {
        provider: "custom:a3f9c1".into(),
        application: "公司的中转".into(),
        windows,
        freshness: OfficialQuotaFreshness::Official,
        captured_at: Some("2026-08-24T12:00:00+00:00".into()),
        error: None,
        todo: None,
        plan: None,
        base_provider: None,
        account_label: None,
        is_active_local: false,
        has_profile_dir: false,
        last_switched_at: None,
        available_credits: None,
    }
}

fn dto(rows: Vec<OfficialQuotaRow>, alerts_enabled: bool) -> OfficialQuotaDto {
    OfficialQuotaDto {
        rows,
        alerts_enabled,
        stale_after_minutes: 10,
        undetected: Vec::new(),
        hidden_providers: Vec::new(),
        display_mode: crate::domain::OfficialQuotaDisplayMode::Used,
    }
}

fn alerts_of(quota: &OfficialQuotaDto) -> Vec<notify::QuotaAlert> {
    notify::prepare_notifications(notify::NotifyState::default(), quota).1
}

// -------------------------------------------------- 托盘额度面板

/// 托盘按 `hidden_providers` 瘦身，那份名单只来自首页「配置显示」。
/// 自定义提供商刻意不进那个面板，因此把内置账号全藏起来，它仍然要出现。
#[test]
fn tray_keeps_enabled_custom_providers_when_every_builtin_account_is_hidden() {
    let conn = db::open_memory().unwrap();
    let now = chrono::Utc::now();
    quota::apply_fetch_results(
        &conn,
        [(
            "custom:a3f9c1".to_string(),
            Ok((vec![percent_window(38.0, None)], now.to_rfc3339()).into()),
        )],
    )
    .unwrap();

    let hidden: Vec<String> = OfficialQuotaProvider::ALL
        .iter()
        .map(|provider| provider.as_str().to_string())
        .collect();
    let snapshot = quota::load_dto(
        &conn,
        &OfficialQuotaConfig {
            alerts_enabled: true,
            hidden_providers: hidden.clone(),
            ..Default::default()
        },
        &[resolved("custom:a3f9c1", "公司的中转")],
        now,
    );
    // `load_dto` 本身不过滤：设置页还要看到被藏的内置账号。托盘才走 `visible_rows`。
    let shown = quota::visible_rows(snapshot.rows, &hidden);
    assert_eq!(shown.len(), 1, "内置全藏之后托盘里应该只剩自定义那一行");
    assert_eq!(shown[0].provider, "custom:a3f9c1");
    assert_eq!(shown[0].application, "公司的中转");
}

/// 「启用的」才进托盘：关掉的那条连 DTO 行都不占，托盘自然看不见。
#[test]
fn tray_does_not_show_a_disabled_custom_provider() {
    let conn = db::open_memory().unwrap();
    let mut off = resolved("custom:a3f9c1", "备用中转");
    off.config.enabled = false;
    let snapshot = quota::load_dto(
        &conn,
        &OfficialQuotaConfig::default(),
        std::slice::from_ref(&off),
        chrono::Utc::now(),
    );
    let shown = quota::visible_rows(snapshot.rows, &[]);
    assert!(!shown.iter().any(|row| row.provider == "custom:a3f9c1"));
}

// -------------------------------------------------- 80% / 100% 告警

#[test]
fn custom_percent_windows_alert_at_80_and_dedupe_like_builtin_accounts() {
    let quota = dto(
        vec![custom_row(vec![percent_window(
            82.0,
            Some("2026-09-01T00:00:00+00:00"),
        )])],
        true,
    );
    let (state, alerts) = notify::prepare_notifications(notify::NotifyState::default(), &quota);
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].provider, "公司的中转");
    assert_eq!(alerts[0].label, "总量");
    assert_eq!(alerts[0].threshold, 80);
    assert_eq!(alerts[0].used_percent, 82.0);

    let (_, again) = notify::prepare_notifications(state.clone(), &quota);
    assert!(again.is_empty(), "同一重置周期不该重复提醒");

    let mut hundred = quota.clone();
    hundred.rows[0].windows[0].used_percent = Some(100.0);
    let (_, crossed) = notify::prepare_notifications(state, &hundred);
    assert_eq!(crossed.len(), 1);
    assert_eq!(crossed[0].threshold, 100);
}

/// OpenAI 兼容计费给得出百分比、给不出重置时间。有百分比就该走 80%/100%。
#[test]
fn custom_percent_windows_without_a_reset_time_still_alert() {
    let conn = db::open_memory().unwrap();
    let now = chrono::Utc::now();
    let windows = custom::parse_quota(
        CustomQuotaPreset::OpenAiCompatible,
        &[r#"{"hard_limit_usd":50}"#, r#"{"total_usage":4500}"#],
    )
    .unwrap();
    assert_eq!(windows[0].used_percent, Some(90.0));
    assert_eq!(windows[0].resets_at, None);
    quota::apply_fetch_results(
        &conn,
        [(
            "custom:a3f9c1".to_string(),
            Ok((windows, now.to_rfc3339()).into()),
        )],
    )
    .unwrap();

    let snapshot = quota::load_dto(
        &conn,
        &OfficialQuotaConfig::default(),
        &[resolved("custom:a3f9c1", "公司的中转")],
        now,
    );
    let alerts = alerts_of(&snapshot);
    assert_eq!(alerts.len(), 1, "90% 的自定义窗口即使没有重置时间也该提醒");
    assert_eq!(alerts[0].provider, "公司的中转");
    assert_eq!(alerts[0].threshold, 80);
}

/// 没有重置时间的百分比窗记住上次用量。一次性下跌至少 5 个点就清空已通知档位，
/// 下跌当次不补报仍满足的档；之后再跨过才重新提醒。
#[test]
fn custom_percent_without_reset_alerts_again_after_a_five_point_drop() {
    let quota = dto(vec![custom_row(vec![percent_window(90.0, None)])], true);
    let (state, first) = notify::prepare_notifications(notify::NotifyState::default(), &quota);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].threshold, 80);

    let mut dipped = quota.clone();
    dipped.rows[0].windows[0].used_percent = Some(86.0);
    let (state, still) = notify::prepare_notifications(state, &dipped);
    assert!(still.is_empty(), "跌不到 5 个点不清空已通知档");

    let mut recharged = dipped;
    recharged.rows[0].windows[0].used_percent = Some(10.0);
    let (state, quiet) = notify::prepare_notifications(state, &recharged);
    assert!(quiet.is_empty(), "下跌当次不补报");

    let mut back = recharged;
    back.rows[0].windows[0].used_percent = Some(90.0);
    let (_, again) = notify::prepare_notifications(state, &back);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].threshold, 80);
}

#[test]
fn low_balance_alerts_once_and_rearms_after_the_balance_rises() {
    let mut window = OfficialQuotaWindow {
        kind: "balance".into(),
        label: "余额".into(),
        remaining_amount: Some(4.0),
        currency: Some("CNY".into()),
        low_balance_threshold: Some(10.0),
        ..Default::default()
    };
    let quota = dto(vec![custom_row(vec![window.clone()])], true);
    let (state, first) = notify::prepare_notifications(notify::NotifyState::default(), &quota);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].kind, notify::QuotaAlertKind::LowBalance);

    let (state, again) = notify::prepare_notifications(state, &quota);
    assert!(again.is_empty(), "余额还在阈值下不再报");

    window.remaining_amount = Some(10.0);
    let holding = dto(vec![custom_row(vec![window.clone()])], true);
    let (state, equal) = notify::prepare_notifications(state, &holding);
    assert!(equal.is_empty(), "等于阈值保持已提醒");

    window.remaining_amount = Some(12.0);
    let restored = dto(vec![custom_row(vec![window.clone()])], true);
    let (state, cleared) = notify::prepare_notifications(state, &restored);
    assert!(cleared.is_empty());

    window.remaining_amount = Some(9.0);
    let fallen = dto(vec![custom_row(vec![window])], true);
    let (_, rearmed) = notify::prepare_notifications(state, &fallen);
    assert_eq!(rearmed.len(), 1);
    assert_eq!(rearmed[0].kind, notify::QuotaAlertKind::LowBalance);
}

fn balance_window(amount: f64, currency: &str) -> OfficialQuotaWindow {
    OfficialQuotaWindow {
        kind: "balance".into(),
        label: "余额".into(),
        remaining_amount: Some(amount),
        currency: Some(currency.into()),
        low_balance_threshold: Some(10.0),
        ..Default::default()
    }
}

#[test]
fn two_currency_balances_latch_separately() {
    let quota = dto(
        vec![custom_row(vec![
            balance_window(2.0, "USD"),
            balance_window(18.5, "CNY"),
        ])],
        true,
    );
    let (state, first) = notify::prepare_notifications(notify::NotifyState::default(), &quota);
    assert_eq!(first.len(), 1, "只有低于阈值的币种该报");
    assert_eq!(first[0].kind, notify::QuotaAlertKind::LowBalance);
    let (_, again) = notify::prepare_notifications(state, &quota);
    assert!(again.is_empty(), "另一币种高于阈值，不能把已报的锁清掉");
}

#[test]
fn low_balance_clear_is_persisted_so_the_next_dip_alerts_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notify.json");
    let config = OfficialQuotaConfig::default();
    let now = "2026-08-24T12:00:00Z".parse().unwrap();
    let low = dto(vec![custom_row(vec![balance_window(4.0, "CNY")])], true);
    let first =
        notify::check_and_notify_with_sink(&low, &config, &path, now, |_, _, _| {}).unwrap();
    assert_eq!(first.len(), 1);
    let high = dto(vec![custom_row(vec![balance_window(12.0, "CNY")])], true);
    let cleared =
        notify::check_and_notify_with_sink(&high, &config, &path, now, |_, _, _| {}).unwrap();
    assert!(cleared.is_empty());
    let again =
        notify::check_and_notify_with_sink(&low, &config, &path, now, |_, _, _| {}).unwrap();
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].kind, notify::QuotaAlertKind::LowBalance);
}

#[test]
fn open_ended_percent_rearm_is_persisted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notify.json");
    let config = OfficialQuotaConfig::default();
    let now = "2026-08-24T12:00:00Z".parse().unwrap();
    let high = dto(vec![custom_row(vec![percent_window(90.0, None)])], true);
    let first =
        notify::check_and_notify_with_sink(&high, &config, &path, now, |_, _, _| {}).unwrap();
    assert_eq!(first.len(), 1);
    let low = dto(vec![custom_row(vec![percent_window(10.0, None)])], true);
    let dipped =
        notify::check_and_notify_with_sink(&low, &config, &path, now, |_, _, _| {}).unwrap();
    assert!(dipped.is_empty());
    let again =
        notify::check_and_notify_with_sink(&high, &config, &path, now, |_, _, _| {}).unwrap();
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].threshold, 80);
}

#[test]
fn amount_only_custom_windows_do_not_alert() {
    let quota = dto(vec![custom_row(vec![amount_only_window()])], true);
    assert!(
        alerts_of(&quota).is_empty(),
        "算不出百分比的窗口天然不参与 80%/100% 告警"
    );
}

/// 内置账号给不出重置时间的窗口（Cursor Auto 那种）仍然跳过——
/// 否则升级后会把一堆长期 100% 的 Auto 窗一次弹完。放宽只针对自定义。
#[test]
fn builtin_percent_windows_without_a_reset_time_still_do_not_alert() {
    let quota = dto(
        vec![OfficialQuotaRow {
            provider: "cursor".into(),
            application: "Cursor".into(),
            windows: vec![percent_window(100.0, None)],
            freshness: OfficialQuotaFreshness::Official,
            captured_at: Some("2026-08-24T12:00:00+00:00".into()),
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
        true,
    );
    assert!(alerts_of(&quota).is_empty());
}

#[test]
fn alerts_master_switch_also_gates_custom_providers() {
    let quota = dto(
        vec![custom_row(vec![percent_window(
            100.0,
            Some("2026-09-01T00:00:00+00:00"),
        )])],
        false,
    );
    assert!(
        alerts_of(&quota).is_empty(),
        "关掉额度告警总开关之后自定义提供商同样不该提醒"
    );
}

// -------------------------------------------------- 托盘标题最紧一档（补一条与告警对照的）

/// 95% 的自定义余额会告警，但不会抢走托盘标题。两件事必须同时成立：
/// 告警看的是「快断了」，标题看的是「最快撞线且会自己重置」。
#[test]
fn a_hot_custom_balance_alerts_but_does_not_steal_the_tray_title() {
    let conn = db::open_memory().unwrap();
    let now = chrono::Utc::now();
    quota::apply_fetch_results(
        &conn,
        [
            (
                OfficialQuotaProvider::Claude.as_str().to_string(),
                Ok((
                    vec![OfficialQuotaWindow {
                        kind: "session_5h".into(),
                        label: "5 小时".into(),
                        used_percent: Some(42.0),
                        resets_at: Some("2026-08-24T17:00:00+00:00".into()),
                        ..Default::default()
                    }],
                    now.to_rfc3339(),
                )
                    .into()),
            ),
            (
                "custom:a3f9c1".to_string(),
                Ok((
                    custom::parse_quota(
                        CustomQuotaPreset::OpenAiCompatible,
                        &[r#"{"hard_limit_usd":50}"#, r#"{"total_usage":4750}"#],
                    )
                    .unwrap(),
                    now.to_rfc3339(),
                )
                    .into()),
            ),
        ],
    )
    .unwrap();

    let snapshot = quota::load_dto(
        &conn,
        &OfficialQuotaConfig::default(),
        &[resolved("custom:a3f9c1", "公司的中转")],
        now,
    );
    let alerts = alerts_of(&snapshot);
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].provider, "公司的中转");
    assert_eq!(alerts[0].threshold, 80);

    let tightest = quota::tightest_window(&snapshot).unwrap();
    assert_eq!(tightest.provider, "Claude");
    assert_eq!(tightest.used_percent, 42.0);
}
