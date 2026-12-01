use crate::conversation;
use crate::test_support::*;

fn write_codex_rollout(
    home: &std::path::Path,
    relative_path: &str,
    jsonl: &str,
) -> std::path::PathBuf {
    let path = home.join(".codex").join("sessions").join(relative_path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, jsonl).unwrap();
    path
}

fn write_codex_zst_rollout(
    home: &std::path::Path,
    relative_path: &str,
    jsonl: &str,
) -> std::path::PathBuf {
    let path = home.join(".codex").join("sessions").join(relative_path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let compressed = zstd::encode_all(jsonl.as_bytes(), 0).unwrap();
    std::fs::write(&path, compressed).unwrap();
    path
}

fn write_trae_rollout(
    home: &std::path::Path,
    relative_path: &str,
    jsonl: &str,
) -> std::path::PathBuf {
    let path = home
        .join(".trae")
        .join("cli")
        .join("sessions")
        .join(relative_path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, jsonl).unwrap();
    path
}

#[test]
fn codex_and_trae_streaming_turns_expose_ttft_and_tps_on_both_tables() {
    let codex_jsonl = [
        r#"{"type":"session_meta","timestamp":"2026-08-25T10:00:00.000Z","payload":{"id":"codex-stream-1","cwd":"/work/codex","model_provider":"openai"}}"#,
        r#"{"type":"turn_context","timestamp":"2026-08-25T10:00:00.100Z","payload":{"cwd":"/work/codex","model":"gpt-5.3-codex"}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T10:00:01.000Z","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Explain response timing"}]}}"#,
        // First streaming delta is reasoning delta at +450ms -> locks first-token t1
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:00:01.450Z","payload":{"type":"agent_reasoning_delta","delta":"Thinking..."}}"#,
        // First visible text delta opens the speed window; it must NOT move first-token t1
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:00:01.650Z","payload":{"type":"agent_message_delta","delta":"Answer."}}"#,
        // Completion token_count 1800ms after the first text delta: output_tokens=300 (includes reasoning_output_tokens=120)
        // Codex splits output=180, reasoning=120 -> speed counts visible 180 only -> 180 / 1.8s = 100.0 tok/s
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:00:03.450Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":500,"cached_input_tokens":100,"output_tokens":300,"reasoning_output_tokens":120,"total_tokens":800}}}}"#,
    ]
    .join("\n");

    let trae_jsonl = [
        r#"{"type":"session_meta","timestamp":"2026-08-25T10:05:00.000Z","payload":{"id":"trae-stream-1","cwd":"/work/trae","model_provider":"trae"}}"#,
        r#"{"type":"turn_context","timestamp":"2026-08-25T10:05:00.200Z","payload":{"cwd":"/work/trae","model":"gpt-5.3-codex"}}"#,
        // task_started trigger at t0
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:05:01.000Z","payload":{"type":"task_started"}}"#,
        // Item-based streaming reasoning delta at +1250ms -> locks t1
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:05:02.250Z","payload":{"type":"reasoning_content_delta","delta":"Step 1"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:05:02.450Z","payload":{"type":"agent_message_content_delta","delta":"Done"}}"#,
        // Completion 800ms after the first text delta: output=250 (reasoning=50 -> visible 200) -> 250.0 tok/s
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:05:03.250Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":400,"output_tokens":250,"reasoning_output_tokens":50,"total_tokens":650}}}}"#,
    ]
    .join("\n");

    let codex_zst_jsonl = [
        r#"{"type":"session_meta","timestamp":"2026-08-25T10:10:00.000Z","payload":{"id":"codex-zst-1","cwd":"/work/codex","model_provider":"openai"}}"#,
        r#"{"type":"turn_context","timestamp":"2026-08-25T10:10:00.100Z","payload":{"cwd":"/work/codex","model":"gpt-5.3-codex"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:10:01.000Z","payload":{"type":"user_message","message":"Compressed rollout"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:10:01.500Z","payload":{"type":"reasoning_raw_content_delta","delta":"raw"}}"#,
        // visible 200-80=120 over 1.9 -> 2.5 = 0.6s -> 200.0 tok/s
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:10:01.900Z","payload":{"type":"agent_message_delta","delta":"text"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:10:02.500Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":300,"output_tokens":200,"reasoning_output_tokens":80,"total_tokens":500}}}}"#,
    ]
    .join("\n");

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_codex_rollout(home, "2026/08/25/rollout-stream.jsonl", &codex_jsonl);
    write_trae_rollout(home, "2026/08/25/rollout-trae-stream.jsonl", &trae_jsonl);
    write_codex_zst_rollout(home, "2026/08/25/rollout-zst.jsonl.zst", &codex_zst_jsonl);

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    // 1. 「明细调用」分页查询 (newest first: codex-zst-1, trae-stream-1, codex-stream-1)
    let calls =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    assert_eq!(calls.total, 3);

    let codex_row = calls
        .rows
        .iter()
        .find(|r| r.session_id == "codex-stream-1")
        .expect("codex streaming row");
    assert_eq!(codex_row.source, "codex");
    assert_eq!(codex_row.output_tokens, 180);
    assert_eq!(codex_row.reasoning_tokens, 120);
    assert_eq!(codex_row.ttft_ms, Some(450));
    let codex_tps = codex_row
        .tokens_per_second
        .expect("codex row should expose tokens_per_second");
    assert!(
        (codex_tps - 100.0).abs() < 1e-6,
        "expected 100.0 tok/s, got {codex_tps}"
    );

    let trae_row = calls
        .rows
        .iter()
        .find(|r| r.session_id == "trae-stream-1")
        .expect("trae streaming row");
    assert_eq!(trae_row.source, "trae");
    assert_eq!(trae_row.output_tokens, 200);
    assert_eq!(trae_row.reasoning_tokens, 50);
    assert_eq!(trae_row.ttft_ms, Some(1250));
    let trae_tps = trae_row
        .tokens_per_second
        .expect("trae row should expose tokens_per_second");
    assert!(
        (trae_tps - 250.0).abs() < 1e-6,
        "expected 250.0 tok/s, got {trae_tps}"
    );

    let zst_row = calls
        .rows
        .iter()
        .find(|r| r.session_id == "codex-zst-1")
        .expect("codex zst row");
    assert_eq!(zst_row.ttft_ms, Some(500));
    let zst_tps = zst_row
        .tokens_per_second
        .expect("codex zst row should expose tokens_per_second");
    assert!(
        (zst_tps - 200.0).abs() < 1e-6,
        "expected 200.0 tok/s, got {zst_tps}"
    );

    // 2. 会话详情「用量明细」分页查询
    let codex_conv =
        conversation::usage_records_page(&conn, "codex", "codex-stream-1", 1, 50).unwrap();
    assert_eq!(codex_conv.total, 1);
    assert_eq!(codex_conv.rows[0].ttft_ms, Some(450));
    assert!((codex_conv.rows[0].tokens_per_second.unwrap() - 100.0).abs() < 1e-6);

    let trae_conv =
        conversation::usage_records_page(&conn, "trae", "trae-stream-1", 1, 50).unwrap();
    assert_eq!(trae_conv.total, 1);
    assert_eq!(trae_conv.rows[0].ttft_ms, Some(1250));
    assert!((trae_conv.rows[0].tokens_per_second.unwrap() - 250.0).abs() < 1e-6);
}

#[test]
fn codex_missing_trigger_keeps_decode_tps_while_non_streaming_turns_degrade_to_none() {
    let jsonl = [
        r#"{"type":"session_meta","timestamp":"2026-08-25T11:00:00.000Z","payload":{"id":"codex-degrade-1","cwd":"/work/codex","model_provider":"openai"}}"#,
        r#"{"type":"turn_context","timestamp":"2026-08-25T11:00:00.100Z","payload":{"cwd":"/work/codex","model":"gpt-5.3-codex"}}"#,
        // Turn 1: NO trigger event, only streaming delta + token_count -> ttft=None, decode=2000ms, visible=300-100=200 -> 100.0 tok/s
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:00:01.000Z","payload":{"type":"agent_message_delta","delta":"Chunk 1"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:00:03.000Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":200,"output_tokens":300,"reasoning_output_tokens":100,"total_tokens":500}}}}"#,
        // Turn 2: trigger + complete non-streaming messages & tool stdout delta (NO model streaming delta) -> both None
        r#"{"type":"response_item","timestamp":"2026-08-25T11:01:00.000Z","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Non-streaming turn"}]}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T11:01:01.000Z","payload":{"type":"reasoning","summary":[{"type":"summary_text","text":"Complete reasoning"}]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:01:01.200Z","payload":{"type":"agent_reasoning","text":"Complete reasoning summary"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:01:01.400Z","payload":{"type":"agent_message","message":"Complete assistant text"}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T11:01:01.600Z","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Complete assistant text"}]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:01:01.800Z","payload":{"type":"exec_command_output_delta","delta":"stdout from shell"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:01:03.000Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":250,"output_tokens":400,"reasoning_output_tokens":0,"total_tokens":650}}}}"#,
        // Turn 3: t0 == t1 (non-monotonic trigger/delta) -> ttft=None, decode=1000ms still yields 200.0 tok/s
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:02:00.000Z","payload":{"type":"user_message","message":"Same-ms delta"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:02:00.000Z","payload":{"type":"agent_message_delta","delta":"Instant"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:02:01.000Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":300,"output_tokens":200,"reasoning_output_tokens":0,"total_tokens":500}}}}"#,
        // Turn 4: t1 == t2 (non-monotonic delta/snapshot) -> ttft=500ms preserved, decode/tps=None
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:03:00.000Z","payload":{"type":"user_message","message":"Same-ms finish"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:03:00.500Z","payload":{"type":"agent_message_delta","delta":"Fast"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:03:00.500Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":310,"output_tokens":220,"reasoning_output_tokens":0,"total_tokens":530}}}}"#,
        // Turn 5: ttft > 600_000ms (10m + 1ms) sanitized to None while valid decode=1000ms -> 250.0 tok/s
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:04:00.000Z","payload":{"type":"user_message","message":"Suspended laptop"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:14:00.001Z","payload":{"type":"agent_message_delta","delta":"Woke up"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T11:14:01.001Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":320,"output_tokens":250,"reasoning_output_tokens":0,"total_tokens":570}}}}"#,
    ]
    .join("\n");

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_codex_rollout(home, "2026/08/25/rollout-degrade.jsonl", &jsonl);
    // Also verify existing non-streaming codex.jsonl, trae.jsonl, and short-output codex-semantic-events.jsonl
    write_home_fixture(
        home,
        ".codex/sessions/2025/11/18/rollout-plain.jsonl",
        "codex.jsonl",
    );
    write_home_fixture(
        home,
        ".trae/cli/sessions/2025/11/18/rollout-trae-plain.jsonl",
        "trae.jsonl",
    );
    write_home_fixture(
        home,
        ".codex/sessions/2026/08/21/rollout-semantic.jsonl",
        "codex-semantic-events.jsonl",
    );

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    // Verify conversation::usage_records_page (oldest first) for codex-degrade-1
    let conv = conversation::usage_records_page(&conn, "codex", "codex-degrade-1", 1, 50).unwrap();
    assert_eq!(conv.total, 5);
    // Turn 1: missing trigger -> ttft None, tps 100.0
    assert_eq!(conv.rows[0].ttft_ms, None);
    assert!((conv.rows[0].tokens_per_second.unwrap() - 100.0).abs() < 1e-6);
    // Turn 2: non-streaming complete messages only -> both None
    assert_eq!(conv.rows[1].ttft_ms, None);
    assert_eq!(conv.rows[1].tokens_per_second, None);
    // Turn 3: t0 == t1 -> ttft None, tps 200.0
    assert_eq!(conv.rows[2].ttft_ms, None);
    assert!((conv.rows[2].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);
    // Turn 4: t1 == t2 -> ttft 500, tps None
    assert_eq!(conv.rows[3].ttft_ms, Some(500));
    assert_eq!(conv.rows[3].tokens_per_second, None);
    // Turn 5: ttft 600_001 -> sanitized to None, tps 250.0
    assert_eq!(conv.rows[4].ttft_ms, None);
    assert!((conv.rows[4].tokens_per_second.unwrap() - 250.0).abs() < 1e-6);

    // Verify query::usage_calls_page agrees on all rows
    let calls =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    let degrade_calls: Vec<_> = calls
        .rows
        .iter()
        .filter(|r| r.session_id == "codex-degrade-1")
        .collect();
    assert_eq!(degrade_calls.len(), 5);
    // newest first: Turn 5 -> Turn 1
    assert_eq!(degrade_calls[0].ttft_ms, None);
    assert!((degrade_calls[0].tokens_per_second.unwrap() - 250.0).abs() < 1e-6);
    assert_eq!(degrade_calls[1].ttft_ms, Some(500));
    assert_eq!(degrade_calls[1].tokens_per_second, None);
    assert_eq!(degrade_calls[2].ttft_ms, None);
    assert!((degrade_calls[2].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);
    assert_eq!(degrade_calls[3].ttft_ms, None);
    assert_eq!(degrade_calls[3].tokens_per_second, None);
    assert_eq!(degrade_calls[4].ttft_ms, None);
    assert!((degrade_calls[4].tokens_per_second.unwrap() - 100.0).abs() < 1e-6);

    // Non-streaming codex.jsonl & trae.jsonl fixtures stay None
    for sid in ["019a9618-5abf-7892-be63-df90ece3d676", "trae-sess-1"] {
        let rows: Vec<_> = calls.rows.iter().filter(|r| r.session_id == sid).collect();
        assert_eq!(rows.len(), 2, "session {sid}");
        assert!(rows
            .iter()
            .all(|r| r.ttft_ms.is_none() && r.tokens_per_second.is_none()));
    }

    // codex-semantic-events.jsonl has 10 output tokens (< 100 guardrail): ttft=1000ms, tps=None
    let semantic = calls
        .rows
        .iter()
        .find(|r| r.session_id == "semantic-1")
        .expect("semantic-1 row");
    assert_eq!(semantic.ttft_ms, Some(1000));
    assert_eq!(semantic.tokens_per_second, None);
}

#[test]
fn codex_dedup_and_null_info_preserve_settled_timing_and_prevent_anchor_leak() {
    let jsonl = [
        r#"{"type":"session_meta","timestamp":"2026-08-25T12:00:00.000Z","payload":{"id":"codex-dedup-1","cwd":"/work/codex","model_provider":"openai"}}"#,
        r#"{"type":"turn_context","timestamp":"2026-08-25T12:00:00.100Z","payload":{"cwd":"/work/codex","model":"gpt-5.3-codex"}}"#,
        // Turn 1: user_message -> null-info token_count -> reasoning raw delta -> null-info token_count -> text delta -> valid token_count -> duplicate token_count
        r#"{"type":"event_msg","timestamp":"2026-08-25T12:00:01.000Z","payload":{"type":"user_message","message":"Run tool"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T12:00:01.200Z","payload":{"type":"token_count","info":null}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T12:00:01.600Z","payload":{"type":"agent_reasoning_raw_content_delta","delta":"planning"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T12:00:02.000Z","payload":{"type":"token_count","info":null}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T12:00:02.100Z","payload":{"type":"agent_message_delta","delta":"Plan"}}"#,
        // Settled Turn 1: ttft=600ms (reasoning delta), decode=1500ms (text delta), visible=400-100=300 -> 200.0 tok/s
        r#"{"type":"event_msg","timestamp":"2026-08-25T12:00:03.600Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":500,"output_tokens":400,"reasoning_output_tokens":100,"total_tokens":900}}}}"#,
        // Consecutive duplicate snapshot (later timestamp!) must be ignored and NOT alter Turn 1
        r#"{"type":"event_msg","timestamp":"2026-08-25T12:00:05.600Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":500,"output_tokens":400,"reasoning_output_tokens":100,"total_tokens":900}}}}"#,
        // Tool call + output starts Turn 2, which has NO streaming delta -> must NOT inherit Turn 1 anchors
        r#"{"type":"response_item","timestamp":"2026-08-25T12:00:06.000Z","payload":{"type":"function_call","name":"shell","call_id":"call-1","arguments":"{}"}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T12:00:07.000Z","payload":{"type":"function_call_output","call_id":"call-1","output":"ok"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T12:00:09.000Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":600,"output_tokens":200,"reasoning_output_tokens":0,"total_tokens":800}}}}"#,
        // Parallel tool outputs start Turn 3; stray duplicate of Turn 2 arrives AFTER tool outputs and must NOT clear Turn 3's t0!
        r#"{"type":"response_item","timestamp":"2026-08-25T12:00:10.000Z","payload":{"type":"custom_tool_call_output","call_id":"call-2","output":"part1"}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T12:00:11.000Z","payload":{"type":"tool_search_output","call_id":"call-3","output":"part2"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T12:00:11.100Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":600,"output_tokens":200,"reasoning_output_tokens":0,"total_tokens":800}}}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T12:00:11.400Z","payload":{"type":"agent_message_delta","delta":"Final"}}"#,
        // Settled Turn 3: t0=11.000, t1=11.400 (ttft=400ms), t2=12.400 (decode=1000ms), visible=300-50=250 -> 250.0 tok/s
        r#"{"type":"event_msg","timestamp":"2026-08-25T12:00:12.400Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":700,"output_tokens":300,"reasoning_output_tokens":50,"total_tokens":1000}}}}"#,
        // Turn 4: legacy top-level message(user) + aborted delta superseded by legacy function_call_output
        r#"{"type":"message","role":"user","timestamp":"2026-08-25T12:00:20.000Z","content":[{"type":"input_text","text":"Legacy prompt"}]}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T12:00:20.200Z","payload":{"type":"agent_message_delta","delta":"Aborted"}}"#,
        r#"{"type":"function_call_output","timestamp":"2026-08-25T12:00:25.000Z","call_id":"legacy-call","output":"done"}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T12:00:25.800Z","payload":{"type":"agent_message_delta","delta":"Fresh"}}"#,
        // Settled Turn 4: t0=25.000, t1=25.800 (ttft=800ms), t2=26.800 (decode=1000ms), generated=150 -> 150.0 tok/s
        r#"{"type":"event_msg","timestamp":"2026-08-25T12:00:26.800Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":800,"output_tokens":150,"reasoning_output_tokens":0,"total_tokens":950}}}}"#,
    ]
    .join("\n");

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_codex_rollout(home, "2026/08/25/rollout-dedup.jsonl", &jsonl);

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    let conv = conversation::usage_records_page(&conn, "codex", "codex-dedup-1", 1, 50).unwrap();
    assert_eq!(conv.total, 4);

    // Turn 1: preserved despite null info and duplicate snapshot
    assert_eq!(conv.rows[0].occurred_at, "2026-08-25T12:00:03.600Z");
    assert_eq!(conv.rows[0].ttft_ms, Some(600));
    assert!((conv.rows[0].tokens_per_second.unwrap() - 200.0).abs() < 1e-6);

    // Turn 2: no streaming delta after function_call_output -> both None
    assert_eq!(conv.rows[1].occurred_at, "2026-08-25T12:00:09.000Z");
    assert_eq!(conv.rows[1].ttft_ms, None);
    assert_eq!(conv.rows[1].tokens_per_second, None);

    // Turn 3: latest tool output as t0, unaffected by stray duplicate snapshot
    assert_eq!(conv.rows[2].occurred_at, "2026-08-25T12:00:12.400Z");
    assert_eq!(conv.rows[2].ttft_ms, Some(400));
    assert!((conv.rows[2].tokens_per_second.unwrap() - 250.0).abs() < 1e-6);

    // Turn 4: legacy function_call_output superseded aborted delta
    assert_eq!(conv.rows[3].occurred_at, "2026-08-25T12:00:26.800Z");
    assert_eq!(conv.rows[3].ttft_ms, Some(800));
    assert!((conv.rows[3].tokens_per_second.unwrap() - 150.0).abs() < 1e-6);
}

#[test]
fn codex_and_trae_stale_adapter_version_backfills_timing_with_zero_drift() {
    let codex_jsonl = [
        r#"{"type":"session_meta","timestamp":"2026-08-25T14:00:00.000Z","payload":{"id":"codex-backfill-1","cwd":"/work/codex","model_provider":"openai"}}"#,
        r#"{"type":"turn_context","timestamp":"2026-08-25T14:00:00.100Z","payload":{"cwd":"/work/codex","model":"gpt-5.3-codex"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T14:00:01.000Z","payload":{"type":"user_message","message":"Backfill test"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T14:00:01.500Z","payload":{"type":"agent_reasoning_delta","delta":"thinking"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T14:00:02.300Z","payload":{"type":"agent_message_delta","delta":"answer"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T14:00:03.500Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":1200,"cached_input_tokens":400,"cache_write_input_tokens":100,"output_tokens":500,"reasoning_output_tokens":200,"total_tokens":1700}}}}"#,
    ]
    .join("\n");

    let trae_jsonl = [
        r#"{"type":"session_meta","timestamp":"2026-08-25T14:05:00.000Z","payload":{"id":"trae-backfill-1","cwd":"/work/trae","model_provider":"trae"}}"#,
        r#"{"type":"turn_context","timestamp":"2026-08-25T14:05:00.100Z","payload":{"cwd":"/work/trae","model":"gpt-5.3-codex"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T14:05:01.000Z","payload":{"type":"task_started"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T14:05:01.750Z","payload":{"type":"agent_message_delta","delta":"hello"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T14:05:02.750Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":900,"cached_input_tokens":300,"output_tokens":300,"reasoning_output_tokens":60,"total_tokens":1200}}}}"#,
    ]
    .join("\n");

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let codex_path = write_codex_rollout(home, "2026/08/25/rollout-backfill.jsonl", &codex_jsonl);
    let trae_path = write_trae_rollout(home, "2026/08/25/rollout-trae-backfill.jsonl", &trae_jsonl);
    let codex_file = codex_path.to_string_lossy().to_string();
    let trae_file = trae_path.to_string_lossy().to_string();

    let conn = store::open_memory().unwrap();
    ingest::ingest_all(&conn, home).unwrap();

    // Simulate pre-#445 cache: stale adapter_version and NULL timing columns
    for file in [&codex_file, &trae_file] {
        conn.execute(
            "UPDATE ingested_files SET adapter_version = ?1 WHERE path = ?2",
            rusqlite::params![store::ADAPTER_VERSION - 1, file],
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
    assert_eq!(before_records.len(), 2);
    assert!(before_records
        .iter()
        .all(|r| r.ttft_ms.is_none() && r.decode_ms.is_none()));
    let before_push = crate::push::payload::build_usage(&before_records, &prices);
    assert_eq!(before_push.records.len(), 2);

    // Normal ingest must automatically re-parse stale Codex & Trae files and backfill timing
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);
    assert_eq!(report.files_parsed, 2);

    let cached = store::cached_ingested_files(&conn).unwrap();
    for file in [&codex_file, &trae_file] {
        let entry = cached
            .iter()
            .find(|row| row.path == *file)
            .expect("cached file entry");
        assert_eq!(entry.adapter_version, store::ADAPTER_VERSION);
    }

    let after_records = store::load_all(&conn).unwrap();
    assert_eq!(after_records.len(), before_records.len());

    // Zero drift on record count, occurred_at, metadata, all token fields, and native_cost
    for (before, after) in before_records.iter().zip(after_records.iter()) {
        assert_eq!(after.occurred_at, before.occurred_at);
        assert_eq!(after.source, before.source);
        assert_eq!(after.model, before.model);
        assert_eq!(after.provider, before.provider);
        assert_eq!(after.project, before.project);
        assert_eq!(after.session_id, before.session_id);
        assert_eq!(after.source_file, before.source_file);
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

    // Zero drift on push fingerprints & payloads
    let after_push = crate::push::payload::build_usage(&after_records, &prices);
    assert_eq!(after_push.records.len(), before_push.records.len());
    for (before, after) in before_push.records.iter().zip(after_push.records.iter()) {
        assert_eq!(after.fingerprint, before.fingerprint);
        assert_eq!(after.occurred_at, before.occurred_at);
        assert_eq!(after.tokens, before.tokens);
    }

    // Backfilled timing visible on both query surfaces
    let calls = query::usage_calls_page(&conn, &Filter::default(), &prices, 1, 50).unwrap();
    assert_eq!(calls.total, 2);
    let codex_call = calls
        .rows
        .iter()
        .find(|r| r.source == "codex")
        .expect("codex call");
    assert_eq!(codex_call.ttft_ms, Some(500));
    assert!((codex_call.tokens_per_second.unwrap() - 250.0).abs() < 1e-6);

    let trae_call = calls
        .rows
        .iter()
        .find(|r| r.source == "trae")
        .expect("trae call");
    assert_eq!(trae_call.ttft_ms, Some(750));
    assert!((trae_call.tokens_per_second.unwrap() - 240.0).abs() < 1e-6);

    let codex_conv =
        conversation::usage_records_page(&conn, "codex", "codex-backfill-1", 1, 50).unwrap();
    assert_eq!(codex_conv.rows[0].ttft_ms, Some(500));
    assert!((codex_conv.rows[0].tokens_per_second.unwrap() - 250.0).abs() < 1e-6);

    let trae_conv =
        conversation::usage_records_page(&conn, "trae", "trae-backfill-1", 1, 50).unwrap();
    assert_eq!(trae_conv.rows[0].ttft_ms, Some(750));
    assert!((trae_conv.rows[0].tokens_per_second.unwrap() - 240.0).abs() < 1e-6);

    // Subsequent ingest skips both up-to-date files
    let second = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(second.files_parsed, 0);
    assert_eq!(second.files_skipped, 2);
}

#[test]
fn codex_item_anchors_time_each_request_and_keep_tool_results_with_the_next_request() {
    let jsonl = [
        r#"{"type":"session_meta","timestamp":"2026-08-25T10:00:00.000Z","payload":{"id":"codex-items-1","cwd":"/work/codex","model_provider":"openai"}}"#,
        r#"{"type":"turn_context","timestamp":"2026-08-25T10:00:00.100Z","payload":{"cwd":"/work/codex","model":"gpt-5.5"}}"#,
        // R1：用量记录在工具执行前写出，token_count 紧随其后。
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:00:00.500Z","payload":{"type":"task_started"}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T10:00:01.000Z","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Run the tests"}]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:00:01.000Z","payload":{"type":"item_completed","item":{"type":"UserMessage","id":"UserMessage-10:00:01.000"},"started_at_ms":1787652001000,"completed_at_ms":1787652001000}}"#,
        // 思考项写出即完成，它的 started_at_ms 就是首字（t0=01.000 → t1=03.000）。
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:00:03.001Z","payload":{"type":"item_completed","item":{"type":"Reasoning","id":"Reasoning-10:00:03.000"},"started_at_ms":1787652003000,"completed_at_ms":1787652003000}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T10:00:03.002Z","payload":{"type":"reasoning","summary":[]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:00:04.500Z","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"AgentMessage-10:00:03.005"},"started_at_ms":1787652003005,"completed_at_ms":1787652004500}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T10:00:04.501Z","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Running."}]}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T10:00:04.700Z","payload":{"type":"function_call","name":"shell","call_id":"call-1","arguments":"{}"}}"#,
        // t2=05.000：可见输出 450-150=300 / 2.0s = 150 tok/s。
        r#"{"type":"token_usage_record","timestamp":"2026-08-25T10:00:05.000Z","payload":{"usage":{"input_tokens":1000,"cached_input_tokens":200,"output_tokens":450,"reasoning_output_tokens":150,"total_tokens":1450}}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:00:05.010Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":1000,"cached_input_tokens":200,"output_tokens":450,"reasoning_output_tokens":150,"total_tokens":1450}}}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:00:05.600Z","payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"CommandExecution-10:00:05.500"},"started_at_ms":1787652005500,"completed_at_ms":1787652005600}}"#,
        // R2：工具结果是下一次请求的起点；没有用量记录，最后一个输出项（09.000）当完成点。
        r#"{"type":"response_item","timestamp":"2026-08-25T10:00:06.000Z","payload":{"type":"function_call_output","call_id":"call-1","output":"ok"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:00:09.000Z","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"AgentMessage-10:00:07.000"},"started_at_ms":1787652007000,"completed_at_ms":1787652009000}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T10:00:09.000Z","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Done."}]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:00:09.100Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":1500,"cached_input_tokens":1000,"output_tokens":400,"reasoning_output_tokens":0,"total_tokens":1900}}}}"#,
        // R3：没有新起点的响应，不能沿用 R2 已结算的工具结果当起点。
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:00:10.000Z","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"AgentMessage-10:00:09.500"},"started_at_ms":1787652009500,"completed_at_ms":1787652010000}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T10:00:10.000Z","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Summary."}]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:00:10.050Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":1600,"cached_input_tokens":1500,"output_tokens":150,"reasoning_output_tokens":0,"total_tokens":1750}}}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:00:10.100Z","payload":{"type":"task_complete"}}"#,
        // R4：token_count 等工具跑完才写，排在下一个起点之后；在起点处先结算。
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:01:00.000Z","payload":{"type":"task_started"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:01:00.100Z","payload":{"type":"user_message","message":"Next"}}"#,
        // 上一轮补写的项早于当前起点，不算首字。
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:01:00.200Z","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"AgentMessage-10:00:59.000"},"started_at_ms":1787652059000,"completed_at_ms":1787652059500}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:01:02.100Z","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"AgentMessage-10:01:01.100"},"started_at_ms":1787652061100,"completed_at_ms":1787652062100}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T10:01:02.100Z","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Checking."}]}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T10:01:02.600Z","payload":{"type":"function_call","name":"shell","call_id":"call-2","arguments":"{}"}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T10:01:04.000Z","payload":{"type":"function_call_output","call_id":"call-2","output":"ok"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:01:04.010Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":2000,"output_tokens":300,"reasoning_output_tokens":0,"total_tokens":2300}}}}"#,
        // R5：起点仍是 04.000 的工具结果。
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:01:06.000Z","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"AgentMessage-10:01:05.000"},"started_at_ms":1787652065000,"completed_at_ms":1787652066000}}"#,
        r#"{"type":"response_item","timestamp":"2026-08-25T10:01:06.000Z","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Fixed."}]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:01:06.100Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":2100,"output_tokens":200,"reasoning_output_tokens":0,"total_tokens":2300}}}}"#,
        // R6：中断的轮次丢弃未结算的窗口。
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:02:00.000Z","payload":{"type":"task_started"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:02:00.100Z","payload":{"type":"user_message","message":"Stop"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:02:01.500Z","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"AgentMessage-10:02:01.000"},"started_at_ms":1787652121000,"completed_at_ms":1787652121500}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:02:02.000Z","payload":{"type":"turn_aborted"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:02:02.100Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":2200,"output_tokens":120,"reasoning_output_tokens":0,"total_tokens":2320}}}}"#,
        // R7：用量记录与 token_count 对不上，不认领。
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:03:00.000Z","payload":{"type":"user_message","message":"Again"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:03:03.000Z","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"AgentMessage-10:03:01.000"},"started_at_ms":1787652181000,"completed_at_ms":1787652183000}}"#,
        r#"{"type":"token_usage_record","timestamp":"2026-08-25T10:03:03.100Z","payload":{"usage":{"input_tokens":2300,"output_tokens":300,"reasoning_output_tokens":0,"total_tokens":2600}}}"#,
        r#"{"type":"event_msg","timestamp":"2026-08-25T10:03:03.200Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":2400,"output_tokens":320,"reasoning_output_tokens":0,"total_tokens":2720}}}}"#,
    ]
    .join("\n");

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_codex_rollout(home, "2026/08/25/rollout-items.jsonl", &jsonl);

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.files_failed, 0, "issues={:?}", report.issues);

    let conv = conversation::usage_records_page(&conn, "codex", "codex-items-1", 1, 50).unwrap();
    let timings: Vec<_> = conv
        .rows
        .iter()
        .map(|row| (row.ttft_ms, row.tokens_per_second))
        .collect();
    assert_eq!(
        timings,
        vec![
            (Some(2000), Some(150.0)),
            (Some(1000), Some(200.0)),
            (None, Some(300.0)),
            (Some(1000), Some(200.0)),
            (Some(1000), Some(200.0)),
            (None, None),
            (None, None),
        ]
    );

    let calls =
        query::usage_calls_page(&conn, &Filter::default(), &PriceTable::default(), 1, 50).unwrap();
    let call_timings: Vec<_> = calls
        .rows
        .iter()
        .rev()
        .map(|row| (row.ttft_ms, row.tokens_per_second))
        .collect();
    assert_eq!(call_timings, timings);
}
