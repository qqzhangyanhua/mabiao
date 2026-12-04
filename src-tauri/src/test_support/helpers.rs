pub fn message_events(
    detail: &crate::domain::ConversationParsedDetail,
) -> Vec<&crate::domain::ConversationEvent> {
    detail
        .events
        .iter()
        .filter(|event| event.kind == crate::domain::ConversationEventKind::Message)
        .collect()
}

pub fn message_texts(detail: &crate::domain::ConversationParsedDetail) -> Vec<String> {
    message_events(detail)
        .into_iter()
        .filter_map(|event| event.text.clone())
        .collect()
}

pub fn usage_rows(
    conn: &rusqlite::Connection,
    source: &str,
    session_id: &str,
) -> Vec<crate::domain::ConversationUsageRow> {
    crate::conversation::usage_records_page(conn, source, session_id, 1, 200)
        .unwrap()
        .rows
}

pub fn write_home_fixture(
    home: &std::path::Path,
    relative_path: &str,
    fixture_name: &str,
) -> std::path::PathBuf {
    let path = home.join(relative_path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, fixture(fixture_name)).unwrap();
    path
}

pub fn assert_conversation_index_matches_parse(
    conn: &rusqlite::Connection,
    home: &std::path::Path,
    source: &str,
    session_id: &str,
) {
    let parsed = crate::conversation::load_parsed_detail(conn, home, source, session_id).unwrap();
    let indexed = crate::conversation::indexed_events(conn, source, session_id).unwrap();
    assert!(
        indexed.iter().all(|event| event.details.is_null()),
        "{source}/{session_id} 索引不得存 details"
    );
    assert_eq!(
        indexed,
        parsed
            .events
            .into_iter()
            .map(|mut event| {
                event.details = serde_json::Value::Null;
                event
            })
            .collect::<Vec<_>>(),
        "{source}/{session_id} 索引事件序列必须与整份解析逐字段一致（不含 details）"
    );
}

pub fn fixture(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(path).expect("fixture")
}

/// jsonl 适配器现在按 `LineFactory` 取行而不是整份 `&str`（见 `adapters::LineFactory`），
/// 这里把内存里的 fixture 内容包成一个可以反复调用、每次都拿到新行迭代器的工厂闭包。
pub fn fixture_lines<'a>(
    content: &'a str,
) -> impl Fn() -> Box<dyn Iterator<Item = String> + 'a> + 'a {
    move || Box::new(content.lines().map(str::to_string))
}

pub fn rec(
    occurred_at: &str,
    source: crate::domain::Source,
    model: &str,
    provider: &str,
    project: &str,
    session_id: &str,
    total: i64,
) -> crate::domain::UsageRecord {
    crate::domain::UsageRecord {
        occurred_at: occurred_at.to_string(),
        source,
        model: model.to_string(),
        provider: provider.to_string(),
        project: project.to_string(),
        session_id: session_id.to_string(),
        source_file: format!("/{session_id}.jsonl"),
        input_tokens: total,
        output_tokens: 0,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        cache_creation_1h_tokens: 0,
        reasoning_tokens: 0,
        total_tokens: total,
        native_cost: None,
        ttft_ms: None,
        decode_ms: None,
        service_tier: String::new(),
    }
}

pub fn seed_records() -> Vec<crate::domain::UsageRecord> {
    use crate::domain::Source;
    vec![
        rec(
            "2026-08-01T10:00:00Z",
            Source::Codex,
            "gpt-5.1-codex",
            "official",
            "/proj/a",
            "s1",
            100,
        ),
        rec(
            "2026-08-02T10:00:00Z",
            Source::Claude,
            "claude-sonnet-5",
            "anthropic",
            "/proj/a",
            "s2",
            300,
        ),
        rec(
            "2026-08-08T10:00:00Z",
            Source::Pi,
            "gpt-5.5",
            "subapi",
            "/proj/b",
            "s3",
            50,
        ),
    ]
}

pub fn rollup_sum(
    records: &[crate::domain::UsageRecord],
    filter: &crate::domain::Filter,
    prices: &crate::domain::PriceTable,
    selector: impl Fn(&crate::domain::UsageRecord) -> String,
) -> i64 {
    crate::aggregate::by_name(records, filter, prices, selector)
        .iter()
        .map(|row| row.total_tokens)
        .sum()
}

pub fn assert_rollups_match_overview(
    records: &[crate::domain::UsageRecord],
    filter: &crate::domain::Filter,
) {
    let prices = crate::domain::PriceTable::default();
    let overview = crate::aggregate::overview(records, filter, &prices);
    assert_eq!(
        overview.total_tokens,
        rollup_sum(records, filter, &prices, |r| r.source.as_str().to_string())
    );
    assert_eq!(
        overview.total_tokens,
        rollup_sum(records, filter, &prices, |r| r.model.clone())
    );
    assert_eq!(
        overview.total_tokens,
        rollup_sum(records, filter, &prices, |r| r.provider.clone())
    );
    assert_eq!(
        overview.total_tokens,
        rollup_sum(records, filter, &prices, |r| r.project.clone())
    );
    let session_total: i64 = crate::aggregate::top_sessions(records, filter, &prices, usize::MAX)
        .iter()
        .map(|row| row.total_tokens)
        .sum();
    assert_eq!(overview.total_tokens, session_total);
}

/// 把 `Source::ALL` 的每个来源各写一份夹具到临时 home。OpenCode / Hermes / Goose / Cherry Studio 写 sqlite，
/// Cursor Agent 写 token 包装目录下的 jsonl。
pub fn write_all_source_fixtures(home: &std::path::Path) {
    let paths: [(&str, &str); 21] = [
        (".codex/sessions/one.jsonl", "codex.jsonl"),
        (
            ".claude/projects/-Users-zhangyanhua-AI-TradingAgents-CN/04868551-34c3-4588-b984-6ae9a5d95f8a.jsonl",
            "claude.jsonl",
        ),
        (
            ".pi/agent/sessions/--Users-zhangyanhua-workCode-ruoyi-ui-vue3--/s.jsonl",
            "pi.jsonl",
        ),
        (
            ".omp/agent/sessions/-workspace-app/2026-08-31T10-00-00-000Z_01a00000-1111-7000-8000-aaaaaaaaaaaa.jsonl",
            "omp.jsonl",
        ),
        (
            ".kimi/sessions/hash/bd1ab6fc-768d-4cff-b4c4-221a583c3af8/wire.jsonl",
            "kimi-wire.jsonl",
        ),
        (
            ".gemini/tmp/ruoyi-ui-vue3/chats/session-2026-03-07.json",
            "gemini-session.json",
        ),
        (
            ".grok/sessions/%2FUsers%2Fzhangyanhua%2FAI%2FTradingAgents-CN/019fd235/updates.jsonl",
            "grok-updates.jsonl",
        ),
        (".qwen/tmp/hash/logs.json", "qwen-logs.json"),
        (
            ".qwen/projects/-work-qwen/chats/session-1.jsonl",
            "qwen-chats.jsonl",
        ),
        (
            ".copilot/session-state/c0ffee11-2222-4333-8444-555566667777/events.jsonl",
            "copilot-events.jsonl",
        ),
        (
            ".cursor-agent-usage/3ce011d4-33d1-41d0-a16c-f6dc206c47f1.jsonl",
            "cursor-agent.jsonl",
        ),
        (
            ".qoder/projects/-work-qoder/11111111-aaaa-4bbb-8ccc-000000000001.jsonl",
            "qoder.jsonl",
        ),
        (
            ".qoder-cn/projects/-work-qoder-cn/33333333-cccc-4ddd-8eee-000000000003.jsonl",
            "qoder-cn.jsonl",
        ),
        (
            ".cline/data/sessions/sess-cline-1/sess-cline-1.messages.json",
            "cline.messages.json",
        ),
        (
            ".workbuddy/projects/-work-wb/sess-wb-1.jsonl",
            "workbuddy.jsonl",
        ),
        (
            ".codebuddy/projects/-work-cb/sess-cb-1.jsonl",
            "codebuddy.jsonl",
        ),
        (
            ".trae/cli/sessions/2026/10/17/rollout-trae-sess-1.jsonl",
            "trae.jsonl",
        ),
        (
            ".local/share/amp/threads/T-amp-1.json",
            "amp.thread.json",
        ),
        (
            ".openclaw/agents/main/sessions/sess-openclaw-1.jsonl",
            "openclaw.jsonl",
        ),
        (".aider/analytics.jsonl", "aider-analytics.jsonl"),
        (
            ".config/Devin/User/acp-events/sess-windsurf-1.ndjson",
            "windsurf-acp.ndjson",
        ),
    ];
    for (rel, name) in paths {
        let path = home.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, fixture(name)).unwrap();
    }
    let factory = home.join(
        ".factory/sessions/-Users-zhangyanhua-AI-cli/9ab2ca7b-bd30-495b-9434-07892ee0e5e6.settings.json",
    );
    std::fs::create_dir_all(factory.parent().unwrap()).unwrap();
    std::fs::write(&factory, fixture("factory.settings.json")).unwrap();
    let dsh = home.join(".dsh/sessions/--Users-zhangyanhua-AI-pi--/session.jsonl.zstd");
    std::fs::create_dir_all(dsh.parent().unwrap()).unwrap();
    let compressed = zstd::encode_all(fixture("dsh.jsonl").as_bytes(), 0).unwrap();
    std::fs::write(&dsh, compressed).unwrap();
    write_opencode_fixture_db(home);
    write_zcode_fixture_db(home);
    super::write_alma_ingest_db(home);
    super::write_default_hermes_home(home);
    super::write_default_goose_home(home);
    super::write_default_zed_home(home);
    super::write_default_cherry_home(home);
    write_codebuddy_ide_home(home);
    super::write_default_crush_home(home);
    super::write_default_warp_home(home);
    // agy 全量摄取夹具仍放空 `.db`：接通发现 / 检测 / 对账，解析降级为空记录。
    let agy =
        home.join(".gemini/antigravity-cli/conversations/00000000-0000-4000-8000-000000000001.db");
    std::fs::create_dir_all(agy.parent().unwrap()).unwrap();
    std::fs::write(&agy, b"").unwrap();
    let kilo = home.join(".config/Code/User/globalStorage/kilocode.kilo-code/tasks/task-kilo-1");
    std::fs::create_dir_all(&kilo).unwrap();
    std::fs::write(
        kilo.join("ui_messages.json"),
        fixture("kilo.ui_messages.json"),
    )
    .unwrap();
    std::fs::write(
        kilo.join("api_conversation_history.json"),
        fixture("kilo.api_conversation_history.json"),
    )
    .unwrap();
    std::fs::write(
        kilo.join("history_item.json"),
        fixture("kilo.history_item.json"),
    )
    .unwrap();
    let cline_manifest = home.join(".cline/data/sessions/sess-cline-1/sess-cline-1.json");
    std::fs::create_dir_all(cline_manifest.parent().unwrap()).unwrap();
    std::fs::write(&cline_manifest, fixture("cline.manifest.json")).unwrap();
    let roo =
        home.join(".config/Code/User/globalStorage/rooveterinaryinc.roo-cline/tasks/task-roo-1");
    std::fs::create_dir_all(&roo).unwrap();
    std::fs::write(
        roo.join("ui_messages.json"),
        fixture("roo.ui_messages.json"),
    )
    .unwrap();
    std::fs::write(
        roo.join("api_conversation_history.json"),
        fixture("roo.api_conversation_history.json"),
    )
    .unwrap();
    std::fs::write(
        roo.join("history_item.json"),
        fixture("roo.history_item.json"),
    )
    .unwrap();
    let cline_ide =
        home.join(".config/Code/User/globalStorage/saoudrizwan.claude-dev/tasks/task-cline-ide-1");
    std::fs::create_dir_all(&cline_ide).unwrap();
    std::fs::write(
        cline_ide.join("ui_messages.json"),
        fixture("cline_ide.ui_messages.json"),
    )
    .unwrap();
    std::fs::write(
        cline_ide.join("api_conversation_history.json"),
        fixture("cline_ide.api_conversation_history.json"),
    )
    .unwrap();
    std::fs::write(
        cline_ide.join("history_item.json"),
        fixture("cline_ide.history_item.json"),
    )
    .unwrap();
    let continue_session = home.join(".continue/sessions/sess-continue-1.json");
    std::fs::create_dir_all(continue_session.parent().unwrap()).unwrap();
    std::fs::write(&continue_session, fixture("continue.session.json")).unwrap();
    let copilot_chat = home
        .join(".config/Code/User/globalStorage/emptyWindowChatSessions/sess-copilot-chat-1.jsonl");
    std::fs::create_dir_all(copilot_chat.parent().unwrap()).unwrap();
    std::fs::write(&copilot_chat, fixture("copilot-chat.jsonl")).unwrap();
    let kiro = home.join(".kiro/sessions/cli");
    std::fs::create_dir_all(&kiro).unwrap();
    std::fs::write(kiro.join("sess-kiro-1.json"), fixture("kiro.session.json")).unwrap();
    std::fs::write(
        kiro.join("sess-kiro-1.jsonl"),
        fixture("kiro.session.jsonl"),
    )
    .unwrap();
}

fn write_opencode_fixture_db(home: &std::path::Path) {
    let path = home.join(".local/share/opencode/opencode.db");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE message (session_id TEXT NOT NULL, data TEXT NOT NULL);")
        .unwrap();
    let rows: Vec<serde_json::Value> = serde_json::from_str(&fixture("opencode.json")).unwrap();
    for row in rows {
        db.execute(
            "INSERT INTO message (session_id, data) VALUES (?1, ?2)",
            rusqlite::params![
                row["session_id"].as_str().expect("opencode session_id"),
                row["data"].to_string(),
            ],
        )
        .unwrap();
    }
}

pub fn write_codebuddy_ide_home(home: &std::path::Path) {
    let dir = home.join(
        ".config/CodeBuddyExtension/Data/acct/CodeBuddyIDE/ws/history/sess-ide-1/conv-ide-1/messages",
    );
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("msg-0.json"), fixture("codebuddy-ide-user.json")).unwrap();
    std::fs::write(
        dir.join("msg-1.json"),
        fixture("codebuddy-ide-assistant.json"),
    )
    .unwrap();
}

fn write_zcode_fixture_db(home: &std::path::Path) {
    let path = home.join(".zcode/cli/db/db.sqlite");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE message (session_id TEXT NOT NULL, data TEXT NOT NULL);")
        .unwrap();
    let rows: Vec<serde_json::Value> = serde_json::from_str(&fixture("zcode.json")).unwrap();
    for row in rows {
        db.execute(
            "INSERT INTO message (session_id, data) VALUES (?1, ?2)",
            rusqlite::params![
                row["session_id"].as_str().expect("zcode session_id"),
                row["data"].to_string(),
            ],
        )
        .unwrap();
    }
}

pub fn window_rec(
    occurred_at: &str,
    source: crate::domain::Source,
    session_id: &str,
    total: i64,
) -> crate::domain::UsageRecord {
    let mut record = rec(
        occurred_at,
        source,
        "claude-sonnet-5",
        "anthropic",
        "/proj/a",
        session_id,
        total,
    );
    record.native_cost = Some(total as f64 / 1000.0);
    record
}

pub fn assert_opt_f64_eq(a: Option<f64>, b: Option<f64>) {
    match (a, b) {
        (Some(x), Some(y)) => assert!((x - y).abs() < 1e-9, "金额不一致：{x} vs {y}"),
        (None, None) => {}
        (x, y) => panic!("金额 Option 不一致：{x:?} vs {y:?}"),
    }
}

pub fn assert_overview_cost_split_eq(
    sql: &crate::domain::OverviewDto,
    mem: &crate::domain::OverviewDto,
    label: &str,
) {
    assert_opt_f64_eq(sql.cost_breakdown.input, mem.cost_breakdown.input);
    assert_opt_f64_eq(sql.cost_breakdown.output, mem.cost_breakdown.output);
    assert_opt_f64_eq(sql.cost_breakdown.cache_read, mem.cost_breakdown.cache_read);
    assert_opt_f64_eq(
        sql.cost_breakdown.cache_creation,
        mem.cost_breakdown.cache_creation,
    );
    assert_opt_f64_eq(sql.cost_sources.native, mem.cost_sources.native);
    assert_opt_f64_eq(sql.cost_sources.user, mem.cost_sources.user);
    assert_opt_f64_eq(sql.cost_sources.snapshot, mem.cost_sources.snapshot);
    assert_eq!(
        sql.cost_sources.unpriced_records, mem.cost_sources.unpriced_records,
        "{label} unpriced_records"
    );
    assert!(
        (sql.speed_premium_usd - mem.speed_premium_usd).abs() < 1e-9,
        "{label} speed_premium_usd {} vs {}",
        sql.speed_premium_usd,
        mem.speed_premium_usd
    );
    assert_eq!(
        sql.speed_tier_unmet, mem.speed_tier_unmet,
        "{label} speed_tier_unmet"
    );
}

pub fn diverse_prices() -> crate::domain::PriceTable {
    use crate::domain::{PriceEntry, PriceOrigin, PriceTable};
    PriceTable {
        prices: vec![
            PriceEntry {
                model: "gpt-5.1-codex".into(),
                provider: Some("official".into()),
                input: 0.001,
                output: 0.002,
                cache_read: 0.0005,
                cache_creation: 0.003,
                origin: PriceOrigin::User,
                ..Default::default()
            },
            PriceEntry {
                model: "claude-sonnet-5".into(),
                provider: None,
                input: 0.003,
                output: 0.015,
                cache_read: 0.001,
                cache_creation: 0.0,
                origin: PriceOrigin::User,
                ..Default::default()
            },
            PriceEntry {
                model: "gpt-5.5".into(),
                provider: Some("subapi".into()),
                input: 0.02,
                output: 0.0,
                cache_read: 0.0,
                cache_creation: 0.0,
                origin: PriceOrigin::User,
                ..Default::default()
            },
            PriceEntry {
                model: "gpt-5.5".into(),
                provider: None,
                input: 0.01,
                output: 0.0,
                cache_read: 0.0,
                cache_creation: 0.0,
                origin: PriceOrigin::User,
                ..Default::default()
            },
        ],
    }
}

/// 覆盖：多来源、精确/兜底 provider 价格、native_cost、空项目、空模型名、跨来源同名会话。
pub fn diverse_records() -> Vec<crate::domain::UsageRecord> {
    use crate::domain::Source;
    let mut r1 = rec(
        "2026-08-01T10:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/a",
        "s1",
        100,
    );
    r1.input_tokens = 80;
    r1.output_tokens = 10;
    r1.cache_read_tokens = 5;
    r1.cache_creation_tokens = 2;
    r1.reasoning_tokens = 3;

    let mut r2 = rec(
        "2026-08-02T10:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/a",
        "s1",
        50,
    );
    r2.input_tokens = 40;
    r2.output_tokens = 5;
    r2.cache_read_tokens = 3;
    r2.cache_creation_tokens = 1;
    r2.reasoning_tokens = 1;
    r2.native_cost = Some(1.5);

    let mut r3 = rec(
        "2026-08-01T11:00:00Z",
        Source::Claude,
        "claude-sonnet-5",
        "anthropic",
        "/proj/a",
        "s2",
        200,
    );
    r3.input_tokens = 150;
    r3.output_tokens = 50;

    let mut r4 = rec(
        "2026-08-08T10:00:00Z",
        Source::Pi,
        "gpt-5.5",
        "subapi",
        "/proj/b",
        "s3",
        300,
    );
    r4.input_tokens = 100;
    r4.output_tokens = 200;
    r4.native_cost = Some(0.25);

    let mut r5 = rec(
        "2026-08-09T10:00:00Z",
        Source::Pi,
        "gpt-5.5",
        "siliconflow",
        "/proj/b",
        "s4",
        60,
    );
    r5.input_tokens = 60;

    let mut r6 = rec(
        "2026-08-10T10:00:00Z",
        Source::Codex,
        "unknown-model",
        "official",
        "",
        "s5",
        30,
    );
    r6.input_tokens = 30;

    // Factory / droid 只落 provider、不落模型名；独立会话让会话聚合的展示标签也是空模型。
    let mut r7 = rec(
        "2026-08-15T10:00:00Z",
        Source::Factory,
        "",
        "anthropic",
        "/proj/b",
        "s6",
        40,
    );
    r7.input_tokens = 40;

    vec![r1, r2, r3, r4, r5, r6, r7]
}

pub fn local_noon_iso(date: chrono::NaiveDate) -> String {
    local_time_iso(date, 12, 0, 0)
}

/// 建一个在分层计价列加入前就有 `usage_rollup` 的老库，再按正常路径打开升级。
/// 升级用 ALTER TABLE 补列，补出的列排在表尾，物理列序与新建表不同。
pub fn open_db_with_upgraded_rollup(path: &std::path::Path) -> rusqlite::Connection {
    let legacy = rusqlite::Connection::open(path).unwrap();
    legacy
        .execute_batch(
            "CREATE TABLE usage_rollup (
                day TEXT NOT NULL,
                source TEXT NOT NULL,
                model TEXT NOT NULL,
                provider TEXT NOT NULL,
                project TEXT NOT NULL,
                session_id TEXT NOT NULL,
                has_native INTEGER NOT NULL,
                input_tokens INTEGER NOT NULL,
                output_tokens INTEGER NOT NULL,
                cache_read_tokens INTEGER NOT NULL,
                cache_creation_tokens INTEGER NOT NULL,
                reasoning_tokens INTEGER NOT NULL,
                total_tokens INTEGER NOT NULL,
                native_cost REAL NOT NULL DEFAULT 0,
                record_count INTEGER NOT NULL,
                first_at TEXT NOT NULL,
                last_at TEXT NOT NULL,
                file_key TEXT,
                PRIMARY KEY (day, source, session_id, model, provider, project, has_native)
            );",
        )
        .unwrap();
    drop(legacy);
    crate::store::open_db(path.to_string_lossy().as_ref()).unwrap()
}

/// 本地日历日某一时刻 -> UTC RFC3339，用于构造与运行机器时区无关、但仍落在指定
/// 本地日期的测试记录（跨午夜场景需要中午以外的时刻）。
pub fn local_time_iso(date: chrono::NaiveDate, hour: u32, min: u32, sec: u32) -> String {
    use chrono::{Local, Utc};
    let naive = date.and_hms_opt(hour, min, sec).expect("valid time");
    naive
        .and_local_timezone(Local)
        .earliest()
        .or_else(|| naive.and_local_timezone(Local).latest())
        .expect("local time")
        .with_timezone(&Utc)
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn seed_cursor_transcript(
    home: &std::path::Path,
    project_slug: &str,
    session_id: &str,
    content: &str,
) -> std::path::PathBuf {
    let path = home
        .join(".cursor")
        .join("projects")
        .join(project_slug)
        .join("agent-transcripts")
        .join(session_id)
        .join(format!("{session_id}.jsonl"));
    std::fs::create_dir_all(path.parent().expect("parent")).expect("create dirs");
    std::fs::write(&path, content).expect("write transcript");
    path
}

pub fn seed_ai_code_hashes(home: &std::path::Path, rows: &[(&str, &str, i64, &str)]) {
    seed_ai_code_hash_details(
        home,
        &rows
            .iter()
            .map(|(conversation_id, model, timestamp, file_name)| {
                (
                    *conversation_id,
                    *model,
                    *timestamp,
                    *file_name,
                    "composer",
                    "rs",
                )
            })
            .collect::<Vec<_>>(),
    );
}

pub fn seed_ai_code_hash_details(
    home: &std::path::Path,
    rows: &[(&str, &str, i64, &str, &str, &str)],
) {
    let db_path = home.join(".cursor/ai-tracking/ai-code-tracking.db");
    std::fs::create_dir_all(db_path.parent().expect("parent")).expect("create dirs");
    let conn = rusqlite::Connection::open(&db_path).expect("open tracking db");
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS ai_code_hashes (
            hash TEXT,
            source TEXT,
            fileExtension TEXT,
            fileName TEXT,
            requestId TEXT,
            conversationId TEXT,
            timestamp INTEGER,
            createdAt INTEGER,
            model TEXT
        );
        "#,
    )
    .expect("create table");
    for (conversation_id, model, timestamp, file_name, source, extension) in rows {
        conn.execute(
            r#"
            INSERT INTO ai_code_hashes(
                hash, source, fileExtension, fileName, requestId,
                conversationId, timestamp, createdAt, model
            ) VALUES (?1, ?2, ?3, ?4, 'req', ?5, ?6, ?6, ?7)
            "#,
            rusqlite::params![
                format!("hash-{conversation_id}-{file_name}-{source}"),
                source,
                extension,
                file_name,
                conversation_id,
                timestamp,
                model
            ],
        )
        .expect("insert hash");
    }
}

pub fn seed_cursor_subagent(
    home: &std::path::Path,
    project_slug: &str,
    session_id: &str,
    child_id: &str,
    content: &str,
) -> std::path::PathBuf {
    let path = home
        .join(".cursor")
        .join("projects")
        .join(project_slug)
        .join("agent-transcripts")
        .join(session_id)
        .join("subagents")
        .join(format!("{child_id}.jsonl"));
    std::fs::create_dir_all(path.parent().expect("parent")).expect("create dirs");
    std::fs::write(&path, content).expect("write subagent");
    path
}
