use chrono::{DateTime, Duration, SecondsFormat};
use rusqlite::params;

use crate::conversation::parameter_tuning_replay::{replay, TuningCall, TuningCompaction};
use crate::conversation::{run_parameter_tuning, snapshot_windows};
use crate::domain::{
    AutoCompactGroup, AutoCompactRecommendation, CacheTtlLane, CacheTtlRecommendation,
    CacheTtlRole, ConversationQuery, ParameterTuningReport, PriceEntry, PriceTable,
};
use crate::store;

fn at(offset_secs: i64) -> String {
    DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
        .unwrap()
        .checked_add_signed(Duration::seconds(offset_secs))
        .unwrap()
        .to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "actual {actual} expected {expected}"
    );
}

fn lane(report: &ParameterTuningReport, role: CacheTtlRole) -> &CacheTtlLane {
    report
        .cache_ttl
        .lanes
        .iter()
        .find(|item| item.role == role)
        .unwrap()
}

fn group<'a>(report: &'a ParameterTuningReport, source: &str, model: &str) -> &'a AutoCompactGroup {
    report
        .auto_compact
        .iter()
        .find(|item| item.source == source && item.model == model)
        .unwrap()
}

fn cache_call(source: &str, session: &str, index: i64, gap: i64, prefix: i64) -> TuningCall {
    TuningCall {
        source: source.to_string(),
        session_id: session.to_string(),
        is_subagent: false,
        occurred_at: at(index * gap),
        model: "sonnet".to_string(),
        provider: String::new(),
        input_tokens: 0,
        cache_read_tokens: prefix,
        cache_creation_tokens: 0,
        record_id: index,
    }
}

fn cache_calls(source: &str, session: &str, count: i64, gap: i64, prefix: i64) -> Vec<TuningCall> {
    (0..count)
        .map(|index| cache_call(source, session, index, gap, prefix))
        .collect()
}

fn prompt_calls(model: &str, prompts: &[i64]) -> Vec<TuningCall> {
    prompts
        .iter()
        .enumerate()
        .map(|(index, prompt)| TuningCall {
            source: "codex".to_string(),
            session_id: "s".to_string(),
            is_subagent: false,
            occurred_at: at(index as i64 * 60),
            model: model.to_string(),
            provider: String::new(),
            input_tokens: *prompt,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            record_id: index as i64,
        })
        .collect()
}

fn window(model: &str, max_input: u64) -> PriceTable {
    PriceTable {
        prices: vec![PriceEntry {
            model: model.to_string(),
            max_input_tokens: Some(max_input),
            ..PriceEntry::default()
        }],
    }
}

fn price(input: f64, cache_creation: f64, cache_creation_1h: f64, cache_read: f64) -> PriceTable {
    PriceTable {
        prices: vec![PriceEntry {
            model: "sonnet".to_string(),
            input,
            cache_creation,
            cache_creation_1h,
            cache_read,
            ..PriceEntry::default()
        }],
    }
}

fn replay_cache(calls: &[TuningCall], prices: &PriceTable) -> ParameterTuningReport {
    replay(calls, &[], prices, &PriceTable::default())
}

#[test]
fn cache_ttl_splits_pauses_and_recommends_from_independent_costs() {
    let empty = replay_cache(&[], &PriceTable::default());
    assert_eq!(empty.cache_ttl.lanes.len(), 2);
    assert_eq!(lane(&empty, CacheTtlRole::Main).call_count, 0);
    assert_eq!(
        lane(&empty, CacheTtlRole::Main).recommendation,
        CacheTtlRecommendation::Insufficient
    );
    assert!(!lane(&empty, CacheTtlRole::Main).fallback_5m);

    let hour = replay_cache(
        &cache_calls("claude", "s", 50, 600, 1_000),
        &PriceTable::default(),
    );
    let main = lane(&hour, CacheTtlRole::Main);
    assert_eq!(main.call_count, 50);
    assert_eq!(
        (
            main.pauses_within_5m,
            main.pauses_5m_to_1h,
            main.pauses_over_1h
        ),
        (0, 49, 0)
    );
    close(main.weighted_5m, 62_500.0);
    close(main.weighted_1h, 6_900.0);
    close(main.savings_ratio, 0.8896);
    assert!(main.fallback_5m && main.fallback_1h);
    assert_eq!(main.recommendation, CacheTtlRecommendation::Use1h);
    assert_eq!(lane(&hour, CacheTtlRole::Subagent).call_count, 0);

    let five = replay_cache(
        &cache_calls("claude", "s", 50, 60, 1_000),
        &PriceTable::default(),
    );
    let main = lane(&five, CacheTtlRole::Main);
    close(main.weighted_5m, 6_150.0);
    close(main.weighted_1h, 6_900.0);
    close(main.savings_ratio, 0.10869565217391304);
    assert_eq!(main.pauses_within_5m, 49);
    assert_eq!(main.recommendation, CacheTtlRecommendation::Use5m);

    let keep = replay_cache(
        &cache_calls("claude", "s", 232, 60, 1_000),
        &PriceTable::default(),
    );
    let main = lane(&keep, CacheTtlRole::Main);
    close(main.weighted_5m, 24_350.0);
    close(main.weighted_1h, 25_100.0);
    close(main.savings_ratio, 0.029880478087649404);
    assert_eq!(main.recommendation, CacheTtlRecommendation::Keep);

    let exact = replay_cache(
        &cache_calls("claude", "s", 231, 60, 1_000),
        &PriceTable::default(),
    );
    let main = lane(&exact, CacheTtlRole::Main);
    close(main.weighted_5m, 24_250.0);
    close(main.weighted_1h, 25_000.0);
    close(main.savings_ratio, 0.03);
    assert_eq!(main.recommendation, CacheTtlRecommendation::Use5m);

    let over = replay_cache(
        &cache_calls("claude", "s", 50, 3_601, 1_000),
        &PriceTable::default(),
    );
    let main = lane(&over, CacheTtlRole::Main);
    assert_eq!(
        (
            main.pauses_within_5m,
            main.pauses_5m_to_1h,
            main.pauses_over_1h
        ),
        (0, 0, 49)
    );
    close(main.weighted_5m, 62_500.0);
    close(main.weighted_1h, 100_000.0);
    close(main.savings_ratio, 0.375);
    assert_eq!(main.recommendation, CacheTtlRecommendation::Use5m);
}

#[test]
fn cache_ttl_counts_pauses_per_session_and_ignores_other_sources() {
    let mut split = cache_calls("claude", "a", 25, 600, 1_000);
    split.extend(cache_calls("claude", "b", 25, 600, 1_000));
    let split_report = replay_cache(&split, &PriceTable::default());
    let main = lane(&split_report, CacheTtlRole::Main);
    assert_eq!(main.pauses_5m_to_1h, 48);
    close(main.weighted_5m, 62_500.0);
    close(main.weighted_1h, 8_800.0);
    assert_eq!(main.recommendation, CacheTtlRecommendation::Use1h);

    let mut mixed = cache_calls("claude", "s", 50, 600, 1_000);
    mixed.extend(cache_calls("codex", "s", 50, 600, 1_000));
    assert_eq!(
        lane(
            &replay_cache(&mixed, &PriceTable::default()),
            CacheTtlRole::Main
        )
        .call_count,
        50
    );

    let qoder_report = replay_cache(
        &cache_calls("qoder_cn", "s", 50, 600, 1_000),
        &PriceTable::default(),
    );
    let qoder = lane(&qoder_report, CacheTtlRole::Main);
    close(qoder.weighted_5m, 62_500.0);
    close(qoder.weighted_1h, 6_900.0);
    assert_eq!(
        lane(
            &replay_cache(
                &cache_calls("qoder", "s", 50, 600, 1_000),
                &PriceTable::default()
            ),
            CacheTtlRole::Main
        )
        .call_count,
        50
    );
}

#[test]
fn cache_ttl_uses_proven_weights_and_marks_fallback() {
    let priced = replay_cache(
        &cache_calls("claude", "s", 50, 600, 1_000),
        &price(4.0, 5.0, 8.0, 0.4),
    );
    let main = lane(&priced, CacheTtlRole::Main);
    assert!(!main.fallback_5m && !main.fallback_1h);
    close(main.weighted_5m, 62_500.0);
    close(main.weighted_1h, 6_900.0);

    let heavier = replay_cache(
        &cache_calls("claude", "s", 50, 600, 1_000),
        &price(4.0, 8.0, 12.0, 0.4),
    );
    let main = lane(&heavier, CacheTtlRole::Main);
    assert!(!main.fallback_5m && !main.fallback_1h);
    close(main.weighted_5m, 100_000.0);
    close(main.weighted_1h, 7_900.0);
    close(main.savings_ratio, 0.921);

    let missing_report = replay_cache(
        &cache_calls("claude", "s", 50, 600, 1_000),
        &PriceTable::default(),
    );
    let missing = lane(&missing_report, CacheTtlRole::Main);
    assert!(missing.fallback_5m && missing.fallback_1h);
    close(missing.weighted_5m, 62_500.0);
    close(missing.weighted_1h, 6_900.0);
}

#[test]
fn cache_ttl_pause_edges_subagents_and_insufficient_ratio() {
    let edges = [
        (300, 1, 0, 0, 1_350.0, 2_100.0),
        (301, 0, 1, 0, 2_500.0, 2_100.0),
        (3_600, 0, 1, 0, 2_500.0, 2_100.0),
        (3_601, 0, 0, 1, 2_500.0, 4_000.0),
    ];
    for (gap, within, mid, over, cost5, cost1) in edges {
        let report = replay_cache(
            &cache_calls("claude", "s", 2, gap, 1_000),
            &PriceTable::default(),
        );
        let main = lane(&report, CacheTtlRole::Main);
        assert_eq!(
            (
                main.pauses_within_5m,
                main.pauses_5m_to_1h,
                main.pauses_over_1h
            ),
            (within, mid, over)
        );
        close(main.weighted_5m, cost5);
        close(main.weighted_1h, cost1);
        assert_eq!(main.recommendation, CacheTtlRecommendation::Insufficient);
        assert_eq!(main.savings_ratio, 0.0);
    }

    let mut sub = cache_calls("claude", "child", 50, 60, 1_000);
    for call in &mut sub {
        call.is_subagent = true;
    }
    let report = replay_cache(&sub, &PriceTable::default());
    assert_eq!(lane(&report, CacheTtlRole::Main).call_count, 0);
    assert_eq!(lane(&report, CacheTtlRole::Subagent).call_count, 50);
    assert_eq!(
        lane(&report, CacheTtlRole::Subagent).recommendation,
        CacheTtlRecommendation::Use5m
    );

    let mut rows = cache_calls("claude", "s", 50, 60, 1_000);
    rows.push(TuningCall {
        occurred_at: "not-a-time".to_string(),
        record_id: 99,
        ..rows[0].clone()
    });
    assert_eq!(
        lane(
            &replay_cache(&rows, &PriceTable::default()),
            CacheTtlRole::Main
        )
        .call_count,
        50
    );

    let mut reversed = cache_calls("claude", "s", 50, 600, 1_000);
    reversed.reverse();
    assert_eq!(
        replay_cache(
            &cache_calls("claude", "s", 50, 600, 1_000),
            &PriceTable::default()
        ),
        replay_cache(&reversed, &PriceTable::default())
    );

    let mut zero = cache_calls("claude", "s", 50, 60, 0);
    for call in &mut zero {
        call.input_tokens = 1;
    }
    let zero_report = replay_cache(&zero, &PriceTable::default());
    let main = lane(&zero_report, CacheTtlRole::Main);
    assert_eq!(main.call_count, 50);
    assert_eq!(main.weighted_5m, 0.0);
    assert_eq!(main.weighted_1h, 0.0);
    assert_eq!(main.recommendation, CacheTtlRecommendation::Keep);

    assert_eq!(
        serde_json::to_value(CacheTtlRecommendation::Use5m).unwrap(),
        "use_5m"
    );
    assert_eq!(
        serde_json::to_value(CacheTtlRecommendation::Use1h).unwrap(),
        "use_1h"
    );
}

#[test]
fn auto_compact_scans_thresholds_and_picks_the_largest_window_in_band() {
    let prompts: Vec<i64> = (0..50).map(|index| 10_000 + index * 1_000).collect();
    let report = replay(
        &prompt_calls("gpt", &prompts),
        &[],
        &PriceTable::default(),
        &window("gpt", 100_000),
    );
    let item = group(&report, "codex", "gpt");
    assert_eq!(item.call_count, 50);
    assert_eq!(item.base_context_tokens, 10_000);
    assert_eq!(item.median_growth_tokens, 1_000);
    assert_eq!(item.observed_compactions, 0);
    assert_eq!(item.compaction_peak_tokens, None);
    assert_eq!(item.post_baseline_tokens, None);
    assert_eq!(item.rework_tokens, 0.0);
    assert!(!item.priced);
    assert_eq!(
        item.points
            .iter()
            .map(|point| point.threshold_tokens)
            .collect::<Vec<_>>(),
        vec![
            20_000, 25_333, 30_666, 36_000, 41_333, 46_666, 52_000, 57_333, 62_666, 68_000, 73_333,
            78_666, 84_000, 89_333, 94_666, 100_000,
        ]
    );
    let low = item
        .points
        .iter()
        .find(|point| point.threshold_tokens == 20_000)
        .unwrap();
    let high = item
        .points
        .iter()
        .find(|point| point.threshold_tokens == 100_000)
        .unwrap();
    close(low.weighted_cost, 765_000.0);
    assert_eq!(low.compaction_count, 4);
    close(high.weighted_cost, 1_725_000.0);
    assert_eq!(high.compaction_count, 0);
    close(item.savings_ratio, 0.5565217391304348);
    assert_eq!(item.recommended_threshold, Some(20_000));
    assert_eq!(item.recommendation, AutoCompactRecommendation::Threshold);

    let priced = replay(
        &prompt_calls("gpt", &prompts),
        &[],
        &PriceTable {
            prices: vec![PriceEntry {
                model: "gpt".to_string(),
                input: 2.0,
                ..PriceEntry::default()
            }],
        },
        &window("gpt", 100_000),
    );
    let item = group(&priced, "codex", "gpt");
    assert!(item.priced);
    close(
        item.points
            .iter()
            .find(|point| point.threshold_tokens == 100_000)
            .unwrap()
            .weighted_cost,
        3_450_000.0,
    );

    let mut rework = vec![30_000, 10_000];
    for step in 1..=9 {
        rework.push(10_000 + step * 100 + 500);
    }
    let mut next = 11_500;
    while rework.len() < 51 {
        rework.push(next);
        next += 100;
    }
    let observed = replay(
        &prompt_calls("gpt", &rework),
        &[],
        &PriceTable::default(),
        &window("gpt", 100_000),
    );
    let item = group(&observed, "codex", "gpt");
    assert_eq!(item.observed_compactions, 1);
    assert_eq!(item.median_growth_tokens, 100);
    assert_eq!(item.compaction_peak_tokens, Some(30_000));
    assert_eq!(item.post_baseline_tokens, Some(10_000));
    assert_eq!(item.base_context_tokens, 30_000);
    close(item.rework_tokens, 4_500.0);
    assert_eq!(item.recommendation, AutoCompactRecommendation::Keep);
    assert_eq!(item.recommended_threshold, None);

    let mut plateau = vec![40_000, 10_000];
    plateau.extend(std::iter::repeat_n(210_000, 49));
    let band = replay(
        &prompt_calls("gpt", &plateau),
        &[],
        &PriceTable::default(),
        &window("gpt", 200_000),
    );
    let item = group(&band, "codex", "gpt");
    assert_eq!(item.observed_compactions, 1);
    close(item.rework_tokens, 1_800_000.0);
    let low = item
        .points
        .iter()
        .find(|point| point.threshold_tokens == 20_000)
        .unwrap();
    let chosen = item
        .points
        .iter()
        .find(|point| point.threshold_tokens == 200_000)
        .unwrap();
    close(low.weighted_cost, 4_340_000.0);
    assert_eq!(low.compaction_count, 2);
    close(chosen.weighted_cost, 2_600_000.0);
    assert_eq!(chosen.compaction_count, 1);
    assert_eq!(item.recommended_threshold, Some(200_000));
    close(item.savings_ratio, 0.4009216589861751);
    assert_eq!(item.recommendation, AutoCompactRecommendation::Threshold);
}

#[test]
fn auto_compact_counts_explicit_events_once_and_reports_missing_inputs() {
    let mut rework = vec![30_000, 10_000];
    for step in 1..=9 {
        rework.push(10_000 + step * 100 + 500);
    }
    let mut next = 11_500;
    while rework.len() < 51 {
        rework.push(next);
        next += 100;
    }
    let marked = replay(
        &prompt_calls("gpt", &rework),
        &[TuningCompaction {
            source: "codex".to_string(),
            session_id: "s".to_string(),
            occurred_at: at(30),
        }],
        &PriceTable::default(),
        &window("gpt", 100_000),
    );
    let item = group(&marked, "codex", "gpt");
    assert_eq!(item.observed_compactions, 1);
    close(item.rework_tokens, 4_500.0);

    let flat = vec![30_000; 51];
    let explicit = replay(
        &prompt_calls("gpt", &flat),
        &[TuningCompaction {
            source: "codex".to_string(),
            session_id: "s".to_string(),
            occurred_at: at(30),
        }],
        &PriceTable::default(),
        &window("gpt", 200_000),
    );
    let item = group(&explicit, "codex", "gpt");
    assert_eq!(item.observed_compactions, 1);
    assert_eq!(item.median_growth_tokens, 0);
    assert_eq!(item.rework_tokens, 0.0);
    assert_eq!(item.compaction_peak_tokens, Some(30_000));
    assert_eq!(item.post_baseline_tokens, Some(30_000));
    assert_eq!(item.recommendation, AutoCompactRecommendation::Keep);

    let mut small = vec![10_000, 1_000];
    small.extend(std::iter::repeat_n(1_000, 49));
    let ignored = replay(
        &prompt_calls("gpt", &small),
        &[],
        &PriceTable::default(),
        &window("gpt", 100_000),
    );
    assert_eq!(group(&ignored, "codex", "gpt").observed_compactions, 0);

    let short: Vec<i64> = (0..49).map(|index| 10_000 + index * 1_000).collect();
    let few = replay(
        &prompt_calls("gpt", &short),
        &[],
        &PriceTable::default(),
        &window("gpt", 100_000),
    );
    let item = group(&few, "codex", "gpt");
    assert_eq!(item.recommendation, AutoCompactRecommendation::Insufficient);
    assert!(item.points.is_empty());

    let prices = PriceTable {
        prices: vec![PriceEntry {
            model: "gpt".to_string(),
            input: 1.0,
            max_input_tokens: Some(999),
            ..PriceEntry::default()
        }],
    };
    let unknown = replay(
        &prompt_calls("gpt", &flat),
        &[],
        &prices,
        &PriceTable::default(),
    );
    let item = group(&unknown, "codex", "gpt");
    assert_eq!(
        item.recommendation,
        AutoCompactRecommendation::WindowUnknown
    );
    assert_eq!(item.window_tokens, None);
    assert!(item.points.is_empty());
}

#[test]
fn snapshot_windows_ignore_user_price_limits() {
    let prices = PriceTable {
        prices: vec![PriceEntry {
            model: "opus".to_string(),
            input: 1.0,
            max_input_tokens: Some(1),
            ..PriceEntry::default()
        }],
    };
    let snapshot = vec![PriceEntry {
        model: "opus".to_string(),
        max_input_tokens: Some(100_000),
        ..PriceEntry::default()
    }];
    let windows = snapshot_windows(&prices, &snapshot);
    assert_eq!(
        pricing::find_price("opus", "", &windows)
            .unwrap()
            .max_input_tokens,
        Some(100_000)
    );
}

#[test]
fn run_follows_checkup_filter_links_subagents_and_stays_read_only() {
    let conn = store::open_memory().unwrap();
    insert_session(&conn, "claude", "main", "/keep", "sonnet", 1, "{}");
    insert_session(
        &conn,
        "claude",
        "child",
        "/other",
        "sonnet",
        0,
        r#"{"parent_session_ids":["main"]}"#,
    );
    insert_session(&conn, "claude", "orphan", "/keep", "sonnet", 0, "{}");
    insert_session(&conn, "claude", "drop", "/drop", "sonnet", 1, "{}");
    insert_session(&conn, "codex", "codex", "/keep", "gpt", 1, "{}");
    insert_session(&conn, "codex", "compacted", "/keep", "opus", 1, "{}");

    for index in 0..50 {
        insert_usage(
            &conn,
            usage(
                "claude",
                "main",
                "sonnet",
                "/keep",
                at(index * 600),
                (0, 1_000, 0),
            ),
        );
        insert_usage(
            &conn,
            usage(
                "claude",
                "child",
                "sonnet",
                "/other",
                at(index * 60),
                (0, 1_000, 0),
            ),
        );
        insert_usage(
            &conn,
            usage(
                "codex",
                "codex",
                "gpt",
                "/keep",
                at(index * 60),
                (1_000, 0, 0),
            ),
        );
    }
    for index in 0..5 {
        insert_usage(
            &conn,
            usage(
                "claude",
                "orphan",
                "sonnet",
                "/keep",
                at(index * 60),
                (0, 1_000, 0),
            ),
        );
        insert_usage(
            &conn,
            usage(
                "claude",
                "drop",
                "sonnet",
                "/drop",
                at(index * 60),
                (0, 1_000, 0),
            ),
        );
    }
    for index in 0..51 {
        insert_usage(
            &conn,
            usage(
                "codex",
                "compacted",
                "opus",
                "/keep",
                at(index * 60),
                (30_000, 0, 0),
            ),
        );
    }
    insert_event(&conn, "codex", "compacted", at(30));

    let config = std::env::temp_dir().join(format!(
        "mabiao-tuning-{}-settings.json",
        std::process::id()
    ));
    std::fs::write(&config, b"{\"threshold\":1}\n").unwrap();
    let before = std::fs::read(&config).unwrap();
    conn.pragma_update(None, "query_only", true).unwrap();

    let prices = price(4.0, 5.0, 8.0, 0.4);
    let snapshot = vec![
        PriceEntry {
            model: "sonnet".to_string(),
            max_input_tokens: Some(100_000),
            ..PriceEntry::default()
        },
        PriceEntry {
            model: "opus".to_string(),
            max_input_tokens: Some(200_000),
            ..PriceEntry::default()
        },
        PriceEntry {
            model: "gpt".to_string(),
            max_input_tokens: Some(100_000),
            ..PriceEntry::default()
        },
    ];
    let report = run_parameter_tuning(
        &conn,
        &prices,
        &snapshot,
        &ConversationQuery {
            projects: vec!["/keep".to_string()],
            ..ConversationQuery::default()
        },
    )
    .unwrap();

    let main = lane(&report, CacheTtlRole::Main);
    assert_eq!(main.call_count, 50);
    assert_eq!(main.pauses_5m_to_1h, 49);
    assert!(!main.fallback_5m && !main.fallback_1h);
    close(main.weighted_5m, 62_500.0);
    close(main.weighted_1h, 6_900.0);
    assert_eq!(main.recommendation, CacheTtlRecommendation::Use1h);

    let child = lane(&report, CacheTtlRole::Subagent);
    assert_eq!(child.call_count, 50);
    assert_eq!(child.pauses_within_5m, 49);
    assert_eq!(child.recommendation, CacheTtlRecommendation::Use5m);

    let sonnet = group(&report, "claude", "sonnet");
    assert_eq!(sonnet.call_count, 100);
    assert_eq!(sonnet.base_context_tokens, 1_000);
    assert!(sonnet.priced);
    assert!(sonnet
        .points
        .iter()
        .all(|point| (point.weighted_cost - 400_000.0).abs() < 1e-6));
    assert_eq!(sonnet.recommendation, AutoCompactRecommendation::Keep);

    let opus = group(&report, "codex", "opus");
    assert_eq!(opus.observed_compactions, 1);
    assert_eq!(opus.compaction_peak_tokens, Some(30_000));
    assert_eq!(opus.post_baseline_tokens, Some(30_000));
    assert_eq!(opus.rework_tokens, 0.0);
    assert!(!opus.priced);
    assert_eq!(opus.recommendation, AutoCompactRecommendation::Keep);

    let gpt = group(&report, "codex", "gpt");
    assert_eq!(gpt.call_count, 50);
    assert!(!gpt.priced);
    close(
        gpt.points
            .iter()
            .find(|point| point.threshold_tokens == 100_000)
            .unwrap()
            .weighted_cost,
        50_000.0,
    );
    assert_eq!(gpt.recommendation, AutoCompactRecommendation::Keep);

    let rollup: i64 = conn
        .query_row("SELECT COUNT(*) FROM usage_rollup", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rollup, 0);
    assert_eq!(std::fs::read(&config).unwrap(), before);
    std::fs::remove_file(&config).unwrap();
}

fn insert_session(
    conn: &rusqlite::Connection,
    source: &str,
    id: &str,
    project: &str,
    model: &str,
    top_level: i64,
    metadata: &str,
) {
    let path = format!("/tmp/{source}-{id}");
    conn.execute(
        "INSERT INTO conversation_sessions(
            source, session_id, title, project, model, started_at, ended_at, source_file,
            is_top_level, agent_metadata_json, event_index_generation
         ) VALUES(?1, ?2, ?2, ?3, ?4, '2026-01-01T00:00:00Z', '2026-01-02T00:00:00Z', ?5, ?6, ?7, 1)",
        params![source, id, project, model, path, top_level, metadata],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO conversation_files(path) VALUES(?1)",
        params![path],
    )
    .unwrap();
}

fn file_id(conn: &rusqlite::Connection, source: &str, id: &str) -> i64 {
    conn.query_row(
        "SELECT file_id FROM conversation_files WHERE path = ?1",
        params![format!("/tmp/{source}-{id}")],
        |row| row.get(0),
    )
    .unwrap()
}

struct UsageInsert<'a> {
    source: &'a str,
    id: &'a str,
    model: &'a str,
    project: &'a str,
    occurred_at: String,
    input: i64,
    cache_read: i64,
    cache_creation: i64,
}

fn usage<'a>(
    source: &'a str,
    id: &'a str,
    model: &'a str,
    project: &'a str,
    occurred_at: String,
    tokens: (i64, i64, i64),
) -> UsageInsert<'a> {
    UsageInsert {
        source,
        id,
        model,
        project,
        occurred_at,
        input: tokens.0,
        cache_read: tokens.1,
        cache_creation: tokens.2,
    }
}

fn insert_usage(conn: &rusqlite::Connection, row: UsageInsert<'_>) {
    conn.execute(
        "INSERT INTO usage_records(
            occurred_at, source, model, provider, project, session_id, source_file,
            input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
            reasoning_tokens, total_tokens
         ) VALUES(?1, ?2, ?3, '', ?4, ?5, ?6, ?7, 0, ?8, ?9, 0, ?10)",
        params![
            row.occurred_at,
            row.source,
            row.model,
            row.project,
            row.id,
            format!("/tmp/{}-{}", row.source, row.id),
            row.input,
            row.cache_read,
            row.cache_creation,
            row.input + row.cache_read + row.cache_creation,
        ],
    )
    .unwrap();
}

fn insert_event(conn: &rusqlite::Connection, source: &str, id: &str, occurred_at: String) {
    conn.execute(
        "INSERT INTO conversation_events(
            source, session_id, event_id, sequence, file_id, source_sequence, kind, actor, name,
            occurred_at, occurred_at_sort, capability_status, content_status,
            identity_hash, identity_occurrence, index_generation
         ) VALUES(
            ?1, ?2, ?3, 1, ?4, 1, 'system_status', 'system', 'compact_boundary', ?5, ?5,
            'complete', 'complete', ?3, 0, 1
         )",
        params![
            source,
            id,
            format!("{id}-1"),
            file_id(conn, source, id),
            occurred_at
        ],
    )
    .unwrap();
}
