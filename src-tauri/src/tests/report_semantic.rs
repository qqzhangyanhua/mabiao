mod annual_dialogue;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{Local, TimeZone};
use rusqlite::{params, Connection};

use crate::conversation::CONVERSATION_ADAPTER_VERSION;
use crate::domain::{
    PriceTable, ReportCardId, ReportDebugActKind, ReportEvolutionGranularity,
    ReportFrequentPromptKind, ReportHumanMomentTagId, ReportPeriod, ReportPeriodKind,
    ReportSemanticStatus, ReportThemeDomainId, Source, UsageRecord,
};
use crate::report::semantic::cache::ANALYZER_VERSION;
use crate::report::semantic::filter::{classify_user_turn, TurnDisposition};
use crate::report::semantic::job::ReportSemanticJob;
use crate::report::semantic::redact::{
    redact_baseline, redact_pair, redact_privacy, EMAIL_PLACEHOLDER, INTERNAL_HOST_PLACEHOLDER,
    PHONE_PLACEHOLDER, PRIVATE_IP_PLACEHOLDER, URL_PLACEHOLDER,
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

    conn.execute(
        "INSERT INTO conversation_session_skills (source, session_id, index_generation, skill, call_count)
         VALUES ('claude', 'claude-inline-1', 1, 'review', 2),
                ('claude', 'claude-inline-1', 0, 'stale', 90),
                ('claude', 'claude-dirty-1', 1, 'dirty', 90)",
        [],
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
    let workflow = dto.tool_skill_usage.as_ref().unwrap();
    assert_eq!(workflow.sessions.iter().sum::<u32>(), 2);
    assert_eq!(workflow.skills.len(), 1);
    assert_eq!(workflow.skills[0].item.baseline, "review");
    assert_eq!(workflow.skills[0].calls, [2, 0]);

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

    // 新增规则：URL、内网主机名、中国大陆手机号脱敏，且通用目录名（api/claude）不误伤正文普通词
    let mut mixed_aliases = aliases.clone();
    mixed_aliases.insert(
        "/Users/alice/work/api".to_string(),
        "Project-03".to_string(),
    );
    mixed_aliases.insert(
        "/Users/alice/work/claude".to_string(),
        "Project-04".to_string(),
    );
    let share_sample = concat!(
        "请查 https://gitlab.acme-corp.com/team/apollo-core/issues/42. ",
        "内网连 jira.internal:8443 和 localhost:3000，紧急联系 13812345678；",
        "路径 /Users/alice/work/api 需要改，但正文里的 api 和 claude 不要误伤，",
        "保留时间戳 1712345678901 和方法调用 ctx.local()。"
    );
    let share_pair = redact_pair(share_sample, &mixed_aliases);
    for leaked in [
        "https://gitlab.acme-corp.com",
        "acme-corp",
        "jira.internal:8443",
        "localhost:3000",
        "13812345678",
        "/Users/alice/work/api",
    ] {
        assert!(
            !share_pair.privacy.contains(leaked),
            "隐私分享脱敏漏打 {leaked} -> {}",
            share_pair.privacy
        );
    }
    assert!(share_pair.privacy.contains(URL_PLACEHOLDER));
    assert!(share_pair.privacy.contains(INTERNAL_HOST_PLACEHOLDER));
    assert!(share_pair.privacy.contains(PHONE_PLACEHOLDER));
    assert!(share_pair.privacy.contains("Project-03"));
    // 尾随句点不被 URL 吞掉，且通用词 api / claude、13 位时间戳与 ctx.local() 保持原样
    assert!(share_pair.privacy.contains("[URL]."));
    assert!(share_pair
        .privacy
        .contains("正文里的 api 和 claude 不要误伤"));
    assert!(share_pair.privacy.contains("1712345678901"));
    assert!(share_pair.privacy.contains("ctx.local()"));
    // 严格幂等
    assert_eq!(
        redact_privacy(&share_pair.privacy, &mixed_aliases),
        share_pair.privacy
    );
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

fn insert_ready_session_with_turns(
    conn: &Connection,
    source: &str,
    session_id: &str,
    project: &str,
    started_at: &str,
    ended_at: &str,
    turns: &[&str],
) {
    insert_session(
        conn,
        source,
        session_id,
        project,
        started_at,
        ended_at,
        Some(1),
        0,
        i64::try_from(turns.len()).unwrap_or(0),
        "rev-1",
    );
    for (idx, text) in turns.iter().enumerate() {
        insert_event(
            conn,
            source,
            session_id,
            u32::try_from(idx + 1).unwrap_or(1),
            "message",
            Some("user"),
            None,
            Some(text),
            "complete",
            1,
        );
    }
}

fn manifest_enabled(dto: &crate::domain::ReportSemanticDto, id: ReportCardId) -> bool {
    dto.cards_manifest
        .iter()
        .find(|item| item.id == id)
        .is_some_and(|item| item.enabled)
}

#[test]
fn themes_clustering_is_deterministic_and_evolution_adapts_to_period_granularity() {
    let conn = open_mem_db();
    let home = tempfile::tempdir().unwrap();

    // 构造跨 2026 年 Q1–Q4 的 4 类明显主题会话（前端 UI / 数据库 SQLite / 排障性能 / CI 构建）
    let fixtures: &[(&str, &str, &str, &[&str])] = &[
        (
            "s-ui-1",
            "/Users/alice/work/alpha-ui",
            "2026-01-12T04:00:00Z",
            &[
                "重构 React 组件布局和 CSS 样式变量，优化卡片墙响应速度",
                "给 Tailwind 海报卡片补齐双语字体和暗色主题样式",
            ],
        ),
        (
            "s-ui-2",
            "/Users/alice/work/alpha-ui",
            "2026-02-18T04:00:00Z",
            &[
                "调整 React 页面弹窗和 SVG 图标渲染，排查 CSS 布局错位",
                "补齐 Vite 前端组件的快捷键交互和海报渲染测试",
            ],
        ),
        (
            "s-db-1",
            "/Users/alice/work/beta-db",
            "2026-04-06T04:00:00Z",
            &[
                "编写 SQLite schema migration 脚本并优化 FTS 索引查询性能",
                "排查 Postgres sqlx 数据库迁移和索引缓存命中率",
            ],
        ),
        (
            "s-db-2",
            "/Users/alice/work/beta-db",
            "2026-05-20T04:00:00Z",
            &[
                "优化 SQLite 查询分页索引，降低数据库备份与迁移耗时",
                "给 Postgres schema 补联合索引并核对 SQLite 缓存表",
            ],
        ),
        (
            "s-sys-1",
            "/Users/alice/work/gamma-core",
            "2026-07-15T04:00:00Z",
            &[
                "分析 Rust Tokio async 并发死锁和内存泄漏，降低启动延迟",
                "用 Cargo benchmark 对比 Rust Tauri 线程池锁竞争性能",
            ],
        ),
        (
            "s-sys-2",
            "/Users/alice/work/gamma-core",
            "2026-08-22T04:00:00Z",
            &[
                "排查 Rust async Mutex 锁持有时间并优化内存分配延迟",
                "减少 Tokio 并发任务队列阻塞，提升 Tauri 核心吞吐",
            ],
        ),
        (
            "s-ops-1",
            "/Users/alice/work/delta-ops",
            "2026-10-08T04:00:00Z",
            &[
                "配置 GitHub Actions CI pipeline 和 Docker 多阶段构建发布",
                "整理 Docker 镜像打包依赖和 GitHub workflow 发布流水线",
            ],
        ),
        (
            "s-ops-2",
            "/Users/alice/work/delta-ops",
            "2026-11-19T04:00:00Z",
            &[
                "加快 Docker 构建缓存并修复 CI release workflow 环境变量",
                "检查 GitHub Actions pipeline 打包产物和部署脚本",
            ],
        ),
    ];

    let mut usage = Vec::new();
    for (idx, (sid, project, ts, turns)) in fixtures.iter().enumerate() {
        insert_ready_session_with_turns(&conn, "claude", sid, project, ts, ts, turns);
        usage.push(usage_rec(
            ts,
            Source::Claude,
            project,
            sid,
            10_000 * (i64::try_from(idx + 1).unwrap_or(1)),
        ));
    }
    store::insert_records(&conn, &usage).unwrap();

    let cancel = AtomicBool::new(false);
    let now = local_time(2027, 1, 10, 12, 0);

    // 1) 年报 -> Q1–Q4，聚类结果确定且重复计算稳定
    let year_period = ReportPeriod {
        kind: ReportPeriodKind::Year,
        offset: 0,
        include_current: false,
        from: None,
        to: None,
    };
    let year_dto_1 = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        year_period.clone(),
        now,
        &cancel,
    )
    .unwrap();
    // 清理缓存重算一次验证聚类完全确定
    conn.execute("DELETE FROM report_semantic_cache", [])
        .unwrap();
    let year_dto_2 = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        year_period,
        now,
        &cancel,
    )
    .unwrap();
    assert_eq!(year_dto_1.themes, year_dto_2.themes);
    assert_eq!(
        year_dto_1.distilled_fingerprint,
        year_dto_2.distilled_fingerprint
    );
    assert!(manifest_enabled(&year_dto_1, ReportCardId::Themes));

    let year_themes = year_dto_1.themes.as_ref().expect("year themes present");
    assert_eq!(year_themes.clustered_sessions, 8);
    assert!((2..=5).contains(&year_themes.themes.len()));
    assert_eq!(
        year_themes.evolution_granularity,
        ReportEvolutionGranularity::Quarter
    );
    let quarter_buckets: Vec<&str> = year_themes
        .evolution
        .iter()
        .map(|point| point.bucket.as_str())
        .collect();
    assert_eq!(quarter_buckets, vec!["Q1", "Q2", "Q3", "Q4"]);
    assert!(year_themes
        .themes
        .iter()
        .all(|cluster| cluster.peak_bucket.is_some() && !cluster.keywords.is_empty()));
    let domains: Vec<ReportThemeDomainId> = year_themes.themes.iter().map(|t| t.domain).collect();
    assert!(domains.contains(&ReportThemeDomainId::FrontendUi));
    assert!(domains.contains(&ReportThemeDomainId::DataStorage));

    // 2) 跨 >=2 个月的自定义区间 -> 按月 YYYY-MM
    let multi_month = ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        include_current: false,
        from: Some("2026-01-01".to_string()),
        to: Some("2026-05-31".to_string()),
    };
    let multi_dto = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        multi_month,
        now,
        &cancel,
    )
    .unwrap();
    let multi_themes = multi_dto.themes.as_ref().expect("multi-month themes");
    assert_eq!(
        multi_themes.evolution_granularity,
        ReportEvolutionGranularity::Month
    );
    let month_buckets: Vec<&str> = multi_themes
        .evolution
        .iter()
        .map(|point| point.bucket.as_str())
        .collect();
    assert_eq!(
        month_buckets,
        vec!["2026-01", "2026-02", "2026-03", "2026-04", "2026-05"]
    );

    // 3) 月报（1 月 31 天）-> W1–W5；同时准备同一月内两场会话验证 W1/W3
    insert_ready_session_with_turns(
        &conn,
        "claude",
        "s-jan-w1",
        "/Users/alice/work/alpha-ui",
        "2026-01-03T04:00:00Z",
        "2026-01-03T04:00:00Z",
        &["微调 React 导航栏 CSS 样式和双语标签"],
    );
    let month_period = ReportPeriod {
        kind: ReportPeriodKind::Month,
        offset: 0,
        include_current: false,
        from: None,
        to: None,
    };
    let month_dto = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        month_period,
        local_time(2026, 2, 10, 12, 0),
        &cancel,
    )
    .unwrap();
    let month_themes = month_dto.themes.as_ref().expect("month themes");
    assert_eq!(
        month_themes.evolution_granularity,
        ReportEvolutionGranularity::MonthWeek
    );
    let week_buckets: Vec<&str> = month_themes
        .evolution
        .iter()
        .map(|point| point.bucket.as_str())
        .collect();
    assert_eq!(week_buckets, vec!["W1", "W2", "W3", "W4", "W5"]);

    // 4) 短自定义区间（单自然月内）-> 省略演进轴
    let short_custom = ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        include_current: false,
        from: Some("2026-01-01".to_string()),
        to: Some("2026-01-20".to_string()),
    };
    let short_dto = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        short_custom,
        local_time(2026, 2, 10, 12, 0),
        &cancel,
    )
    .unwrap();
    let short_themes = short_dto.themes.as_ref().expect("short custom themes");
    assert_eq!(
        short_themes.evolution_granularity,
        ReportEvolutionGranularity::None
    );
    assert!(short_themes.evolution.is_empty());
    assert!(short_themes
        .themes
        .iter()
        .all(|cluster| cluster.peak_bucket.is_none()));

    // 5) 周报 -> 省略演进轴
    insert_ready_session_with_turns(
        &conn,
        "claude",
        "s-wk-1",
        "/Users/alice/work/alpha-ui",
        "2026-01-13T04:00:00Z",
        "2026-01-13T04:00:00Z",
        &["更新 React 样式令牌和按钮组件单测"],
    );
    let week_period = ReportPeriod {
        kind: ReportPeriodKind::Week,
        offset: 0,
        include_current: false,
        from: None,
        to: None,
    };
    // 2026-01-20 是周二，上一已结束自然周为 2026-01-12..=2026-01-18
    let week_dto = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        week_period,
        local_time(2026, 1, 20, 12, 0),
        &cancel,
    )
    .unwrap();
    let week_themes = week_dto.themes.as_ref().expect("week themes");
    assert_eq!(
        week_themes.evolution_granularity,
        ReportEvolutionGranularity::None
    );
    assert!(week_themes.evolution.is_empty());
}

#[test]
fn manifest_independently_hides_debug_story_and_human_moments_when_no_candidates() {
    let conn = open_mem_db();
    let home = tempfile::tempdir().unwrap();

    // 仅含平实常规需求对话：无多轮报错排障，无高辨识度人类吐槽/惊喜发言
    insert_ready_session_with_turns(
        &conn,
        "claude",
        "s-plain-1",
        "/Users/alice/work/plain-app",
        "2026-09-03T04:00:00Z",
        "2026-09-03T04:30:00Z",
        &[
            "请为 React 设置页新增导出按钮组件和布局样式",
            "给 TypeScript 工具函数补充日期格式化和分页辅助",
            "更新一下接口文档里的字段说明",
        ],
    );
    insert_ready_session_with_turns(
        &conn,
        "claude",
        "s-plain-2",
        "/Users/alice/work/plain-app",
        "2026-09-05T04:00:00Z",
        "2026-09-05T04:30:00Z",
        &[
            "给 Rust 命令模块增加一个参数结构并补单元测试",
            "调整 SQLite 列表查询按时间倒序排列",
        ],
    );

    let period = ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        include_current: false,
        from: Some("2026-09-01".to_string()),
        to: Some("2026-09-10".to_string()),
    };
    let cancel = AtomicBool::new(false);
    let dto = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        period,
        local_time(2026, 9, 15, 12, 0),
        &cancel,
    )
    .unwrap();

    assert!(manifest_enabled(&dto, ReportCardId::Vocabulary));
    assert!(manifest_enabled(&dto, ReportCardId::Themes));
    assert!(dto.debug_story.is_none());
    assert!(!manifest_enabled(&dto, ReportCardId::DebugStory));
    assert!(dto.human_moments.is_none());
    assert!(!manifest_enabled(&dto, ReportCardId::HumanMoments));
}

#[test]
fn debug_story_human_moments_and_distilled_pack_enforce_redaction_and_code_free_boundaries() {
    let conn = open_mem_db();
    let home = tempfile::tempdir().unwrap();

    let project_path = "/Users/alice/work/SecretPhoenix";
    store::insert_records(
        &conn,
        &[usage_rec(
            "2026-10-12T04:00:00Z",
            Source::Claude,
            project_path,
            "s-debug-1",
            120_000,
        )],
    )
    .unwrap();

    let secret_openai = "sk-proj-1234567890abcdefghijklmnopqrstuvwxyz1234";
    let secret_db = "postgres://admin:SuperSecretPass99@db.internal:5432/prod";
    let secret_github = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";

    // 多轮硬核排障会话（混入明文密钥、DB 连接串、用户路径、邮箱、私网 IP、真实项目名与围栏代码块）
    let debug_turn_1 = format!(
        "在 {project_path} 启动服务直接 panic 崩溃，连 {secret_db} 超时且 192.168.10.42:8080 报错 ECONNREFUSED：\n```rust\nfn secret_impl_do_not_leak() {{ panic!(\"boom\"); }}\n```"
    );
    let debug_turn_2 = format!(
        "排查日志发现根因不是端口，问题出在 /Users/alice/.config 里用了过期密钥 {secret_openai}，请通知 alice@secretcorp.com 再查一下"
    );
    let debug_turn_3 =
        "把 SecretPhoenix 的配置切换成临时测试凭据并重启 10.0.1.9 后全部单测通过了，终于不再报错，彻底修好了！";

    // 另一场会话提供高光人类发言（含模板/短确认干扰，以及含密钥/路径/邮箱/项目名/代码块的原话）
    let moment_turn_1 = format!(
        "绕了一大圈居然不是 SecretPhoenix 的 SQL 慢，而是 /Users/alice/work/SecretPhoenix 把 {secret_github} 发到 192.168.10.42 一直重试，笑死！\n```ts\nconst rawCodeShouldBeStripped = 42;\n```"
    );
    let moment_turn_2 = "太爽了！改完索引以后全套集成测试一次过，没想到居然直接降到 12ms！";
    let moment_turn_3 =
        "千万不要再猜了，严禁跳过校验直接改数据库表结构，联系 alice@secretcorp.com 先核对迁移！";

    insert_ready_session_with_turns(
        &conn,
        "claude",
        "s-debug-1",
        project_path,
        "2026-10-12T04:00:00Z",
        "2026-10-12T05:00:00Z",
        &[&debug_turn_1, &debug_turn_2, debug_turn_3],
    );
    insert_ready_session_with_turns(
        &conn,
        "codex",
        "s-moment-1",
        project_path,
        "2026-10-13T04:00:00Z",
        "2026-10-13T04:40:00Z",
        &[
            "/compact",
            "好的",
            "lgtm",
            "<system-reminder>ignored template</system-reminder>",
            &moment_turn_1,
            moment_turn_2,
            moment_turn_3,
        ],
    );

    let period = ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        include_current: false,
        from: Some("2026-10-01".to_string()),
        to: Some("2026-10-20".to_string()),
    };
    let cancel = AtomicBool::new(false);
    let dto = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        period.clone(),
        local_time(2026, 10, 25, 12, 0),
        &cancel,
    )
    .unwrap();

    assert_eq!(dto.analyzer_version, ANALYZER_VERSION);
    assert!(manifest_enabled(&dto, ReportCardId::DebugStory));
    assert!(manifest_enabled(&dto, ReportCardId::HumanMoments));

    // 1) 验证排障三幕剧结构
    let story = dto.debug_story.as_ref().expect("debug_story present");
    assert_eq!(story.acts.len(), 3);
    assert_eq!(story.acts[0].kind, ReportDebugActKind::Setup);
    assert_eq!(story.acts[1].kind, ReportDebugActKind::Twist);
    assert_eq!(story.acts[2].kind, ReportDebugActKind::Resolution);
    assert!(story.acts[0].turn_index < story.acts[1].turn_index);
    assert!(story.acts[1].turn_index < story.acts[2].turn_index);
    assert_eq!(story.project_alias.as_deref(), Some("Project-01"));
    assert_eq!(
        story.project.as_ref().map(|p| p.privacy.as_str()),
        Some("Project-01")
    );

    // 2) 验证有趣人类发言录数量与结构
    let moments = dto.human_moments.as_ref().expect("human_moments present");
    assert!((1..=3).contains(&moments.moments.len()));

    // 3) 基线输出绝不含任何明文密钥/令牌/数据库连接串，也不含源代码块
    let full_json = serde_json::to_string(&dto).unwrap();
    for secret in [
        secret_openai,
        "SuperSecretPass99",
        secret_db,
        secret_github,
        "secret_impl_do_not_leak",
        "rawCodeShouldBeStripped",
        "```",
    ] {
        assert!(
            !full_json.contains(secret),
            "baseline/full DTO must never leak secret or raw code `{secret}`"
        );
    }

    // 4) 隐私打码版与 Stage 3 蒸馏摘要包绝不含真实项目名、用户名路径、邮箱或私网 IP
    let mut privacy_surfaces = Vec::new();
    for act in &story.acts {
        privacy_surfaces.push(act.excerpt.privacy.clone());
    }
    if let Some(proj) = &story.project {
        privacy_surfaces.push(proj.privacy.clone());
    }
    for moment in &moments.moments {
        privacy_surfaces.push(moment.quote.privacy.clone());
        if let Some(proj) = &moment.project {
            privacy_surfaces.push(proj.privacy.clone());
        }
    }
    if let Some(themes) = &dto.themes {
        for theme in &themes.themes {
            for kw in &theme.keywords {
                privacy_surfaces.push(kw.privacy.clone());
            }
            for proj in &theme.projects {
                privacy_surfaces.push(proj.name.privacy.clone());
            }
        }
    }
    let distilled_json = serde_json::to_string(&dto.distilled_pack).unwrap();
    privacy_surfaces.push(distilled_json.clone());

    for surface in &privacy_surfaces {
        for forbidden in [
            "SecretPhoenix",
            "/Users/alice",
            "alice@secretcorp.com",
            "192.168.10.42",
            "10.0.1.9",
            secret_openai,
            "SuperSecretPass99",
            secret_github,
            "```",
        ] {
            assert!(
                !surface.contains(forbidden),
                "privacy / distilled surface leaked `{forbidden}` in: {surface}"
            );
        }
    }

    // 5) Stage 3 蒸馏指纹有效且随内容变化
    assert_eq!(dto.distilled_fingerprint.len(), 64);
    assert!(dto
        .distilled_fingerprint
        .chars()
        .all(|c| c.is_ascii_hexdigit()));
    assert!(distilled_json.contains("Project-01"));

    // 6) 校验旧 analyzer_version 缓存不会被误命中，且新版本正常命中
    conn.execute(
        "UPDATE report_semantic_cache SET analyzer_version = ?1 WHERE period_key = ?2",
        params![i64::from(ANALYZER_VERSION - 1), dto.period_key],
    )
    .unwrap();
    let recomputed = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        period.clone(),
        local_time(2026, 10, 25, 12, 1),
        &cancel,
    )
    .unwrap();
    assert!(!recomputed.from_cache);
    assert_eq!(recomputed.analyzer_version, ANALYZER_VERSION);
    assert_eq!(recomputed.distilled_fingerprint, dto.distilled_fingerprint);

    let cached_hit = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        period,
        local_time(2026, 10, 25, 12, 2),
        &cancel,
    )
    .unwrap();
    assert!(cached_hit.from_cache);
    assert_eq!(cached_hit.distilled_fingerprint, dto.distilled_fingerprint);
}

#[test]
fn redaction_before_truncation_unclosed_fence_short_cross_month_and_debug_false_positive_guards() {
    let conn = open_mem_db();
    let home = tempfile::tempdir().unwrap();
    let project_path = "/Users/alice/work/SecretPhoenix";

    store::insert_records(
        &conn,
        &[usage_rec(
            "2026-01-31T04:00:00Z",
            Source::Claude,
            project_path,
            "s-edge-1",
            40_000,
        )],
    )
    .unwrap();

    // 1) 跨 136 字符截断边界的真实项目名/邮箱/私网 IP + 未闭合围栏代码块：
    //    先脱敏再截断，确保不会留下 `SecretPh…`、`alice@…`、`192.168…` 或未闭合代码块内容。
    let padding = "这是一段用于把敏感信息推到截断边界附近的普通中文描述内容请继续排查接口状态与上下文同步细节直到定位最终原因";
    let straddling_turn_1 = format!(
        "服务启动直接 panic 崩溃报错，{padding}{padding} 目标指向 SecretPhoenix 与 alice@secretcorp.com 以及 192.168.10.42:8080\n```rust\nfn unclosed_secret_fn() {{ let token = \"never_leak\"; }}"
    );
    let straddling_turn_2 =
        "排查日志发现根因不是端口，而是配置缓存锁顺序导致超时死锁，换个思路定位一下";
    let straddling_turn_3 = "改完锁顺序之后全部单测通过了，终于不再报错，彻底修好了！";

    // 2) 仅含伪命中子串（room / await / prefix / dialog）及无修复收官的长会话，不应误判为排障三幕剧
    insert_ready_session_with_turns(
        &conn,
        "claude",
        "s-edge-false-pos",
        project_path,
        "2026-02-01T04:00:00Z",
        "2026-02-01T04:30:00Z",
        &[
            "Add a meeting room booking dialog with prefix validation and 1500 items",
            "Use async await for the dialog logic and keep room layout clean",
            "Polish the room dialog spacing and typography styles",
            "Update docs for the room prefix helper",
        ],
    );

    let short_cross_month = ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        include_current: false,
        from: Some("2026-01-31".to_string()),
        to: Some("2026-02-01".to_string()),
    };
    let cancel = AtomicBool::new(false);

    // 仅含伪命中子串的会话不应触发 debug_story
    let fp_only = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        short_cross_month.clone(),
        local_time(2026, 2, 10, 12, 0),
        &cancel,
    )
    .unwrap();
    assert!(fp_only.debug_story.is_none());
    assert!(!manifest_enabled(&fp_only, ReportCardId::DebugStory));

    // 加入跨边界敏感排障会话并重算：跨 2 天跨月自定义区间仍应省略演进轴，且隐私版无截断残留泄漏
    insert_ready_session_with_turns(
        &conn,
        "claude",
        "s-edge-1",
        project_path,
        "2026-01-31T04:00:00Z",
        "2026-01-31T05:00:00Z",
        &[&straddling_turn_1, straddling_turn_2, straddling_turn_3],
    );
    let dto = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        short_cross_month,
        local_time(2026, 2, 10, 12, 5),
        &cancel,
    )
    .unwrap();

    // 2 天跨月自定义短区间省略演进轴
    let themes = dto.themes.as_ref().expect("2 sessions yield themes");
    assert_eq!(
        themes.evolution_granularity,
        ReportEvolutionGranularity::None
    );
    assert!(themes.evolution.is_empty());

    // 排障三幕剧与蒸馏包不含未闭合代码或被截断残留的项目名/邮箱/IP
    let story = dto.debug_story.as_ref().expect("debug story present");
    let setup_privacy = &story.acts[0].excerpt.privacy;
    let distilled_json = serde_json::to_string(&dto.distilled_pack).unwrap();
    for forbidden in [
        "unclosed_secret_fn",
        "never_leak",
        "SecretPh",
        "alice@",
        "192.168",
        "```",
    ] {
        assert!(
            !setup_privacy.contains(forbidden),
            "setup privacy leaked `{forbidden}`: {setup_privacy}"
        );
        assert!(
            !distilled_json.contains(forbidden),
            "distilled pack leaked `{forbidden}`: {distilled_json}"
        );
    }
}

#[test]
fn semantic_extracts_ai_catchphrases_user_frequent_prompts_slash_commands_and_habits() {
    let conn = open_mem_db();
    let home = tempfile::tempdir().unwrap();
    let project_path = "/Users/alice/work/SecretAurora";

    store::insert_records(
        &conn,
        &[
            usage_rec(
                "2026-08-12T10:00:00Z",
                Source::Claude,
                project_path,
                "s-hab-1",
                30_000,
            ),
            usage_rec(
                "2026-08-13T10:00:00Z",
                Source::Claude,
                project_path,
                "s-hab-2",
                30_000,
            ),
        ],
    )
    .unwrap();

    insert_session(
        &conn,
        "claude",
        "s-hab-1",
        project_path,
        "2026-08-12T10:00:00Z",
        "2026-08-12T10:30:00Z",
        Some(1),
        0,
        12,
        "rev-1",
    );
    insert_session(
        &conn,
        "claude",
        "s-hab-2",
        project_path,
        "2026-08-13T10:00:00Z",
        "2026-08-13T10:30:00Z",
        Some(1),
        0,
        10,
        "rev-2",
    );

    // Session 1: 用户常规提问 + 机械催更 + 斜杠命令 + AI 助手回复（含一条 deferred 必须跳过）
    let s1_events: Vec<(&str, Option<&str>, &str, &str)> = vec![
        ("message", Some("user"), "帮我看看 Rust SQLite 索引性能，优化一下 SecretAurora 样式", "complete"),
        ("message", Some("assistant"), "好的，我来帮你排查一下。\n```rust\n// Great question inside code must not match\n```\n总结一下：测试全部通过。", "complete"),
        ("message", Some("user"), "继续！", "complete"),
        ("message", Some("user"), "检查一下 SecretAurora 样式", "complete"),
        ("message", Some("assistant"), "好的，我来继续完善，看起来是缓存策略问题。", "complete"),
        ("message", Some("assistant"), "I apologize for the deferred message", "deferred"),
        ("message", Some("user"), "/commit", "complete"),
        ("message", Some("user"), "<command-name>/plan</command-name>", "complete"),
    ];
    for (idx, (kind, actor, text, status)) in s1_events.into_iter().enumerate() {
        insert_event(
            &conn,
            "claude",
            "s-hab-1",
            idx as u32 + 1,
            kind,
            actor,
            None,
            Some(text),
            status,
            1,
        );
    }

    // Session 2: 跨会话复用短句、斜杠命令与 AI 口头禅
    let s2_events: Vec<(&str, Option<&str>, &str, &str)> = vec![
        (
            "message",
            Some("user"),
            "帮我看看 TypeScript Vitest 单测和 Rust 聚合逻辑",
            "complete",
        ),
        (
            "message",
            Some("assistant"),
            "让我先看看代码结构。You're absolutely right, 已经修复并通过。",
            "complete",
        ),
        ("message", Some("user"), "继续", "complete"),
        (
            "message",
            Some("user"),
            "检查一下 SecretAurora 样式",
            "complete",
        ),
        (
            "message",
            Some("assistant"),
            "让我先看看日志，总结一下改动。",
            "complete",
        ),
        ("message", Some("user"), "/commit -m fix", "complete"),
        (
            "message",
            Some("user"),
            "<command-name>/plan</command-name>",
            "complete",
        ),
    ];
    for (idx, (kind, actor, text, status)) in s2_events.into_iter().enumerate() {
        insert_event(
            &conn,
            "claude",
            "s-hab-2",
            idx as u32 + 1,
            kind,
            actor,
            None,
            Some(text),
            status,
            1,
        );
    }

    let cancel = AtomicBool::new(false);
    let period = ReportPeriod {
        kind: ReportPeriodKind::Week,
        offset: 0,
        include_current: false,
        from: None,
        to: None,
    };
    let dto = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        period,
        local_time(2026, 8, 18, 12, 0),
        &cancel,
    )
    .expect("semantic analyze succeeds");

    let vocab = dto.vocabulary.as_ref().expect("vocabulary present");

    // 1) 真实 AI 助手口头禅：命中「好的，我来」「让我先看看」「总结一下」，跳过代码块与 deferred
    let ai_ids: Vec<&str> = vocab
        .ai_catchphrases
        .iter()
        .map(|c| c.id.as_str())
        .collect();
    assert!(
        ai_ids.contains(&"ai_zh_ok_i_will"),
        "ai_catchphrases={ai_ids:?}"
    );
    assert!(
        ai_ids.contains(&"ai_zh_let_me_check"),
        "ai_catchphrases={ai_ids:?}"
    );
    assert!(
        ai_ids.contains(&"ai_zh_summary"),
        "ai_catchphrases={ai_ids:?}"
    );
    assert!(
        !ai_ids.contains(&"ai_en_great_question"),
        "code block text must not match"
    );
    assert!(
        !ai_ids.contains(&"ai_en_apologize"),
        "deferred assistant message must be skipped"
    );

    // 2) 用户最常发消息：同时包含短催更词「继续」和自定义短句，并自动完成隐私项目脱敏
    let nudge = vocab
        .frequent_prompts
        .iter()
        .find(|p| p.text.baseline == "继续")
        .expect("frequent nudge prompt present");
    assert_eq!(nudge.kind, ReportFrequentPromptKind::Nudge);
    assert_eq!(nudge.count, 2);
    assert_eq!(nudge.session_count, 2);

    let custom = vocab
        .frequent_prompts
        .iter()
        .find(|p| p.text.baseline == "检查一下 SecretAurora 样式")
        .expect("frequent custom prompt present");
    assert_eq!(custom.kind, ReportFrequentPromptKind::Phrase);
    assert_eq!(custom.count, 2);
    assert!(!custom.text.privacy.contains("SecretAurora"));
    assert!(custom.text.privacy.contains("Project-01"));

    // 3) 高频斜杠命令：涵盖 `/commit` 与 Claude Code `<command-name>/plan</command-name>`
    let cmds: Vec<(&str, u32)> = vocab
        .slash_commands
        .iter()
        .map(|c| (c.command.baseline.as_str(), c.count))
        .collect();
    assert!(cmds.contains(&("/commit", 2)), "slash_commands={cmds:?}");
    assert!(cmds.contains(&("/plan", 2)), "slash_commands={cmds:?}");

    // 4) 对话互动习惯摘要
    let habits = vocab
        .dialogue_habits
        .as_ref()
        .expect("dialogue habits present");
    assert_eq!(habits.total_user_turns, 10);
    assert_eq!(habits.assistant_turn_count, 4);
    assert_eq!(habits.nudge_turn_count, 2);
    assert_eq!(habits.slash_command_count, 4);
    assert_eq!(habits.longest_session_turns, 5);

    // 5) 蒸馏摘要包携带脱敏版新字段且绝不泄露真实项目名
    let distilled_json = serde_json::to_string(&dto.distilled_pack).unwrap();
    assert!(!distilled_json.contains("SecretAurora"));
    assert!(dto
        .distilled_pack
        .slash_commands
        .contains(&"/commit".to_string()));
    assert!(dto
        .distilled_pack
        .frequent_prompts
        .contains(&"继续".to_string()));
    assert!(!dto.distilled_pack.ai_catchphrases.is_empty());
}

#[test]
fn semantic_extracts_meltdown_moments_with_redaction_and_false_positive_guards() {
    let conn = open_mem_db();
    let home = tempfile::tempdir().unwrap();

    let project_path = "/Users/alice/work/SecretMelt";
    store::insert_records(
        &conn,
        &[usage_rec(
            "2026-11-10T04:00:00Z",
            Source::Claude,
            project_path,
            "s-melt-1",
            150_000,
        )],
    )
    .unwrap();

    let secret_key = "sk-proj-1234567890abcdefghijklmnopqrstuvwxyz1234";
    // 平实崩溃 bug 报告与单次平实“还是不行”不得误判为破防瞬间
    insert_ready_session_with_turns(
        &conn,
        "claude",
        "s-calm-bug",
        project_path,
        "2026-11-08T04:00:00Z",
        "2026-11-08T04:30:00Z",
        &[
            "点击导出按钮之后程序崩溃了，帮我查一下日志里的空指针异常",
            "按照刚才的思路调整以后还是不行，你帮我重新检查一下状态流转",
        ],
    );

    // 真实中文破防（含密钥、真实路径、项目名与围栏代码块）
    let zh_meltdown = format!(
        "改了三遍 SecretMelt 还是报错，我真的彻底破防了，连 /Users/alice/work/SecretMelt 的 {secret_key} 都核对过了！\n```rs\nfn secret_melt_code() {{ panic!(\"nope\"); }}\n```"
    );
    insert_ready_session_with_turns(
        &conn,
        "codex",
        "s-melt-zh",
        project_path,
        "2026-11-10T18:00:00Z",
        "2026-11-10T18:40:00Z",
        &[&zh_meltdown, "求求你别折磨我了，怎么越改越挂啊！！！"],
    );

    // 真实英文破防（不同会话，用于验证跨会话挑选与去重计数）
    insert_ready_session_with_turns(
        &conn,
        "claude",
        "s-melt-en",
        project_path,
        "2026-11-12T04:00:00Z",
        "2026-11-12T04:30:00Z",
        &["I give up, why is it still broken after three fixes? Driving me crazy!"],
    );

    let period = ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        include_current: false,
        from: Some("2026-11-01".to_string()),
        to: Some("2026-11-20".to_string()),
    };
    let cancel = AtomicBool::new(false);
    let dto = analyze(
        &conn,
        home.path(),
        &PriceTable::default(),
        period,
        local_time(2026, 11, 25, 12, 0),
        &cancel,
    )
    .expect("semantic analyze succeeds");

    // 仅有破防瞬间（无一般高光）时，human_moments 卡片仍自动启用
    assert!(manifest_enabled(&dto, ReportCardId::HumanMoments));
    let hm = dto.human_moments.as_ref().expect("human_moments present");
    assert!(
        hm.moments.is_empty(),
        "calm bug turns must not become general highlights: {:?}",
        hm.moments
    );
    assert_eq!(hm.meltdown_count, 3);
    assert_eq!(hm.meltdown_moments.len(), 2);
    assert!(hm
        .meltdown_moments
        .iter()
        .all(|item| item.tag == ReportHumanMomentTagId::Meltdown));
    assert!(hm
        .meltdown_moments
        .iter()
        .all(|item| item.id.starts_with("meltdown-")));
    // 优先覆盖不同来源/会话（中文 + 英文）
    let sources: BTreeSet<&str> = hm
        .meltdown_moments
        .iter()
        .map(|item| item.source.as_str())
        .collect();
    assert_eq!(sources.len(), 2, "meltdowns should span distinct sessions");

    // 基线不含明文密钥与源码，隐私版与蒸馏包不含真实项目名和家目录路径
    let full_json = serde_json::to_string(&dto).unwrap();
    assert!(!full_json.contains(secret_key));
    assert!(!full_json.contains("secret_melt_code"));
    assert!(!full_json.contains("```"));
    assert!(!full_json.contains("点击导出按钮之后程序崩溃了"));

    for item in &hm.meltdown_moments {
        assert!(!item.quote.privacy.contains("SecretMelt"));
        assert!(!item.quote.privacy.contains("/Users/alice"));
    }
    let distilled_json = serde_json::to_string(&dto.distilled_pack).unwrap();
    assert!(!distilled_json.contains("SecretMelt"));
    assert!(!distilled_json.contains("/Users/alice"));
    assert!(dto
        .distilled_pack
        .human_moments
        .iter()
        .any(|m| m.tag == ReportHumanMomentTagId::Meltdown));
}
