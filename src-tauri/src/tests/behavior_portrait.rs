use chrono::{Datelike, NaiveDate};
use rusqlite::params;

use crate::activity::{portrait, ActivitySample};
use crate::aggregate::work_timeline;
use crate::billing_window::parse_occurred_at;
use crate::domain::{Filter, PriceTable, Source};
use crate::query;
use crate::store;
use crate::test_support::{local_time_iso, rec};

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 8, 15).expect("valid date")
}

fn at(date: NaiveDate, hour: u32, min: u32, sec: u32) -> String {
    local_time_iso(date, hour, min, sec)
}

fn sample(at: &str, source: &str, session_id: &str, total_tokens: i64) -> ActivitySample {
    ActivitySample {
        at: parse_occurred_at(at).expect("timestamp"),
        source: source.to_string(),
        session_id: session_id.to_string(),
        total_tokens,
    }
}

fn insert_session(conn: &rusqlite::Connection, source: &str, session_id: &str, top_level: i64) {
    conn.execute(
        "INSERT INTO conversation_sessions (
            source, session_id, title, project, model, started_at, ended_at, source_file, is_top_level
         ) VALUES (?1, ?2, '', '', '', '2026-08-15T00:00:00Z', '2026-08-15T00:00:00Z', '', ?3)",
        params![source, session_id, top_level],
    )
    .expect("insert session");
}

#[test]
fn empty_portrait_is_zero_and_keeps_a_full_week_grid() {
    let conn = store::open_memory().unwrap();
    let dto = query::behavior_portrait(&conn, &Filter::default()).unwrap();
    assert_eq!(dto, crate::domain::BehaviorPortraitDto::empty());
    assert_eq!(dto.heatmap_minutes.len(), 168);
}

#[test]
fn portrait_merges_overlap_drops_subagents_keeps_unknown_and_ignores_cursor_account() {
    let date = day();
    let parent_a = at(date, 10, 0, 0);
    let parent_b = at(date, 10, 4, 0);
    let other_a = at(date, 10, 2, 0);
    let other_b = at(date, 10, 6, 0);
    let child_a = at(date, 10, 6, 0);
    let child_b = at(date, 10, 10, 0);
    let ghost_a = at(date, 11, 0, 0);
    let ghost_b = at(date, 11, 3, 0);
    let records = vec![
        rec(
            &parent_a,
            Source::Codex,
            "gpt",
            "official",
            "/p",
            "parent",
            100,
        ),
        rec(
            &parent_b,
            Source::Codex,
            "gpt",
            "official",
            "/p",
            "parent",
            300,
        ),
        rec(
            &other_a,
            Source::Claude,
            "sonnet",
            "anthropic",
            "/p",
            "other",
            20,
        ),
        rec(
            &other_b,
            Source::Claude,
            "sonnet",
            "anthropic",
            "/p",
            "other",
            30,
        ),
        rec(
            &child_a,
            Source::Codex,
            "gpt",
            "official",
            "/p",
            "child",
            1_000,
        ),
        rec(
            &child_b,
            Source::Codex,
            "gpt",
            "official",
            "/p",
            "child",
            1_000,
        ),
        rec(&ghost_a, Source::Pi, "pi", "", "/p", "ghost", 10),
        rec(&ghost_b, Source::Pi, "pi", "", "/p", "ghost", 0),
    ];
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    insert_session(&conn, "codex", "parent", 1);
    insert_session(&conn, "claude", "other", 1);
    insert_session(&conn, "codex", "child", 0);
    conn.execute(
        "INSERT INTO cursor_account_usage (
            fingerprint, occurred_at, model, input_tokens, output_tokens,
            cache_read_tokens, cache_creation_tokens, is_headless
         ) VALUES ('fp', ?1, 'gpt', 1000000, 1000000, 0, 0, 0)",
        params![parent_a],
    )
    .expect("insert cursor account usage");

    let dto = query::behavior_portrait(&conn, &Filter::default()).unwrap();
    // 父会话 10:00–10:04 与另一顶层 10:02–10:06 并成 6 分钟，未知目录再加 3 分钟。
    // 子代理 10:06–10:10 若计入会把并集拉到 10:10，活跃变成 13 分钟。
    assert_eq!(dto.active_minutes, 9.0);
    assert_eq!(dto.session_count, 3);
    assert_eq!(dto.session_token_median, Some(50.0));
    assert_eq!(dto.session_token_p90, Some(330.0));
    assert_eq!(date.weekday(), chrono::Weekday::Sat);
    let hour_10 = 5 * 24 + 10;
    let hour_11 = hour_10 + 1;
    assert_eq!(dto.heatmap_minutes[hour_10], 6.0);
    assert_eq!(dto.heatmap_minutes[hour_11], 3.0);
    assert_eq!(dto.busiest_weekday, Some(5));
    assert_eq!(dto.busiest_hour, Some(10));
    assert_eq!(dto.busiest_minutes, 6.0);
    let heat_sum: f64 = dto.heatmap_minutes.iter().sum();
    assert_eq!(heat_sum, 9.0);

    let codex_only = query::behavior_portrait(
        &conn,
        &Filter {
            sources: vec!["codex".to_string()],
            ..Filter::default()
        },
    )
    .unwrap();
    assert_eq!(codex_only.active_minutes, 4.0);
    assert_eq!(codex_only.session_count, 1);
    assert_eq!(codex_only.session_token_median, Some(400.0));
    assert_eq!(codex_only.session_token_p90, Some(400.0));
}

#[test]
fn gap_of_five_minutes_counts_and_a_foreign_point_does_not_bridge_idle() {
    let date = day();
    let closed = portrait(&[
        sample(&at(date, 10, 0, 0), "codex", "a", 1),
        sample(&at(date, 10, 5, 0), "codex", "a", 1),
    ]);
    assert_eq!(closed.active_minutes, 5.0);

    let open = portrait(&[
        sample(&at(date, 10, 0, 0), "codex", "a", 1),
        sample(&at(date, 10, 5, 1), "codex", "a", 1),
    ]);
    assert_eq!(open.active_minutes, 0.0);

    let bridged = portrait(&[
        sample(&at(date, 10, 0, 0), "codex", "a", 1),
        sample(&at(date, 10, 10, 0), "codex", "a", 1),
        sample(&at(date, 10, 5, 0), "claude", "b", 9),
    ]);
    assert_eq!(bridged.active_minutes, 0.0);
    assert_eq!(bridged.session_count, 2);
}

#[test]
fn cross_hour_and_cross_midnight_gaps_split_without_dropping_or_doubling() {
    let saturday = day();
    let sunday = saturday.succ_opt().expect("sunday");
    let samples = [
        sample(&at(saturday, 10, 58, 0), "codex", "hour", 1),
        sample(&at(saturday, 11, 2, 0), "codex", "hour", 1),
        sample(&at(saturday, 23, 58, 0), "codex", "night", 1),
        sample(&at(sunday, 0, 2, 0), "codex", "night", 1),
    ];
    let dto = portrait(&samples);
    assert_eq!(dto.active_minutes, 8.0);
    let saturday_index = saturday.weekday().num_days_from_monday() as usize;
    let sunday_index = sunday.weekday().num_days_from_monday() as usize;
    assert_eq!(dto.heatmap_minutes[saturday_index * 24 + 10], 2.0);
    assert_eq!(dto.heatmap_minutes[saturday_index * 24 + 11], 2.0);
    assert_eq!(dto.heatmap_minutes[saturday_index * 24 + 23], 2.0);
    assert_eq!(dto.heatmap_minutes[sunday_index * 24], 2.0);
    let heat_sum: f64 = dto.heatmap_minutes.iter().sum();
    assert_eq!(heat_sum, dto.active_minutes);

    let records = vec![
        rec(
            &at(saturday, 10, 58, 0),
            Source::Codex,
            "gpt",
            "official",
            "/p",
            "hour",
            1,
        ),
        rec(
            &at(saturday, 11, 2, 0),
            Source::Codex,
            "gpt",
            "official",
            "/p",
            "hour",
            1,
        ),
        rec(
            &at(saturday, 23, 58, 0),
            Source::Codex,
            "gpt",
            "official",
            "/p",
            "night",
            1,
        ),
        rec(
            &at(sunday, 0, 2, 0),
            Source::Codex,
            "gpt",
            "official",
            "/p",
            "night",
            1,
        ),
    ];
    let saturday_timeline = work_timeline(&records, "2026-08-15");
    let sunday_timeline = work_timeline(&records, "2026-08-16");
    assert_eq!(saturday_timeline.active_minutes, 6.0);
    assert_eq!(sunday_timeline.active_minutes, 2.0);
    assert_eq!(
        saturday_timeline.active_minutes + sunday_timeline.active_minutes,
        dto.active_minutes
    );
}

#[test]
fn longest_streak_stops_at_a_missing_local_day_and_earlier_hour_wins_a_tie() {
    let date = day();
    let earlier = date.pred_opt().expect("day").pred_opt().expect("day");
    let middle = date.pred_opt().expect("day");
    let isolated = earlier
        .pred_opt()
        .expect("day")
        .pred_opt()
        .expect("day")
        .pred_opt()
        .expect("day");
    let dto = portrait(&[
        sample(&at(isolated, 12, 0, 0), "codex", "old", 1),
        sample(&at(earlier, 12, 0, 0), "codex", "d1", 1),
        sample(&at(middle, 12, 0, 0), "codex", "d2", 1),
        sample(&at(date, 9, 0, 0), "codex", "morning", 1),
        sample(&at(date, 9, 4, 0), "codex", "morning", 1),
        sample(&at(date, 15, 0, 0), "codex", "afternoon", 1),
        sample(&at(date, 15, 4, 0), "codex", "afternoon", 1),
    ]);
    assert_eq!(dto.streak_days, 3);
    assert_eq!(dto.busiest_hour, Some(9));
    assert_eq!(dto.busiest_minutes, 4.0);
}

#[test]
fn work_timeline_active_minutes_merge_overlap_and_skip_subagents() {
    let date = day();
    let records = vec![
        rec(
            &at(date, 10, 0, 0),
            Source::Codex,
            "gpt",
            "",
            "/p",
            "main",
            10,
        ),
        rec(
            &at(date, 10, 4, 0),
            Source::Codex,
            "gpt",
            "",
            "/p",
            "main",
            10,
        ),
        rec(
            &at(date, 10, 20, 0),
            Source::Codex,
            "gpt",
            "",
            "/p",
            "main",
            10,
        ),
        rec(
            &at(date, 10, 2, 0),
            Source::Claude,
            "sonnet",
            "",
            "/p",
            "side",
            1,
        ),
        rec(
            &at(date, 10, 6, 0),
            Source::Claude,
            "sonnet",
            "",
            "/p",
            "side",
            1,
        ),
        rec(
            &at(date, 10, 6, 0),
            Source::Codex,
            "gpt",
            "",
            "/p",
            "sub",
            50,
        ),
        rec(
            &at(date, 10, 9, 0),
            Source::Codex,
            "gpt",
            "",
            "/p",
            "sub",
            50,
        ),
        rec(&at(date, 11, 0, 0), Source::Pi, "pi", "", "/p", "ghost", 5),
        rec(&at(date, 11, 2, 0), Source::Pi, "pi", "", "/p", "ghost", 5),
    ];
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    insert_session(&conn, "codex", "main", 1);
    insert_session(&conn, "claude", "side", 1);
    insert_session(&conn, "codex", "sub", 0);
    conn.execute(
        "INSERT INTO cursor_account_usage (
            fingerprint, occurred_at, model, input_tokens, output_tokens,
            cache_read_tokens, cache_creation_tokens, is_headless
         ) VALUES ('fp', ?1, 'gpt', 1000000, 0, 0, 0, 0)",
        params![at(date, 10, 0, 0)],
    )
    .expect("insert cursor account usage");

    let sql = query::work_timeline(&conn, "2026-08-15", &PriceTable::default()).unwrap();
    let mem = work_timeline(&records, "2026-08-15");
    // 顶层并集 10:00–10:06 是 6 分钟，再加未知目录 2 分钟。子代理若计入会接到 10:09，变成 11。
    assert_eq!(sql.active_minutes, 8.0);
    assert_eq!(mem.active_minutes, 11.0);
    assert_eq!(sql.ai_exec_minutes, 29.0);
    assert_eq!(sql.ai_exec_minutes, mem.ai_exec_minutes);
    assert_eq!(sql.total_tokens, 142);
    assert_eq!(sql.total_tokens, mem.total_tokens);
    assert_eq!(sql.segment_count, 4);
}
