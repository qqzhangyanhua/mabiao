use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, NaiveDate};
use rusqlite::params;

use crate::conversation;
use crate::domain::{
    ConversationQuery, EngineCommand, PriceEntry, PriceOrigin, PriceTable, Source, WorkNotesDto,
    WorkNotesGate, WorkNotesHistoryQuery, WorkNotesJobStatus, WorkNotesParams, WorkNotesPreviewDto,
    WorkNotesRange, WorkNotesRangeKind, WorkNotesSessionParams, WorkNotesSessionRef,
};
use crate::test_support::*;
use crate::work_notes::{self, EngineRunner, ScriptedRunner, WorkNotesJob};

fn day(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("valid date")
}

fn now_on(date: NaiveDate) -> DateTime<Local> {
    let naive = date.and_hms_opt(15, 0, 0).expect("valid time");
    naive
        .and_local_timezone(Local)
        .earliest()
        .or_else(|| naive.and_local_timezone(Local).latest())
        .expect("local time")
}

/// 固定「现在」为 2026-08-19（周三）：本周至今是 8/17 一 00:00 到此刻，不是上一个已结束周。
fn now() -> DateTime<Local> {
    now_on(day(2026, 8, 19))
}

fn map_json(summary: &str) -> String {
    serde_json::json!({ "summary": summary }).to_string()
}

fn reduce_json() -> String {
    serde_json::json!({
        "headline": "本周主线是修统计口径",
        "entries": [
            {"title": "压缩会话输入", "detail": "把长对话压到短摘要", "project": "statistics"},
            {"title": "只读调用 Codex", "detail": "用 ephemeral 跑总结", "project": "statistics"},
            {"title": "硬数字同屏", "detail": "会话数和 token 一起展示", "project": "statistics"}
        ],
        "closing": "下周继续补区间和引擎"
    })
    .to_string()
}

fn replies(maps: &[&str], reduce: &[&str]) -> ScriptedRunner {
    ScriptedRunner::succeeding(maps.iter().copied(), reduce.iter().copied())
}

struct Harness {
    conn: TestConnection,
    home: tempfile::TempDir,
    app_dir: tempfile::TempDir,
    runner: ScriptedRunner,
    prices: PriceTable,
    job: WorkNotesJob,
}

impl Harness {
    fn new(runner: ScriptedRunner) -> Self {
        Self {
            conn: TestConnection::new(store::open_memory().unwrap()),
            home: tempfile::tempdir().unwrap(),
            app_dir: tempfile::tempdir().unwrap(),
            runner,
            prices: PriceTable::default(),
            job: WorkNotesJob::new(),
        }
    }

    fn with_prices(mut self, prices: PriceTable) -> Self {
        self.prices = prices;
        self
    }

    fn work_dir(&self) -> PathBuf {
        self.app_dir.path().join("work-notes-engine")
    }

    fn build(&self) -> WorkNotesDto {
        self.try_build(WorkNotesRange::this_week(), false).unwrap()
    }

    fn try_build(&self, range: WorkNotesRange, confirmed: bool) -> Result<WorkNotesDto, String> {
        self.try_build_with(range, confirmed, "codex", None)
    }

    fn try_build_with(
        &self,
        range: WorkNotesRange,
        confirmed: bool,
        engine_id: &str,
        model: Option<&str>,
    ) -> Result<WorkNotesDto, String> {
        self.try_params_at(
            WorkNotesParams {
                range,
                extra_instructions: String::new(),
                engine: engine_id.to_string(),
                model: model.unwrap_or("").to_string(),
                confirmed,
                sessions: Vec::new(),
                language: String::new(),
            },
            now(),
        )
    }

    fn try_params(&self, params: WorkNotesParams) -> Result<WorkNotesDto, String> {
        self.try_params_at(params, now())
    }

    fn try_params_at(
        &self,
        params: WorkNotesParams,
        at: DateTime<Local>,
    ) -> Result<WorkNotesDto, String> {
        work_notes::generate(
            &self.conn,
            self.home.path(),
            &self.prices,
            &params,
            at,
            &self.runner,
            self.app_dir.path(),
            &self.job,
        )
    }

    fn preview(&self, range: WorkNotesRange) -> Result<WorkNotesPreviewDto, String> {
        self.preview_params(WorkNotesParams {
            range,
            extra_instructions: String::new(),
            engine: String::new(),
            model: String::new(),
            confirmed: false,
            sessions: Vec::new(),
            language: String::new(),
        })
    }

    fn preview_params(&self, params: WorkNotesParams) -> Result<WorkNotesPreviewDto, String> {
        work_notes::preview(&self.conn.get(), &self.prices, &params, now())
    }

    fn set_revision(&self, session_id: &str, revision: &str) {
        self.conn
            .get()
            .execute(
                "UPDATE conversation_sessions SET source_revision = ?1 WHERE session_id = ?2",
                params![revision, session_id],
            )
            .unwrap();
    }

    fn map_count(&self) -> usize {
        map_count(self)
    }

    fn reduce_stdin(&self) -> Vec<String> {
        self.runner
            .recorded()
            .into_iter()
            .filter(|cmd| {
                cmd.args
                    .iter()
                    .any(|arg| arg.ends_with("reduce.schema.json"))
                    || cmd.stdin.contains("下面是一段时间内各会话的一句话摘要")
                    || cmd.stdin.contains("Below are one-sentence summaries")
            })
            .map(|cmd| cmd.stdin)
            .collect()
    }

    fn summarize(
        &self,
        source: &str,
        session_id: &str,
        engine_id: &str,
    ) -> Result<Vec<crate::domain::WorkNotesSessionSummary>, String> {
        work_notes::summarize_session(
            &self.conn,
            self.home.path(),
            &WorkNotesSessionParams {
                source: source.to_string(),
                session_id: session_id.to_string(),
                engine: engine_id.to_string(),
                model: String::new(),
                language: String::new(),
            },
            now(),
            &self.runner,
            self.app_dir.path(),
            &self.job,
        )
    }

    fn insert_session(&self, seed: SeedSession) {
        self.insert_named("codex", Source::Codex, seed);
    }

    fn insert_named(&self, source: &str, usage: Source, seed: SeedSession) {
        let started_at = local_time_iso(seed.started, seed.hour, 0, 0);
        let ended_at = local_time_iso(seed.started, seed.hour + 1, 0, 0);
        let source_path = self.write_seed_source_file(source, &seed, &started_at);
        let source_file = source_path.to_string_lossy().to_string();
        let metadata = std::fs::metadata(&source_path).unwrap();
        let revision = if source == "grok" {
            let summary = source_path.with_file_name("summary.json");
            format!(
                "{}:{}",
                conversation::regular_source_revision(&source_path).unwrap(),
                ingest::content_fingerprint(&summary)
            )
        } else {
            conversation::regular_source_revision(&source_path).unwrap()
        };
        let conn = self.conn.get();
        conn.execute(
            r#"
                INSERT INTO conversation_sessions(
                    source, session_id, title, project, model, started_at, ended_at,
                    source_file, capabilities_json, support_status, file_available,
                    source_file_size, adapter_version, source_revision,
                    is_top_level, event_index_generation, event_index_dirty, event_count
                ) VALUES(?1, ?2, ?3, ?4, '', ?5, ?6, ?7, '[]', 'ok', 1, ?8, ?9, ?10, 1, 1, 0, ?11)
                "#,
            params![
                source,
                seed.session_id,
                seed.title,
                seed.project,
                started_at,
                ended_at,
                source_file,
                metadata.len() as i64,
                conversation::CONVERSATION_ADAPTER_VERSION,
                revision,
                seed.events.len() as i64,
            ],
        )
        .unwrap();
        conn.execute(
            r#"
                INSERT INTO conversation_session_files(
                    source, session_id, source_file, source_file_size, adapter_version, source_revision
                ) VALUES(?1, ?2, ?3, ?4, ?5, ?6)
                "#,
            params![
                source,
                seed.session_id,
                source_file,
                metadata.len() as i64,
                conversation::CONVERSATION_ADAPTER_VERSION,
                revision,
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO conversation_files(path) VALUES(?1)",
            params![source_file],
        )
        .unwrap();
        let file_id: i64 = conn
            .query_row(
                "SELECT file_id FROM conversation_files WHERE path = ?1",
                params![source_file],
                |row| row.get(0),
            )
            .unwrap();
        for (sequence, event) in seed.events.iter().enumerate() {
            let event_id = format!("{}-{sequence}", seed.session_id);
            conn.execute(
                r#"
                    INSERT INTO conversation_events(
                        source, session_id, event_id, sequence, file_id, source_sequence,
                        kind, actor, name, occurred_at, occurred_at_sort, text,
                        attachments_json, capability_status, content_status,
                        identity_hash, identity_occurrence, index_generation
                    ) VALUES(
                        ?1, ?2, ?3, ?4, ?5, ?4,
                        ?6, ?7, ?8, ?9, ?9, ?10,
                        '[]', 'complete', ?11,
                        ?3, 0, 1
                    )
                    "#,
                params![
                    source,
                    seed.session_id,
                    event_id,
                    sequence as i64,
                    file_id,
                    event.kind,
                    event.actor,
                    event.name,
                    started_at,
                    event.text,
                    event.content_status,
                ],
            )
            .unwrap();
        }
        if seed.tokens > 0 {
            store::insert_records(
                &conn,
                &[rec(
                    &started_at,
                    usage,
                    "gpt-5.1-codex",
                    "official",
                    seed.project,
                    seed.session_id,
                    seed.tokens,
                )],
            )
            .unwrap();
        }
    }

    fn write_seed_source_file(
        &self,
        source: &str,
        seed: &SeedSession,
        started_at: &str,
    ) -> PathBuf {
        let path = match source {
            "grok" => self.home.path().join(format!(
                ".grok/sessions/proj/{}/updates.jsonl",
                seed.session_id
            )),
            "gemini" => self.home.path().join(format!(
                ".gemini/tmp/work-notes/{}/session.json",
                seed.session_id
            )),
            "opencode" => self.home.path().join(format!(
                ".local/share/opencode/storage/{}.json",
                seed.session_id
            )),
            "cursor_agent" => self.home.path().join(format!(
                ".cursor/projects/Users-me-real-project/agent-transcripts/{0}/{0}.jsonl",
                seed.session_id
            )),
            _ => self.home.path().join(format!(
                ".codex/sessions/2026/08/rollout-{}.jsonl",
                seed.session_id
            )),
        };
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let body = if source == "codex" {
            let mut lines = vec![serde_json::json!({
                "type": "session_meta",
                "timestamp": started_at,
                "payload": {"id": seed.session_id, "cwd": seed.project, "model_provider": "openai"}
            })
            .to_string()];
            for event in seed.events {
                if event.kind == "message" {
                    let role = event.actor.unwrap_or("user");
                    let content_type = if role == "user" {
                        "input_text"
                    } else {
                        "output_text"
                    };
                    lines.push(
                        serde_json::json!({
                            "type": "response_item",
                            "timestamp": started_at,
                            "payload": {
                                "type": "message",
                                "role": role,
                                "content": [{"type": content_type, "text": event.text.as_deref().unwrap_or("")}]
                            }
                        })
                        .to_string(),
                    );
                } else if event.kind == "tool_call" {
                    lines.push(
                        serde_json::json!({
                            "type": "response_item",
                            "timestamp": started_at,
                            "payload": {
                                "type": "function_call",
                                "name": event.name.unwrap_or("Tool"),
                                "arguments": "{}",
                                "call_id": "call-seed"
                            }
                        })
                        .to_string(),
                    );
                }
            }
            format!("{}\n", lines.join("\n"))
        } else {
            String::new()
        };
        std::fs::write(&path, body).unwrap();
        path
    }
}

struct SeedSession<'a> {
    session_id: &'a str,
    title: &'a str,
    project: &'a str,
    started: NaiveDate,
    hour: u32,
    tokens: i64,
    events: &'a [SeedEvent],
}

struct SeedEvent {
    kind: &'static str,
    actor: Option<&'static str>,
    name: Option<&'static str>,
    text: Option<String>,
    content_status: &'static str,
}

fn user_msg(text: impl Into<String>) -> SeedEvent {
    SeedEvent {
        kind: "message",
        actor: Some("user"),
        name: None,
        text: Some(text.into()),
        content_status: "complete",
    }
}

fn assistant_msg(text: impl Into<String>) -> SeedEvent {
    SeedEvent {
        kind: "message",
        actor: Some("assistant"),
        name: None,
        text: Some(text.into()),
        content_status: "complete",
    }
}

fn tool_call(name: &'static str) -> SeedEvent {
    SeedEvent {
        kind: "tool_call",
        actor: Some("tool"),
        name: Some(name),
        text: None,
        content_status: "complete",
    }
}

fn eligible_events() -> Vec<SeedEvent> {
    vec![
        user_msg("先把口径对齐"),
        user_msg("再把压缩规则写死"),
        assistant_msg("已经按 4 到 6k 压好了"),
        tool_call("Edit"),
        tool_call("Edit"),
        tool_call("Bash"),
    ]
}

fn seed_eligible(h: &Harness, session_id: &str, project: &str) {
    seed_eligible_at(h, session_id, "对齐口径", project, day(2026, 8, 18), 10);
}

fn seed_eligible_at(
    h: &Harness,
    session_id: &str,
    title: &str,
    project: &str,
    started: NaiveDate,
    hour: u32,
) {
    let events = eligible_events();
    h.insert_session(SeedSession {
        session_id,
        title,
        project,
        started,
        hour,
        tokens: 2000,
        events: &events,
    });
}

fn seed_eligible_n(h: &Harness, n: usize) {
    let events = eligible_events();
    for index in 0..n {
        let session_id = format!("bulk-{index}");
        h.insert_session(SeedSession {
            session_id: &session_id,
            title: "对齐口径",
            project: "/proj/statistics",
            started: day(2026, 8, 18),
            hour: 10,
            tokens: 2000,
            events: &events,
        });
    }
}

fn assert_codex_switches(cmd: &EngineCommand, work_dir: &Path) {
    assert_eq!(cmd.program, "codex");
    assert_eq!(cmd.cwd, work_dir);
    assert!(
        cmd.args.windows(2).any(|pair| pair == ["-a", "never"]),
        "缺禁审批：{:?}",
        cmd.args
    );
    assert!(
        cmd.args.windows(2).any(|pair| pair == ["-s", "read-only"]),
        "缺只读沙箱：{:?}",
        cmd.args
    );
    assert!(
        cmd.args.iter().any(|arg| arg == "--ephemeral"),
        "缺 --ephemeral：{:?}",
        cmd.args
    );
    assert!(
        cmd.args.iter().any(|arg| arg == "--json"),
        "缺 --json：{:?}",
        cmd.args
    );
    let schema_at = cmd
        .args
        .iter()
        .position(|arg| arg == "--output-schema")
        .expect("缺 --output-schema");
    let schema = Path::new(&cmd.args[schema_at + 1]);
    assert!(
        schema.starts_with(work_dir),
        "schema 不在专用工作目录：{schema:?} cwd={work_dir:?}"
    );
    assert_eq!(cmd.args.last().map(String::as_str), Some("-"));
}

fn assert_claude_switches(cmd: &EngineCommand, work_dir: &Path) {
    assert_eq!(cmd.program, "claude");
    assert_eq!(cmd.cwd, work_dir);
    assert!(
        cmd.args.iter().any(|arg| arg == "-p"),
        "缺 -p：{:?}",
        cmd.args
    );
    assert!(
        cmd.args.iter().any(|arg| arg == "--no-session-persistence"),
        "缺 --no-session-persistence：{:?}",
        cmd.args
    );
    let tools_at = cmd
        .args
        .iter()
        .position(|arg| arg == "--tools")
        .expect("缺 --tools");
    assert_eq!(
        cmd.args.get(tools_at + 1).map(String::as_str),
        Some(""),
        "禁工具必须是空字符串：{:?}",
        cmd.args
    );
    let schema_at = cmd
        .args
        .iter()
        .position(|arg| arg == "--json-schema")
        .expect("缺 --json-schema");
    let schema = cmd.args.get(schema_at + 1).expect("缺 json-schema 内容");
    assert!(
        schema.contains("\"type\""),
        "json-schema 应是 JSON：{schema}"
    );
}

fn looks_like_uuid(value: &str) -> bool {
    let parts: Vec<_> = value.split('-').collect();
    parts.len() == 5
        && parts[0].len() == 8
        && parts[1].len() == 4
        && parts[2].len() == 4
        && parts[3].len() == 4
        && parts[4].len() == 12
        && value.chars().all(|ch| ch.is_ascii_hexdigit() || ch == '-')
}

fn pinned_session_id(cmd: &EngineCommand) -> Option<&str> {
    let at = cmd
        .args
        .iter()
        .position(|arg| arg == "-s" || arg == "--session-id")?;
    cmd.args.get(at + 1).map(String::as_str)
}

fn prompt_of(cmd: &EngineCommand) -> String {
    if !cmd.stdin.is_empty() {
        return cmd.stdin.clone();
    }
    if let Some(at) = cmd
        .args
        .iter()
        .position(|arg| arg == "-p" || arg == "--single")
    {
        if let Some(next) = cmd.args.get(at + 1) {
            if !next.starts_with('-') {
                return next.clone();
            }
        }
    }
    cmd.args
        .iter()
        .rev()
        .find(|arg| {
            arg.contains("请用一句中文概括")
                || arg.contains("下面是一段时间内")
                || arg.contains("Summarize the session below")
                || arg.contains("Below are one-sentence summaries")
        })
        .cloned()
        .unwrap_or_default()
}

fn is_map_command(cmd: &EngineCommand) -> bool {
    cmd.args.iter().any(|arg| arg.ends_with("map.schema.json"))
        || prompt_of(cmd).contains("请用一句中文概括")
        || prompt_of(cmd).contains("Summarize the session below")
}

fn assert_grok_switches(cmd: &EngineCommand, work_dir: &Path) {
    assert_eq!(cmd.program, "grok");
    assert_eq!(cmd.cwd, work_dir);
    assert!(
        cmd.args.iter().any(|arg| arg == "-p"),
        "缺 -p：{:?}",
        cmd.args
    );
    let schema_at = cmd
        .args
        .iter()
        .position(|arg| arg == "--json-schema")
        .expect("缺 --json-schema");
    let schema = cmd.args.get(schema_at + 1).expect("缺 json-schema 内容");
    assert!(
        schema.contains("\"type\""),
        "json-schema 应是 JSON：{schema}"
    );
    let denied_at = cmd
        .args
        .iter()
        .position(|arg| arg == "--disallowed-tools")
        .expect("缺 --disallowed-tools");
    let denied = cmd
        .args
        .get(denied_at + 1)
        .expect("缺 disallowed-tools 内容");
    assert!(
        !denied.is_empty(),
        "--disallowed-tools 不能为空：{:?}",
        cmd.args
    );
    let session_id = pinned_session_id(cmd).expect("grok 必须钉 session id");
    assert!(
        looks_like_uuid(session_id),
        "session id 必须是 UUID：{session_id}"
    );
}

fn assert_cursor_agent_switches(cmd: &EngineCommand, work_dir: &Path) {
    assert_eq!(cmd.program, "cursor-agent");
    assert_eq!(cmd.cwd, work_dir);
    assert!(
        cmd.args.iter().any(|arg| arg == "-p"),
        "缺 -p：{:?}",
        cmd.args
    );
    assert!(
        cmd.args.windows(2).any(|pair| pair == ["--mode", "ask"]),
        "缺 --mode ask：{:?}",
        cmd.args
    );
    assert!(
        !cmd.args
            .iter()
            .any(|arg| arg == "--json-schema" || arg == "--output-schema"),
        "cursor-agent 没有结构化输出开关：{:?}",
        cmd.args
    );
    assert!(
        pinned_session_id(cmd).is_none(),
        "cursor-agent 不得靠 session id 判定：{:?}",
        cmd.args
    );
    let prompt = prompt_of(cmd);
    assert!(
        prompt.contains("只输出 JSON"),
        "无 schema 时必须靠 prompt 约束：{prompt}"
    );
}

#[test]
fn today_is_local_midnight_to_now() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible_at(
        &h,
        "yesterday",
        "昨天的活",
        "/proj/old",
        day(2026, 8, 18),
        10,
    );
    seed_eligible_at(
        &h,
        "this-morning",
        "今天上午",
        "/proj/statistics",
        day(2026, 8, 19),
        10,
    );
    seed_eligible_at(
        &h,
        "tonight",
        "今晚的活",
        "/proj/statistics",
        day(2026, 8, 19),
        16,
    );
    let dto = h.try_build(WorkNotesRange::today(), false).unwrap();
    assert_eq!(dto.range_kind, WorkNotesRangeKind::Today);
    assert_eq!(dto.start_date, "2026-08-19");
    assert_eq!(dto.end_date, "2026-08-19");
    assert!(dto.has_data);
    let stdin = map_stdin(&h);
    assert!(stdin.contains("今天上午"), "{stdin}");
    assert!(!stdin.contains("昨天的活"), "{stdin}");
    assert!(!stdin.contains("今晚的活"), "{stdin}");
}

#[test]
fn this_week_is_monday_to_now_not_last_completed_week() {
    let h = Harness::new(replies(&[], &[]));
    let events = eligible_events();
    h.insert_session(SeedSession {
        session_id: "last-week",
        title: "上周的活",
        project: "/Users/me/old",
        started: day(2026, 8, 16),
        hour: 10,
        tokens: 2000,
        events: &events,
    });
    let dto = h.build();
    assert_eq!(dto.range_kind, WorkNotesRangeKind::ThisWeek);
    assert_eq!(dto.start_date, "2026-08-17");
    assert_eq!(dto.end_date, "2026-08-19");
    assert!(!dto.has_data);
    assert!(h.runner.recorded().is_empty());
}

#[test]
fn empty_range_does_not_call_engine() {
    let h = Harness::new(replies(&[], &[]));
    let dto = h.build();
    assert!(!dto.has_data);
    assert_eq!(dto.skipped_sparse, 0);
    assert!(dto.entries.is_empty());
    assert!(h.runner.recorded().is_empty());
}

#[test]
fn sparse_sessions_are_skipped_and_counted() {
    let h = Harness::new(replies(&[], &[]));
    let few_events = [user_msg("hi"), assistant_msg("ok")];
    h.insert_session(SeedSession {
        session_id: "few-events",
        title: "误触",
        project: "/Users/me/a",
        started: day(2026, 8, 18),
        hour: 10,
        tokens: 5000,
        events: &few_events,
    });
    let few_tokens = eligible_events();
    h.insert_session(SeedSession {
        session_id: "few-tokens",
        title: "一句话",
        project: "/Users/me/b",
        started: day(2026, 8, 18),
        hour: 11,
        tokens: 500,
        events: &few_tokens,
    });
    let dto = h.build();
    assert!(!dto.has_data);
    assert_eq!(dto.skipped_sparse, 2);
    assert!(h.runner.recorded().is_empty());
}

#[test]
fn session_prompt_is_compressed_and_project_is_directory_name() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    let first = format!("HEAD{}TAIL", "X".repeat(1500));
    let last = format!("ASSIST-HEAD{}ASSIST-TAIL", "Y".repeat(1500));
    let mut events = vec![user_msg(first)];
    for i in 0..12 {
        events.push(user_msg(format!("MID{i:02}{}", "m".repeat(300))));
    }
    events.push(assistant_msg(last));
    events.push(SeedEvent {
        kind: "message",
        actor: Some("user"),
        name: None,
        text: Some("DEFERRED_SECRET".into()),
        content_status: "deferred",
    });
    events.extend([
        tool_call("Edit"),
        tool_call("Edit"),
        tool_call("Bash"),
        tool_call("Edit"),
    ]);
    h.insert_session(SeedSession {
        session_id: "long",
        title: "长会话",
        project: "/Users/someone/src/statistics",
        started: day(2026, 8, 18),
        hour: 10,
        tokens: 4000,
        events: &events,
    });
    let dto = h.build();
    assert!(dto.has_data);
    let commands = h.runner.recorded();
    let map_cmd = commands
        .iter()
        .find(|cmd| cmd.args.iter().any(|arg| arg.ends_with("map.schema.json")))
        .expect("map command");
    assert!(
        map_cmd.stdin.contains("项目：statistics"),
        "项目必须是目录名：{}",
        map_cmd.stdin
    );
    assert!(
        !map_cmd.stdin.contains("/Users/someone"),
        "不得发送绝对路径：{}",
        map_cmd.stdin
    );
    assert!(map_cmd.stdin.contains("HEAD"));
    assert!(!map_cmd.stdin.contains("TAIL"));
    assert!(map_cmd.stdin.contains("MID00"));
    assert!(map_cmd.stdin.contains("MID09"));
    assert!(!map_cmd.stdin.contains("MID10"));
    assert!(!map_cmd.stdin.contains("MID11"));
    assert!(map_cmd.stdin.contains("ASSIST-HEAD"));
    assert!(!map_cmd.stdin.contains("ASSIST-TAIL"));
    assert!(!map_cmd.stdin.contains("DEFERRED_SECRET"));
    assert!(
        map_cmd.stdin.contains("Edit×3") && map_cmd.stdin.contains("Bash×1"),
        "工具统计：{}",
        map_cmd.stdin
    );
    let chars = map_cmd.stdin.chars().count();
    assert!(chars <= 6000, "单会话必须压在 6k 字符内，实际 {chars}");
}

#[test]
fn codex_command_is_readonly_no_approval_ephemeral_in_dedicated_workdir() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/Users/me/src/statistics");
    let dto = h.build();
    assert!(dto.has_data);
    let work_dir = h.work_dir();
    let commands = h.runner.recorded();
    assert!(
        commands.len() >= 2,
        "至少一次 map、一次 reduce，实际 {}",
        commands.len()
    );
    for cmd in &commands {
        assert_codex_switches(cmd, &work_dir);
    }
    assert!(work_dir.join("map.schema.json").is_file());
    assert!(work_dir.join("reduce.schema.json").is_file());
}

#[test]
fn claude_command_is_print_no_persist_no_tools_json_schema() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/Users/me/src/statistics");
    let dto = h
        .try_build_with(WorkNotesRange::this_week(), false, "claude", None)
        .unwrap();
    assert!(dto.has_data);
    let work_dir = h.work_dir();
    let commands = h.runner.recorded();
    assert!(
        commands.len() >= 2,
        "至少一次 map、一次 reduce，实际 {}",
        commands.len()
    );
    for cmd in &commands {
        assert_claude_switches(cmd, &work_dir);
        assert!(
            !cmd.args.iter().any(|arg| arg == "--model"),
            "未指定模型时不应带 --model：{:?}",
            cmd.args
        );
    }
}

#[test]
fn switching_engine_uses_the_matching_profile() {
    let h = Harness::new(replies(
        &[&map_json("摘要"), &map_json("摘要")],
        &[&reduce_json(), &reduce_json()],
    ));
    seed_eligible(&h, "ok", "/proj/statistics");
    let first = h
        .try_build_with(WorkNotesRange::this_week(), false, "codex", None)
        .unwrap();
    h.job.finish(Ok(first)).unwrap();
    h.try_build_with(WorkNotesRange::this_week(), false, "claude", Some("sonnet"))
        .unwrap();
    let commands = h.runner.recorded();
    assert_eq!(commands.len(), 4, "{commands:?}");
    let work_dir = h.work_dir();
    for cmd in &commands[..2] {
        assert_codex_switches(cmd, &work_dir);
    }
    for cmd in &commands[2..] {
        assert_claude_switches(cmd, &work_dir);
        assert!(
            cmd.args
                .windows(2)
                .any(|pair| pair == ["--model", "sonnet"]),
            "换引擎后应带上指定模型：{:?}",
            cmd.args
        );
    }
}

#[test]
fn unknown_engine_is_rejected_before_spawn() {
    let h = Harness::new(replies(&[], &[]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let error = h
        .try_build_with(WorkNotesRange::this_week(), false, "nope", None)
        .unwrap_err();
    assert!(error.contains("未知"), "{error}");
    assert!(h.runner.recorded().is_empty());
}

#[test]
fn extra_bin_dirs_include_user_local_and_homebrew() {
    let dirs = work_notes::extra_bin_dirs();
    let as_str: Vec<String> = dirs
        .iter()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .collect();
    assert!(
        as_str.iter().any(|p| p.ends_with(".local/bin")),
        "{as_str:?}"
    );
    assert!(
        as_str.iter().any(|p| p.ends_with(".cargo/bin")),
        "{as_str:?}"
    );
    if cfg!(target_os = "macos") {
        assert!(
            as_str.iter().any(|p| p == "/opt/homebrew/bin"),
            "{as_str:?}"
        );
    }
}

#[test]
fn merge_search_dirs_appends_new_extras_only() {
    let merged = work_notes::merge_search_dirs(
        [PathBuf::from("/usr/bin"), PathBuf::from("/bin")],
        [
            PathBuf::from("/usr/bin"),
            PathBuf::from("/opt/homebrew/bin"),
        ],
    );
    assert_eq!(
        merged,
        vec![
            PathBuf::from("/usr/bin"),
            PathBuf::from("/bin"),
            PathBuf::from("/opt/homebrew/bin")
        ]
    );
}

#[test]
fn which_finds_program_in_later_search_dir() {
    let root = tempfile::tempdir().unwrap();
    let empty = root.path().join("empty");
    let extra = root.path().join("extra");
    std::fs::create_dir_all(&empty).unwrap();
    std::fs::create_dir_all(&extra).unwrap();
    let bin = extra.join("claude");
    std::fs::write(&bin, b"ok").unwrap();
    let found = work_notes::which_in_dirs("claude", &[empty, extra]);
    assert_eq!(found.as_deref(), Some(bin.as_path()));
}

#[test]
fn extra_dirs_can_see_user_local_cli_when_path_is_stripped() {
    let Some(home) = dirs::home_dir() else {
        return;
    };
    let home_bin = home.join(".local/bin/claude");
    if !home_bin.is_file() {
        return;
    }
    let found = work_notes::which_in_dirs("claude", &work_notes::extra_bin_dirs());
    assert_eq!(found.as_deref(), Some(home_bin.as_path()));
}

#[test]
fn detect_marks_missing_cli_uninstalled() {
    let rows = work_notes::detect_with(
        |name| (name == "claude").then(|| PathBuf::from("/bin/claude")),
        |path| Ok(format!("ver-{}", path.display())),
    );
    assert_eq!(rows.len(), 7);
    let claude = rows.iter().find(|row| row.id == "claude").unwrap();
    assert!(claude.installed);
    assert_eq!(claude.version.as_deref(), Some("ver-/bin/claude"));
    assert!(!claude.writes_session_dir);
    let codex = rows.iter().find(|row| row.id == "codex").unwrap();
    assert!(!codex.installed);
    assert!(codex.version.is_none());
    assert!(!codex.writes_session_dir);
    let grok = rows.iter().find(|row| row.id == "grok").unwrap();
    assert!(!grok.installed);
    assert!(grok.writes_session_dir);
    let cursor = rows.iter().find(|row| row.id == "cursor-agent").unwrap();
    assert!(!cursor.installed);
    assert!(cursor.writes_session_dir);
    let gemini = rows.iter().find(|row| row.id == "gemini").unwrap();
    assert!(!gemini.installed);
    assert!(gemini.writes_session_dir);
    let opencode = rows.iter().find(|row| row.id == "opencode").unwrap();
    assert!(!opencode.installed);
    assert!(opencode.writes_session_dir);
    let qwen = rows.iter().find(|row| row.id == "qwen").unwrap();
    assert!(!qwen.installed);
    assert!(!qwen.writes_session_dir);
}

#[test]
fn parses_schema_json() {
    let h = Harness::new(replies(&[&map_json("修口径")], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let dto = h.build();
    assert_eq!(dto.headline, "本周主线是修统计口径");
    assert_eq!(dto.entries.len(), 3);
    assert_eq!(dto.entries[0].title, "压缩会话输入");
    assert_eq!(dto.closing, "下周继续补区间和引擎");
    assert_eq!(dto.session_count, 1);
    assert_eq!(dto.project_count, 1);
    assert_eq!(dto.active_days, 1);
    assert_eq!(dto.total_tokens, 2000);
    assert_eq!(dto.skipped_sparse, 0);
}

#[test]
fn parses_fenced_json_block() {
    let fenced = format!("好的，结果如下：\n```json\n{}\n```\n完", reduce_json());
    let h = Harness::new(replies(&[&map_json("修口径")], &[&fenced]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let dto = h.build();
    assert_eq!(dto.headline, "本周主线是修统计口径");
    assert_eq!(dto.entries.len(), 3);
}

#[test]
fn retries_once_then_parses() {
    let h = Harness::new(replies(
        &[&map_json("修口径")],
        &["这不是 JSON", &reduce_json()],
    ));
    seed_eligible(&h, "ok", "/proj/statistics");
    let dto = h.build();
    assert_eq!(dto.headline, "本周主线是修统计口径");
    assert_eq!(h.runner.recorded().len(), 3);
}

#[test]
fn degrades_to_plain_text_after_retry_fails() {
    let h = Harness::new(replies(
        &[&map_json("修口径")],
        &["完全无法解析的散文", "还是不行的散文 RAW_FALLBACK"],
    ));
    seed_eligible(&h, "ok", "/proj/statistics");
    let dto = h.build();
    assert!(dto.has_data);
    assert_eq!(dto.entries.len(), 1);
    assert!(
        dto.entries[0].detail.contains("RAW_FALLBACK"),
        "{:?}",
        dto.entries
    );
    assert_eq!(h.runner.recorded().len(), 3);
}

/// grok 有时把结构化输出包在顶层 `text` 字段里（字符串值）。
/// 例如：`{ "text": "{\"headline\":\"...\",\"entries\":[...],\"closing\":\"...\"}" }`
#[test]
fn parses_grok_text_field_wrapping_reduce_json() {
    let wrapped = serde_json::json!({ "text": reduce_json() }).to_string();
    let h = Harness::new(replies(&[&map_json("修口径")], &[&wrapped]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let dto = h.build();
    assert_eq!(dto.headline, "本周主线是修统计口径");
    assert_eq!(dto.entries.len(), 3);
    assert_eq!(dto.closing, "下周继续补区间和引擎");
}

/// grok map phase 同理：`{ "text": "{\"summary\":\"...\"}" }`
#[test]
fn parses_grok_text_field_wrapping_map_json() {
    let wrapped_map = serde_json::json!({ "text": map_json("修口径") }).to_string();
    let h = Harness::new(replies(&[&wrapped_map], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let dto = h.build();
    assert_eq!(dto.headline, "本周主线是修统计口径");
    assert_eq!(dto.entries.len(), 3);
}

#[test]
fn skipped_sparse_still_counted_when_other_sessions_summarize() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let tiny = [user_msg("?"), assistant_msg(".")];
    h.insert_session(SeedSession {
        session_id: "tiny",
        title: "误触",
        project: "/proj/other",
        started: day(2026, 8, 18),
        hour: 12,
        tokens: 80,
        events: &tiny,
    });
    let dto = h.build();
    assert!(dto.has_data);
    assert_eq!(dto.skipped_sparse, 1);
}

fn map_stdin(h: &Harness) -> String {
    h.runner
        .recorded()
        .into_iter()
        .find(|cmd| cmd.args.iter().any(|arg| arg.ends_with("map.schema.json")))
        .map(|cmd| cmd.stdin)
        .unwrap_or_default()
}

#[test]
fn this_month_is_first_to_now_not_last_completed_month() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible_at(
        &h,
        "last-month",
        "上月的活",
        "/proj/old",
        day(2026, 7, 31),
        10,
    );
    seed_eligible_at(
        &h,
        "in-month",
        "本月的活",
        "/proj/statistics",
        day(2026, 8, 1),
        10,
    );
    seed_eligible_at(
        &h,
        "tonight",
        "今晚的活",
        "/proj/statistics",
        day(2026, 8, 19),
        16,
    );
    let dto = h.try_build(WorkNotesRange::this_month(), false).unwrap();
    assert_eq!(dto.range_kind, WorkNotesRangeKind::ThisMonth);
    assert_eq!(dto.start_date, "2026-08-01");
    assert_eq!(dto.end_date, "2026-08-19");
    assert!(dto.has_data);
    let stdin = map_stdin(&h);
    assert!(stdin.contains("本月的活"), "{stdin}");
    assert!(!stdin.contains("上月的活"), "{stdin}");
    assert!(!stdin.contains("今晚的活"), "{stdin}");
}

#[test]
fn custom_range_is_closed_local_days() {
    let h = Harness::new(replies(
        &[&map_json("摘要一"), &map_json("摘要二")],
        &[&reduce_json()],
    ));
    seed_eligible_at(&h, "before", "区间前", "/proj/a", day(2026, 8, 9), 10);
    seed_eligible_at(&h, "start", "起始日", "/proj/a", day(2026, 8, 10), 10);
    seed_eligible_at(&h, "end", "结束日", "/proj/a", day(2026, 8, 12), 22);
    seed_eligible_at(&h, "after", "区间后", "/proj/a", day(2026, 8, 13), 10);
    let dto = h
        .try_build(WorkNotesRange::custom("2026-08-10", "2026-08-12"), false)
        .unwrap();
    assert_eq!(dto.range_kind, WorkNotesRangeKind::Custom);
    assert_eq!(dto.start_date, "2026-08-10");
    assert_eq!(dto.end_date, "2026-08-12");
    assert!(dto.has_data);
    let commands = h.runner.recorded();
    let maps = commands
        .iter()
        .filter(|cmd| cmd.args.iter().any(|arg| arg.ends_with("map.schema.json")))
        .count();
    assert_eq!(maps, 2);
    let stdin = commands
        .iter()
        .filter(|cmd| cmd.args.iter().any(|arg| arg.ends_with("map.schema.json")))
        .map(|cmd| cmd.stdin.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(stdin.contains("起始日"), "{stdin}");
    assert!(stdin.contains("结束日"), "{stdin}");
    assert!(!stdin.contains("区间前"), "{stdin}");
    assert!(!stdin.contains("区间后"), "{stdin}");
}

#[test]
fn custom_range_ending_today_stops_at_now() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible_at(
        &h,
        "this-afternoon",
        "此刻之前",
        "/proj/a",
        day(2026, 8, 19),
        10,
    );
    seed_eligible_at(&h, "tonight", "此刻之后", "/proj/a", day(2026, 8, 19), 16);
    let dto = h
        .try_build(WorkNotesRange::custom("2026-08-19", "2026-08-19"), false)
        .unwrap();
    assert_eq!(dto.start_date, "2026-08-19");
    assert_eq!(dto.end_date, "2026-08-19");
    assert!(dto.has_data);
    let stdin = map_stdin(&h);
    assert!(stdin.contains("此刻之前"), "{stdin}");
    assert!(!stdin.contains("此刻之后"), "{stdin}");
}

#[test]
fn custom_range_allows_31_days() {
    let h = Harness::new(replies(&[], &[]));
    let dto = h
        .try_build(WorkNotesRange::custom("2026-07-20", "2026-08-19"), false)
        .unwrap();
    assert_eq!(dto.start_date, "2026-07-20");
    assert_eq!(dto.end_date, "2026-08-19");
    assert!(!dto.has_data);
}

#[test]
fn custom_range_rejects_more_than_31_days() {
    let h = Harness::new(replies(&[], &[]));
    let error = h
        .try_build(WorkNotesRange::custom("2026-07-19", "2026-08-19"), false)
        .unwrap_err();
    assert!(error.contains("31"), "{error}");
    assert!(error.contains("收窄"), "{error}");
    assert!(h.runner.recorded().is_empty());
}

#[test]
fn custom_range_rejects_future_dates() {
    let h = Harness::new(replies(&[], &[]));
    let error = h
        .try_build(WorkNotesRange::custom("2026-08-19", "2026-08-20"), false)
        .unwrap_err();
    assert!(error.contains("今天"), "{error}");
    assert!(h.runner.recorded().is_empty());
}

#[test]
fn preview_counts_sessions_without_calling_engine() {
    let h = Harness::new(replies(&[], &[]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let tiny = [user_msg("?"), assistant_msg(".")];
    h.insert_session(SeedSession {
        session_id: "tiny",
        title: "误触",
        project: "/proj/other",
        started: day(2026, 8, 18),
        hour: 12,
        tokens: 80,
        events: &tiny,
    });
    let preview = h.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(preview.range_kind, WorkNotesRangeKind::ThisWeek);
    assert_eq!(preview.start_date, "2026-08-17");
    assert_eq!(preview.end_date, "2026-08-19");
    assert_eq!(preview.session_count, 1);
    assert_eq!(preview.skipped_sparse, 1);
    assert_eq!(preview.gate, WorkNotesGate::Ok);
    assert!(preview.message.is_empty());
    assert_eq!(preview.sessions.len(), 1);
    assert_eq!(preview.sessions[0].session_id, "ok");
    assert_eq!(preview.sessions[0].project, "statistics");
    assert!(!preview.sessions[0].cached);
    assert!(h.runner.recorded().is_empty());
}

#[test]
fn sixty_eligible_sessions_do_not_require_confirmation() {
    let h = Harness::new(replies(&[], &[]));
    seed_eligible_n(&h, 60);
    let preview = h.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(preview.session_count, 60);
    assert_eq!(preview.gate, WorkNotesGate::Ok);
}

#[test]
fn more_than_60_eligible_sessions_require_confirmation() {
    let h = Harness::new(replies(&[], &[]));
    seed_eligible_n(&h, 61);
    let preview = h.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(preview.session_count, 61);
    assert_eq!(preview.gate, WorkNotesGate::Confirm);
    assert!(preview.message.contains("60"), "{}", preview.message);
    let error = h.try_build(WorkNotesRange::this_week(), false).unwrap_err();
    assert!(error.contains("60"), "{error}");
    assert!(h.runner.recorded().is_empty());
}

#[test]
fn more_than_60_eligible_sessions_run_after_confirmation() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[]));
    seed_eligible_n(&h, 61);
    let error = h.try_build(WorkNotesRange::this_week(), true).unwrap_err();
    assert!(
        !h.runner.recorded().is_empty(),
        "确认后应开跑，实际未调用引擎：{error}"
    );
}

#[test]
fn more_than_150_eligible_sessions_are_rejected() {
    let h = Harness::new(replies(&[], &[]));
    seed_eligible_n(&h, 151);
    let preview = h.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(preview.session_count, 151);
    assert_eq!(preview.gate, WorkNotesGate::Rejected);
    assert!(preview.message.contains("150"), "{}", preview.message);
    assert!(preview.message.contains("收窄"), "{}", preview.message);
    let error = h.try_build(WorkNotesRange::this_week(), true).unwrap_err();
    assert!(error.contains("150"), "{error}");
    assert!(error.contains("收窄"), "{error}");
    assert!(h.runner.recorded().is_empty());
}

#[test]
fn generate_only_maps_selected_sessions() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible_at(&h, "keep", "留下", "/proj/a", day(2026, 8, 18), 10);
    seed_eligible_at(&h, "skip", "跳过", "/proj/b", day(2026, 8, 18), 11);
    let mut params = extra_params("", "codex", "");
    params.sessions = vec![session_ref("keep")];
    let dto = h.try_params(params).unwrap();
    assert!(dto.has_data);
    assert_eq!(map_count(&h), 1);
    assert_eq!(map_titles(&h), vec!["留下".to_string()]);
}

#[test]
fn selecting_ten_of_sixty_one_does_not_require_confirmation() {
    let maps = vec![map_json("摘要"); 10];
    let h = Harness::new(replies(
        &maps.iter().map(String::as_str).collect::<Vec<_>>(),
        &[&reduce_json()],
    ));
    seed_eligible_n(&h, 61);
    let preview = h.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(preview.gate, WorkNotesGate::Confirm);
    assert_eq!(preview.sessions.len(), 61);
    let mut params = extra_params("", "codex", "");
    params.sessions = (0..10)
        .map(|index| session_ref(&format!("bulk-{index}")))
        .collect();
    let selected = h
        .preview_params(WorkNotesParams {
            sessions: params.sessions.clone(),
            ..params.clone()
        })
        .unwrap();
    assert_eq!(selected.session_count, 10);
    assert_eq!(selected.gate, WorkNotesGate::Ok);
    assert_eq!(selected.sessions.len(), 61);
    let dto = h.try_params(params).unwrap();
    assert!(dto.has_data);
    assert_eq!(map_count(&h), 10);
}

#[test]
fn unknown_session_selection_is_rejected() {
    let h = Harness::new(replies(&[], &[]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let mut params = extra_params("", "codex", "");
    params.sessions = vec![session_ref("missing")];
    let error = h.try_params(params).unwrap_err();
    assert!(error.contains("选中"), "{error}");
    assert!(h.runner.recorded().is_empty());
}

#[test]
fn sparse_sessions_do_not_count_toward_the_gate() {
    let h = Harness::new(replies(&[], &[]));
    let few = [user_msg("hi"), assistant_msg("ok")];
    for index in 0..61 {
        let session_id = format!("sparse-{index}");
        h.insert_session(SeedSession {
            session_id: &session_id,
            title: "误触",
            project: "/proj/a",
            started: day(2026, 8, 18),
            hour: 10,
            tokens: 500,
            events: &few,
        });
    }
    let preview = h.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(preview.session_count, 0);
    assert_eq!(preview.skipped_sparse, 61);
    assert_eq!(preview.gate, WorkNotesGate::Ok);
    let dto = h.build();
    assert!(!dto.has_data);
    assert_eq!(dto.skipped_sparse, 61);
    assert!(h.runner.recorded().is_empty());
}

#[test]
fn grok_command_pins_session_id_and_uses_print_json_schema_disallowed_tools() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/Users/me/src/statistics");
    let dto = h
        .try_build_with(WorkNotesRange::this_week(), false, "grok", None)
        .unwrap();
    assert!(dto.has_data);
    let work_dir = h.work_dir();
    let commands = h.runner.recorded();
    assert!(
        commands.len() >= 2,
        "至少一次 map、一次 reduce，实际 {}",
        commands.len()
    );
    let mut session_ids = Vec::new();
    for cmd in &commands {
        assert_grok_switches(cmd, &work_dir);
        session_ids.push(pinned_session_id(cmd).unwrap().to_string());
    }
    session_ids.sort();
    session_ids.dedup();
    assert_eq!(
        session_ids.len(),
        commands.len(),
        "每次 grok 调用必须钉不同的新 session id：{session_ids:?}"
    );
}

#[test]
fn cursor_agent_command_is_print_ask_mode_in_dedicated_workdir_without_schema() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/Users/me/src/statistics");
    let dto = h
        .try_build_with(WorkNotesRange::this_week(), false, "cursor-agent", None)
        .unwrap();
    assert!(dto.has_data);
    let work_dir = h.work_dir();
    let commands = h.runner.recorded();
    assert!(
        commands.len() >= 2,
        "至少一次 map、一次 reduce，实际 {}",
        commands.len()
    );
    for cmd in &commands {
        assert_cursor_agent_switches(cmd, &work_dir);
    }
}

#[test]
fn grok_generated_session_is_excluded_from_later_input_but_tokens_stay_in_kpi() {
    let h = Harness::new(replies(
        &[&map_json("摘要"), &map_json("摘要")],
        &[&reduce_json(), &reduce_json()],
    ));
    seed_eligible(&h, "ok", "/proj/statistics");
    let first = h
        .try_build_with(WorkNotesRange::this_week(), false, "grok", None)
        .unwrap();
    h.job.finish(Ok(first)).unwrap();
    let generated_id = pinned_session_id(&h.runner.recorded()[0])
        .expect("grok 应钉 session id")
        .to_string();
    let events = eligible_events();
    h.insert_named(
        "grok",
        Source::Grok,
        SeedSession {
            session_id: &generated_id,
            title: "码表自己生成的",
            project: h.work_dir().to_str().unwrap(),
            started: day(2026, 8, 18),
            hour: 10,
            tokens: 3000,
            events: &events,
        },
    );
    let preview = h.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(preview.session_count, 1);
    let dto = h
        .try_build_with(WorkNotesRange::this_week(), false, "grok", None)
        .unwrap();
    assert_eq!(dto.total_tokens, 5000);
    let later_maps: Vec<_> = h
        .runner
        .recorded()
        .into_iter()
        .skip(2)
        .filter(is_map_command)
        .collect();
    assert!(
        later_maps.is_empty(),
        "eligible 未变应命中纪要缓存，不应再调引擎：{later_maps:?}"
    );
    let page = conversation::sessions_page(&h.conn.get(), &ConversationQuery::default()).unwrap();
    let generated = page
        .rows
        .iter()
        .find(|row| row.session_id == generated_id)
        .expect("自造会话应出现在对话记录里");
    assert!(
        generated.generated_by_work_notes,
        "对话记录应打上码表生成标记"
    );
    let user = page
        .rows
        .iter()
        .find(|row| row.session_id == "ok")
        .expect("用户会话");
    assert!(!user.generated_by_work_notes);
}

#[test]
fn conversation_catalog_shows_matching_session_summary() {
    let h = Harness::new(replies(&[&map_json("压缩会话输入")], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/proj/statistics");
    h.build();
    let page = conversation::sessions_page(&h.conn.get(), &ConversationQuery::default()).unwrap();
    let user = page
        .rows
        .iter()
        .find(|row| row.session_id == "ok")
        .expect("用户会话");
    assert_eq!(user.work_notes_summaries.len(), 1);
    assert_eq!(user.work_notes_summaries[0].engine, "codex");
    assert_eq!(user.work_notes_summaries[0].summary, "压缩会话输入");

    h.set_revision("ok", "rev-after");
    let stale = conversation::sessions_page(&h.conn.get(), &ConversationQuery::default()).unwrap();
    let user = stale
        .rows
        .iter()
        .find(|row| row.session_id == "ok")
        .expect("用户会话");
    assert!(
        user.work_notes_summaries.is_empty(),
        "指纹变了不得把过期摘要挂在对话记录上"
    );
}

#[test]
fn conversation_catalog_lists_summaries_from_each_engine() {
    let h = Harness::new(replies(
        &[&map_json("codex 摘要"), &map_json("claude 摘要")],
        &[&reduce_json(), &reduce_json()],
    ));
    seed_eligible(&h, "ok", "/proj/statistics");
    h.try_params(extra_params("", "codex", "")).unwrap();
    h.try_params(extra_params("", "claude", "")).unwrap();
    let page = conversation::sessions_page(&h.conn.get(), &ConversationQuery::default()).unwrap();
    let user = page
        .rows
        .iter()
        .find(|row| row.session_id == "ok")
        .expect("用户会话");
    let engines: Vec<&str> = user
        .work_notes_summaries
        .iter()
        .map(|item| item.engine.as_str())
        .collect();
    let summaries: Vec<&str> = user
        .work_notes_summaries
        .iter()
        .map(|item| item.summary.as_str())
        .collect();
    assert_eq!(engines, ["claude", "codex"]);
    assert_eq!(summaries, ["claude 摘要", "codex 摘要"]);
}

/// 目录页、正文搜索、单条详情是三条不同的 SQL，注水只有一条：三边看到的会话行必须一致。
#[test]
fn catalog_search_and_single_session_carry_the_same_work_notes_marks() {
    let h = Harness::new(replies(&[&map_json("压缩会话输入")], &[]));
    seed_eligible(&h, "ok", "/proj/statistics");
    h.summarize("codex", "ok", "codex").unwrap();
    let conn = h.conn.get();
    let listed = conversation::sessions_page(&conn, &ConversationQuery::default()).unwrap();
    let listed = listed
        .rows
        .into_iter()
        .find(|row| row.session_id == "ok")
        .expect("用户会话");
    let searched = conversation::sessions_page(
        &conn,
        &ConversationQuery {
            search: Some("对齐口径".into()),
            ..ConversationQuery::default()
        },
    )
    .unwrap();
    let searched = searched
        .rows
        .into_iter()
        .find(|row| row.session_id == "ok")
        .expect("搜索命中");
    let single = conversation::load_session(&conn, "codex", "ok")
        .unwrap()
        .expect("单条详情");

    assert_eq!(listed.work_notes_summaries.len(), 1);
    for row in [&searched, &single] {
        assert_eq!(row.work_notes_summaries, listed.work_notes_summaries);
        assert_eq!(row.generated_by_work_notes, listed.generated_by_work_notes);
        assert_eq!(row.source_files, listed.source_files);
    }
}

#[test]
fn conversation_session_can_be_summarized_without_reduce() {
    let h = Harness::new(replies(&[&map_json("压缩会话输入")], &[]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let summaries = h.summarize("codex", "ok", "codex").unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].engine, "codex");
    assert_eq!(summaries[0].summary, "压缩会话输入");
    assert_eq!(h.map_count(), 1);
    assert!(h.reduce_stdin().is_empty());
    let page = conversation::sessions_page(&h.conn.get(), &ConversationQuery::default()).unwrap();
    let user = page
        .rows
        .iter()
        .find(|row| row.session_id == "ok")
        .expect("用户会话");
    assert_eq!(user.work_notes_summaries[0].summary, "压缩会话输入");
}

#[test]
fn conversation_session_summary_overwrites_same_engine_cache() {
    let h = Harness::new(replies(&[&map_json("旧摘要"), &map_json("新摘要")], &[]));
    seed_eligible(&h, "ok", "/proj/statistics");
    h.summarize("codex", "ok", "codex").unwrap();
    let summaries = h.summarize("codex", "ok", "codex").unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].summary, "新摘要");
    assert_eq!(h.map_count(), 2);
}

#[test]
fn conversation_session_summary_rejects_empty_events() {
    let h = Harness::new(replies(&[], &[]));
    h.insert_session(SeedSession {
        session_id: "empty",
        title: "空会话",
        project: "/proj/statistics",
        started: day(2026, 8, 18),
        hour: 10,
        tokens: 0,
        events: &[],
    });
    let error = h.summarize("codex", "empty", "codex").unwrap_err();
    assert_eq!(error, "没有可总结的正文");
}

#[test]
fn conversation_session_summary_rejects_work_notes_generated_session() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let first = h
        .try_build_with(WorkNotesRange::this_week(), false, "grok", None)
        .unwrap();
    h.job.finish(Ok(first)).unwrap();
    let generated_id = pinned_session_id(&h.runner.recorded()[0])
        .expect("grok 应钉 session id")
        .to_string();
    let events = eligible_events();
    h.insert_named(
        "grok",
        Source::Grok,
        SeedSession {
            session_id: &generated_id,
            title: "码表自己生成的",
            project: h.work_dir().to_str().unwrap(),
            started: day(2026, 8, 18),
            hour: 10,
            tokens: 3000,
            events: &events,
        },
    );
    let error = h.summarize("grok", &generated_id, "codex").unwrap_err();
    assert_eq!(error, "码表生成的会话不写摘要");
}

#[test]
fn cursor_agent_generated_session_is_identified_by_workdir_not_time_window() {
    let h = Harness::new(replies(
        &[&map_json("摘要"), &map_json("摘要一"), &map_json("摘要二")],
        &[&reduce_json(), &reduce_json()],
    ));
    seed_eligible(&h, "ok", "/proj/statistics");
    let first = h
        .try_build_with(WorkNotesRange::this_week(), false, "cursor-agent", None)
        .unwrap();
    h.job.finish(Ok(first)).unwrap();
    let events = eligible_events();
    h.insert_named(
        "cursor_agent",
        Source::CursorAgent,
        SeedSession {
            session_id: "same-hour-user",
            title: "用户自己的活",
            project: "/Users/me/real-project",
            started: day(2026, 8, 18),
            hour: 10,
            tokens: 2000,
            events: &events,
        },
    );
    h.insert_named(
        "cursor_agent",
        Source::CursorAgent,
        SeedSession {
            session_id: "unknown-generated-id",
            title: "码表生成的会话",
            project: h.work_dir().to_str().unwrap(),
            started: day(2026, 8, 18),
            hour: 10,
            tokens: 4000,
            events: &events,
        },
    );
    let preview = h.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(preview.session_count, 2, "同小时的真实会话不得被时间窗误杀");
    let dto = h
        .try_build_with(WorkNotesRange::this_week(), false, "cursor-agent", None)
        .unwrap();
    assert_eq!(dto.total_tokens, 8000);
    let later_maps: Vec<String> = h
        .runner
        .recorded()
        .into_iter()
        .skip(2)
        .filter(is_map_command)
        .map(|cmd| prompt_of(&cmd))
        .collect();
    let joined = later_maps.join("\n");
    assert_eq!(later_maps.len(), 1, "{joined}");
    assert!(joined.contains("用户自己的活"), "{joined}");
    assert!(!joined.contains("码表生成的会话"), "{joined}");
    let page = conversation::sessions_page(&h.conn.get(), &ConversationQuery::default()).unwrap();
    let generated = page
        .rows
        .iter()
        .find(|row| row.session_id == "unknown-generated-id")
        .unwrap();
    assert!(generated.generated_by_work_notes);
    let sibling = page
        .rows
        .iter()
        .find(|row| row.session_id == "same-hour-user")
        .unwrap();
    assert!(!sibling.generated_by_work_notes);
}

#[test]
fn cursor_agent_without_schema_still_parses_fenced_json_to_three_to_six_entries() {
    let fenced = format!("好的，结果如下：\n```json\n{}\n```\n完", reduce_json());
    let h = Harness::new(replies(&[&map_json("修口径")], &[&fenced]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let dto = h
        .try_build_with(WorkNotesRange::this_week(), false, "cursor-agent", None)
        .unwrap();
    assert_eq!(dto.headline, "本周主线是修统计口径");
    assert_eq!(dto.entries.len(), 3);
    assert_eq!(dto.closing, "下周继续补区间和引擎");
}

/// `cargo test --manifest-path src-tauri/Cargo.toml work_notes_codex_spawn_smoke -- --ignored --nocapture`
#[test]
#[ignore = "需要本机已登录的 Codex CLI"]
fn work_notes_codex_spawn_smoke() {
    let dir = tempfile::tempdir().unwrap();
    let work_dir = work_notes::ensure_work_dir(dir.path()).unwrap();
    work_notes::write_schemas(&work_dir).unwrap();
    let cmd = work_notes::codex_command(
        &work_dir,
        work_notes::SchemaKind::Map,
        "只输出 JSON：{\"summary\":\"ok\"}".into(),
        None,
    )
    .unwrap();
    let out = work_notes::ProcessRunner
        .run(&cmd, &std::sync::atomic::AtomicBool::new(false))
        .map_err(|error| error.message())
        .expect("codex spawn 失败");
    assert!(!out.trim().is_empty(), "stdout 空：{out:?}");
}

/// `cargo test --manifest-path src-tauri/Cargo.toml work_notes_claude_spawn_smoke -- --ignored --nocapture`
#[test]
#[ignore = "需要本机已登录的 Claude CLI"]
fn work_notes_claude_spawn_smoke() {
    let dir = tempfile::tempdir().unwrap();
    let work_dir = work_notes::ensure_work_dir(dir.path()).unwrap();
    work_notes::write_schemas(&work_dir).unwrap();
    let cmd = work_notes::claude_command(
        &work_dir,
        work_notes::SchemaKind::Map,
        "只输出 JSON：{\"summary\":\"ok\"}".into(),
        None,
    )
    .unwrap();
    let out = work_notes::ProcessRunner
        .run(&cmd, &std::sync::atomic::AtomicBool::new(false))
        .map_err(|error| error.message())
        .expect("claude spawn 失败");
    assert!(!out.trim().is_empty(), "stdout 空：{out:?}");
}

/// `cargo test --manifest-path src-tauri/Cargo.toml work_notes_grok_spawn_smoke -- --ignored --nocapture`
#[test]
#[ignore = "需要本机已登录的 Grok CLI"]
fn work_notes_grok_spawn_smoke() {
    let dir = tempfile::tempdir().unwrap();
    let work_dir = work_notes::ensure_work_dir(dir.path()).unwrap();
    work_notes::write_schemas(&work_dir).unwrap();
    let cmd = work_notes::grok_command(
        &work_dir,
        work_notes::SchemaKind::Map,
        "只输出 JSON：{\"summary\":\"ok\"}".into(),
        None,
    )
    .unwrap();
    let out = work_notes::ProcessRunner
        .run(&cmd, &std::sync::atomic::AtomicBool::new(false))
        .map_err(|error| error.message())
        .expect("grok spawn 失败");
    assert!(!out.trim().is_empty(), "stdout 空：{out:?}");
}

/// `cargo test --manifest-path src-tauri/Cargo.toml work_notes_cursor_agent_spawn_smoke -- --ignored --nocapture`
#[test]
#[ignore = "需要本机已登录的 Cursor Agent CLI"]
fn work_notes_cursor_agent_spawn_smoke() {
    let dir = tempfile::tempdir().unwrap();
    let work_dir = work_notes::ensure_work_dir(dir.path()).unwrap();
    work_notes::write_schemas(&work_dir).unwrap();
    let cmd = work_notes::cursor_agent_command(
        &work_dir,
        work_notes::SchemaKind::Map,
        "只输出 JSON：{\"summary\":\"ok\"}".into(),
        None,
    )
    .unwrap();
    let out = work_notes::ProcessRunner
        .run(&cmd, &std::sync::atomic::AtomicBool::new(false))
        .map_err(|error| error.message())
        .expect("cursor-agent spawn 失败");
    assert!(!out.trim().is_empty(), "stdout 空：{out:?}");
}

fn priced(model: &str, input: f64) -> PriceTable {
    PriceTable {
        prices: vec![PriceEntry {
            model: model.into(),
            provider: None,
            input,
            output: 0.0,
            cache_read: 0.0,
            cache_creation: 0.0,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    }
}

fn jsonl_payload(payload: &str, input: i64, output: i64) -> String {
    let text = serde_json::Value::String(payload.to_string());
    format!(
        "{{\"type\":\"thread.started\",\"thread_id\":\"t\"}}\n\
         {{\"type\":\"item.completed\",\"item\":{{\"id\":\"i\",\"type\":\"agent_message\",\"text\":{text}}}}}\n\
         {{\"type\":\"turn.completed\",\"usage\":{{\"input_tokens\":{input},\"cached_input_tokens\":0,\"output_tokens\":{output}}}}}"
    )
}

fn map_count(h: &Harness) -> usize {
    h.runner
        .recorded()
        .iter()
        .filter(|cmd| is_map_command(cmd))
        .count()
}

fn map_titles(h: &Harness) -> Vec<String> {
    let mut titles = Vec::new();
    for cmd in h.runner.recorded() {
        if !cmd.args.iter().any(|arg| arg.ends_with("map.schema.json")) {
            continue;
        }
        for line in cmd.stdin.lines() {
            if let Some(title) = line.strip_prefix("标题：") {
                titles.push(title.to_string());
                break;
            }
        }
    }
    titles
}

#[test]
fn preview_estimates_calls_secs_and_cost_from_compressed_chars() {
    let profile = work_notes::codex_profile();
    assert_eq!(profile.concurrency, 3, "并发必须来自引擎 profile");
    let h = Harness::new(replies(&[], &[])).with_prices(priced(&profile.model, 1.0));
    seed_eligible_n(&h, 6);
    let preview = h.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(preview.session_count, 6);
    assert_eq!(preview.estimated_calls, 7, "6 次 map + 1 次 reduce");
    assert_eq!(
        preview.estimated_secs,
        i64::from(profile.secs_per_call) * 3,
        "ceil(6/3) 轮 map + 1 轮 reduce"
    );
    assert!(
        preview.estimated_input_tokens > 0,
        "压缩后字符应能推出 token：{}",
        preview.estimated_input_tokens
    );
    assert!(!preview.estimated_unpriced);
    assert_eq!(
        preview.estimated_cost,
        Some(preview.estimated_input_tokens as f64)
    );
    assert!(h.runner.recorded().is_empty());
}

#[test]
fn preview_has_zero_estimate_when_empty_and_unpriced_without_price() {
    let empty = Harness::new(replies(&[], &[]));
    let preview = empty.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(preview.estimated_calls, 0);
    assert_eq!(preview.estimated_secs, 0);
    assert_eq!(preview.estimated_input_tokens, 0);
    assert_eq!(preview.estimated_cost, None);

    let unpriced = Harness::new(replies(&[], &[]));
    seed_eligible(&unpriced, "ok", "/proj/statistics");
    let preview = unpriced.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(preview.estimated_calls, 2);
    assert!(preview.estimated_unpriced);
    assert_eq!(preview.estimated_cost, None);
}

#[test]
fn concurrent_maps_use_profile_concurrency_and_call_once_per_session() {
    let profile = work_notes::codex_profile();
    let maps = vec![map_json("摘要"); 4];
    let runner = ScriptedRunner::succeeding(maps, [reduce_json()])
        .with_delay(std::time::Duration::from_millis(40));
    let h = Harness::new(runner);
    seed_eligible_n(&h, 4);
    let dto = h.build();
    assert!(dto.has_data);
    assert_eq!(map_count(&h), 4);
    assert_eq!(h.runner.recorded().len(), 5, "4 map + 1 reduce");
    assert_eq!(
        h.runner.max_in_flight(),
        profile.concurrency as usize,
        "并发必须读 profile，不是编排里写死的另一个数"
    );
}

#[test]
fn one_session_failure_does_not_stop_the_rest_and_keeps_raw_stderr() {
    let runner = replies(
        &[&map_json("摘要"), &map_json("摘要"), &map_json("摘要")],
        &[&reduce_json()],
    )
    .fail_when("会失败", "RAW_STDERR_FROM_CLI");
    let h = Harness::new(runner);
    seed_eligible_at(&h, "ok-1", "成功甲", "/proj/a", day(2026, 8, 18), 10);
    seed_eligible_at(&h, "bad", "会失败", "/proj/a", day(2026, 8, 18), 11);
    seed_eligible_at(&h, "ok-2", "成功乙", "/proj/a", day(2026, 8, 18), 12);
    let dto = h.build();
    assert!(dto.has_data);
    assert_eq!(dto.failed_count, 1);
    assert_eq!(dto.failures.len(), 1);
    assert_eq!(dto.failures[0].title, "会失败");
    assert_eq!(dto.failures[0].error, "RAW_STDERR_FROM_CLI");
    assert_eq!(map_count(&h), 3);
    assert!(h.runner.recorded().iter().any(|cmd| {
        cmd.args
            .iter()
            .any(|arg| arg.ends_with("reduce.schema.json"))
    }));
}

#[test]
fn cancel_keeps_completed_summaries_and_retry_skips_them() {
    let maps = vec![map_json("摘要"); 5];
    let runner = ScriptedRunner::succeeding(maps, [reduce_json()]).cancel_after_maps(2);
    let h = Harness::new(runner);
    for index in 0..5 {
        seed_eligible_at(
            &h,
            &format!("s{index}"),
            &format!("会话{index}"),
            "/proj/a",
            day(2026, 8, 18),
            10 + index as u32,
        );
    }
    let range = WorkNotesRange::this_week();
    h.job.begin(&range, "codex", None, "zh-CN").unwrap();
    let error = h.try_build(range.clone(), false).unwrap_err();
    assert!(error.contains("已取消"), "{error}");
    h.job.finish(Err(error)).unwrap();
    assert_eq!(
        h.job.snapshot().unwrap().status,
        WorkNotesJobStatus::Cancelled
    );
    let completed = h.job.completed_session_ids();
    assert!(
        !completed.is_empty(),
        "中断后应留下已完成集合：{completed:?}"
    );
    let first_maps = map_count(&h);
    assert!(first_maps < 5, "不应跑完全部会话，实际 {first_maps}");

    h.job.begin(&range, "codex", None, "zh-CN").unwrap();
    let dto = h.try_build(range, false).unwrap();
    assert!(dto.has_data);
    let titles = map_titles(&h);
    let covered: std::collections::HashSet<_> = titles.iter().cloned().collect();
    assert_eq!(covered.len(), 5, "五次调用应覆盖五个会话：{titles:?}");
    for index in 0..5 {
        let title = format!("会话{index}");
        let id = format!("s{index}");
        assert!(covered.contains(&title), "应覆盖 {title}：{titles:?}");
        if completed.contains(&id) {
            assert_eq!(
                titles.iter().filter(|item| *item == &title).count(),
                1,
                "已完成的 {title} 被重算了：{titles:?}"
            );
        }
    }
}

/// 取消时已跑成的那几条摘要必须落盘：那笔钱已经花了，重开一次不该再付一遍。
/// 纪要本身没跑完，则不落。
#[test]
fn cancel_persists_completed_session_summaries_but_no_notes() {
    let maps = vec![map_json("摘要"); 5];
    let runner = ScriptedRunner::succeeding(maps, [reduce_json()]).cancel_after_maps(2);
    let h = Harness::new(runner);
    for index in 0..5 {
        seed_eligible_at(
            &h,
            &format!("s{index}"),
            &format!("会话{index}"),
            "/proj/a",
            day(2026, 8, 18),
            10 + index as u32,
        );
    }
    let error = h.try_build(WorkNotesRange::this_week(), false).unwrap_err();
    assert!(error.contains("已取消"), "{error}");

    let cached = count_rows(&h, "summary_session_cache");
    assert!(cached > 0, "取消也要落已完成的摘要");
    assert!(cached < 5, "不该落满五条：{cached}");
    assert_eq!(count_rows(&h, "summary_reports"), 0, "纪要没跑完就不该落");
}

/// Q3 的条件在实现里只有一处：命中 exact 缓存时没有任何东西要写，连写连接都不该去取。
#[test]
fn exact_cache_hit_does_not_take_the_write_connection() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/proj/statistics");
    h.build();
    let after_first = h.conn.write_locks();
    assert!(after_first > 0, "第一次生成要落盘");

    h.build();
    assert_eq!(
        h.conn.write_locks(),
        after_first,
        "命中缓存没东西可写，不该再取写连接"
    );
}

fn count_rows(h: &Harness, table: &str) -> i64 {
    h.conn
        .get()
        .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
}

#[test]
fn actual_usage_comes_from_engine_json_and_is_priced() {
    let profile = work_notes::codex_profile();
    let map_out = jsonl_payload(&map_json("摘要"), 100, 20);
    let reduce_out = jsonl_payload(&reduce_json(), 50, 10);
    let h =
        Harness::new(replies(&[&map_out], &[&reduce_out])).with_prices(priced(&profile.model, 2.0));
    seed_eligible(&h, "ok", "/proj/statistics");
    let dto = h.build();
    assert!(dto.has_data);
    assert_eq!(dto.actual_input_tokens, 150);
    assert_eq!(dto.actual_output_tokens, 30);
    assert!(!dto.actual_unpriced);
    assert_eq!(dto.actual_cost, Some(300.0));
}

#[test]
fn progress_tracks_completed_and_total() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let _ = h.build();
    let progress = h.job.snapshot().unwrap();
    assert_eq!(progress.total, 2, "map + reduce");
    assert_eq!(progress.done, 2);
    assert_eq!(progress.current_title, "正在汇总");
}

fn extra_params(extra: &str, engine: &str, model: &str) -> WorkNotesParams {
    WorkNotesParams {
        range: WorkNotesRange::this_week(),
        extra_instructions: extra.to_string(),
        engine: engine.to_string(),
        model: model.to_string(),
        confirmed: false,
        sessions: Vec::new(),
        language: String::new(),
    }
}

fn session_ref(session_id: &str) -> WorkNotesSessionRef {
    WorkNotesSessionRef {
        source: "codex".to_string(),
        session_id: session_id.to_string(),
    }
}

fn reduce_json_backend() -> String {
    serde_json::json!({
        "headline": "后端架构主线",
        "entries": [
            {"title": "接口层", "detail": "把口径收口到聚合", "project": "statistics"},
            {"title": "缓存键", "detail": "补充指令进 reduce", "project": "statistics"},
            {"title": "增量", "detail": "只总结新会话", "project": "statistics"}
        ],
        "closing": "CSS 略过"
    })
    .to_string()
}

#[test]
fn same_week_next_day_reuses_notes_when_sessions_unchanged() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/proj/statistics");
    h.try_params_at(extra_params("", "", ""), now_on(day(2026, 8, 19)))
        .unwrap();
    assert_eq!(h.runner.recorded().len(), 2);
    h.try_params_at(extra_params("", "", ""), now_on(day(2026, 8, 20)))
        .unwrap();
    assert_eq!(h.runner.recorded().len(), 2);
}

#[test]
fn second_build_reuses_session_and_notes_cache() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let first = h.build();
    assert!(first.has_data);
    assert_eq!(h.runner.recorded().len(), 2);
    let second = h.build();
    assert_eq!(second.headline, first.headline);
    assert_eq!(second.entries, first.entries);
    assert_eq!(h.runner.recorded().len(), 2);
}

#[test]
fn preview_returns_cached_notes_without_calling_engine() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let built = h.build();
    let preview = h.preview(WorkNotesRange::this_week()).unwrap();
    let cached = preview.cached.expect("应直接看到上次纪要");
    assert_eq!(cached.headline, built.headline);
    assert_eq!(cached.entries, built.entries);
    assert_eq!(h.runner.recorded().len(), 2);
}

#[test]
fn incremental_build_only_maps_new_sessions() {
    let h = Harness::new(replies(
        &[&map_json("旧摘要"), &map_json("新摘要")],
        &[&reduce_json(), &reduce_json()],
    ));
    seed_eligible_at(
        &h,
        "old",
        "旧会话",
        "/proj/statistics",
        day(2026, 8, 18),
        10,
    );
    h.build();
    assert_eq!(h.map_count(), 1);
    seed_eligible_at(&h, "new", "新会话", "/proj/other", day(2026, 8, 18), 12);
    let dto = h.build();
    assert!(dto.has_data);
    assert_eq!(h.map_count(), 2);
    assert_eq!(h.runner.recorded().len(), 4);
    let maps: Vec<String> = h
        .runner
        .recorded()
        .into_iter()
        .filter(|cmd| cmd.args.iter().any(|arg| arg.ends_with("map.schema.json")))
        .map(|cmd| cmd.stdin)
        .collect();
    assert_eq!(maps.len(), 2);
    assert!(maps[0].contains("旧会话"), "{}", maps[0]);
    assert!(maps[1].contains("新会话"), "{}", maps[1]);
    assert!(!maps[1].contains("旧会话"), "{}", maps[1]);
}

#[test]
fn rewritten_session_invalidates_session_cache() {
    let h = Harness::new(replies(
        &[&map_json("旧摘要"), &map_json("续写后的摘要")],
        &[&reduce_json(), &reduce_json()],
    ));
    seed_eligible(&h, "ok", "/proj/statistics");
    h.set_revision("ok", "rev-1");
    h.build();
    assert_eq!(h.map_count(), 1);
    h.set_revision("ok", "rev-2");
    h.build();
    assert_eq!(h.map_count(), 2);
    assert_eq!(h.runner.recorded().len(), 4);
}

#[test]
fn switching_engine_does_not_reuse_session_cache() {
    let h = Harness::new(replies(
        &[&map_json("codex 摘要"), &map_json("claude 摘要")],
        &[&reduce_json(), &reduce_json()],
    ));
    seed_eligible(&h, "ok", "/proj/statistics");
    h.try_params(extra_params("", "codex", "")).unwrap();
    assert_eq!(h.map_count(), 1);
    h.try_params(extra_params("", "claude", "")).unwrap();
    assert_eq!(h.map_count(), 2);
    assert_eq!(h.runner.recorded().len(), 4);
}

#[test]
fn switching_model_does_not_reuse_session_cache() {
    let h = Harness::new(replies(
        &[&map_json("默认模型"), &map_json("指定模型")],
        &[&reduce_json(), &reduce_json()],
    ));
    seed_eligible(&h, "ok", "/proj/statistics");
    h.try_params(extra_params("", "codex", "")).unwrap();
    h.try_params(extra_params("", "codex", "gpt-5.1-codex"))
        .unwrap();
    assert_eq!(h.map_count(), 2);
    assert_eq!(h.runner.recorded().len(), 4);
}

#[test]
fn extra_instructions_are_appended_to_reduce_prompt() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json_backend()]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let dto = h
        .try_params(extra_params("我是后端，重点讲架构改动，别提 CSS", "", ""))
        .unwrap();
    assert_eq!(dto.extra_instructions, "我是后端，重点讲架构改动，别提 CSS");
    assert_eq!(dto.headline, "后端架构主线");
    let reduce = h.reduce_stdin();
    assert_eq!(reduce.len(), 1);
    assert!(
        reduce[0].contains("我是后端，重点讲架构改动，别提 CSS"),
        "{}",
        reduce[0]
    );
}

#[test]
fn changing_extra_instructions_reruns_reduce_not_maps() {
    let h = Harness::new(replies(
        &[&map_json("摘要")],
        &[&reduce_json(), &reduce_json_backend()],
    ));
    seed_eligible(&h, "ok", "/proj/statistics");
    h.try_params(extra_params("", "", "")).unwrap();
    assert_eq!(h.map_count(), 1);
    assert_eq!(h.reduce_stdin().len(), 1);
    let dto = h
        .try_params(extra_params("我是后端，重点讲架构改动，别提 CSS", "", ""))
        .unwrap();
    assert_eq!(h.map_count(), 1);
    assert_eq!(h.reduce_stdin().len(), 2);
    assert_eq!(dto.headline, "后端架构主线");
    assert!(h.reduce_stdin()[1].contains("我是后端，重点讲架构改动，别提 CSS"));
}

#[test]
fn history_lists_reports_across_ranges_newest_first_and_filters_by_engine() {
    let h = Harness::new(replies(
        &[&map_json("摘要1"), &map_json("摘要2")],
        &[&reduce_json(), &reduce_json_backend()],
    ));
    seed_eligible_at(&h, "s1", "第一个会话", "/proj/a", day(2026, 8, 17), 10);
    h.try_build(WorkNotesRange::custom("2026-08-17", "2026-08-18"), false)
        .unwrap();
    seed_eligible_at(&h, "s2", "第二个会话", "/proj/b", day(2026, 8, 10), 10);
    h.try_build(WorkNotesRange::custom("2026-08-10", "2026-08-18"), false)
        .unwrap();

    // 两次生成的区间不同（range_key 不同），各存一条，不会互相覆盖。
    let page = work_notes::history(&h.conn.get(), &WorkNotesHistoryQuery::default()).unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.rows.len(), 2);
    // 最近一次生成的排在最前。
    assert_eq!(page.rows[0].headline, "后端架构主线");
    assert_eq!(page.rows[0].start_date, "2026-08-10");
    assert_eq!(page.rows[0].end_date, "2026-08-18");
    assert_eq!(page.rows[1].headline, "本周主线是修统计口径");
    assert_eq!(page.rows[1].start_date, "2026-08-17");

    let filtered = work_notes::history(
        &h.conn.get(),
        &WorkNotesHistoryQuery {
            engine: Some("cursor-agent".to_string()),
            page: None,
            page_size: None,
        },
    )
    .unwrap();
    assert_eq!(filtered.total, 0);
    assert!(filtered.rows.is_empty());

    let matched = work_notes::history(
        &h.conn.get(),
        &WorkNotesHistoryQuery {
            engine: Some("codex".to_string()),
            page: None,
            page_size: None,
        },
    )
    .unwrap();
    assert_eq!(matched.total, 2);
}

#[test]
fn history_pagination_returns_newest_first_across_pages() {
    let h = Harness::new(replies(
        &[&map_json("摘要1"), &map_json("摘要2"), &map_json("摘要3")],
        &[&reduce_json(), &reduce_json(), &reduce_json()],
    ));
    for (session_id, date) in [
        ("s1", day(2026, 8, 10)),
        ("s2", day(2026, 8, 11)),
        ("s3", day(2026, 8, 12)),
    ] {
        seed_eligible_at(&h, session_id, "会话", "/proj/a", date, 10);
        let iso = date.format("%Y-%m-%d").to_string();
        h.try_build(WorkNotesRange::custom(iso.clone(), iso), false)
            .unwrap();
    }

    let page1 = work_notes::history(
        &h.conn.get(),
        &WorkNotesHistoryQuery {
            engine: None,
            page: Some(1),
            page_size: Some(2),
        },
    )
    .unwrap();
    assert_eq!(page1.total, 3);
    assert_eq!(page1.rows.len(), 2);
    assert_eq!(page1.rows[0].start_date, "2026-08-12");
    assert_eq!(page1.rows[1].start_date, "2026-08-11");

    let page2 = work_notes::history(
        &h.conn.get(),
        &WorkNotesHistoryQuery {
            engine: None,
            page: Some(2),
            page_size: Some(2),
        },
    )
    .unwrap();
    assert_eq!(page2.total, 3);
    assert_eq!(page2.rows.len(), 1);
    assert_eq!(page2.rows[0].start_date, "2026-08-10");
}

#[test]
fn history_entry_returns_full_dto_and_delete_removes_it() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible(&h, "s1", "/proj/a");
    let built = h.build();

    let page = work_notes::history(&h.conn.get(), &WorkNotesHistoryQuery::default()).unwrap();
    assert_eq!(page.rows.len(), 1);
    let id = page.rows[0].id;

    let entry = work_notes::history_entry(&h.conn.get(), id).unwrap();
    assert_eq!(entry.headline, built.headline);
    assert_eq!(entry.entries, built.entries);
    assert_eq!(entry.closing, built.closing);

    work_notes::delete_history_entry(&h.conn.get(), id).unwrap();
    let after = work_notes::history(&h.conn.get(), &WorkNotesHistoryQuery::default()).unwrap();
    assert_eq!(after.total, 0);
    assert!(after.rows.is_empty());

    assert!(work_notes::history_entry(&h.conn.get(), id).is_err());
    assert!(work_notes::delete_history_entry(&h.conn.get(), id).is_err());
}

fn write_real_codex_session(
    home: &Path,
    session_id: &str,
    project: &str,
    messages: &[(&str, &str)],
) -> PathBuf {
    let started_at = local_time_iso(day(2026, 8, 18), 10, 0, 0);
    let mut lines = vec![serde_json::json!({
        "type": "session_meta",
        "timestamp": started_at,
        "payload": {"id": session_id, "cwd": project, "model_provider": "openai"}
    })
    .to_string()];
    for (index, (role, text)) in messages.iter().enumerate() {
        let ts = local_time_iso(day(2026, 8, 18), 10, (index as u32) + 1, 0);
        let content_type = if *role == "user" {
            "input_text"
        } else {
            "output_text"
        };
        lines.push(
            serde_json::json!({
                "type": "response_item",
                "timestamp": ts,
                "payload": {
                    "type": "message",
                    "role": role,
                    "content": [{"type": content_type, "text": text}]
                }
            })
            .to_string(),
        );
    }
    let path = home.join(format!(
        ".codex/sessions/2026/08/rollout-{session_id}.jsonl"
    ));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, format!("{}\n", lines.join("\n"))).unwrap();
    path
}

fn seed_usage_tokens(h: &Harness, session_id: &str, project: &str, tokens: i64) {
    let started_at = local_time_iso(day(2026, 8, 18), 10, 0, 0);
    store::insert_records(
        &h.conn.get(),
        &[rec(
            &started_at,
            Source::Codex,
            "gpt-5.1-codex",
            "official",
            project,
            session_id,
            tokens,
        )],
    )
    .unwrap();
}

#[test]
fn deferred_catalog_high_token_session_is_previewed_and_summarized_via_fallback() {
    let h = Harness::new(replies(
        &[&map_json("实时回退总结"), &map_json("单条回退总结")],
        &[&reduce_json()],
    ));
    write_real_codex_session(
        h.home.path(),
        "deferred-ok",
        "/proj/deferred",
        &[
            ("user", "DEFERRED_FALLBACK_PROMPT"),
            ("assistant", "先看事件存储"),
            ("user", "再补工作纪要"),
            ("assistant", "DEFERRED_FALLBACK_REPLY"),
        ],
    );
    seed_usage_tokens(&h, "deferred-ok", "/proj/deferred", 3200);
    let roots = ingest::source_scan_dirs(h.home.path(), Source::Codex);
    {
        let conn = h.conn.get();
        let issues = conversation::refresh_catalog(&conn, Source::Codex, &roots).unwrap();
        assert!(issues.is_empty(), "{issues:?}");
        let generation: Option<i64> = conn
            .query_row(
                "SELECT event_index_generation FROM conversation_sessions WHERE session_id = 'deferred-ok'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(generation, None, "目录阶段尚未补建事件索引");
    }

    let preview = h.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(preview.session_count, 1, "未补建高 token 会话应进入预览");
    assert_eq!(preview.skipped_sparse, 0);
    assert_eq!(preview.sessions.len(), 1);
    assert_eq!(preview.sessions[0].session_id, "deferred-ok");

    let dto = h.build();
    assert!(dto.has_data);
    assert_eq!(dto.skipped_sparse, 0);
    let stdin = map_stdin(&h);
    assert!(stdin.contains("DEFERRED_FALLBACK_PROMPT"), "{stdin}");
    assert!(stdin.contains("DEFERRED_FALLBACK_REPLY"), "{stdin}");

    let summaries = h.summarize("codex", "deferred-ok", "codex").unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].summary, "单条回退总结");
}

#[test]
fn deferred_catalog_sparse_session_is_skipped_in_preview_and_rejected_in_summarize() {
    let h = Harness::new(replies(&[], &[]));
    write_real_codex_session(
        h.home.path(),
        "deferred-sparse",
        "/proj/sparse",
        &[("user", "一句提问")],
    );
    seed_usage_tokens(&h, "deferred-sparse", "/proj/sparse", 3200);
    let roots = ingest::source_scan_dirs(h.home.path(), Source::Codex);
    conversation::refresh_catalog(&h.conn.get(), Source::Codex, &roots).unwrap();

    let preview = h.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(preview.session_count, 0);
    assert_eq!(preview.skipped_sparse, 1);

    let dto = h.build();
    assert!(!dto.has_data);
    assert_eq!(dto.skipped_sparse, 1);
    assert!(h.runner.recorded().is_empty());

    let error = h
        .summarize("codex", "deferred-sparse", "codex")
        .unwrap_err();
    assert_eq!(error, "没有可总结的正文");
}

#[test]
fn dirty_updated_session_reads_fresh_source_events_instead_of_stale_index() {
    let h = Harness::new(replies(
        &[&map_json("新鲜内容总结"), &map_json("单条新鲜总结")],
        &[&reduce_json()],
    ));
    let path = write_real_codex_session(
        h.home.path(),
        "dirty-1",
        "/proj/dirty",
        &[
            ("user", "OLD_GEN1_PROMPT_TEXT_PADDING"),
            ("assistant", "OLD_GEN1_STEP_PADDING"),
            ("user", "继续检查"),
            ("assistant", "OLD_GEN1_FINAL_PADDING"),
        ],
    );
    seed_usage_tokens(&h, "dirty-1", "/proj/dirty", 3200);
    conversation::refresh_codex(&h.conn.get(), h.home.path()).unwrap();

    // 改写并缩短文件（非追加），随后只跑目录阶段使其 event_index_dirty = 1，旧一代事件留在库里。
    let rewritten = std::fs::read_to_string(&path)
        .unwrap()
        .replace("OLD_GEN1_PROMPT_TEXT_PADDING", "FRESH_GEN2_PROMPT")
        .replace("OLD_GEN1_STEP_PADDING", "FRESH_GEN2_STEP")
        .replace("OLD_GEN1_FINAL_PADDING", "FRESH_GEN2_FINAL");
    std::fs::write(&path, rewritten).unwrap();
    let roots = ingest::source_scan_dirs(h.home.path(), Source::Codex);
    {
        let conn = h.conn.get();
        conversation::refresh_catalog(&conn, Source::Codex, &roots).unwrap();
        let dirty: i64 = conn
            .query_row(
                "SELECT event_index_dirty FROM conversation_sessions WHERE session_id = 'dirty-1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(dirty, 1, "改写后目录阶段应标 event_index_dirty = 1");
    }

    let dto = h.build();
    assert!(dto.has_data);
    let stdin = map_stdin(&h);
    assert!(stdin.contains("FRESH_GEN2_PROMPT"), "{stdin}");
    assert!(stdin.contains("FRESH_GEN2_FINAL"), "{stdin}");
    assert!(
        !stdin.contains("OLD_GEN1"),
        "待补建会话不得读取旧一代索引正文：{stdin}"
    );

    let summaries = h.summarize("codex", "dirty-1", "claude").unwrap();
    assert_eq!(summaries.len(), 2);
    let last_map = h
        .runner
        .recorded()
        .into_iter()
        .rev()
        .find(is_map_command)
        .expect("single session map");
    assert!(last_map.stdin.contains("FRESH_GEN2_PROMPT"));
    assert!(!last_map.stdin.contains("OLD_GEN1"));
}

#[test]
fn pre_migration_null_event_count_uses_token_fallback_in_preview_and_enforces_event_len() {
    let h = Harness::new(replies(&[&map_json("达标老库会话")], &[&reduce_json()]));
    write_real_codex_session(
        h.home.path(),
        "pre-sparse-events",
        "/proj/a",
        &[("user", "只有一条消息")],
    );
    seed_usage_tokens(&h, "pre-sparse-events", "/proj/a", 2500);

    write_real_codex_session(
        h.home.path(),
        "pre-low-tokens",
        "/proj/b",
        &[
            ("user", "消息一"),
            ("assistant", "回复一"),
            ("user", "消息二"),
            ("assistant", "回复二"),
        ],
    );
    seed_usage_tokens(&h, "pre-low-tokens", "/proj/b", 500);

    write_real_codex_session(
        h.home.path(),
        "pre-eligible",
        "/proj/c",
        &[
            ("user", "PRE_ELIGIBLE_PROMPT"),
            ("assistant", "回复一"),
            ("user", "消息二"),
            ("assistant", "PRE_ELIGIBLE_REPLY"),
        ],
    );
    seed_usage_tokens(&h, "pre-eligible", "/proj/c", 2500);

    {
        let conn = h.conn.get();
        conversation::refresh_codex(&conn, h.home.path()).unwrap();
        // 模拟老库升级后未刷新状态：event_count IS NULL。
        conn.execute("UPDATE conversation_sessions SET event_count = NULL", [])
            .unwrap();
    }

    let preview = h.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(
        preview.session_count, 2,
        "event_count IS NULL 时预览不读正文，只按 total_tokens >= 1000 保留"
    );
    assert_eq!(preview.skipped_sparse, 1, "低 token 会话仍被预览跳过");

    let dto = h.build();
    assert!(dto.has_data);
    assert_eq!(
        h.map_count(),
        1,
        "生成阶段应过滤掉解析后事件数 < 3 的老库会话"
    );
    assert_eq!(
        dto.skipped_sparse, 2,
        "低 token 与事件数 < 3 两类零星会话都应计入 skipped_sparse"
    );
    let stdin = map_stdin(&h);
    assert!(stdin.contains("PRE_ELIGIBLE_PROMPT"), "{stdin}");
    assert!(!stdin.contains("只有一条消息"), "{stdin}");

    let error = h
        .summarize("codex", "pre-sparse-events", "codex")
        .unwrap_err();
    assert_eq!(error, "没有可总结的正文");
}

#[test]
fn work_notes_worker_panic_reports_failure_and_releases_both_jobs() {
    let job = WorkNotesJob::new();
    let range = WorkNotesRange::this_week();
    job.begin(&range, "codex", None, "zh-CN").unwrap();
    job.run_generation(|| panic!("generation failed")).unwrap();
    let progress = job.snapshot().unwrap();
    assert_eq!(progress.status, WorkNotesJobStatus::Error);
    assert!(progress.error.contains("异常终止"));

    job.begin_session_summary("codex", None).unwrap();
    let failed = job.run_session_summary::<()>(|| panic!("summary failed"));
    assert!(failed.unwrap_err().contains("异常终止"));
    assert_eq!(job.snapshot().unwrap().status, WorkNotesJobStatus::Error);
    job.begin(&range, "claude", None, "zh-CN").unwrap();
}

fn assert_readonly_workdir(cmd: &EngineCommand, program: &str, work_dir: &Path) {
    assert_eq!(cmd.program, program);
    assert_eq!(cmd.cwd, work_dir);
    assert!(cmd.session_id.is_none(), "{program} 钉不住 session id");
    assert!(
        !cmd.args.iter().any(|arg| {
            arg == "--auto"
                || arg == "--dangerously-skip-permissions"
                || arg == "--yolo"
                || arg == "--output-schema"
        }),
        "{program} 不得放行工具或走文件 schema：{:?}",
        cmd.args
    );
}

#[test]
fn gemini_command_is_plan_mode_in_dedicated_workdir_without_schema() {
    let work_dir = PathBuf::from("/tmp/work-notes-engine");
    let cmd = work_notes::gemini_command(
        &work_dir,
        work_notes::SchemaKind::Reduce,
        "PROMPT".into(),
        Some("gemini-2.5-pro"),
    )
    .unwrap();
    assert_readonly_workdir(&cmd, "gemini", &work_dir);
    assert!(cmd.stdin.is_empty());
    assert!(
        cmd.args
            .windows(2)
            .any(|pair| pair == ["--approval-mode", "plan"]),
        "{:?}",
        cmd.args
    );
    assert!(cmd
        .args
        .windows(2)
        .any(|pair| pair == ["--model", "gemini-2.5-pro"]));
    assert!(cmd.args.windows(2).any(|pair| pair == ["-p", "PROMPT"]));
    assert!(!cmd.args.iter().any(|arg| arg.contains("schema")));
}

#[test]
fn opencode_command_is_plan_agent_json_events_in_dedicated_workdir() {
    let work_dir = PathBuf::from("/tmp/work-notes-engine");
    let cmd = work_notes::opencode_command(
        &work_dir,
        work_notes::SchemaKind::Map,
        "PROMPT".into(),
        None,
    )
    .unwrap();
    assert_readonly_workdir(&cmd, "opencode", &work_dir);
    assert!(cmd.args.windows(2).any(|pair| pair == ["--format", "json"]));
    assert!(cmd.args.windows(2).any(|pair| pair == ["--agent", "plan"]));
    assert!(cmd
        .args
        .windows(2)
        .any(|pair| pair == ["--dir", "/tmp/work-notes-engine"]));
    assert_eq!(cmd.args.last().map(String::as_str), Some("PROMPT"));
    assert!(!cmd.args.iter().any(|arg| arg == "--model"));
}

#[test]
fn qwen_command_disables_tools_and_does_not_persist_a_session() {
    let work_dir = PathBuf::from("/tmp/work-notes-engine");
    let cmd = work_notes::qwen_command(
        &work_dir,
        work_notes::SchemaKind::Map,
        "PROMPT".into(),
        Some("qwen3-coder"),
    )
    .unwrap();
    assert_readonly_workdir(&cmd, "qwen", &work_dir);
    assert!(cmd.args.windows(2).any(|pair| pair == ["--tools", ""]));
    assert!(cmd.args.iter().any(|arg| arg == "--no-session-persistence"));
    assert!(cmd
        .args
        .windows(2)
        .any(|pair| pair == ["--model", "qwen3-coder"]));
    let schema_at = cmd
        .args
        .iter()
        .position(|arg| arg == "--json-schema")
        .expect("缺 --json-schema");
    let schema = cmd.args.get(schema_at + 1).unwrap();
    assert!(schema.contains("summary"), "{schema}");
    assert!(cmd.args.windows(2).any(|pair| pair == ["--", "PROMPT"]));
}

#[test]
fn qwen_generate_parses_schema_json_and_records_no_generated_session() {
    let h = Harness::new(replies(&[&map_json("摘要")], &[&reduce_json()]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let dto = h
        .try_build_with(WorkNotesRange::this_week(), false, "qwen", None)
        .unwrap();
    assert_eq!(dto.headline, "本周主线是修统计口径");
    assert_eq!(count_rows(&h, "work_notes_generated_sessions"), 0);
    let work_dir = h.work_dir();
    for cmd in &h.runner.recorded() {
        assert_readonly_workdir(cmd, "qwen", &work_dir);
        assert!(cmd.args.iter().any(|arg| arg == "--no-session-persistence"));
    }
}

fn persisted_engine_is_excluded_but_tokens_stay(
    engine: &str,
    source: &str,
    usage: Source,
    project_of: impl Fn(&std::path::Path) -> String,
) {
    let h = Harness::new(replies(
        &[&map_json("摘要"), &map_json("摘要一"), &map_json("摘要二")],
        &[&reduce_json(), &reduce_json()],
    ));
    seed_eligible(&h, "ok", "/proj/statistics");
    let first = h
        .try_build_with(WorkNotesRange::this_week(), false, engine, None)
        .unwrap();
    h.job.finish(Ok(first)).unwrap();
    assert!(
        count_rows(&h, "work_notes_generated_sessions") >= 1,
        "{engine} 会写会话目录，必须留下落痕"
    );
    let events = eligible_events();
    h.insert_named(
        source,
        usage,
        SeedSession {
            session_id: "same-hour-user",
            title: "用户自己的活",
            project: "/Users/me/real-project",
            started: day(2026, 8, 18),
            hour: 10,
            tokens: 2000,
            events: &events,
        },
    );
    let generated_project = project_of(&h.work_dir());
    h.insert_named(
        source,
        usage,
        SeedSession {
            session_id: "unknown-generated-id",
            title: "码表生成的会话",
            project: &generated_project,
            started: day(2026, 8, 18),
            hour: 10,
            tokens: 4000,
            events: &events,
        },
    );
    let preview = h.preview(WorkNotesRange::this_week()).unwrap();
    assert_eq!(
        preview.session_count, 2,
        "{engine} 生成的会话不得进入下次预览"
    );
    let dto = h
        .try_build_with(WorkNotesRange::this_week(), false, engine, None)
        .unwrap();
    assert_eq!(dto.total_tokens, 8000, "{engine} 的 token 仍计入 KPI");
    let page = conversation::sessions_page(&h.conn.get(), &ConversationQuery::default()).unwrap();
    let generated = page
        .rows
        .iter()
        .find(|row| row.session_id == "unknown-generated-id")
        .unwrap();
    assert!(generated.generated_by_work_notes);
}

#[test]
fn gemini_generated_session_is_identified_by_workdir() {
    // 旧版 Gemini 把 projectHash 写成工作目录的 sha256，对话解析会把它当成项目。
    persisted_engine_is_excluded_but_tokens_stay("gemini", "gemini", Source::Gemini, |dir| {
        work_notes::gemini_project_hash(dir.to_str().unwrap())
    });
}

#[test]
fn gemini_project_hash_and_directory_slug_match_the_work_dir() {
    let dir = "/tmp/app/work-notes-engine";
    assert!(work_notes::project_matches_work_dir(dir, dir));
    assert!(work_notes::project_matches_work_dir(
        dir,
        "work-notes-engine"
    ));
    assert_eq!(
        work_notes::gemini_project_hash("/tmp/work-notes-engine"),
        "43c7e6e135462720d509297e56017102a0759842139ce915ead0eabb8a805573"
    );
    assert!(work_notes::project_matches_work_dir(
        "/tmp/work-notes-engine",
        "43c7e6e135462720d509297e56017102a0759842139ce915ead0eabb8a805573"
    ));
    assert!(!work_notes::project_matches_work_dir(dir, "real-project"));
}

#[test]
fn opencode_generated_session_is_identified_by_workdir() {
    // 落痕认的是工作目录，不认来源。OpenCode 详情要打开自己的 sqlite，夹具用 codex 文件承载同一条规则。
    persisted_engine_is_excluded_but_tokens_stay("opencode", "codex", Source::Codex, |dir| {
        dir.to_str().unwrap().to_string()
    });
}

#[test]
fn cursor_agent_parses_json_object_without_a_fence() {
    let embedded = format!("结论如下：\n{}\n以上。", reduce_json());
    let h = Harness::new(replies(&[&map_json("修口径")], &[&embedded]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let dto = h
        .try_build_with(WorkNotesRange::this_week(), false, "cursor-agent", None)
        .unwrap();
    assert_eq!(dto.headline, "本周主线是修统计口径");
    assert_eq!(dto.entries.len(), 3);
}

#[test]
fn wrapped_json_object_still_parses_when_the_outer_object_is_not_the_schema() {
    let wrapped = format!(r#"{{"note":"see","payload":{}}}"#, reduce_json());
    let h = Harness::new(replies(&[&map_json("修口径")], &[&wrapped]));
    seed_eligible(&h, "ok", "/proj/statistics");
    let dto = h
        .try_build_with(WorkNotesRange::this_week(), false, "cursor-agent", None)
        .unwrap();
    assert_eq!(dto.headline, "本周主线是修统计口径");
}

fn opencode_text_events(body: &str) -> String {
    format!(
        "{}\n{}\n",
        serde_json::json!({"type": "text", "part": {"text": body}}),
        serde_json::json!({"type": "text", "text": ""})
    )
}

#[test]
fn opencode_json_events_are_joined_before_parse() {
    let h = Harness::new(replies(
        &[&opencode_text_events(&map_json("修口径"))],
        &[&opencode_text_events(&reduce_json())],
    ));
    seed_eligible(&h, "ok", "/proj/statistics");
    let dto = h
        .try_build_with(WorkNotesRange::this_week(), false, "opencode", None)
        .unwrap();
    assert_eq!(dto.headline, "本周主线是修统计口径");
    assert_eq!(dto.entries.len(), 3);
}

fn reduce_json_headline(headline: &str) -> String {
    serde_json::json!({
        "headline": headline,
        "entries": [
            {"title": "压缩会话输入", "detail": "把长对话压到短摘要", "project": "statistics"},
            {"title": "只读调用 Codex", "detail": "用 ephemeral 跑总结", "project": "statistics"},
            {"title": "硬数字同屏", "detail": "会话数和 token 一起展示", "project": "statistics"}
        ],
        "closing": "下周继续补区间和引擎"
    })
    .to_string()
}

#[test]
fn language_switches_remap_and_do_not_reuse_the_other_cache() {
    let h = Harness::new(replies(
        &[&map_json("中文摘要"), &map_json("English summary")],
        &[
            &reduce_json_headline("中文主线"),
            &reduce_json_headline("English thread"),
        ],
    ));
    seed_eligible(&h, "ok", "/proj/statistics");
    let zh = extra_params("", "codex", "");
    let zh_dto = h.try_params(zh.clone()).unwrap();
    assert_eq!(zh_dto.language, "zh-CN");
    assert_eq!(zh_dto.headline, "中文主线");
    assert!(prompt_of(&h.runner.recorded()[0]).contains("请用一句中文概括"));

    let mut en = extra_params("focus on risk", "codex", "");
    en.language = "en".to_string();
    let en_dto = h.try_params(en.clone()).unwrap();
    assert_eq!(en_dto.language, "en");
    assert_eq!(en_dto.headline, "English thread");
    let recorded = h.runner.recorded();
    assert_eq!(recorded.len(), 4, "换语言必须重算 map 和 reduce");
    assert!(prompt_of(&recorded[2]).contains("Summarize the session below"));
    let reduce = prompt_of(&recorded[3]);
    assert!(
        reduce.contains("Below are one-sentence summaries"),
        "{reduce}"
    );
    assert!(
        reduce.contains("Supplementary instructions:\nfocus on risk"),
        "{reduce}"
    );
    assert!(reduce.contains(": "), "{reduce}");

    h.try_params(zh).unwrap();
    h.try_params(en).unwrap();
    assert_eq!(h.runner.recorded().len(), 4, "同语言再次生成命中缓存");

    let mut preview_en = extra_params("", "codex", "");
    preview_en.language = "en-US".to_string();
    let cached_en = h
        .preview_params(preview_en)
        .unwrap()
        .cached
        .expect("英文缓存");
    assert_eq!(cached_en.language, "en");
    assert_eq!(cached_en.headline, "English thread");
    let cached_zh = h
        .preview(WorkNotesRange::this_week())
        .unwrap()
        .cached
        .expect("中文缓存");
    assert_eq!(cached_zh.language, "zh-CN");
    assert_eq!(cached_zh.headline, "中文主线");
    assert_eq!(count_rows(&h, "summary_session_cache"), 2);
    assert_eq!(count_rows(&h, "summary_reports"), 2);
}

#[test]
fn cancelled_summaries_are_not_reused_after_a_language_switch() {
    let maps = vec![map_json("摘要"); 7];
    let runner = ScriptedRunner::succeeding(maps, [reduce_json()]).cancel_after_maps(2);
    let h = Harness::new(runner);
    for index in 0..5 {
        seed_eligible_at(
            &h,
            &format!("s{index}"),
            &format!("会话{index}"),
            "/proj/a",
            day(2026, 8, 18),
            10 + index as u32,
        );
    }
    let range = WorkNotesRange::this_week();
    h.job.begin(&range, "codex", None, "zh-CN").unwrap();
    let error = h.try_build(range.clone(), false).unwrap_err();
    assert!(error.contains("已取消"), "{error}");
    h.job.finish(Err(error)).unwrap();
    let first_maps = h
        .runner
        .recorded()
        .iter()
        .filter(|cmd| is_map_command(cmd))
        .count();
    assert!(first_maps < 5, "中文这轮应在跑完前取消：{first_maps}");

    h.job.begin(&range, "codex", None, "en-GB").unwrap();
    let mut params = extra_params("", "codex", "");
    params.language = "en".to_string();
    let dto = h.try_params(params).unwrap();
    assert_eq!(dto.language, "en");
    let maps = h
        .runner
        .recorded()
        .iter()
        .filter(|cmd| is_map_command(cmd))
        .count();
    assert_eq!(maps, first_maps + 5, "换语言后已完成的中文摘要不能复用");
    let english = h
        .runner
        .recorded()
        .iter()
        .filter(|cmd| prompt_of(cmd).contains("Below are one-sentence summaries"))
        .count();
    assert_eq!(english, 1);
}

#[test]
fn session_summary_cache_is_keyed_by_language() {
    let h = Harness::new(replies(
        &[&map_json("中文"), &map_json("English")],
        &[&reduce_json(), &reduce_json()],
    ));
    seed_eligible(&h, "ok", "/proj/statistics");
    h.summarize("codex", "ok", "codex").unwrap();
    let mut en = extra_params("", "codex", "");
    en.language = "en".to_string();
    h.try_params(en).unwrap();
    assert_eq!(h.map_count(), 2, "英文区间生成不能命中中文单会话缓存");
    h.try_params(extra_params("", "codex", "")).unwrap();
    assert_eq!(h.map_count(), 2, "中文区间生成命中已有的中文单会话缓存");
}

#[test]
fn version_manager_bin_dirs_are_found_and_version_read() {
    let home = tempfile::tempdir().unwrap();
    let nvm_default = home.path().join(".nvm/versions/node/v22.0.0/bin");
    let nvm_old = home.path().join(".nvm/versions/node/v20.0.0/bin");
    let fnm = home.path().join(".fnm/aliases/default/bin");
    let mise = home.path().join(".local/share/mise/shims");
    let asdf = home.path().join(".asdf/shims");
    let nvm_windows = home.path().join("AppData/Roaming/nvm/v22.0.0");
    let fnm_windows = home.path().join("AppData/Local/fnm/aliases/default");
    let mise_windows = home.path().join("AppData/Local/mise/shims");
    for dir in [
        &nvm_default,
        &nvm_old,
        &fnm,
        &mise,
        &asdf,
        &nvm_windows,
        &fnm_windows,
        &mise_windows,
    ] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::create_dir_all(home.path().join(".nvm/alias")).unwrap();
    std::fs::write(home.path().join(".nvm/alias/default"), "v22.0.0\n").unwrap();
    std::fs::write(nvm_default.join("gemini"), b"ok").unwrap();
    std::fs::write(mise.join("opencode"), b"ok").unwrap();
    std::fs::write(fnm.join("qwen"), b"ok").unwrap();

    let dirs = work_notes::version_manager_bin_dirs(home.path());
    assert_eq!(
        dirs.first(),
        Some(&nvm_default),
        "默认别名目录排在前面：{dirs:?}"
    );
    assert!(dirs.contains(&nvm_old));
    assert!(dirs.contains(&fnm));
    assert!(dirs.contains(&mise));
    assert!(dirs.contains(&asdf));
    assert!(dirs.contains(&nvm_windows));
    assert!(dirs.contains(&fnm_windows));
    assert!(dirs.contains(&mise_windows));
    assert!(!dirs.iter().any(|dir| dir.ends_with("missing")));

    let rows = work_notes::detect_with(
        |name| work_notes::which_in_dirs(name, &dirs),
        |path| {
            Ok(format!(
                "ver {}",
                path.file_name().unwrap().to_string_lossy()
            ))
        },
    );
    let gemini = rows.iter().find(|row| row.id == "gemini").unwrap();
    assert!(gemini.installed);
    assert_eq!(gemini.version.as_deref(), Some("ver gemini"));
    assert!(gemini.writes_session_dir);
    let opencode = rows.iter().find(|row| row.id == "opencode").unwrap();
    assert!(opencode.installed);
    assert_eq!(opencode.version.as_deref(), Some("ver opencode"));
    let qwen = rows.iter().find(|row| row.id == "qwen").unwrap();
    assert!(qwen.installed);
    assert!(!qwen.writes_session_dir);
    assert!(!rows.iter().find(|row| row.id == "codex").unwrap().installed);
}

#[test]
fn nvm_default_alias_ignores_paths_outside_the_version_root() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join(".nvm/versions/node");
    let version = root.join("v22.0.0/bin");
    std::fs::create_dir_all(&version).unwrap();
    std::fs::create_dir_all(home.path().join(".nvm/alias")).unwrap();
    let alias = home.path().join(".nvm/alias/default");

    // 三层 `..` 才从 versions/node 回到 home。未规范化的 join 结果和 outside/bin 不是同一条 PathBuf。
    let outside = home.path().join("outside/bin");
    std::fs::create_dir_all(&outside).unwrap();
    let relative = "../../../outside";
    let relative_joined = root.join(relative).join("bin");
    assert_eq!(
        relative_joined.canonicalize().unwrap(),
        outside.canonicalize().unwrap()
    );

    let absolute_root = tempfile::tempdir().unwrap();
    let absolute_bin = absolute_root.path().join("bin");
    std::fs::create_dir_all(&absolute_bin).unwrap();
    let absolute = absolute_root.path().to_string_lossy().into_owned();
    let absolute_joined = root.join(&absolute).join("bin");
    assert_eq!(absolute_joined, absolute_bin);

    let cases = [
        (relative.to_string(), relative_joined),
        (absolute, absolute_joined),
    ];
    for (raw, joined) in cases {
        assert!(joined.is_dir(), "{raw} fixture missing: {joined:?}");
        std::fs::write(&alias, format!("{raw}\n")).unwrap();
        let dirs = work_notes::version_manager_bin_dirs(home.path());
        assert!(
            !dirs.contains(&joined),
            "{raw} was joined onto the search path: {dirs:?}"
        );
        assert!(dirs.contains(&version), "{raw} dropped the version scan");
    }

    std::fs::write(&alias, "v22.0.0\n").unwrap();
    let dirs = work_notes::version_manager_bin_dirs(home.path());
    assert_eq!(dirs.first(), Some(&version));
}

#[test]
fn old_work_notes_cache_gains_language_without_dropping_rows() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        r#"
        CREATE TABLE summary_session_cache (
            source TEXT NOT NULL,
            session_id TEXT NOT NULL,
            fingerprint TEXT NOT NULL,
            engine TEXT NOT NULL,
            model TEXT NOT NULL,
            summary TEXT NOT NULL,
            created_at TEXT NOT NULL,
            PRIMARY KEY (source, session_id, fingerprint, engine, model)
        );
        INSERT INTO summary_session_cache
            VALUES ('codex', 's1', 'fp', 'codex', '', '旧摘要', '2026-08-19T00:00:00+08:00');
        CREATE TABLE summary_reports (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_at TEXT NOT NULL,
            range_key TEXT NOT NULL,
            range_kind TEXT NOT NULL,
            start_date TEXT NOT NULL,
            end_date TEXT NOT NULL,
            engine TEXT NOT NULL,
            model TEXT NOT NULL,
            extra_instructions TEXT NOT NULL,
            session_set_hash TEXT NOT NULL,
            skipped_sparse INTEGER NOT NULL,
            session_count INTEGER NOT NULL,
            project_count INTEGER NOT NULL,
            active_days INTEGER NOT NULL,
            total_tokens INTEGER NOT NULL,
            headline TEXT NOT NULL,
            entries_json TEXT NOT NULL,
            closing TEXT NOT NULL,
            failed_count INTEGER NOT NULL DEFAULT 0,
            failures_json TEXT NOT NULL DEFAULT '[]',
            actual_input_tokens INTEGER NOT NULL DEFAULT 0,
            actual_output_tokens INTEGER NOT NULL DEFAULT 0,
            actual_cost REAL,
            actual_unpriced INTEGER NOT NULL DEFAULT 1,
            UNIQUE (range_key, engine, model, extra_instructions, session_set_hash)
        );
        INSERT INTO summary_reports(
            created_at, range_key, range_kind, start_date, end_date, engine, model,
            extra_instructions, session_set_hash, skipped_sparse, session_count,
            project_count, active_days, total_tokens, headline, entries_json, closing,
            failed_count, failures_json, actual_input_tokens, actual_output_tokens,
            actual_cost, actual_unpriced
        ) VALUES (
            '2026-08-19T00:00:00+08:00', 'this_week:2026-08-17', 'this_week',
            '2026-08-17', '2026-08-19', 'codex', '', '', 'hash',
            0, 1, 1, 1, 10, '旧纪要', '[]', '收尾',
            0, '[]', 0, 0, NULL, 1
        );
        "#,
    )
    .unwrap();
    crate::store::init_schema(&conn).unwrap();
    crate::store::init_schema(&conn).unwrap();
    let (language, summary): (String, String) = conn
        .query_row(
            "SELECT language, summary FROM summary_session_cache",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(language, "zh-CN");
    assert_eq!(summary, "旧摘要");
    let (id, language, headline): (i64, String, String) = conn
        .query_row(
            "SELECT id, language, headline FROM summary_reports",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(id, 1);
    assert_eq!(language, "zh-CN");
    assert_eq!(headline, "旧纪要");
    conn.execute(
        "INSERT INTO summary_reports(
            created_at, range_key, range_kind, start_date, end_date, engine, model,
            extra_instructions, session_set_hash, language, skipped_sparse, session_count,
            project_count, active_days, total_tokens, headline, entries_json, closing
        ) VALUES (
            '2026-08-19T01:00:00+08:00', 'this_week:2026-08-17', 'this_week',
            '2026-08-17', '2026-08-19', 'codex', '', '', 'hash', 'en',
            0, 1, 1, 1, 10, 'English', '[]', 'end'
        )",
        [],
    )
    .unwrap();
    let index: String = conn
        .query_row(
            "SELECT name FROM sqlite_master WHERE name = 'idx_summary_reports_latest'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(index, "idx_summary_reports_latest");
}
