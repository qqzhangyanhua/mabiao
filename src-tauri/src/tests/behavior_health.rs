use rusqlite::params;

use crate::behavior_health::{
    build_active_duration_histogram, build_autonomy_histogram, build_message_histogram,
    build_tool_trend_weeks, classify_tool_category, score_source_context_health,
    SourceHealthInputs,
};
use crate::billing_window::parse_occurred_at;
use crate::domain::{
    BehaviorPortraitDto, BehaviorToolCategory as Cat, ContextHealthTag as Tag,
    ConversationContextInjectionStatus, ConversationContextItem, ConversationContextKind,
    ConversationContextLayer, ConversationContextLoadMode, Filter, LeanStartMethod, PriceEntry,
    PriceOrigin, PriceTable, Source,
};
use crate::query;
use crate::store;
use crate::test_support::rec;

#[test]
fn tool_categories_cover_all_nine_buckets() {
    assert_eq!(classify_tool_category("Read"), Cat::Read);
    assert_eq!(classify_tool_category("read_file"), Cat::Read);
    assert_eq!(classify_tool_category("Edit"), Cat::Write);
    assert_eq!(classify_tool_category("apply_patch"), Cat::Write);
    assert_eq!(classify_tool_category("Grep"), Cat::Search);
    assert_eq!(classify_tool_category("codebase_search"), Cat::Search);
    assert_eq!(classify_tool_category("Bash"), Cat::Shell);
    assert_eq!(classify_tool_category("exec_command"), Cat::Shell);
    assert_eq!(classify_tool_category("WebFetch"), Cat::Web);
    assert_eq!(classify_tool_category("search_web"), Cat::Web);
    assert_eq!(classify_tool_category("Task"), Cat::Agent);
    assert_eq!(classify_tool_category("spawn_agent"), Cat::Agent);
    assert_eq!(classify_tool_category("TodoWrite"), Cat::Plan);
    assert_eq!(classify_tool_category("Skill"), Cat::Plan);
    assert_eq!(classify_tool_category("mcp__github__search_code"), Cat::Mcp);
    assert_eq!(classify_tool_category("docs__lookup"), Cat::Mcp);
    assert_eq!(classify_tool_category("custom_weird_op"), Cat::Other);
}

#[test]
fn histograms_build_six_bins_with_mode_peak_and_median() {
    let msgs = build_message_histogram(&[2, 8, 10, 14, 25, 130]);
    assert_eq!(msgs.bins.len(), 6);
    assert_eq!(msgs.sample_count, 6);
    assert_eq!(msgs.bins[0].count, 1);
    assert_eq!(msgs.bins[1].count, 3);
    assert!(msgs.bins[1].is_mode);
    assert!(!msgs.bins[0].is_mode);
    assert_eq!(msgs.bins[5].count, 1);
    assert_eq!(msgs.median, Some(12.0));

    let active = build_active_duration_histogram(&[0.5, 3.0, 7.0, 12.0, 45.0, 75.0]);
    assert_eq!(active.bins.len(), 6);
    assert_eq!(active.sample_count, 6);
    assert_eq!(active.bins[2].count, 2);
    assert!(active.bins[2].is_mode);

    let autonomy = build_autonomy_histogram(&[0.0, 0.5, 2.0, 5.0, 6.0, 25.0]);
    assert_eq!(autonomy.bins.len(), 6);
    assert_eq!(autonomy.bins[0].count, 1);
    assert_eq!(autonomy.bins[3].count, 2);
    assert!(autonomy.bins[3].is_mode);
}

#[test]
fn context_health_renormalizes_missing_dimensions_and_emits_deterministic_tags() {
    // 4 维齐全：验证总分与标签
    let healthy = score_source_context_health(SourceHealthInputs {
        source: Source::Claude,
        session_count: 10,
        indexed_session_count: 10,
        cache_hit_rate: Some(0.85),
        lean_start_ratio: Some(0.05),
        lean_start_method: Some(LeanStartMethod::FirstTurnPromptEstimate),
        median_growth_per_turn_ratio: Some(0.01),
        p90_peak_fill_ratio: Some(0.35),
        compaction_session_rate: Some(0.0),
        tool_calls: 100,
        tool_failures: 1,
        mcp_share: Some(0.05),
        mcp_tool_calls: 2,
    });
    assert_eq!(healthy.available_dimensions, 4);
    assert_eq!(healthy.total_dimensions, 4);
    assert_eq!(
        healthy.lean_start_method,
        Some(LeanStartMethod::FirstTurnPromptEstimate)
    );
    // Cache=85 (0.30) + Lean=100 (0.25) + Pace=100 (0.25) + Reliability=96 (0.20) = 94.7
    assert!((healthy.overall_score.unwrap() - 94.7).abs() < 0.05);
    assert!(healthy.tags.contains(&Tag::CacheFriendly));
    assert!(healthy.tags.contains(&Tag::Steady));
    assert!(!healthy.tags.contains(&Tag::CacheMisses));
    assert!(!healthy.tags.contains(&Tag::Flaky));

    // 缺 Cache 与 Reliability（仅 Lean start + Pace 可用）：总分按可用权重重归一化，不判 0 分
    let partial = score_source_context_health(SourceHealthInputs {
        source: Source::Codex,
        session_count: 4,
        indexed_session_count: 0,
        cache_hit_rate: None,
        lean_start_ratio: Some(0.15), // score = 75
        lean_start_method: Some(LeanStartMethod::FirstTurnPromptEstimate),
        median_growth_per_turn_ratio: None,
        p90_peak_fill_ratio: Some(0.40), // score = 100
        compaction_session_rate: None,
        tool_calls: 0,
        tool_failures: 0,
        mcp_share: None,
        mcp_tool_calls: 0,
    });
    assert_eq!(partial.available_dimensions, 2);
    assert_eq!(partial.cache_score, None);
    assert_eq!(partial.reliability_score, None);
    // (75*0.25 + 100*0.25) / 0.50 = 87.5
    assert!((partial.overall_score.unwrap() - 87.5).abs() < 0.05);

    // 告警类标签：Cache misses / Heavy start / MCP-heavy / Fills fast / Runs near full / Compacts / Flaky
    let troubled = score_source_context_health(SourceHealthInputs {
        source: Source::Grok,
        session_count: 5,
        indexed_session_count: 5,
        cache_hit_rate: Some(0.20),
        lean_start_ratio: Some(0.30),
        lean_start_method: Some(LeanStartMethod::InjectedSnapshot),
        median_growth_per_turn_ratio: Some(0.08),
        p90_peak_fill_ratio: Some(0.88),
        compaction_session_rate: Some(0.40),
        tool_calls: 20,
        tool_failures: 4,
        mcp_share: Some(0.50),
        mcp_tool_calls: 10,
    });
    for tag in [
        Tag::CacheMisses,
        Tag::HeavyStart,
        Tag::McpHeavy,
        Tag::FillsFast,
        Tag::RunsNearFull,
        Tag::Compacts,
        Tag::Flaky,
    ] {
        assert!(troubled.tags.contains(&tag), "missing tag {tag:?}");
    }

    // 4 维全缺 -> overall_score 为 None（绝不返回 0.0）
    let empty = score_source_context_health(SourceHealthInputs {
        source: Source::Aider,
        session_count: 2,
        indexed_session_count: 0,
        cache_hit_rate: None,
        lean_start_ratio: None,
        lean_start_method: None,
        median_growth_per_turn_ratio: None,
        p90_peak_fill_ratio: None,
        compaction_session_rate: None,
        tool_calls: 0,
        tool_failures: 0,
        mcp_share: None,
        mcp_tool_calls: 0,
    });
    assert_eq!(empty.available_dimensions, 0);
    assert_eq!(empty.overall_score, None);
    assert!(empty.tags.is_empty());
}

#[test]
fn portrait_query_handles_coverage_dirty_bodyless_subagent_folded_autonomy_tools_and_skills() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();

    // Session A: ready indexed Claude session with 1 human prompt, 1 automated prompt, 4 tools, 2 skills.
    let dir = home.join(".claude/projects/demo");
    std::fs::create_dir_all(&dir).unwrap();
    let sess_a = [
        r#"{"type":"user","uuid":"a-u1","sessionId":"sess-a","cwd":"/repo","timestamp":"2026-08-15T10:00:00Z","message":{"role":"user","content":"Fix the bug"}}"#,
        r#"{"type":"user","uuid":"a-u2","parentUuid":"a-u1","sessionId":"sess-a","cwd":"/repo","timestamp":"2026-08-15T10:00:02Z","message":{"role":"user","content":"<system-reminder>auto injected</system-reminder>"}}"#,
        r#"{"type":"assistant","uuid":"a-a1","parentUuid":"a-u2","sessionId":"sess-a","cwd":"/repo","timestamp":"2026-08-15T10:00:05Z","message":{"role":"assistant","model":"claude-sonnet-4-5","content":[{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"/repo/.agents/skills/tdd/SKILL.md"}},{"type":"tool_use","id":"t2","name":"Edit","input":{"file_path":"/repo/src/lib.rs"}},{"type":"tool_use","id":"t3","name":"Bash","input":{"command":"cargo test"}},{"type":"tool_use","id":"t4","name":"Skill","input":{"skill":"code-review"}}]}}"#,
        r#"{"type":"assistant","uuid":"a-a2","parentUuid":"a-a1","sessionId":"sess-a","cwd":"/repo","timestamp":"2026-08-15T10:02:00Z","message":{"role":"assistant","model":"claude-sonnet-4-5","content":"Fixed."}}"#,
    ];
    std::fs::write(dir.join("sess-a.jsonl"), sess_a.join("\n") + "\n").unwrap();

    // Session B: ready indexed empty-tool Claude Q&A session (1 human prompt, 0 tools).
    let sess_b = [
        r#"{"type":"user","uuid":"b-u1","sessionId":"sess-b","cwd":"/repo","timestamp":"2026-08-15T11:00:00Z","message":{"role":"user","content":"Explain ownership"}}"#,
        r#"{"type":"assistant","uuid":"b-a1","parentUuid":"b-u1","sessionId":"sess-b","cwd":"/repo","timestamp":"2026-08-15T11:01:00Z","message":{"role":"assistant","model":"claude-sonnet-4-5","content":"Ownership rules..."}}"#,
    ];
    std::fs::write(dir.join("sess-b.jsonl"), sess_b.join("\n") + "\n").unwrap();

    // Session C: will be marked dirty (待补建) with stale tool calls that must be excluded.
    let sess_c = [
        r#"{"type":"user","uuid":"c-u1","sessionId":"sess-c","cwd":"/repo","timestamp":"2026-08-15T12:00:00Z","message":{"role":"user","content":"Pending session"}}"#,
        r#"{"type":"assistant","uuid":"c-a1","parentUuid":"c-u1","sessionId":"sess-c","cwd":"/repo","timestamp":"2026-08-15T12:00:10Z","message":{"role":"assistant","model":"claude-sonnet-4-5","content":[{"type":"tool_use","id":"ct1","name":"StaleTool","input":{}}]}}"#,
    ];
    std::fs::write(dir.join("sess-c.jsonl"), sess_c.join("\n") + "\n").unwrap();

    // Session E: subagent (subagents/ dir + agentId -> is_top_level = 0), must be excluded everywhere.
    let subagent_dir = dir.join("sess-a/subagents");
    std::fs::create_dir_all(&subagent_dir).unwrap();
    let sess_e = [
        r#"{"type":"user","isSidechain":true,"agentId":"sess-e","uuid":"e-u1","sessionId":"sess-a","cwd":"/repo","timestamp":"2026-08-15T12:30:00Z","message":{"role":"user","content":"Subagent prompt"}}"#,
        r#"{"type":"assistant","isSidechain":true,"agentId":"sess-e","uuid":"e-a1","parentUuid":"e-u1","sessionId":"sess-a","cwd":"/repo","timestamp":"2026-08-15T12:30:10Z","message":{"role":"assistant","model":"claude-sonnet-4-5","content":[{"type":"tool_use","id":"et1","name":"SubagentTool","input":{}}]}}"#,
    ];
    std::fs::write(
        subagent_dir.join("agent-sess-e.jsonl"),
        sess_e.join("\n") + "\n",
    )
    .unwrap();

    // Session F: pure prefix copy of sess-a -> folded_into = 'sess-a', must not double-count.
    let sess_f = [
        r#"{"type":"user","uuid":"a-u1","sessionId":"sess-f","cwd":"/repo","timestamp":"2026-08-15T10:00:00Z","message":{"role":"user","content":"Fix the bug"}}"#,
    ];
    std::fs::write(dir.join("sess-f.jsonl"), sess_f.join("\n") + "\n").unwrap();

    let conn = store::open_memory().unwrap();
    crate::conversation::refresh_claude(&conn, home).unwrap();

    // Verify subagent and folded prefix lineage flags were actually persisted by #514 / adapter.
    let subagent_rows: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM conversation_sessions WHERE source = 'claude' AND is_top_level = 0",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        subagent_rows, 1,
        "subagent must be recorded with is_top_level = 0"
    );
    let folded_into: String = conn
        .query_row(
            "SELECT folded_into FROM conversation_sessions WHERE source = 'claude' AND session_id = 'sess-f'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(folded_into, "sess-a");

    // Mark sess-c dirty (simulating ADR 0027 staged catalog pending backfill).
    conn.execute(
        "UPDATE conversation_sessions SET event_index_dirty = 1 WHERE source = 'claude' AND session_id = 'sess-c'",
        [],
    )
    .unwrap();

    // Insert usage records for sess-a (Claude, with cache + growth), sess-d (Aider, bodyless),
    // and Cursor account usage (must stay strictly isolated).
    let mut rec_a1 = rec(
        "2026-08-15T10:00:05Z",
        Source::Claude,
        "claude-sonnet-4-5",
        "anthropic",
        "/repo",
        "sess-a",
        25_000,
    );
    rec_a1.input_tokens = 2_000;
    rec_a1.cache_read_tokens = 18_000;
    rec_a1.cache_creation_tokens = 2_000;
    rec_a1.output_tokens = 3_000;

    let mut rec_a2 = rec(
        "2026-08-15T10:02:00Z",
        Source::Claude,
        "claude-sonnet-4-5",
        "anthropic",
        "/repo",
        "sess-a",
        33_000,
    );
    rec_a2.input_tokens = 2_000;
    rec_a2.cache_read_tokens = 28_000;
    rec_a2.cache_creation_tokens = 0;
    rec_a2.output_tokens = 3_000;

    let mut rec_aider = rec(
        "2026-08-15T13:00:00Z",
        Source::Aider,
        "unknown-local-model",
        "",
        "/repo",
        "sess-d",
        5_000,
    );
    rec_aider.input_tokens = 4_000;
    rec_aider.output_tokens = 1_000;

    store::insert_records(&conn, &[rec_a1, rec_a2, rec_aider]).unwrap();
    conn.execute(
        "INSERT INTO cursor_account_usage (
            fingerprint, occurred_at, model, input_tokens, output_tokens,
            cache_read_tokens, cache_creation_tokens, is_headless
         ) VALUES ('fp-iso', '2026-08-15T10:00:00Z', 'claude-sonnet-4-5', 999999, 999999, 0, 0, 0)",
        [],
    )
    .unwrap();

    let snapshot = vec![PriceEntry {
        model: "claude-sonnet-4-5".to_string(),
        max_input_tokens: Some(200_000),
        origin: PriceOrigin::Snapshot,
        ..Default::default()
    }];

    let dto = query::behavior_portrait_with_windows(
        &conn,
        &Filter::default(),
        &PriceTable::default(),
        &snapshot,
    )
    .unwrap();

    // 1. Index coverage: A & B indexed (2), C dirty/pending (1), D bodyless (1); E subagent & F folded excluded.
    assert_eq!(dto.index_coverage.indexed_sessions, 2);
    assert_eq!(dto.index_coverage.total_sessions, 4);
    assert_eq!(dto.index_coverage.pending_sessions, 1);
    assert_eq!(dto.index_coverage.bodyless_sessions, 1);

    // 2. Histograms: autonomy only includes ready indexed A (4/1 = 4.0 -> bin 3) and B (0/1 = 0 -> bin 0).
    //    Dirty C and bodyless D MUST NOT be counted as 0 tools!
    assert_eq!(dto.autonomy_histogram.sample_count, 2);
    assert_eq!(dto.autonomy_histogram.bins[0].count, 1);
    assert_eq!(dto.autonomy_histogram.bins[3].count, 1);
    assert_eq!(dto.message_histogram.sample_count, 2);

    // 3. Top Tools & 16-week trend: only A's 4 tools; no StaleTool (dirty C) or SubagentTool (E).
    assert_eq!(dto.total_tool_calls, 4);
    assert!(dto.top_tools.iter().all(|tool| tool.name != "StaleTool"));
    assert!(dto.top_tools.iter().all(|tool| tool.name != "SubagentTool"));
    assert_eq!(dto.tool_trend_weeks.len(), 16);
    assert_eq!(
        dto.tool_trend_weeks
            .iter()
            .map(|w| w.total_calls)
            .sum::<i64>(),
        4
    );
    assert!(dto
        .tool_categories
        .iter()
        .any(|c| c.category == Cat::Read && c.call_count == 1));

    // 4. Top Skills: tdd (from SKILL.md path) + code-review (from Skill tool JSON input).
    let skill_names: Vec<&str> = dto.top_skills.iter().map(|s| s.name.as_str()).collect();
    assert!(skill_names.contains(&"tdd"), "{skill_names:?}");
    assert!(skill_names.contains(&"code-review"), "{skill_names:?}");

    // 5. Context Health: Claude uses first_turn_prompt_estimate (no injected snapshot), Aider has 0 dims (None),
    //    Cursor account usage never appears.
    assert!(dto.context_health.iter().all(|h| h.source != "cursor"));
    let claude = dto
        .context_health
        .iter()
        .find(|h| h.source == "claude")
        .expect("claude health");
    assert_eq!(claude.available_dimensions, 4);
    assert_eq!(
        claude.lean_start_method,
        Some(LeanStartMethod::FirstTurnPromptEstimate)
    );
    assert!(claude.tags.contains(&Tag::CacheFriendly));
    let aider = dto
        .context_health
        .iter()
        .find(|h| h.source == "aider")
        .expect("aider health");
    assert_eq!(aider.available_dimensions, 0);
    assert_eq!(aider.overall_score, None);

    // 6. Clearing dirty flag on sess-c immediately includes it in indexed coverage & Top Tools.
    conn.execute(
        "UPDATE conversation_sessions SET event_index_dirty = 0 WHERE source = 'claude' AND session_id = 'sess-c'",
        [],
    )
    .unwrap();
    let after_backfill = query::behavior_portrait_with_windows(
        &conn,
        &Filter::default(),
        &PriceTable::default(),
        &snapshot,
    )
    .unwrap();
    assert_eq!(after_backfill.index_coverage.indexed_sessions, 3);
    assert_eq!(after_backfill.index_coverage.pending_sessions, 0);
    assert!(after_backfill
        .top_tools
        .iter()
        .any(|tool| tool.name == "StaleTool"));

    // 7. Simulating rebuild_cache (adapter_version = 0) drops indexed count to 0 without faking 0 tools.
    conn.execute("UPDATE conversation_sessions SET adapter_version = 0", [])
        .unwrap();
    let after_rebuild_reset = query::behavior_portrait_with_windows(
        &conn,
        &Filter::default(),
        &PriceTable::default(),
        &snapshot,
    )
    .unwrap();
    assert_eq!(after_rebuild_reset.index_coverage.indexed_sessions, 0);
    assert_eq!(after_rebuild_reset.autonomy_histogram.sample_count, 0);
    assert!(after_rebuild_reset.top_tools.is_empty());
}

#[test]
fn context_health_uses_injected_snapshot_when_cached_and_renormalizes_when_dims_missing() {
    let conn = store::open_memory().unwrap();
    // Grok session with cached injected metrics (80_000 chars => 20_000 tokens / 200_000 = 10% lean start)
    // and connected MCP taking 50% of injected chars => MCP-heavy!
    let items = vec![
        ConversationContextItem {
            layer: ConversationContextLayer::Injected,
            kind: ConversationContextKind::Instruction,
            id: "AGENTS.md".into(),
            label: "AGENTS.md".into(),
            path: None,
            load_mode: Some(ConversationContextLoadMode::Always),
            injection_status: None,
            char_count: Some(40_000),
            is_noise: false,
            is_unused_install: false,
            meta: None,
        },
        ConversationContextItem {
            layer: ConversationContextLayer::Injected,
            kind: ConversationContextKind::McpServer,
            id: "github".into(),
            label: "github".into(),
            path: None,
            load_mode: Some(ConversationContextLoadMode::Always),
            injection_status: Some(ConversationContextInjectionStatus::Connected),
            char_count: Some(40_000),
            is_noise: false,
            is_unused_install: false,
            meta: None,
        },
        ConversationContextItem {
            layer: ConversationContextLayer::Injected,
            kind: ConversationContextKind::McpServer,
            id: "broken-mcp".into(),
            label: "broken-mcp".into(),
            path: None,
            load_mode: Some(ConversationContextLoadMode::Always),
            injection_status: Some(ConversationContextInjectionStatus::Failed),
            char_count: Some(999_999), // 未连上的 MCP 不占上下文体积（ADR 0022）
            is_noise: false,
            is_unused_install: false,
            meta: None,
        },
    ];
    conn.execute(
        "INSERT INTO conversation_sessions (
            source, session_id, title, project, model, started_at, ended_at, source_file,
            is_top_level, adapter_version, event_index_generation, event_index_dirty
         ) VALUES ('grok', 'g1', 'Grok', '/repo', 'grok-4', '2026-08-15T10:00:00Z', '2026-08-15T10:10:00Z', '', 1, ?1, 1, 0)",
        params![crate::conversation::CONVERSATION_ADAPTER_VERSION],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO conversation_session_stats (
            source, session_id, index_generation, message_count, human_prompt_count,
            compaction_count, tool_call_count, tool_failure_count, error_count
         ) VALUES ('grok', 'g1', 1, 4, 2, 0, 10, 0, 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO conversation_context_metrics (source, session_id, items_json)
         VALUES ('grok', 'g1', ?1)",
        params![serde_json::to_string(&items).unwrap()],
    )
    .unwrap();

    let snapshot = vec![PriceEntry {
        model: "grok-4".to_string(),
        max_input_tokens: Some(200_000),
        origin: PriceOrigin::Snapshot,
        ..Default::default()
    }];

    let dto = query::behavior_portrait_with_windows(
        &conn,
        &Filter::default(),
        &PriceTable::default(),
        &snapshot,
    )
    .unwrap();
    let grok = dto
        .context_health
        .iter()
        .find(|h| h.source == "grok")
        .expect("grok health");
    // No usage_records => Cache=None, Pace=None; Lean start from snapshot (10% => 87.5), Reliability=100.
    // Re-normalized over 0.25 + 0.20 = 0.45 => (87.5*0.25 + 100*0.20) / 0.45 = 93.055...
    assert_eq!(grok.available_dimensions, 2);
    assert_eq!(grok.cache_score, None);
    assert_eq!(grok.pace_score, None);
    assert_eq!(
        grok.lean_start_method,
        Some(LeanStartMethod::InjectedSnapshot)
    );
    assert!((grok.lean_start_ratio.unwrap() - 0.10).abs() < 1e-6);
    assert!((grok.overall_score.unwrap() - 93.0555).abs() < 0.1);
    assert!(grok.tags.contains(&Tag::McpHeavy));
    assert!(grok.tags.contains(&Tag::Steady));
}

#[test]
fn cursor_source_filter_returns_empty_portrait_and_never_reads_cursor_account() {
    let conn = store::open_memory().unwrap();
    conn.execute(
        "INSERT INTO cursor_account_usage (
            fingerprint, occurred_at, model, input_tokens, output_tokens,
            cache_read_tokens, cache_creation_tokens, is_headless
         ) VALUES ('fp-only', '2026-08-15T10:00:00Z', 'claude-sonnet-4-5', 50000, 10000, 40000, 0, 0)",
        [],
    )
    .unwrap();
    let default_dto = query::behavior_portrait_with_windows(
        &conn,
        &Filter::default(),
        &PriceTable::default(),
        &[],
    )
    .unwrap();
    assert_eq!(default_dto, BehaviorPortraitDto::empty());

    let cursor_filter = Filter {
        sources: vec!["cursor".to_string()],
        ..Filter::default()
    };
    let cursor_dto =
        query::behavior_portrait_with_windows(&conn, &cursor_filter, &PriceTable::default(), &[])
            .unwrap();
    assert_eq!(cursor_dto, BehaviorPortraitDto::empty());
}

#[test]
fn tool_trend_spans_sixteen_weeks_and_drops_older_weeks_outside_window() {
    let latest = parse_occurred_at("2026-08-15T10:00:00Z").unwrap();
    let three_weeks_ago = parse_occurred_at("2026-07-25T10:00:00Z").unwrap();
    let too_old = parse_occurred_at("2026-03-01T10:00:00Z").unwrap();

    let weeks = build_tool_trend_weeks(
        &[
            (too_old, Cat::Read, 99),
            (three_weeks_ago, Cat::Shell, 5),
            (latest, Cat::Read, 3),
            (latest, Cat::Mcp, 2),
        ],
        None,
    );
    assert_eq!(weeks.len(), 16);
    assert_eq!(weeks.last().unwrap().total_calls, 5);
    assert_eq!(weeks.last().unwrap().categories.get("read"), Some(&3));
    assert_eq!(weeks.last().unwrap().categories.get("mcp"), Some(&2));
    assert_eq!(weeks[weeks.len() - 4].total_calls, 5);
    assert_eq!(weeks[weeks.len() - 4].categories.get("shell"), Some(&5));
    assert_eq!(weeks.iter().map(|w| w.total_calls).sum::<i64>(), 10);
}
