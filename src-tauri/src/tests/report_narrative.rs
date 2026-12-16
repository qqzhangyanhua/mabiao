use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use chrono::{Local, TimeZone};
use rusqlite::{params, Connection};

use crate::domain::{
    ConversationSessionRow, EngineCommand, PriceEntry, PriceOrigin, PriceTable, ReportDebugActKind,
    ReportDebugVerdictId, ReportDistilledDebugAct, ReportDistilledDebugStory,
    ReportDistilledEvolutionBucket, ReportDistilledHumanMoment, ReportDistilledPack,
    ReportDistilledTheme, ReportEvolutionGranularity, ReportHumanMomentTagId,
    ReportNarrativeCallId, ReportNarrativeCallStatus, ReportNarrativeParams, ReportNarrativeStatus,
    ReportPeriod, ReportPeriodKind, ReportPromptStyleId, ReportSemanticCoverage, ReportSemanticDto,
    ReportThemeDomainId, Source, UsageRecord, WorkNotesRange,
};
use crate::report::narrative::{self, NarrativeRunContext, ReportNarrativeJob};
use crate::report::semantic::cache::ANALYZER_VERSION;
use crate::store::{self, ConnectionSource};
use crate::work_notes::{
    self, CliGenerationGate, EngineError, EngineRunner, ProcessRunner, WorkNotesJob,
};

struct SingleConnSource {
    conn: Mutex<Connection>,
}

impl SingleConnSource {
    fn new(conn: Connection) -> Self {
        Self {
            conn: Mutex::new(conn),
        }
    }
}

impl ConnectionSource for SingleConnSource {
    fn read(&self) -> Result<MutexGuard<'_, Connection>, String> {
        Ok(self.conn.lock().expect("test read lock"))
    }

    fn write(&self) -> Result<MutexGuard<'_, Connection>, String> {
        Ok(self.conn.lock().expect("test write lock"))
    }
}

#[derive(Clone)]
struct ScriptedCallSpec {
    call1: Result<String, String>,
    call2: Result<String, String>,
    call3: Result<String, String>,
    delay_call1: Duration,
    delay_call2: Duration,
    cancel_on_call1: bool,
}

impl Default for ScriptedCallSpec {
    fn default() -> Self {
        Self {
            call1: Ok(codex_jsonl_output(
                r#"{"section_title":"AI 架构深潜周","evolution_summary":"从检索调优切向并发重构。","themes":[{"id":"theme-1","title":"存储与检索攻坚","summary":"集中啃透 SQLite 索引与缓存一致性。"}]}"#,
                1000,
                250,
            )),
            call2: Ok(claude_json_output(
                r#"{"debug_story":{"title":"午夜索引死锁破案记","subtitle":"三幕定位并发写入阻塞","verdict_title":"根因捕手","verdict_summary":"从表象一路追到锁顺序根因。","acts":[{"kind":"setup","title":"异象初现","narration":"并发刷新触发偶发锁冲突。"},{"kind":"twist","title":"线索反转","narration":"日志指向后台索引线程未及时释放事务。"},{"kind":"resolution","title":"一锤定音","narration":"改为读锁取快照后释放连接，彻底消除冲突。"}]},"human_moments_title":"本周金句瞬间","human_moments_subtitle":"高压排查下的幽默与定力","human_moments":[{"id":"moment-1","badge":"灵魂追问","note":"直击根因的一问省下十轮盲猜。"}]}"#,
                800,
                300,
            )),
            call3: Ok(grok_wrapped_output(
                r#"{"title":"深夜秩序重构师","description":"在稳健测试护栏下果断切开复杂模块边界。","traits":["以单测与基准为锚点稳步推进架构演进","偏好先剥离状态再并行验证假设","在高压排障中始终追问第一性根因"],"closing_quote":"把复杂留在设计里，把确定性留给下一次发布。"}"#,
                600,
                200,
            )),
            delay_call1: Duration::ZERO,
            delay_call2: Duration::ZERO,
            cancel_on_call1: false,
        }
    }
}

struct NarrativeTestRunner {
    spec: ScriptedCallSpec,
    recorded: Mutex<Vec<(ReportNarrativeCallId, EngineCommand)>>,
    in_flight: AtomicUsize,
    max_in_flight: AtomicUsize,
    call1_finished: AtomicBool,
    call3_saw_call1_done: AtomicBool,
}

impl NarrativeTestRunner {
    fn new(spec: ScriptedCallSpec) -> Self {
        Self {
            spec,
            recorded: Mutex::new(Vec::new()),
            in_flight: AtomicUsize::new(0),
            max_in_flight: AtomicUsize::new(0),
            call1_finished: AtomicBool::new(false),
            call3_saw_call1_done: AtomicBool::new(false),
        }
    }

    fn classify(command: &EngineCommand) -> ReportNarrativeCallId {
        let joined = format!("{}\n{}", command.args.join(" "), command.stdin);
        if joined.contains("report_narrative_themes.schema.json")
            || joined.contains("exploration themes")
            || joined.contains("Exploration Themes")
            || joined.contains("探索方向与阶段演进")
        {
            ReportNarrativeCallId::ThemesEvolution
        } else if joined.contains("report_narrative_highlights.schema.json")
            || joined.contains("Hardcore Debugging")
            || joined.contains("硬核排障三幕剧")
        {
            ReportNarrativeCallId::HighlightsPolish
        } else {
            ReportNarrativeCallId::PersonaClosing
        }
    }

    fn recorded(&self) -> Vec<(ReportNarrativeCallId, EngineCommand)> {
        self.recorded.lock().expect("recorded").clone()
    }

    fn max_in_flight(&self) -> usize {
        self.max_in_flight.load(Ordering::SeqCst)
    }

    fn call3_ran_after_call1(&self) -> bool {
        self.call3_saw_call1_done.load(Ordering::SeqCst)
    }
}

impl EngineRunner for NarrativeTestRunner {
    fn run(&self, command: &EngineCommand, cancel: &AtomicBool) -> Result<String, EngineError> {
        if cancel.load(Ordering::SeqCst) {
            return Err(EngineError::Cancelled);
        }
        let call_id = Self::classify(command);
        let active = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_in_flight.fetch_max(active, Ordering::SeqCst);

        if call_id == ReportNarrativeCallId::PersonaClosing {
            self.call3_saw_call1_done
                .store(self.call1_finished.load(Ordering::SeqCst), Ordering::SeqCst);
        }

        match call_id {
            ReportNarrativeCallId::ThemesEvolution if !self.spec.delay_call1.is_zero() => {
                thread::sleep(self.spec.delay_call1);
            }
            ReportNarrativeCallId::HighlightsPolish if !self.spec.delay_call2.is_zero() => {
                thread::sleep(self.spec.delay_call2);
            }
            _ => {}
        }

        self.recorded
            .lock()
            .expect("recorded")
            .push((call_id, command.clone()));

        if call_id == ReportNarrativeCallId::ThemesEvolution {
            if self.spec.cancel_on_call1 {
                cancel.store(true, Ordering::SeqCst);
            }
            self.call1_finished.store(true, Ordering::SeqCst);
        }

        self.in_flight.fetch_sub(1, Ordering::SeqCst);

        if cancel.load(Ordering::SeqCst) {
            return Err(EngineError::Cancelled);
        }

        let outcome = match call_id {
            ReportNarrativeCallId::ThemesEvolution => self.spec.call1.clone(),
            ReportNarrativeCallId::HighlightsPolish => self.spec.call2.clone(),
            ReportNarrativeCallId::PersonaClosing => self.spec.call3.clone(),
        };
        outcome.map_err(EngineError::Failed)
    }
}

fn codex_jsonl_output(payload_json: &str, input: i64, output: i64) -> String {
    let msg = serde_json::json!({
        "type": "item.completed",
        "item": { "type": "agent_message", "text": payload_json }
    });
    let turn = serde_json::json!({
        "type": "turn.completed",
        "usage": { "input_tokens": input, "output_tokens": output }
    });
    format!("{msg}\n{turn}")
}

fn claude_json_output(payload_json: &str, input: i64, output: i64) -> String {
    serde_json::json!({
        "result": payload_json,
        "usage": { "input_tokens": input, "output_tokens": output }
    })
    .to_string()
}

fn grok_wrapped_output(payload_json: &str, input: i64, output: i64) -> String {
    serde_json::json!({
        "text": format!("```json\n{payload_json}\n```"),
        "usage": { "inputTokens": input, "outputTokens": output }
    })
    .to_string()
}

fn fixed_now() -> chrono::DateTime<Local> {
    Local.with_ymd_and_hms(2026, 8, 12, 14, 0, 0).unwrap()
}

fn sample_week_period() -> ReportPeriod {
    ReportPeriod {
        kind: ReportPeriodKind::Week,
        offset: 0,
        from: None,
        to: None,
        include_current: false,
    }
}

fn sample_prices() -> PriceTable {
    PriceTable {
        prices: vec![PriceEntry {
            model: "gpt-5.1-codex".to_string(),
            provider: Some("official".to_string()),
            input: 2.0 / 1_000_000.0,
            output: 8.0 / 1_000_000.0,
            cache_read: 0.0,
            cache_creation: 0.0,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    }
}

fn seed_usage_and_semantic(conn: &Connection, dirty_pack: bool, fingerprint: &str) {
    let occurred = Local
        .with_ymd_and_hms(2026, 8, 5, 22, 30, 0)
        .unwrap()
        .to_rfc3339();
    let rec = UsageRecord {
        occurred_at: occurred,
        source: Source::Codex,
        model: "gpt-5.1-codex".to_string(),
        provider: "official".to_string(),
        project: "/Users/alice/secret-company-repo".to_string(),
        session_id: "sess-usage-1".to_string(),
        source_file: "/Users/alice/.codex/sessions/sess-1.jsonl".to_string(),
        input_tokens: 12_000,
        output_tokens: 4_000,
        cache_read_tokens: 2_000,
        cache_creation_tokens: 0,
        cache_creation_1h_tokens: 0,
        reasoning_tokens: 0,
        total_tokens: 18_000,
        native_cost: None,
        ttft_ms: None,
        decode_ms: None,
        service_tier: String::new(),
    };
    store::delete_records_for_file(conn, &rec.source_file).unwrap();
    store::insert_records(conn, &[rec]).unwrap();
    store::backfill_rollup(conn).unwrap();

    let raw_excerpt = if dirty_pack {
        "排查/opt/corp/prod.conf 与 /Users/alice/secret-company-repo/src/auth.rs 与 C:\\Users\\bob\\vault\\key.txt \
         以及 ~/机密项目/a.rs 时发现 secret-company-repo 报错，联系 alice@corp.example 连接 192.168.10.42:5432 \
         使用 sk-ant-api03-ABCDEF1234567890ABCDEF1234567890 \
         ```rust\nfn leaked_secret() { let api_key = \"sk-proj-1234567890123456789012345\"; }\n```"
    } else {
        "在 Project-01 中定位并发写锁冲突并切换到读锁快照"
    };

    let raw_quote = if dirty_pack {
        "为什么 secret-company-repo 的 postgres://admin:hunter2@10.0.0.5/db 总是超时 ```sql\nSELECT * FROM secrets;\n```"
    } else {
        "为什么锁顺序反了反而只在并发压测里复现？"
    };

    let pack = ReportDistilledPack {
        period_key: "week:2026-08-03:2026-08-09".to_string(),
        start_date: "2026-08-03".to_string(),
        end_date: "2026-08-09".to_string(),
        sampled_sessions: 12,
        top_terms: vec!["SQLite".to_string(), "Rust".to_string()],
        catchphrases: vec!["先跑单测".to_string()],
        ai_catchphrases: vec!["让我先看看".to_string()],
        frequent_prompts: vec!["继续".to_string()],
        slash_commands: vec!["/commit".to_string()],
        languages: vec!["Rust".to_string(), "TypeScript".to_string()],
        prompt_style: Some(ReportPromptStyleId::DetailedArchitect),
        annual_dialogue: None,
        themes: vec![ReportDistilledTheme {
            id: "theme-1".to_string(),
            domain: ReportThemeDomainId::DataStorage,
            session_count: 8,
            share_pct: 67,
            keywords: vec!["SQLite".to_string(), "索引".to_string()],
            peak_bucket: Some("W1".to_string()),
            project_aliases: vec!["Project-01".to_string()],
        }],
        evolution_granularity: ReportEvolutionGranularity::MonthWeek,
        evolution_buckets: vec![ReportDistilledEvolutionBucket {
            bucket: "W1".to_string(),
            total_sessions: 8,
            dominant_theme_id: Some("theme-1".to_string()),
            dominant_domain: Some(ReportThemeDomainId::DataStorage),
        }],
        debug_story: Some(ReportDistilledDebugStory {
            date: "2026-08-05".to_string(),
            project_alias: Some("Project-01".to_string()),
            turn_count: 9,
            verdict_id: ReportDebugVerdictId::RootCauseHunter,
            acts: vec![
                ReportDistilledDebugAct {
                    kind: ReportDebugActKind::Setup,
                    excerpt: raw_excerpt.to_string(),
                },
                ReportDistilledDebugAct {
                    kind: ReportDebugActKind::Twist,
                    excerpt: "发现后台任务与主查询共用写锁".to_string(),
                },
                ReportDistilledDebugAct {
                    kind: ReportDebugActKind::Resolution,
                    excerpt: "拆离读池并释放连接后压测全绿".to_string(),
                },
            ],
        }),
        human_moments: vec![ReportDistilledHumanMoment {
            id: "moment-1".to_string(),
            tag: ReportHumanMomentTagId::SoulQuestion,
            date: "2026-08-05".to_string(),
            project_alias: Some("Project-01".to_string()),
            quote: raw_quote.to_string(),
        }],
    };

    let semantic = ReportSemanticDto {
        period_key: "week:2026-08-03:2026-08-09".to_string(),
        start_date: "2026-08-03".to_string(),
        end_date: "2026-08-09".to_string(),
        analyzer_version: ANALYZER_VERSION,
        from_cache: false,
        coverage: ReportSemanticCoverage {
            total_sessions: 12,
            ready_sessions: 12,
            sampled_sessions: 12,
            ..ReportSemanticCoverage::default()
        },
        top_tools: Vec::new(),
        tool_skill_usage: None,
        vocabulary: None,
        themes: None,
        debug_story: None,
        human_moments: None,
        distilled_fingerprint: fingerprint.to_string(),
        distilled_pack: pack,
        cards_manifest: Vec::new(),
    };
    let payload_json = serde_json::to_string(&semantic).unwrap();
    conn.execute(
        r#"
        INSERT OR REPLACE INTO report_semantic_cache(
            period_key, session_set_fingerprint, analyzer_version, payload_json, created_at
        )
        VALUES(?1, 'sem-fp-1', ?2, ?3, '2026-08-10T00:00:00Z')
        "#,
        params![
            "week:2026-08-03:2026-08-09",
            i64::from(ANALYZER_VERSION),
            payload_json
        ],
    )
    .unwrap();
}

#[test]
fn dry_run_audit_has_zero_code_secrets_paths_or_real_projects_and_matches_pricing() {
    let conn = store::open_memory().unwrap();
    seed_usage_and_semantic(&conn, true, "fp-dirty-1");
    let prices = sample_prices();
    let params = ReportNarrativeParams {
        period: sample_week_period(),
        engine_id: "codex".to_string(),
        model: String::new(),
        language: "zh-CN".to_string(),
        force: false,
    };

    let preview = narrative::preview(&conn, &prices, &params, fixed_now()).unwrap();
    assert_eq!(preview.estimated_calls, 3);
    assert_eq!(preview.dry_run_calls.len(), 3);
    assert!(preview.has_semantic_pack);
    assert!(!preview.writes_session_dir);
    assert!(!preview.cache_hit);

    let all_prompts: String = preview
        .dry_run_calls
        .iter()
        .map(|call| call.prompt.as_str())
        .collect::<Vec<_>>()
        .join("\n");

    // 严禁任何源码块、明文密钥、绝对路径、邮箱、私网 IP 或真实项目名外发。
    for forbidden in [
        "```",
        "leaked_secret",
        "SELECT * FROM secrets",
        "sk-ant-api03",
        "sk-proj-",
        "hunter2",
        "/Users/alice",
        "/opt/corp/prod.conf",
        "C:\\Users\\bob",
        "vault\\key.txt",
        "key.txt",
        "机密项目",
        "alice@corp.example",
        "192.168.10.42",
        "10.0.0.5",
        "secret-company-repo",
    ] {
        assert!(
            !all_prompts.contains(forbidden),
            "Dry-Run 审计负载不得包含敏感片段 `{forbidden}`：\n{all_prompts}"
        );
    }
    assert!(
        all_prompts.contains("Project-01"),
        "Dry-Run 审计负载应保留匿名项目代号 Project-01"
    );

    // 费用预估与定价表口径严格一致：input=$2/1M, output=$8/1M。
    let expected_input: i64 = preview
        .dry_run_calls
        .iter()
        .map(|c| c.estimated_input_tokens)
        .sum();
    let expected_output: i64 = preview
        .dry_run_calls
        .iter()
        .map(|c| c.estimated_output_tokens)
        .sum();
    assert_eq!(preview.estimated_input_tokens, expected_input);
    assert_eq!(preview.estimated_output_tokens, expected_output);
    assert!(!preview.estimated_unpriced);
    let expected_cost = (expected_input as f64) * (2.0 / 1_000_000.0)
        + (expected_output as f64) * (8.0 / 1_000_000.0);
    let actual_cost = preview.estimated_cost.expect("应按价目表估算费用");
    assert!(
        (actual_cost - expected_cost).abs() < 1e-12,
        "费用预估 {actual_cost} 应与定价表口径 {expected_cost} 一致"
    );

    // 切换英文应产出英文主提示词。
    let en_preview = narrative::preview(
        &conn,
        &prices,
        &ReportNarrativeParams {
            language: "en".to_string(),
            ..params
        },
        fixed_now(),
    )
    .unwrap();
    assert!(en_preview.dry_run_calls[0]
        .prompt
        .contains("Exploration Themes"));
    assert!(en_preview.dry_run_calls[2]
        .prompt
        .contains("Coding Persona"));
}

#[test]
fn orchestrates_call1_and_call2_in_parallel_then_call3_with_call1_output() {
    let conn = store::open_memory().unwrap();
    seed_usage_and_semantic(&conn, false, "fp-clean-1");
    let source = SingleConnSource::new(conn);
    let prices = sample_prices();
    let runner = NarrativeTestRunner::new(ScriptedCallSpec {
        delay_call1: Duration::from_millis(60),
        delay_call2: Duration::from_millis(60),
        ..ScriptedCallSpec::default()
    });
    let job = ReportNarrativeJob::new();
    let (run_id, _) = job.begin("week:2026-08-03:2026-08-09".to_string()).unwrap();
    let app_dir = tempfile::tempdir().unwrap();
    let params = ReportNarrativeParams {
        period: sample_week_period(),
        engine_id: "codex".to_string(),
        model: String::new(),
        language: "zh-CN".to_string(),
        force: false,
    };

    let dto = narrative::generate(
        &source,
        NarrativeRunContext {
            prices: &prices,
            params: &params,
            now: fixed_now(),
            runner: &runner,
            app_data_dir: app_dir.path(),
            job: &job,
            run_id,
        },
    )
    .unwrap();
    job.finish(run_id, Ok(dto.clone()));

    assert_eq!(runner.recorded().len(), 3);
    assert_eq!(
        runner.max_in_flight(),
        2,
        "Call 1 与 Call 2 必须并行运行且并发上限不超过 2"
    );
    assert!(
        runner.call3_ran_after_call1(),
        "Call 3 必须在 Call 1 完成后才启动"
    );

    // 验证 Call 3 拿到了 Call 1 润色后的探索方向摘要。
    let call3_cmd = runner
        .recorded()
        .into_iter()
        .find(|(id, _)| *id == ReportNarrativeCallId::PersonaClosing)
        .map(|(_, cmd)| cmd)
        .unwrap();
    assert!(call3_cmd.stdin.contains("AI 架构深潜周"));
    assert!(call3_cmd.stdin.contains("存储与检索攻坚"));

    // 验证三区块内容与实际消耗汇总。
    assert_eq!(dto.themes.as_ref().unwrap().section_title, "AI 架构深潜周");
    assert_eq!(
        dto.highlights
            .as_ref()
            .unwrap()
            .debug_story
            .as_ref()
            .unwrap()
            .title,
        "午夜索引死锁破案记"
    );
    assert_eq!(dto.persona.as_ref().unwrap().title, "深夜秩序重构师");
    assert_eq!(dto.actual_input_tokens, 2400);
    assert_eq!(dto.actual_output_tokens, 750);
    assert!(!dto.actual_unpriced);
    let expected_actual = 2400.0 * (2.0 / 1_000_000.0) + 750.0 * (8.0 / 1_000_000.0);
    assert!((dto.actual_cost.unwrap() - expected_actual).abs() < 1e-12);
    assert!(dto
        .call_reports
        .iter()
        .all(|r| r.status == ReportNarrativeCallStatus::Success && r.error.is_none()));
}

#[test]
fn single_call_failure_timeout_or_invalid_json_falls_back_independently_with_raw_stderr() {
    let conn = store::open_memory().unwrap();
    seed_usage_and_semantic(&conn, false, "fp-fallback-1");
    let source = SingleConnSource::new(conn);
    let prices = sample_prices();
    let app_dir = tempfile::tempdir().unwrap();
    let raw_stderr = "error: unexpected argument '--json-schema' found\nUsage: codex exec";

    // Case 1: Call 1 返回原始 stderr，Call 2 返回非法 JSON，Call 3 仍正常产出。
    let runner = NarrativeTestRunner::new(ScriptedCallSpec {
        call1: Err(raw_stderr.to_string()),
        call2: Ok("抱歉，我无法输出 JSON".to_string()),
        ..ScriptedCallSpec::default()
    });
    let job = ReportNarrativeJob::new();
    let (run_id, _) = job.begin("week:2026-08-03:2026-08-09".to_string()).unwrap();
    let params = ReportNarrativeParams {
        period: sample_week_period(),
        engine_id: "codex".to_string(),
        model: String::new(),
        language: "zh-CN".to_string(),
        force: false,
    };

    let dto = narrative::generate(
        &source,
        NarrativeRunContext {
            prices: &prices,
            params: &params,
            now: fixed_now(),
            runner: &runner,
            app_data_dir: app_dir.path(),
            job: &job,
            run_id,
        },
    )
    .unwrap();
    job.finish(run_id, Ok(dto.clone()));

    assert!(dto.themes.is_none(), "Call 1 失败应独立回退为 None");
    assert!(
        dto.highlights.is_none(),
        "Call 2 非法 JSON 应独立回退为 None"
    );
    assert!(dto.persona.is_some(), "Call 3 仍应正常产出润色文案");
    assert_eq!(
        dto.call_reports[0].status,
        ReportNarrativeCallStatus::Fallback
    );
    assert_eq!(
        dto.call_reports[0].error.as_deref(),
        Some(raw_stderr),
        "原始 stderr 必须原样透传给界面"
    );
    assert_eq!(
        dto.call_reports[1].status,
        ReportNarrativeCallStatus::Fallback
    );
    assert!(dto.call_reports[1]
        .error
        .as_deref()
        .unwrap_or("")
        .contains("JSON"));
    assert_eq!(
        dto.call_reports[2].status,
        ReportNarrativeCallStatus::Success
    );

    // Case 2: Call 3 超时，Call 1 & 2 仍保持成功，不污染其它区块。
    let runner_timeout = NarrativeTestRunner::new(ScriptedCallSpec {
        call3: Err("引擎调用超时".to_string()),
        ..ScriptedCallSpec::default()
    });
    let (run_id2, _) = job.begin("week:2026-08-03:2026-08-09".to_string()).unwrap();
    let dto2 = narrative::generate(
        &source,
        NarrativeRunContext {
            prices: &prices,
            params: &params,
            now: fixed_now(),
            runner: &runner_timeout,
            app_data_dir: app_dir.path(),
            job: &job,
            run_id: run_id2,
        },
    )
    .unwrap();
    job.finish(run_id2, Ok(dto2.clone()));

    assert!(dto2.themes.is_some());
    assert!(dto2.highlights.is_some());
    assert!(dto2.persona.is_none());
    assert_eq!(
        dto2.call_reports[2].status,
        ReportNarrativeCallStatus::Fallback
    );
    assert_eq!(dto2.call_reports[2].error.as_deref(), Some("引擎调用超时"));
}

#[test]
fn cancellation_aborts_before_call3_and_releases_job_status() {
    let conn = store::open_memory().unwrap();
    seed_usage_and_semantic(&conn, false, "fp-cancel-1");
    let source = SingleConnSource::new(conn);
    let prices = sample_prices();
    let runner = NarrativeTestRunner::new(ScriptedCallSpec {
        cancel_on_call1: true,
        ..ScriptedCallSpec::default()
    });
    let job = ReportNarrativeJob::new();
    let (run_id, _) = job.begin("week:2026-08-03:2026-08-09".to_string()).unwrap();
    let app_dir = tempfile::tempdir().unwrap();
    let params = ReportNarrativeParams {
        period: sample_week_period(),
        engine_id: "codex".to_string(),
        model: String::new(),
        language: "zh-CN".to_string(),
        force: false,
    };

    let outcome = narrative::generate(
        &source,
        NarrativeRunContext {
            prices: &prices,
            params: &params,
            now: fixed_now(),
            runner: &runner,
            app_data_dir: app_dir.path(),
            job: &job,
            run_id,
        },
    );
    assert!(outcome.is_err());
    job.finish(run_id, outcome);

    let snapshot = job.snapshot();
    assert_eq!(snapshot.status, ReportNarrativeStatus::Cancelled);
    assert!(
        !runner
            .recorded()
            .iter()
            .any(|(id, _)| *id == ReportNarrativeCallId::PersonaClosing),
        "取消后绝不启动 Call 3"
    );
}

#[test]
fn shared_cli_gate_blocks_concurrent_work_notes_and_report_narrative_in_both_directions() {
    let gate = Arc::new(CliGenerationGate::new());
    let work_notes_job = WorkNotesJob::with_gate(Arc::clone(&gate));
    let narrative_job = ReportNarrativeJob::with_gate(Arc::clone(&gate));

    // 1. 工作纪要运行中 -> 拒绝报告叙事增强。
    work_notes_job
        .begin(&WorkNotesRange::today(), "codex", None, "zh-CN")
        .unwrap();
    let err = narrative_job
        .begin("week:2026-08-03:2026-08-09".to_string())
        .unwrap_err();
    assert!(
        err.contains("工作纪要"),
        "互斥提示应清晰告知工作纪要正在运行：{err}"
    );
    work_notes_job.finish(Err("failed".to_string())).unwrap();

    // 2. 报告叙事增强运行中 -> 拒绝工作纪要与单条会话摘要。
    let (run_id, _) = narrative_job
        .begin("week:2026-08-03:2026-08-09".to_string())
        .unwrap();
    let err_notes = work_notes_job
        .begin(&WorkNotesRange::today(), "codex", None, "zh-CN")
        .unwrap_err();
    assert!(
        err_notes.contains("报告叙事增强"),
        "互斥提示应清晰告知报告叙事增强正在运行：{err_notes}"
    );
    let err_session = work_notes_job
        .begin_session_summary("codex", None)
        .unwrap_err();
    assert!(err_session.contains("报告叙事增强"));

    // 3. 报告叙事后台任务 panic 时仍能自动释放互斥闸门。
    narrative_job.run_generation(run_id, || -> Result<_, String> {
        panic!("simulated worker panic");
    });
    assert_eq!(
        narrative_job.snapshot().status,
        ReportNarrativeStatus::Error
    );
    work_notes_job
        .begin(&WorkNotesRange::today(), "codex", None, "zh-CN")
        .expect("报告叙事异常结束后必须释放共享 CLI 互斥闸门");
    work_notes_job.finish(Err("done".to_string())).unwrap();
}

#[test]
fn writes_session_dir_engines_register_generated_identity_without_deducting_usage_kpi() {
    let conn = store::open_memory().unwrap();
    seed_usage_and_semantic(&conn, false, "fp-identity-1");
    let source = SingleConnSource::new(conn);
    let prices = sample_prices();
    let app_dir = tempfile::tempdir().unwrap();

    // Grok：钉死 session_id（`-s <uuid>`）并写进 work_notes_generated_sessions。
    let runner_grok = NarrativeTestRunner::new(ScriptedCallSpec::default());
    let job = ReportNarrativeJob::new();
    let (run_id, _) = job.begin("week:2026-08-03:2026-08-09".to_string()).unwrap();
    let grok_params = ReportNarrativeParams {
        period: sample_week_period(),
        engine_id: "grok".to_string(),
        model: String::new(),
        language: "zh-CN".to_string(),
        force: false,
    };
    let dto = narrative::generate(
        &source,
        NarrativeRunContext {
            prices: &prices,
            params: &grok_params,
            now: fixed_now(),
            runner: &runner_grok,
            app_data_dir: app_dir.path(),
            job: &job,
            run_id,
        },
    )
    .unwrap();
    job.finish(run_id, Ok(dto));

    let pinned_ids: Vec<String> = runner_grok
        .recorded()
        .into_iter()
        .filter_map(|(_, cmd)| cmd.session_id)
        .collect();
    assert_eq!(pinned_ids.len(), 3, "Grok 3 次调用均须钉死 session_id");

    // Gemini：靠专用空工作目录与 projectHash 识别。
    let runner_gemini = NarrativeTestRunner::new(ScriptedCallSpec::default());
    let (run_id2, _) = job.begin("week:2026-08-03:2026-08-09".to_string()).unwrap();
    let gemini_params = ReportNarrativeParams {
        period: sample_week_period(),
        engine_id: "gemini".to_string(),
        model: String::new(),
        language: "zh-CN".to_string(),
        force: false,
    };
    let dto2 = narrative::generate(
        &source,
        NarrativeRunContext {
            prices: &prices,
            params: &gemini_params,
            now: fixed_now(),
            runner: &runner_gemini,
            app_data_dir: app_dir.path(),
            job: &job,
            run_id: run_id2,
        },
    )
    .unwrap();
    job.finish(run_id2, Ok(dto2));

    let work_dir = runner_gemini.recorded()[0].1.cwd.clone();
    let conn = source.read().unwrap();
    let mut rows = vec![
        ConversationSessionRow {
            source: "grok".to_string(),
            session_id: pinned_ids[0].clone(),
            project: "/tmp/other".to_string(),
            ..ConversationSessionRow::default()
        },
        ConversationSessionRow {
            source: "gemini".to_string(),
            session_id: "gem-1".to_string(),
            project: work_notes::gemini_project_hash(&work_dir.to_string_lossy()),
            ..ConversationSessionRow::default()
        },
        ConversationSessionRow {
            source: "codex".to_string(),
            session_id: "normal-user-session".to_string(),
            project: "/Users/alice/normal".to_string(),
            ..ConversationSessionRow::default()
        },
    ];
    work_notes::decorate_sessions(&conn, &mut rows).unwrap();
    assert!(
        rows[0].generated_by_work_notes,
        "Grok 落盘会话应打码表生成标记"
    );
    assert!(
        rows[1].generated_by_work_notes,
        "Gemini 落盘会话应通过专用工作目录哈希打码表生成标记"
    );
    assert!(!rows[2].generated_by_work_notes, "普通用户会话不得误标");

    // 确认消耗记录 token KPI 丝毫未被动过（不从 KPI 扣除）。
    let report = crate::report::build(&conn, &prices, sample_week_period(), fixed_now()).unwrap();
    assert_eq!(report.totals.total_tokens, 18_000);
}

#[test]
fn narrative_cache_reuses_exact_key_and_invalidates_on_language_or_fingerprint_change() {
    let conn = store::open_memory().unwrap();
    seed_usage_and_semantic(&conn, false, "fp-cache-v1");
    let source = SingleConnSource::new(conn);
    let prices = sample_prices();
    let app_dir = tempfile::tempdir().unwrap();
    let job = ReportNarrativeJob::new();

    let zh_params = ReportNarrativeParams {
        period: sample_week_period(),
        engine_id: "codex".to_string(),
        model: String::new(),
        language: "zh-CN".to_string(),
        force: false,
    };

    // 首次生成：调用 3 次并写入缓存。
    let runner1 = NarrativeTestRunner::new(ScriptedCallSpec::default());
    let (id1, _) = job.begin("week:2026-08-03:2026-08-09".to_string()).unwrap();
    let first = narrative::generate(
        &source,
        NarrativeRunContext {
            prices: &prices,
            params: &zh_params,
            now: fixed_now(),
            runner: &runner1,
            app_data_dir: app_dir.path(),
            job: &job,
            run_id: id1,
        },
    )
    .unwrap();
    job.finish(id1, Ok(first.clone()));
    assert!(!first.from_cache);
    assert_eq!(runner1.recorded().len(), 3);

    // 二次同键调用：直接命中缓存，不调用 runner。
    let runner2 = NarrativeTestRunner::new(ScriptedCallSpec::default());
    let (id2, _) = job.begin("week:2026-08-03:2026-08-09".to_string()).unwrap();
    let second = narrative::generate(
        &source,
        NarrativeRunContext {
            prices: &prices,
            params: &zh_params,
            now: fixed_now(),
            runner: &runner2,
            app_data_dir: app_dir.path(),
            job: &job,
            run_id: id2,
        },
    )
    .unwrap();
    job.finish(id2, Ok(second.clone()));
    assert!(second.from_cache);
    assert_eq!(runner2.recorded().len(), 0);
    assert_eq!(second.persona, first.persona);

    // 切换英文：缓存键不同，必须重新执行 3 次英文提示词调用。
    let en_params = ReportNarrativeParams {
        language: "en".to_string(),
        ..zh_params.clone()
    };
    let runner_en = NarrativeTestRunner::new(ScriptedCallSpec {
        call3: Ok(codex_jsonl_output(
            r#"{"title":"Midnight Systems Architect","description":"Clean concurrency refactors.","traits":["Tests first","Root-cause driven"],"closing_quote":"Ship deterministic code."}"#,
            500,
            150,
        )),
        ..ScriptedCallSpec::default()
    });
    let (id3, _) = job.begin("week:2026-08-03:2026-08-09".to_string()).unwrap();
    let en_dto = narrative::generate(
        &source,
        NarrativeRunContext {
            prices: &prices,
            params: &en_params,
            now: fixed_now(),
            runner: &runner_en,
            app_data_dir: app_dir.path(),
            job: &job,
            run_id: id3,
        },
    )
    .unwrap();
    job.finish(id3, Ok(en_dto.clone()));
    assert!(!en_dto.from_cache);
    assert_eq!(runner_en.recorded().len(), 3);
    assert_eq!(
        en_dto.persona.as_ref().unwrap().title,
        "Midnight Systems Architect"
    );

    // 切回中文仍能命中先前中文缓存（双语互不覆盖）。
    let preview_zh =
        narrative::preview(&source.read().unwrap(), &prices, &zh_params, fixed_now()).unwrap();
    assert!(preview_zh.cache_hit);
    assert_eq!(
        preview_zh.cached.unwrap().persona.unwrap().title,
        "深夜秩序重构师"
    );

    // Stage 2 蒸馏指纹变更后，旧缓存自动失效。
    seed_usage_and_semantic(&source.write().unwrap(), false, "fp-cache-v2");
    let preview_after_fp =
        narrative::preview(&source.read().unwrap(), &prices, &zh_params, fixed_now()).unwrap();
    assert!(!preview_after_fp.cache_hit);
    assert!(preview_after_fp.cached.is_none());
}

#[test]
#[ignore = "需要本机已登录的 Codex CLI"]
fn report_narrative_codex_spawn_smoke() {
    let conn = store::open_memory().unwrap();
    seed_usage_and_semantic(&conn, false, "fp-live-smoke");
    let source = SingleConnSource::new(conn);
    let prices = sample_prices();
    let app_dir = tempfile::tempdir().unwrap();
    let job = ReportNarrativeJob::new();
    let (run_id, _) = job.begin("week:2026-08-03:2026-08-09".to_string()).unwrap();
    let params = ReportNarrativeParams {
        period: sample_week_period(),
        engine_id: "codex".to_string(),
        model: String::new(),
        language: "zh-CN".to_string(),
        force: true,
    };
    let dto = narrative::generate(
        &source,
        NarrativeRunContext {
            prices: &prices,
            params: &params,
            now: fixed_now(),
            runner: &ProcessRunner,
            app_data_dir: app_dir.path(),
            job: &job,
            run_id,
        },
    )
    .unwrap();
    job.finish(run_id, Ok(dto.clone()));
    assert_eq!(dto.call_reports.len(), 3);
}
