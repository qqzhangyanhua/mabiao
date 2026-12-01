use crate::conversation;
use crate::test_support::*;

/// 2026-04-05T08:00:00Z；四次调用各隔一分钟。
const BASE_SECONDS: u64 = 1_775_376_000;

#[test]
fn agy_generation_durations_expose_ttft_and_output_only_speed_on_both_tables() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let db = home.join(".gemini/antigravity-cli/conversations/sess-timed.db");
    let steps = [
        usage_step_hex(BASE_SECONDS, "req-timed", 1000, 300, 120),
        usage_step_hex(BASE_SECONDS + 60, "req-untimed", 1000, 300, 0),
        usage_step_hex(BASE_SECONDS + 120, "req-short", 1000, 300, 0),
        usage_step_hex(BASE_SECONDS + 180, "req-bad-nanos", 1000, 300, 0),
    ];
    let generations = [
        // 首字 2.5s、流式 1.5s；thinking 120 已含在 output 300 里，不能再补：300 / 1.5s = 200 tok/s。
        generation_hex(
            "req-timed",
            "gemini-4-neon",
            Some((2, 500_000_000)),
            Some((1, 500_000_000)),
        ),
        generation_hex("req-untimed", "gemini-4-neon", None, None),
        // 首字只有 seconds 分量；流式 150ms 不到速度护栏的 200ms。
        generation_hex(
            "req-short",
            "gemini-4-neon",
            Some((3, 0)),
            Some((0, 150_000_000)),
        ),
        // nanos 越界的 Duration 当作缺失，另一段照常读：300 / 2s = 150 tok/s。
        generation_hex(
            "req-bad-nanos",
            "gemini-4-neon",
            Some((1, 1_500_000_000)),
            Some((2, 0)),
        ),
    ];
    let step_refs: Vec<&str> = steps.iter().map(String::as_str).collect();
    let generation_refs: Vec<&str> = generations.iter().map(String::as_str).collect();
    write_agy_conversation_db(&db, &step_refs, &generation_refs);

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    let conv = conversation::usage_records_page(&conn, "agy", "sess-timed", 1, 50).unwrap();
    let timings: Vec<_> = conv
        .rows
        .iter()
        .map(|row| (row.model.clone(), row.ttft_ms, row.tokens_per_second))
        .collect();
    let model = "gemini-4-neon".to_string();
    assert_eq!(
        timings,
        vec![
            (model.clone(), Some(2500), Some(200.0)),
            (model.clone(), None, None),
            (model.clone(), Some(3000), None),
            (model, None, Some(150.0)),
        ]
    );

    let calls =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    let call_timings: Vec<_> = calls
        .rows
        .iter()
        .rev()
        .map(|row| (row.model.clone(), row.ttft_ms, row.tokens_per_second))
        .collect();
    assert_eq!(call_timings, timings);
}
