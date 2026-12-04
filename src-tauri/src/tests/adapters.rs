use crate::test_support::*;

#[test]
fn codex_adapter_counts_last_token_usage_not_cumulative() {
    let records = codex::parse_codex_jsonl(
        &fixture_lines(&fixture("codex.jsonl")),
        "/Users/zhangyanhua/.codex/sessions/rollout.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Codex);
    assert_eq!(records[0].model, "gpt-5.1-codex");
    assert_eq!(records[0].provider, "codex_local_access");
    assert_eq!(
        records[0].project,
        "/Users/zhangyanhua/AI/chord-creator-studio"
    );
    assert_eq!(
        records[0].session_id,
        "019a9618-5abf-7892-be63-df90ece3d676"
    );
    assert_eq!(records[0].input_tokens, 7880);
    assert_eq!(records[0].cache_read_tokens, 1024);
    assert_eq!(records[0].cache_creation_tokens, 0);
    assert_eq!(records[0].output_tokens, 592);
    assert_eq!(records[0].total_tokens, 9496);
    assert_eq!(records[1].input_tokens, 8485);
    assert_eq!(records[1].cache_read_tokens, 1024);
    assert_eq!(records[1].cache_creation_tokens, 0);
    assert_eq!(records[1].output_tokens, 44);
    assert_eq!(records[1].reasoning_tokens, 64);
    assert_eq!(records[1].total_tokens, 9617);
    let summed: i64 = records.iter().map(|r| r.total_tokens).sum();
    assert_eq!(summed, 19113);
    assert_ne!(summed, 9496 + 19113);
}

#[test]
fn codex_adapter_falls_back_to_total_token_usage_delta() {
    let records = codex::parse_codex_jsonl(
        &fixture_lines(&fixture("codex-total-only.jsonl")),
        "/Users/zhangyanhua/.codex/sessions/rollout.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].input_tokens, 50);
    assert_eq!(records[0].cache_read_tokens, 50);
    assert_eq!(records[0].output_tokens, 10);
    assert_eq!(records[0].total_tokens, 110);
    assert_eq!(records[1].input_tokens, 25);
    assert_eq!(records[1].cache_read_tokens, 25);
    assert_eq!(records[1].output_tokens, 5);
    assert_eq!(records[1].total_tokens, 55);
    let summed: i64 = records.iter().map(|r| r.input_tokens).sum();
    assert_eq!(summed, 75);
}

#[test]
fn codex_adapter_splits_reasoning_out_of_output() {
    let with_total = r#"{"type":"session_meta","timestamp":"2026-01-01T00:00:00Z","payload":{"id":"s","cwd":"/work","model_provider":"codex"}}
{"type":"turn_context","timestamp":"2026-01-01T00:00:00Z","payload":{"model":"gpt-5.1-codex"}}
{"type":"event_msg","timestamp":"2026-01-01T00:00:01Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"cached_input_tokens":0,"output_tokens":30,"reasoning_output_tokens":10,"total_tokens":40}}}}"#;
    let records = codex::parse_codex_jsonl(&fixture_lines(with_total), "/tmp/rollout.jsonl");
    // reasoning ⊆ output。修前 output=30 且 reasoning=10，五档之和 50 > 厂商 total 40。
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].input_tokens, 10);
    assert_eq!(records[0].output_tokens, 20);
    assert_eq!(records[0].reasoning_tokens, 10);
    assert_eq!(records[0].total_tokens, 40);
    assert_eq!(
        records[0].input_tokens
            + records[0].output_tokens
            + records[0].cache_read_tokens
            + records[0].cache_creation_tokens
            + records[0].reasoning_tokens,
        records[0].total_tokens
    );

    let no_total = r#"{"type":"event_msg","timestamp":"2026-01-01T00:00:01Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"output_tokens":30,"reasoning_output_tokens":10}}}}"#;
    let records = codex::parse_codex_jsonl(&fixture_lines(no_total), "/tmp/rollout.jsonl");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].output_tokens, 20);
    assert_eq!(records[0].reasoning_tokens, 10);
    assert_eq!(records[0].total_tokens, 40);
}

#[test]
fn codex_adapter_stores_fast_service_tier_from_usage() {
    let line = r#"{"type":"event_msg","timestamp":"2026-01-01T00:00:01Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"cached_input_tokens":0,"output_tokens":10,"reasoning_output_tokens":0,"total_tokens":20,"service_tier":"fast"}}}}"#;
    let records = codex::parse_codex_jsonl(&fixture_lines(line), "/tmp/rollout.jsonl");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].service_tier, "fast");
}

#[test]
fn codex_adapter_normalizes_priority_ultrafast_flex_and_drops_unknown() {
    let line = |second: &str, tier: &str, input: u32| {
        format!(
            r#"{{"type":"event_msg","timestamp":"2026-01-01T00:00:{second}Z","payload":{{"type":"token_count","info":{{"last_token_usage":{{"input_tokens":{input},"cached_input_tokens":0,"output_tokens":10,"reasoning_output_tokens":0,"total_tokens":{total},"service_tier":"{tier}"}}}}}}}}"#,
            total = input + 10,
        )
    };
    let body = [
        line("01", "priority", 10),
        line("02", "ultrafast", 11),
        line("03", "flex", 12),
        line("04", "turbo", 13),
    ]
    .join("\n");
    let records = codex::parse_codex_jsonl(&fixture_lines(&body), "/tmp/rollout.jsonl");
    assert_eq!(records.len(), 4);
    assert_eq!(records[0].service_tier, "priority");
    assert_eq!(records[1].service_tier, "ultrafast");
    assert_eq!(records[2].service_tier, "flex");
    assert_eq!(records[3].service_tier, "");
}

#[test]
fn codex_adapter_splits_cache_write_out_of_input_after_delta() {
    let records = codex::parse_codex_jsonl(
        &fixture_lines(&fixture("codex-cache-write.jsonl")),
        "/Users/zhangyanhua/.codex/sessions/rollout.jsonl",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].input_tokens, 35);
    assert_eq!(records[0].cache_read_tokens, 40);
    assert_eq!(records[0].cache_creation_tokens, 25);
    assert_eq!(records[0].output_tokens, 10);
    assert_eq!(records[0].total_tokens, 999);

    let clamped = r#"{"type":"event_msg","timestamp":"2026-01-01T00:00:01Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":100,"cached_input_tokens":90,"cache_write_input_tokens":30,"output_tokens":0,"total_tokens":7}}}}
{"type":"event_msg","timestamp":"2026-01-01T00:00:02Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":50,"cache_read_input_tokens":80,"cache_write_input_tokens":5,"output_tokens":0,"total_tokens":3}}}}"#;
    let records = codex::parse_codex_jsonl(&fixture_lines(clamped), "/tmp/rollout.jsonl");
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].input_tokens, 0);
    assert_eq!(records[0].cache_read_tokens, 90);
    assert_eq!(records[0].cache_creation_tokens, 10);
    assert_eq!(records[0].total_tokens, 7);
    assert_eq!(records[1].input_tokens, 0);
    assert_eq!(records[1].cache_read_tokens, 50);
    assert_eq!(records[1].cache_creation_tokens, 0);
    assert_eq!(records[1].total_tokens, 3);
}

#[test]
fn codex_scan_dirs_include_archived_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let dirs = crate::scan_paths::ScanEnv::new(home).usage_scan_dirs(Source::Codex);
    assert_eq!(
        dirs,
        vec![
            home.join(".codex/sessions"),
            home.join(".codex/archived_sessions"),
        ]
    );

    let archived = home.join(".codex/archived_sessions");
    std::fs::create_dir_all(&archived).unwrap();
    let file = archived.join("rollout.jsonl");
    std::fs::write(&file, fixture("codex.jsonl")).unwrap();
    let found = codex::discover(&dirs).unwrap();
    assert_eq!(found, vec![file]);

    let env = crate::scan_paths::ScanEnv::new(home)
        .with_env_override("CODEX_HOME", vec![PathBuf::from("/custom/codex")]);
    assert_eq!(
        env.usage_scan_dirs(Source::Codex),
        vec![
            PathBuf::from("/custom/codex/sessions"),
            PathBuf::from("/custom/codex/archived_sessions"),
        ]
    );
}

#[test]
fn claude_adapter_maps_usage_and_project_dir() {
    let records = claude::parse_claude_jsonl(
        &fixture_lines(&fixture("claude.jsonl")),
        "/Users/zhangyanhua/.claude/projects/-Users-zhangyanhua-AI-TradingAgents-CN/04868551-34c3-4588-b984-6ae9a5d95f8a.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Claude);
    assert_eq!(records[0].model, "claude-sonnet-5");
    assert_eq!(
        records[0].session_id,
        "04868551-34c3-4588-b984-6ae9a5d95f8a"
    );
    assert_eq!(records[0].project, "/Users/zhangyanhua/AI/TradingAgents-CN");
    assert_eq!(records[0].input_tokens, 0);
    assert_eq!(records[0].output_tokens, 62);
    assert_eq!(records[0].cache_read_tokens, 0);
    assert_eq!(records[0].cache_creation_tokens, 56332);
    assert_eq!(records[0].reasoning_tokens, 0);
    assert_eq!(records[0].total_tokens, 56394);
    assert_eq!(records[1].input_tokens, 120);
    assert_eq!(records[1].output_tokens, 40);
    assert_eq!(records[1].cache_read_tokens, 56332);
    assert_eq!(records[1].cache_creation_tokens, 0);
    assert_eq!(records[1].total_tokens, 56492);
    assert!((records[0].native_cost.unwrap() - 0.0123).abs() < 1e-9);
    assert!((records[1].native_cost.unwrap() - 0.0081).abs() < 1e-9);
    assert_eq!(records[0].cache_creation_1h_tokens, 0);
}

#[test]
fn claude_adapter_stores_usage_speed_as_service_tier() {
    let records = claude::parse_claude_jsonl(
        &fixture_lines(
            r#"{"type":"assistant","sessionId":"s","requestId":"req_fast","timestamp":"2026-04-01T10:00:01Z","message":{"id":"msg_fast","model":"claude-sonnet-4","stop_reason":"end_turn","usage":{"input_tokens":2,"output_tokens":10,"cache_read_input_tokens":0,"cache_creation_input_tokens":0,"speed":"fast"}}}
{"type":"assistant","sessionId":"s","requestId":"req_unknown","timestamp":"2026-04-01T10:00:02Z","message":{"id":"msg_unknown","model":"claude-sonnet-4","stop_reason":"end_turn","usage":{"input_tokens":3,"output_tokens":4,"cache_read_input_tokens":0,"cache_creation_input_tokens":0,"speed":"turbo"}}}
"#,
        ),
        "/tmp/sess.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].service_tier, "fast");
    assert_eq!(records[1].service_tier, "");
}

#[test]
fn claude_adapter_splits_nested_one_hour_cache_creation() {
    let records = claude::parse_claude_jsonl(
        &fixture_lines(&fixture("claude-cache-1h.jsonl")),
        "/Users/example/.claude/projects/-Users-example-app/sess-cache-1h.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].cache_creation_tokens, 2000);
    assert_eq!(
        records[0].cache_creation_1h_tokens, 500,
        "nested ephemeral_1h_input_tokens 必须从 cache_creation 总额里拆出来单独计价"
    );
    assert_eq!(records[0].input_tokens, 100);
    assert_eq!(records[0].output_tokens, 50);
    assert_eq!(records[1].cache_creation_tokens, 0);
    assert_eq!(records[1].cache_creation_1h_tokens, 0);
    assert_eq!(records[1].cache_read_tokens, 2000);
}

#[test]
fn claude_adapter_uses_structured_agent_id_for_child_usage() {
    let records = claude::parse_claude_jsonl(
        &fixture_lines(&fixture("claude-subagent-conversation.jsonl")),
        "/Users/example/.claude/projects/-workspace-app/session/subagents/agent-claude-child-1.jsonl",
    );

    assert_eq!(records.len(), 1);
    assert_eq!(records[0].session_id, "claude-child-1");
    assert_eq!(records[0].input_tokens, 3);
    assert_eq!(records[0].output_tokens, 2);
}

#[test]
fn claude_scan_dirs_keeps_code_roots_when_desktop_is_absent() {
    let home = std::path::Path::new("/home/example");
    assert_eq!(
        crate::scan_paths::ScanEnv::new(home).usage_scan_dirs(Source::Claude),
        vec![
            home.join(".claude/projects"),
            home.join(".config/claude/projects"),
        ]
    );
}

#[test]
fn claude_scan_dirs_appends_existing_desktop_cowork_projects() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let projects = home
        .join(".config/Claude/local-agent-mode-sessions/acct/org/local_cowork/.claude/projects");
    std::fs::create_dir_all(&projects).unwrap();
    std::fs::create_dir_all(
        home.join(
            ".config/Claude/local-agent-mode-sessions/skills-plugin/org/acct/.claude/projects",
        ),
    )
    .unwrap();
    std::fs::create_dir_all(
        home.join(".config/Claude/local-agent-mode-sessions/acct/org/not_local/.claude/projects"),
    )
    .unwrap();

    let dirs = crate::scan_paths::ScanEnv::new(home).usage_scan_dirs(Source::Claude);
    assert!(dirs.contains(&home.join(".claude/projects")));
    assert!(dirs.contains(&home.join(".config/claude/projects")));
    assert!(dirs.contains(&projects));
    assert_eq!(
        dirs.iter().filter(|dir| dir.ends_with("projects")).count(),
        3
    );
}

#[test]
fn claude_config_dir_replaces_code_roots_but_keeps_desktop() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let desktop = home.join(
        "Library/Application Support/Claude/local-agent-mode-sessions/a/o/local_abc/.claude/projects",
    );
    std::fs::create_dir_all(&desktop).unwrap();
    let custom = home.join("custom-claude");
    let dirs = crate::scan_paths::ScanEnv::new(home)
        .with_env_override("CLAUDE_CONFIG_DIR", vec![custom.clone()])
        .usage_scan_dirs(Source::Claude);
    assert_eq!(dirs[0], custom.join("projects"));
    assert!(dirs.contains(&desktop));
    assert!(!dirs.iter().any(|dir| dir == &home.join(".claude/projects")));
    assert!(!dirs
        .iter()
        .any(|dir| dir == &home.join(".config/claude/projects")));
}

#[test]
fn claude_scan_dirs_discovers_msix_package_cowork() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let projects = home.join(
        "AppData/Local/Packages/Claude_publisher/LocalCache/Roaming/Claude/local-agent-mode-sessions/acct/org/local_msix/.claude/projects",
    );
    std::fs::create_dir_all(&projects).unwrap();
    let dirs = crate::scan_paths::ScanEnv::new(home).usage_scan_dirs(Source::Claude);
    assert!(dirs.contains(&projects), "{dirs:?}");
}

#[test]
fn claude_adapter_dedups_message_id_and_skips_zero_usage() {
    let records = claude::parse_claude_jsonl(
        &fixture_lines(&fixture("claude-dedup.jsonl")),
        "/Users/zhangyanhua/.claude/projects/-Users-zhangyanhua-AI-cli/s-claude.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].input_tokens, 2);
    assert_eq!(records[0].output_tokens, 80);
    assert_eq!(records[0].cache_read_tokens, 48719);
    assert_eq!(records[0].cache_creation_tokens, 2061);
    assert!((records[0].native_cost.unwrap() - 0.05).abs() < 1e-9);
    assert_eq!(records[1].input_tokens, 10);
    assert_eq!(records[1].output_tokens, 4);
    assert!(records[1].native_cost.is_none());
}

#[test]
fn claude_adapter_keeps_same_message_id_when_request_id_differs() {
    let records = claude::parse_claude_jsonl(
        &fixture_lines(
            r#"{"type":"assistant","sessionId":"s","requestId":"req_a","timestamp":"2026-04-01T10:00:01Z","message":{"id":"msg_shared","model":"claude-sonnet-4","stop_reason":"end_turn","usage":{"input_tokens":2,"output_tokens":10,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}
{"type":"assistant","sessionId":"s","requestId":"req_b","timestamp":"2026-04-01T10:00:02Z","message":{"id":"msg_shared","model":"claude-sonnet-4","stop_reason":"end_turn","usage":{"input_tokens":3,"output_tokens":20,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}
"#,
        ),
        "/tmp/sess.jsonl",
    );
    // 修前只按 message.id 去重：1 条、output=20。修后 (id, requestId) 两条都留。
    assert_eq!(records.len(), 2, "{records:?}");
    let output: i64 = records.iter().map(|record| record.output_tokens).sum();
    let input: i64 = records.iter().map(|record| record.input_tokens).sum();
    assert_eq!(output, 30);
    assert_eq!(input, 5);
}

#[test]
fn claude_adapter_collapses_streaming_chunks_with_same_request_id() {
    let records = claude::parse_claude_jsonl(
        &fixture_lines(
            r#"{"type":"assistant","sessionId":"s","requestId":"req_456","timestamp":"2026-04-01T10:00:01Z","message":{"id":"msg_123","model":"claude-sonnet-4","usage":{"input_tokens":2,"output_tokens":25,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}
{"type":"assistant","sessionId":"s","requestId":"req_456","timestamp":"2026-04-01T10:00:02Z","message":{"id":"msg_123","model":"claude-sonnet-4","stop_reason":"end_turn","usage":{"input_tokens":2,"output_tokens":250,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}
"#,
        ),
        "/tmp/sess.jsonl",
    );
    // 修前/修后都应收成 1 条；有 stop_reason 的 250 覆盖流式半截 25。
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0].output_tokens, 250);
}

#[test]
fn claude_adapter_drops_cross_transcript_copy_with_same_request_id() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("projects").join("-work");
    std::fs::create_dir_all(&project).unwrap();
    let first = project.join("a-sess.jsonl");
    let copy = project.join("b-sess.jsonl");
    let line = r#"{"type":"assistant","sessionId":"s","requestId":"req_copy","timestamp":"2026-04-01T10:00:01Z","costUSD":1.5,"message":{"id":"msg_copy","model":"claude-sonnet-4","stop_reason":"end_turn","usage":{"input_tokens":8,"output_tokens":40,"cache_read_input_tokens":100,"cache_creation_input_tokens":0}}}
"#;
    std::fs::write(&first, line).unwrap();
    std::fs::write(&copy, line).unwrap();

    let first_records = claude::parse(&first, project.as_path()).unwrap();
    let copy_records = claude::parse(&copy, project.as_path()).unwrap();
    // 修前两份 transcript 各计一次：2 条 / cache_read=200。修后只留路径更前的一份。
    assert_eq!(first_records.len(), 1);
    assert_eq!(copy_records.len(), 0);
    assert_eq!(first_records[0].cache_read_tokens, 100);
    assert_eq!(first_records[0].output_tokens, 40);
}

#[test]
fn claude_adapter_drops_sidechain_replay_of_parent_message() {
    let records = claude::parse_claude_jsonl(
        &fixture_lines(&fixture("claude-sidechain-replay.jsonl")),
        "/workspace/.claude/projects/-workspace-app/sess-parent.jsonl",
    );
    // 父响应 msg_shared 被 sidechain 再写一遍（同 message.id、不同 requestId、带
    // isSidechain）。回放故意带更大 output 和 stop_reason，旧口径会留下回放。
    // 应对齐 ccusage：丢掉回放，只留父条目 + 子代理自己的 msg_unique。
    let input: i64 = records.iter().map(|record| record.input_tokens).sum();
    let output: i64 = records.iter().map(|record| record.output_tokens).sum();
    let cache_read: i64 = records.iter().map(|record| record.cache_read_tokens).sum();
    let cost: f64 = records.iter().filter_map(|record| record.native_cost).sum();
    assert_eq!(records.len(), 2, "{records:?}");
    assert_eq!(input, 5);
    assert_eq!(output, 12);
    assert_eq!(cache_read, 1000);
    assert!((cost - 1.27).abs() < 1e-9);
    assert_eq!(records[0].session_id, "sess-parent");
    assert_eq!(records[0].output_tokens, 10);
    assert_eq!(records[0].cache_read_tokens, 1000);
    assert_eq!(records[1].session_id, "agent-a");
    assert_eq!(records[1].input_tokens, 3);
}

#[test]
fn claude_adapter_drops_subagent_file_replay_of_parent_message() {
    let dir = tempfile::tempdir().unwrap();
    let session = dir.path().join("sess-parent");
    let subagents = session.join("subagents");
    std::fs::create_dir_all(&subagents).unwrap();
    let parent = session.join("chat.jsonl");
    let child = subagents.join("agent-a.jsonl");
    std::fs::write(
        &parent,
        r#"{"type":"assistant","sessionId":"sess-parent","requestId":"req_parent","timestamp":"2026-03-10T06:00:01.000Z","costUSD":1.23,"message":{"id":"msg_shared","model":"claude-sonnet-4-20250514","stop_reason":"end_turn","usage":{"input_tokens":2,"output_tokens":10,"cache_creation_input_tokens":100,"cache_read_input_tokens":1000}}}
"#,
    )
    .unwrap();
    std::fs::write(
        &child,
        r#"{"type":"assistant","sessionId":"sess-parent","requestId":"req_replay","isSidechain":true,"timestamp":"2026-03-10T06:00:01.000Z","costUSD":1.23,"message":{"id":"msg_shared","model":"claude-sonnet-4-20250514","usage":{"input_tokens":2,"output_tokens":10,"cache_creation_input_tokens":100,"cache_read_input_tokens":1000}}}
{"type":"assistant","sessionId":"sess-parent","agentId":"agent-a","isSidechain":true,"requestId":"req_unique","timestamp":"2026-03-10T06:00:02.000Z","costUSD":0.04,"message":{"id":"msg_unique","model":"claude-haiku-4-5-20251001","stop_reason":"end_turn","usage":{"input_tokens":3,"output_tokens":2,"cache_creation_input_tokens":0,"cache_read_input_tokens":0}}}
"#,
    )
    .unwrap();

    let parent_records = claude::parse(&parent, dir.path()).unwrap();
    let child_records = claude::parse(&child, dir.path()).unwrap();
    let cache_read: i64 = parent_records
        .iter()
        .chain(child_records.iter())
        .map(|record| record.cache_read_tokens)
        .sum();
    let input: i64 = parent_records
        .iter()
        .chain(child_records.iter())
        .map(|record| record.input_tokens)
        .sum();

    assert_eq!(parent_records.len(), 1);
    assert_eq!(child_records.len(), 1);
    assert_eq!(child_records[0].session_id, "agent-a");
    assert_eq!(input, 5);
    assert_eq!(cache_read, 1000);
}

#[test]
fn claude_adapter_counts_advisor_message_iterations_separately() {
    let records = claude::parse_claude_jsonl(
        &fixture_lines(&fixture("claude-advisor.jsonl")),
        "/workspace/.claude/projects/-workspace-app/sess-advisor.jsonl",
    );
    // 顶层 usage 只算主模型；iterations 里 type=advisor_message 单独入账，
    // type=message 的 iteration 不再加（与顶层重复）。对齐 ccusage Advisor 节。
    assert_eq!(records.len(), 2, "{records:?}");
    let main = records
        .iter()
        .find(|record| record.model == "claude-sonnet-4-20250514")
        .expect("main model");
    let advisor = records
        .iter()
        .find(|record| record.model == "claude-opus-4-5-20251101")
        .expect("advisor model");
    assert_eq!(main.input_tokens, 2);
    assert_eq!(main.output_tokens, 10);
    assert!((main.native_cost.unwrap() - 1.23).abs() < 1e-9);
    assert_eq!(advisor.input_tokens, 159419);
    assert_eq!(advisor.output_tokens, 80);
    assert_eq!(advisor.cache_creation_tokens, 100);
    assert_eq!(advisor.cache_read_tokens, 2000);
    assert!(advisor.native_cost.is_none());
    let input: i64 = records.iter().map(|record| record.input_tokens).sum();
    assert_eq!(input, 159421);
}

#[test]
fn pi_adapter_uses_native_cost() {
    let records = pi::parse_pi_jsonl(
        &fixture_lines(&fixture("pi.jsonl")),
        "/Users/zhangyanhua/.pi/agent/sessions/--Users-zhangyanhua-workCode-ruoyi-ui-vue3--/s.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Pi);
    assert_eq!(records[0].model, "gpt-5.5");
    assert_eq!(records[0].provider, "subapi");
    assert_eq!(
        records[0].project,
        "/Users/zhangyanhua/workCode/ruoyi-ui-vue3"
    );
    assert_eq!(
        records[0].session_id,
        "019f5abc-b360-79e4-bd7d-9a794da8cfc5"
    );
    assert_eq!(records[0].input_tokens, 12658);
    assert_eq!(records[0].output_tokens, 35);
    assert_eq!(records[0].cache_read_tokens, 0);
    assert_eq!(records[0].cache_creation_tokens, 0);
    assert_eq!(records[0].reasoning_tokens, 12);
    assert_eq!(records[0].total_tokens, 12693);
    assert_eq!(records[0].native_cost, Some(0.06434));
    assert_eq!(records[1].input_tokens, 517);
    assert_eq!(records[1].output_tokens, 41);
    assert_eq!(records[1].cache_read_tokens, 12288);
    assert_eq!(records[1].cache_creation_tokens, 0);
    assert_eq!(records[1].reasoning_tokens, 13);
    assert_eq!(records[1].total_tokens, 12846);
    assert!((records[1].native_cost.unwrap() - 0.009959).abs() < 1e-9);
}

#[test]
fn pi_adapter_skips_zero_token_assistant_messages() {
    // fixture 里追加了一条 usage 四分项全 0 的 assistant 消息（a3），
    // 与其它 adapter（claude/codex/gemini/opencode）保持一致：不计入会话/费用统计。
    let records = pi::parse_pi_jsonl(
        &fixture_lines(&fixture("pi.jsonl")),
        "/Users/zhangyanhua/.pi/agent/sessions/--Users-zhangyanhua-workCode-ruoyi-ui-vue3--/s.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|r| r.total_tokens > 0));
}

#[test]
fn omp_adapter_uses_native_cost_and_skips_zero_usage() {
    let records = omp::parse_omp_jsonl(
        &fixture_lines(&fixture("omp.jsonl")),
        "/workspace/.omp/agent/sessions/-workspace-app/2026-08-31T10-00-00-000Z_01a00000-1111-7000-8000-aaaaaaaaaaaa.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Omp);
    assert_eq!(records[0].model, "grok-4.6");
    assert_eq!(records[0].provider, "xai-oauth");
    assert_eq!(records[0].project, "/workspace/app");
    assert_eq!(
        records[0].session_id,
        "01a00000-1111-7000-8000-aaaaaaaaaaaa"
    );
    assert_eq!(records[0].input_tokens, 10);
    assert_eq!(records[0].output_tokens, 5);
    assert_eq!(records[0].cache_read_tokens, 100);
    assert_eq!(records[0].cache_creation_tokens, 2);
    assert_eq!(records[0].reasoning_tokens, 3);
    assert_eq!(records[0].total_tokens, 120);
    assert_eq!(records[0].native_cost, Some(0.01));
    assert_eq!(records[1].input_tokens, 20);
    assert_eq!(records[1].output_tokens, 8);
    assert_eq!(records[1].cache_read_tokens, 50);
    assert_eq!(records[1].total_tokens, 79);
    assert_eq!(records[1].native_cost, Some(0.02));
    assert!(records.iter().all(|record| record.total_tokens > 0));
}

#[test]
fn omp_adapter_attributes_subagent_usage_to_parent_session() {
    let dir = tempfile::tempdir().unwrap();
    let parent_stem = "2026-08-31T10-00-00-000Z_01a00000-1111-7000-8000-aaaaaaaaaaaa";
    let cwd = dir.path().join("-workspace-app");
    std::fs::create_dir_all(cwd.join(parent_stem)).unwrap();
    let parent = cwd.join(format!("{parent_stem}.jsonl"));
    let nested = cwd.join(parent_stem).join("Scout.jsonl");
    std::fs::write(&parent, fixture("omp.jsonl")).unwrap();
    std::fs::write(
        &nested,
        concat!(
            r#"{"type":"session","version":3,"id":"scout-1","timestamp":"2026-08-31T10:01:00.000Z","cwd":"/workspace/app"}"#,
            "\n",
            r#"{"type":"message","id":"a1","timestamp":"2026-08-31T10:01:01.000Z","message":{"role":"assistant","provider":"xai-oauth","model":"grok-4.6","usage":{"input":7,"output":3,"cacheRead":0,"cacheWrite":0,"reasoning":0,"totalTokens":10,"cost":{"total":0.003}}}}"#,
            "\n",
        ),
    )
    .unwrap();

    let records = omp::parse(&nested, dir.path()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(
        records[0].session_id,
        "01a00000-1111-7000-8000-aaaaaaaaaaaa"
    );
    assert_eq!(records[0].input_tokens, 7);
    assert_eq!(records[0].native_cost, Some(0.003));
}

#[test]
fn omp_sidecar_fingerprint_changes_when_parent_jsonl_appears() {
    let dir = tempfile::tempdir().unwrap();
    let parent_stem = "2026-08-31T10-00-00-000Z_01a00000-1111-7000-8000-aaaaaaaaaaaa";
    let cwd = dir.path().join("-workspace-app");
    std::fs::create_dir_all(cwd.join(parent_stem)).unwrap();
    let nested = cwd.join(parent_stem).join("Scout.jsonl");
    std::fs::write(&nested, "{}\n").unwrap();

    let missing = omp::sidecar_fingerprint(&nested, &[]);
    assert_eq!(missing, "missing");

    std::fs::write(
        cwd.join(format!("{parent_stem}.jsonl")),
        fixture("omp.jsonl"),
    )
    .unwrap();
    let present = omp::sidecar_fingerprint(&nested, &[]);
    assert_ne!(present, "missing");
    assert_ne!(present, missing);
}

#[test]
fn opencode_adapter_skips_user_and_keeps_native_cost() {
    let raw = fixture("opencode-messages.json");
    let values: Vec<serde_json::Value> = serde_json::from_str(&raw).unwrap();
    let rows: Vec<OpencodeMessage> = values
        .into_iter()
        .map(|v| OpencodeMessage {
            session_id: v["session_id"].as_str().unwrap().to_string(),
            source_file: "opencode.db".to_string(),
            data: v["data"].clone(),
        })
        .collect();
    let records = parse_opencode_messages(&rows);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::Opencode);
    assert_eq!(records[0].model, "gemini-claude-sonnet-4-5-thinking");
    assert_eq!(records[0].provider, "anthropic");
    assert_eq!(
        records[0].project,
        "/Users/zhangyanhua/workCode/project_front"
    );
    assert_eq!(records[0].session_id, "ses_4064c35bcffeKnRpPdbo4Ege2l");
    assert_eq!(records[0].input_tokens, 20882);
    assert_eq!(records[0].output_tokens, 138);
    assert_eq!(records[0].cache_read_tokens, 100);
    assert_eq!(records[0].cache_creation_tokens, 20);
    assert_eq!(records[0].reasoning_tokens, 0);
    assert_eq!(records[0].total_tokens, 21140);
    assert_eq!(records[0].native_cost, Some(0.42));
}

#[test]
fn opencode_adapter_ignores_zero_native_cost() {
    let rows = [OpencodeMessage {
        session_id: "s1".to_string(),
        source_file: "opencode.db".to_string(),
        data: serde_json::json!({
            "role": "assistant",
            "modelID": "mimo-v2.5-pro",
            "time": { "created": 1, "completed": 2 },
            "tokens": { "input": 1000, "output": 200 },
            "cost": 0.0
        }),
    }];
    let records = parse_opencode_messages(&rows);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].input_tokens, 1000);
    assert_eq!(records[0].output_tokens, 200);
    assert_eq!(records[0].native_cost, None);
}

#[test]
fn opencode_adapter_reads_session_v2_and_skips_migrated_v1() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("opencode.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        "CREATE TABLE session (id TEXT PRIMARY KEY);
         CREATE TABLE message (session_id TEXT NOT NULL, data TEXT NOT NULL);
         CREATE TABLE session_v2 (id TEXT PRIMARY KEY, directory TEXT);
         CREATE TABLE session_message (
             id TEXT PRIMARY KEY,
             session_id TEXT NOT NULL,
             type TEXT NOT NULL,
             seq INTEGER NOT NULL,
             time_created INTEGER NOT NULL,
             time_updated INTEGER NOT NULL,
             data TEXT NOT NULL
         );
         CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         INSERT INTO kv VALUES ('migration.v1-v2', '{\"phase\":\"completed\"}');
         INSERT INTO session_v2 VALUES ('ses-v2', '/work/oc');
         INSERT INTO session_message VALUES (
             'msg-a', 'ses-v2', 'assistant', 1, 1790416806000, 1790416830000,
             '{\"model\":{\"id\":\"gpt-6-astra\",\"providerID\":\"openai\"},\"cost\":0.01,\"tokens\":{\"input\":1000,\"output\":100,\"reasoning\":20,\"cache\":{\"read\":5000,\"write\":0}},\"time\":{\"created\":1790416806000,\"completed\":1790416830000}}'
         );
         INSERT INTO session_message VALUES (
             'msg-c', 'ses-v2', 'compaction', 2, 1790417000000, 1790417010000,
             '{\"tokens\":{\"input\":5,\"output\":1,\"reasoning\":0,\"cache\":{\"read\":0,\"write\":0}},\"time\":{\"created\":1790417000000}}'
         );
         INSERT INTO message VALUES (
             'ses-gone',
             '{\"role\":\"assistant\",\"modelID\":\"old-model\",\"tokens\":{\"input\":1,\"output\":1,\"cache\":{\"read\":0,\"write\":0}},\"time\":{\"created\":1,\"completed\":2}}'
         );",
    )
    .unwrap();
    let records = crate::adapters::opencode::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Opencode);
    assert_eq!(records[0].model, "gpt-6-astra");
    assert_eq!(records[0].provider, "openai");
    assert_eq!(records[0].project, "/work/oc");
    assert_eq!(records[0].session_id, "ses-v2");
    assert_eq!(records[0].input_tokens, 1000);
    assert_eq!(records[0].output_tokens, 100);
    assert_eq!(records[0].reasoning_tokens, 20);
    assert_eq!(records[0].cache_read_tokens, 5000);
    assert_eq!(records[0].total_tokens, 6120);
    assert!((records[0].native_cost.unwrap() - 0.01).abs() < 1e-9);
    assert_eq!(records[1].input_tokens, 5);
    assert_eq!(records[1].output_tokens, 1);
    assert_eq!(records[1].session_id, "ses-v2");
    assert!(records.iter().all(|record| record.model != "old-model"));
}

#[test]
fn opencode_adapter_reads_unmigrated_v1_beside_session_v2() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("opencode.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        "CREATE TABLE message (session_id TEXT NOT NULL, data TEXT NOT NULL);
         CREATE TABLE session_v2 (id TEXT PRIMARY KEY, directory TEXT);
         CREATE TABLE session_message (
             id TEXT PRIMARY KEY,
             session_id TEXT NOT NULL,
             type TEXT NOT NULL,
             seq INTEGER NOT NULL,
             time_created INTEGER NOT NULL,
             time_updated INTEGER NOT NULL,
             data TEXT NOT NULL
         );
         CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         INSERT INTO kv VALUES ('migration.v1-v2', '{\"phase\":\"sessions\"}');
         INSERT INTO session_v2 VALUES ('ses-v2', '/work/oc');
         INSERT INTO session_message VALUES (
             'msg-a', 'ses-v2', 'assistant', 1, 1, 2,
             '{\"model\":{\"id\":\"v2-model\"},\"tokens\":{\"input\":10,\"output\":2,\"cache\":{\"read\":0,\"write\":0}},\"time\":{\"created\":1,\"completed\":2}}'
         );
         INSERT INTO message VALUES (
             'ses-old',
             '{\"role\":\"assistant\",\"modelID\":\"v1-model\",\"tokens\":{\"input\":3,\"output\":1,\"cache\":{\"read\":0,\"write\":0}},\"time\":{\"created\":1,\"completed\":2}}'
         );
         INSERT INTO message VALUES (
             'ses-v2',
             '{\"role\":\"assistant\",\"modelID\":\"dup-model\",\"tokens\":{\"input\":99,\"output\":9,\"cache\":{\"read\":0,\"write\":0}},\"time\":{\"created\":1,\"completed\":2}}'
         );",
    )
    .unwrap();
    let records = crate::adapters::opencode::parse(&path, dir.path()).unwrap();
    let models: Vec<_> = records.iter().map(|record| record.model.as_str()).collect();
    assert!(models.contains(&"v2-model"));
    assert!(models.contains(&"v1-model"));
    assert!(!models.contains(&"dup-model"));
}

#[test]
fn opencode_adapter_skips_fork_inherited_messages_at_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("opencode.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        "CREATE TABLE session_v2 (
             id TEXT PRIMARY KEY,
             directory TEXT,
             fork_session_id TEXT,
             fork_boundary INTEGER
         );
         CREATE TABLE session_message (
             id TEXT PRIMARY KEY,
             session_id TEXT NOT NULL,
             type TEXT NOT NULL,
             seq INTEGER NOT NULL,
             time_created INTEGER NOT NULL,
             time_updated INTEGER NOT NULL,
             data TEXT NOT NULL
         );
         INSERT INTO session_v2 VALUES ('ses-fork', '/work/oc', 'ses-parent', 2);
         INSERT INTO session_message VALUES (
             'msg-inherited-1', 'ses-fork', 'assistant', 1, 1, 2,
             '{\"model\":{\"id\":\"old\"},\"tokens\":{\"input\":100,\"output\":10,\"cache\":{\"read\":0,\"write\":0}},\"time\":{\"created\":1,\"completed\":2}}'
         );
         INSERT INTO session_message VALUES (
             'msg-inherited-2', 'ses-fork', 'assistant', 2, 3, 4,
             '{\"model\":{\"id\":\"old\"},\"tokens\":{\"input\":200,\"output\":20,\"cache\":{\"read\":0,\"write\":0}},\"time\":{\"created\":3,\"completed\":4}}'
         );
         INSERT INTO session_message VALUES (
             'msg-new', 'ses-fork', 'assistant', 3, 5, 6,
             '{\"model\":{\"id\":\"new\"},\"cost\":0.03,\"tokens\":{\"input\":7,\"output\":8,\"cache\":{\"read\":0,\"write\":0}},\"time\":{\"created\":5,\"completed\":6}}'
         );",
    )
    .unwrap();
    let records = crate::adapters::opencode::parse(&path, dir.path()).unwrap();
    // 修前 3 条（继承行也计）。修后只留 seq>fork_boundary 的 1 条。
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0].model, "new");
    assert_eq!(records[0].input_tokens, 7);
    assert_eq!(records[0].output_tokens, 8);
    assert!((records[0].native_cost.unwrap() - 0.03).abs() < 1e-9);
}

#[test]
fn opencode_scan_dirs_discovers_suffixed_db_files() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let data = home.join(".local/share/opencode");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("opencode.db"), b"main").unwrap();
    std::fs::write(data.join("opencode-work.db"), b"work").unwrap();
    std::fs::write(data.join("opencode-work.db-wal"), b"wal").unwrap();
    std::fs::write(data.join("notes.db"), b"unrelated").unwrap();
    let dirs = crate::scan_paths::ScanEnv::new(home).usage_scan_dirs(Source::Opencode);
    let names: Vec<_> = dirs
        .iter()
        .filter_map(|path| path.file_name()?.to_str())
        .collect();
    assert!(names.contains(&"opencode.db"), "{names:?}");
    assert!(names.contains(&"opencode-work.db"), "{names:?}");
    assert!(!names.iter().any(|name| name.contains("wal")), "{names:?}");
    assert!(!names.contains(&"notes.db"), "{names:?}");
}

#[test]
fn opencode_discover_reads_legacy_json_only_when_database_is_absent() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("opencode");
    let session = root.join("storage/session/0f3a/ses-json.json");
    std::fs::create_dir_all(session.parent().unwrap()).unwrap();
    std::fs::write(
        &session,
        r#"{"id":"ses-json","directory":"/work","title":"Legacy","time":{"created":1790416800000,"updated":1790416980000}}"#,
    )
    .unwrap();
    let message_dir = root.join("storage/message/ses-json");
    std::fs::create_dir_all(&message_dir).unwrap();
    std::fs::write(
        message_dir.join("msg-u.json"),
        r#"{"id":"msg-u","role":"user","time":{"created":1790416805000}}"#,
    )
    .unwrap();
    std::fs::write(
        message_dir.join("msg-a.json"),
        r#"{"id":"msg-a","role":"assistant","modelID":"gpt-6","providerID":"openai","cost":0.02,"tokens":{"input":4,"output":3,"reasoning":1,"cache":{"read":0,"write":0}},"time":{"created":1790416806000,"completed":1790416830000},"path":{"cwd":"/work","root":"/work"}}"#,
    )
    .unwrap();
    std::fs::write(
        message_dir.join("msg-gateway.json"),
        r#"{"id":"msg-gateway","role":"assistant","modelID":"gpt-6","providerID":"magpie","tokens":{"input":2,"output":2,"reasoning":0,"cache":{"read":0,"write":0}},"time":{"created":1790416890000,"completed":1790416900000}}"#,
    )
    .unwrap();

    let db_path = root.join("opencode.db");
    let found = crate::adapters::opencode::discover(std::slice::from_ref(&db_path)).unwrap();
    assert_eq!(found, vec![session.clone()]);
    let records = crate::adapters::opencode::parse(&session, &root).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].model, "gpt-6");
    assert_eq!(records[0].provider, "openai");
    assert_eq!(records[0].input_tokens, 4);
    assert_eq!(records[0].output_tokens, 3);
    assert_eq!(records[0].reasoning_tokens, 1);
    assert_eq!(records[0].session_id, "ses-json");
    assert_eq!(records[0].project, "/work");
    assert!((records[0].native_cost.unwrap() - 0.02).abs() < 1e-9);
    assert_eq!(records[1].provider, "magpie");

    std::fs::write(&db_path, b"present").unwrap();
    let found = crate::adapters::opencode::discover(std::slice::from_ref(&db_path)).unwrap();
    assert_eq!(found, vec![db_path]);
}

#[test]
fn kimi_adapter_keeps_last_status_update_per_turn() {
    let records = kimi::parse_kimi_wire(
        &fixture("kimi-wire.jsonl"),
        "/Users/zhangyanhua/.kimi/sessions/hash/bd1ab6fc-768d-4cff-b4c4-221a583c3af8/wire.jsonl",
        "/Users/zhangyanhua/workCode/app-storage",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Kimi);
    assert_eq!(
        records[0].session_id,
        "bd1ab6fc-768d-4cff-b4c4-221a583c3af8"
    );
    assert_eq!(
        records[0].project,
        "/Users/zhangyanhua/workCode/app-storage"
    );
    assert_eq!(records[0].model, "");
    assert_eq!(records[0].input_tokens, 3000);
    assert_eq!(records[0].output_tokens, 200);
    assert_eq!(records[0].cache_read_tokens, 4352);
    assert_eq!(records[0].cache_creation_tokens, 10);
    assert_eq!(records[0].reasoning_tokens, 0);
    assert_eq!(records[0].total_tokens, 7562);
    assert_ne!(records[0].input_tokens, 2547);
    assert_ne!(records[0].output_tokens, 142);
    assert_eq!(records[1].input_tokens, 330);
    assert_eq!(records[1].output_tokens, 339);
    assert_eq!(records[1].cache_read_tokens, 6656);
    assert_eq!(records[1].cache_creation_tokens, 0);
    assert_eq!(records[1].total_tokens, 7325);
}

#[test]
fn kimi_scan_dirs_default_to_both_homes_and_env_replaces_them() {
    let home = std::path::Path::new("/home/example");
    assert_eq!(
        crate::scan_paths::ScanEnv::new(home).usage_scan_dirs(Source::Kimi),
        vec![home.join(".kimi"), home.join(".kimi-code")]
    );
    let custom = PathBuf::from("/custom/kimi");
    let env = crate::scan_paths::ScanEnv::new(home)
        .with_env_override("KIMI_DATA_DIR", vec![custom.clone()]);
    assert_eq!(env.usage_scan_dirs(Source::Kimi), vec![custom]);
}

#[test]
fn kimi_code_wire_counts_usage_record_and_shares_session_id() {
    let source = "/tmp/.kimi-code/sessions/wd/sess-1/agents/main/wire.jsonl";
    let records = kimi::parse_kimi_wire(&fixture("kimi-code-wire.jsonl"), source, "/work/app");
    assert_eq!(records.len(), 4);
    assert!(records.iter().all(|record| record.session_id == "sess-1"));
    assert!(records.iter().all(|record| record.project == "/work/app"));
    assert_eq!(records[0].model, "kimi-code/k3");
    assert_eq!(records[0].input_tokens, 7);
    assert_eq!(records[0].output_tokens, 1);
    assert_eq!(
        records[0].occurred_at,
        chrono::DateTime::from_timestamp_millis(1_710_000_002_000)
            .unwrap()
            .to_rfc3339()
    );
    assert_eq!(records[1].model, "");
    assert_eq!(records[1].input_tokens, 5);
    assert_eq!(
        records[1].occurred_at,
        chrono::DateTime::from_timestamp(1_710_000_003, 0)
            .unwrap()
            .to_rfc3339()
    );
    assert_eq!(records[2].input_tokens, 10);
    assert_eq!(records[2].output_tokens, 2);
    assert_eq!(records[2].cache_read_tokens, 4);
    assert_eq!(records[2].cache_creation_tokens, 1);
    assert_eq!(records[2].total_tokens, 17);
    assert_eq!(records[3].model, "magpie/deepseek");
    assert_eq!(records[3].input_tokens, 3);

    let subagent = "/tmp/.kimi-code/sessions/wd/sess-1/agents/agent-0/wire.jsonl";
    let sub = kimi::parse_kimi_wire(&fixture("kimi-code-wire.jsonl"), subagent, "/work/app");
    assert!(sub.iter().all(|record| record.session_id == "sess-1"));
    assert!(sub.iter().all(|record| record.source_file == subagent));
    assert_eq!(
        kimi::directory_project(std::path::Path::new(subagent)),
        "wd"
    );
    assert_eq!(
        kimi::directory_project(std::path::Path::new(
            "/tmp/.kimi/sessions/hash/uuid/wire.jsonl"
        )),
        "hash"
    );
}

#[test]
fn kimi_fork_drops_copied_usage_records_but_keeps_status_updates() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join(".kimi-code");
    let main = root.join("sessions/wd/sess-1/agents/main/wire.jsonl");
    let sub = root.join("sessions/wd/sess-1/agents/agent-0/wire.jsonl");
    std::fs::create_dir_all(main.parent().unwrap()).unwrap();
    std::fs::create_dir_all(sub.parent().unwrap()).unwrap();
    let body = fixture("kimi-code-wire.jsonl");
    std::fs::write(&main, &body).unwrap();
    std::fs::write(&sub, &body).unwrap();
    let state = root.join("sessions/wd/sess-1/state.json");
    std::fs::write(
        &state,
        r#"{"cwd":"/from/state","workDir":"/ignored","forkedFrom":"parent-sess","createdAt":1710000004500}"#,
    )
    .unwrap();
    let with_state = kimi::sidecar_fingerprint(&main, std::slice::from_ref(&root));
    assert!(with_state.starts_with(&ingest::content_fingerprint(&root.join("kimi.json"))));
    assert_ne!(
        with_state,
        ingest::content_fingerprint(&root.join("kimi.json"))
    );
    std::fs::write(
        &state,
        r#"{"cwd":"/from/state","forkedFrom":"parent-sess"}"#,
    )
    .unwrap();
    assert_ne!(
        kimi::sidecar_fingerprint(&main, std::slice::from_ref(&root)),
        with_state
    );
    std::fs::write(
        &state,
        r#"{"cwd":"/from/state","workDir":"/ignored","forkedFrom":"parent-sess","createdAt":1710000004500}"#,
    )
    .unwrap();
    let old_root = dir.path().join(".kimi");
    let old_wire = old_root.join("sessions/hash/uuid/wire.jsonl");
    assert_eq!(
        kimi::sidecar_fingerprint(&old_wire, std::slice::from_ref(&old_root)),
        ingest::content_fingerprint(&old_root.join("kimi.json"))
    );

    let records = kimi::parse(&main, &root).unwrap();
    assert!(records.iter().all(|record| record.session_id == "sess-1"));
    assert!(records.iter().all(|record| record.project == "/from/state"));
    assert!(records.iter().all(|record| record.input_tokens != 7));
    assert!(records.iter().any(|record| record.input_tokens == 5));
    assert!(records.iter().any(|record| record.input_tokens == 10));
    assert_eq!(
        records
            .iter()
            .find(|record| record.input_tokens == 10)
            .unwrap()
            .source_file,
        main.to_string_lossy()
    );

    let sub_records = kimi::parse(&sub, &root).unwrap();
    assert!(sub_records
        .iter()
        .all(|record| record.session_id == "sess-1"));
    assert!(sub_records
        .iter()
        .all(|record| record.source_file == sub.to_string_lossy()));
    assert!(sub_records.iter().all(|record| record.input_tokens != 7));

    std::fs::write(
        root.join("sessions/wd/sess-1/state.json"),
        r#"{"cwd":"/from/state","forkedFrom":""}"#,
    )
    .unwrap();
    let parent = kimi::parse(&main, &root).unwrap();
    assert!(parent.iter().any(|record| record.input_tokens == 7));

    let bare = root.join("sessions/wd/sess-2/agents/main/wire.jsonl");
    std::fs::create_dir_all(bare.parent().unwrap()).unwrap();
    std::fs::write(
        &bare,
        "{\"type\":\"usage.record\",\"model\":\"kimi-code/k3\",\"usage\":{\"inputOther\":4,\"output\":1,\"inputCacheRead\":0,\"inputCacheCreation\":0},\"time\":1709999999000}\n{\"type\":\"usage.record\",\"model\":\"kimi-code/k3\",\"usage\":{\"inputOther\":6,\"output\":1,\"inputCacheRead\":0,\"inputCacheCreation\":0},\"time\":1710000001000}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("sessions/wd/sess-2/state.json"),
        r#"{"forkedFrom":"parent-sess","createdAt":"2024-03-09T16:00:00Z"}"#,
    )
    .unwrap();
    let since = chrono::DateTime::parse_from_rfc3339("2024-03-09T16:00:00Z")
        .unwrap()
        .timestamp_millis();
    assert!(since > 1_709_999_999_000 && since < 1_710_000_001_000);
    let cut = kimi::parse(&bare, &root).unwrap();
    assert_eq!(cut.len(), 1);
    assert_eq!(cut[0].input_tokens, 6);
    assert_eq!(cut[0].session_id, "sess-2");
}

#[test]
fn dsh_adapter_reads_final_assistant_turn_not_chunks() {
    let records = dsh::parse_dsh_jsonl(
        &fixture("dsh.jsonl"),
        "/Users/zhangyanhua/.dsh/sessions/--Users-zhangyanhua-AI-pi--/session.jsonl.zstd",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Dsh);
    assert_eq!(records[0].model, "deepseek-v4-flash");
    assert_eq!(records[0].provider, "deepseek-official");
    assert_eq!(records[0].project, "/Users/zhangyanhua/AI/pi");
    assert_eq!(
        records[0].session_id,
        "session-f1cbbe01-e379-4152-8d13-46440f595d2d"
    );
    assert_eq!(records[0].input_tokens, 13672);
    assert_eq!(records[0].output_tokens, 442);
    assert_eq!(records[0].cache_read_tokens, 0);
    assert_eq!(records[0].cache_creation_tokens, 0);
    assert_eq!(records[0].reasoning_tokens, 321);
    assert_eq!(records[0].total_tokens, 14435);
    assert_ne!(records[0].input_tokens, 1);
    assert_eq!(records[1].input_tokens, 1603);
    assert_eq!(records[1].output_tokens, 430);
    assert_eq!(records[1].cache_read_tokens, 14080);
    assert_eq!(records[1].reasoning_tokens, 281);
    assert_eq!(records[1].total_tokens, 16394);
}

#[test]
fn dsh_adapter_reads_compressed_session_as_usage_records() {
    let raw = fixture("dsh.jsonl");
    let compressed = zstd::encode_all(raw.as_bytes(), 0).unwrap();
    let records = dsh::parse_dsh_zstd(&compressed, "session.jsonl.zstd").unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].input_tokens, 13672);
    assert_eq!(records[0].total_tokens, 14435);
    assert_eq!(records[1].cache_read_tokens, 14080);
}

#[test]
fn dsh_adapter_discovers_v4_and_hands_shared_session_over_to_it() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("sessions");
    let compressed = zstd::encode_all(fixture("dsh.jsonl").as_bytes(), 0).unwrap();
    let both = root.join("--proj-a--/session-both");
    let legacy_only = root.join("--proj-a--/session-legacy");
    let v4_only = root.join("--proj-b--/session-v4");
    for dir in [&both, &legacy_only, &v4_only] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(both.join("session.jsonl.zstd"), &compressed).unwrap();
    std::fs::write(both.join("session.v4.jsonl.zstd"), &compressed).unwrap();
    std::fs::write(legacy_only.join("session.jsonl.zstd"), &compressed).unwrap();
    std::fs::write(v4_only.join("session.v4.jsonl.zstd"), &compressed).unwrap();

    let found = dsh::discover(std::slice::from_ref(&root)).unwrap();
    assert_eq!(found.len(), 4);
    assert!(found.contains(&v4_only.join("session.v4.jsonl.zstd")));

    let parsed = |path: std::path::PathBuf| dsh::parse(&path, &root).unwrap().len();
    assert_eq!(parsed(both.join("session.jsonl.zstd")), 0);
    assert_eq!(parsed(both.join("session.v4.jsonl.zstd")), 2);
    assert_eq!(parsed(legacy_only.join("session.jsonl.zstd")), 2);
    assert_eq!(parsed(v4_only.join("session.v4.jsonl.zstd")), 2);
}

#[test]
fn gemini_adapter_maps_chat_tokens() {
    let records = gemini::parse_gemini_session(
        &fixture("gemini-session.json"),
        "/Users/zhangyanhua/.gemini/tmp/ruoyi-ui-vue3/chats/session-2026-03-07.json",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::Gemini);
    assert_eq!(records[0].model, "gemini-3-flash-preview");
    assert_eq!(
        records[0].session_id,
        "2392a2f0-142a-407e-a08f-8f37781ba76c"
    );
    assert_eq!(records[0].project, "ruoyi-ui-vue3");
    assert_eq!(records[0].input_tokens, 13354);
    assert_eq!(records[0].output_tokens, 662);
    assert_eq!(records[0].cache_read_tokens, 0);
    assert_eq!(records[0].cache_creation_tokens, 0);
    assert_eq!(records[0].reasoning_tokens, 285);
    assert_eq!(records[0].total_tokens, 14301);
}

#[test]
fn gemini_adapter_splits_cached_tokens_out_of_input() {
    let records = gemini::parse_gemini_session(
        &fixture("gemini-cached.json"),
        "/Users/dev/.gemini/tmp/demo-app/chats/session-cached.json",
    );
    // g1：total == input+output+thoughts+tool，cached 含在 input 里（ccusage 启发式）。
    // 修前 input=10000 与 cache_read=4000 重叠；修后裸 input=6000。
    assert_eq!(records.len(), 3);
    assert_eq!(records[0].input_tokens, 6000);
    assert_eq!(records[0].cache_read_tokens, 4000);
    assert_eq!(records[0].output_tokens, 100);
    assert_eq!(records[0].reasoning_tokens, 50);
    assert_eq!(records[0].total_tokens, 10150);
    // g2：total == input+output+thoughts+cached，input 已是裸值，不减。
    assert_eq!(records[1].input_tokens, 200);
    assert_eq!(records[1].cache_read_tokens, 50);
    assert_eq!(records[1].total_tokens, 275);
    // g3：没有 total，jsonl/headless 默认按 cached 含在 input 里拆。
    assert_eq!(records[2].input_tokens, 50);
    assert_eq!(records[2].cache_read_tokens, 30);
    assert_eq!(records[2].total_tokens, 90);
}

#[test]
fn gemini_adapter_reads_jsonl_and_honors_rewind() {
    let records = gemini::parse_gemini_jsonl(
        &fixture_lines(&fixture("gemini-session.jsonl")),
        "/home/dev/.gemini/tmp/demo-app/chats/session-2026-03-07.jsonl",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::Gemini);
    assert_eq!(records[0].session_id, "sess-g-jsonl");
    assert_eq!(records[0].project, "demo-app");
    assert_eq!(records[0].model, "gemini-flash");
    assert_eq!(records[0].input_tokens, 100);
    assert_eq!(records[0].output_tokens, 10);
    assert_eq!(records[0].reasoning_tokens, 5);
    assert_eq!(records[0].total_tokens, 115);
}

#[test]
fn gemini_discover_includes_session_jsonl() {
    let dir = tempfile::tempdir().unwrap();
    let chats = dir.path().join("demo-app/chats");
    std::fs::create_dir_all(&chats).unwrap();
    std::fs::write(chats.join("session-one.jsonl"), "{}\n").unwrap();
    std::fs::write(chats.join("notes.jsonl"), "{}\n").unwrap();
    std::fs::write(chats.join("session-two.json"), "{}").unwrap();
    let found = gemini::discover(&[dir.path().to_path_buf()]).unwrap();
    let names: Vec<_> = found
        .iter()
        .filter_map(|path| path.file_name()?.to_str())
        .collect();
    assert!(names.contains(&"session-one.jsonl"));
    assert!(names.contains(&"session-two.json"));
    assert!(!names.contains(&"notes.jsonl"));
}

#[test]
fn grok_adapter_decodes_project_and_dedups_prompt() {
    let records = grok::parse_grok_updates(
        &fixture("grok-updates.jsonl"),
        "/Users/zhangyanhua/.grok/sessions/%2FUsers%2Fzhangyanhua%2FAI%2FTradingAgents-CN/019fd235/updates.jsonl",
        "grok-4.5",
        "",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Grok);
    assert_eq!(records[0].project, "/Users/zhangyanhua/AI/TradingAgents-CN");
    assert_eq!(records[0].session_id, "019fd235");
    assert_eq!(records[0].model, "grok-4.5");
    assert_eq!(records[0].input_tokens, 0);
    assert_eq!(records[0].output_tokens, 0);
    assert_eq!(records[0].cache_read_tokens, 0);
    assert_eq!(records[0].cache_creation_tokens, 0);
    assert_eq!(records[0].reasoning_tokens, 0);
    assert_eq!(records[0].total_tokens, 26857);
    assert_ne!(records[0].total_tokens, 15681);
    assert_eq!(records[1].total_tokens, 71351);
}

#[test]
fn grok_adapter_reads_turn_completed_usage_not_context_total() {
    let records = grok::parse_grok_updates(
        &fixture("grok-turn-completed.jsonl"),
        "/Users/zhangyanhua/.grok/sessions/%2FUsers%2Fzhangyanhua%2FAI%2FTradingAgents-CN/019fd235/updates.jsonl",
        "grok-4.5",
        "",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Grok);
    assert_eq!(records[0].project, "/Users/zhangyanhua/AI/TradingAgents-CN");
    assert_eq!(records[0].session_id, "019fd235");
    assert_eq!(records[0].model, "grok-4.6-build");
    // 修前 input=447430 含 cache、output=4742 含 reasoning。修后互斥拆分。
    assert_eq!(records[0].input_tokens, 37318);
    assert_eq!(records[0].output_tokens, 1175);
    assert_eq!(records[0].cache_read_tokens, 410112);
    assert_eq!(records[0].cache_creation_tokens, 0);
    assert_eq!(records[0].reasoning_tokens, 3567);
    assert_eq!(records[0].total_tokens, 452172);
    assert_ne!(records[0].total_tokens, 15681);
    assert!((records[0].native_cost.unwrap() - 0.308144).abs() < 1e-9);
    assert_eq!(records[1].input_tokens, 95);
    assert_eq!(records[1].output_tokens, 7);
    assert_eq!(records[1].cache_read_tokens, 5);
    assert_eq!(records[1].reasoning_tokens, 3);
    assert_eq!(records[1].total_tokens, 110);
    assert!((records[1].native_cost.unwrap() - 0.1).abs() < 1e-9);
}

#[test]
fn qwen_adapter_returns_empty_when_no_tokens() {
    let records = qwen::parse_qwen_session(&fixture("qwen-logs.json"), "logs.json");
    assert!(records.is_empty());
}

#[test]
fn qwen_adapter_reads_chat_jsonl_usage_metadata_and_splits_cached_prompt() {
    let records = qwen::parse_qwen_jsonl(
        &fixture_lines(&fixture("qwen-chats.jsonl")),
        "/Users/me/.qwen/projects/%2Fwork%2Fqwen/chats/session-1.jsonl",
    );
    // 修前 0 条（只扫 logs.json 且解析恒空）。修后 2 条：
    // 第 1 条 total=prompt+candidates，从 prompt 拆出 cache。
    assert_eq!(records.len(), 2, "{records:?}");
    assert_eq!(records[0].source, Source::Qwen);
    assert_eq!(records[0].model, "qwen3-coder-plus");
    assert_eq!(records[0].session_id, "qwen-chat-1");
    assert_eq!(records[0].project, "/work/qwen");
    assert_eq!(records[0].input_tokens, 80);
    assert_eq!(records[0].output_tokens, 30);
    assert_eq!(records[0].cache_read_tokens, 40);
    assert_eq!(records[0].reasoning_tokens, 8);
    assert_eq!(records[0].total_tokens, 150);
    assert_eq!(records[1].input_tokens, 80);
    assert_eq!(records[1].output_tokens, 10);
    assert_eq!(records[1].cache_read_tokens, 0);
    assert_eq!(records[1].total_tokens, 90);
}

#[test]
fn qwen_scan_dirs_discovers_chat_jsonl_under_projects() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let chats = home.join(".qwen/projects/-work-qwen/chats");
    std::fs::create_dir_all(&chats).unwrap();
    std::fs::create_dir_all(home.join(".qwen/tmp/hash")).unwrap();
    std::fs::write(home.join(".qwen/tmp/hash/logs.json"), b"[]").unwrap();
    std::fs::write(chats.join("session-1.jsonl"), b"{}\n").unwrap();
    std::fs::write(home.join(".qwen/notes.jsonl"), b"{}\n").unwrap();
    let dirs = crate::scan_paths::ScanEnv::new(home).usage_scan_dirs(Source::Qwen);
    assert_eq!(dirs, vec![home.join(".qwen")]);
    let found = qwen::discover(&dirs).unwrap();
    let names: Vec<_> = found
        .iter()
        .filter_map(|path| path.file_name()?.to_str())
        .collect();
    assert!(names.contains(&"logs.json"), "{names:?}");
    assert!(names.contains(&"session-1.jsonl"), "{names:?}");
    assert!(!names.contains(&"notes.jsonl"), "{names:?}");
}

#[test]
fn factory_adapter_maps_session_token_usage() {
    let records = factory::parse_factory_settings(
        &fixture("factory.settings.json"),
        "/Users/zhangyanhua/.factory/sessions/-Users-zhangyanhua-AI-cli/9ab2ca7b-bd30-495b-9434-07892ee0e5e6.settings.json",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::Factory);
    assert_eq!(records[0].provider, "anthropic");
    assert_eq!(records[0].model, "claude-sonnet-4");
    assert_eq!(records[0].project, "/Users/zhangyanhua/AI/cli");
    assert_eq!(
        records[0].session_id,
        "9ab2ca7b-bd30-495b-9434-07892ee0e5e6"
    );
    assert_eq!(records[0].input_tokens, 3);
    assert_eq!(records[0].output_tokens, 1022);
    assert_eq!(records[0].cache_creation_tokens, 8125);
    assert_eq!(records[0].cache_read_tokens, 11084);
    assert_eq!(records[0].reasoning_tokens, 0);
    assert_eq!(records[0].total_tokens, 20234);
    assert_eq!(records[0].occurred_at, "2025-10-24T06:12:17.268Z");
}

#[test]
fn cursor_agent_adapter_maps_result_usage_per_turn() {
    let records = cursor_agent::parse_cursor_agent_jsonl(
        &fixture_lines(&fixture("cursor-agent-stream.jsonl")),
        "/Users/dev/.cursor-agent-usage/3ce011d4-33d1-41d0-a16c-f6dc206c47f1.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::CursorAgent);
    assert_eq!(records[0].model, "Cursor Grok 4.6 High Fast");
    assert_eq!(records[0].provider, "xai");
    assert_eq!(records[0].project, "/Users/dev/project");
    assert_eq!(
        records[0].session_id,
        "3ce011d4-33d1-41d0-a16c-f6dc206c47f1"
    );
    assert_eq!(records[0].occurred_at, "2026-08-17T05:31:13.226190+00:00");
    assert_eq!(records[0].input_tokens, 18851);
    assert_eq!(records[0].output_tokens, 35);
    assert_eq!(records[0].cache_read_tokens, 0);
    assert_eq!(records[0].cache_creation_tokens, 0);
    assert_eq!(records[0].reasoning_tokens, 0);
    assert_eq!(records[0].total_tokens, 18886);
    assert!(records[0].native_cost.is_none());
    // 第二轮：cacheWriteTokens 映射到 cache_creation，total 为各口径之和。
    assert_eq!(records[1].cache_creation_tokens, 400);
    assert_eq!(records[1].total_tokens, 1000);
}

#[test]
fn cursor_agent_adapter_dedups_repeated_result_by_request_id() {
    let records = cursor_agent::parse_cursor_agent_jsonl(
        &fixture_lines(
            r#"{"type":"system","model":"Cursor Grok","cwd":"/work","session_id":"sess"}
{"type":"result","session_id":"sess","request_id":"req-dup","usage":{"inputTokens":10,"outputTokens":4,"cacheReadTokens":0,"cacheWriteTokens":0},"captured_at":"2026-08-17T05:31:13Z"}
{"type":"result","session_id":"sess","request_id":"req-dup","usage":{"inputTokens":10,"outputTokens":40,"cacheReadTokens":0,"cacheWriteTokens":0},"captured_at":"2026-08-17T05:31:14Z"}
{"type":"result","session_id":"sess","request_id":"req-other","usage":{"inputTokens":3,"outputTokens":1,"cacheReadTokens":0,"cacheWriteTokens":0},"captured_at":"2026-08-17T05:32:00Z"}
"#,
        ),
        "/tmp/cursor-agent.jsonl",
    );
    // 修前 3 条（两次 req-dup 都计）。修后按 request_id 去重，保留更大 output 的那次。
    assert_eq!(records.len(), 2, "{records:?}");
    let dup = records
        .iter()
        .find(|record| record.output_tokens == 40)
        .expect("kept larger dup");
    assert_eq!(dup.input_tokens, 10);
    assert_eq!(dup.total_tokens, 50);
    assert_eq!(
        records
            .iter()
            .map(|record| record.output_tokens)
            .sum::<i64>(),
        41
    );
}

#[test]
fn copilot_adapter_splits_cache_out_of_input_and_diffs_shutdowns() {
    let records = copilot::parse_copilot_jsonl(
        &fixture_lines(&fixture("copilot-cache-intervals.jsonl")),
        "/Users/dev/.copilot/session-state/sess-copilot-cache/events.jsonl",
    );
    // session-state 的 inputTokens 已含 cache read/write；多次 shutdown 是累计快照。
    // 修前：只留最后一次，input=250 与 cache 重叠，total=250+15+90+10=365（cache 计两次）。
    // 修后：先按模型做相邻快照差分，再拆出裸 input；全时段合计对齐最后一次快照。
    assert_eq!(records.len(), 3, "{records:?}");
    let gpt: Vec<_> = records
        .iter()
        .filter(|record| record.model == "gpt-5.4")
        .collect();
    let claude = records
        .iter()
        .find(|record| record.model == "claude-sonnet-4.5")
        .expect("claude");
    assert_eq!(gpt.len(), 2);
    assert_eq!(gpt[0].occurred_at, "2026-08-10T09:30:00.000Z");
    assert_eq!(gpt[0].input_tokens, 50);
    assert_eq!(gpt[0].cache_read_tokens, 40);
    assert_eq!(gpt[0].cache_creation_tokens, 10);
    assert_eq!(gpt[0].output_tokens, 5);
    assert_eq!(gpt[0].total_tokens, 105);
    assert_eq!(gpt[1].occurred_at, "2026-08-10T15:00:00.000Z");
    assert_eq!(gpt[1].input_tokens, 100);
    assert_eq!(gpt[1].cache_read_tokens, 50);
    assert_eq!(gpt[1].cache_creation_tokens, 0);
    assert_eq!(gpt[1].output_tokens, 10);
    assert_eq!(gpt[1].total_tokens, 160);
    assert_eq!(claude.input_tokens, 50);
    assert_eq!(claude.cache_read_tokens, 30);
    assert_eq!(claude.output_tokens, 8);
    assert_eq!(claude.total_tokens, 88);
    let gpt_input: i64 = gpt.iter().map(|record| record.input_tokens).sum();
    let gpt_total: i64 = gpt.iter().map(|record| record.total_tokens).sum();
    assert_eq!(gpt_input, 150);
    assert_eq!(gpt_total, 265);
}

#[test]
fn copilot_adapter_only_uses_the_last_shutdown_snapshot_per_session() {
    let records = copilot::parse_copilot_jsonl(
        &fixture_lines(&fixture("copilot-events.jsonl")),
        "/Users/dev/.copilot/session-state/c0ffee11-2222-4333-8444-555566667777/events.jsonl",
    );
    // 文件里有两次 session.shutdown（会话续接两次）；累计快照做差分，不能把第一次
    // 的 gpt-5.4 再加一遍。合计等于最后一次快照拆 cache 之后。
    assert_eq!(records.len(), 3);
    assert_eq!(records[0].source, Source::Copilot);
    assert_eq!(records[0].model, "gpt-5.4");
    assert_eq!(records[0].occurred_at, "2026-08-10T09:30:00.000Z");
    assert_eq!(records[0].input_tokens, 10_000);
    assert_eq!(records[0].output_tokens, 900);
    assert_eq!(records[0].cache_read_tokens, 40_000);

    assert_eq!(records[1].model, "claude-sonnet-4.5");
    assert_eq!(records[1].provider, "anthropic");
    assert_eq!(records[1].project, "/Users/dev/ai-usage-stats");
    assert_eq!(
        records[1].session_id,
        "c0ffee11-2222-4333-8444-555566667777"
    );
    assert_eq!(records[1].occurred_at, "2026-08-10T15:12:30.500Z");
    assert_eq!(records[1].input_tokens, 396);
    assert_eq!(records[1].output_tokens, 1064);
    assert_eq!(records[1].cache_read_tokens, 21187);
    assert_eq!(records[1].cache_creation_tokens, 0);
    assert_eq!(records[1].total_tokens, 396 + 1064 + 21187);

    assert_eq!(records[2].model, "gpt-5.4");
    assert_eq!(records[2].input_tokens, 32_008);
    assert_eq!(records[2].output_tokens, 1483);
    assert_eq!(records[2].cache_read_tokens, 162_112);
    let gpt_input: i64 = records
        .iter()
        .filter(|record| record.model == "gpt-5.4")
        .map(|record| record.input_tokens)
        .sum();
    assert_eq!(gpt_input, 42_008);
}

#[test]
fn copilot_adapter_falls_back_to_parent_dir_name_when_session_id_is_missing() {
    let content = r#"{"type":"session.shutdown","timestamp":"2026-08-11T00:00:00.000Z","data":{"modelMetrics":{"gpt-5.4":{"usage":{"inputTokens":10,"outputTokens":5,"cacheReadTokens":0,"cacheWriteTokens":0}}}}}"#;
    let records = copilot::parse_copilot_jsonl(
        &fixture_lines(content),
        "/Users/dev/.copilot/session-state/no-start-event/events.jsonl",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].session_id, "no-start-event");
    assert_eq!(records[0].project, "");
}

#[test]
fn source_maps_to_user_facing_application_names() {
    assert_eq!(Source::Claude.application_name(), "Claude Code");
    assert_eq!(Source::Codex.application_name(), "Codex");
    assert_eq!(Source::Factory.application_name(), "Droid");
    assert_eq!(Source::Opencode.application_name(), "OpenCode");
    assert_eq!(Source::Dsh.application_name(), "DeepSeek Harness");
    assert_eq!(Source::CursorAgent.application_name(), "Cursor Agent");
    assert_eq!(Source::Omp.application_name(), "OMP");
    assert_eq!(Source::Copilot.application_name(), "GitHub Copilot CLI");
    assert_eq!(Source::Hermes.application_name(), "Hermes");
    assert_eq!(Source::Agy.application_name(), "Antigravity");
    assert_eq!(Source::Agy.as_str(), "agy");
    assert_eq!(Source::parse("agy"), Some(Source::Agy));
    assert_eq!(Source::Qoder.application_name(), "Qoder");
    assert_eq!(Source::Qoder.as_str(), "qoder");
    assert_eq!(Source::parse("qoder"), Some(Source::Qoder));
    assert_eq!(Source::QoderCn.application_name(), "Qoder CN");
    assert_eq!(Source::QoderCn.as_str(), "qoder_cn");
    assert_eq!(Source::parse("qoder_cn"), Some(Source::QoderCn));
    assert_eq!(Source::Cline.application_name(), "Cline");
    assert_eq!(Source::Cline.as_str(), "cline");
    assert_eq!(Source::parse("cline"), Some(Source::Cline));
    assert_eq!(Source::WorkBuddy.application_name(), "WorkBuddy");
    assert_eq!(Source::WorkBuddy.as_str(), "workbuddy");
    assert_eq!(Source::parse("workbuddy"), Some(Source::WorkBuddy));
    assert_eq!(Source::Zcode.application_name(), "ZCode");
    assert_eq!(Source::Zcode.as_str(), "zcode");
    assert_eq!(Source::parse("zcode"), Some(Source::Zcode));
    assert_eq!(Source::Alma.application_name(), "Alma");
    assert_eq!(Source::Alma.as_str(), "alma");
    assert_eq!(Source::parse("alma"), Some(Source::Alma));
    assert_eq!(Source::CodeBuddy.application_name(), "CodeBuddy");
    assert_eq!(Source::CodeBuddy.as_str(), "codebuddy");
    assert_eq!(Source::parse("codebuddy"), Some(Source::CodeBuddy));
    assert_eq!(Source::CodeBuddyIde.application_name(), "CodeBuddy IDE");
    assert_eq!(Source::CodeBuddyIde.as_str(), "codebuddy_ide");
    assert_eq!(Source::parse("codebuddy_ide"), Some(Source::CodeBuddyIde));
    assert_eq!(Source::Trae.application_name(), "Trae CLI");
    assert_eq!(Source::Trae.as_str(), "trae");
    assert_eq!(Source::parse("trae"), Some(Source::Trae));
    assert_eq!(Source::Goose.application_name(), "Goose");
    assert_eq!(Source::Goose.as_str(), "goose");
    assert_eq!(Source::parse("goose"), Some(Source::Goose));
    assert_eq!(Source::Roo.application_name(), "Roo Code");
    assert_eq!(Source::Roo.as_str(), "roo");
    assert_eq!(Source::parse("roo"), Some(Source::Roo));
    assert_eq!(Source::Kilo.application_name(), "Kilo Code");
    assert_eq!(Source::Kilo.as_str(), "kilo");
    assert_eq!(Source::parse("kilo"), Some(Source::Kilo));
    assert_eq!(Source::Amp.application_name(), "Amp");
    assert_eq!(Source::Amp.as_str(), "amp");
    assert_eq!(Source::parse("amp"), Some(Source::Amp));
    assert_eq!(Source::Zed.application_name(), "Zed");
    assert_eq!(Source::Zed.as_str(), "zed");
    assert_eq!(Source::parse("zed"), Some(Source::Zed));
    assert_eq!(Source::Cherry.application_name(), "Cherry Studio");
    assert_eq!(Source::Cherry.as_str(), "cherry");
    assert_eq!(Source::parse("cherry"), Some(Source::Cherry));
    assert_eq!(Source::OpenClaw.application_name(), "OpenClaw");
    assert_eq!(Source::OpenClaw.as_str(), "openclaw");
    assert_eq!(Source::parse("openclaw"), Some(Source::OpenClaw));
    assert_eq!(Source::Crush.application_name(), "Crush");
    assert_eq!(Source::Crush.as_str(), "crush");
    assert_eq!(Source::parse("crush"), Some(Source::Crush));
    assert_eq!(Source::Aider.application_name(), "Aider");
    assert_eq!(Source::Aider.as_str(), "aider");
    assert_eq!(Source::parse("aider"), Some(Source::Aider));
    assert_eq!(Source::Warp.application_name(), "Warp");
    assert_eq!(Source::Warp.as_str(), "warp");
    assert_eq!(Source::parse("warp"), Some(Source::Warp));
    assert_eq!(Source::Windsurf.application_name(), "Windsurf");
    assert_eq!(Source::Windsurf.as_str(), "windsurf");
    assert_eq!(Source::parse("windsurf"), Some(Source::Windsurf));
    assert_eq!(Source::ClineIde.application_name(), "Cline IDE");
    assert_eq!(Source::ClineIde.as_str(), "cline_ide");
    assert_eq!(Source::parse("cline_ide"), Some(Source::ClineIde));
    assert_eq!(Source::ContinueDev.application_name(), "Continue");
    assert_eq!(Source::ContinueDev.as_str(), "continue_dev");
    assert_eq!(Source::parse("continue_dev"), Some(Source::ContinueDev));
    assert_eq!(
        Source::CopilotChat.application_name(),
        "GitHub Copilot Chat"
    );
    assert_eq!(Source::CopilotChat.as_str(), "copilot_chat");
    assert_eq!(Source::parse("copilot_chat"), Some(Source::CopilotChat));
    assert_eq!(Source::Kiro.application_name(), "Kiro");
    assert_eq!(Source::Kiro.as_str(), "kiro");
    assert_eq!(Source::parse("kiro"), Some(Source::Kiro));
}

#[test]
fn qoder_adapter_maps_claude_shaped_usage() {
    let records = qoder::parse_qoder_jsonl(
        &fixture_lines(&fixture("qoder.jsonl")),
        "/home/dev/.qoder/projects/-work-qoder/11111111-aaaa-4bbb-8ccc-000000000001.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Qoder);
    assert_eq!(records[0].model, "qwen3-coder-plus");
    assert_eq!(
        records[0].session_id,
        "11111111-aaaa-4bbb-8ccc-000000000001"
    );
    assert_eq!(records[0].project, "/work/qoder");
    assert_eq!(records[0].input_tokens, 40);
    assert_eq!(records[0].output_tokens, 25);
    assert_eq!(records[0].cache_read_tokens, 300);
    assert_eq!(records[0].cache_creation_tokens, 0);
    assert_eq!(records[0].total_tokens, 365);
    assert_eq!(records[1].input_tokens, 10);
    assert_eq!(records[1].output_tokens, 8);
    assert_eq!(records[1].cache_read_tokens, 300);
    assert_eq!(records[1].cache_creation_tokens, 20);
    assert_eq!(records[1].total_tokens, 338);
}

#[test]
fn qoder_adapter_dedups_message_id_and_skips_zero_usage() {
    let records = qoder::parse_qoder_jsonl(
        &fixture_lines(&fixture("qoder-dedup.jsonl")),
        "/home/dev/.qoder/projects/-work-qoder/s-qoder.jsonl",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::Qoder);
    assert_eq!(records[0].output_tokens, 18);
    assert_eq!(records[0].input_tokens, 4);
    assert_eq!(records[0].cache_read_tokens, 100);
}

#[test]
fn qoder_cn_adapter_maps_claude_shaped_usage() {
    let records = qoder_cn::parse_qoder_cn_jsonl(
        &fixture_lines(&fixture("qoder-cn.jsonl")),
        "/home/dev/.qoder-cn/projects/-work-qoder-cn/33333333-cccc-4ddd-8eee-000000000003.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::QoderCn);
    assert_eq!(records[0].model, "glm-5");
    assert_eq!(
        records[0].session_id,
        "33333333-cccc-4ddd-8eee-000000000003"
    );
    assert_eq!(records[0].project, "/work/qoder-cn");
    assert_eq!(records[0].input_tokens, 50);
    assert_eq!(records[0].output_tokens, 15);
    assert_eq!(records[0].cache_read_tokens, 200);
    assert_eq!(records[0].total_tokens, 265);
    assert_eq!(records[1].input_tokens, 8);
    assert_eq!(records[1].output_tokens, 6);
    assert_eq!(records[1].cache_creation_tokens, 10);
    assert_eq!(records[1].total_tokens, 224);
}

#[test]
fn qoder_cn_adapter_dedups_message_id_and_skips_zero_usage() {
    let records = qoder_cn::parse_qoder_cn_jsonl(
        &fixture_lines(&fixture("qoder-cn-dedup.jsonl")),
        "/home/dev/.qoder-cn/projects/-work-qoder-cn/s-qoder-cn.jsonl",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::QoderCn);
    assert_eq!(records[0].output_tokens, 20);
    assert_eq!(records[0].input_tokens, 6);
}

fn write_cline_session(
    home: &std::path::Path,
    id: &str,
    messages: &str,
    manifest: &str,
) -> PathBuf {
    let dir = home.join(".cline/data/sessions").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    let messages_path = dir.join(format!("{id}.messages.json"));
    std::fs::write(&messages_path, messages).unwrap();
    std::fs::write(dir.join(format!("{id}.json")), manifest).unwrap();
    messages_path
}

#[test]
fn cline_adapter_subtracts_cache_from_input_and_keeps_native_cost() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_cline_session(
        dir.path(),
        "sess-cline-1",
        &fixture("cline.messages.json"),
        &fixture("cline.manifest.json"),
    );
    let records = cline::parse(&path, path.parent().unwrap()).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Cline);
    assert_eq!(records[0].model, "claude-opus-4");
    assert_eq!(records[0].provider, "anthropic");
    assert_eq!(records[0].project, "/work/cline");
    assert_eq!(records[0].session_id, "sess-cline-1");
    assert_eq!(records[0].input_tokens, 100);
    assert_eq!(records[0].output_tokens, 15);
    assert_eq!(records[0].cache_read_tokens, 80);
    assert_eq!(records[0].cache_creation_tokens, 20);
    assert_eq!(records[0].total_tokens, 215);
    assert!((records[0].native_cost.unwrap() - 0.02).abs() < 1e-9);
    assert_eq!(records[1].model, "claude-haiku-4");
    assert_eq!(records[1].input_tokens, 40);
    assert_eq!(records[1].output_tokens, 10);
    assert_eq!(records[1].total_tokens, 50);
    assert!(records[1].native_cost.is_none());
}

#[test]
fn cline_adapter_skips_messages_before_forked_at() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_cline_session(
        dir.path(),
        "sess-cline-fork",
        &fixture("cline-fork.messages.json"),
        &fixture("cline-fork.manifest.json"),
    );
    let records = cline::parse(&path, path.parent().unwrap()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::Cline);
    assert_eq!(records[0].input_tokens, 60);
    assert_eq!(records[0].output_tokens, 12);
    assert_eq!(records[0].cache_read_tokens, 30);
    assert_eq!(records[0].total_tokens, 102);
}

#[test]
fn codebuddy_adapter_subtracts_cache_from_raw_usage_and_keeps_last_per_message() {
    let records = codebuddy::parse_codebuddy_jsonl(
        &fixture_lines(&fixture("codebuddy.jsonl")),
        "/home/dev/.codebuddy/projects/-work-cb/sess-cb-1.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::CodeBuddy);
    assert_eq!(records[0].model, "MaaS_Cl_Opus");
    assert_eq!(records[0].project, "/work/cb");
    assert_eq!(records[0].session_id, "sess-cb-1");
    assert_eq!(records[0].input_tokens, 300);
    assert_eq!(records[0].output_tokens, 50);
    assert_eq!(records[0].cache_read_tokens, 1200);
    assert_eq!(records[0].cache_creation_tokens, 0);
    assert_eq!(records[0].total_tokens, 1550);
    assert_eq!(records[1].input_tokens, 950);
    assert_eq!(records[1].output_tokens, 100);
    assert_eq!(records[1].cache_read_tokens, 4000);
    assert_eq!(records[1].cache_creation_tokens, 50);
    assert_eq!(records[1].total_tokens, 5100);
}

#[test]
fn codebuddy_adapter_uses_cache_miss_field_when_present() {
    let content = r#"{"timestamp":1790503200000,"type":"message","role":"assistant","status":"completed","sessionId":"sess-cb-miss","cwd":"/work/cb","providerData":{"messageId":"m1","model":"glm-5.1","rawUsage":{"cachedMissTokens":273,"completion_tokens":12,"cache_read_input_tokens":27000}}}"#;
    let records = codebuddy::parse_codebuddy_jsonl(
        &fixture_lines(content),
        "/home/dev/.codebuddy/projects/-work-cb/sess-cb-miss.jsonl",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].input_tokens, 273);
    assert_eq!(records[0].output_tokens, 12);
    assert_eq!(records[0].cache_read_tokens, 27000);
    assert_eq!(records[0].total_tokens, 27285);
}

#[test]
fn workbuddy_adapter_subtracts_cache_and_keeps_last_usage_per_message() {
    let records = workbuddy::parse_workbuddy_jsonl(
        &fixture_lines(&fixture("workbuddy.jsonl")),
        "/home/dev/.workbuddy/projects/-work-wb/sess-wb-1.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::WorkBuddy);
    assert_eq!(records[0].model, "hy3");
    assert_eq!(records[0].project, "/work/wb");
    assert_eq!(records[0].session_id, "sess-wb-1");
    assert_eq!(records[0].input_tokens, 200);
    assert_eq!(records[0].output_tokens, 80);
    assert_eq!(records[0].cache_read_tokens, 1000);
    assert_eq!(records[0].total_tokens, 1280);
    assert_eq!(records[1].input_tokens, 2222);
    assert_eq!(records[1].output_tokens, 888);
    assert_eq!(records[1].cache_read_tokens, 7777);
    assert_eq!(records[1].total_tokens, 10887);
}

#[test]
fn workbuddy_adapter_reads_legacy_usage_fields_and_meta_cwd() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sess-wb-old.jsonl");
    std::fs::write(&path, fixture("workbuddy-old.jsonl")).unwrap();
    std::fs::write(
        dir.path().join("sess-wb-old.meta.json"),
        fixture("workbuddy.meta.json"),
    )
    .unwrap();
    let records = workbuddy::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].input_tokens, 350);
    assert_eq!(records[0].output_tokens, 20);
    assert_eq!(records[0].cache_read_tokens, 100);
    assert_eq!(records[0].cache_creation_tokens, 50);
    assert_eq!(records[0].total_tokens, 520);
    assert_eq!(records[0].project, "/work/wb-meta");
}

#[test]
fn codebuddy_adapter_skips_incomplete_and_skip_run_and_reads_reasoning_and_message_usage() {
    let content = [
        r#"{"timestamp":1790503200000,"type":"message","role":"assistant","status":"completed","sessionId":"s-cb","cwd":"/work/cb","providerData":{"messageId":"m-skip","skipRun":true,"model":"glm-5.1","usage":{"inputTokens":500,"outputTokens":50}}}"#,
        r#"{"timestamp":1790503201000,"type":"message","role":"assistant","status":"in_progress","sessionId":"s-cb","cwd":"/work/cb","providerData":{"messageId":"m-wip","model":"glm-5.1","usage":{"inputTokens":400,"outputTokens":40}}}"#,
        r#"{"timestamp":1790503202000,"type":"message","role":"assistant","status":"completed","sessionId":"s-cb","cwd":"/work/cb","providerData":{"traceId":"t1"},"message":{"model":"claude-sonnet-4","usage":{"prompt_tokens":1000,"completion_tokens":100,"cache_read_input_tokens":200,"reasoningTokens":30}}}"#,
        r#"{"timestamp":1790503203000,"type":"message","role":"assistant","status":"completed","sessionId":"s-cb","cwd":"/work/cb","providerData":{"traceId":"t1"},"message":{"model":"claude-sonnet-4","usage":{"prompt_tokens":1500,"completion_tokens":120,"cache_read_input_tokens":300,"reasoningTokens":45}}}"#,
    ]
    .join("\n");
    let records = codebuddy::parse_codebuddy_jsonl(
        &fixture_lines(&content),
        "/home/dev/.codebuddy/projects/-work-cb/s-cb.jsonl",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::CodeBuddy);
    assert_eq!(records[0].model, "claude-sonnet-4");
    assert_eq!(records[0].input_tokens, 1200);
    assert_eq!(records[0].output_tokens, 120);
    assert_eq!(records[0].cache_read_tokens, 300);
    assert_eq!(records[0].reasoning_tokens, 45);
}

#[test]
fn workbuddy_adapter_keeps_workbuddy_profile_semantics() {
    let content = [
        r#"{"timestamp":1790503200000,"type":"message","role":"assistant","status":"in_progress","sessionId":"s-wb","cwd":"/work/wb","providerData":{"messageId":"m1","skipRun":true,"requestModelId":"hy3","usage":{"inputTokens":600,"outputTokens":40,"inputTokensDetails":{"cached_tokens":100}}}}"#,
        r#"{"timestamp":1790503201000,"type":"message","role":"assistant","status":"completed","sessionId":"s-wb","cwd":"/work/wb","providerData":{"messageId":"m1","requestModelId":"hy3","usage":{"inputTokens":800,"outputTokens":60,"inputTokensDetails":{"cached_tokens":200}}}}"#,
    ]
    .join("\n");
    let records = workbuddy::parse_workbuddy_jsonl(
        &fixture_lines(&content),
        "/home/dev/.workbuddy/projects/-work-wb/s-wb.jsonl",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::WorkBuddy);
    assert_eq!(records[0].model, "hy3");
    assert_eq!(records[0].input_tokens, 600);
    assert_eq!(records[0].output_tokens, 60);
    assert_eq!(records[0].cache_read_tokens, 200);
    assert_eq!(records[0].reasoning_tokens, 0);
}

#[test]
fn zcode_adapter_subtracts_cache_from_ai_sdk_input() {
    let records = zcode::parse_zcode_messages(&zcode_fixture_messages());
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Zcode);
    assert_eq!(records[0].model, "zcode-test-model");
    assert_eq!(records[0].provider, "zcode");
    assert_eq!(records[0].project, "/work/zcode");
    assert_eq!(records[0].session_id, "ses-zcode-1");
    assert_eq!(records[0].input_tokens, 750);
    assert_eq!(records[0].output_tokens, 80);
    assert_eq!(records[0].cache_read_tokens, 200);
    assert_eq!(records[0].cache_creation_tokens, 50);
    assert_eq!(records[0].reasoning_tokens, 20);
    assert_eq!(records[0].total_tokens, 1100);
    assert!((records[0].native_cost.unwrap() - 0.11).abs() < 1e-9);
    assert_eq!(records[1].model, "zcode-second-model");
    assert_eq!(records[1].input_tokens, 300);
    assert_eq!(records[1].output_tokens, 30);
    assert_eq!(records[1].cache_read_tokens, 100);
    assert_eq!(records[1].cache_creation_tokens, 0);
    assert_eq!(records[1].reasoning_tokens, 10);
    assert_eq!(records[1].total_tokens, 440);
    assert!(records[1].native_cost.is_none());
}

#[test]
fn zcode_adapter_skips_user_and_incomplete_assistant() {
    let rows = [
        crate::adapters::zcode::ZcodeMessage {
            session_id: "ses-zcode-skip".into(),
            source_file: "/tmp/db.sqlite".into(),
            data: serde_json::json!({
                "role": "user",
                "modelID": "ignored",
                "tokens": { "input": 9, "output": 1, "cache": { "read": 0, "write": 0 } },
                "time": { "created": 1, "completed": 2 }
            }),
        },
        crate::adapters::zcode::ZcodeMessage {
            session_id: "ses-zcode-skip".into(),
            source_file: "/tmp/db.sqlite".into(),
            data: serde_json::json!({
                "role": "assistant",
                "modelID": "partial",
                "tokens": { "input": 9, "output": 1, "cache": { "read": 0, "write": 0 } },
                "time": { "created": 1 }
            }),
        },
    ];
    assert!(zcode::parse_zcode_messages(&rows).is_empty());
}

fn zcode_fixture_messages() -> Vec<crate::adapters::zcode::ZcodeMessage> {
    let rows: Vec<serde_json::Value> = serde_json::from_str(&fixture("zcode.json")).unwrap();
    rows.into_iter()
        .map(|row| crate::adapters::zcode::ZcodeMessage {
            session_id: row["session_id"].as_str().unwrap().to_string(),
            source_file: "/home/dev/.zcode/cli/db/db.sqlite".into(),
            data: row["data"].clone(),
        })
        .collect()
}

#[test]
fn application_breakdown_ranks_user_facing_apps() {
    let records = seed_records();
    let rows = aggregate::by_name(
        &records,
        &Filter::default(),
        &PriceTable::default(),
        |record| record.source.application_name().to_string(),
    );

    assert_eq!(rows[0].name, "Claude Code");
    assert_eq!(rows[0].total_tokens, 300);
    assert_eq!(rows[1].name, "Codex");
    assert_eq!(rows[1].total_tokens, 100);
    assert_eq!(rows[2].name, "Pi");
    assert_eq!(rows[2].total_tokens, 50);
}

#[test]
fn application_analytics_builds_trend_matrix_and_efficiency_metrics() {
    let mut codex_day_one = rec(
        "2026-08-01T10:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/a",
        "codex-session",
        100,
    );
    codex_day_one.input_tokens = 80;
    codex_day_one.cache_read_tokens = 20;
    codex_day_one.reasoning_tokens = 10;

    let mut codex_day_two = rec(
        "2026-08-02T10:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/a",
        "codex-session",
        50,
    );
    codex_day_two.input_tokens = 40;
    codex_day_two.cache_read_tokens = 10;
    codex_day_two.reasoning_tokens = 5;

    let mut claude_project_a = rec(
        "2026-08-01T11:00:00Z",
        Source::Claude,
        "claude-sonnet-5",
        "anthropic",
        "/proj/a",
        "claude-a",
        200,
    );
    claude_project_a.input_tokens = 100;
    claude_project_a.cache_read_tokens = 100;
    claude_project_a.reasoning_tokens = 20;

    let mut claude_project_b = rec(
        "2026-08-02T11:00:00Z",
        Source::Claude,
        "claude-sonnet-5",
        "anthropic",
        "/proj/b",
        "claude-b",
        100,
    );
    claude_project_b.input_tokens = 0;

    let records = vec![
        codex_day_one,
        codex_day_two,
        claude_project_a,
        claude_project_b,
    ];
    let analytics = aggregate::application_analytics(&records, &Filter::default(), "day");

    assert_eq!(analytics.summary.total_tokens, 450);
    assert_eq!(analytics.summary.session_count, 3);
    assert_eq!(analytics.summary.average_session_tokens, Some(150.0));
    assert!((analytics.summary.cache_hit_rate.unwrap() - 130.0 / 350.0).abs() < 1e-9);
    assert!((analytics.summary.reasoning_share.unwrap() - 35.0 / 450.0).abs() < 1e-9);

    assert_eq!(analytics.by_application.len(), 2);
    assert_eq!(analytics.by_application[0].application, "Claude Code");
    assert_eq!(analytics.by_application[0].metrics.total_tokens, 300);
    assert_eq!(analytics.by_application[0].metrics.session_count, 2);
    assert_eq!(
        analytics.by_application[0].metrics.average_session_tokens,
        Some(150.0)
    );
    assert_eq!(
        analytics.by_application[0].metrics.cache_hit_rate,
        Some(0.5)
    );
    assert!(
        (analytics.by_application[0].metrics.reasoning_share.unwrap() - 1.0 / 15.0).abs() < 1e-9
    );
    assert_eq!(analytics.by_application[1].source, "codex");
    assert_eq!(
        analytics.by_application[1].metrics.cache_hit_rate,
        Some(0.2)
    );

    assert_eq!(analytics.trend.len(), 2);
    assert_eq!(analytics.trend[0].bucket, "2026-08-01");
    assert_eq!(analytics.trend[0].total_tokens, 300);
    assert_eq!(analytics.trend[0].values["codex"], 100);
    assert_eq!(analytics.trend[0].values["claude"], 200);
    assert_eq!(analytics.trend[1].total_tokens, 150);

    assert_eq!(analytics.projects.len(), 2);
    assert_eq!(analytics.projects[0].project, "/proj/a");
    assert_eq!(analytics.projects[0].total_tokens, 350);
    assert_eq!(analytics.projects[0].values["codex"], 150);
    assert_eq!(analytics.projects[0].values["claude"], 200);
    assert_eq!(analytics.projects[1].project, "/proj/b");

    let filtered = aggregate::application_analytics(
        &records,
        &Filter {
            projects: vec!["/proj/b".into()],
            ..Filter::default()
        },
        "month",
    );
    assert_eq!(filtered.summary.total_tokens, 100);
    assert_eq!(filtered.by_application.len(), 1);
    assert_eq!(filtered.by_application[0].application, "Claude Code");
    assert_eq!(filtered.trend[0].bucket, "2026-08");
    assert_eq!(filtered.projects.len(), 1);
}

#[test]
fn application_efficiency_returns_none_when_ratio_denominators_are_zero() {
    let records = vec![rec(
        "2026-08-01T10:00:00Z",
        Source::Factory,
        "",
        "anthropic",
        "",
        "droid-session",
        0,
    )];
    let analytics = aggregate::application_analytics(&records, &Filter::default(), "day");

    assert_eq!(analytics.summary.cache_hit_rate, None);
    assert_eq!(analytics.summary.reasoning_share, None);
    assert_eq!(analytics.summary.average_session_tokens, Some(0.0));
    assert_eq!(analytics.projects[0].project, "（未标注）");
}

#[test]
fn application_efficiency_does_not_treat_missing_cache_as_zero_percent() {
    let mut record = rec(
        "2026-08-01T10:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/a",
        "no-cache",
        100,
    );
    record.input_tokens = 100;
    record.cache_read_tokens = 0;
    record.cache_creation_tokens = 0;
    let analytics = aggregate::application_analytics(&[record], &Filter::default(), "day");
    assert_eq!(analytics.summary.cache_hit_rate, None);
    assert_eq!(analytics.by_application[0].metrics.cache_hit_rate, None);
}

#[test]
fn factory_adapter_root_settings_have_empty_project() {
    let records = factory::parse_factory_settings(
        &fixture("factory.settings.json"),
        "/Users/zhangyanhua/.factory/sessions/9ab2ca7b-bd30-495b-9434-07892ee0e5e6.settings.json",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].project, "");
    assert_eq!(
        records[0].session_id,
        "9ab2ca7b-bd30-495b-9434-07892ee0e5e6"
    );
}

#[test]
fn cursor_code_volume_stays_outside_usage_records() {
    let commits = parse_cursor_commits(&[CursorCommitRow {
        commit_hash: "abc".into(),
        branch: "main".into(),
        scored_at_ms: 1_771_411_050_440,
        lines_added: 156,
        composer_lines_added: 32,
        human_lines_added: 0,
        ai_percentage: Some(100.0),
        ..Default::default()
    }]);
    let summary = summarize_code_volume(&commits);
    assert_eq!(summary.commit_count, 1);
    assert_eq!(summary.lines_added, 156);
    assert_eq!(summary.composer_lines_added, 32);
    assert!((summary.ai_percentage.unwrap() - 20.51282051282051).abs() < 1e-9);
    assert_ne!(summary.ai_percentage.unwrap(), 100.0);

    let empty = summarize_code_volume(&[]);
    assert_eq!(empty.commit_count, 0);
    assert_eq!(empty.lines_added, 0);
    assert_eq!(empty.ai_percentage, None);

    let fallback = summarize_code_volume(&parse_cursor_commits(&[
        CursorCommitRow {
            commit_hash: "a".into(),
            branch: "main".into(),
            scored_at_ms: 1,
            ai_percentage: Some(40.0),
            ..Default::default()
        },
        CursorCommitRow {
            commit_hash: "b".into(),
            branch: "main".into(),
            scored_at_ms: 2,
            ai_percentage: Some(60.0),
            ..Default::default()
        },
    ]));
    assert_eq!(fallback.lines_added, 0);
    assert!((fallback.ai_percentage.unwrap() - 50.0).abs() < 1e-9);

    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &seed_records()).unwrap();
    let stored = store::load_all(&conn).unwrap();
    let dto = aggregate::overview(&stored, &Filter::default(), &PriceTable::default());
    assert_eq!(dto.total_tokens, 450);
    assert_eq!(stored.len(), 3);
}

#[test]
fn with_cost_roi_derives_cost_per_thousand_ai_lines() {
    let summary = summarize_code_volume(&parse_cursor_commits(&[CursorCommitRow {
        commit_hash: "abc".into(),
        branch: "main".into(),
        scored_at_ms: 1,
        lines_added: 4000,
        composer_lines_added: 2000,
        human_lines_added: 2000,
        ..Default::default()
    }]));

    let priced = with_cost_roi(summary.clone(), Some(30.0), false);
    assert_eq!(priced.total_cost, Some(30.0));
    assert!(!priced.cost_unpriced);
    // 2000 行 AI 代码花了 $30，即每千行 $15。
    assert!((priced.cost_per_thousand_ai_lines.unwrap() - 15.0).abs() < 1e-9);

    // 未配置任何单价时 cost 为 None，ROI 也应为 None，而不是被当成 0 处理。
    let unpriced = with_cost_roi(summary.clone(), None, true);
    assert_eq!(unpriced.cost_per_thousand_ai_lines, None);
    assert!(unpriced.cost_unpriced);

    // 没有任何 AI 生成行时分母为 0，即使有费用也不应该算出 ROI。
    let no_lines = summarize_code_volume(&[]);
    let no_lines_priced = with_cost_roi(no_lines, Some(10.0), false);
    assert_eq!(no_lines_priced.cost_per_thousand_ai_lines, None);
}

#[test]
fn load_code_volume_reads_sqlite_without_writing_usage() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    assert_eq!(cursor::load_code_volume(home).unwrap().commit_count, 0);
    assert_eq!(cursor::load_code_volume(home).unwrap().ai_percentage, None);

    let db_path = home.join(".cursor/ai-tracking/ai-code-tracking.db");
    std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
    let src = rusqlite::Connection::open(&db_path).unwrap();
    src.execute_batch(
        r#"
        CREATE TABLE scored_commits (
            commitHash TEXT,
            branchName TEXT,
            scoredAt INTEGER,
            commitMessage TEXT,
            linesAdded INTEGER,
            linesDeleted INTEGER,
            composerLinesAdded INTEGER,
            composerLinesDeleted INTEGER,
            humanLinesAdded INTEGER,
            humanLinesDeleted INTEGER,
            tabLinesAdded INTEGER,
            tabLinesDeleted INTEGER,
            v2AiPercentage TEXT
        );
        INSERT INTO scored_commits VALUES
            ('abc', 'main', 1771411050440, 'feat', 156, 20, 32, 4, 0, 0, 10, 1, '100'),
            ('skip', 'main', 1771411050441, '', NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL);
        "#,
    )
    .unwrap();
    drop(src);

    let conn = store::open_memory().unwrap();
    let report = ingest::ingest_all(&conn, home).unwrap();
    assert_eq!(report.records_written, 0);
    assert!(store::load_all(&conn).unwrap().is_empty());

    let volume = cursor::load_code_volume(home).unwrap();
    assert_eq!(volume.commit_count, 1);
    assert_eq!(volume.lines_added, 156);
    assert_eq!(volume.lines_deleted, 20);
    assert_eq!(volume.net_lines, 136);
    assert_eq!(volume.composer_lines_added, 32);
    assert_eq!(volume.tab_lines_added, 10);
    assert_eq!(volume.commits.len(), 1);
    assert_eq!(volume.by_branch.len(), 1);
    assert_eq!(volume.by_branch[0].name, "main");
    assert!((volume.ai_percentage.unwrap() - 20.51282051282051).abs() < 1e-9);
}

fn parse_default_hermes() -> (tempfile::TempDir, Vec<UsageRecord>) {
    let dir = tempfile::tempdir().unwrap();
    let db = write_default_hermes_home(dir.path());
    let records = hermes::parse(&db, db.parent().unwrap()).unwrap();
    (dir, records)
}

fn hermes_row<'a>(records: &'a [UsageRecord], session_id: &str, model: &str) -> &'a UsageRecord {
    records
        .iter()
        .find(|record| record.session_id == session_id && record.model == model)
        .unwrap_or_else(|| panic!("missing {session_id}/{model}"))
}

#[test]
fn hermes_adapter_maps_session_model_usage_row_to_record() {
    let (_dir, records) = parse_default_hermes();
    let row = hermes_row(&records, "sess-multi", "gpt-5.6");
    assert_eq!(row.source, Source::Hermes);
    assert_eq!(row.occurred_at, "2026-04-05T08:00:00+00:00");
    assert_eq!(row.model, "gpt-5.6");
    assert_eq!(row.provider, "custom");
    assert_eq!(row.project, "/Users/dev/app");
    assert_eq!(row.session_id, "sess-multi");
    assert!(
        row.source_file.ends_with(".hermes/state.db"),
        "{}",
        row.source_file
    );
    assert_eq!(row.input_tokens, 100);
    assert_eq!(row.output_tokens, 20);
    assert_eq!(row.cache_read_tokens, 10);
    assert_eq!(row.cache_creation_tokens, 5);
    assert_eq!(row.reasoning_tokens, 2);
    assert_eq!(row.total_tokens, 137);
}

#[test]
fn hermes_adapter_uses_actual_cost_when_cost_source_present() {
    let (_dir, records) = parse_default_hermes();
    let row = hermes_row(&records, "sess-multi", "gpt-5.6");
    assert!((row.native_cost.unwrap() - 0.0123).abs() < 1e-9);
}

#[test]
fn hermes_adapter_leaves_native_cost_none_when_cost_source_is_none() {
    let (_dir, records) = parse_default_hermes();
    let row = hermes_row(&records, "sess-multi", "claude-sonnet-5");
    assert_eq!(row.native_cost, None);
    assert_eq!(row.input_tokens, 50);
    assert_eq!(row.output_tokens, 10);
}

#[test]
fn hermes_adapter_splits_multi_model_session_into_multiple_records() {
    let (_dir, records) = parse_default_hermes();
    let models: Vec<&str> = records
        .iter()
        .filter(|record| record.session_id == "sess-multi")
        .map(|record| record.model.as_str())
        .collect();
    assert_eq!(models.len(), 2);
    assert!(models.contains(&"gpt-5.6"));
    assert!(models.contains(&"claude-sonnet-5"));
    assert_eq!(records.len(), 3);
}

#[test]
fn hermes_adapter_keeps_same_model_rows_split_by_billing_key() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_hermes_state_db(
        &dir.path().join(".hermes/state.db"),
        &[HermesSessionRow {
            id: "sess-same".into(),
            started_at: 1_775_376_000.0,
            cwd: "/Users/dev/app".into(),
            git_repo_root: String::new(),
        }],
        &[
            HermesModelUsageRow {
                session_id: "sess-same".into(),
                model: "gpt-5.6".into(),
                billing_provider: "custom".into(),
                billing_base_url: "https://example.test/v1".into(),
                billing_mode: String::new(),
                task: String::new(),
                input_tokens: 10,
                output_tokens: 2,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
                reasoning_tokens: 0,
                actual_cost_usd: 0.01,
                cost_source: Some("actual".into()),
            },
            HermesModelUsageRow {
                session_id: "sess-same".into(),
                model: "gpt-5.6".into(),
                billing_provider: "custom".into(),
                billing_base_url: "https://example.test/v1".into(),
                billing_mode: String::new(),
                task: "title_generation".into(),
                input_tokens: 3,
                output_tokens: 1,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
                reasoning_tokens: 0,
                actual_cost_usd: 0.0,
                cost_source: Some("none".into()),
            },
        ],
    );
    let records = hermes::parse(&db, db.parent().unwrap()).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(
        records
            .iter()
            .map(|record| record.input_tokens)
            .sum::<i64>(),
        13
    );
    assert_eq!(
        records
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        16
    );
}

#[test]
fn hermes_adapter_falls_back_to_git_repo_root_when_cwd_empty() {
    let (_dir, records) = parse_default_hermes();
    let row = hermes_row(&records, "sess-repo", "gpt-5.6");
    assert_eq!(row.project, "/Users/dev/other");
    assert_eq!(row.occurred_at, "2026-04-06T08:00:00+00:00");
}

#[test]
fn hermes_adapter_defaults_missing_columns_instead_of_failing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".hermes/state.db");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        r#"
        CREATE TABLE sessions (
            id TEXT PRIMARY KEY,
            started_at REAL NOT NULL
        );
        CREATE TABLE session_model_usage (
            session_id TEXT NOT NULL,
            model TEXT NOT NULL,
            input_tokens INTEGER NOT NULL DEFAULT 0,
            output_tokens INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (session_id, model)
        );
        INSERT INTO sessions (id, started_at) VALUES ('sess-old', 1775376000.0);
        INSERT INTO session_model_usage (session_id, model, input_tokens, output_tokens)
        VALUES ('sess-old', 'gpt-5.6', 40, 8);
        "#,
    )
    .unwrap();
    drop(db);

    let records = hermes::parse(&path, path.parent().unwrap()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].session_id, "sess-old");
    assert_eq!(records[0].model, "gpt-5.6");
    assert_eq!(records[0].occurred_at, "2026-04-05T08:00:00+00:00");
    assert_eq!(records[0].input_tokens, 40);
    assert_eq!(records[0].output_tokens, 8);
    assert_eq!(records[0].cache_read_tokens, 0);
    assert_eq!(records[0].cache_creation_tokens, 0);
    assert_eq!(records[0].reasoning_tokens, 0);
    assert_eq!(records[0].total_tokens, 48);
    assert_eq!(records[0].provider, "openai");
    assert_eq!(records[0].project, "");
    assert_eq!(records[0].native_cost, None);
}

#[test]
fn hermes_adapter_returns_empty_when_state_db_missing() {
    let dir = tempfile::tempdir().unwrap();
    let found = hermes::discover(&[dir.path().to_path_buf()]).unwrap();
    assert!(found.is_empty());
}

#[test]
fn hermes_adapter_readonly_parse_does_not_change_wal_sidecar() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_default_hermes_home(dir.path());
    let writer = rusqlite::Connection::open(&db).unwrap();
    writer.pragma_update(None, "journal_mode", "WAL").unwrap();
    writer
        .execute(
            "UPDATE sessions SET cwd = cwd || '' WHERE id = 'sess-multi'",
            [],
        )
        .unwrap();
    assert!(PathBuf::from(format!("{}-wal", db.to_string_lossy())).exists());
    let before = hermes::sidecar_fingerprint(&db, &[]);
    hermes::parse(&db, db.parent().unwrap()).unwrap();
    let after = hermes::sidecar_fingerprint(&db, &[]);
    assert_eq!(before, after);
}

#[test]
fn hermes_adapter_fingerprint_tracks_wal_but_not_shm() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_default_hermes_home(dir.path());
    let missing = hermes::sidecar_fingerprint(&db, &[]);

    std::fs::write(format!("{}-wal", db.to_string_lossy()), b"wal").unwrap();
    let with_wal = hermes::sidecar_fingerprint(&db, &[]);
    assert_ne!(with_wal, missing);

    std::fs::write(format!("{}-shm", db.to_string_lossy()), b"shm").unwrap();
    assert_eq!(
        hermes::sidecar_fingerprint(&db, &[]),
        with_wal,
        "只读打开就会刷新 -shm，它不能进指纹"
    );
}

fn agy_conversations(home: &std::path::Path) -> PathBuf {
    let conv = home.join("conversations");
    std::fs::create_dir_all(&conv).unwrap();
    conv
}

#[test]
fn agy_only_pb_dir_is_not_detected() {
    let dir = tempfile::tempdir().unwrap();
    let conv = agy_conversations(dir.path());
    std::fs::write(conv.join("legacy.pb"), b"encrypted-session").unwrap();
    assert!(
        !agy::detected(std::slice::from_ref(&conv)),
        "只有加密 .pb 时不得谎报已检测到"
    );
    assert!(
        agy::discover(std::slice::from_ref(&conv))
            .unwrap()
            .is_empty(),
        "发现阶段不得把 .pb 列入解析名单"
    );
}

#[test]
fn agy_db_dir_is_detected() {
    let dir = tempfile::tempdir().unwrap();
    let conv = agy_conversations(dir.path());
    std::fs::write(conv.join("legacy.pb"), b"encrypted-session").unwrap();
    std::fs::write(conv.join("session.db"), b"").unwrap();
    assert!(agy::detected(std::slice::from_ref(&conv)));
    let found = agy::discover(std::slice::from_ref(&conv)).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].file_name().and_then(|name| name.to_str()),
        Some("session.db")
    );
}

#[test]
fn agy_discover_excludes_pb_and_sqlite_sidecars() {
    let dir = tempfile::tempdir().unwrap();
    let conv = agy_conversations(dir.path());
    std::fs::write(conv.join("legacy.pb"), b"encrypted-session").unwrap();
    std::fs::write(conv.join("session.db"), b"").unwrap();
    std::fs::write(conv.join("session.db-wal"), b"wal").unwrap();
    std::fs::write(conv.join("session.db-shm"), b"shm").unwrap();
    let found = agy::discover(std::slice::from_ref(&conv)).unwrap();
    assert_eq!(found.len(), 1);
    assert!(found[0].file_name().unwrap() == "session.db");
}

fn parse_agy_db(
    name: &str,
    steps: &[&str],
    generations: &[&str],
) -> (tempfile::TempDir, Vec<UsageRecord>) {
    let dir = tempfile::tempdir().unwrap();
    let db = write_agy_conversation_db(&dir.path().join(name), steps, generations);
    let records = agy::parse(&db, dir.path()).unwrap();
    (dir, records)
}

fn parse_agy_db_with_trajectory(
    name: &str,
    steps: &[&str],
    generations: &[&str],
    trajectory: &str,
) -> (tempfile::TempDir, Vec<UsageRecord>) {
    let dir = tempfile::tempdir().unwrap();
    let db = write_agy_conversation_db_with_trajectory(
        &dir.path().join(name),
        steps,
        generations,
        Some(trajectory),
    );
    let records = agy::parse(&db, dir.path()).unwrap();
    (dir, records)
}

#[test]
fn agy_parse_returns_empty_for_unreadable_file() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("session.db");
    std::fs::write(&db, b"").unwrap();
    let records = agy::parse(&db, dir.path()).unwrap();
    assert!(records.is_empty());
}

#[test]
fn agy_adapter_maps_six_token_fields_and_output_equals_thinking_plus_response() {
    let (_dir, records) = parse_agy_db("sess-six.db", &[STEP_SIX_TUPLE], &[GEN_CLAUDE]);
    assert_eq!(records.len(), 1);
    let row = &records[0];
    assert_eq!(row.source, Source::Agy);
    assert_eq!(row.session_id, "sess-six");
    assert_eq!(row.model, "claude-sonnet-4-6");
    assert_eq!(row.provider, "anthropic");
    assert_eq!(row.project, "");
    assert_eq!(row.native_cost, None);
    assert_eq!(row.occurred_at, "2026-04-05T08:00:00+00:00");
    assert_eq!(row.input_tokens, 100);
    assert_eq!(row.output_tokens, 50);
    assert_eq!(row.cache_read_tokens, 20);
    assert_eq!(row.cache_creation_tokens, 7);
    assert_eq!(row.reasoning_tokens, 30);
    const RESPONSE: i64 = 20;
    assert_eq!(row.output_tokens, row.reasoning_tokens + RESPONSE);
    assert_eq!(
        row.input_tokens, 100,
        "必须用 step 服务端值，不能吃 gen_metadata 里的客户端估算 9999"
    );
}

#[test]
fn agy_adapter_total_tokens_excludes_reasoning() {
    let (_dir, records) = parse_agy_db("sess-total.db", &[STEP_SIX_TUPLE], &[GEN_CLAUDE]);
    let row = &records[0];
    let expected =
        row.input_tokens + row.output_tokens + row.cache_read_tokens + row.cache_creation_tokens;
    assert_eq!(row.total_tokens, expected);
    assert_eq!(row.total_tokens, 177);
    assert_ne!(
        row.total_tokens,
        expected + row.reasoning_tokens,
        "total 再加 reasoning 就是静默双计"
    );
}

#[test]
fn agy_adapter_keeps_max_output_for_duplicate_request_id() {
    let (_dir, records) =
        parse_agy_db("sess-dup.db", &[STEP_DUP_LOW, STEP_DUP_HIGH], &[GEN_CLAUDE]);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].output_tokens, 50);
    assert_eq!(records[0].input_tokens, 80);
    assert_eq!(records[0].cache_read_tokens, 12);
    assert_eq!(records[0].cache_creation_tokens, 3);
}

#[test]
fn agy_adapter_keeps_both_rows_when_request_ids_differ() {
    let (_dir, records) = parse_agy_db("sess-two.db", &[STEP_SIX_TUPLE, STEP_REQ_B], &[GEN_CLAUDE]);
    assert_eq!(records.len(), 2);
    let a = records
        .iter()
        .find(|row| row.input_tokens == 100)
        .expect("req-a");
    let b = records
        .iter()
        .find(|row| row.input_tokens == 5)
        .expect("req-b");
    assert_eq!(a.output_tokens, 50);
    assert_eq!(b.output_tokens, 8);
    assert_eq!(a.model, "claude-sonnet-4-6");
    assert_eq!(b.model, "");
}

#[test]
fn agy_adapter_leaves_model_empty_when_generation_name_missing() {
    let (_dir, records) = parse_agy_db("sess-anon.db", &[STEP_SIX_TUPLE], &[GEN_NO_MODEL]);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].model, "");
}

#[test]
fn agy_adapter_preserves_effort_suffix() {
    let (_dir, records) = parse_agy_db("sess-high.db", &[STEP_SIX_TUPLE], &[GEN_HIGH]);
    assert_eq!(records[0].model, "gemini-3.8-flash-high");
}

#[test]
fn agy_adapter_skips_malformed_rows_without_failing_the_db() {
    let (_dir, records) = parse_agy_db(
        "sess-mix.db",
        &[
            STEP_TRUNCATED,
            STEP_MISSING_PATH,
            STEP_WRONG_WIRE,
            STEP_MISSING_FIELDS,
            STEP_SIX_TUPLE,
        ],
        &[GEN_CLAUDE],
    );
    assert_eq!(records.len(), 3);
    assert!(records
        .iter()
        .any(|row| row.input_tokens == 100 && row.output_tokens == 50));
    assert!(records
        .iter()
        .any(|row| row.input_tokens == 0 && row.output_tokens == 50));
    assert!(records
        .iter()
        .any(|row| row.input_tokens == 0 && row.output_tokens == 9));
}

#[test]
fn agy_adapter_project_is_last_segment_of_workspace_uri() {
    let (_dir, records) = parse_agy_db_with_trajectory(
        "sess-proj.db",
        &[STEP_SIX_TUPLE],
        &[GEN_CLAUDE],
        TRAJECTORY_URI_AI_WITH_REMOTE,
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].project, "AI");
    assert_eq!(records[0].input_tokens, 100);
}

#[test]
fn agy_adapter_project_ignores_git_remote_and_does_not_lowercase() {
    let (_dir, records) = parse_agy_db_with_trajectory(
        "sess-remote.db",
        &[STEP_SIX_TUPLE],
        &[GEN_CLAUDE],
        TRAJECTORY_URI_AI_WITH_REMOTE,
    );
    assert_eq!(records[0].project, "AI");
    assert_ne!(
        records[0].project, "mabiao",
        "不得取 decoy git remote 的仓库名"
    );
    assert_ne!(records[0].project, "ai", "不得把 URI 最后一段小写化");
}

#[test]
fn agy_adapter_project_keeps_uri_segment_when_path_missing() {
    let (_dir, records) = parse_agy_db_with_trajectory(
        "sess-missing.db",
        &[STEP_SIX_TUPLE],
        &[GEN_CLAUDE],
        TRAJECTORY_URI_AI_WITH_REMOTE,
    );
    assert_eq!(
        records[0].project, "AI",
        "路径不存在时必须原样保留 URI 最后一段"
    );
}

#[test]
fn agy_adapter_project_strips_windows_file_uri_leading_slash() {
    let (_dir, records) = parse_agy_db_with_trajectory(
        "sess-win.db",
        &[STEP_SIX_TUPLE],
        &[GEN_CLAUDE],
        TRAJECTORY_URI_WINDOWS_AI,
    );
    assert_eq!(records[0].project, "AI");
}

#[test]
fn agy_adapter_project_uses_canonical_last_component_when_path_exists() {
    let root = tempfile::tempdir().unwrap();
    let on_disk = root.path().join("AI");
    std::fs::create_dir(&on_disk).unwrap();
    let canonical = std::fs::canonicalize(&on_disk).unwrap();
    let expected = canonical
        .file_name()
        .and_then(|name| name.to_str())
        .expect("canonical last component");
    assert_eq!(expected, "AI");

    let uri = format!("file://{}", on_disk.display());
    let hex = trajectory_workspace_hex(&uri, None);
    let db = write_agy_conversation_db_with_trajectory(
        &root.path().join("sess-canon.db"),
        &[STEP_SIX_TUPLE],
        &[GEN_CLAUDE],
        Some(&hex),
    );
    let records = agy::parse(&db, root.path()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].project, expected);
}

/// Linux 大小写敏感，无法直接演示 case-fold；用符号链接让 URI 最后一段
/// 与 canonicalize 后的磁盘名不同，锁住「成功时取规范路径最后一段」。
#[cfg(unix)]
#[test]
fn agy_adapter_project_prefers_canonical_name_over_uri_segment() {
    let root = tempfile::tempdir().unwrap();
    let on_disk = root.path().join("AI");
    std::fs::create_dir(&on_disk).unwrap();
    let alias = root.path().join("uri-alias");
    std::os::unix::fs::symlink(&on_disk, &alias).unwrap();
    let canonical = std::fs::canonicalize(&alias).unwrap();
    let expected = canonical
        .file_name()
        .and_then(|name| name.to_str())
        .expect("canonical last component");
    assert_eq!(expected, "AI");
    assert_ne!(
        alias.file_name().and_then(|name| name.to_str()),
        Some(expected)
    );

    let uri = format!("file://{}", alias.display());
    let hex = trajectory_workspace_hex(&uri, None);
    let db = write_agy_conversation_db_with_trajectory(
        &root.path().join("sess-alias.db"),
        &[STEP_SIX_TUPLE],
        &[GEN_CLAUDE],
        Some(&hex),
    );
    let records = agy::parse(&db, root.path()).unwrap();
    assert_eq!(records[0].project, expected);
    assert_ne!(records[0].project, "uri-alias");
}

#[test]
fn agy_adapter_empty_workspace_uri_leaves_project_empty() {
    let (_dir, records) = parse_agy_db_with_trajectory(
        "sess-empty-uri.db",
        &[STEP_SIX_TUPLE],
        &[GEN_CLAUDE],
        TRAJECTORY_EMPTY_URI,
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].project, "");
    assert_eq!(records[0].input_tokens, 100);
}

#[test]
fn agy_adapter_malformed_trajectory_skips_project_but_parses_usage() {
    let (_dir, records) = parse_agy_db_with_trajectory(
        "sess-bad-traj.db",
        &[STEP_SIX_TUPLE],
        &[GEN_CLAUDE],
        TRAJECTORY_MALFORMED,
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].project, "");
    assert_eq!(records[0].input_tokens, 100);
    assert_eq!(records[0].output_tokens, 50);
}

#[test]
fn agy_adapter_fingerprint_tracks_wal_but_not_shm() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_agy_conversation_db(
        &dir.path().join("sess.db"),
        &[STEP_SIX_TUPLE],
        &[GEN_CLAUDE],
    );
    let missing = agy::sidecar_fingerprint(&db, &[]);
    assert_eq!(missing, "missing");

    std::fs::write(format!("{}-wal", db.to_string_lossy()), b"wal").unwrap();
    let with_wal = agy::sidecar_fingerprint(&db, &[]);
    assert_ne!(with_wal, missing);

    std::fs::write(format!("{}-shm", db.to_string_lossy()), b"shm").unwrap();
    assert_eq!(
        agy::sidecar_fingerprint(&db, &[]),
        with_wal,
        "只读打开就会刷新 -shm，它不能进指纹"
    );
}

#[test]
fn agy_adapter_readonly_parse_follows_uncheckpointed_wal() {
    // 写连接设 journal_mode=WAL，插入第一轮后保持不关，再插入第二轮。
    // 关最后一条写连接会 checkpoint，-wal 被收进主库，测不到「跟随 WAL」。
    // `file:…?mode=ro` 必须看到第二轮；`immutable=1` 跳过 WAL，第二轮静默失踪。
    let dir = tempfile::tempdir().unwrap();
    let db = write_agy_conversation_db(
        &dir.path().join("sess-wal.db"),
        &[STEP_SIX_TUPLE],
        &[GEN_CLAUDE],
    );
    let writer = rusqlite::Connection::open(&db).unwrap();
    writer.pragma_update(None, "journal_mode", "WAL").unwrap();
    writer
        .execute(
            "INSERT INTO steps (idx, metadata) VALUES (?1, ?2)",
            rusqlite::params![1i64, decode_hex(STEP_REQ_B)],
        )
        .unwrap();
    assert!(
        PathBuf::from(format!("{}-wal", db.to_string_lossy())).exists(),
        "第二轮必须还停在 -wal 里"
    );

    let records = agy::parse(&db, dir.path()).unwrap();
    assert_eq!(
        records.len(),
        2,
        "mode=ro 必须看到 WAL 里尚未 checkpoint 的 req-b"
    );
    assert!(records.iter().any(|row| row.input_tokens == 100));
    assert!(records.iter().any(|row| row.input_tokens == 5));

    let immutable = rusqlite::Connection::open_with_flags(
        crate::source_sqlite::sqlite_file_uri(&db, "immutable=1"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    )
    .unwrap();
    let checkpointed: i64 = immutable
        .query_row("SELECT COUNT(*) FROM steps", [], |row| row.get(0))
        .unwrap();
    assert_eq!(
        checkpointed, 1,
        "immutable=1 跳过 WAL，只能看到写入 WAL 之前的一行"
    );
}

#[test]
fn agy_adapter_readonly_parse_does_not_change_wal_sidecar() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_agy_conversation_db(
        &dir.path().join("sess-ro.db"),
        &[STEP_SIX_TUPLE],
        &[GEN_CLAUDE],
    );
    let writer = rusqlite::Connection::open(&db).unwrap();
    writer.pragma_update(None, "journal_mode", "WAL").unwrap();
    writer
        .execute("UPDATE steps SET idx = idx WHERE idx = 0", [])
        .unwrap();
    assert!(PathBuf::from(format!("{}-wal", db.to_string_lossy())).exists());
    let before = agy::sidecar_fingerprint(&db, &[]);
    agy::parse(&db, dir.path()).unwrap();
    let after = agy::sidecar_fingerprint(&db, &[]);
    assert_eq!(before, after);
}

#[test]
fn agy_parse_returns_empty_for_wrong_schema() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("other.db");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch("CREATE TABLE message (id INTEGER);")
        .unwrap();
    drop(conn);
    let records = agy::parse(&db, dir.path()).unwrap();
    assert!(records.is_empty());
}

#[test]
fn agy_parse_returns_empty_when_generation_cannot_decode() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("junk-gen.db");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch(
        r#"
        CREATE TABLE steps (idx INTEGER PRIMARY KEY, metadata BLOB);
        CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB);
        "#,
    )
    .unwrap();
    conn.execute(
        "INSERT INTO gen_metadata (idx, data) VALUES (0, ?1)",
        rusqlite::params![b"\x00\x01\xff".to_vec()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO steps (idx, metadata) VALUES (0, ?1)",
        rusqlite::params![decode_hex(STEP_SIX_TUPLE)],
    )
    .unwrap();
    drop(conn);
    let records = agy::parse(&db, dir.path()).unwrap();
    assert!(
        records.is_empty(),
        "解不出生成元数据时视为非 agy 数据，不得产出消耗记录"
    );
}

#[test]
fn alma_adapter_strips_provider_prefix_and_subtracts_cache() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chat_threads.db");
    write_alma_full_db(&path);
    let records = alma::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 3);
    assert!(records.iter().all(|r| r.source == Source::Alma));
    assert!(records
        .iter()
        .all(|r| !matches!(r.session_id.as_str(), "thC" | "thD" | "thE" | "thF")));

    let astra = records.iter().find(|r| r.model == "gpt-6-astra").unwrap();
    assert_eq!(astra.provider, "plugin");
    assert_eq!(astra.project, "/work/alma");
    assert_eq!(astra.session_id, "thA");
    assert_eq!(astra.input_tokens, 400);
    assert_eq!(astra.output_tokens, 50);
    assert_eq!(astra.cache_read_tokens, 600);
    assert_eq!(astra.cache_creation_tokens, 0);
    assert_eq!(astra.total_tokens, 1050);

    let opus = records
        .iter()
        .find(|r| r.model == "claude-opus-5-5")
        .unwrap();
    assert_eq!(opus.provider, "claude-subscription");
    assert_eq!(opus.input_tokens, 100);
    assert_eq!(opus.output_tokens, 20);
    assert_eq!(opus.cache_read_tokens, 100);
    assert_eq!(opus.cache_creation_tokens, 300);
    assert_eq!(opus.total_tokens, 520);

    let aux = records.iter().find(|r| r.session_id == "thB").unwrap();
    assert_eq!(aux.model, "gemini-3.1-flash-lite-preview");
    assert_eq!(aux.input_tokens, 30);
    assert_eq!(aux.output_tokens, 5);
    assert_eq!(aux.total_tokens, 35);
}

#[test]
fn alma_model_strips_provider_and_plugin_prefix() {
    assert_eq!(
        alma::alma_model("plugin:openai-codex-auth:openai-codex:gpt-5.4", "plugin"),
        "gpt-5.4"
    );
    assert_eq!(
        alma::alma_model("claude-subscription:claude-opus-4-6", "claude-subscription"),
        "claude-opus-4-6"
    );
    assert_eq!(
        alma::alma_model(
            "muqbtywmwhw85ee22l:anthropic/claude-opus-5-5",
            "muqbtywmwhw85ee22l"
        ),
        "anthropic/claude-opus-5-5"
    );
    assert_eq!(
        alma::alma_model("gemini:gemini-3.1-pro-preview", ""),
        "gemini-3.1-pro-preview"
    );
    assert_eq!(alma::alma_model("ollama:qwen3:8b", "ollama"), "qwen3:8b");
    assert_eq!(alma::alma_model("gemini-2.5-pro", ""), "gemini-2.5-pro");
}

#[test]
fn trae_adapter_reuses_codex_rollout_tokens_under_trae_source() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rollout-trae-sess-1.jsonl");
    std::fs::write(&path, fixture("trae.jsonl")).unwrap();
    let records = trae::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| record.source == Source::Trae));
    assert_eq!(records[0].session_id, "trae-sess-1");
    assert_eq!(records[0].project, "/work/trae");
    assert_eq!(records[0].model, "gpt-5.1-codex");
    assert_eq!(
        records
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        19113
    );
}

#[test]
fn amp_adapter_reads_ledger_and_joins_cache_from_to_message_id() {
    let records = amp::parse_thread(
        &fixture("amp.thread.json"),
        "/home/dev/.local/share/amp/threads/T-amp-1.json",
    );
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Amp);
    assert_eq!(records[0].session_id, "T-amp-1");
    assert_eq!(records[0].project, "/work/amp");
    assert_eq!(records[0].model, "claude-haiku-4-5-20251001");
    assert_eq!(records[0].input_tokens, 100);
    assert_eq!(records[0].output_tokens, 50);
    assert_eq!(records[0].cache_creation_tokens, 500);
    assert_eq!(records[0].cache_read_tokens, 200);
    assert_eq!(records[0].total_tokens, 850);
    assert_eq!(records[0].native_cost, None);
    assert_eq!(records[1].model, "gpt-5");
    assert_eq!(records[1].input_tokens, 10);
    assert_eq!(records[1].output_tokens, 5);
    assert_eq!(records[1].total_tokens, 15);
    let summed: i64 = records.iter().map(|record| record.total_tokens).sum();
    assert_eq!(summed, 865);
    assert_ne!(
        summed,
        100 + 50 + 500 + 200 + 10 + 5 + 500 + 200,
        "ledger tokens.input 已不含 cache，不能再把 cache 加进 input"
    );
}

#[test]
fn amp_adapter_falls_back_to_message_usage_when_ledger_is_absent() {
    let content = r#"{
      "id": "T-thread-a",
      "env": {"initial": {"trees": [{"uri": "file:///work/amp-msg"}]}},
      "messages": [
        {"role": "user", "content": "hi"},
        {"role": "assistant", "usage": {
          "model": "claude-haiku-4-5-20251001",
          "inputTokens": 10,
          "outputTokens": 178,
          "cacheCreationInputTokens": 986,
          "cacheReadInputTokens": 11372,
          "credits": 9.9,
          "timestamp": "2026-01-19T11:42:10.652Z"
        }}
      ]
    }"#;
    let records = amp::parse_thread(content, "/tmp/T-thread-a.json");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].session_id, "T-thread-a");
    assert_eq!(records[0].project, "/work/amp-msg");
    assert_eq!(records[0].input_tokens, 10);
    assert_eq!(records[0].output_tokens, 178);
    assert_eq!(records[0].cache_creation_tokens, 986);
    assert_eq!(records[0].cache_read_tokens, 11372);
    assert_eq!(records[0].total_tokens, 12546);
    assert_eq!(records[0].native_cost, None, "Amp credits 不是美元");
}

#[test]
fn amp_adapter_empty_ledger_object_falls_back_to_messages() {
    let content = r#"{
      "id": "T-thread-a",
      "usageLedger": {},
      "messages": [
        {"role": "assistant", "usage": {
          "model": "claude-haiku-4-5-20251001",
          "inputTokens": 10,
          "outputTokens": 178,
          "timestamp": "2026-01-19T11:42:10.652Z"
        }}
      ]
    }"#;
    let records = amp::parse_thread(content, "/tmp/T-thread-a.json");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].input_tokens, 10);
    assert_eq!(records[0].output_tokens, 178);
}

#[test]
fn amp_adapter_empty_ledger_events_falls_back_to_messages() {
    let content = r#"{
      "id": "T-thread-a",
      "usageLedger": {"events": []},
      "messages": [
        {"role": "assistant", "usage": {
          "model": "claude-haiku-4-5-20251001",
          "inputTokens": 10,
          "outputTokens": 178,
          "timestamp": "2026-01-19T11:42:10.652Z"
        }}
      ]
    }"#;
    let records = amp::parse_thread(content, "/tmp/T-thread-a.json");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].input_tokens, 10);
    assert_eq!(records[0].output_tokens, 178);
}

#[test]
fn amp_adapter_ledger_takes_precedence_and_skips_missing_model() {
    let content = r#"{
      "id": "thread-a",
      "usageLedger": {"events": [
        {"id": "event-a", "timestamp": "2026-01-02T00:00:00.000Z", "model": "gpt-5", "tokens": {"input": 1, "output": 2}},
        {"id": "event-skip", "timestamp": "2026-01-02T00:00:01.000Z", "tokens": {"input": 9, "output": 9}}
      ]},
      "messages": [
        {"role": "assistant", "usage": {
          "model": "claude-haiku-4-5-20251001",
          "inputTokens": 99,
          "outputTokens": 99,
          "timestamp": "2026-01-19T11:42:10.652Z"
        }}
      ]
    }"#;
    let records = amp::parse_thread(content, "/tmp/thread-a.json");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].model, "gpt-5");
    assert_eq!(records[0].input_tokens, 1);
    assert_eq!(records[0].output_tokens, 2);
}

#[test]
fn amp_adapter_puts_undifferentiated_total_into_output() {
    let content = r#"{
      "id": "thread-a",
      "usageLedger": {"events": [
        {"id": "event-a", "timestamp": "2026-01-02T00:00:00.000Z", "model": "gpt-5", "tokens": {"total": 345}}
      ]}
    }"#;
    let records = amp::parse_thread(content, "/tmp/thread-a.json");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].output_tokens, 345);
    assert_eq!(records[0].input_tokens, 0);
    assert_eq!(records[0].total_tokens, 345);
}

#[test]
fn zed_adapter_reads_request_tokens_and_cumulative_remainder() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_zed_threads_db(&dir.path().join("threads.db"));
    let records = zed::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| record.source == Source::Zed));
    assert!(records
        .iter()
        .all(|record| record.session_id == ZED_THREAD_ID));
    assert_eq!(records[0].project, "/work/zed");
    assert_eq!(records[0].model, "claude-sonnet-4");
    assert_eq!(records[0].provider, "anthropic");
    assert_eq!(records[0].input_tokens, 100);
    assert_eq!(records[0].output_tokens, 50);
    assert_eq!(records[0].cache_creation_tokens, 200);
    assert_eq!(records[0].cache_read_tokens, 400);
    assert_eq!(records[0].total_tokens, 750);
    assert_eq!(records[1].input_tokens, 50);
    assert_eq!(records[1].output_tokens, 20);
    assert_eq!(records[1].cache_creation_tokens, 0);
    assert_eq!(records[1].cache_read_tokens, 0);
    assert_eq!(records[1].total_tokens, 70);
    assert_eq!(
        records
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        ZED_TOKENS
    );
    assert!(records.iter().all(|record| record.native_cost.is_none()));
}

#[test]
fn zed_adapter_skips_child_threads_with_parent_id() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_zed_threads_db(&dir.path().join("threads.db"));
    let db = rusqlite::Connection::open(&path).unwrap();
    let child = serde_json::json!({
        "title": "child",
        "messages": [],
        "request_token_usage": {
            "um-child": {
                "input_tokens": 999,
                "output_tokens": 9,
                "cache_creation_input_tokens": 0,
                "cache_read_input_tokens": 0
            }
        },
        "model": {"model": "claude-sonnet-4", "provider": "anthropic"}
    });
    let packed = zstd::encode_all(child.to_string().as_bytes(), 0).unwrap();
    db.execute(
        r#"
        INSERT INTO threads (id, summary, updated_at, created_at, data_type, data, parent_id)
        VALUES ('thread-child', 'child', '2026-10-17T11:00:00Z', '2026-10-17T11:00:00Z', 'zstd', ?1, ?2)
        "#,
        rusqlite::params![packed, ZED_THREAD_ID],
    )
    .unwrap();
    drop(db);
    let records = zed::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 2);
    assert!(records
        .iter()
        .all(|record| record.session_id == ZED_THREAD_ID));
    assert!(!records.iter().any(|record| record.input_tokens == 999));
}

#[test]
fn zed_adapter_uses_per_message_timestamp_when_present() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("threads.db");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        r#"
        CREATE TABLE threads (
            id TEXT PRIMARY KEY,
            summary TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            data_type TEXT NOT NULL,
            data BLOB NOT NULL,
            parent_id TEXT,
            created_at TEXT
        );
        "#,
    )
    .unwrap();
    let json = serde_json::json!({
        "title": "timed",
        "messages": [{
            "User": {
                "id": "um-1",
                "created_at": "2026-10-17T07:00:00Z",
                "content": [{"Text": "hi"}]
            }
        }],
        "request_token_usage": {
            "um-1": {
                "input_tokens": 10,
                "output_tokens": 4,
                "cache_creation_input_tokens": 0,
                "cache_read_input_tokens": 0
            }
        },
        "model": {"model": "claude-sonnet-4", "provider": "anthropic"}
    });
    db.execute(
        r#"
        INSERT INTO threads (id, summary, updated_at, created_at, data_type, data, parent_id)
        VALUES ('thread-timed', 'timed', '2026-10-17T08:05:00Z', '2026-10-17T07:00:00Z', 'json', ?1, NULL)
        "#,
        rusqlite::params![json.to_string().as_bytes()],
    )
    .unwrap();
    drop(db);
    let records = zed::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].occurred_at, "2026-10-17T07:00:00+00:00");
    assert_ne!(records[0].occurred_at, "2026-10-17T08:05:00+00:00");
}

#[test]
fn aider_adapter_reads_message_send_and_skips_redacted_models() {
    let records = aider::parse_aider_analytics(
        &fixture_lines(&fixture("aider-analytics.jsonl")),
        "/home/dev/.aider/analytics.jsonl",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::Aider);
    assert_eq!(records[0].model, "gemini/gemini-2.5-pro");
    assert_eq!(records[0].provider, "gemini");
    assert_eq!(
        records[0].session_id,
        "c42c4e6b-f054-44d7-ae1f-6726cc41da88"
    );
    assert_eq!(records[0].input_tokens, 200);
    assert_eq!(records[0].output_tokens, 50);
    assert_eq!(records[0].total_tokens, 250);
    assert_eq!(records[0].native_cost, Some(0.012));
}

#[test]
fn goose_adapter_reads_session_tokens_and_skips_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_goose_sessions_db(&dir.path().join("sessions.db"));
    let records = goose::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::Goose);
    assert_eq!(records[0].session_id, "20261017_1");
    assert_eq!(records[0].project, "/work/goose");
    assert_eq!(records[0].model, "claude-sonnet-4-20250514");
    assert_eq!(records[0].provider, "anthropic");
    assert_eq!(records[0].input_tokens, 1000);
    assert_eq!(records[0].output_tokens, 200);
    assert_eq!(records[0].total_tokens, 1200);
}

#[test]
fn cherry_adapter_reads_usage_and_skips_missing_model() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_cherry_studio_db(&dir.path().join("cherrystudio.sqlite"));
    let records = cherry::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| record.source == Source::Cherry));
    assert_eq!(records[0].session_id, "msg-a");
    assert_eq!(records[0].project, "/work/cherry");
    assert_eq!(records[0].model, "claude-sonnet-4");
    assert_eq!(records[0].provider, "anthropic");
    assert_eq!(records[0].input_tokens, 100);
    assert_eq!(records[0].output_tokens, 50);
    assert_eq!(records[0].cache_read_tokens, 200);
    assert_eq!(records[0].cache_creation_tokens, 40);
    assert_eq!(records[0].reasoning_tokens, 10);
    assert_eq!(records[0].native_cost, Some(0.02));
    assert_eq!(records[1].model, "gpt-4.1");
    assert_eq!(records[1].input_tokens, 20);
    assert_eq!(records[1].output_tokens, 10);
    assert_eq!(records[1].native_cost, None);
    assert_eq!(
        records
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        CHERRY_TOKENS
    );
}

#[test]
fn openclaw_adapter_reads_turns_and_skips_mirror_and_zero() {
    let records = openclaw::parse_openclaw_jsonl(
        &fixture_lines(&fixture("openclaw.jsonl")),
        "/home/dev/.openclaw/agents/main/sessions/sess-openclaw-1.jsonl",
    );
    assert_eq!(records.len(), 2);
    assert!(records
        .iter()
        .all(|record| record.source == Source::OpenClaw));
    assert_eq!(records[0].session_id, "sess-openclaw-1");
    assert_eq!(records[0].project, "/work/openclaw");
    assert_eq!(records[0].model, "claude-sonnet-4");
    assert_eq!(records[0].provider, "anthropic");
    assert_eq!(records[0].input_tokens, 80);
    assert_eq!(records[0].output_tokens, 20);
    assert_eq!(records[0].cache_read_tokens, 40);
    assert_eq!(records[0].cache_creation_tokens, 10);
    assert_eq!(records[0].reasoning_tokens, 5);
    assert_eq!(records[0].native_cost, Some(0.02));
    assert_eq!(records[1].input_tokens, 30);
    assert_eq!(records[1].output_tokens, 10);
    assert_eq!(
        records
            .iter()
            .map(|record| record.total_tokens)
            .sum::<i64>(),
        195
    );
}

#[test]
fn openclaw_discover_counts_reset_archives_and_skips_checkpoints() {
    let dir = tempfile::tempdir().unwrap();
    let sessions = dir.path().join("main/sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let live = sessions.join("sess-openclaw-1.jsonl");
    let reset = sessions.join("old.jsonl.reset.2026-01-01T00-00-00.000Z");
    let deleted = sessions.join("gone.jsonl.deleted.2026-01-01T00-00-00.000Z");
    let bak = sessions.join("sess-openclaw-1.jsonl.bak.2026-01-01T00-00-00.000Z");
    let checkpoint =
        sessions.join("sess-openclaw-1.checkpoint.11111111-1111-4111-8111-111111111111.jsonl");
    let trajectory = sessions.join("sess-openclaw-1.trajectory.jsonl");
    std::fs::write(&live, fixture("openclaw.jsonl")).unwrap();
    std::fs::write(&reset, fixture("openclaw.jsonl")).unwrap();
    std::fs::write(&deleted, fixture("openclaw.jsonl")).unwrap();
    std::fs::write(&bak, fixture("openclaw.jsonl")).unwrap();
    std::fs::write(&checkpoint, fixture("openclaw.jsonl")).unwrap();
    std::fs::write(&trajectory, fixture("openclaw.jsonl")).unwrap();

    let found = openclaw::discover(&[dir.path().to_path_buf()]).unwrap();
    assert_eq!(found.len(), 3);
    assert!(found.contains(&live));
    assert!(found.contains(&reset));
    assert!(found.contains(&deleted));
    assert!(!found.contains(&bak));
    assert!(!found.contains(&checkpoint));
    assert!(!found.contains(&trajectory));
}

#[test]
fn openclaw_parse_skips_reset_archive_when_live_sibling_exists() {
    let dir = tempfile::tempdir().unwrap();
    let sessions = dir.path().join("main/sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let live = sessions.join("sess-openclaw-1.jsonl");
    let reset = sessions.join("sess-openclaw-1.jsonl.reset.2026-01-01T00-00-00.000Z");
    std::fs::write(&live, fixture("openclaw.jsonl")).unwrap();
    std::fs::write(&reset, fixture("openclaw.jsonl")).unwrap();

    let found = openclaw::discover(&[dir.path().to_path_buf()]).unwrap();
    assert!(found.contains(&live));
    assert!(
        found.contains(&reset),
        "归档仍须被发现，才能把已入库的叠算记录解析成空"
    );

    let live_records = openclaw::parse(&live, dir.path()).unwrap();
    let archive_records = openclaw::parse(&reset, dir.path()).unwrap();
    assert_eq!(live_records.len(), 2);
    assert!(
        archive_records.is_empty(),
        "live 还在时同 stem 归档不得再计一遍"
    );
    assert_eq!(openclaw::sidecar_fingerprint(&reset, &[]), "live-sibling");
    assert_eq!(openclaw::sidecar_fingerprint(&live, &[]), "");

    std::fs::remove_file(&live).unwrap();
    let orphan = openclaw::parse(&reset, dir.path()).unwrap();
    assert_eq!(orphan.len(), 2, "没有 live 时归档仍计历史");
}

#[test]
fn openclaw_parse_reads_jsonl_zst() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sess-openclaw-1.jsonl.zst");
    let compressed = zstd::encode_all(fixture("openclaw.jsonl").as_bytes(), 0).unwrap();
    std::fs::write(&path, compressed).unwrap();
    let records = openclaw::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].session_id, "sess-openclaw-1");
    assert_eq!(records[0].input_tokens, 80);
}

#[test]
fn codebuddy_ide_adapter_reads_latest_stats_snapshot_and_ignores_credits() {
    let dir = tempfile::tempdir().unwrap();
    write_codebuddy_ide_home(dir.path());
    let conversation = dir
        .path()
        .join(".config/CodeBuddyExtension/Data/acct/CodeBuddyIDE/ws/history/sess-ide-1/conv-ide-1");
    let records = codebuddy_ide::parse(&conversation, dir.path()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::CodeBuddyIde);
    assert_eq!(records[0].session_id, "conv-ide-1");
    assert_eq!(records[0].project, "/work/cb-ide");
    assert_eq!(records[0].model, "deepseek-v4-flash");
    assert_eq!(records[0].input_tokens, 200);
    assert_eq!(records[0].output_tokens, 30);
    assert_eq!(records[0].cache_read_tokens, 50);
    assert_eq!(records[0].cache_creation_tokens, 0);
    assert_eq!(records[0].reasoning_tokens, 10);
    assert_eq!(records[0].total_tokens, 290);
    // lastStep* 是本轮增量，statsSnapshot 是会话累计；不能把两者加总。
    assert_ne!(
        records[0].total_tokens,
        250 + 30 + 50 + 200 + 30 + 50 + 10,
        "must not sum lastStep onto statsSnapshot"
    );
}

#[test]
fn warp_adapter_reads_model_token_totals_and_skips_empty_models() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_warp_sqlite(&dir.path().join("warp.sqlite"));
    let records = warp::parse(&path, dir.path()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::Warp);
    assert_eq!(
        records[0].session_id,
        "545ac14f-66fc-41c6-baa3-b0c114c00607"
    );
    assert_eq!(records[0].model, "claude-4-5-sonnet");
    assert_eq!(records[0].provider, "warp");
    assert_eq!(records[0].input_tokens, 250);
    assert_eq!(records[0].output_tokens, 0);
    assert_eq!(records[0].total_tokens, 250);
    assert!(
        records[0].native_cost.is_none(),
        "Warp credits_spent 不是美元，不得写入 native_cost"
    );
}

#[test]
fn windsurf_adapter_aggregates_acp_usage_update_and_splits_cache() {
    let records = windsurf::parse_windsurf_ndjson(
        &fixture_lines(&fixture("windsurf-acp.ndjson")),
        "/home/dev/.config/Devin/User/acp-events/sess-windsurf-1.ndjson",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::Windsurf);
    assert_eq!(records[0].session_id, "sess-windsurf-1");
    assert_eq!(records[0].model, "claude-sonnet-4-5");
    assert_eq!(records[0].provider, "cognition");
    assert_eq!(records[0].input_tokens, 320);
    assert_eq!(records[0].output_tokens, 50);
    assert_eq!(records[0].cache_read_tokens, 80);
    assert_eq!(records[0].cache_creation_tokens, 20);
    assert_eq!(records[0].total_tokens, 470);
    assert_eq!(records[0].native_cost, None);
    // outputTokens 逐步相加：20 + 30 = 50，不是最后一次 30。
    assert_ne!(
        records[0].output_tokens, 30,
        "must not treat outputTokens as a running total"
    );
    // inputTokens 是累计（含 cache read），不能把两轮快照加总。
    assert_ne!(
        records[0].input_tokens,
        300 + 400,
        "must not sum cumulative inputTokens across usage_update"
    );
    assert_eq!(
        records[0].output_tokens,
        20 + 30,
        "outputTokens is additive"
    );
}

#[test]
fn windsurf_adapter_uses_last_non_adaptive_model_and_params_update_envelope() {
    let records = windsurf::parse_windsurf_ndjson(
        &fixture_lines(&fixture("windsurf-acp-multimodel.ndjson")),
        "/home/dev/.config/Devin/User/acp-events/sess-windsurf-2.ndjson",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].model, "gpt-5");
    assert_eq!(records[0].input_tokens, 320);
    assert_eq!(records[0].output_tokens, 60);
    assert_eq!(records[0].cache_read_tokens, 80);
    assert_eq!(records[0].cache_creation_tokens, 20);
    assert_eq!(records[0].total_tokens, 480);
}

#[test]
fn codebuddy_ide_adapter_skips_conversation_without_model() {
    let dir = tempfile::tempdir().unwrap();
    let messages = dir.path().join("history/sess/conv-no-model/messages");
    std::fs::create_dir_all(&messages).unwrap();
    std::fs::write(
        messages.join("msg-0.json"),
        r#"{"role":"assistant","createdAt":"2026-07-01T06:58:36.818Z","message":"{}","extra":"{\"statsSnapshot\":{\"cacheMissTokens\":10,\"lastOutputTokens\":2}}"}"#,
    )
    .unwrap();
    let records = codebuddy_ide::parse(messages.parent().unwrap(), dir.path()).unwrap();
    assert!(records.is_empty());
}

#[test]
fn codebuddy_ide_adapter_falls_back_to_earlier_model_id() {
    let dir = tempfile::tempdir().unwrap();
    let messages = dir.path().join("history/sess/conv-fallback/messages");
    std::fs::create_dir_all(&messages).unwrap();
    std::fs::write(
        messages.join("msg-0.json"),
        r#"{"role":"assistant","createdAt":"2026-07-01T06:58:00.000Z","message":"{}","extra":"{\"modelId\":\"deepseek-v4-flash\"}"}"#,
    )
    .unwrap();
    std::fs::write(
        messages.join("msg-1.json"),
        r#"{"role":"assistant","createdAt":"2026-07-01T06:58:36.818Z","message":"{}","extra":"{\"statsSnapshot\":{\"cacheMissTokens\":200,\"lastOutputTokens\":30,\"cachedInputTokens\":50}}"}"#,
    )
    .unwrap();
    let records = codebuddy_ide::parse(messages.parent().unwrap(), dir.path()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].model, "deepseek-v4-flash");
    assert_eq!(records[0].input_tokens, 200);
    assert_eq!(records[0].output_tokens, 30);
}

#[test]
fn codebuddy_ide_adapter_skips_a_single_bad_message_file() {
    let dir = tempfile::tempdir().unwrap();
    let messages = dir.path().join("history/sess/conv-bad/messages");
    std::fs::create_dir_all(&messages).unwrap();
    std::fs::write(messages.join("msg-0.json"), "{not-json").unwrap();
    std::fs::write(
        messages.join("msg-1.json"),
        r#"{"role":"assistant","createdAt":"2026-07-01T06:58:36.818Z","message":"{}","extra":"{\"modelId\":\"deepseek-v4-flash\",\"statsSnapshot\":{\"cacheMissTokens\":10,\"lastOutputTokens\":2}}"}"#,
    )
    .unwrap();
    let records = codebuddy_ide::parse(messages.parent().unwrap(), dir.path()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].model, "deepseek-v4-flash");
    assert_eq!(records[0].input_tokens, 10);
}

#[test]
fn crush_adapter_reads_root_session_tokens_and_skips_children() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let path = write_default_crush_home(home);
    let registry = home.join(".local/share/crush");
    let records = crush::parse(&path, &registry).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::Crush);
    assert_eq!(records[0].session_id, "sess-crush-1");
    assert_eq!(
        records[0].project,
        home.join("work/crush-demo").to_string_lossy().as_ref()
    );
    assert_eq!(records[0].model, "claude-sonnet-4-20250514");
    assert_eq!(records[0].provider, "anthropic");
    assert_eq!(records[0].input_tokens, 200);
    assert_eq!(records[0].output_tokens, 50);
    assert_eq!(records[0].total_tokens, 250);
    assert_eq!(records[0].native_cost, Some(0.012));
}

#[test]
fn crush_discover_reads_crush_db_when_override_is_data_dir() {
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path().join("project/.crush");
    std::fs::create_dir_all(&data_dir).unwrap();
    let db = data_dir.join("crush.db");
    std::fs::write(&db, []).unwrap();
    let found = crush::discover(std::slice::from_ref(&data_dir)).unwrap();
    assert_eq!(found, vec![db]);
}

#[test]
fn crush_ingest_does_not_double_count_registry_and_data_dir() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_default_crush_home(home);
    let conn = store::open_memory().unwrap();
    let report =
        ingest::ingest_all_with_overrides(&conn, home, &ingest::PathOverrides::new()).unwrap();
    let crush = report
        .sources
        .iter()
        .find(|entry| entry.source == Source::Crush.as_str())
        .unwrap();
    assert_eq!(crush.files_seen, 1);
    assert_eq!(crush.files_parsed, 1);
    assert_eq!(crush.records_written, 1);
}

#[test]
fn windsurf_adapter_skips_adaptive_and_empty_model() {
    let adaptive = windsurf::parse_windsurf_ndjson(
        &fixture_lines(
            r#"{"notification":{"sessionUpdate":"usage_update","_meta":{"cognition.ai/inputTokens":10,"cognition.ai/outputTokens":2,"cognition.ai/model":"adaptive"}}}"#,
        ),
        "/tmp/sess-adaptive.ndjson",
    );
    assert!(adaptive.is_empty());

    let empty = windsurf::parse_windsurf_ndjson(
        &fixture_lines(
            r#"{"notification":{"sessionUpdate":"usage_update","_meta":{"cognition.ai/inputTokens":10,"cognition.ai/outputTokens":2}}}"#,
        ),
        "/tmp/sess-no-model.ndjson",
    );
    assert!(empty.is_empty());
}

#[test]
fn hermes_discovers_named_profiles_and_resolves_profile_home() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_default_hermes_home(home);
    let profile = home.join(".hermes/profiles/work/state.db");
    write_hermes_state_db(
        &profile,
        &[HermesSessionRow {
            id: "sess-profile".into(),
            started_at: 1_775_376_000.0,
            cwd: "/work/profile".into(),
            git_repo_root: "/work/profile".into(),
        }],
        &[HermesModelUsageRow {
            session_id: "sess-profile".into(),
            model: "gpt-5.6".into(),
            billing_provider: "custom".into(),
            billing_base_url: String::new(),
            billing_mode: String::new(),
            task: String::new(),
            input_tokens: 7,
            output_tokens: 1,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            reasoning_tokens: 0,
            actual_cost_usd: 0.0,
            cost_source: None,
        }],
    );

    let dirs = crate::scan_paths::ScanEnv::new(home).usage_scan_dirs(Source::Hermes);
    assert!(dirs.contains(&home.join(".hermes")));
    assert!(dirs.contains(&home.join(".hermes/profiles/work")));

    let found = hermes::discover(&dirs).unwrap();
    assert_eq!(found.len(), 2);
    assert!(found
        .iter()
        .any(|path| path == &home.join(".hermes/state.db")));
    assert!(found.iter().any(|path| path == &profile));

    let resolved = crate::scan_paths::ScanEnv::new(home)
        .with_env_override("HERMES_HOME", vec![home.join(".hermes/profiles/work")])
        .usage_scan_dirs(Source::Hermes);
    assert!(resolved.contains(&home.join(".hermes")));
    assert!(resolved.contains(&home.join(".hermes/profiles/work")));

    let records = hermes::parse(&profile, home).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].session_id, "sess-profile");
    assert_eq!(records[0].project, "/work/profile");
    assert_eq!(records[0].input_tokens, 7);
}

#[test]
fn codex_discovers_zst_when_plain_jsonl_absent() {
    let dir = tempfile::tempdir().unwrap();
    let sessions = dir.path().join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let body = fixture("codex.jsonl");
    let packed = zstd::encode_all(body.as_bytes(), 0).unwrap();
    let zst = sessions.join("rollout-2026-01-01T00-00-00-abc.jsonl.zst");
    std::fs::write(&zst, packed).unwrap();

    let found = crate::adapters::codex::discover(std::slice::from_ref(&sessions)).unwrap();
    assert_eq!(found, vec![zst.clone()]);

    let records = crate::adapters::codex::parse(&zst, &sessions).unwrap();
    let plain = crate::adapters::codex::parse_codex_jsonl(
        &fixture_lines(&body),
        zst.to_string_lossy().as_ref(),
    );
    assert_eq!(records, plain);
}

#[test]
fn codex_skips_zst_when_plain_jsonl_exists() {
    let dir = tempfile::tempdir().unwrap();
    let sessions = dir.path().join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let body = fixture("codex.jsonl");
    let plain = sessions.join("rollout-2026-01-01T00-00-00-abc.jsonl");
    let zst = sessions.join("rollout-2026-01-01T00-00-00-abc.jsonl.zst");
    std::fs::write(&plain, &body).unwrap();
    std::fs::write(&zst, zstd::encode_all(body.as_bytes(), 0).unwrap()).unwrap();

    let found = crate::adapters::codex::discover(&[sessions]).unwrap();
    assert_eq!(found, vec![plain]);
}

#[test]
fn kimi_discover_returns_wire_jsonl_under_sessions_and_ignores_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let inside = root.join("sessions/hash/sess-1/wire.jsonl");
    let outside = root.join("wire.jsonl");
    let nested_outside = root.join("backup/sessions/hash/sess-2/wire.jsonl");
    let other = root.join("sessions/hash/sess-1/other.jsonl");
    for path in [&inside, &outside, &nested_outside, &other] {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "{}\n").unwrap();
    }

    let found = crate::adapters::kimi::discover(std::slice::from_ref(&root.to_path_buf())).unwrap();
    assert_eq!(found, vec![inside]);
}

#[test]
fn factory_empty_model_falls_back_to_droid() {
    let records = factory::parse_factory_settings(
        r#"{"tokenUsage":{"inputTokens":1,"outputTokens":2,"cacheReadTokens":0,"cacheCreationTokens":0,"thinkingTokens":0}}"#,
        "/tmp/.factory/sessions/sess.settings.json",
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].model, "droid");
    assert_eq!(records[0].session_id, "sess");
}

#[test]
fn factory_strips_custom_slot_without_settings_lookup() {
    let records = factory::parse_factory_settings(
        r#"{"model":"custom:Kimi-K2-[Groq]-0","tokenUsage":{"inputTokens":1,"outputTokens":2,"cacheReadTokens":0,"cacheCreationTokens":0,"thinkingTokens":0}}"#,
        "/tmp/.factory/sessions/sess.settings.json",
    );
    assert_eq!(records[0].model, "Kimi-K2");
}

#[test]
fn factory_resolves_custom_model_and_merges_subagent() {
    let dir = tempfile::tempdir().unwrap();
    let factory_home = dir.path().join(".factory");
    let sessions = factory_home.join("sessions/-workspace-project");
    std::fs::create_dir_all(&sessions).unwrap();
    std::fs::write(
        factory_home.join("settings.json"),
        r#"{"customModels":[{"id":"custom:Kimi-K2-[Groq]-0","model":"moonshotai/Kimi-K2"}]}"#,
    )
    .unwrap();
    let settings = sessions.join("child.settings.json");
    std::fs::write(
        &settings,
        r#"{"model":"custom:Kimi-K2-[Groq]-0","providerLock":"custom","tokenUsage":{"inputTokens":4,"outputTokens":8,"cacheReadTokens":1,"cacheCreationTokens":2,"thinkingTokens":0}}"#,
    )
    .unwrap();
    std::fs::write(
        sessions.join("child.jsonl"),
        r#"{"type":"session_start","id":"child","callingSessionId":"parent-id"}
"#,
    )
    .unwrap();

    let records = factory::parse(&settings, &sessions).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].model, "moonshotai/Kimi-K2");
    assert_eq!(records[0].session_id, "parent-id");
    assert_eq!(records[0].input_tokens, 4);
    assert_eq!(records[0].output_tokens, 8);
    assert_eq!(records[0].project, "/workspace/project");
}

#[test]
fn factory_cumulative_uses_last_jsonl_timestamp() {
    let dir = tempfile::tempdir().unwrap();
    let sessions = dir.path().join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let settings = sessions.join("sess.settings.json");
    std::fs::write(
        &settings,
        r#"{"model":"claude-sonnet-4","providerLock":"anthropic","providerLockTimestamp":"2026-08-23T00:00:03Z","tokenUsage":{"inputTokens":20,"outputTokens":7,"cacheCreationTokens":3,"cacheReadTokens":5,"thinkingTokens":2}}"#,
    )
    .unwrap();
    std::fs::write(
        sessions.join("sess.jsonl"),
        concat!(
            r#"{"role":"user","timestamp":"2026-08-22T23:00:00Z","content":[{"type":"text","text":"hi"}]}"#,
            "\n",
            r#"{"type":"assistant","timestamp":"2026-08-23T00:00:02Z","message":{"role":"assistant","model":"claude-sonnet-4","content":[{"type":"text","text":"ok"}]}}"#,
            "\n",
        ),
    )
    .unwrap();

    let records = factory::parse(&settings, &sessions).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].occurred_at, "2026-08-23T00:00:02Z");
    assert_eq!(records[0].input_tokens, 20);
    assert_eq!(records[0].output_tokens, 7);
    assert_eq!(records[0].cache_creation_tokens, 3);
    assert_eq!(records[0].cache_read_tokens, 5);
    assert_eq!(records[0].reasoning_tokens, 2);
    assert_eq!(records[0].total_tokens, 37);
}

#[test]
fn factory_emits_per_turn_usage_from_jsonl_when_present() {
    let dir = tempfile::tempdir().unwrap();
    let sessions = dir.path().join("sessions/-workspace-project");
    std::fs::create_dir_all(&sessions).unwrap();
    let settings = sessions.join("sess.settings.json");
    std::fs::write(
        &settings,
        r#"{"model":"claude-sonnet-4","providerLock":"anthropic","providerLockTimestamp":"2026-08-23T00:00:09Z","tokenUsage":{"inputTokens":30,"outputTokens":12,"cacheCreationTokens":4,"cacheReadTokens":6,"thinkingTokens":3}}"#,
    )
    .unwrap();
    std::fs::write(
        sessions.join("sess.jsonl"),
        concat!(
            r#"{"type":"session_start","id":"sess","callingSessionId":"parent-id"}"#,
            "\n",
            r#"{"type":"assistant","timestamp":"2026-08-23T00:00:01Z","message":{"role":"assistant","model":"claude-sonnet-4"},"tokenUsage":{"inputTokens":10,"outputTokens":4,"cacheCreationTokens":1,"cacheReadTokens":2,"thinkingTokens":1}}"#,
            "\n",
            r#"{"type":"assistant","timestamp":"2026-08-23T00:00:05Z","usage":{"inputTokens":20,"outputTokens":8,"cacheCreationTokens":3,"cacheReadTokens":4,"thinkingTokens":2}}"#,
            "\n",
        ),
    )
    .unwrap();

    let records = factory::parse(&settings, &sessions).unwrap();
    assert_eq!(
        records.len(),
        2,
        "per-turn usage must replace the session cumulative"
    );
    assert_eq!(records[0].occurred_at, "2026-08-23T00:00:01Z");
    assert_eq!(records[0].session_id, "parent-id");
    assert_eq!(records[0].model, "claude-sonnet-4");
    assert_eq!(records[0].provider, "anthropic");
    assert_eq!(records[0].project, "/workspace/project");
    assert_eq!(records[0].input_tokens, 10);
    assert_eq!(records[0].output_tokens, 4);
    assert_eq!(records[0].cache_creation_tokens, 1);
    assert_eq!(records[0].cache_read_tokens, 2);
    assert_eq!(records[0].reasoning_tokens, 1);
    assert_eq!(records[0].total_tokens, 18);
    assert_eq!(records[1].occurred_at, "2026-08-23T00:00:05Z");
    assert_eq!(records[1].input_tokens, 20);
    assert_eq!(records[1].output_tokens, 8);
    assert_eq!(records[1].total_tokens, 37);
    let summed: i64 = records.iter().map(|r| r.total_tokens).sum();
    assert_eq!(summed, 55);
    assert_ne!(summed, 55 + 55, "must not also emit settings tokenUsage");
}

#[test]
fn factory_sidecar_fingerprint_tracks_jsonl_sibling() {
    let dir = tempfile::tempdir().unwrap();
    let sessions = dir.path().join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let settings = sessions.join("sess.settings.json");
    std::fs::write(&settings, "{}").unwrap();

    let missing = factory::sidecar_fingerprint(&settings, &[]);
    std::fs::write(sessions.join("sess.jsonl"), "{\"role\":\"user\"}\n").unwrap();
    let present = factory::sidecar_fingerprint(&settings, &[]);
    assert_eq!(missing, "missing");
    assert_ne!(present, missing);
    assert_ne!(present, "missing");
}

fn write_roo_task(home: &std::path::Path, id: &str) -> PathBuf {
    let dir = home
        .join(".config/Code/User/globalStorage/rooveterinaryinc.roo-cline/tasks")
        .join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("ui_messages.json"),
        fixture("roo.ui_messages.json"),
    )
    .unwrap();
    std::fs::write(
        dir.join("api_conversation_history.json"),
        fixture("roo.api_conversation_history.json"),
    )
    .unwrap();
    std::fs::write(
        dir.join("history_item.json"),
        fixture("roo.history_item.json"),
    )
    .unwrap();
    dir.join("ui_messages.json")
}

#[test]
fn roo_adapter_subtracts_cache_from_tokens_in_and_pairs_models() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_roo_task(dir.path(), "task-roo-1");
    let records = roo::parse(&path, path.parent().unwrap()).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Roo);
    assert_eq!(records[0].model, "anthropic/claude-sonnet-4");
    assert_eq!(records[0].provider, "anthropic");
    assert_eq!(records[0].project, "/work/roo");
    assert_eq!(records[0].session_id, "task-roo-1");
    assert_eq!(records[0].input_tokens, 1000);
    assert_eq!(records[0].output_tokens, 80);
    assert_eq!(records[0].cache_read_tokens, 400);
    assert_eq!(records[0].cache_creation_tokens, 100);
    assert_eq!(records[0].total_tokens, 1580);
    assert_eq!(records[0].native_cost, Some(0.012));
    assert_eq!(records[1].model, "openai/gpt-4.1");
    assert_eq!(records[1].provider, "openai");
    assert_eq!(records[1].input_tokens, 200);
    assert_eq!(records[1].output_tokens, 40);
    assert_eq!(records[1].cache_read_tokens, 0);
    assert_eq!(records[1].total_tokens, 240);
    assert_eq!(records[1].native_cost, Some(0.003));
    let summed: i64 = records.iter().map(|r| r.total_tokens).sum();
    assert_eq!(summed, 1820);
    // tokensIn 本身已含 cache；若不拆出，再叠加 cache 口径会变成 2320。
    assert_ne!(
        summed,
        1500 + 80 + 400 + 100 + 200 + 40,
        "must not keep cache inside input"
    );
}

#[test]
fn roo_adapter_skips_api_req_without_timestamp() {
    let dir = tempfile::tempdir().unwrap();
    let task = dir
        .path()
        .join(".config/Code/User/globalStorage/rooveterinaryinc.roo-cline/tasks/task-no-ts");
    std::fs::create_dir_all(&task).unwrap();
    std::fs::write(
        task.join("ui_messages.json"),
        r#"[
          {"say":"api_req_started","text":"{\"tokensIn\":90,\"tokensOut\":10,\"cost\":0.01,\"apiProtocol\":\"anthropic\"}"},
          {"ts":0,"say":"api_req_started","text":"{\"tokensIn\":80,\"tokensOut\":8,\"cost\":0.01,\"apiProtocol\":\"anthropic\"}"},
          {"ts":1760000001000,"say":"api_req_started","text":"{\"tokensIn\":70,\"tokensOut\":7,\"cost\":0.01,\"apiProtocol\":\"anthropic\"}"}
        ]"#,
    )
    .unwrap();
    std::fs::write(
        task.join("api_conversation_history.json"),
        fixture("roo.api_conversation_history.json"),
    )
    .unwrap();
    std::fs::write(
        task.join("history_item.json"),
        fixture("roo.history_item.json"),
    )
    .unwrap();
    let records = roo::parse(&task.join("ui_messages.json"), task.parent().unwrap()).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].input_tokens, 70);
    assert_eq!(records[0].output_tokens, 7);
    assert!(!records[0].occurred_at.is_empty());
}

#[test]
fn roo_scan_dirs_cover_vscode_family_and_env_override() {
    let home = std::path::Path::new("/home/example");
    let dirs = crate::scan_paths::ScanEnv::new(home).usage_scan_dirs(Source::Roo);
    assert!(dirs
        .contains(&home.join(".config/Code/User/globalStorage/rooveterinaryinc.roo-cline/tasks")));
    assert!(dirs.contains(&home.join(
        "Library/Application Support/Cursor/User/globalStorage/rooveterinaryinc.roo-cline/tasks"
    )));
    assert!(dirs.contains(
        &home.join(".vscode-server/data/User/globalStorage/rooveterinaryinc.roo-cline/tasks")
    ));
    let env = crate::scan_paths::ScanEnv::new(home)
        .with_env_override("ROO_TASKS_DIR", vec![PathBuf::from("/custom/roo-tasks")]);
    assert_eq!(
        env.usage_scan_dirs(Source::Roo),
        vec![PathBuf::from("/custom/roo-tasks")]
    );
}

fn write_kilo_task(home: &std::path::Path, id: &str) -> PathBuf {
    let dir = home
        .join(".config/Code/User/globalStorage/kilocode.kilo-code/tasks")
        .join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("ui_messages.json"),
        fixture("kilo.ui_messages.json"),
    )
    .unwrap();
    std::fs::write(
        dir.join("api_conversation_history.json"),
        fixture("kilo.api_conversation_history.json"),
    )
    .unwrap();
    std::fs::write(
        dir.join("history_item.json"),
        fixture("kilo.history_item.json"),
    )
    .unwrap();
    dir.join("ui_messages.json")
}

#[test]
fn kilo_adapter_subtracts_cache_skips_usage_missing_and_pairs_models() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_kilo_task(dir.path(), "task-kilo-1");
    let records = kilo::parse(&path, path.parent().unwrap()).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].source, Source::Kilo);
    assert_eq!(records[0].model, "anthropic/claude-sonnet-4");
    assert_eq!(records[0].provider, "anthropic");
    assert_eq!(records[0].project, "/work/kilo");
    assert_eq!(records[0].session_id, "task-kilo-1");
    assert_eq!(records[0].input_tokens, 1000);
    assert_eq!(records[0].output_tokens, 80);
    assert_eq!(records[0].cache_read_tokens, 400);
    assert_eq!(records[0].cache_creation_tokens, 100);
    assert_eq!(records[0].total_tokens, 1580);
    assert_eq!(records[0].native_cost, Some(0.012));
    assert_eq!(records[1].model, "openai/gpt-4.1");
    assert_eq!(records[1].provider, "OpenAI");
    assert_eq!(records[1].input_tokens, 200);
    assert_eq!(records[1].output_tokens, 40);
    assert_eq!(records[1].cache_read_tokens, 0);
    assert_eq!(records[1].total_tokens, 240);
    assert_eq!(records[1].native_cost, Some(0.003));
    let summed: i64 = records.iter().map(|r| r.total_tokens).sum();
    assert_eq!(summed, 1820);
    assert_ne!(
        summed,
        1500 + 80 + 400 + 100 + 200 + 40,
        "must not keep cache inside input"
    );
}

#[test]
fn kilo_scan_dirs_cover_vscode_family_and_env_override() {
    let home = std::path::Path::new("/home/example");
    let dirs = crate::scan_paths::ScanEnv::new(home).usage_scan_dirs(Source::Kilo);
    assert!(dirs.contains(&home.join(".config/Code/User/globalStorage/kilocode.kilo-code/tasks")));
    assert!(dirs
        .contains(&home.join(
            "Library/Application Support/Cursor/User/globalStorage/kilocode.kilo-code/tasks"
        )));
    assert!(dirs
        .contains(&home.join(".vscode-server/data/User/globalStorage/kilocode.kilo-code/tasks")));
    let env = crate::scan_paths::ScanEnv::new(home)
        .with_env_override("KILO_TASKS_DIR", vec![PathBuf::from("/custom/kilo-tasks")]);
    assert_eq!(
        env.usage_scan_dirs(Source::Kilo),
        vec![PathBuf::from("/custom/kilo-tasks")]
    );
}

#[test]
fn roo_sidecar_fingerprint_changes_when_history_is_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_roo_task(dir.path(), "task-roo-fp");
    let before = roo::sidecar_fingerprint(&path, &[]);
    assert!(!before.is_empty());
    std::fs::write(
        path.parent().unwrap().join("api_conversation_history.json"),
        fixture("roo.api_conversation_history.json").replace("claude-sonnet-4", "claude-opus-4"),
    )
    .unwrap();
    let after = roo::sidecar_fingerprint(&path, &[]);
    assert_ne!(before, after);
}

#[test]
fn kilo_sidecar_fingerprint_changes_when_history_is_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_kilo_task(dir.path(), "task-kilo-fp");
    let before = kilo::sidecar_fingerprint(&path, &[]);
    assert!(!before.is_empty());
    std::fs::write(
        path.parent().unwrap().join("api_conversation_history.json"),
        fixture("kilo.api_conversation_history.json").replace("claude-sonnet-4", "claude-opus-4"),
    )
    .unwrap();
    let after = kilo::sidecar_fingerprint(&path, &[]);
    assert_ne!(before, after);
}
