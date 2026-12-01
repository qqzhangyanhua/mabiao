use crate::conversation;
use crate::test_support::*;

#[test]
fn grok_timing_backfills_single_and_multi_call_turns_when_events_arrive() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let session = ".grok/sessions/%2Fproject/grok-timed";
    write_home_fixture(
        home,
        &format!("{session}/updates.jsonl"),
        "grok-timing-updates.jsonl",
    );

    let conn = store::open_memory().unwrap();
    let load_calls = || {
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50)
            .unwrap()
            .rows
    };
    assert_eq!(ingest::ingest_all(&conn, home).unwrap().files_failed, 0);
    let before = load_calls();
    assert_eq!(before.len(), 5);
    assert!(before
        .iter()
        .all(|row| row.ttft_ms.is_none() && row.tokens_per_second.is_none()));

    write_home_fixture(
        home,
        &format!("{session}/events.jsonl"),
        "grok-timing-events.jsonl",
    );
    assert_eq!(ingest::ingest_all(&conn, home).unwrap().files_failed, 0);

    let after = load_calls();
    let timings: Vec<_> = after
        .iter()
        .rev()
        .map(|row| (row.ttft_ms, row.tokens_per_second))
        .collect();
    assert_eq!(
        timings,
        vec![
            (Some(500), Some(200.0)),
            (Some(500), Some(200.0)),
            (Some(400), None),
            (None, None),
            (Some(500), None),
        ]
    );
    for (before, after) in before.iter().zip(&after) {
        assert_eq!(before.occurred_at, after.occurred_at);
        assert_eq!(before.total_tokens, after.total_tokens);
        assert_eq!(before.output_tokens, after.output_tokens);
        assert_eq!(before.reasoning_tokens, after.reasoning_tokens);
        assert_eq!(before.cost, after.cost);
    }

    let conv = conversation::usage_records_page(&conn, "grok", "grok-timed", 1, 50).unwrap();
    let conv_timings: Vec<_> = conv
        .rows
        .iter()
        .map(|row| (row.ttft_ms, row.tokens_per_second))
        .collect();
    assert_eq!(conv_timings, timings);

    let events_path = home.join(session).join("events.jsonl");
    std::fs::write(&events_path, "{\n").unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 1);
    assert!(report.issues[0].message.contains("events.jsonl"));
    assert_eq!(load_calls(), after);
}
