use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{Local, TimeZone};
use rusqlite::{params, Connection};

use crate::conversation::CONVERSATION_ADAPTER_VERSION;
use crate::domain::{
    PriceTable, ReportCardId, ReportPeriod, ReportPeriodKind, ReportSemanticStatus, Source,
    UsageRecord,
};
use crate::report::semantic::filter::{classify_user_turn, TurnDisposition};
use crate::report::semantic::job::ReportSemanticJob;
use crate::report::semantic::redact::{
    redact_baseline, redact_pair, redact_privacy, EMAIL_PLACEHOLDER, PRIVATE_IP_PLACEHOLDER,
};
use crate::report::semantic::{analyze, stratified_sample, SemanticError, MAX_SAMPLED_SESSIONS};
use crate::store;

fn open_mem_db() -> Connection {
    store::open_db(":memory:").expect("open in-memory db")
}

fn local_time(year: i32, month: u32, day: u32, hour: u32, min: u32) -> chrono::DateTime<Local> {
    Local
        .with_ymd_and_hms(year, month, day, hour, min, 0)
        .earliest()
        .expect("valid local datetime")
}

fn usage_rec(
    occurred_at: &str,
    source: Source,
    project: &str,
    session_id: &str,
    tokens: i64,
) -> UsageRecord {
    UsageRecord {
        occurred_at: occurred_at.to_string(),
        source,
        model: "claude-sonnet-4-5".to_string(),
        provider: "anthropic".to_string(),
        project: project.to_string(),
        session_id: session_id.to_string(),
        source_file: format!("/tmp/{session_id}.jsonl"),
        input_tokens: tokens / 2,
        output_tokens: tokens - tokens / 2,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        cache_creation_1h_tokens: 0,
        reasoning_tokens: 0,
        total_tokens: tokens,
        native_cost: Some(0.1),
        ttft_ms: None,
        decode_ms: None,
        service_tier: String::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn insert_session(
    conn: &Connection,
    source: &str,
    session_id: &str,
    project: &str,
    started_at: &str,
    ended_at: &str,
    generation: Option<i64>,
    dirty: i64,
    event_count: i64,
    source_revision: &str,
) {
    conn.execute(
        r#"
        INSERT INTO conversation_sessions(
            source, session_id, title, project, canonical_project, model,
            started_at, ended_at, source_file, adapter_version, source_revision,
            is_top_level, event_index_generation, event_index_dirty, event_count
        )
        VALUES(?1, ?2, 'title', ?3, ?4, 'claude-sonnet-4-5', ?5, ?6, ?7, ?8, ?9, 1, ?10, ?11, ?12)
        "#,
        params![
            source,
            session_id,
            project,
            crate::canonical_project::canonical_project(project),
            started_at,
            ended_at,
            format!("/tmp/{source}-{session_id}.jsonl"),
            CONVERSATION_ADAPTER_VERSION,
            source_revision,
            generation,
            dirty,
            event_count
        ],
    )
    .expect("insert conversation_sessions");
}

fn ensure_file_id(conn: &Connection, path: &str) -> i64 {
    conn.execute(
        "INSERT OR IGNORE INTO conversation_files(path) VALUES(?1)",
        params![path],
    )
    .expect("insert conversation_files");
    conn.query_row(
        "SELECT file_id FROM conversation_files WHERE path = ?1",
        params![path],
        |row| row.get(0),
    )
    .expect("get file_id")
}

#[allow(clippy::too_many_arguments)]
fn insert_event(
    conn: &Connection,
    source: &str,
    session_id: &str,
    sequence: u32,
    kind: &str,
    actor: Option<&str>,
    name: Option<&str>,
    text: Option<&str>,
    content_status: &str,
    generation: i64,
) {
    let path = format!("/tmp/{source}-{session_id}.jsonl");
    let file_id = ensure_file_id(conn, &path);
    conn.execute(
        r#"
        INSERT INTO conversation_events(
            source, session_id, event_id, sequence, file_id, source_sequence,
            kind, actor, name, occurred_at, occurred_at_sort, text,
            attachments_json, capability_status, content_status,
            identity_hash, identity_occurrence, index_generation
        )
        VALUES(?1, ?2, ?3, ?4, ?5, ?4, ?6, ?7, ?8, '2026-08-12T10:00:00Z', '2026-08-12T10:00:00Z', ?9,
               '[]', 'complete', ?10, ?11, 0, ?12)
        "#,
        params![
            source,
            session_id,
            format!("ev-{session_id}-{sequence}"),
            sequence,
            file_id,
            kind,
            actor,
            name,
            text,
            content_status,
            format!("hash-{sequence}"),
            generation
        ],
    )
    .expect("insert conversation_events");
}

#[test]
fn semantic_analysis_covers_inline_external_dirty_bodyless_self_gen_and_skips_tool_result_and_deferred(
) {
    let root = tempfile::tempdir().expect("tempdir");
    let codex_dir = root.path().join(".codex/sessions/2026/08");
    std::fs::create_dir_all(&codex_dir).expect("mkdir codex");
    let codex_file = codex_dir.join("rollout-2026-08-12T10-00-00-codex-ext-1.jsonl");
    let codex_jsonl = concat!(
        "{\"timestamp\":\"2026-08-12T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"id\":\"codex-ext-1\",\"cwd\":\"/Users/alice/work/apollo\"}}\n",
        "{\"timestamp\":\"2026-08-12T10:00:01Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"帮我看看 SQLite 和 Rust 的外置正文回水逻辑，补一下单测。\"}]}}\n",
        "{\"timestamp\":\"2026-08-12T10:00:02Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"请确认 Rust 与 TypeScript 之间的缓存命中统计保持幂等。\"}]}}\n",
        "{\"timestamp\":\"2026-08-12T10:00:03Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"function_call\",\"name\":\"shell\",\"arguments\":\"{}\",\"call_id\":\"c1\"}}\n",
        "{\"timestamp\":\"2026-08-12T10:00:04Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"function_call_output\",\"call_id\":\"c1\",\"output\":\"CANARY_CODEX_TOOL_OUTPUT_NEVER_READ\"}}\n"
    );
    std::fs::write(&codex_file, codex_jsonl).expect("write codex fixture");

    let conn = open_mem_db();
    // 1) 通过真实 refresh 写入 Codex 会话，触发 ADR 0025 外置正文存储（text IS NULL, line_offset IS NOT NULL）
    crate::conversation::refresh(&conn, Source::Codex, &[root.path().join(".codex/sessions")])
        .expect("refresh codex");
    let externalized_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM conversation_events WHERE source = 'codex' AND session_id = 'codex-ext-1' AND kind = 'message' AND text IS NULL AND line_offset IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .expect("query externalized rows");
    assert!(
        externalized_count > 0,
        "Codex 夹具应触发 ADR 0025 外置正文（text 为 NULL 且 line_offset 非空）"
    );

    // 2) 内联正文就绪会话（Claude）+ tool_call + 含金丝雀词的 tool_result 与 Deferred user 事件
    insert_session(
        &conn,
        "claude",
        "claude-inline-1",
        "/Users/alice/work/apollo",
        "2026-08-11T09:00:00Z",
        "2026-08-11T10:00:00Z",
        Some(1),
        0,
        6,
        "rev-1",
    );
    insert_event(
        &conn,
        "claude",
        "claude-inline-1",
        1,
        "message",
        Some("user"),
        None,
        Some("帮我看看 TypeScript 和 Rust 接口的 SQLite 缓存命中逻辑，先别改代码。"),
        "complete",
        1,
    );
    insert_event(
        &conn,
        "claude",
        "claude-inline-1",
        2,
        "message",
        Some("user"),
        None,
        Some("请帮我看看 apollo 里的 Vitest 单元测试怎么补齐覆盖率？"),
        "complete",
        1,
    );
    insert_event(
        &conn,
        "claude",
        "claude-inline-1",
        3,
        "message",
        Some("user"),
        None,
        Some("CANARY_DEFERRED_USER_SECRET_XYZ should never be read by semantic analyzer"),
        "deferred",
        1,
    );
    insert_event(
        &conn,
        "claude",
        "claude-inline-1",
        4,
        "tool_call",
        Some("assistant"),
        Some("Read"),
        Some("{}"),
        "complete",
        1,
    );
    insert_event(
        &conn,
        "claude",
        "claude-inline-1",
        5,
        "tool_call",
        Some("assistant"),
        Some("mcp__apollo_deploy__sk-proj-1234567890abcdef12345678"),
        Some("{}"),
        "complete",
        1,
    );
    insert_event(
        &conn,
        "claude",
        "claude-inline-1",
        6,
        "tool_result",
        Some("tool"),
        Some("Read"),
        Some("CANARY_TOOL_RESULT_SECRET_XYZ repeated CANARY_TOOL_RESULT_SECRET_XYZ CANARY_TOOL_RESULT_SECRET_XYZ"),
        "complete",
        1,
    );

    // 3) 待补建脏会话（event_index_dirty = 1）：必须跳过，绝不读入其词
    insert_session(
        &conn,
        "claude",
        "claude-dirty-1",
        "/Users/alice/work/apollo",
        "2026-08-12T11:00:00Z",
        "2026-08-12T11:30:00Z",
        Some(1),
        1,
        3,
        "rev-dirty",
    );
    insert_event(
        &conn,
        "claude",
        "claude-dirty-1",
        1,
        "message",
        Some("user"),
        None,
        Some("CANARY_DIRTY_SESSION_XYZ CANARY_DIRTY_SESSION_XYZ CANARY_DIRTY_SESSION_XYZ"),
        "complete",
        1,
    );

    // 4) 「码表生成」自生会话（按 session_id 与按专用 work_dir 两种方式登记）：必须剔除
    insert_session(
        &conn,
        "grok",
        "mabiao-self-1",
        "/Users/alice/work/apollo",
        "2026-08-12T12:00:00Z",
        "2026-08-12T12:05:00Z",
        Some(1),
        0,
        3,
        "rev-gen-1",
    );
    insert_event(
        &conn,
        "grok",
        "mabiao-self-1",
        1,
        "message",
        Some("user"),
        None,
        Some("CANARY_SELF_GEN_BY_ID_XYZ CANARY_SELF_GEN_BY_ID_XYZ CANARY_SELF_GEN_BY_ID_XYZ"),
        "complete",
        1,
    );
    insert_session(
        &conn,
        "gemini",
        "mabiao-self-2",
        "/tmp/app-data/work-notes-engine",
        "2026-08-12T12:10:00Z",
        "2026-08-12T12:15:00Z",
        Some(1),
        0,
        3,
        "rev-gen-2",
    );
    insert_event(
        &conn,
        "gemini",
        "mabiao-self-2",
        1,
        "message",
        Some("user"),
        None,
        Some("CANARY_SELF_GEN_BY_DIR_XYZ CANARY_SELF_GEN_BY_DIR_XYZ CANARY_SELF_GEN_BY_DIR_XYZ"),
        "complete",
        1,
    );
    conn.execute(
        "INSERT INTO work_notes_generated_sessions(engine, session_id, work_dir, started_at, ended_at) VALUES('grok', 'mabiao-self-1', '/tmp/wd', '2026-08-12T12:00:00Z', '2026-08-12T12:05:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO work_notes_generated_sessions(engine, session_id, work_dir, started_at, ended_at) VALUES('gemini', '', '/tmp/app-data/work-notes-engine', '2026-08-12T12:10:00Z', '2026-08-12T12:15:00Z')",
        [],
    )
    .unwrap();

    // 5) 消耗记录（含真实项目用于 Project-01 匿名映射 + 无正文来源 aider / warp）
    store::insert_records(
        &conn,
        &[
            usage_rec(
                "2026-08-11T09:10:00Z",
                Source::Claude,
                "/Users/alice/work/apollo",
                "claude-inline-1",
                5000,
            ),
            usage_rec(
                "2026-08-12T10:01:00Z",
                Source::Codex,
                "/Users/alice/work/apollo",
                "codex-ext-1",
                4000,
            ),
            usage_rec(
                "2026-08-12T13:00:00Z",
                Source::Aider,
                "/Users/alice/work/apollo",
                "aider-1",
                2000,
            ),
            usage_rec(
                "2026-08-12T14:00:00Z",
                Source::Warp,
                "/Users/alice/work/apollo",
                "warp-1",
                1000,
            ),
        ],
    )
    .expect("insert usage records");

    let period = ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        include_current: false,
        from: Some("2026-08-10".to_string()),
        to: Some("2026-08-15".to_string()),
    };
    let cancel = AtomicBool::new(false);
    let dto = analyze(
        &conn,
        root.path(),
        &PriceTable::default(),
        period,
        local_time(2026, 8, 20, 12, 0),
        &cancel,
    )
    .expect("semantic analyze");

    assert!(!dto.from_cache);
    assert_eq!(dto.coverage.excluded_generated_sessions, 2);
    assert_eq!(dto.coverage.total_sessions, 3); // codex-ext-1 + claude-inline-1 + claude-dirty-1
    assert_eq!(dto.coverage.ready_sessions, 2); // codex-ext-1 + claude-inline-1
    assert_eq!(dto.coverage.unready_sessions, 1); // claude-dirty-1
    assert_eq!(dto.coverage.sampled_sessions, 2);
    assert!(!dto.coverage.is_sampled);
    assert_eq!(dto.coverage.bodyless_sources, vec!["aider", "warp"]);
    assert_eq!(dto.coverage.bodyless_source_count, 2);

    // 验证工具名计数来自 tool_call 且同样经过双字段脱敏（密钥在 baseline 必打码，项目名在 privacy 必替换）
    assert!(dto
        .top_tools
        .iter()
        .any(|t| t.name.baseline == "Read" && t.count == 1));
    assert!(dto
        .top_tools
        .iter()
        .any(|t| t.name.baseline == "shell" && t.count == 1));
    let mcp_tool = dto
        .top_tools
        .iter()
        .find(|t| t.name.baseline.starts_with("mcp__"))
        .expect("mcp tool count");
    assert!(
        !mcp_tool
            .name
            .baseline
            .contains("sk-proj-1234567890abcdef12345678"),
        "工具名基线脱敏不得残留密钥：{:?}",
        mcp_tool.name
    );
    assert!(
        !mcp_tool.name.privacy.contains("apollo"),
        "工具名隐私打码不得残留真实项目名：{:?}",
        mcp_tool.name
    );

    // 验证 vocabulary 卡片启用且内容包含内联与 ADR 0025 外置正文
    assert!(dto
        .cards_manifest
        .iter()
        .any(|item| item.id == ReportCardId::Vocabulary && item.enabled));
    let vocab = dto.vocabulary.as_ref().expect("vocabulary enabled");
    let baseline_terms: Vec<&str> = vocab
        .top_terms
        .iter()
        .map(|term| term.text.baseline.as_str())
        .collect();
    assert!(
        baseline_terms.contains(&"Rust"),
        "应命中跨会话技术词 Rust: {baseline_terms:?}"
    );
    assert!(
        baseline_terms.contains(&"SQLite"),
        "应命中外置+内联共有词 SQLite: {baseline_terms:?}"
    );
    assert!(
        baseline_terms.contains(&"TypeScript"),
        "应保留大小写 TypeScript: {baseline_terms:?}"
    );

    // 断言绝不读取 tool_result、Deferred、脏会话或自生会话内容
    let serialized = serde_json::to_string(&dto).expect("serialize dto");
    for forbidden in [
        "CANARY_CODEX_TOOL_OUTPUT_NEVER_READ",
        "CANARY_TOOL_RESULT_SECRET_XYZ",
        "CANARY_DEFERRED_USER_SECRET_XYZ",
        "CANARY_DIRTY_SESSION_XYZ",
        "CANARY_SELF_GEN_BY_ID_XYZ",
        "CANARY_SELF_GEN_BY_DIR_XYZ",
    ] {
        assert!(
            !serialized.contains(forbidden),
            "绝不能出现被禁读的金丝雀内容 {forbidden}"
        );
    }

    // 验证口头禅命中「帮我看看」（跨两场会话）
    assert!(
        vocab
            .catchphrases
            .iter()
            .any(|item| item.text.baseline == "帮我看看"
                && item.count >= 2
                && item.session_count == 2),
        "应命中跨会话口头禅 帮我看看: {:?}",
        vocab.catchphrases
    );

    // 验证若词条中出现真实项目名 `apollo`，privacy 字段已替换为 `Project-01`
    for term in &vocab.top_terms {
        assert!(
            !term.text.privacy.to_ascii_lowercase().contains("apollo"),
            "隐私字段不得泄漏真实项目名：{:?}",
            term.text
        );
    }
}

#[test]
fn turn_filter_strips_slash_commands_templates_and_mechanical_turns() {
    assert_eq!(
        classify_user_turn("/compact"),
        TurnDisposition::SlashCommand
    );
    assert_eq!(
        classify_user_turn("/implement #542"),
        TurnDisposition::SlashCommand
    );
    assert_eq!(
        classify_user_turn("<command-name>/review</command-name>"),
        TurnDisposition::SlashCommand
    );
    assert_eq!(
        classify_user_turn("<system-reminder>auto injected</system-reminder>"),
        TurnDisposition::Template
    );
    assert_eq!(
        classify_user_turn("This session is being continued from a previous conversation."),
        TurnDisposition::Template
    );
    assert_eq!(classify_user_turn("继续"), TurnDisposition::Mechanical);
    assert_eq!(classify_user_turn("好的！"), TurnDisposition::Mechanical);
    assert_eq!(classify_user_turn("LGTM."), TurnDisposition::Mechanical);
    assert_eq!(classify_user_turn("ok"), TurnDisposition::Mechanical);
    assert_eq!(
        classify_user_turn("帮我排查 Rust SQLite 备份剥离逻辑为什么没有清空缓存表"),
        TurnDisposition::Keep
    );
}

#[test]
fn redaction_pipeline_masks_secrets_in_baseline_and_pii_projects_in_privacy_without_false_positives(
) {
    let mut aliases = BTreeMap::new();
    aliases.insert(
        "/Users/alice/work/apollo-core".to_string(),
        "Project-01".to_string(),
    );
    aliases.insert("/home/bob/secret-crm".to_string(), "Project-02".to_string());

    // 正例：密钥、令牌、数据库连接串在基线就必须打码
    let secret_sample = concat!(
        "OPENAI_KEY=sk-proj-1234567890abcdef12345678 ",
        "ghp_abcdefghijklmnopqrstuvwxyz1234567890 ",
        "postgres://admin:supersecret@db.internal:5432/prod ",
        "Authorization: Bearer abcdefghijklmnopqrstuvwxyz123456 ",
        "api_key=\"my-real-secret-value\""
    );
    let baseline = redact_baseline(secret_sample);
    for leaked in [
        "sk-proj-1234567890abcdef12345678",
        "ghp_abcdefghijklmnopqrstuvwxyz1234567890",
        "supersecret",
        "abcdefghijklmnopqrstuvwxyz123456",
        "my-real-secret-value",
    ] {
        assert!(
            !baseline.contains(leaked),
            "基线脱敏漏打：{leaked} -> {baseline}"
        );
    }
    assert!(baseline.contains("[REDACTED]"));

    // 正例：隐私版叠加用户名路径归一、邮箱、私网 IP 与真实项目名代号
    let pii_sample = concat!(
        "在 /Users/alice/work/apollo-core 和 C:\\Users\\carol\\notes 排查 ",
        "apollo-core 连 192.168.1.42:8080、10.0.0.5、172.16.8.9 与 127.0.0.1:3000，",
        "联系 alice.zhang@corp.example.com 并同步 /home/bob/secret-crm。"
    );
    let pair = redact_pair(pii_sample, &aliases);
    assert!(
        pair.baseline.contains("apollo-core"),
        "基线版保留非密钥项目名"
    );
    for leaked in [
        "/Users/alice",
        "C:\\Users\\carol",
        "/home/bob",
        "apollo-core",
        "secret-crm",
        "alice.zhang@corp.example.com",
        "192.168.1.42",
        "10.0.0.5",
        "172.16.8.9",
        "127.0.0.1",
    ] {
        assert!(
            !pair.privacy.contains(leaked),
            "隐私版漏打 {leaked} -> {}",
            pair.privacy
        );
    }
    assert!(pair.privacy.contains("Project-01"));
    assert!(pair.privacy.contains("Project-02"));
    assert!(pair.privacy.contains(EMAIL_PLACEHOLDER));
    assert!(pair.privacy.contains(PRIVATE_IP_PLACEHOLDER));
    assert!(pair.privacy.contains("~\\notes") || pair.privacy.contains("~/"));

    // 幂等性校验
    assert_eq!(redact_privacy(&pair.privacy, &aliases), pair.privacy);

    // 反例：普通标识符、npm scope、公网 IP、版本号、共享目录不被误打码
    let benign = "使用 @types/react 升级 v10.0.0.1 到 1.2.3，DNS 用 8.8.8.8，目录 /Users/Shared/data，保持 Rust 与 TypeScript。";
    let benign_pair = redact_pair(benign, &aliases);
    assert_eq!(benign_pair.baseline, benign);
    assert!(benign_pair.privacy.contains("@types/react"));
    assert!(benign_pair.privacy.contains("v10.0.0.1"));
    assert!(benign_pair.privacy.contains("8.8.8.8"));
    assert!(benign_pair.privacy.contains("/Users/Shared/data"));
}

#[test]
fn stratified_sampling_caps_over_3000_sessions_deterministically_with_monthly_even_and_high_turn_priority(
) {
    let conn = open_mem_db();
    // 4 个月各 800 场 = 3,200 场已就绪会话，超过 3,000 上限
    let tx = conn.unchecked_transaction().unwrap();
    let months = ["2026-01", "2026-02", "2026-03", "2026-04"];
    for (m_idx, month) in months.iter().enumerate() {
        for idx in 0..800u32 {
            let sid = format!("s-{m_idx}-{idx:04}");
            let ts = format!("{month}-15T10:00:00Z");
            let event_count = i64::from((idx % 50) + 1);
            tx.execute(
                r#"
                INSERT INTO conversation_sessions(
                    source, session_id, title, project, canonical_project, model,
                    started_at, ended_at, source_file, adapter_version, source_revision,
                    is_top_level, event_index_generation, event_index_dirty, event_count
                )
                VALUES('claude', ?1, 't', '/proj/app', '/proj/app', 'm', ?2, ?2, ?3, ?4, 'r1', 1, 1, 0, ?5)
                "#,
                params![sid, ts, format!("/tmp/{sid}.jsonl"), CONVERSATION_ADAPTER_VERSION, event_count],
            )
            .unwrap();
        }
    }
    tx.commit().unwrap();

    // 直接验证 stratified_sample 的按月均匀 + 高轮次优先与确定性
    let all = crate::conversation::list_period_semantic_sessions(
        &conn,
        "2026-01-01T00:00:00Z",
        "2026-05-01T00:00:00Z",
    )
    .unwrap();
    assert_eq!(all.len(), 3_200);
    let first = stratified_sample(all.clone(), MAX_SAMPLED_SESSIONS);
    let second = stratified_sample(all, MAX_SAMPLED_SESSIONS);
    assert_eq!(first.len(), MAX_SAMPLED_SESSIONS);
    assert_eq!(first, second, "分层抽样必须完全确定性");

    let mut per_month: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for item in &first {
        per_month
            .entry(item.ended_at[..7].to_string())
            .or_default()
            .push(item.event_count);
    }
    assert_eq!(per_month.len(), 4);
    for (month, counts) in &per_month {
        assert_eq!(counts.len(), 750, "月份 {month} 应均匀分到 750 场");
        // 每个月 800 场里 event_count = 1..50 各有 16 场；删掉最低的 50 场后，最小轮次应 >= 4
        let min_count = counts.iter().copied().min().unwrap_or(0);
        assert!(
            min_count >= 4,
            "月份 {month} 应优先保留高轮次会话，实际最小轮次 {min_count}"
        );
    }

    // 端到端验证 analyze 披露覆盖率与抽样标志
    let period = ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        include_current: false,
        from: Some("2026-01-01".to_string()),
        to: Some("2026-04-30".to_string()),
    };
    let cancel = AtomicBool::new(false);
    let home = tempfile::tempdir().unwrap();
    let dto = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        period,
        local_time(2026, 5, 1, 12, 0),
        &cancel,
    )
    .expect("analyze 3200 sessions");
    assert_eq!(dto.coverage.total_sessions, 3_200);
    assert_eq!(dto.coverage.ready_sessions, 3_200);
    assert_eq!(dto.coverage.sampled_sessions, 3_000);
    assert!(dto.coverage.is_sampled);
    assert_eq!(dto.coverage.sample_cap, 3_000);
}

#[test]
fn derived_cache_hits_invalidates_on_fingerprint_change_and_respects_cancel() {
    let conn = open_mem_db();
    insert_session(
        &conn,
        "claude",
        "s-cache-1",
        "/Users/alice/work/mabiao",
        "2026-08-11T09:00:00Z",
        "2026-08-11T10:00:00Z",
        Some(1),
        0,
        4,
        "rev-v1",
    );
    for (seq, text) in [
        (1, "帮我看看 Rust 和 SQLite 的索引性能问题"),
        (2, "请优化 TypeScript 前端 Vitest 测试速度"),
        (3, "重构一下 Rust SQLite 缓存失效逻辑并补单测"),
    ] {
        insert_event(
            &conn,
            "claude",
            "s-cache-1",
            seq,
            "message",
            Some("user"),
            None,
            Some(text),
            "complete",
            1,
        );
    }

    let period = ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        include_current: false,
        from: Some("2026-08-10".to_string()),
        to: Some("2026-08-15".to_string()),
    };
    let now = local_time(2026, 8, 20, 12, 0);
    let cancel = AtomicBool::new(false);
    let home = tempfile::tempdir().unwrap();

    let first = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        period.clone(),
        now,
        &cancel,
    )
    .unwrap();
    assert!(!first.from_cache);
    assert!(first.vocabulary.is_some());

    // 二次分析直接命中派生缓存
    let second = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        period.clone(),
        now,
        &cancel,
    )
    .unwrap();
    assert!(second.from_cache);
    assert_eq!(second.vocabulary, first.vocabulary);

    // 修订号变化导致会话集合指纹失效并重算
    conn.execute(
        "UPDATE conversation_sessions SET source_revision = 'rev-v2' WHERE session_id = 's-cache-1'",
        [],
    )
    .unwrap();
    let third = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        period.clone(),
        now,
        &cancel,
    )
    .unwrap();
    assert!(!third.from_cache);

    // 取消标志立即中断
    let cancelled = AtomicBool::new(true);
    let err = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        period,
        now,
        &cancelled,
    )
    .unwrap_err();
    assert_eq!(err, SemanticError::Cancelled);

    // 单飞作业状态机：新周期启动自动取消旧周期并忽略过期 run_id 写入
    let job = ReportSemanticJob::new();
    let (run1, cancel1, snap1) = job.begin("week:2026-08-03:2026-08-09".to_string());
    assert_eq!(snap1.status, ReportSemanticStatus::Running);
    assert!(!cancel1.load(Ordering::SeqCst));

    let (run2, cancel2, snap2) = job.begin("month:2026-07-01:2026-07-31".to_string());
    assert!(cancel1.load(Ordering::SeqCst), "切换周期应自动取消旧任务");
    assert!(!cancel2.load(Ordering::SeqCst));
    assert_eq!(snap2.run_id, run2);

    // 旧 run1 延迟写入不得覆盖新周期状态
    job.finish(run1, Ok(first.clone()));
    let current = job.snapshot();
    assert_eq!(current.run_id, run2);
    assert_eq!(current.status, ReportSemanticStatus::Running);
    assert!(current.result.is_none());

    // 新 run2 完成写入生效
    job.finish(run2, Ok(first));
    let done = job.snapshot();
    assert_eq!(done.status, ReportSemanticStatus::Done);
    assert!(done.result.is_some());
}

#[test]
fn insufficient_or_bodyless_period_disables_vocabulary_card_without_rendering_empty() {
    let conn = open_mem_db();
    store::insert_records(
        &conn,
        &[usage_rec(
            "2026-08-12T10:00:00Z",
            Source::Aider,
            "/Users/alice/work/app",
            "aider-only-1",
            3000,
        )],
    )
    .unwrap();
    let period = ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        include_current: false,
        from: Some("2026-08-10".to_string()),
        to: Some("2026-08-15".to_string()),
    };
    let cancel = AtomicBool::new(false);
    let home = tempfile::tempdir().unwrap();
    let dto = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        period,
        local_time(2026, 8, 20, 12, 0),
        &cancel,
    )
    .unwrap();
    assert!(dto.vocabulary.is_none());
    assert!(dto
        .cards_manifest
        .iter()
        .any(|item| item.id == ReportCardId::Vocabulary && !item.enabled));
    assert_eq!(dto.coverage.bodyless_sources, vec!["aider"]);
    assert_eq!(dto.coverage.bodyless_source_count, 1);
}

#[test]
fn session_only_project_is_masked_in_privacy_and_untrusted_external_path_is_skipped() {
    let conn = open_mem_db();
    // 只有对话会话、没有消耗记录的项目 `stealth-ops`，也必须在隐私模式下映射为 Project-01
    insert_session(
        &conn,
        "claude",
        "s-only-proj",
        "/Users/alice/work/stealth-ops",
        "2026-08-12T09:00:00Z",
        "2026-08-12T10:00:00Z",
        Some(1),
        0,
        4,
        "rev-1",
    );
    for (seq, text) in [
        (1, "帮我看看 stealth-ops 的 Rust 缓存逻辑"),
        (2, "请优化 stealth-ops 里的 SQLite 查询"),
        (3, "补一下 stealth-ops 的 TypeScript 单测"),
    ] {
        insert_event(
            &conn,
            "claude",
            "s-only-proj",
            seq,
            "message",
            Some("user"),
            None,
            Some(text),
            "complete",
            1,
        );
    }

    // 外置正文指向不可信路径（不在 home/.codex 下）时必须跳过，绝不打开磁盘读取
    let untrusted_dir = tempfile::tempdir().unwrap();
    let other_home = tempfile::tempdir().unwrap();
    let codex_dir = untrusted_dir.path().join(".codex/sessions/2026/08");
    std::fs::create_dir_all(&codex_dir).unwrap();
    let codex_file = codex_dir.join("rollout-2026-08-12T10-00-00-untrusted-1.jsonl");
    std::fs::write(
        &codex_file,
        concat!(
            "{\"timestamp\":\"2026-08-12T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"id\":\"untrusted-1\",\"cwd\":\"/Users/alice/work/stealth-ops\"}}\n",
            "{\"timestamp\":\"2026-08-12T10:00:01Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"CANARY_UNTRUSTED_PATH_SECRET CANARY_UNTRUSTED_PATH_SECRET CANARY_UNTRUSTED_PATH_SECRET\"}]}}\n"
        ),
    )
    .unwrap();
    crate::conversation::refresh(
        &conn,
        Source::Codex,
        &[untrusted_dir.path().join(".codex/sessions")],
    )
    .unwrap();

    let period = ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        include_current: false,
        from: Some("2026-08-10".to_string()),
        to: Some("2026-08-15".to_string()),
    };
    let cancel = AtomicBool::new(false);
    // 传入与 codex_file 不同的 other_home，校验可信路径拦截生效
    let dto = analyze(
        &conn,
        other_home.path(),
        &PriceTable::default(),
        period,
        local_time(2026, 8, 20, 12, 0),
        &cancel,
    )
    .unwrap();
    let vocab = dto
        .vocabulary
        .as_ref()
        .expect("inline session still produces vocabulary");
    let stealth = vocab
        .top_terms
        .iter()
        .find(|term| term.text.baseline.eq_ignore_ascii_case("stealth-ops"))
        .expect("stealth-ops term present in baseline");
    assert_eq!(stealth.text.privacy, "Project-01");
    let serialized = serde_json::to_string(&dto).unwrap();
    assert!(!serialized.contains("CANARY_UNTRUSTED_PATH_SECRET"));
}
