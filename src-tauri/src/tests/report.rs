use crate::domain::{
    CursorUsageEvent, ReportCardId, ReportChronotypeId, ReportDto, ReportInsight,
    ReportLateNightKind, ReportPeriod, ReportPeriodKind, ReportPersonaId, ReportPersonaTrait,
    ReportTopSessionBy, ReportWeekdayBalanceId,
};
use crate::test_support::*;
use chrono::{DateTime, Local, NaiveDate};

fn day(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("valid date")
}

fn now_on(date: NaiveDate) -> DateTime<Local> {
    let naive = date.and_hms_opt(15, 0, 0).expect("valid time");
    naive
        .and_local_timezone(Local)
        .earliest()
        .or_else(|| naive.and_local_timezone(Local).latest())
        .expect("local time")
}

fn week(offset: u32) -> ReportPeriod {
    ReportPeriod {
        kind: ReportPeriodKind::Week,
        offset,
        include_current: false,
        from: None,
        to: None,
    }
}

fn week_current() -> ReportPeriod {
    ReportPeriod {
        kind: ReportPeriodKind::Week,
        offset: 0,
        include_current: true,
        from: None,
        to: None,
    }
}

fn month(offset: u32) -> ReportPeriod {
    ReportPeriod {
        kind: ReportPeriodKind::Month,
        offset,
        include_current: false,
        from: None,
        to: None,
    }
}

fn month_current() -> ReportPeriod {
    ReportPeriod {
        kind: ReportPeriodKind::Month,
        offset: 0,
        include_current: true,
        from: None,
        to: None,
    }
}

fn year(offset: u32) -> ReportPeriod {
    ReportPeriod {
        kind: ReportPeriodKind::Year,
        offset,
        include_current: false,
        from: None,
        to: None,
    }
}

fn year_current() -> ReportPeriod {
    ReportPeriod {
        kind: ReportPeriodKind::Year,
        offset: 0,
        include_current: true,
        from: None,
        to: None,
    }
}

fn custom(from: &str, to: &str) -> ReportPeriod {
    ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        include_current: false,
        from: Some(from.to_string()),
        to: Some(to.to_string()),
    }
}

fn build_err(period: ReportPeriod) -> String {
    let conn = store::open_memory().unwrap();
    crate::report::build(&conn, &PriceTable::default(), period, now()).unwrap_err()
}

fn usage(
    date: NaiveDate,
    hour: u32,
    min: u32,
    sec: u32,
    session_id: &str,
    total: i64,
) -> crate::domain::UsageRecord {
    rec(
        &local_time_iso(date, hour, min, sec),
        Source::Claude,
        "claude-sonnet-5",
        "anthropic",
        "/proj/a",
        session_id,
        total,
    )
}

/// 固定「现在」为 2026-08-19（周三）：当前周从 8/17 一开始，最近结束的完整周是 8/10–8/16。
fn now() -> DateTime<Local> {
    now_on(day(2026, 8, 19))
}

fn build_with(
    records: &[crate::domain::UsageRecord],
    period: ReportPeriod,
) -> crate::domain::ReportDto {
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, records).unwrap();
    crate::report::build(&conn, &PriceTable::default(), period, now()).unwrap()
}

fn night_share(dto: &ReportDto) -> (i64, i64, i64) {
    for insight in &dto.insights {
        if let ReportInsight::NightShare {
            night_tokens,
            total_tokens,
            pct,
        } = insight
        {
            return (*night_tokens, *total_tokens, *pct);
        }
    }
    panic!("expected night_share, got {:?}", dto.insights);
}

fn peak_hours(dto: &ReportDto) -> (u8, u8) {
    for insight in &dto.insights {
        if let ReportInsight::PeakHours {
            start_hour,
            end_hour,
        } = insight
        {
            return (*start_hour, *end_hour);
        }
    }
    panic!("expected peak_hours, got {:?}", dto.insights);
}

fn busiest_day(dto: &ReportDto) -> u8 {
    for insight in &dto.insights {
        if let ReportInsight::BusiestDay { weekday } = insight {
            return *weekday;
        }
    }
    panic!("expected busiest_day, got {:?}", dto.insights);
}

fn top_session(dto: &ReportDto) -> &ReportInsight {
    for insight in &dto.insights {
        if matches!(insight, ReportInsight::TopSession { .. }) {
            return insight;
        }
    }
    panic!("expected top_session, got {:?}", dto.insights);
}

fn with_cost(mut record: crate::domain::UsageRecord, cost: f64) -> crate::domain::UsageRecord {
    record.native_cost = Some(cost);
    record
}

fn with_project(
    mut record: crate::domain::UsageRecord,
    project: &str,
) -> crate::domain::UsageRecord {
    record.project = project.to_string();
    record
}

fn day_tokens(dto: &ReportDto) -> Vec<(&str, i64)> {
    dto.days
        .iter()
        .map(|point| (point.date.as_str(), point.total_tokens))
        .collect()
}

fn source_shares(dto: &ReportDto) -> Vec<(&str, i64)> {
    dto.sources
        .iter()
        .map(|slice| (slice.name.as_str(), slice.pct))
        .collect()
}

/// `has_data` 时七个槽位都必须有当期值：总量、作息两条、最忙一天、来源、模型、最贵/最多会话、七根柱。
fn assert_seven_slots(dto: &ReportDto) {
    assert!(dto.has_data, "有消耗记录时必须 has_data");
    assert!(dto.totals.session_count >= 1, "至少一条会话");
    assert_eq!(dto.days.len(), 7, "按天必须铺满周一到周日");
    assert!(
        !dto.sources.is_empty(),
        "来源占比不能空：{sources:?}",
        sources = dto.sources
    );
    assert_eq!(
        dto.sources.iter().map(|slice| slice.pct).sum::<i64>(),
        100,
        "来源占比必须合成 100%"
    );
    assert!(
        !dto.models.is_empty() && dto.models.len() <= 3,
        "模型有几条列几条、最多三条：{models:?}",
        models = dto.models
    );
    let _ = night_share(dto);
    let _ = peak_hours(dto);
    let _ = busiest_day(dto);
    let _ = top_session(dto);
}

fn usage_named(
    date: NaiveDate,
    hour: u32,
    source: Source,
    model: &str,
    session_id: &str,
    total: i64,
) -> crate::domain::UsageRecord {
    rec(
        &local_time_iso(date, hour, 0, 0),
        source,
        model,
        "anthropic",
        "/proj/a",
        session_id,
        total,
    )
}

#[test]
fn offset_zero_is_last_complete_local_week() {
    let dto = build_with(&[], week(0));
    assert_eq!(dto.period_kind, ReportPeriodKind::Week);
    assert_eq!(dto.offset, 0);
    assert_eq!(dto.start_date, "2026-08-10");
    assert_eq!(dto.end_date, "2026-08-16");
    assert!(!dto.has_data);
    assert!(dto.insights.is_empty());
    assert!(dto.cursor_account.is_none());
}

#[test]
fn offset_one_is_the_week_before_last_complete() {
    let dto = build_with(&[], week(1));
    assert_eq!(dto.start_date, "2026-08-03");
    assert_eq!(dto.end_date, "2026-08-09");
}

#[test]
fn month_offset_zero_is_last_complete_calendar_month() {
    let dto = build_with(&[], month(0));
    assert_eq!(dto.period_kind, ReportPeriodKind::Month);
    assert_eq!(dto.start_date, "2026-07-01");
    assert_eq!(dto.end_date, "2026-07-31");
}

#[test]
fn week_bounds_include_monday_midnight_and_exclude_next_monday() {
    let monday = day(2026, 8, 10);
    let sunday = day(2026, 8, 16);
    let next_monday = day(2026, 8, 17);
    let prev_sunday = day(2026, 8, 9);
    let records = vec![
        usage(monday, 0, 0, 0, "in-start", 10),
        usage(monday, 1, 0, 0, "in-morning", 20),
        usage(sunday, 23, 0, 0, "in-evening", 40),
        usage(sunday, 23, 59, 59, "in-end", 80),
        usage(next_monday, 0, 0, 0, "out-next", 700),
        usage(prev_sunday, 23, 59, 59, "out-prev", 800),
    ];
    let dto = build_with(&records, week(0));
    assert!(dto.has_data);
    assert_eq!(dto.totals.total_tokens, 150);
    assert_eq!(dto.totals.session_count, 4);
}

#[test]
fn in_progress_current_week_is_not_addressable_at_offset_zero() {
    let current_monday = day(2026, 8, 17);
    let records = vec![
        usage(current_monday, 10, 0, 0, "current", 999),
        usage(day(2026, 8, 19), 12, 0, 0, "today", 50),
    ];
    let dto = build_with(&records, week(0));
    assert!(!dto.has_data);
    assert_eq!(dto.totals.total_tokens, 0);
}

#[test]
fn empty_period_returns_has_data_false_with_zero_totals() {
    let records = vec![usage(day(2026, 7, 1), 12, 0, 0, "july", 100)];
    let dto = build_with(&records, week(0));
    assert!(!dto.has_data);
    assert_eq!(dto.totals.total_tokens, 0);
    assert_eq!(dto.totals.input_tokens, 0);
    assert_eq!(dto.totals.session_count, 0);
    assert_eq!(dto.totals.cost, None);
    assert!(dto.insights.is_empty());
    assert!(dto.sources.is_empty());
    assert!(dto.models.is_empty());
    assert_eq!(
        day_tokens(&dto),
        vec![
            ("2026-08-10", 0),
            ("2026-08-11", 0),
            ("2026-08-12", 0),
            ("2026-08-13", 0),
            ("2026-08-14", 0),
            ("2026-08-15", 0),
            ("2026-08-16", 0),
        ]
    );
}

#[test]
fn zero_token_record_still_sets_has_data() {
    let record = usage(day(2026, 8, 12), 12, 0, 0, "zero", 0);
    let dto = build_with(&[record], week(0));
    assert!(dto.has_data);
    assert_eq!(dto.totals.total_tokens, 0);
    assert!(matches!(
        top_session(&dto),
        ReportInsight::TopSession {
            by: ReportTopSessionBy::Tokens,
            total_tokens: 0,
            ..
        }
    ));
}

#[test]
fn totals_sum_token_dimensions_and_native_cost() {
    let mut record = usage(day(2026, 8, 12), 14, 0, 0, "dims", 0);
    record.input_tokens = 10;
    record.output_tokens = 20;
    record.cache_read_tokens = 30;
    record.cache_creation_tokens = 40;
    record.reasoning_tokens = 5;
    record.total_tokens = 105;
    record.native_cost = Some(1.25);
    let dto = build_with(&[record], week(0));
    assert!(dto.has_data);
    assert_eq!(dto.totals.input_tokens, 10);
    assert_eq!(dto.totals.output_tokens, 20);
    assert_eq!(dto.totals.cache_read_tokens, 30);
    assert_eq!(dto.totals.cache_creation_tokens, 40);
    assert_eq!(dto.totals.reasoning_tokens, 5);
    assert_eq!(dto.totals.total_tokens, 105);
    assert_eq!(dto.totals.cost, Some(1.25));
}

#[test]
fn cursor_account_usage_does_not_change_report_totals() {
    let records = vec![usage(day(2026, 8, 12), 12, 0, 0, "local", 100)];
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    store::upsert_cursor_account_events(
        &conn,
        &[CursorUsageEvent {
            occurred_at: local_time_iso(day(2026, 8, 12), 12, 0, 0),
            model: "gpt-5".into(),
            input_tokens: 999_999,
            output_tokens: 999_999,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            is_headless: false,
        }],
    )
    .unwrap();
    let dto = crate::report::build(&conn, &PriceTable::default(), week(0), now()).unwrap();
    assert_eq!(dto.totals.total_tokens, 100);
    assert_eq!(dto.totals.session_count, 1);
    assert_eq!(
        dto.cursor_account.as_ref().map(|row| row.total_tokens),
        Some(1_999_998)
    );
    let (night_tokens, total_tokens, _) = night_share(&dto);
    assert_eq!(night_tokens, 0);
    assert_eq!(total_tokens, 100);
    assert_eq!(
        day_tokens(&dto),
        vec![
            ("2026-08-10", 0),
            ("2026-08-11", 0),
            ("2026-08-12", 100),
            ("2026-08-13", 0),
            ("2026-08-14", 0),
            ("2026-08-15", 0),
            ("2026-08-16", 0),
        ]
    );
}

#[test]
fn insight_payload_has_no_natural_language_fields() {
    let insights = [
        ReportInsight::NightShare {
            night_tokens: 1,
            total_tokens: 10,
            pct: 10,
        },
        ReportInsight::PeakHours {
            start_hour: 22,
            end_hour: 2,
        },
        ReportInsight::BusiestDay { weekday: 2 },
        ReportInsight::TopSession {
            by: ReportTopSessionBy::Cost,
            source: "claude".into(),
            session_id: "s1".into(),
            project: Some("/proj/a".into()),
            project_alias: Some("Project-01".into()),
            cost: Some(1.5),
            total_tokens: 20,
        },
    ];
    for insight in insights {
        let value = serde_json::to_value(&insight).unwrap();
        let obj = value.as_object().expect("object");
        for banned in ["headline", "comment", "label", "text", "copy"] {
            assert!(!obj.contains_key(banned), "{value} 不得含 {banned}");
        }
        assert!(obj.get("kind").and_then(|v| v.as_str()).is_some());
    }
}

#[test]
fn same_local_hour_across_days_is_merged_into_night_share() {
    let monday = day(2026, 8, 10);
    let tuesday = day(2026, 8, 11);
    let records = vec![
        usage(monday, 3, 0, 0, "night-1", 10),
        usage(tuesday, 3, 15, 0, "night-2", 20),
        usage(tuesday, 14, 0, 0, "afternoon", 70),
    ];
    let dto = build_with(&records, week(0));
    let (night_tokens, total_tokens, pct) = night_share(&dto);
    assert_eq!(night_tokens, 30);
    assert_eq!(total_tokens, 100);
    assert_eq!(pct, 30);
}

#[test]
fn night_share_is_zero_when_no_tokens_land_before_six() {
    let records = vec![
        usage(day(2026, 8, 12), 6, 0, 0, "six", 40),
        usage(day(2026, 8, 12), 22, 0, 0, "evening", 60),
    ];
    let dto = build_with(&records, week(0));
    let (night_tokens, total_tokens, pct) = night_share(&dto);
    assert_eq!(night_tokens, 0);
    assert_eq!(total_tokens, 100);
    assert_eq!(pct, 0);
}

#[test]
fn night_share_is_all_when_every_token_is_before_six() {
    let records = vec![
        usage(day(2026, 8, 12), 0, 0, 0, "midnight", 25),
        usage(day(2026, 8, 13), 5, 59, 0, "almost-six", 75),
    ];
    let dto = build_with(&records, week(0));
    let (night_tokens, total_tokens, pct) = night_share(&dto);
    assert_eq!(night_tokens, 100);
    assert_eq!(total_tokens, 100);
    assert_eq!(pct, 100);
}

#[test]
fn night_share_pct_clamps_sub_one_percent_up_to_one() {
    let records = vec![
        usage(day(2026, 8, 12), 2, 0, 0, "night", 1),
        usage(day(2026, 8, 12), 14, 0, 0, "day", 999),
    ];
    let dto = build_with(&records, week(0));
    let (night_tokens, total_tokens, pct) = night_share(&dto);
    assert_eq!(night_tokens, 1);
    assert_eq!(total_tokens, 1000);
    assert_eq!(pct, 1);
}

#[test]
fn night_share_pct_clamps_over_ninety_nine_down_to_ninety_nine() {
    let records = vec![
        usage(day(2026, 8, 12), 2, 0, 0, "night", 996),
        usage(day(2026, 8, 12), 14, 0, 0, "day", 4),
    ];
    let dto = build_with(&records, week(0));
    let (night_tokens, total_tokens, pct) = night_share(&dto);
    assert_eq!(night_tokens, 996);
    assert_eq!(total_tokens, 1000);
    assert_eq!(pct, 99);
}

#[test]
fn peak_hours_uses_four_hour_window_wrapping_midnight() {
    let records = vec![
        usage(day(2026, 8, 12), 22, 0, 0, "h22", 10),
        usage(day(2026, 8, 12), 23, 0, 0, "h23", 10),
        usage(day(2026, 8, 13), 0, 0, 0, "h0", 10),
        usage(day(2026, 8, 13), 1, 0, 0, "h1", 10),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(peak_hours(&dto), (22, 2));
}

#[test]
fn peak_hours_tie_takes_the_earlier_start_hour() {
    let records = vec![usage(day(2026, 8, 12), 14, 0, 0, "only", 80)];
    let dto = build_with(&records, week(0));
    assert_eq!(peak_hours(&dto), (11, 15));
}

#[test]
fn records_outside_the_period_do_not_enter_hour_of_day() {
    let records = vec![
        usage(day(2026, 8, 9), 3, 0, 0, "prev-night", 500),
        usage(day(2026, 8, 12), 3, 0, 0, "in-night", 10),
        usage(day(2026, 8, 12), 14, 0, 0, "in-day", 90),
        usage(day(2026, 8, 17), 3, 0, 0, "next-night", 500),
    ];
    let dto = build_with(&records, week(0));
    let (night_tokens, total_tokens, pct) = night_share(&dto);
    assert_eq!(night_tokens, 10);
    assert_eq!(total_tokens, 100);
    assert_eq!(pct, 10);
}

#[test]
fn hour_of_day_uses_local_timezone_not_utc() {
    // 本地 03:00。UTC+8 机器上对应前一天 19:00Z；若误按 UTC 小时归桶就不会进深夜。
    let records = vec![
        usage(day(2026, 8, 12), 3, 0, 0, "local-night", 40),
        usage(day(2026, 8, 12), 15, 0, 0, "local-day", 60),
    ];
    let dto = build_with(&records, week(0));
    let (night_tokens, total_tokens, pct) = night_share(&dto);
    assert_eq!(night_tokens, 40);
    assert_eq!(total_tokens, 100);
    assert_eq!(pct, 40);
}

#[test]
fn week_days_keep_zero_bars_for_days_without_usage() {
    let records = vec![
        usage(day(2026, 8, 10), 10, 0, 0, "mon", 10),
        usage(day(2026, 8, 12), 11, 0, 0, "wed", 50),
        usage(day(2026, 8, 14), 9, 0, 0, "fri", 20),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(
        day_tokens(&dto),
        vec![
            ("2026-08-10", 10),
            ("2026-08-11", 0),
            ("2026-08-12", 50),
            ("2026-08-13", 0),
            ("2026-08-14", 20),
            ("2026-08-15", 0),
            ("2026-08-16", 0),
        ]
    );
}

#[test]
fn busiest_day_is_the_local_calendar_day_with_most_tokens() {
    let records = vec![
        usage(day(2026, 8, 10), 10, 0, 0, "mon", 10),
        usage(day(2026, 8, 12), 11, 0, 0, "wed-a", 30),
        usage(day(2026, 8, 12), 16, 0, 0, "wed-b", 20),
        usage(day(2026, 8, 14), 9, 0, 0, "fri", 20),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(busiest_day(&dto), 2);
}

#[test]
fn busiest_day_tie_takes_the_earlier_day() {
    let records = vec![
        usage(day(2026, 8, 10), 10, 0, 0, "mon", 40),
        usage(day(2026, 8, 14), 9, 0, 0, "fri", 40),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(busiest_day(&dto), 0);
}

#[test]
fn single_day_with_data_keeps_seven_bars_and_that_weekday() {
    let records = vec![usage(day(2026, 8, 13), 14, 0, 0, "thu", 80)];
    let dto = build_with(&records, week(0));
    assert_eq!(
        day_tokens(&dto),
        vec![
            ("2026-08-10", 0),
            ("2026-08-11", 0),
            ("2026-08-12", 0),
            ("2026-08-13", 80),
            ("2026-08-14", 0),
            ("2026-08-15", 0),
            ("2026-08-16", 0),
        ]
    );
    assert_eq!(busiest_day(&dto), 3);
}

#[test]
fn daily_series_uses_local_calendar_day_not_utc_date_prefix() {
    // 本地周一 00:30。UTC+8 上 occurred_at 前缀是周日；误按 UTC 日切会错位。
    let records = vec![usage(day(2026, 8, 10), 0, 30, 0, "monday-early", 25)];
    let dto = build_with(&records, week(0));
    assert_eq!(
        day_tokens(&dto),
        vec![
            ("2026-08-10", 25),
            ("2026-08-11", 0),
            ("2026-08-12", 0),
            ("2026-08-13", 0),
            ("2026-08-14", 0),
            ("2026-08-15", 0),
            ("2026-08-16", 0),
        ]
    );
    assert_eq!(busiest_day(&dto), 0);
}

#[test]
fn single_source_is_one_hundred_percent() {
    let records = vec![
        usage(day(2026, 8, 12), 10, 0, 0, "a", 40),
        usage(day(2026, 8, 13), 11, 0, 0, "b", 60),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(source_shares(&dto), vec![("claude", 100)]);
}

#[test]
fn source_share_keeps_every_positive_source_as_integer_pct_summing_to_100() {
    let records = vec![
        usage_named(
            day(2026, 8, 12),
            10,
            Source::Claude,
            "claude-sonnet-5",
            "c",
            50,
        ),
        usage_named(day(2026, 8, 12), 11, Source::Codex, "gpt-5", "x", 30),
        usage_named(day(2026, 8, 13), 9, Source::Grok, "grok-4", "g", 20),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(
        source_shares(&dto),
        vec![("claude", 50), ("codex", 30), ("grok", 20)]
    );
    assert_eq!(dto.sources.iter().map(|slice| slice.pct).sum::<i64>(), 100);
}

#[test]
fn source_share_omits_zero_token_sources_and_ignores_records_outside_period() {
    let records = vec![
        usage_named(
            day(2026, 8, 12),
            10,
            Source::Claude,
            "claude-sonnet-5",
            "in",
            80,
        ),
        usage_named(day(2026, 8, 12), 11, Source::Codex, "gpt-5", "zero", 0),
        usage_named(day(2026, 8, 9), 10, Source::Pi, "pi-model", "prev", 900),
        usage_named(day(2026, 8, 17), 10, Source::Grok, "grok-4", "next", 900),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(source_shares(&dto), vec![("claude", 100)]);
}

#[test]
fn source_share_largest_remainder_keeps_three_equal_slices_at_100() {
    let records = vec![
        usage_named(
            day(2026, 8, 12),
            10,
            Source::Claude,
            "claude-sonnet-5",
            "c",
            1,
        ),
        usage_named(day(2026, 8, 12), 11, Source::Codex, "gpt-5", "x", 1),
        usage_named(day(2026, 8, 12), 12, Source::Pi, "pi-model", "p", 1),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(
        source_shares(&dto),
        vec![("claude", 34), ("codex", 33), ("pi", 33)]
    );
}

#[test]
fn cursor_account_usage_does_not_change_source_share() {
    let records = vec![usage(day(2026, 8, 12), 12, 0, 0, "local", 100)];
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    store::upsert_cursor_account_events(
        &conn,
        &[CursorUsageEvent {
            occurred_at: local_time_iso(day(2026, 8, 12), 12, 0, 0),
            model: "gpt-5".into(),
            input_tokens: 999_999,
            output_tokens: 999_999,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            is_headless: false,
        }],
    )
    .unwrap();
    let dto = crate::report::build(&conn, &PriceTable::default(), week(0), now()).unwrap();
    assert_eq!(source_shares(&dto), vec![("claude", 100)]);
    assert_eq!(dto.models, vec!["claude-sonnet-5".to_string()]);
    assert_eq!(
        dto.cursor_account.as_ref().map(|row| row.models.as_slice()),
        Some(["gpt-5".to_string()].as_slice())
    );
}

#[test]
fn model_rank_keeps_at_most_three_by_tokens_desc() {
    let records = vec![
        usage_named(day(2026, 8, 12), 10, Source::Claude, "opus", "a", 40),
        usage_named(day(2026, 8, 12), 11, Source::Codex, "gpt-5", "b", 30),
        usage_named(day(2026, 8, 13), 9, Source::Grok, "grok-4", "c", 20),
        usage_named(day(2026, 8, 13), 10, Source::Pi, "pi-mini", "d", 10),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(
        dto.models,
        vec![
            "opus".to_string(),
            "gpt-5".to_string(),
            "grok-4".to_string()
        ]
    );
}

#[test]
fn model_rank_lists_however_many_exist_when_fewer_than_three() {
    let records = vec![usage(day(2026, 8, 12), 10, 0, 0, "only", 80)];
    let dto = build_with(&records, week(0));
    assert_eq!(dto.models, vec!["claude-sonnet-5".to_string()]);
}

#[test]
fn model_rank_omits_zero_token_models() {
    let records = vec![
        usage_named(day(2026, 8, 12), 10, Source::Claude, "opus", "a", 80),
        usage_named(day(2026, 8, 12), 11, Source::Codex, "gpt-5", "b", 0),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(dto.models, vec!["opus".to_string()]);
}

#[test]
fn model_rank_skips_unlabeled_and_fills_from_named() {
    let records = vec![
        usage_named(day(2026, 8, 12), 10, Source::Factory, "", "a", 100),
        usage_named(day(2026, 8, 12), 11, Source::Codex, "gpt-5", "b", 50),
        usage_named(day(2026, 8, 13), 9, Source::Grok, "grok-4", "c", 40),
        usage_named(day(2026, 8, 13), 10, Source::Pi, "pi-mini", "d", 30),
        usage_named(day(2026, 8, 13), 11, Source::Claude, "opus", "e", 20),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(
        dto.models,
        vec![
            "gpt-5".to_string(),
            "grok-4".to_string(),
            "pi-mini".to_string()
        ]
    );
}

#[test]
fn model_rank_omits_the_slot_when_every_model_is_unlabeled() {
    let records = vec![
        usage_named(day(2026, 8, 12), 10, Source::Factory, "", "a", 80),
        usage_named(day(2026, 8, 12), 11, Source::Kimi, "", "b", 40),
    ];
    let dto = build_with(&records, week(0));
    assert!(dto.has_data);
    assert!(dto.models.is_empty());
}

#[test]
fn top_session_is_the_highest_cost_session_even_when_it_has_fewer_tokens() {
    let records = vec![
        with_cost(
            with_project(
                usage_named(
                    day(2026, 8, 12),
                    10,
                    Source::Claude,
                    "opus",
                    "cheap-tokens",
                    90,
                ),
                "/proj/cheap",
            ),
            1.0,
        ),
        with_cost(
            with_project(
                usage_named(day(2026, 8, 13), 11, Source::Codex, "gpt-5", "dear", 10),
                "/proj/dear",
            ),
            4.2,
        ),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(
        top_session(&dto),
        &ReportInsight::TopSession {
            by: ReportTopSessionBy::Cost,
            source: "codex".into(),
            session_id: "dear".into(),
            project: Some("/proj/dear".into()),
            project_alias: Some("Project-02".into()),
            cost: Some(4.2),
            total_tokens: 10,
        }
    );
}

#[test]
fn top_session_falls_back_to_most_tokens_when_unpriced() {
    let records = vec![
        usage_named(day(2026, 8, 12), 10, Source::Claude, "opus", "small", 10),
        usage_named(day(2026, 8, 13), 11, Source::Codex, "gpt-5", "big", 90),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(
        top_session(&dto),
        &ReportInsight::TopSession {
            by: ReportTopSessionBy::Tokens,
            source: "codex".into(),
            session_id: "big".into(),
            project: Some("/proj/a".into()),
            project_alias: Some("Project-01".into()),
            cost: None,
            total_tokens: 90,
        }
    );
}

#[test]
fn top_session_falls_back_to_tokens_when_all_costs_are_zero() {
    let records = vec![
        with_cost(
            usage_named(
                day(2026, 8, 12),
                10,
                Source::Claude,
                "opus",
                "zero-small",
                10,
            ),
            0.0,
        ),
        with_cost(
            usage_named(day(2026, 8, 13), 11, Source::Codex, "gpt-5", "zero-big", 90),
            0.0,
        ),
    ];
    let dto = build_with(&records, week(0));
    match top_session(&dto) {
        ReportInsight::TopSession {
            by,
            session_id,
            cost,
            total_tokens,
            ..
        } => {
            assert_eq!(*by, ReportTopSessionBy::Tokens);
            assert_eq!(session_id, "zero-big");
            assert_eq!(*cost, Some(0.0));
            assert_eq!(*total_tokens, 90);
        }
        other => panic!("expected top_session, got {other:?}"),
    }
}

#[test]
fn top_session_omits_blank_project() {
    let records = vec![with_cost(
        with_project(
            usage_named(day(2026, 8, 12), 10, Source::Claude, "opus", "s1", 80),
            "  ",
        ),
        1.5,
    )];
    let dto = build_with(&records, week(0));
    match top_session(&dto) {
        ReportInsight::TopSession { project, .. } => assert_eq!(*project, None),
        other => panic!("expected top_session, got {other:?}"),
    }
}

#[test]
fn top_session_ignores_sessions_outside_the_period() {
    let records = vec![
        with_cost(
            with_project(
                usage_named(day(2026, 8, 9), 10, Source::Claude, "opus", "prev", 10),
                "/proj/prev",
            ),
            99.0,
        ),
        with_cost(
            with_project(
                usage_named(day(2026, 8, 12), 10, Source::Codex, "gpt-5", "in", 50),
                "/proj/in",
            ),
            1.5,
        ),
        with_cost(
            with_project(
                usage_named(day(2026, 8, 17), 10, Source::Grok, "grok-4", "next", 10),
                "/proj/next",
            ),
            88.0,
        ),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(
        top_session(&dto),
        &ReportInsight::TopSession {
            by: ReportTopSessionBy::Cost,
            source: "codex".into(),
            session_id: "in".into(),
            project: Some("/proj/in".into()),
            project_alias: Some("Project-01".into()),
            cost: Some(1.5),
            total_tokens: 50,
        }
    );
}

#[test]
fn cursor_account_usage_does_not_become_top_session() {
    let records = vec![with_cost(
        usage_named(day(2026, 8, 12), 12, Source::Claude, "opus", "local", 100),
        1.25,
    )];
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    store::upsert_cursor_account_events(
        &conn,
        &[CursorUsageEvent {
            occurred_at: local_time_iso(day(2026, 8, 12), 12, 0, 0),
            model: "gpt-5".into(),
            input_tokens: 999_999,
            output_tokens: 999_999,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            is_headless: false,
        }],
    )
    .unwrap();
    let dto = crate::report::build(&conn, &PriceTable::default(), week(0), now()).unwrap();
    assert_eq!(
        top_session(&dto),
        &ReportInsight::TopSession {
            by: ReportTopSessionBy::Cost,
            source: "claude".into(),
            session_id: "local".into(),
            project: Some("/proj/a".into()),
            project_alias: Some("Project-01".into()),
            cost: Some(1.25),
            total_tokens: 100,
        }
    );
    assert!(dto.cursor_account.is_some());
}

#[test]
fn cursor_account_overlays_rhythm_heatmap_without_mutating_local_kpis() {
    let records = vec![usage_named(
        day(2026, 8, 12),
        12,
        Source::Claude,
        "opus",
        "local",
        100,
    )];
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    store::upsert_cursor_account_events(
        &conn,
        &[
            // 仅 Cursor 活跃的日期（本机无消耗记录）
            CursorUsageEvent {
                occurred_at: local_time_iso(day(2026, 8, 10), 14, 0, 0),
                model: "claude-4.5-sonnet".into(),
                input_tokens: 400,
                output_tokens: 100,
                cache_read_tokens: 0,
                cache_creation_tokens: 0,
                is_headless: false,
            },
            // 与本机同日且 Cursor 用量更大
            CursorUsageEvent {
                occurred_at: local_time_iso(day(2026, 8, 12), 15, 0, 0),
                model: "claude-4.5-sonnet".into(),
                input_tokens: 200,
                output_tokens: 100,
                cache_read_tokens: 0,
                cache_creation_tokens: 0,
                is_headless: false,
            },
        ],
    )
    .unwrap();

    let dto = crate::report::build(&conn, &PriceTable::default(), week(0), now()).unwrap();

    // 核心总量、来源与节奏本机口径保持纯本机消耗记录不变
    assert_eq!(dto.totals.total_tokens, 100);
    assert_eq!(dto.sources.len(), 1);
    assert_eq!(dto.sources[0].name, "claude");
    let rhythm = dto.wrapped.rhythm.as_ref().expect("rhythm present");
    assert_eq!(rhythm.active_days, 1);
    assert_eq!(rhythm.days[0].total_tokens, 0);
    assert_eq!(rhythm.days[2].total_tokens, 100);
    assert_eq!(rhythm.days[2].top_source.as_deref(), Some("claude"));
    assert_eq!(rhythm.days[2].sources.len(), 1);
    assert_eq!(rhythm.days[2].sources[0].source, "claude");
    assert_eq!(rhythm.days[2].sources[0].total_tokens, 100);

    // 热力图叠加层正确点亮 Cursor 日并标记主力来源，同时保留当日多来源明细
    let hm = rhythm
        .heatmap_days
        .as_ref()
        .expect("cursor heatmap overlay present");
    assert_eq!(hm[0].date, "2026-08-10");
    assert_eq!(hm[0].total_tokens, 500);
    assert_eq!(hm[0].top_source.as_deref(), Some("cursor"));
    assert!(hm[0].level > 0);
    assert_eq!(hm[2].date, "2026-08-12");
    assert_eq!(hm[2].total_tokens, 400);
    assert_eq!(hm[2].top_source.as_deref(), Some("cursor"));
    assert_eq!(
        hm[2]
            .sources
            .iter()
            .map(|s| (s.source.as_str(), s.total_tokens))
            .collect::<Vec<_>>(),
        vec![("cursor", 300), ("claude", 100)]
    );
}

#[test]
fn rhythm_day_sources_keep_secondary_sources_and_sub_one_percent_share_slice() {
    let records = vec![
        usage_named(day(2026, 8, 12), 10, Source::Codex, "gpt-5", "x1", 99_600),
        usage_named(
            day(2026, 8, 12),
            11,
            Source::Claude,
            "claude-sonnet-5",
            "c1",
            400,
        ),
        usage_named(day(2026, 8, 12), 12, Source::Grok, "grok-4", "g0", 0),
    ];
    let dto = build_with(&records, week(0));
    assert_eq!(source_shares(&dto), vec![("codex", 100), ("claude", 0)]);
    let rhythm = dto.wrapped.rhythm.as_ref().expect("rhythm present");
    let day_12 = rhythm
        .days
        .iter()
        .find(|d| d.date == "2026-08-12")
        .expect("2026-08-12 present");
    assert_eq!(day_12.top_source.as_deref(), Some("codex"));
    assert_eq!(
        day_12
            .sources
            .iter()
            .map(|s| (s.source.as_str(), s.total_tokens))
            .collect::<Vec<_>>(),
        vec![("codex", 99_600), ("claude", 400)]
    );
}

#[test]
fn cursor_account_usage_outside_period_is_omitted() {
    let records = vec![usage(day(2026, 8, 12), 12, 0, 0, "local", 100)];
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    store::upsert_cursor_account_events(
        &conn,
        &[CursorUsageEvent {
            occurred_at: local_time_iso(day(2026, 8, 17), 12, 0, 0),
            model: "gpt-5".into(),
            input_tokens: 80,
            output_tokens: 20,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            is_headless: false,
        }],
    )
    .unwrap();
    let dto = crate::report::build(&conn, &PriceTable::default(), week(0), now()).unwrap();
    assert!(dto.has_data);
    assert!(dto.cursor_account.is_none());
}

#[test]
fn cursor_account_only_does_not_set_has_data() {
    let conn = store::open_memory().unwrap();
    store::upsert_cursor_account_events(
        &conn,
        &[CursorUsageEvent {
            occurred_at: local_time_iso(day(2026, 8, 12), 12, 0, 0),
            model: "gpt-5".into(),
            input_tokens: 80,
            output_tokens: 20,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            is_headless: false,
        }],
    )
    .unwrap();
    let dto = crate::report::build(&conn, &PriceTable::default(), week(0), now()).unwrap();
    assert!(!dto.has_data);
    assert_eq!(dto.totals.total_tokens, 0);
    assert_eq!(
        dto.cursor_account.as_ref().map(|row| row.total_tokens),
        Some(100)
    );
    assert_eq!(
        dto.cursor_account.as_ref().map(|row| row.event_count),
        Some(1)
    );
}

#[test]
fn single_usage_record_fills_all_seven_slots() {
    let dto = build_with(&[usage(day(2026, 8, 12), 14, 0, 0, "only", 80)], week(0));
    assert_seven_slots(&dto);
    assert_eq!(dto.totals.total_tokens, 80);
    assert_eq!(dto.totals.cost, None);
    assert_eq!(dto.totals.session_count, 1);
    assert_eq!(
        day_tokens(&dto),
        vec![
            ("2026-08-10", 0),
            ("2026-08-11", 0),
            ("2026-08-12", 80),
            ("2026-08-13", 0),
            ("2026-08-14", 0),
            ("2026-08-15", 0),
            ("2026-08-16", 0),
        ]
    );
    assert_eq!(busiest_day(&dto), 2);
    assert_eq!(source_shares(&dto), vec![("claude", 100)]);
    assert_eq!(dto.models, vec!["claude-sonnet-5".to_string()]);
    assert_eq!(night_share(&dto), (0, 80, 0));
    assert_eq!(peak_hours(&dto), (11, 15));
    assert!(matches!(
        top_session(&dto),
        ReportInsight::TopSession {
            by: ReportTopSessionBy::Tokens,
            session_id,
            total_tokens: 80,
            ..
        } if session_id == "only"
    ));
}

#[test]
fn single_day_of_usage_fills_all_seven_slots() {
    let records = vec![
        usage(day(2026, 8, 13), 10, 0, 0, "thu-a", 30),
        usage(day(2026, 8, 13), 16, 0, 0, "thu-b", 50),
    ];
    let dto = build_with(&records, week(0));
    assert_seven_slots(&dto);
    assert_eq!(dto.totals.total_tokens, 80);
    assert_eq!(
        day_tokens(&dto)
            .iter()
            .filter(|(_, tokens)| *tokens > 0)
            .count(),
        1
    );
    assert_eq!(busiest_day(&dto), 3);
}

#[test]
fn single_source_and_model_fills_all_seven_slots() {
    let records = vec![
        usage(day(2026, 8, 10), 11, 0, 0, "mon", 20),
        usage(day(2026, 8, 12), 14, 0, 0, "wed", 60),
    ];
    let dto = build_with(&records, week(0));
    assert_seven_slots(&dto);
    assert_eq!(source_shares(&dto), vec![("claude", 100)]);
    assert_eq!(dto.models, vec!["claude-sonnet-5".to_string()]);
}

#[test]
fn zero_cost_period_fills_all_seven_slots() {
    let unpriced = build_with(&[usage(day(2026, 8, 12), 14, 0, 0, "free", 80)], week(0));
    assert_seven_slots(&unpriced);
    assert_eq!(unpriced.totals.cost, None);
    assert!(matches!(
        top_session(&unpriced),
        ReportInsight::TopSession {
            by: ReportTopSessionBy::Tokens,
            ..
        }
    ));

    let zero_native = build_with(
        &[with_cost(
            usage(day(2026, 8, 12), 14, 0, 0, "zero", 80),
            0.0,
        )],
        week(0),
    );
    assert_seven_slots(&zero_native);
    assert_eq!(zero_native.totals.cost, Some(0.0));
    assert!(matches!(
        top_session(&zero_native),
        ReportInsight::TopSession {
            by: ReportTopSessionBy::Tokens,
            cost: Some(0.0),
            ..
        }
    ));
}

#[test]
fn night_share_extremes_still_fill_all_seven_slots() {
    let none = build_with(&[usage(day(2026, 8, 12), 14, 0, 0, "day", 80)], week(0));
    assert_seven_slots(&none);
    assert_eq!(night_share(&none), (0, 80, 0));

    let all = build_with(&[usage(day(2026, 8, 12), 3, 0, 0, "night", 80)], week(0));
    assert_seven_slots(&all);
    assert_eq!(night_share(&all), (80, 80, 100));
    assert_eq!(peak_hours(&all), (0, 4));
}

#[test]
fn stacked_sparse_and_extreme_values_still_fill_all_seven_slots() {
    // 一条凌晨记录：单日、单来源、单模型、不能定价、深夜 100%。
    let dto = build_with(&[usage(day(2026, 8, 12), 3, 0, 0, "only", 80)], week(0));
    assert_seven_slots(&dto);
    assert_eq!(dto.totals.total_tokens, 80);
    assert_eq!(dto.totals.cost, None);
    assert_eq!(dto.totals.session_count, 1);
    assert_eq!(busiest_day(&dto), 2);
    assert_eq!(source_shares(&dto), vec![("claude", 100)]);
    assert_eq!(dto.models, vec!["claude-sonnet-5".to_string()]);
    assert_eq!(night_share(&dto), (80, 80, 100));
    assert_eq!(peak_hours(&dto), (0, 4));
    assert!(matches!(
        top_session(&dto),
        ReportInsight::TopSession {
            by: ReportTopSessionBy::Tokens,
            session_id,
            project: Some(project),
            cost: None,
            total_tokens: 80,
            ..
        } if session_id == "only" && project == "/proj/a"
    ));
    assert_eq!(
        day_tokens(&dto),
        vec![
            ("2026-08-10", 0),
            ("2026-08-11", 0),
            ("2026-08-12", 80),
            ("2026-08-13", 0),
            ("2026-08-14", 0),
            ("2026-08-15", 0),
            ("2026-08-16", 0),
        ]
    );
}

#[test]
fn custom_range_is_inclusive_and_fills_every_local_day() {
    let records = vec![
        usage(day(2026, 8, 1), 10, 0, 0, "d1", 10),
        usage(day(2026, 8, 13), 23, 59, 59, "d13", 20),
        usage(day(2026, 7, 31), 23, 59, 59, "before", 700),
        usage(day(2026, 8, 14), 0, 0, 0, "after", 800),
    ];
    let dto = build_with(&records, custom("2026-08-01", "2026-08-13"));
    assert_eq!(dto.period_kind, ReportPeriodKind::Custom);
    assert_eq!(dto.start_date, "2026-08-01");
    assert_eq!(dto.end_date, "2026-08-13");
    assert_eq!(dto.days.len(), 13);
    assert_eq!(dto.days[0].date, "2026-08-01");
    assert_eq!(dto.days[12].date, "2026-08-13");
    assert_eq!(dto.totals.total_tokens, 30);
    assert_eq!(dto.totals.session_count, 2);
}

#[test]
fn custom_can_include_today() {
    let records = vec![usage(day(2026, 8, 19), 12, 0, 0, "today", 50)];
    let dto = build_with(&records, custom("2026-08-19", "2026-08-19"));
    assert!(dto.has_data);
    assert_eq!(dto.start_date, "2026-08-19");
    assert_eq!(dto.end_date, "2026-08-19");
    assert_eq!(dto.days.len(), 1);
    assert_eq!(dto.totals.total_tokens, 50);
}

#[test]
fn custom_rejects_missing_inverted_future_and_overlong_ranges() {
    assert!(build_err(ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        include_current: false,
        from: None,
        to: Some("2026-08-13".into()),
    })
    .contains("起始日"));
    assert!(build_err(custom("2026-08-13", "2026-08-01")).contains("起始日不能晚于结束日"));
    assert!(build_err(custom("2026-08-01", "2026-08-20")).contains("结束日不能晚于今天"));
    assert!(build_err(custom("2026-08-20", "2026-08-20")).contains("起始日不能晚于今天"));
    assert!(build_err(custom("2025-08-18", "2026-08-19")).contains("区间最多 366 天"));
    assert!(build_err(custom("2026-08-99", "2026-08-13")).contains("无法解析日期"));
}

#[test]
fn report_period_deserializes_without_from_to() {
    let period: ReportPeriod =
        serde_json::from_str(r#"{"kind":"week","offset":0}"#).expect("legacy payload");
    assert_eq!(period.kind, ReportPeriodKind::Week);
    assert_eq!(period.offset, 0);
    assert!(!period.include_current);
    assert_eq!(period.from, None);
    assert_eq!(period.to, None);

    let ytd: ReportPeriod =
        serde_json::from_str(r#"{"kind":"year","include_current":true}"#).expect("year ytd");
    assert_eq!(ytd.kind, ReportPeriodKind::Year);
    assert_eq!(ytd.offset, 0);
    assert!(ytd.include_current);
}

#[test]
fn week_ignores_custom_from_to_fields() {
    let dto = build_with(
        &[],
        ReportPeriod {
            kind: ReportPeriodKind::Week,
            offset: 0,
            include_current: false,
            from: Some("2026-08-01".into()),
            to: Some("2026-08-13".into()),
        },
    );
    assert_eq!(dto.start_date, "2026-08-10");
    assert_eq!(dto.end_date, "2026-08-16");
    assert!(!dto.is_in_progress);
}

#[test]
fn current_week_and_month_periods_span_from_period_start_through_today() {
    let records = vec![
        usage(day(2026, 8, 16), 23, 59, 59, "prev-week", 500),
        usage(day(2026, 8, 17), 0, 0, 0, "this-week-start", 10),
        usage(day(2026, 8, 19), 23, 59, 59, "today-end", 20),
        usage(day(2026, 8, 20), 0, 0, 0, "future", 999),
        usage(day(2026, 8, 1), 0, 0, 0, "this-month-start", 30),
        usage(day(2026, 7, 31), 23, 59, 59, "prev-month", 800),
    ];

    let week_dto = build_with(&records, week_current());
    assert_eq!(week_dto.period_kind, ReportPeriodKind::Week);
    assert_eq!(week_dto.offset, 0);
    assert!(week_dto.is_in_progress);
    assert_eq!(week_dto.start_date, "2026-08-17");
    assert_eq!(week_dto.end_date, "2026-08-19");
    assert_eq!(week_dto.days.len(), 3);
    assert!(week_dto.has_data);
    assert_eq!(week_dto.totals.total_tokens, 30);

    let month_dto = build_with(&records, month_current());
    assert_eq!(month_dto.period_kind, ReportPeriodKind::Month);
    assert_eq!(month_dto.offset, 0);
    assert!(month_dto.is_in_progress);
    assert_eq!(month_dto.start_date, "2026-08-01");
    assert_eq!(month_dto.end_date, "2026-08-19");
    assert_eq!(month_dto.days.len(), 19);
    assert!(month_dto.has_data);
    assert_eq!(month_dto.totals.total_tokens, 560);
}

#[test]
fn include_current_with_nonzero_offset_resolves_to_completed_period() {
    let dto = build_with(
        &[],
        ReportPeriod {
            kind: ReportPeriodKind::Week,
            offset: 1,
            include_current: true,
            from: None,
            to: None,
        },
    );
    assert!(!dto.is_in_progress);
    assert_eq!(dto.offset, 0);
    assert_eq!(dto.start_date, "2026-08-10");
    assert_eq!(dto.end_date, "2026-08-16");
}

#[test]
fn year_completed_and_ytd_periods_and_leap_year_bounds() {
    let records = vec![
        usage(day(2024, 2, 29), 12, 0, 0, "leap-day", 40),
        usage(day(2025, 1, 1), 0, 0, 0, "y2025-start", 10),
        usage(day(2025, 12, 31), 23, 59, 59, "y2025-end", 20),
        usage(day(2026, 1, 1), 0, 0, 0, "y2026-start", 70),
        usage(day(2026, 8, 19), 2, 0, 0, "y2026-night", 30),
        usage(day(2026, 8, 20), 0, 0, 0, "y2026-future", 999),
    ];

    let ytd = build_with(&records, year_current());
    assert_eq!(ytd.period_kind, ReportPeriodKind::Year);
    assert_eq!(ytd.offset, 0);
    assert!(ytd.is_in_progress);
    assert!(ytd.has_data);
    assert_eq!(ytd.start_date, "2026-01-01");
    assert_eq!(ytd.end_date, "2026-08-19");
    assert_eq!(ytd.days.len(), 231);
    assert_eq!(ytd.totals.total_tokens, 100);
    assert_eq!(night_share(&ytd), (100, 100, 100));

    let last_year = build_with(&records, year(0));
    assert_eq!(last_year.period_kind, ReportPeriodKind::Year);
    assert_eq!(last_year.offset, 0);
    assert!(!last_year.is_in_progress);
    assert!(last_year.has_data);
    assert_eq!(last_year.start_date, "2025-01-01");
    assert_eq!(last_year.end_date, "2025-12-31");
    assert_eq!(last_year.days.len(), 365);
    assert_eq!(last_year.totals.total_tokens, 30);

    let leap_year = build_with(&records, year(1));
    assert_eq!(leap_year.offset, 1);
    assert!(!leap_year.is_in_progress);
    assert_eq!(leap_year.start_date, "2024-01-01");
    assert_eq!(leap_year.end_date, "2024-12-31");
    assert_eq!(leap_year.days.len(), 366);
    assert_eq!(leap_year.totals.total_tokens, 40);
}

#[test]
fn year_ytd_falls_back_to_latest_calendar_year_with_usage_records() {
    let records = vec![
        usage(day(2023, 6, 1), 10, 0, 0, "y2023", 15),
        usage(day(2024, 11, 10), 14, 0, 0, "y2024", 85),
    ];
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    // 2026 只有 Cursor 云端账号用量、没有消耗记录时，仍回退至最近有消耗记录的自然年 2024。
    store::upsert_cursor_account_events(
        &conn,
        &[CursorUsageEvent {
            occurred_at: local_time_iso(day(2026, 5, 1), 10, 0, 0),
            model: "gpt-5".into(),
            input_tokens: 500,
            output_tokens: 0,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            is_headless: false,
        }],
    )
    .unwrap();

    let dto = crate::report::build(&conn, &PriceTable::default(), year_current(), now()).unwrap();
    assert_eq!(dto.period_kind, ReportPeriodKind::Year);
    assert!(!dto.is_in_progress);
    assert_eq!(dto.offset, 1);
    assert!(dto.has_data);
    assert_eq!(dto.start_date, "2024-01-01");
    assert_eq!(dto.end_date, "2024-12-31");
    assert_eq!(dto.days.len(), 366);
    assert_eq!(dto.totals.total_tokens, 85);
    assert!(dto.cursor_account.is_none());

    // 显式请求空的已完成自然年 2025（include_current = false）不触发回退。
    let explicit_empty =
        crate::report::build(&conn, &PriceTable::default(), year(0), now()).unwrap();
    assert!(!explicit_empty.is_in_progress);
    assert_eq!(explicit_empty.offset, 0);
    assert!(!explicit_empty.has_data);
    assert_eq!(explicit_empty.start_date, "2025-01-01");
    assert_eq!(explicit_empty.end_date, "2025-12-31");
}

#[test]
fn year_ytd_stays_empty_when_no_prior_usage_exists_and_ignores_future_records() {
    let records = vec![usage(day(2027, 1, 2), 10, 0, 0, "future-year", 500)];
    let dto = build_with(&records, year_current());
    assert_eq!(dto.period_kind, ReportPeriodKind::Year);
    assert!(dto.is_in_progress);
    assert_eq!(dto.offset, 0);
    assert!(!dto.has_data);
    assert_eq!(dto.start_date, "2026-01-01");
    assert_eq!(dto.end_date, "2026-08-19");
}

#[test]
fn custom_accepts_366_days_and_marks_in_progress_only_when_ending_today() {
    let records = vec![
        usage(day(2025, 8, 19), 9, 0, 0, "start", 25),
        usage(day(2026, 8, 19), 12, 0, 0, "end", 75),
    ];
    let through_today = build_with(&records, custom("2025-08-19", "2026-08-19"));
    assert_eq!(through_today.days.len(), 366);
    assert!(through_today.is_in_progress);
    assert!(through_today.has_data);
    assert_eq!(through_today.totals.total_tokens, 100);

    let leap_completed = build_with(&records, custom("2024-01-01", "2024-12-31"));
    assert_eq!(leap_completed.days.len(), 366);
    assert!(!leap_completed.is_in_progress);
    assert!(!leap_completed.has_data);
}

#[test]
fn weekly_report_on_upgraded_rollup_schema_matches_fresh_schema() {
    // 本地日界不在 UTC 零点时，首尾两天落在明细 partial，中间几天走预聚合。
    let records = vec![
        usage(day(2026, 8, 10), 1, 0, 0, "s1", 100),
        usage(day(2026, 8, 12), 12, 0, 0, "s2", 70),
        usage(day(2026, 8, 16), 23, 0, 0, "s1", 40),
    ];
    let build_ready = |conn: &rusqlite::Connection| {
        store::insert_records(conn, &records).unwrap();
        store::backfill_rollup(conn).unwrap();
        crate::report::build(conn, &PriceTable::default(), week(0), now())
    };
    let dir = tempfile::tempdir().unwrap();
    let upgraded = open_db_with_upgraded_rollup(&dir.path().join("upgraded.sqlite"));
    let upgraded_dto = build_ready(&upgraded).expect("老库升级后周报应能加载");
    let fresh_dto = build_ready(&store::open_memory().unwrap()).unwrap();

    assert_eq!(upgraded_dto.totals.total_tokens, 210);
    assert_eq!(upgraded_dto, fresh_dto);
}

#[test]
fn wrapped_projects_skip_empty_and_generic_placeholders_and_assign_deterministic_aliases() {
    let records = vec![
        with_project(usage(day(2026, 8, 10), 10, 0, 0, "p-empty", 900), ""),
        with_project(usage(day(2026, 8, 10), 11, 0, 0, "p-root", 850), "/"),
        with_project(usage(day(2026, 8, 10), 12, 0, 0, "p-tmp", 800), "/tmp"),
        with_project(
            usage(day(2026, 8, 10), 13, 0, 0, "p-home", 750),
            "/Users/alice",
        ),
        with_project(
            usage(day(2026, 8, 10), 14, 0, 0, "p-desktop", 700),
            "/Users/alice/Desktop",
        ),
        with_project(
            usage(day(2026, 8, 10), 15, 0, 0, "p-ws", 650),
            "/Users/alice/workspace",
        ),
        with_project(
            usage(day(2026, 8, 11), 10, 0, 0, "p-alpha-1", 300),
            "/work/alpha",
        ),
        with_project(
            usage(day(2026, 8, 11), 11, 0, 0, "p-alpha-2", 200),
            "/work/alpha",
        ),
        with_cost(
            with_project(
                usage(day(2026, 8, 12), 14, 0, 0, "p-beta", 400),
                "/work/beta",
            ),
            9.5,
        ),
        with_project(
            usage(day(2026, 8, 13), 15, 0, 0, "p-gamma", 100),
            "/work/gamma",
        ),
    ];

    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    // 注入当期 Cursor 账号用量，确认绝不进入 top_projects 或影响别名编号
    store::upsert_cursor_account_events(
        &conn,
        &[CursorUsageEvent {
            occurred_at: local_time_iso(day(2026, 8, 12), 12, 0, 0),
            model: "claude-sonnet-5".to_string(),
            input_tokens: 99_999,
            output_tokens: 1,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            is_headless: false,
        }],
    )
    .unwrap();

    let dto = crate::report::build(&conn, &PriceTable::default(), week(0), now()).unwrap();
    let ranked: Vec<(&str, &str, i64, i64)> = dto
        .wrapped
        .top_projects
        .iter()
        .map(|p| {
            (
                p.name.as_str(),
                p.alias.as_str(),
                p.total_tokens,
                p.session_count,
            )
        })
        .collect();
    assert_eq!(
        ranked,
        vec![
            ("/work/alpha", "Project-01", 500, 2),
            ("/work/beta", "Project-02", 400, 1),
            ("/work/gamma", "Project-03", 100, 1),
        ]
    );
    assert!(dto.cursor_account.is_some());
    assert_eq!(dto.cursor_account.as_ref().unwrap().total_tokens, 100_000);
    // TopSession 是 /work/beta（最贵），其匿名代号必须与 top_projects 一致为 Project-02
    assert!(matches!(
        top_session(&dto),
        ReportInsight::TopSession {
            project: Some(project),
            project_alias: Some(alias),
            ..
        } if project == "/work/beta" && alias == "Project-02"
    ));
}

#[test]
fn top_session_placeholder_project_still_gets_deterministic_alias_and_empty_gets_none() {
    let placeholder_only = vec![
        with_project(
            usage(day(2026, 8, 11), 10, 0, 0, "valid", 100),
            "/work/real",
        ),
        with_cost(
            with_project(usage(day(2026, 8, 12), 10, 0, 0, "tmp-dear", 50), "/tmp"),
            8.0,
        ),
    ];
    let dto = build_with(&placeholder_only, week(0));
    assert_eq!(dto.wrapped.top_projects.len(), 1);
    assert_eq!(dto.wrapped.top_projects[0].alias, "Project-01");
    assert!(matches!(
        top_session(&dto),
        ReportInsight::TopSession {
            project: Some(project),
            project_alias: Some(alias),
            ..
        } if project == "/tmp" && alias == "Project-02"
    ));

    let empty_project = vec![with_project(
        usage(day(2026, 8, 12), 10, 0, 0, "blank", 50),
        "   ",
    )];
    let empty_dto = build_with(&empty_project, week(0));
    assert!(matches!(
        top_session(&empty_dto),
        ReportInsight::TopSession {
            project: None,
            project_alias: None,
            ..
        }
    ));
}

#[test]
fn wrapped_persona_and_cards_manifest_follow_deterministic_rules_and_empty_period() {
    // 1. 空周期：cards_manifest 全部禁用，persona 为 None
    let empty = build_with(&[], week(0));
    assert!(!empty.has_data);
    assert!(empty.wrapped.top_projects.is_empty());
    assert!(empty.wrapped.persona.is_none());
    assert!(empty.wrapped.cards_manifest.iter().all(|c| !c.enabled));

    // 2. 深夜架构师（night_pct >= 25）
    let night_records = vec![
        usage(day(2026, 8, 10), 2, 0, 0, "n1", 400),
        usage(day(2026, 8, 11), 14, 0, 0, "d1", 600),
    ];
    let night_dto = build_with(&night_records, week(0));
    let enabled_ids: Vec<ReportCardId> = night_dto
        .wrapped
        .cards_manifest
        .iter()
        .filter(|c| c.enabled)
        .map(|c| c.id)
        .collect();
    assert_eq!(
        enabled_ids,
        vec![
            ReportCardId::Cover,
            ReportCardId::Overview,
            ReportCardId::CostCache,
            ReportCardId::Rhythm,
            ReportCardId::Circadian,
            ReportCardId::LateNight,
            ReportCardId::Persona,
        ]
    );
    let night_persona = night_dto.wrapped.persona.as_ref().expect("persona");
    assert_eq!(night_persona.id, ReportPersonaId::NightArchitect);
    assert_eq!(night_persona.night_pct, 40);
    assert_eq!(night_persona.active_days, 2);
    assert_eq!(night_persona.total_days, 7);
    assert_eq!(night_persona.longest_streak_days, 2);
    assert_eq!(night_persona.chronotype, ReportChronotypeId::NightOwl);
    assert_eq!(night_persona.traits.len(), 3);
    assert!(matches!(
        night_persona.traits[0],
        ReportPersonaTrait::NightOwlRatio { night_pct: 40 }
    ));

    // 3. 多源编排者（>= 3 来源且主力 <= 65%）；无凌晨记录时 late_night 卡片自动禁用
    let poly_records = vec![
        usage_named(day(2026, 8, 10), 10, Source::Claude, "sonnet", "s1", 400),
        usage_named(day(2026, 8, 11), 11, Source::Codex, "gpt-5", "s2", 350),
        usage_named(
            day(2026, 8, 12),
            14,
            Source::Gemini,
            "gemini-2.5",
            "s3",
            250,
        ),
    ];
    let poly_dto = build_with(&poly_records, week(0));
    let poly_enabled: Vec<ReportCardId> = poly_dto
        .wrapped
        .cards_manifest
        .iter()
        .filter(|c| c.enabled)
        .map(|c| c.id)
        .collect();
    assert_eq!(
        poly_enabled,
        vec![
            ReportCardId::Cover,
            ReportCardId::Overview,
            ReportCardId::CostCache,
            ReportCardId::Rhythm,
            ReportCardId::Circadian,
            ReportCardId::Persona,
        ]
    );
    assert!(poly_dto.wrapped.late_night.is_none());
    let poly_persona = poly_dto.wrapped.persona.as_ref().expect("persona");
    assert_eq!(poly_persona.id, ReportPersonaId::PolyglotOrchestrator);
    assert_eq!(poly_persona.source_count, 3);
    assert_eq!(poly_persona.traits.len(), 3);
    assert!(matches!(
        &poly_persona.traits[0],
        ReportPersonaTrait::SourceDiversity {
            source_count: 3,
            top_source,
            top_source_pct: 40,
        } if top_source == "claude"
    ));

    // 4. 深度潜航者（单场均值 >= 500k）
    let deep_records = vec![usage(day(2026, 8, 12), 15, 0, 0, "deep", 800_000)];
    let deep_dto = build_with(&deep_records, week(0));
    assert_eq!(
        deep_dto.wrapped.persona.as_ref().unwrap().id,
        ReportPersonaId::DeepDiver
    );

    // 5. 缓存炼金师（cache_hit_pct >= 75 && total >= 100k）
    let mut cache_rec = usage(day(2026, 8, 12), 15, 0, 0, "cache", 200_000);
    cache_rec.input_tokens = 20_000;
    cache_rec.cache_read_tokens = 180_000;
    let cache_dto = build_with(&[cache_rec], week(0));
    let cache_persona = cache_dto.wrapped.persona.as_ref().unwrap();
    assert_eq!(cache_persona.id, ReportPersonaId::CacheAlchemist);
    assert_eq!(cache_persona.cache_hit_pct, Some(90));

    // 6. 节奏推进者（active_days >= 70% && session_count >= 5）
    let sprint_records: Vec<_> = (10..=15)
        .map(|d| usage(day(2026, 8, d), 14, 0, 0, &format!("sp-{d}"), 1_000))
        .collect();
    let sprint_dto = build_with(&sprint_records, week(0));
    assert_eq!(
        sprint_dto.wrapped.persona.as_ref().unwrap().id,
        ReportPersonaId::SprintBuilder
    );

    // 7. 专注匠人（默认兜底）
    let craft_records = vec![usage(day(2026, 8, 12), 15, 0, 0, "craft", 5_000)];
    let craft_dto = build_with(&craft_records, week(0));
    assert_eq!(
        craft_dto.wrapped.persona.as_ref().unwrap().id,
        ReportPersonaId::FocusedCraftsman
    );
}

#[test]
fn wrapped_rhythm_computes_dynamic_quantiles_streaks_monthly_totals_and_matches_core_days() {
    // 2026 年报（YTD 1/1–8/19）：4 个活跃日（100, 200, 300, 400）+ 一段 3 天连击与一段 1 天
    let records = vec![
        usage_named(day(2026, 2, 10), 10, Source::Claude, "sonnet", "s-feb", 100),
        usage_named(day(2026, 5, 1), 11, Source::Codex, "gpt-5", "s-m1", 200),
        usage_named(day(2026, 5, 2), 12, Source::Claude, "sonnet", "s-m2a", 150),
        usage_named(day(2026, 5, 2), 16, Source::Gemini, "g2", "s-m2b", 150),
        usage_named(day(2026, 5, 3), 14, Source::Codex, "gpt-5", "s-m3", 400),
    ];
    let dto = build_with(&records, year_current());
    let rhythm = dto.wrapped.rhythm.as_ref().expect("rhythm");

    assert_eq!(rhythm.total_days as usize, dto.days.len());
    assert_eq!(rhythm.active_days, 4);
    let sum_days: i64 = rhythm.days.iter().map(|d| d.total_tokens).sum();
    assert_eq!(sum_days, dto.totals.total_tokens);
    assert_eq!(
        rhythm
            .days
            .iter()
            .map(|d| (d.date.as_str(), d.total_tokens))
            .collect::<Vec<_>>(),
        day_tokens(&dto),
        "rhythm 每日 token 必须与核心 days 100% 一致"
    );

    // 4 个非零值 [100, 200, 300, 400] 动态四分位映射到 1..=4
    let find_day = |date: &str| rhythm.days.iter().find(|d| d.date == date).unwrap();
    assert_eq!(find_day("2026-01-01").level, 0);
    assert_eq!(find_day("2026-02-10").level, 1);
    assert_eq!(find_day("2026-05-01").level, 2);
    assert_eq!(find_day("2026-05-02").level, 3);
    assert_eq!(find_day("2026-05-02").session_count, 2);
    assert_eq!(find_day("2026-05-02").top_source.as_deref(), Some("claude"));
    assert_eq!(find_day("2026-05-03").level, 4);
    assert_eq!(find_day("2026-05-03").top_source.as_deref(), Some("codex"));

    // 最长连击：5/1–5/3（3 天）
    let streak = rhythm.longest_streak.as_ref().expect("streak");
    assert_eq!(streak.days, 3);
    assert_eq!(streak.start_date, "2026-05-01");
    assert_eq!(streak.end_date, "2026-05-03");
    assert_eq!(dto.wrapped.persona.as_ref().unwrap().longest_streak_days, 3);

    // 年报固定输出 12 个自然月汇总，且总和与活跃天数严格守恒
    assert_eq!(rhythm.months.len(), 12);
    assert_eq!(rhythm.months[0].month, "2026-01");
    assert_eq!(rhythm.months[1].month, "2026-02");
    assert_eq!(rhythm.months[1].total_tokens, 100);
    assert_eq!(rhythm.months[1].active_days, 1);
    assert_eq!(rhythm.months[4].month, "2026-05");
    assert_eq!(rhythm.months[4].total_tokens, 900);
    assert_eq!(rhythm.months[4].active_days, 3);
    assert_eq!(
        rhythm.months.iter().map(|m| m.total_tokens).sum::<i64>(),
        dto.totals.total_tokens
    );
    assert_eq!(
        rhythm.months.iter().map(|m| m.active_days).sum::<u32>(),
        rhythm.active_days
    );
    assert_eq!(
        rhythm.peak_day.as_ref().map(|d| d.date.as_str()),
        Some("2026-05-03")
    );
}

#[test]
fn wrapped_circadian_computes_matrix_windows_weekday_vs_weekend_and_all_four_chronotypes() {
    // 1. early_bird（06:00–09:00 为主）+ 工作日 vs 周末日均对比
    let early_records = vec![
        usage(day(2026, 8, 10), 6, 30, 0, "e1", 500),  // 周一
        usage(day(2026, 8, 11), 7, 15, 0, "e2", 500),  // 周二
        usage(day(2026, 8, 15), 8, 0, 0, "e3", 1_000), // 周六
    ];
    let early = build_with(&early_records, week(0));
    let c_early = early.wrapped.circadian.as_ref().expect("circadian");
    assert_eq!(c_early.chronotype, ReportChronotypeId::EarlyBird);
    assert_eq!(c_early.weekday_days, 5);
    assert_eq!(c_early.weekend_days, 2);
    assert_eq!(c_early.weekday_total_tokens, 1_000);
    assert_eq!(c_early.weekend_total_tokens, 1_000);
    assert_eq!(c_early.weekday_daily_avg, 200);
    assert_eq!(c_early.weekend_daily_avg, 500);
    assert_eq!(
        c_early.weekday_balance,
        ReportWeekdayBalanceId::WeekendHeavier
    );
    assert_eq!(c_early.weekday_hour_matrix[0][6], 500);
    assert_eq!(c_early.weekday_hour_matrix[1][7], 500);
    assert_eq!(c_early.weekday_hour_matrix[5][8], 1_000);
    assert_eq!(c_early.hourly_tokens[6], 500);
    assert_eq!(c_early.hourly_tokens[7], 500);
    assert_eq!(c_early.hourly_tokens[8], 1_000);
    assert_eq!((c_early.peak_start_hour, c_early.peak_end_hour), (5, 9));
    assert_eq!(c_early.peak_window_tokens, 2_000);
    assert_eq!(c_early.peak_window_pct, 100);
    assert_eq!((c_early.quiet_start_hour, c_early.quiet_end_hour), (3, 6));
    assert_eq!(c_early.quiet_window_tokens, 0);

    // 2. daylight_builder（14:00–17:00 为主）
    let day_records = vec![
        usage(day(2026, 8, 12), 14, 0, 0, "d1", 400),
        usage(day(2026, 8, 12), 15, 0, 0, "d2", 600),
    ];
    let daylight = build_with(&day_records, week(0));
    assert_eq!(
        daylight.wrapped.circadian.as_ref().unwrap().chronotype,
        ReportChronotypeId::DaylightBuilder
    );

    // 3. night_owl（23:00–02:00 为主）
    let owl_records = vec![
        usage(day(2026, 8, 12), 23, 0, 0, "n1", 400),
        usage(day(2026, 8, 13), 1, 0, 0, "n2", 600),
    ];
    let owl = build_with(&owl_records, week(0));
    assert_eq!(
        owl.wrapped.circadian.as_ref().unwrap().chronotype,
        ReportChronotypeId::NightOwl
    );

    // 4. always_on（24 小时均匀活跃）
    let always_records: Vec<_> = (0..24)
        .map(|h| usage(day(2026, 8, 12), h, 10, 0, &format!("a-{h}"), 100))
        .collect();
    let always = build_with(&always_records, week(0));
    let c_always = always.wrapped.circadian.as_ref().expect("always");
    assert_eq!(c_always.chronotype, ReportChronotypeId::AlwaysOn);
    assert_eq!(
        always.wrapped.persona.as_ref().unwrap().chronotype,
        ReportChronotypeId::AlwaysOn
    );
}

#[test]
fn late_night_uses_0500_cutoff_without_polluting_0000_days_or_classic_night_share() {
    // 场景 A：跨午夜 deep_grind（8/11 23:20 -> 8/12 03:42），同时 8/12 05:30 有一笔早起记录
    let deep_records = vec![
        with_project(
            usage(day(2026, 8, 11), 23, 20, 0, "s-grind", 400),
            "/work/secret-core",
        ),
        with_project(
            usage(day(2026, 8, 12), 3, 42, 0, "s-grind", 300),
            "/work/secret-core",
        ),
        with_project(
            usage(day(2026, 8, 12), 5, 30, 0, "s-five", 300),
            "/work/secret-core",
        ),
    ];
    let deep = build_with(&deep_records, week(0));

    // 1. 核心 00:00 日切不受 05:00 逻辑切日影响：8/11 只有 400，8/12 有 300 + 300 = 600
    assert_eq!(
        day_tokens(&deep),
        vec![
            ("2026-08-10", 0),
            ("2026-08-11", 400),
            ("2026-08-12", 600),
            ("2026-08-13", 0),
            ("2026-08-14", 0),
            ("2026-08-15", 0),
            ("2026-08-16", 0),
        ]
    );
    // 2. 经典 NightShare 仍按 00:00–05:59 计算：含 03:42(300) + 05:30(300) = 600 (60%)
    assert_eq!(night_share(&deep), (600, 1_000, 60));

    // 3. late_night 卡片按 00:00–04:59 + 05:00 逻辑日归属前一夜（2026-08-11），不含 05:30
    let ln = deep.wrapped.late_night.as_ref().expect("deep late_night");
    assert_eq!(ln.latest_time, "03:42");
    assert_eq!((ln.latest_hour, ln.latest_minute), (3, 42));
    assert_eq!(ln.calendar_date, "2026-08-12");
    assert_eq!(ln.logical_date, "2026-08-11");
    assert_eq!(ln.late_night_days, 1);
    assert_eq!(ln.late_night_tokens, 300);
    assert_eq!(ln.late_night_pct, 30);
    assert_eq!(ln.kind, ReportLateNightKind::DeepGrind);
    assert_eq!(ln.source, "claude");
    assert_eq!(ln.project.as_deref(), Some("/work/secret-core"));
    assert_eq!(ln.project_alias.as_deref(), Some("Project-01"));
    assert!(deep
        .wrapped
        .cards_manifest
        .iter()
        .any(|c| c.id == ReportCardId::LateNight && c.enabled));

    // 场景 B：凌晨新起 early_inspiration（8/13 04:15，前一夜无同会话活动）
    let mut spark = with_project(
        usage(day(2026, 8, 13), 4, 15, 0, "s-spark", 250),
        "/work/spark",
    );
    spark.source = Source::Codex;
    let early_records = vec![
        spark,
        with_project(
            usage(day(2026, 8, 13), 14, 0, 0, "s-day", 750),
            "/work/spark",
        ),
    ];
    let early = build_with(&early_records, week(0));
    let early_ln = early.wrapped.late_night.as_ref().expect("early late_night");
    assert_eq!(early_ln.latest_time, "04:15");
    assert_eq!(early_ln.calendar_date, "2026-08-13");
    assert_eq!(early_ln.logical_date, "2026-08-12");
    assert_eq!(early_ln.kind, ReportLateNightKind::EarlyInspiration);
    assert_eq!(early_ln.late_night_pct, 25);

    // 场景 C：仅有 05:30 与白天记录（无 00:00–04:59）：经典 NightShare 有值，但周报 late_night 必须隐藏
    let five_thirty_only = vec![
        usage(day(2026, 8, 12), 5, 30, 0, "s-dawn", 400),
        usage(day(2026, 8, 12), 14, 0, 0, "s-noon", 600),
    ];
    let hidden = build_with(&five_thirty_only, week(0));
    assert_eq!(night_share(&hidden), (400, 1_000, 40));
    assert!(hidden.wrapped.late_night.is_none());
    assert!(hidden
        .wrapped
        .cards_manifest
        .iter()
        .any(|c| c.id == ReportCardId::LateNight && !c.enabled));
}

#[test]
fn annual_persona_multi_model_scoring_golden_hour_fallback_and_marathon_medals() {
    // 1. 多维人格打分：即使凌晨占比达到 26%（>=25%），但跨 3 个 Agent + 4 款模型均衡编排时，
    //    PolyglotOrchestrator（AI 编排大师）凭更高光谱分胜出，NightArchitect 退居副标签 secondary_id。
    let mut night_claude = usage_named(day(2026, 3, 10), 2, Source::Claude, "opus-4-6", "s1", 260);
    night_claude.project = "/work/orchestrated-app".to_string();
    let orch_records = vec![
        night_claude,
        usage_named(day(2026, 3, 11), 10, Source::Claude, "sonnet-5", "s2", 180),
        usage_named(day(2026, 4, 12), 11, Source::Codex, "gpt-5.4", "s3", 310),
        usage_named(
            day(2026, 5, 15),
            15,
            Source::Gemini,
            "gemini-2.5-pro",
            "s4",
            250,
        ),
    ];
    let orch_dto = build_with(&orch_records, year_current());
    let persona = orch_dto.wrapped.persona.as_ref().expect("persona");
    assert_eq!(persona.id, ReportPersonaId::PolyglotOrchestrator);
    assert_eq!(persona.secondary_id, Some(ReportPersonaId::NightArchitect));
    assert_eq!(persona.source_count, 3);
    assert_eq!(persona.model_count, 4);
    assert!(persona.spectrum.orchestration > persona.spectrum.night_flow);
    assert!(persona
        .traits
        .iter()
        .any(|t| matches!(t, ReportPersonaTrait::ModelDiversity { model_count: 4, .. })));

    // 2. 单一工具内多模型编排（1 个来源 + 4 款模型且主力 <= 70%）同样命中 PolyglotOrchestrator
    let single_source_multi_model = vec![
        usage_named(day(2026, 2, 1), 10, Source::Claude, "opus-4-6", "m1", 300),
        usage_named(day(2026, 2, 2), 11, Source::Claude, "sonnet-5", "m2", 250),
        usage_named(day(2026, 2, 3), 14, Source::Claude, "haiku-4-5", "m3", 250),
        usage_named(day(2026, 2, 4), 16, Source::Claude, "sonnet-4-5", "m4", 200),
    ];
    let multi_model_dto = build_with(&single_source_multi_model, year_current());
    assert_eq!(
        multi_model_dto.wrapped.persona.as_ref().unwrap().id,
        ReportPersonaId::PolyglotOrchestrator
    );

    // 3. 年报无 00:00–04:59 记录时：若有 05:00–08:59 晨光首单则回退 GoldenDawn；若仅有日间记录则回退 GoldenPeak
    let dawn_records = vec![
        with_project(
            usage(day(2026, 6, 10), 6, 18, 0, "dawn-s", 300),
            "/work/morning-core",
        ),
        with_project(
            usage(day(2026, 6, 11), 15, 0, 0, "noon-s", 700),
            "/work/morning-core",
        ),
    ];
    let dawn_year = build_with(&dawn_records, year_current());
    let dawn_ln = dawn_year.wrapped.late_night.as_ref().expect("golden dawn");
    assert_eq!(dawn_ln.kind, ReportLateNightKind::GoldenDawn);
    assert_eq!(dawn_ln.latest_time, "06:18");
    assert_eq!(dawn_ln.project_alias.as_deref(), Some("Project-01"));
    assert!(dawn_year
        .wrapped
        .cards_manifest
        .iter()
        .any(|c| c.id == ReportCardId::LateNight && c.enabled));

    let peak_only_records = vec![
        usage(day(2026, 4, 1), 11, 10, 0, "p1", 200),
        usage(day(2026, 7, 20), 16, 45, 0, "p-marathon", 400),
        usage(day(2026, 7, 20), 17, 20, 0, "p-marathon", 500),
        usage(day(2026, 7, 20), 18, 15, 0, "p-marathon", 900),
    ];
    let peak_year = build_with(&peak_only_records, year_current());
    let peak_ln = peak_year.wrapped.late_night.as_ref().expect("golden peak");
    assert_eq!(peak_ln.kind, ReportLateNightKind::GoldenPeak);
    assert_eq!(peak_ln.latest_time, "18:15");

    // 4. 年报极值勋章（AnnualMoments）启用且准确产出单场最长马拉松会话（3 轮、历时 90 分钟、项目脱敏代号）
    assert!(peak_year
        .wrapped
        .cards_manifest
        .iter()
        .any(|c| c.id == ReportCardId::AnnualMoments && c.enabled));
    let review = peak_year
        .wrapped
        .annual_review
        .as_ref()
        .expect("annual_review");
    let marathon = review.marathon.as_ref().expect("marathon");
    assert_eq!(marathon.date, "2026-07-20");
    assert_eq!(marathon.turn_count, 3);
    assert_eq!(marathon.total_tokens, 1_800);
    assert_eq!(marathon.duration_minutes, 90);
    assert_eq!(
        marathon.project.as_ref().map(|p| p.privacy.as_str()),
        Some("Project-01")
    );
}

#[test]
fn report_redacts_private_model_names_for_wrapped_and_cursor_account() {
    let conn = store::open_memory().expect("open memory db");
    let mut rec = usage(day(2026, 8, 12), 14, 0, 0, "s-priv-model", 2_000);
    rec.project = "/Users/alice/work/phoenix-secret".to_string();
    rec.model = "http://10.0.0.8:8000/phoenix-secret-v2".to_string();
    store::insert_records(&conn, &[rec]).expect("insert usage");

    let cursor_event = CursorUsageEvent {
        occurred_at: local_time_iso(day(2026, 8, 12), 15, 0, 0),
        model: "phoenix-secret-cursor@corp.internal".to_string(),
        input_tokens: 500,
        output_tokens: 500,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        is_headless: false,
    };
    store::upsert_cursor_account_events(&conn, &[cursor_event]).expect("insert cursor event");

    let dto =
        crate::report::build(&conn, &PriceTable::default(), week(0), now()).expect("build report");
    assert_eq!(dto.wrapped.models.len(), 1);
    assert_eq!(
        dto.wrapped.models[0].baseline,
        "http://10.0.0.8:8000/phoenix-secret-v2"
    );
    assert!(!dto.wrapped.models[0].privacy.contains("10.0.0.8"));
    assert!(!dto.wrapped.models[0].privacy.contains("phoenix-secret"));

    let cursor = dto.cursor_account.as_ref().expect("cursor account");
    assert_eq!(cursor.redacted_models.len(), 1);
    assert!(!cursor.redacted_models[0].privacy.contains("phoenix-secret"));
    assert!(!cursor.redacted_models[0].privacy.contains("corp.internal"));
}
