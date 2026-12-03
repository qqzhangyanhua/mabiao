use crate::test_support::*;

#[test]
fn local_month_filter_starts_at_first_of_month_local_midnight() {
    let now = Local
        .with_ymd_and_hms(2026, 8, 17, 19, 22, 30)
        .single()
        .expect("fixed local time");
    let filter = budget::local_month_filter(now);
    let from = filter.from.expect("from");
    let to = filter.to.expect("to");
    assert!(from.ends_with('Z'), "{from}");
    assert!(to.ends_with('Z'), "{to}");

    let from_local = chrono::DateTime::parse_from_rfc3339(&from)
        .unwrap()
        .with_timezone(&Local);
    assert_eq!(
        from_local.date_naive(),
        chrono::NaiveDate::from_ymd_opt(2026, 8, 1).unwrap()
    );
    assert_eq!(
        from_local.time(),
        NaiveTime::from_hms_milli_opt(0, 0, 0, 0).unwrap()
    );

    let to_local = chrono::DateTime::parse_from_rfc3339(&to)
        .unwrap()
        .with_timezone(&Local);
    assert_eq!(to_local.date_naive(), now.date_naive());
    assert_eq!(
        to_local.time().num_seconds_from_midnight(),
        19 * 3600 + 22 * 60 + 30
    );
}

#[test]
fn budget_status_scopes_cost_to_the_current_calendar_month() {
    let now = Local::now();
    let conn = store::open_memory().unwrap();

    let mut this_month = rec(
        &now.with_timezone(&Utc)
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        Source::Claude,
        "claude-sonnet-5",
        "anthropic",
        "/proj",
        "s1",
        1000,
    );
    this_month.native_cost = Some(30.0);

    // 40 天前无论如何都落在上个自然月之前，不应计入本月预算。
    let mut last_month = rec(
        &(now - chrono::Duration::days(40))
            .with_timezone(&Utc)
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj",
        "s2",
        2000,
    );
    last_month.native_cost = Some(999.0);

    store::insert_records(&conn, &[this_month, last_month]).unwrap();

    let config = BudgetConfig {
        monthly_usd: Some(100.0),
        ..Default::default()
    };
    let dto = budget::status(&conn, &PriceTable::default(), &config, now).unwrap();

    assert_eq!(dto.month, now.format("%Y-%m").to_string());
    assert_eq!(dto.days_elapsed, now.day() as i64);
    assert!(dto.days_in_month >= 28 && dto.days_in_month <= 31);
    assert!((dto.month_to_date_cost - 30.0).abs() < 1e-9);
    assert!(!dto.unpriced);
    assert_eq!(dto.monthly_budget, Some(100.0));
    assert!((dto.percent_used.unwrap() - 30.0).abs() < 1e-9);
    // 预测费用按日均线性外推到月末，应不小于已产生的费用。
    assert!(dto.projected_month_cost.unwrap() >= dto.month_to_date_cost);
    assert_eq!(dto.thresholds, vec![50, 80, 100]);
}

#[test]
fn budget_status_without_a_configured_budget_has_no_percentages() {
    let now = Local::now();
    let conn = store::open_memory().unwrap();
    let config = BudgetConfig::default();
    let dto = budget::status(&conn, &PriceTable::default(), &config, now).unwrap();
    assert_eq!(dto.monthly_budget, None);
    assert_eq!(dto.percent_used, None);
    assert_eq!(dto.percent_projected, None);
}

#[test]
fn thresholds_to_notify_only_returns_reached_and_unreported_ones() {
    assert_eq!(budget::thresholds_to_notify(45.0, &[]), Vec::<u32>::new());
    assert_eq!(budget::thresholds_to_notify(55.0, &[]), vec![50]);
    assert_eq!(budget::thresholds_to_notify(85.0, &[50]), vec![80]);
    assert_eq!(budget::thresholds_to_notify(120.0, &[50, 80]), vec![100]);
    assert_eq!(
        budget::thresholds_to_notify(120.0, &[50, 80, 100]),
        Vec::<u32>::new()
    );
}

#[test]
fn budget_config_round_trips_through_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("budget.json");
    assert_eq!(budget::load_config(&path), BudgetConfig::default());

    let config = BudgetConfig {
        monthly_usd: Some(42.5),
        ..Default::default()
    };
    budget::save_config(&path, &config).unwrap();
    assert_eq!(budget::load_config(&path), config);
}

#[test]
fn should_check_budget_skips_missing_or_non_positive_limits() {
    assert!(!budget::should_check_budget(&BudgetConfig::default()));
    assert!(!budget::should_check_budget(&BudgetConfig {
        monthly_usd: Some(0.0),
        ..Default::default()
    }));
    assert!(!budget::should_check_budget(&BudgetConfig {
        monthly_usd: Some(-10.0),
        ..Default::default()
    }));
    assert!(budget::should_check_budget(&BudgetConfig {
        monthly_usd: Some(20.0),
        ..Default::default()
    }));
    assert!(budget::should_check_budget(&BudgetConfig {
        daily_usd: Some(5.0),
        ..Default::default()
    }));
    assert!(budget::should_check_budget(&BudgetConfig {
        weekly_usd: Some(30.0),
        ..Default::default()
    }));
}

#[test]
fn prepare_notifications_emits_each_threshold_once_in_the_same_month() {
    let empty = budget::NotifyState::default();
    let (after_50, crossed) = budget::prepare_notifications(empty, "2026-08", 50.0);
    assert_eq!(crossed, vec![50]);
    assert_eq!(after_50.month, "2026-08");
    assert_eq!(after_50.notified, vec![50]);

    let (after_repeat, crossed) = budget::prepare_notifications(after_50.clone(), "2026-08", 55.0);
    assert!(crossed.is_empty());
    assert_eq!(after_repeat, after_50);

    let (after_80, crossed) = budget::prepare_notifications(after_50, "2026-08", 80.0);
    assert_eq!(crossed, vec![80]);
    assert_eq!(after_80.notified, vec![50, 80]);

    let (after_100, crossed) = budget::prepare_notifications(after_80, "2026-08", 120.0);
    assert_eq!(crossed, vec![100]);
    assert_eq!(after_100.notified, vec![50, 80, 100]);

    let (after_all, crossed) = budget::prepare_notifications(after_100.clone(), "2026-08", 150.0);
    assert!(crossed.is_empty());
    assert_eq!(after_all, after_100);
}

#[test]
fn prepare_notifications_resets_notified_thresholds_on_month_change() {
    let last_month = budget::NotifyState {
        month: "2026-07".into(),
        notified: vec![50, 80, 100],
        ..Default::default()
    };
    let (next, crossed) = budget::prepare_notifications(last_month, "2026-08", 52.0);
    assert_eq!(crossed, vec![50]);
    assert_eq!(next.month, "2026-08");
    assert_eq!(next.notified, vec![50]);
}

#[test]
fn notify_state_round_trips_through_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("budget-notify.json");
    assert_eq!(
        budget::load_notify_state(&path),
        budget::NotifyState::default()
    );

    let state = budget::NotifyState {
        month: "2026-08".into(),
        notified: vec![50, 80],
        ..Default::default()
    };
    budget::save_notify_state(&path, &state).unwrap();
    assert_eq!(budget::load_notify_state(&path), state);
}

#[test]
fn legacy_budget_config_and_notify_state_deserialize_backward_compatibly() {
    let dir = tempfile::tempdir().unwrap();
    let cfg_path = dir.path().join("budget.json");
    std::fs::write(&cfg_path, r#"{"monthly_usd": 42.5}"#).unwrap();
    let loaded = budget::load_config(&cfg_path);
    assert_eq!(loaded.monthly_usd, Some(42.5));
    assert_eq!(loaded.daily_usd, None);
    assert_eq!(loaded.weekly_usd, None);
    assert!(loaded.alert_thresholds.is_empty());
    assert!(!loaded.projected_overrun_alert);
    assert!(loaded.sub_budgets.is_empty());
    assert_eq!(loaded.display_currency_symbol, None);
    assert_eq!(loaded.display_currency_rate, None);

    let notify_path = dir.path().join("budget_notify_state.json");
    std::fs::write(&notify_path, r#"{"month":"2026-08","notified":[50]}"#).unwrap();
    let state = budget::load_notify_state(&notify_path);
    assert_eq!(state.month, "2026-08");
    assert_eq!(state.notified, vec![50]);
    assert!(state.scopes.is_empty());
}

#[test]
fn multi_dimensional_budgets_and_custom_thresholds_dedupe_per_period() {
    use crate::domain::{BudgetPeriod, BudgetScopeDimension, SubBudgetRule};

    let day1 = Local
        .with_ymd_and_hms(2026, 8, 12, 14, 0, 0)
        .single()
        .unwrap();
    let conn = store::open_memory().unwrap();
    let ts_day1 = day1
        .with_timezone(&Utc)
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);

    let mut r1 = rec(
        &ts_day1,
        Source::Claude,
        "claude-sonnet-5",
        "anthropic",
        "/proj-a",
        "s1",
        1000,
    );
    r1.native_cost = Some(7.0);
    let mut r2 = rec(
        &ts_day1,
        Source::Codex,
        "gpt-5",
        "official",
        "/proj-b",
        "s2",
        1000,
    );
    r2.native_cost = Some(3.0);
    store::insert_records(&conn, &[r1, r2]).unwrap();

    let config = BudgetConfig {
        monthly_usd: Some(100.0),
        daily_usd: Some(10.0),
        weekly_usd: Some(15.0),
        alert_thresholds: vec![60, 90],
        projected_overrun_alert: false,
        sub_budgets: vec![
            SubBudgetRule {
                id: "sub-claude".into(),
                dimension: BudgetScopeDimension::Source,
                target: "claude".into(),
                period: BudgetPeriod::Day,
                limit_usd: 10.0,
            },
            SubBudgetRule {
                id: "sub-proj-a".into(),
                dimension: BudgetScopeDimension::Project,
                target: "/proj-a".into(),
                period: BudgetPeriod::Month,
                limit_usd: 10.0,
            },
        ],
        display_currency_symbol: Some("¥".into()),
        display_currency_rate: Some(7.0),
    };

    let dir = tempfile::tempdir().unwrap();
    let state_path = dir.path().join("notify.json");
    let mut bodies = Vec::new();
    let alerts = budget::check_and_notify_with_sink(
        &conn,
        &PriceTable::default(),
        &config,
        &state_path,
        day1,
        |_, body| bodies.push(body.to_string()),
    )
    .unwrap();
    // 触发：day (100% -> 90), week (66.7% -> 60), sub-claude (70% -> 60), sub-proj-a (70% -> 60)
    let scopes: Vec<&str> = alerts.iter().map(|a| a.scope.as_str()).collect();
    assert!(scopes.contains(&"day"), "{scopes:?}");
    assert!(scopes.contains(&"week"), "{scopes:?}");
    assert!(scopes.contains(&"sub:sub-claude"), "{scopes:?}");
    assert!(scopes.contains(&"sub:sub-proj-a"), "{scopes:?}");
    assert!(!scopes.contains(&"month"), "10% 未达 60%：{scopes:?}");
    assert!(
        bodies.iter().any(|b| b.contains("¥70.00")),
        "通知应按展示汇率换算显示：{bodies:?}"
    );

    // 同一天再跑：全部去重静默
    let repeat = budget::check_and_notify_with_sink(
        &conn,
        &PriceTable::default(),
        &config,
        &state_path,
        day1,
        |_, _| {},
    )
    .unwrap();
    assert!(repeat.is_empty());

    // 跨到第二天（同一周同一月），新增花费 $7 -> 日预算与日维度子预算重新提醒，周/月去重不重弹
    let day2 = Local
        .with_ymd_and_hms(2026, 8, 13, 10, 0, 0)
        .single()
        .unwrap();
    let ts_day2 = day2
        .with_timezone(&Utc)
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let mut r3 = rec(
        &ts_day2,
        Source::Claude,
        "claude-sonnet-5",
        "anthropic",
        "/proj-c",
        "s3",
        1000,
    );
    r3.native_cost = Some(7.0);
    store::insert_records(&conn, &[r3]).unwrap();

    let next_day_alerts = budget::check_and_notify_with_sink(
        &conn,
        &PriceTable::default(),
        &config,
        &state_path,
        day2,
        |_, _| {},
    )
    .unwrap();
    let next_scopes: Vec<&str> = next_day_alerts.iter().map(|a| a.scope.as_str()).collect();
    assert!(
        next_scopes.contains(&"day"),
        "跨日应重置日预算去重：{next_scopes:?}"
    );
    assert!(
        next_scopes.contains(&"sub:sub-claude"),
        "跨日应重置日维度子预算去重：{next_scopes:?}"
    );
    assert!(
        next_scopes.contains(&"week"),
        "本周累计 $17/$15 跨过 90% 档位：{next_scopes:?}"
    );
    assert!(
        !next_scopes.contains(&"sub:sub-proj-a"),
        "月维度项目子预算未变且已报过 60%：{next_scopes:?}"
    );
}

#[test]
fn projected_overrun_alert_requires_at_least_five_days_and_fires_once_per_month() {
    let conn = store::open_memory().unwrap();
    let day4 = Local
        .with_ymd_and_hms(2026, 8, 4, 12, 0, 0)
        .single()
        .unwrap();
    let ts = day4
        .with_timezone(&Utc)
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let mut r1 = rec(
        &ts,
        Source::Claude,
        "claude-sonnet-5",
        "anthropic",
        "/proj",
        "s1",
        1000,
    );
    // 月预算 $100，第 4 天花 $20 -> 线性预测 20/4*31 = $155 (>=100%)，但未满 5 天不提醒
    r1.native_cost = Some(20.0);
    store::insert_records(&conn, &[r1]).unwrap();

    let config = BudgetConfig {
        monthly_usd: Some(100.0),
        alert_thresholds: vec![90],
        projected_overrun_alert: true,
        ..Default::default()
    };
    let dir = tempfile::tempdir().unwrap();
    let state_path = dir.path().join("notify.json");

    let early = budget::check_and_notify_with_sink(
        &conn,
        &PriceTable::default(),
        &config,
        &state_path,
        day4,
        |_, _| {},
    )
    .unwrap();
    assert!(early.is_empty(), "月初第 4 天不应触发月末超支预测提醒");

    // 第 5 天：20/5*31 = $124 >= $100 -> 触发一次 projected_overrun
    let day5 = Local
        .with_ymd_and_hms(2026, 8, 5, 12, 0, 0)
        .single()
        .unwrap();
    let fired = budget::check_and_notify_with_sink(
        &conn,
        &PriceTable::default(),
        &config,
        &state_path,
        day5,
        |_, _| {},
    )
    .unwrap();
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].scope, "projected_overrun");

    // 第 6 天仍预计超支：同一自然月内不再重复提醒
    let day6 = Local
        .with_ymd_and_hms(2026, 8, 6, 12, 0, 0)
        .single()
        .unwrap();
    let repeat = budget::check_and_notify_with_sink(
        &conn,
        &PriceTable::default(),
        &config,
        &state_path,
        day6,
        |_, _| {},
    )
    .unwrap();
    assert!(repeat.is_empty(), "同月内超支预测应只提醒一次");
}
