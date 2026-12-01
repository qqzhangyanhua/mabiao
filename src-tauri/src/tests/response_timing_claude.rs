use crate::conversation;
use crate::test_support::*;

fn write_jsonl(home: &std::path::Path, relative_path: &str, jsonl: &str) -> std::path::PathBuf {
    let path = home.join(relative_path);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&path, jsonl).unwrap();
    path
}

#[test]
fn claude_qoder_and_qoder_cn_multi_chunk_turns_expose_timing_on_both_tables() {
    let claude_jsonl = [
        // Turn 1: user prompt trigger -> 3 streaming chunks -> winning chunk at +2.6s (t0=0.0, t1=0.6, t2=2.6)
        r#"{"type":"user","sessionId":"claude-multi","timestamp":"2026-09-10T10:00:00.000Z","cwd":"/work/claude","message":{"role":"user","content":"explain borrow checker"}}"#,
        r#"{"type":"assistant","sessionId":"claude-multi","requestId":"req_1","timestamp":"2026-09-10T10:00:00.600Z","message":{"id":"msg_1","model":"claude-sonnet-5","usage":{"input_tokens":100,"output_tokens":5,"cache_read_input_tokens":500,"cache_creation_input_tokens":0}}}"#,
        r#"{"type":"assistant","sessionId":"claude-multi","requestId":"req_1","timestamp":"2026-09-10T10:00:01.600Z","message":{"id":"msg_1","model":"claude-sonnet-5","usage":{"input_tokens":100,"output_tokens":150,"cache_read_input_tokens":500,"cache_creation_input_tokens":0}}}"#,
        r#"{"type":"assistant","sessionId":"claude-multi","requestId":"req_1","timestamp":"2026-09-10T10:00:02.600Z","costUSD":0.042,"message":{"id":"msg_1","model":"claude-sonnet-5","stop_reason":"tool_use","usage":{"input_tokens":100,"output_tokens":400,"cache_read_input_tokens":500,"cache_creation_input_tokens":0}}}"#,
        // Turn 2: tool_result user row trigger -> 2 streaming chunks (t0=05.0, t1=05.45, t2=06.45)
        r#"{"type":"user","sessionId":"claude-multi","timestamp":"2026-09-10T10:00:05.000Z","cwd":"/work/claude","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"tu_1","content":"ok"}]}}"#,
        r#"{"type":"assistant","sessionId":"claude-multi","requestId":"req_2","timestamp":"2026-09-10T10:00:05.450Z","message":{"id":"msg_2","model":"claude-sonnet-5","usage":{"input_tokens":120,"output_tokens":20,"cache_read_input_tokens":900,"cache_creation_input_tokens":0}}}"#,
        r#"{"type":"assistant","sessionId":"claude-multi","requestId":"req_2","timestamp":"2026-09-10T10:00:06.450Z","costUSD":0.031,"message":{"id":"msg_2","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":120,"output_tokens":250,"cache_read_input_tokens":900,"cache_creation_input_tokens":0}}}"#,
    ]
    .join("\n");

    let qoder_jsonl = [
        r#"{"type":"user","sessionId":"qoder-multi","timestamp":"2026-09-10T11:00:00.000Z","cwd":"/work/qoder"}"#,
        r#"{"type":"assistant","sessionId":"qoder-multi","requestId":"q_req_1","timestamp":"2026-09-10T11:00:01.200Z","message":{"id":"q_msg_1","model":"qwen3-coder-plus","usage":{"input_tokens":40,"output_tokens":12,"cache_read_input_tokens":300,"cache_creation_input_tokens":0}}}"#,
        r#"{"type":"assistant","sessionId":"qoder-multi","requestId":"q_req_1","timestamp":"2026-09-10T11:00:03.200Z","message":{"id":"q_msg_1","model":"qwen3-coder-plus","stop_reason":"end_turn","usage":{"input_tokens":40,"output_tokens":300,"cache_read_input_tokens":300,"cache_creation_input_tokens":0}}}"#,
    ]
    .join("\n");

    let qoder_cn_jsonl = [
        r#"{"type":"user","sessionId":"qoder-cn-multi","timestamp":"2026-09-10T12:00:00.000Z","cwd":"/work/qoder-cn"}"#,
        r#"{"type":"assistant","sessionId":"qoder-cn-multi","requestId":"qcn_req_1","timestamp":"2026-09-10T12:00:00.800Z","message":{"id":"qcn_msg_1","model":"glm-5","usage":{"input_tokens":60,"output_tokens":15,"cache_read_input_tokens":200,"cache_creation_input_tokens":0}}}"#,
        r#"{"type":"assistant","sessionId":"qoder-cn-multi","requestId":"qcn_req_1","timestamp":"2026-09-10T12:00:02.800Z","message":{"id":"qcn_msg_1","model":"glm-5","stop_reason":"end_turn","usage":{"input_tokens":60,"output_tokens":200,"cache_read_input_tokens":200,"cache_creation_input_tokens":0}}}"#,
    ]
    .join("\n");

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_jsonl(
        home,
        ".claude/projects/-work-claude/claude-multi.jsonl",
        &claude_jsonl,
    );
    write_jsonl(
        home,
        ".qoder/projects/-work-qoder/qoder-multi.jsonl",
        &qoder_jsonl,
    );
    write_jsonl(
        home,
        ".qoder-cn/projects/-work-qoder-cn/qoder-cn-multi.jsonl",
        &qoder_cn_jsonl,
    );

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    // 1. 「明细调用」分页查询 (newest first: qoder_cn, qoder, claude turn2, claude turn1)
    let calls =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    assert_eq!(calls.total, 4);

    assert_eq!(calls.rows[0].source, "qoder_cn");
    assert_eq!(calls.rows[0].occurred_at, "2026-09-10T12:00:02.800Z");
    assert_eq!(calls.rows[0].ttft_ms, Some(800));
    assert!((calls.rows[0].tokens_per_second.unwrap() - 100.0).abs() < 1e-6);

    assert_eq!(calls.rows[1].source, "qoder");
    assert_eq!(calls.rows[1].occurred_at, "2026-09-10T11:00:03.200Z");
    assert_eq!(calls.rows[1].ttft_ms, Some(1200));
    assert!((calls.rows[1].tokens_per_second.unwrap() - 150.0).abs() < 1e-6);

    assert_eq!(calls.rows[2].source, "claude");
    assert_eq!(calls.rows[2].occurred_at, "2026-09-10T10:00:06.450Z");
    assert_eq!(calls.rows[2].ttft_ms, Some(450));
    assert!((calls.rows[2].tokens_per_second.unwrap() - 250.0).abs() < 1e-6);

    assert_eq!(calls.rows[3].source, "claude");
    assert_eq!(calls.rows[3].occurred_at, "2026-09-10T10:00:02.600Z");
    assert_eq!(calls.rows[3].ttft_ms, Some(600));
    assert!((calls.rows[3].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);

    // 2. 会话详情「用量明细」分页查询 (oldest first)
    let claude_conv =
        conversation::usage_records_page(&conn, "claude", "claude-multi", 1, 50).unwrap();
    assert_eq!(claude_conv.total, 2);
    assert_eq!(claude_conv.rows[0].occurred_at, "2026-09-10T10:00:02.600Z");
    assert_eq!(claude_conv.rows[0].ttft_ms, Some(600));
    assert!((claude_conv.rows[0].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);
    assert_eq!(claude_conv.rows[1].occurred_at, "2026-09-10T10:00:06.450Z");
    assert_eq!(claude_conv.rows[1].ttft_ms, Some(450));
    assert!((claude_conv.rows[1].tokens_per_second.unwrap() - 250.0).abs() < 1e-6);

    let qoder_conv =
        conversation::usage_records_page(&conn, "qoder", "qoder-multi", 1, 50).unwrap();
    assert_eq!(qoder_conv.total, 1);
    assert_eq!(qoder_conv.rows[0].ttft_ms, Some(1200));
    assert!((qoder_conv.rows[0].tokens_per_second.unwrap() - 150.0).abs() < 1e-6);

    let qoder_cn_conv =
        conversation::usage_records_page(&conn, "qoder_cn", "qoder-cn-multi", 1, 50).unwrap();
    assert_eq!(qoder_cn_conv.total, 1);
    assert_eq!(qoder_cn_conv.rows[0].ttft_ms, Some(800));
    assert!((qoder_cn_conv.rows[0].tokens_per_second.unwrap() - 100.0).abs() < 1e-6);
}

#[test]
fn missing_or_consumed_or_replay_trigger_only_clears_ttft_while_preserving_decode_speed() {
    let jsonl = [
        // Turn 1 (sliced session start: no preceding user row) -> ttft=None, decode=2000ms, output=240 -> 120 tok/s
        r#"{"type":"assistant","sessionId":"claude-triggers","requestId":"req_slice","timestamp":"2026-09-10T10:00:01.000Z","cwd":"/work/claude","message":{"id":"msg_slice","model":"claude-sonnet-5","usage":{"input_tokens":50,"output_tokens":10}}}"#,
        r#"{"type":"assistant","sessionId":"claude-triggers","requestId":"req_slice","timestamp":"2026-09-10T10:00:03.000Z","message":{"id":"msg_slice","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":50,"output_tokens":240}}}"#,
        // Real user row followed by isMeta + isReplay + isSidechain user rows (must NOT overwrite or erase real t0=10:00:10.000Z)
        r#"{"type":"user","sessionId":"claude-triggers","timestamp":"2026-09-10T10:00:10.000Z","cwd":"/work/claude","message":{"role":"user","content":"run checks"}}"#,
        r#"{"type":"user","sessionId":"claude-triggers","isMeta":true,"timestamp":"2026-09-10T10:00:10.200Z","message":{"role":"user","content":"<local-command-caveat/>"}}"#,
        r#"{"type":"user","sessionId":"claude-triggers","isReplay":true,"timestamp":"2026-09-10T10:00:10.300Z","message":{"role":"user","content":"replayed"}}"#,
        r#"{"type":"user","sessionId":"claude-triggers","isSidechain":true,"timestamp":"2026-09-10T10:00:10.400Z","message":{"role":"user","content":"sidechain user"}}"#,
        // Turn 2: consumes t0=10:00:10.000Z -> ttft=500ms, decode=1000ms, output=200 -> 200 tok/s
        r#"{"type":"assistant","sessionId":"claude-triggers","requestId":"req_2","timestamp":"2026-09-10T10:00:10.500Z","message":{"id":"msg_2","model":"claude-sonnet-5","usage":{"input_tokens":60,"output_tokens":10}}}"#,
        r#"{"type":"assistant","sessionId":"claude-triggers","requestId":"req_2","timestamp":"2026-09-10T10:00:11.500Z","message":{"id":"msg_2","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":60,"output_tokens":200}}}"#,
        // Turn 3: consecutive assistant request without new user/tool_result -> t0 already consumed! ttft=None, decode=2000ms, output=300 -> 150 tok/s
        r#"{"type":"assistant","sessionId":"claude-triggers","requestId":"req_3","timestamp":"2026-09-10T10:00:15.000Z","message":{"id":"msg_3","model":"claude-sonnet-5","usage":{"input_tokens":70,"output_tokens":15}}}"#,
        r#"{"type":"assistant","sessionId":"claude-triggers","requestId":"req_3","timestamp":"2026-09-10T10:00:17.000Z","message":{"id":"msg_3","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":70,"output_tokens":300}}}"#,
        // Standalone replay-only user row must NOT create a trigger for Turn 4
        r#"{"type":"user","sessionId":"claude-triggers","isReplay":true,"timestamp":"2026-09-10T10:00:20.000Z","message":{"role":"user","content":"replayed prompt"}}"#,
        r#"{"type":"assistant","sessionId":"claude-triggers","requestId":"req_4","timestamp":"2026-09-10T10:00:20.500Z","message":{"id":"msg_4","model":"claude-sonnet-5","usage":{"input_tokens":80,"output_tokens":10}}}"#,
        r#"{"type":"assistant","sessionId":"claude-triggers","requestId":"req_4","timestamp":"2026-09-10T10:00:22.500Z","message":{"id":"msg_4","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":80,"output_tokens":400}}}"#,
        // Turn 5: non-monotonic t0 >= t1 (t0=10:00:30.000Z, t1=10:00:30.000Z, t2=10:00:31.000Z) -> ttft=None, decode=1000ms, output=150 -> 150 tok/s
        r#"{"type":"user","sessionId":"claude-triggers","timestamp":"2026-09-10T10:00:30.000Z","message":{"role":"user","content":"clock tie"}}"#,
        r#"{"type":"assistant","sessionId":"claude-triggers","requestId":"req_5","timestamp":"2026-09-10T10:00:30.000Z","message":{"id":"msg_5","model":"claude-sonnet-5","usage":{"input_tokens":80,"output_tokens":10}}}"#,
        r#"{"type":"assistant","sessionId":"claude-triggers","requestId":"req_5","timestamp":"2026-09-10T10:00:31.000Z","message":{"id":"msg_5","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":80,"output_tokens":150}}}"#,
        // Turn 6: ttft > 600_000ms (10m + 1ms sleep gap) -> sanitized to None in DB, valid decode_ms preserved
        r#"{"type":"user","sessionId":"claude-triggers","timestamp":"2026-09-10T10:01:00.000Z","message":{"role":"user","content":"sleep gap"}}"#,
        r#"{"type":"assistant","sessionId":"claude-triggers","requestId":"req_6","timestamp":"2026-09-10T10:11:00.001Z","message":{"id":"msg_6","model":"claude-sonnet-5","usage":{"input_tokens":80,"output_tokens":10}}}"#,
        r#"{"type":"assistant","sessionId":"claude-triggers","requestId":"req_6","timestamp":"2026-09-10T10:11:01.001Z","message":{"id":"msg_6","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":80,"output_tokens":220}}}"#,
    ]
    .join("\n");

    let dir = tempfile::tempdir().unwrap();
    write_jsonl(
        dir.path(),
        ".claude/projects/-work-claude/claude-triggers.jsonl",
        &jsonl,
    );

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, dir.path()).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    // Persisted DB check: over-10m ttft must be sanitized before storage while decode_ms stays intact
    let persisted = store::load_all(&conn).unwrap();
    assert_eq!(persisted.len(), 6);
    assert_eq!(persisted[5].ttft_ms, None);
    assert_eq!(persisted[5].decode_ms, Some(1000));

    // Conversation usage table (oldest first)
    let conv = conversation::usage_records_page(&conn, "claude", "claude-triggers", 1, 50).unwrap();
    assert_eq!(conv.total, 6);

    // Turn 1: sliced start -> ttft=None, tps=120
    assert_eq!(conv.rows[0].ttft_ms, None);
    assert!((conv.rows[0].tokens_per_second.unwrap() - 120.0).abs() < 1e-6);
    // Turn 2: real user trigger preserved past meta/replay/sidechain user rows -> ttft=500, tps=200
    assert_eq!(conv.rows[1].ttft_ms, Some(500));
    assert!((conv.rows[1].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);
    // Turn 3: consecutive assistant -> t0 not reused -> ttft=None, tps=150
    assert_eq!(conv.rows[2].ttft_ms, None);
    assert!((conv.rows[2].tokens_per_second.unwrap() - 150.0).abs() < 1e-6);
    // Turn 4: replay-only user -> ttft=None, tps=200
    assert_eq!(conv.rows[3].ttft_ms, None);
    assert!((conv.rows[3].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);
    // Turn 5: t0 == t1 -> ttft=None, tps=150
    assert_eq!(conv.rows[4].ttft_ms, None);
    assert!((conv.rows[4].tokens_per_second.unwrap() - 150.0).abs() < 1e-6);
    // Turn 6: ttft=600_001ms -> ttft=None, tps=220
    assert_eq!(conv.rows[5].ttft_ms, None);
    assert!((conv.rows[5].tokens_per_second.unwrap() - 220.0).abs() < 1e-6);

    // Usage calls table (newest first) must agree with conversation table
    let calls =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    assert_eq!(calls.total, 6);
    for (conv_row, call_row) in conv.rows.iter().rev().zip(calls.rows.iter()) {
        assert_eq!(call_row.ttft_ms, conv_row.ttft_ms);
        assert_eq!(call_row.tokens_per_second, conv_row.tokens_per_second);
    }
}

#[test]
fn single_row_equal_ts_anonymous_advisor_and_sidechain_replays_never_fabricate_timing() {
    let jsonl = [
        // 1. Single-row flushed assistant after user prompt -> MUST be None (never t2 - t0 as TTFT),
        //    and MUST consume t0 so the next turn cannot borrow it.
        r#"{"type":"user","sessionId":"claude-degrade","timestamp":"2026-09-10T10:00:00.000Z","cwd":"/work/claude","message":{"role":"user","content":"quick question"}}"#,
        r#"{"type":"assistant","sessionId":"claude-degrade","requestId":"req_single","timestamp":"2026-09-10T10:00:04.000Z","message":{"id":"msg_single","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":50,"output_tokens":300}}}"#,
        // 2. Follow-up multi-chunk turn without new user row -> t0 was consumed by single-row turn,
        //    so ttft=None while decode_ms=1000ms (200 tok/s) is preserved.
        r#"{"type":"assistant","sessionId":"claude-degrade","requestId":"req_after_single","timestamp":"2026-09-10T10:00:06.000Z","message":{"id":"msg_after_single","model":"claude-sonnet-5","usage":{"input_tokens":50,"output_tokens":10}}}"#,
        r#"{"type":"assistant","sessionId":"claude-degrade","requestId":"req_after_single","timestamp":"2026-09-10T10:00:07.000Z","message":{"id":"msg_after_single","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":50,"output_tokens":200}}}"#,
        // 3. Two chunks with identical timestamps (t1 == t2) -> both None
        r#"{"type":"user","sessionId":"claude-degrade","timestamp":"2026-09-10T10:00:10.000Z","message":{"role":"user","content":"same ts chunks"}}"#,
        r#"{"type":"assistant","sessionId":"claude-degrade","requestId":"req_same_ts","timestamp":"2026-09-10T10:00:11.000Z","message":{"id":"msg_same_ts","model":"claude-sonnet-5","usage":{"input_tokens":50,"output_tokens":10}}}"#,
        r#"{"type":"assistant","sessionId":"claude-degrade","requestId":"req_same_ts","timestamp":"2026-09-10T10:00:11.000Z","message":{"id":"msg_same_ts","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":50,"output_tokens":250}}}"#,
        // 4. Winner arrives first, stale non-winning chunk arrives later -> t1 == winning t2 -> both None
        r#"{"type":"user","sessionId":"claude-degrade","timestamp":"2026-09-10T10:00:20.000Z","message":{"role":"user","content":"stale loser"}}"#,
        r#"{"type":"assistant","sessionId":"claude-degrade","requestId":"req_stale","timestamp":"2026-09-10T10:00:21.000Z","message":{"id":"msg_stale","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":50,"output_tokens":250}}}"#,
        r#"{"type":"assistant","sessionId":"claude-degrade","requestId":"req_stale","timestamp":"2026-09-10T10:00:23.000Z","message":{"id":"msg_stale","model":"claude-sonnet-5","usage":{"input_tokens":50,"output_tokens":10}}}"#,
        // 5. Anonymous record (no message.id) after user row -> both None, and consumes t0
        r#"{"type":"user","sessionId":"claude-degrade","timestamp":"2026-09-10T10:00:30.000Z","message":{"role":"user","content":"anon"}}"#,
        r#"{"type":"assistant","sessionId":"claude-degrade","timestamp":"2026-09-10T10:00:31.000Z","message":{"model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":50,"output_tokens":300}}}"#,
        r#"{"type":"assistant","sessionId":"claude-degrade","requestId":"req_after_anon","timestamp":"2026-09-10T10:00:35.000Z","message":{"id":"msg_after_anon","model":"claude-sonnet-5","usage":{"input_tokens":50,"output_tokens":10}}}"#,
        r#"{"type":"assistant","sessionId":"claude-degrade","requestId":"req_after_anon","timestamp":"2026-09-10T10:00:36.000Z","message":{"id":"msg_after_anon","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":50,"output_tokens":200}}}"#,
        // 6. Multi-chunk parent with nested advisor_message sub-record -> parent gets timing, advisor MUST stay None
        r#"{"type":"user","sessionId":"claude-degrade","timestamp":"2026-09-10T10:00:40.000Z","message":{"role":"user","content":"review with advisor"}}"#,
        r#"{"type":"assistant","sessionId":"claude-degrade","requestId":"req_adv","timestamp":"2026-09-10T10:00:40.700Z","message":{"id":"msg_adv","model":"claude-sonnet-5","usage":{"input_tokens":50,"output_tokens":20}}}"#,
        r#"{"type":"assistant","sessionId":"claude-degrade","requestId":"req_adv","timestamp":"2026-09-10T10:00:42.700Z","message":{"id":"msg_adv","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":50,"output_tokens":300,"iterations":[{"type":"advisor_message","model":"claude-opus-4-5-20251101","input_tokens":1000,"output_tokens":250},{"type":"message","model":"claude-sonnet-5","input_tokens":50,"output_tokens":300}]}}}"#,
    ]
    .join("\n");

    let sidechain_jsonl = [
        // Sidechain replay BEFORE parent with SAME key must NOT steal t0 or turn single-row parent into multi-chunk
        r#"{"type":"user","sessionId":"claude-sidechain","timestamp":"2026-09-10T11:00:00.000Z","cwd":"/work/claude","message":{"role":"user","content":"turn a"}}"#,
        r#"{"type":"assistant","sessionId":"claude-sidechain","requestId":"req_sc_same","isSidechain":true,"timestamp":"2026-09-10T11:00:00.200Z","message":{"id":"msg_sc_same","model":"claude-sonnet-5","usage":{"input_tokens":10,"output_tokens":5}}}"#,
        r#"{"type":"assistant","sessionId":"claude-sidechain","requestId":"req_sc_same","timestamp":"2026-09-10T11:00:01.000Z","message":{"id":"msg_sc_same","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":10,"output_tokens":200}}}"#,
        // Sidechain replay AFTER parent with SAME key must NOT turn single-row parent into multi-chunk
        r#"{"type":"user","sessionId":"claude-sidechain","timestamp":"2026-09-10T11:00:10.000Z","message":{"role":"user","content":"turn b"}}"#,
        r#"{"type":"assistant","sessionId":"claude-sidechain","requestId":"req_sc_after","timestamp":"2026-09-10T11:00:11.000Z","message":{"id":"msg_sc_after","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":10,"output_tokens":200}}}"#,
        r#"{"type":"assistant","sessionId":"claude-sidechain","requestId":"req_sc_after","isSidechain":true,"timestamp":"2026-09-10T11:00:13.000Z","message":{"id":"msg_sc_after","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":10,"output_tokens":999}}}"#,
        // Sidechain replay with DIFFERENT requestId arriving BEFORE parent must NOT consume parent's t0
        r#"{"type":"user","sessionId":"claude-sidechain","timestamp":"2026-09-10T11:00:20.000Z","message":{"role":"user","content":"turn c"}}"#,
        r#"{"type":"assistant","sessionId":"claude-sidechain","requestId":"req_sc_diff_replay","isSidechain":true,"timestamp":"2026-09-10T11:00:20.100Z","message":{"id":"msg_sc_diff","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":10,"output_tokens":50}}}"#,
        r#"{"type":"assistant","sessionId":"claude-sidechain","requestId":"req_sc_diff_parent","timestamp":"2026-09-10T11:00:20.500Z","message":{"id":"msg_sc_diff","model":"claude-sonnet-5","usage":{"input_tokens":10,"output_tokens":10}}}"#,
        r#"{"type":"assistant","sessionId":"claude-sidechain","requestId":"req_sc_diff_parent","timestamp":"2026-09-10T11:00:21.500Z","message":{"id":"msg_sc_diff","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":10,"output_tokens":300}}}"#,
    ]
    .join("\n");

    let dir = tempfile::tempdir().unwrap();
    write_jsonl(
        dir.path(),
        ".claude/projects/-work-claude/claude-degrade.jsonl",
        &jsonl,
    );
    write_jsonl(
        dir.path(),
        ".claude/projects/-work-claude/claude-sidechain.jsonl",
        &sidechain_jsonl,
    );

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, dir.path()).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    // Inspect claude-degrade via conversation::usage_records_page (oldest first)
    let degrade =
        conversation::usage_records_page(&conn, "claude", "claude-degrade", 1, 50).unwrap();
    assert_eq!(degrade.total, 8);

    // 1. Single-row flushed turn (10:00:04.000Z): both None
    assert_eq!(degrade.rows[0].occurred_at, "2026-09-10T10:00:04.000Z");
    assert_eq!(degrade.rows[0].ttft_ms, None);
    assert_eq!(degrade.rows[0].tokens_per_second, None);

    // 2. Multi-chunk after single-row (10:00:07.000Z): ttft=None, tps=200
    assert_eq!(degrade.rows[1].occurred_at, "2026-09-10T10:00:07.000Z");
    assert_eq!(degrade.rows[1].ttft_ms, None);
    assert!((degrade.rows[1].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);

    // 3. Equal-ts two chunks (10:00:11.000Z): both None
    assert_eq!(degrade.rows[2].occurred_at, "2026-09-10T10:00:11.000Z");
    assert_eq!(degrade.rows[2].ttft_ms, None);
    assert_eq!(degrade.rows[2].tokens_per_second, None);

    // 4. Stale loser after winner (10:00:21.000Z): both None
    assert_eq!(degrade.rows[3].occurred_at, "2026-09-10T10:00:21.000Z");
    assert_eq!(degrade.rows[3].ttft_ms, None);
    assert_eq!(degrade.rows[3].tokens_per_second, None);

    // 5. Anonymous without message.id (10:00:31.000Z): both None
    assert_eq!(degrade.rows[4].occurred_at, "2026-09-10T10:00:31.000Z");
    assert_eq!(degrade.rows[4].ttft_ms, None);
    assert_eq!(degrade.rows[4].tokens_per_second, None);

    // 6. Multi-chunk after anonymous (10:00:36.000Z): t0 was consumed by anon -> ttft=None, tps=200
    assert_eq!(degrade.rows[5].occurred_at, "2026-09-10T10:00:36.000Z");
    assert_eq!(degrade.rows[5].ttft_ms, None);
    assert!((degrade.rows[5].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);

    // 7 & 8. Multi-chunk parent + nested advisor_message at 10:00:42.700Z
    let parent_adv = degrade
        .rows
        .iter()
        .find(|r| r.occurred_at == "2026-09-10T10:00:42.700Z" && r.model == "claude-sonnet-5")
        .expect("parent advisor turn");
    assert_eq!(parent_adv.ttft_ms, Some(700));
    assert!((parent_adv.tokens_per_second.unwrap() - 150.0).abs() < 1e-6);

    let child_adv = degrade
        .rows
        .iter()
        .find(|r| {
            r.occurred_at == "2026-09-10T10:00:42.700Z" && r.model == "claude-opus-4-5-20251101"
        })
        .expect("nested advisor_message sub-record");
    assert_eq!(child_adv.ttft_ms, None);
    assert_eq!(child_adv.tokens_per_second, None);

    // Also verify raw persisted decode_ms is None for single-row, anonymous, and advisor records
    let persisted = store::load_all(&conn).unwrap();
    let persisted_adv = persisted
        .iter()
        .find(|r| r.model == "claude-opus-4-5-20251101")
        .expect("persisted advisor");
    assert_eq!(persisted_adv.ttft_ms, None);
    assert_eq!(persisted_adv.decode_ms, None);

    // Inspect claude-sidechain
    let sidechain =
        conversation::usage_records_page(&conn, "claude", "claude-sidechain", 1, 50).unwrap();
    assert_eq!(sidechain.total, 3);

    // Turn A (sidechain before parent, same key, single-row parent): both None
    assert_eq!(sidechain.rows[0].occurred_at, "2026-09-10T11:00:01.000Z");
    assert_eq!(sidechain.rows[0].ttft_ms, None);
    assert_eq!(sidechain.rows[0].tokens_per_second, None);

    // Turn B (sidechain after parent, same key, single-row parent): both None, output=200 (parent won)
    assert_eq!(sidechain.rows[1].occurred_at, "2026-09-10T11:00:11.000Z");
    assert_eq!(sidechain.rows[1].output_tokens, 200);
    assert_eq!(sidechain.rows[1].ttft_ms, None);
    assert_eq!(sidechain.rows[1].tokens_per_second, None);

    // Turn C (sidechain with diff requestId before multi-chunk parent): parent keeps t0=20.0, t1=20.5, t2=21.5 -> ttft=500ms, tps=300
    assert_eq!(sidechain.rows[2].occurred_at, "2026-09-10T11:00:21.500Z");
    assert_eq!(sidechain.rows[2].ttft_ms, Some(500));
    assert!((sidechain.rows[2].tokens_per_second.unwrap() - 300.0).abs() < 1e-6);
}

#[test]
fn standalone_subagent_emits_ttft_while_interleaved_sidechain_replays_stay_isolated() {
    let parent_jsonl = [
        // Main turn 1: real main user prompt followed by interleaved sidechain user + sidechain replay
        // Main turn must keep main t0=10:00:00.000Z -> ttft=500ms, decode=2000ms, output=300 -> 150 tok/s
        r#"{"type":"user","sessionId":"sess-main","timestamp":"2026-09-10T10:00:00.000Z","cwd":"/work/claude","message":{"role":"user","content":"delegate task"}}"#,
        r#"{"type":"user","sessionId":"sess-main","isSidechain":true,"timestamp":"2026-09-10T10:00:00.200Z","message":{"role":"user","content":"sidechain prompt"}}"#,
        r#"{"type":"assistant","sessionId":"sess-main","requestId":"req_main_replay","isSidechain":true,"timestamp":"2026-09-10T10:00:00.300Z","message":{"id":"msg_main_1","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":10,"output_tokens":50}}}"#,
        r#"{"type":"assistant","sessionId":"sess-main","requestId":"req_main_1","timestamp":"2026-09-10T10:00:00.500Z","message":{"id":"msg_main_1","model":"claude-sonnet-5","usage":{"input_tokens":80,"output_tokens":15}}}"#,
        r#"{"type":"assistant","sessionId":"sess-main","requestId":"req_main_1","timestamp":"2026-09-10T10:00:02.500Z","message":{"id":"msg_main_1","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":80,"output_tokens":300}}}"#,
        // Main turn 2: single-row main assistant followed by same-key sidechain replay -> still None
        r#"{"type":"user","sessionId":"sess-main","timestamp":"2026-09-10T10:00:10.000Z","message":{"role":"user","content":"summarize"}}"#,
        r#"{"type":"assistant","sessionId":"sess-main","requestId":"req_main_2","timestamp":"2026-09-10T10:00:11.000Z","message":{"id":"msg_main_2","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":90,"output_tokens":200}}}"#,
        r#"{"type":"assistant","sessionId":"sess-main","requestId":"req_main_2","isSidechain":true,"timestamp":"2026-09-10T10:00:13.000Z","message":{"id":"msg_main_2","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":90,"output_tokens":999}}}"#,
    ]
    .join("\n");

    let subagent_jsonl = [
        // Replayed parent user (isReplay=true) and replayed parent assistant (msg_main_1 in parent file)
        r#"{"type":"user","sessionId":"sess-main","isSidechain":true,"isReplay":true,"timestamp":"2026-09-10T10:00:00.000Z","cwd":"/work/claude","message":{"role":"user","content":"delegate task"}}"#,
        r#"{"type":"assistant","sessionId":"sess-main","requestId":"req_parent_in_sub","isSidechain":true,"timestamp":"2026-09-10T10:00:02.500Z","message":{"id":"msg_main_1","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":80,"output_tokens":300}}}"#,
        // Subagent turn 1: non-replay sidechain user -> multi-chunk sidechain assistant
        // t0=03.0, t1=03.4, t2=05.4 -> ttft=400ms, decode=2000ms, output=400 -> 200 tok/s
        r#"{"type":"user","sessionId":"sess-main","agentId":"agent-sub","isSidechain":true,"timestamp":"2026-09-10T10:00:03.000Z","cwd":"/work/claude","message":{"role":"user","content":"inspect module"}}"#,
        r#"{"type":"assistant","sessionId":"sess-main","agentId":"agent-sub","isSidechain":true,"requestId":"req_sub_1","timestamp":"2026-09-10T10:00:03.400Z","message":{"id":"msg_sub_1","model":"claude-haiku-4-5","usage":{"input_tokens":40,"output_tokens":20}}}"#,
        r#"{"type":"assistant","sessionId":"sess-main","agentId":"agent-sub","isSidechain":true,"requestId":"req_sub_1","timestamp":"2026-09-10T10:00:05.400Z","message":{"id":"msg_sub_1","model":"claude-haiku-4-5","stop_reason":"end_turn","usage":{"input_tokens":40,"output_tokens":400}}}"#,
        // Subagent turn 2: consecutive sidechain assistant without new user -> t0 consumed (ttft=None), decode=1000ms, output=250 -> 250 tok/s
        r#"{"type":"assistant","sessionId":"sess-main","agentId":"agent-sub","isSidechain":true,"requestId":"req_sub_2","timestamp":"2026-09-10T10:00:06.000Z","message":{"id":"msg_sub_2","model":"claude-haiku-4-5","usage":{"input_tokens":45,"output_tokens":10}}}"#,
        r#"{"type":"assistant","sessionId":"sess-main","agentId":"agent-sub","isSidechain":true,"requestId":"req_sub_2","timestamp":"2026-09-10T10:00:07.000Z","message":{"id":"msg_sub_2","model":"claude-haiku-4-5","stop_reason":"end_turn","usage":{"input_tokens":45,"output_tokens":250}}}"#,
    ]
    .join("\n");

    let dir = tempfile::tempdir().unwrap();
    write_jsonl(
        dir.path(),
        ".claude/projects/-work-claude/sess-main/chat.jsonl",
        &parent_jsonl,
    );
    write_jsonl(
        dir.path(),
        ".claude/projects/-work-claude/sess-main/subagents/agent-sub.jsonl",
        &subagent_jsonl,
    );

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, dir.path()).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    // Main session checks
    let main_conv = conversation::usage_records_page(&conn, "claude", "sess-main", 1, 50).unwrap();
    assert_eq!(main_conv.total, 2);
    assert_eq!(main_conv.rows[0].occurred_at, "2026-09-10T10:00:02.500Z");
    assert_eq!(main_conv.rows[0].ttft_ms, Some(500));
    assert!((main_conv.rows[0].tokens_per_second.unwrap() - 150.0).abs() < 1e-6);
    assert_eq!(main_conv.rows[1].occurred_at, "2026-09-10T10:00:11.000Z");
    assert_eq!(main_conv.rows[1].output_tokens, 200);
    assert_eq!(main_conv.rows[1].ttft_ms, None);
    assert_eq!(main_conv.rows[1].tokens_per_second, None);

    // Standalone subagent checks
    let sub_conv = conversation::usage_records_page(&conn, "claude", "agent-sub", 1, 50).unwrap();
    assert_eq!(sub_conv.total, 2);
    assert_eq!(sub_conv.rows[0].occurred_at, "2026-09-10T10:00:05.400Z");
    assert_eq!(sub_conv.rows[0].ttft_ms, Some(400));
    assert!((sub_conv.rows[0].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);
    assert_eq!(sub_conv.rows[1].occurred_at, "2026-09-10T10:00:07.000Z");
    assert_eq!(sub_conv.rows[1].ttft_ms, None);
    assert!((sub_conv.rows[1].tokens_per_second.unwrap() - 250.0).abs() < 1e-6);

    // Usage calls table agrees with conversation table
    let calls =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    assert_eq!(calls.total, 4);
    let sub_call_1 = calls
        .rows
        .iter()
        .find(|r| r.session_id == "agent-sub" && r.occurred_at == "2026-09-10T10:00:05.400Z")
        .expect("subagent turn 1 call row");
    assert_eq!(sub_call_1.ttft_ms, Some(400));
    assert!((sub_call_1.tokens_per_second.unwrap() - 200.0).abs() < 1e-6);
}

#[test]
fn stale_adapter_version_backfills_claude_qoder_qoder_cn_with_zero_drift_on_fields_and_fingerprint()
{
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();

    // Existing shipped fixtures (claude-dedup, qoder-dedup, qoder-cn-dedup) + high-output multi-chunk
    let claude_path = write_home_fixture(
        home,
        ".claude/projects/-Users-zhangyanhua-AI-cli/s-claude.jsonl",
        "claude-dedup.jsonl",
    );
    let qoder_path = write_home_fixture(
        home,
        ".qoder/projects/-work-qoder/s-qoder.jsonl",
        "qoder-dedup.jsonl",
    );
    let qoder_cn_path = write_home_fixture(
        home,
        ".qoder-cn/projects/-work-qoder-cn/s-qoder-cn.jsonl",
        "qoder-cn-dedup.jsonl",
    );
    let claude_fast_path = write_jsonl(
        home,
        ".claude/projects/-work-claude/fast.jsonl",
        &[
            r#"{"type":"user","sessionId":"s-claude-fast","timestamp":"2026-09-10T08:00:00.000Z","cwd":"/work/claude"}"#,
            r#"{"type":"assistant","sessionId":"s-claude-fast","requestId":"req_fast","timestamp":"2026-09-10T08:00:00.500Z","costUSD":0.01,"message":{"id":"msg_fast","model":"claude-sonnet-5","usage":{"input_tokens":100,"output_tokens":20,"cache_read_input_tokens":500,"cache_creation_input_tokens":100,"cache_creation":{"ephemeral_1h_input_tokens":40,"ephemeral_5m_input_tokens":60}}}}"#,
            r#"{"type":"assistant","sessionId":"s-claude-fast","requestId":"req_fast","timestamp":"2026-09-10T08:00:02.500Z","costUSD":0.088,"message":{"id":"msg_fast","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":100,"output_tokens":400,"cache_read_input_tokens":500,"cache_creation_input_tokens":100,"cache_creation":{"ephemeral_1h_input_tokens":40,"ephemeral_5m_input_tokens":60}}}}"#,
        ]
        .join("\n"),
    );

    let tracked_paths: Vec<String> = [claude_path, qoder_path, qoder_cn_path, claude_fast_path]
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();

    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();

    // Simulate pre-#448 cached state: older ADAPTER_VERSION and NULL timing columns
    for path in &tracked_paths {
        conn.execute(
            "UPDATE ingested_files SET adapter_version = ?1 WHERE path = ?2",
            rusqlite::params![store::ADAPTER_VERSION - 1, path],
        )
        .unwrap();
    }
    conn.execute(
        "UPDATE usage_records SET ttft_ms = NULL, decode_ms = NULL",
        [],
    )
    .unwrap();

    let prices = PriceTable::default();
    let before_records = store::load_all(&conn).unwrap();
    assert_eq!(before_records.len(), 5);
    assert!(before_records
        .iter()
        .all(|r| r.ttft_ms.is_none() && r.decode_ms.is_none()));
    let before_push = crate::push::payload::build_usage(&before_records, &prices);
    let mut before_fingerprints: Vec<String> = before_push
        .records
        .iter()
        .map(|r| r.fingerprint.clone())
        .collect();
    before_fingerprints.sort();

    // Normal ingest must automatically re-parse all 4 stale files and backfill timing
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);
    assert_eq!(report.files_parsed, 4);

    let cached = store::cached_ingested_files(&conn).unwrap();
    for path in &tracked_paths {
        let entry = cached
            .iter()
            .find(|row| &row.path == path)
            .expect("cached entry");
        assert_eq!(entry.adapter_version, store::ADAPTER_VERSION);
    }

    let after_records = store::load_all(&conn).unwrap();
    assert_eq!(after_records.len(), before_records.len());

    // Zero-drift check on every non-timing field (occurred_at, tokens, 1h cache split, native_cost)
    let key_of = |r: &UsageRecord| {
        (
            r.source.as_str().to_string(),
            r.session_id.clone(),
            r.occurred_at.clone(),
            r.output_tokens,
        )
    };
    let mut before_sorted = before_records.clone();
    let mut after_sorted = after_records.clone();
    before_sorted.sort_by_key(key_of);
    after_sorted.sort_by_key(key_of);
    for (before, after) in before_sorted.iter().zip(after_sorted.iter()) {
        assert_eq!(after.occurred_at, before.occurred_at);
        assert_eq!(after.source, before.source);
        assert_eq!(after.model, before.model);
        assert_eq!(after.provider, before.provider);
        assert_eq!(after.project, before.project);
        assert_eq!(after.session_id, before.session_id);
        assert_eq!(after.input_tokens, before.input_tokens);
        assert_eq!(after.output_tokens, before.output_tokens);
        assert_eq!(after.cache_read_tokens, before.cache_read_tokens);
        assert_eq!(after.cache_creation_tokens, before.cache_creation_tokens);
        assert_eq!(
            after.cache_creation_1h_tokens,
            before.cache_creation_1h_tokens
        );
        assert_eq!(after.reasoning_tokens, before.reasoning_tokens);
        assert_eq!(after.total_tokens, before.total_tokens);
        assert_eq!(after.native_cost, before.native_cost);
    }

    // Zero-drift check on push fingerprints
    let after_push = crate::push::payload::build_usage(&after_records, &prices);
    let mut after_fingerprints: Vec<String> = after_push
        .records
        .iter()
        .map(|r| r.fingerprint.clone())
        .collect();
    after_fingerprints.sort();
    assert_eq!(after_fingerprints, before_fingerprints);

    // Verify exact known-good literals on backfilled records (both raw DB and query DTOs)
    let fast = after_records
        .iter()
        .find(|r| r.session_id == "s-claude-fast")
        .expect("s-claude-fast");
    assert_eq!(fast.occurred_at, "2026-09-10T08:00:02.500Z");
    assert_eq!(fast.output_tokens, 400);
    assert_eq!(fast.cache_creation_1h_tokens, 40);
    assert!((fast.native_cost.unwrap() - 0.088).abs() < 1e-9);
    assert_eq!(fast.ttft_ms, Some(500));
    assert_eq!(fast.decode_ms, Some(2000));

    let calls = query::usage_calls_page(&conn, &Filter::default(), &prices, 1, 50).unwrap();
    assert_eq!(calls.total, 5);

    let fast_call = calls
        .rows
        .iter()
        .find(|r| r.session_id == "s-claude-fast")
        .expect("fast call row");
    assert_eq!(fast_call.ttft_ms, Some(500));
    assert!((fast_call.tokens_per_second.unwrap() - 200.0).abs() < 1e-6);

    // Existing dedup fixtures have output_tokens < 100 -> ttft exposed, tokens_per_second filtered by guardrail
    let claude_dedup_call = calls
        .rows
        .iter()
        .find(|r| r.session_id == "s-claude" && r.output_tokens == 80)
        .expect("claude-dedup winning row");
    assert_eq!(claude_dedup_call.occurred_at, "2026-04-01T10:00:02.000Z");
    assert_eq!(claude_dedup_call.ttft_ms, Some(1000));
    assert_eq!(claude_dedup_call.tokens_per_second, None);

    let claude_dedup_anon = calls
        .rows
        .iter()
        .find(|r| r.session_id == "s-claude" && r.output_tokens == 4)
        .expect("claude-dedup anonymous row");
    assert_eq!(claude_dedup_anon.ttft_ms, None);
    assert_eq!(claude_dedup_anon.tokens_per_second, None);

    let qoder_dedup_call = calls
        .rows
        .iter()
        .find(|r| r.source == "qoder")
        .expect("qoder-dedup winning row");
    assert_eq!(qoder_dedup_call.occurred_at, "2026-09-27T10:00:12.000Z");
    assert_eq!(qoder_dedup_call.ttft_ms, Some(10_000));
    assert_eq!(qoder_dedup_call.tokens_per_second, None);

    let qoder_cn_dedup_call = calls
        .rows
        .iter()
        .find(|r| r.source == "qoder_cn")
        .expect("qoder-cn-dedup winning row");
    assert_eq!(qoder_cn_dedup_call.occurred_at, "2026-09-27T12:00:09.000Z");
    assert_eq!(qoder_cn_dedup_call.ttft_ms, Some(8_000));
    assert_eq!(qoder_cn_dedup_call.tokens_per_second, None);

    // Subsequent ingest skips all 4 files cleanly
    let second = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(second.files_parsed, 0);
    assert_eq!(second.files_skipped, 4);
}

#[test]
fn same_file_sidechain_replay_before_parent_does_not_consume_sidechain_trigger() {
    let jsonl = [
        // Main prompt sets pending_main_trigger_ms = 10:00:00.000Z
        r#"{"type":"user","sessionId":"sess-replay-order","timestamp":"2026-09-10T10:00:00.000Z","cwd":"/work/claude","message":{"role":"user","content":"main prompt"}}"#,
        // Sidechain prompt sets pending_sidechain_trigger_ms = 10:00:00.200Z
        r#"{"type":"user","sessionId":"sess-replay-order","agentId":"agent-sub-real","isSidechain":true,"timestamp":"2026-09-10T10:00:00.200Z","message":{"role":"user","content":"subagent prompt"}}"#,
        // Same-file sidechain replay with DISTINCT requestId arrives BEFORE parent row msg_parent_later;
        // must be dropped without consuming pending_sidechain_trigger_ms.
        r#"{"type":"assistant","sessionId":"sess-replay-order","agentId":"agent-sub-real","isSidechain":true,"requestId":"req_replay_distinct","timestamp":"2026-09-10T10:00:00.300Z","message":{"id":"msg_parent_later","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":80,"output_tokens":999}}}"#,
        // Genuine multi-chunk sidechain assistant turn -> consumes t0=00.200Z, t1=00.600Z, t2=02.600Z
        // ttft = 400ms, decode = 2000ms, output = 400 -> 200 tok/s
        r#"{"type":"assistant","sessionId":"sess-replay-order","agentId":"agent-sub-real","isSidechain":true,"requestId":"req_sub_real","timestamp":"2026-09-10T10:00:00.600Z","message":{"id":"msg_sub_real","model":"claude-haiku-4-5","usage":{"input_tokens":40,"output_tokens":20}}}"#,
        r#"{"type":"assistant","sessionId":"sess-replay-order","agentId":"agent-sub-real","isSidechain":true,"requestId":"req_sub_real","timestamp":"2026-09-10T10:00:02.600Z","message":{"id":"msg_sub_real","model":"claude-haiku-4-5","stop_reason":"end_turn","usage":{"input_tokens":40,"output_tokens":400}}}"#,
        // Non-sidechain parent row msg_parent_later arrives later -> consumes main t0=00.000Z, t1=00.500Z, t2=01.500Z
        // ttft = 500ms, decode = 1000ms, output = 250 -> 250 tok/s
        r#"{"type":"assistant","sessionId":"sess-replay-order","requestId":"req_parent_real","timestamp":"2026-09-10T10:00:00.500Z","message":{"id":"msg_parent_later","model":"claude-sonnet-5","usage":{"input_tokens":80,"output_tokens":15}}}"#,
        r#"{"type":"assistant","sessionId":"sess-replay-order","requestId":"req_parent_real","timestamp":"2026-09-10T10:00:01.500Z","message":{"id":"msg_parent_later","model":"claude-sonnet-5","stop_reason":"end_turn","usage":{"input_tokens":80,"output_tokens":250}}}"#,
    ]
    .join("\n");

    let dir = tempfile::tempdir().unwrap();
    write_jsonl(
        dir.path(),
        ".claude/projects/-work-claude/sess-replay-order.jsonl",
        &jsonl,
    );

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, dir.path()).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    let calls =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    assert_eq!(calls.total, 2, "replay row must be dropped");

    let sub_conv =
        conversation::usage_records_page(&conn, "claude", "agent-sub-real", 1, 50).unwrap();
    assert_eq!(sub_conv.total, 1);
    assert_eq!(sub_conv.rows[0].output_tokens, 400);
    assert_eq!(sub_conv.rows[0].ttft_ms, Some(400));
    assert!((sub_conv.rows[0].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);

    let main_conv =
        conversation::usage_records_page(&conn, "claude", "sess-replay-order", 1, 50).unwrap();
    assert_eq!(main_conv.total, 1);
    assert_eq!(main_conv.rows[0].output_tokens, 250);
    assert_eq!(main_conv.rows[0].ttft_ms, Some(500));
    assert!((main_conv.rows[0].tokens_per_second.unwrap() - 250.0).abs() < 1e-6);
}
