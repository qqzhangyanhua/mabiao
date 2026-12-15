use crate::domain::{ConversationQuery, ConversationSessionRow, IngestIssue};
use crate::ingest::{CatalogMode, CatalogProgress, PathOverrides};
use crate::test_support::*;
use rusqlite::Connection;

fn seed(home: &std::path::Path, relative_path: &str, contents: &str) -> std::path::PathBuf {
    let path = home.join(relative_path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, contents).unwrap();
    path
}

fn seed_codex_usage_and_conversation(home: &std::path::Path) {
    seed(home, ".codex/sessions/one.jsonl", &fixture("codex.jsonl"));
    seed(
        home,
        ".codex/sessions/2026/08/rollout-conv-1.jsonl",
        &fixture("codex-conversation.jsonl"),
    );
}

fn catalog(conn: &Connection) -> Vec<ConversationSessionRow> {
    let query = ConversationQuery {
        page_size: Some(200),
        ..ConversationQuery::default()
    };
    let mut rows = crate::conversation::sessions_page(conn, &query)
        .unwrap()
        .rows;
    rows.sort_by(|a, b| (&a.source, &a.session_id).cmp(&(&b.source, &b.session_id)));
    rows
}

fn identities(rows: &[ConversationSessionRow]) -> Vec<(String, String)> {
    rows.iter()
        .map(|row| (row.source.clone(), row.session_id.clone()))
        .collect()
}

fn refresh_catalogs(
    conn: &Connection,
    home: &std::path::Path,
    mode: CatalogMode,
) -> (Vec<IngestIssue>, Vec<CatalogProgress>) {
    let mut progress = Vec::new();
    let issues = ingest::refresh_conversation_catalogs_with_overrides(
        || Ok::<_, String>(conn),
        home,
        &PathOverrides::new(),
        mode,
        |step| {
            // 回调发生在来源之间：上一个来源必须已经提交并释放，不能还挂着事务。
            assert!(
                conn.is_autocommit(),
                "对话目录阶段在来源之间仍持有事务：{step:?}"
            );
            progress.push(step);
        },
    )
    .unwrap();
    (issues, progress)
}

fn rollup_rows(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM usage_rollup", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn usage_phase_commits_records_and_rollup_but_leaves_the_conversation_catalog_alone() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    seed_codex_usage_and_conversation(home);
    let conn = store::open_memory().unwrap();
    store::backfill_rollup(&conn).unwrap();

    let mut progress = Vec::new();
    let report = ingest::ingest_usage_with_progress(&conn, home, |step| {
        assert!(!conn.is_autocommit(), "进度先于用量提交");
        progress.push(step);
    })
    .unwrap();

    let total = Source::ALL.len();
    assert_eq!(progress.len(), total + 1);
    for (done, (step, source)) in progress.iter().zip(Source::ALL).enumerate() {
        assert_eq!(
            (step.done, step.total, step.source),
            (done, total, Some(source.as_str()))
        );
    }
    assert_eq!(
        progress
            .last()
            .map(|step| (step.done, step.total, step.source)),
        Some((total, total, None))
    );

    assert!(conn.is_autocommit(), "用量阶段返回前必须已提交");
    assert_eq!(report.files_failed, 0);
    assert!(report.conversation_issues.is_empty());
    assert!(!report.partial_success);
    let records = store::load_all(&conn).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records.iter().map(|r| r.total_tokens).sum::<i64>(), 19113);
    assert!(rollup_rows(&conn) > 0, "用量阶段要同步预聚合");
    assert!(catalog(&conn).is_empty(), "用量阶段不该写对话目录");
}

#[test]
fn usage_upgrade_only_reparses_sources_with_changed_rules() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let codex = fixture("codex.jsonl").replace(
        "\"last_token_usage\":{",
        "\"last_token_usage\":{\"service_tier\":\"priority\",",
    );
    seed(home, ".codex/sessions/one.jsonl", &codex);
    seed(
        home,
        ".grok/sessions/proj/sess-a/updates.jsonl",
        &fixture("grok-updates.jsonl"),
    );
    let conn = store::open_memory().unwrap();
    let env = crate::scan_paths::ScanEnv::new(home);
    let first = ingest::ingest_usage_with_env(&conn, &env).unwrap();
    assert_eq!(first.files_parsed, 2);

    conn.execute("UPDATE ingested_files SET adapter_version = 44", [])
        .unwrap();
    conn.execute("UPDATE usage_records SET service_tier = ''", [])
        .unwrap();

    let snapshot = ingest::load_scan_cache(&conn).unwrap();
    assert!(ingest::scan_is_stale_with_env(&snapshot, &env).unwrap());
    let upgraded = ingest::ingest_usage_with_env(&conn, &env).unwrap();
    let grok = upgraded
        .sources
        .iter()
        .find(|row| row.source == "grok")
        .unwrap();
    let codex = upgraded
        .sources
        .iter()
        .find(|row| row.source == "codex")
        .unwrap();
    assert_eq!((grok.files_parsed, grok.files_skipped), (0, 1));
    assert_eq!((codex.files_parsed, codex.files_skipped), (1, 0));
    assert_eq!(upgraded.files_failed, 0);
    assert!(store::load_all(&conn)
        .unwrap()
        .iter()
        .any(|record| { record.source == Source::Codex && record.service_tier == "priority" }));

    let snapshot = ingest::load_scan_cache(&conn).unwrap();
    assert!(!ingest::scan_is_stale_with_env(&snapshot, &env).unwrap());
}

#[test]
fn usage_upgrade_keeps_truncation_protection_for_compatible_caches() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let path = ".pi/agent/sessions/proj/one.jsonl";
    let pi = fixture("pi.jsonl");
    seed(home, path, &pi);
    let conn = store::open_memory().unwrap();
    let env = crate::scan_paths::ScanEnv::new(home);
    let first = ingest::ingest_usage_with_env(&conn, &env).unwrap();
    assert_eq!(first.records_written, 2);
    conn.execute("UPDATE ingested_files SET adapter_version = 44", [])
        .unwrap();

    let truncated = pi.lines().take(4).collect::<Vec<_>>().join("\n");
    seed(home, path, &truncated);
    let report = ingest::ingest_usage_with_env(&conn, &env).unwrap();

    assert_eq!(report.files_failed, 1);
    assert_eq!(report.files_parsed, 0);
    assert!(report.issues[0]
        .message
        .contains("解析记录从 2 条降为 1 条"));
    assert_eq!(store::load_all(&conn).unwrap().len(), 2);
}

#[test]
fn usage_phase_report_ignores_conversation_problems() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    seed(
        home,
        ".codex/sessions/2026/08/rollout-broken.jsonl",
        "{not-json\n",
    );
    let conn = store::open_memory().unwrap();

    let full = ingest::ingest_all_with_overrides(&conn, home, &PathOverrides::new()).unwrap();
    assert!(
        !full.conversation_issues.is_empty(),
        "前提：完整摄取应报出对话记录问题"
    );

    let conn = store::open_memory().unwrap();
    let usage = ingest::ingest_usage_with_overrides(&conn, home, &PathOverrides::new()).unwrap();
    assert!(usage.conversation_issues.is_empty());
    assert_eq!(
        usage.partial_success,
        usage.files_failed > 0 || !usage.issues.is_empty()
    );
}

#[test]
fn catalog_phase_after_usage_phase_publishes_new_conversation_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    seed_codex_usage_and_conversation(home);
    let conn = store::open_memory().unwrap();
    ingest::ingest_usage_with_overrides(&conn, home, &PathOverrides::new()).unwrap();
    assert!(catalog(&conn).is_empty());

    let (issues, progress) = refresh_catalogs(&conn, home, CatalogMode::Full);

    assert!(issues.is_empty(), "unexpected issues: {issues:?}");
    let rows = catalog(&conn);
    let conv = rows
        .iter()
        .find(|row| row.source == "codex" && row.session_id == "conv-1")
        .expect("新会话应出现在对话目录里");
    assert_eq!(conv.title, "发布 Tray 客户端版本支持图片编辑透传");
    assert_eq!(conv.model, "gpt-5.6-sol");
    assert!(!conv.started_at.is_empty());
    assert!(!conv.ended_at.is_empty());

    let total = progress.last().unwrap().total;
    assert!(total > 1);
    let expected: Vec<CatalogProgress> = (0..total)
        .map(|done| CatalogProgress {
            done,
            total,
            source: Some(progress[done].source.unwrap()),
            finished: false,
            bytes_done: progress[done].bytes_done,
            bytes_total: progress[done].bytes_total,
        })
        .chain(std::iter::once(CatalogProgress {
            done: total,
            total,
            source: None,
            finished: true,
            bytes_done: progress.last().unwrap().bytes_total,
            bytes_total: progress.last().unwrap().bytes_total,
        }))
        .collect();
    assert_eq!(progress, expected);
    assert!(
        progress.last().unwrap().bytes_total > 0,
        "目录阶段应汇总待解析文件字节数"
    );
    assert!(
        progress
            .windows(2)
            .all(|pair| pair[0].bytes_done <= pair[1].bytes_done),
        "bytes_done 必须单调不减：{progress:?}"
    );
    let sources: std::collections::BTreeSet<&str> = progress
        .iter()
        .filter_map(|step| step.source.map(Source::as_str))
        .collect();
    assert_eq!(sources.len(), total, "每个来源只处理一次");
    assert!(sources.contains("codex"));
    assert!(sources.contains("claude"));
}

#[test]
fn catalog_phase_failure_in_one_source_keeps_its_catalog_and_commits_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    seed(
        home,
        ".codex/sessions/2026/08/rollout-conv-1.jsonl",
        &fixture("codex-conversation.jsonl"),
    );
    seed(
        home,
        ".claude/projects/-workspace-claude-app/claude-parent-1.jsonl",
        &fixture("claude-conversation.jsonl"),
    );
    let conn = store::open_memory().unwrap();
    ingest::ingest_all_with_overrides(&conn, home, &PathOverrides::new()).unwrap();
    let before = catalog(&conn);
    let claude_before: Vec<_> = before
        .iter()
        .filter(|row| row.source == "claude")
        .cloned()
        .collect();
    assert!(!claude_before.is_empty(), "前提：Claude 会话已在目录里");

    seed(
        home,
        ".codex/sessions/2026/08/rollout-conv-2.jsonl",
        &fixture("codex-conversation.jsonl").replace("\"id\":\"conv-1\"", "\"id\":\"conv-2\""),
    );
    // 扫描根变成普通文件，Claude 的目录发现会整体失败。
    std::fs::rename(home.join(".claude/projects"), home.join(".claude/moved")).unwrap();
    std::fs::write(home.join(".claude/projects"), "not a directory").unwrap();

    let (issues, progress) = refresh_catalogs(&conn, home, CatalogMode::Full);

    assert!(progress.last().unwrap().finished);
    assert!(
        issues.iter().any(|issue| issue.source == "claude"),
        "Claude 失败要记成对话记录问题：{issues:?}"
    );
    assert!(issues.iter().all(|issue| issue.source == "claude"));
    let after = catalog(&conn);
    let ids = identities(&after);
    assert!(ids.contains(&("codex".to_string(), "conv-1".to_string())));
    assert!(
        ids.contains(&("codex".to_string(), "conv-2".to_string())),
        "其他来源照常提交"
    );
    let claude_after: Vec<_> = after
        .iter()
        .filter(|row| row.source == "claude")
        .cloned()
        .collect();
    assert_eq!(claude_after, claude_before, "失败来源保留上次的目录");
}

#[test]
fn ingest_all_matches_usage_phase_followed_by_catalog_phase() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_all_source_fixtures(home);
    let overrides = PathOverrides::new();

    let combined = store::open_memory().unwrap();
    let staged = store::open_memory().unwrap();
    for round in 0..2 {
        let combined_report =
            ingest::ingest_all_with_overrides(&combined, home, &overrides).unwrap();

        let mut staged_report =
            ingest::ingest_usage_with_overrides(&staged, home, &overrides).unwrap();
        let (issues, _) = refresh_catalogs(&staged, home, CatalogMode::Full);
        staged_report.partial_success = staged_report.partial_success || !issues.is_empty();
        staged_report.conversation_issues = issues;

        assert_eq!(combined_report, staged_report, "round {round}");
        assert_eq!(
            store::load_all(&combined).unwrap(),
            store::load_all(&staged).unwrap(),
            "round {round}"
        );
        assert_eq!(catalog(&combined), catalog(&staged), "round {round}");
        assert_eq!(
            rollup_rows(&combined),
            rollup_rows(&staged),
            "round {round}"
        );
    }
    assert!(!catalog(&combined).is_empty());
}

#[test]
fn deferred_catalog_mode_publishes_the_same_catalog_rows_but_leaves_events_unready() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_all_source_fixtures(home);

    let full = store::open_memory().unwrap();
    ingest::ingest_usage_with_overrides(&full, home, &PathOverrides::new()).unwrap();
    let (full_issues, _) = refresh_catalogs(&full, home, CatalogMode::Full);

    let deferred = store::open_memory().unwrap();
    ingest::ingest_usage_with_overrides(&deferred, home, &PathOverrides::new()).unwrap();
    let (deferred_issues, _) = refresh_catalogs(&deferred, home, CatalogMode::Deferred);

    assert_eq!(full_issues, deferred_issues);
    let full_rows = catalog(&full);
    let deferred_rows = catalog(&deferred);
    assert!(
        full_rows.iter().any(|row| row.event_index_ready),
        "前提：完整模式下会话事件已就绪"
    );
    assert!(
        deferred_rows.iter().all(|row| !row.event_index_ready),
        "延后模式不写事件，新会话都等补建"
    );
    let strip = |rows: Vec<ConversationSessionRow>| -> Vec<ConversationSessionRow> {
        rows.into_iter()
            .map(|row| ConversationSessionRow {
                event_index_ready: false,
                ..row
            })
            .collect()
    };
    assert_eq!(strip(full_rows), strip(deferred_rows));
}

#[test]
fn catalog_refresh_skips_only_sessions_with_a_complete_unchanged_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let conn = store::open_memory().unwrap();
    let template = fixture("codex-conversation.jsonl");
    let write = |id: &str, content: &str| {
        let path = format!(".codex/sessions/rollout-{id}.jsonl");
        seed(home, &path, &content.replace("conv-1", id))
    };
    for id in ["stable", "legacy", "changed"] {
        write(id, &template);
    }
    let (issues, _) = refresh_catalogs(&conn, home, CatalogMode::Full);
    assert!(issues.is_empty());
    conn.execute_batch(
        "UPDATE conversation_sessions SET title = 'cached';
         DELETE FROM conversation_session_files WHERE session_id = 'legacy';",
    )
    .unwrap();
    write("changed", &template.replace("发布 Tray", "更新新版 Tray"));
    let (issues, _) = refresh_catalogs(&conn, home, CatalogMode::Deferred);
    assert!(issues.is_empty());
    let rows = catalog(&conn);
    assert_eq!(rows.len(), 3);
    let row = |id: &str| rows.iter().find(|r| r.session_id == id).unwrap();
    assert_eq!(row("stable").title, "cached");
    assert!(row("stable").event_index_ready);
    assert!(row("legacy").title.starts_with("发布 Tray"));
    assert!(row("changed").title.starts_with("更新新版 Tray"));
}

/// cargo test --release --lib bench_ingest_refresh -- --ignored --nocapture
#[test]
#[ignore = "百万行磁盘库，手动对比同步耗时"]
fn bench_ingest_refresh() {
    use std::io::Write;
    use std::time::Instant;

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let env = crate::scan_paths::ScanEnv::new(home);
    let conn = store::open_db(home.join("usage.sqlite").to_str().unwrap()).unwrap();
    conn.execute_batch(
        "WITH RECURSIVE history(n) AS (
            VALUES(0) UNION ALL SELECT n + 1 FROM history WHERE n < 999999
         )
         INSERT INTO usage_records (
            occurred_at, source, model, provider, project, session_id, source_file,
            input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
            reasoning_tokens, total_tokens, archived_at
         )
         SELECT '2026-01-01T00:00:00Z', CASE WHEN n < 500000 THEN 'claude' ELSE 'codex' END,
                'model', '', '/project', n / 100, '/old/' || (n / 100),
                1, 0, 0, 0, 0, 1, '2026-02-01T00:00:00Z' FROM history",
    )
    .unwrap();
    let template = fixture("codex-conversation.jsonl");
    for i in 0..1000 {
        seed(
            home,
            &format!(".codex/sessions/rollout-bench-{i}.jsonl"),
            &template.replace("conv-1", &format!("bench-{i}")),
        );
    }
    let initial = ingest::ingest_all_with_env(&conn, &env).unwrap();
    assert!(!initial.partial_success);
    assert_eq!(initial.files_parsed, 1000);
    store::backfill_rollup(&conn).unwrap();

    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(home.join(".codex/sessions/rollout-bench-0.jsonl"))
        .unwrap();
    let token = fixture("codex.jsonl").lines().nth(2).unwrap().to_owned();
    for changed in [false, true] {
        let mut usage = Vec::new();
        let mut total = Vec::new();
        for round in 0..9 {
            if changed {
                let line = token
                    .replace("8904", &(8904 + round).to_string())
                    .replace("9496", &(9496 + round).to_string())
                    .replace("2025-11-18", "2026-08-20");
                writeln!(file, "\n{line}").unwrap();
            }
            let start = Instant::now();
            let report = ingest::ingest_usage_with_env(&conn, &env).unwrap();
            usage.push(start.elapsed());
            let issues = ingest::refresh_conversation_catalogs_with_env(
                || Ok(&conn),
                &env,
                CatalogMode::Deferred,
                |_| {},
            )
            .unwrap();
            total.push(start.elapsed());
            assert!(issues.is_empty() && !report.partial_success);
            assert_eq!(report.files_parsed, u64::from(changed));
            assert_eq!(report.files_skipped, 1000 - report.files_parsed);
            assert_eq!(report.records_written, if changed { round + 1 } else { 0 });
        }
        usage.sort_unstable();
        total.sort_unstable();
        println!(
            "changed={changed} median usage={:?} total={:?}",
            usage[4], total[4]
        );
    }
}

#[test]
fn concurrency_quotas_follow_background_quarter_and_foreground_half_rules() {
    use crate::ingest_schedule::IngestPriority;

    assert_eq!(IngestPriority::Background.max_workers_for_cpus(1), 1);
    assert_eq!(IngestPriority::Background.max_workers_for_cpus(2), 1);
    assert_eq!(IngestPriority::Background.max_workers_for_cpus(4), 1);
    assert_eq!(IngestPriority::Background.max_workers_for_cpus(7), 1);
    assert_eq!(IngestPriority::Background.max_workers_for_cpus(8), 2);
    assert_eq!(IngestPriority::Background.max_workers_for_cpus(12), 3);
    assert_eq!(IngestPriority::Background.max_workers_for_cpus(16), 4);

    assert_eq!(IngestPriority::Foreground.max_workers_for_cpus(1), 2);
    assert_eq!(IngestPriority::Foreground.max_workers_for_cpus(2), 2);
    assert_eq!(IngestPriority::Foreground.max_workers_for_cpus(4), 2);
    assert_eq!(IngestPriority::Foreground.max_workers_for_cpus(6), 3);
    assert_eq!(IngestPriority::Foreground.max_workers_for_cpus(8), 4);
    assert_eq!(IngestPriority::Foreground.max_workers_for_cpus(16), 8);
}

#[test]
fn lff_scheduler_dispatches_largest_first_caps_concurrency_and_commits_deterministically() {
    use crate::ingest_schedule::{run_parallel_lff, sort_lff};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;
    use std::time::Duration;

    #[derive(Clone, Debug)]
    struct Item {
        name: &'static str,
        size: u64,
    }

    let mut items = vec![
        Item {
            name: "small",
            size: 10,
        },
        Item {
            name: "huge",
            size: 1000,
        },
        Item {
            name: "medium-b",
            size: 200,
        },
        Item {
            name: "medium-a",
            size: 200,
        },
        Item {
            name: "tiny",
            size: 1,
        },
        Item {
            name: "large",
            size: 500,
        },
    ];
    sort_lff(&mut items, |item| item.size, |item| item.name);
    let ordered_names: Vec<&str> = items.iter().map(|item| item.name).collect();
    assert_eq!(
        ordered_names,
        vec!["huge", "large", "medium-a", "medium-b", "small", "tiny"]
    );

    let caller_thread = std::thread::current().id();
    let dispatch_order = Mutex::new(Vec::<&'static str>::new());
    let active = AtomicUsize::new(0);
    let peak = AtomicUsize::new(0);
    let mut completed_bytes = Vec::new();
    let mut committed = Vec::new();

    run_parallel_lff(
        items,
        2,
        |item| {
            let now = active.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            dispatch_order.lock().unwrap().push(item.name);
            // 故意让较大文件耗时略久，验证小文件先完成时仍按确定性顺序落库。
            std::thread::sleep(Duration::from_millis(if item.size >= 500 { 25 } else { 5 }));
            active.fetch_sub(1, Ordering::SeqCst);
            item.size * 2
        },
        |item| {
            assert_eq!(std::thread::current().id(), caller_thread);
            completed_bytes.push(item.size);
        },
        |item, parsed| -> Result<(), String> {
            assert_eq!(std::thread::current().id(), caller_thread);
            committed.push((item.name, parsed));
            Ok(())
        },
    )
    .unwrap();

    assert!(
        peak.load(Ordering::SeqCst) <= 2,
        "并发度不能超过配额 2，实际峰值={}",
        peak.load(Ordering::SeqCst)
    );
    let dispatched = dispatch_order.into_inner().unwrap();
    assert_eq!(dispatched.len(), 6);
    // 前两个进入工作池的一定是最大的两个文件（huge 与 large）。
    let first_two: std::collections::BTreeSet<&str> = dispatched.iter().take(2).copied().collect();
    assert_eq!(
        first_two,
        std::collections::BTreeSet::from(["huge", "large"])
    );
    assert_eq!(completed_bytes.iter().sum::<u64>(), 1911);
    assert_eq!(
        committed,
        vec![
            ("huge", 2000),
            ("large", 1000),
            ("medium-a", 400),
            ("medium-b", 400),
            ("small", 20),
            ("tiny", 2),
        ]
    );
}

#[test]
fn multi_file_usage_and_catalog_ingest_report_monotonic_bytes_and_match_across_priorities() {
    use crate::ingest_schedule::IngestPriority;

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let base_usage = fixture("codex.jsonl");
    let base_conv = fixture("codex-conversation.jsonl");
    for idx in 0..8 {
        let padding = "x".repeat(idx * 512);
        let usage_content = format!(
            "{base_usage}\n{{\"timestamp\":\"2026-08-01T10:00:0{idx}Z\",\"type\":\"note\",\"payload\":{{\"pad\":\"{padding}\"}}}}\n"
        )
        .replace("sess-codex", &format!("sess-codex-{idx}"));
        seed(
            home,
            &format!(".codex/sessions/2026/08/usage-{idx}.jsonl"),
            &usage_content,
        );
        let conv_content = base_conv
            .replace("\"id\":\"conv-1\"", &format!("\"id\":\"conv-batch-{idx}\""))
            .replace("发布 Tray", &format!("发布 Tray {padding}"));
        seed(
            home,
            &format!(".codex/sessions/2026/08/rollout-batch-{idx}.jsonl"),
            &conv_content,
        );
    }

    let bg_conn = store::open_memory().unwrap();
    let mut bg_progress = Vec::new();
    let bg_report = ingest::ingest_usage_with_priority_and_progress(
        &bg_conn,
        home,
        IngestPriority::Background,
        |step| {
            assert!(!bg_conn.is_autocommit(), "用量进度必须在单事务提交前发出");
            bg_progress.push(step);
        },
    )
    .unwrap();
    assert!(bg_conn.is_autocommit());

    let fg_conn = store::open_memory().unwrap();
    let mut fg_progress = Vec::new();
    let fg_report = ingest::ingest_usage_with_priority_and_progress(
        &fg_conn,
        home,
        IngestPriority::Foreground,
        |step| {
            assert!(!fg_conn.is_autocommit(), "用量进度必须在单事务提交前发出");
            fg_progress.push(step);
        },
    )
    .unwrap();
    assert!(fg_conn.is_autocommit());

    assert_eq!(bg_report, fg_report);
    assert_eq!(
        store::load_all(&bg_conn).unwrap(),
        store::load_all(&fg_conn).unwrap(),
        "前后台并发配额落库结果必须完全一致且无数据竞态"
    );
    let total_bytes = fg_progress.first().unwrap().bytes_total;
    assert!(total_bytes > 0);
    assert_eq!(fg_progress.last().unwrap().bytes_done, total_bytes);
    assert_eq!(fg_progress.last().unwrap().bytes_total, total_bytes);
    assert!(fg_progress
        .windows(2)
        .all(|pair| pair[0].bytes_done <= pair[1].bytes_done));

    let mut bg_cat_progress = Vec::new();
    let bg_issues = ingest::refresh_conversation_catalogs_with_priority(
        || Ok::<_, String>(&bg_conn),
        home,
        CatalogMode::Deferred,
        IngestPriority::Background,
        |step| {
            assert!(bg_conn.is_autocommit(), "目录阶段逐来源提交并释放锁");
            bg_cat_progress.push(step);
        },
    )
    .unwrap();
    let mut fg_cat_progress = Vec::new();
    let fg_issues = ingest::refresh_conversation_catalogs_with_priority(
        || Ok::<_, String>(&fg_conn),
        home,
        CatalogMode::Deferred,
        IngestPriority::Foreground,
        |step| {
            assert!(fg_conn.is_autocommit(), "目录阶段逐来源提交并释放锁");
            fg_cat_progress.push(step);
        },
    )
    .unwrap();

    assert!(bg_issues.is_empty());
    assert!(fg_issues.is_empty());
    assert_eq!(catalog(&bg_conn), catalog(&fg_conn));
    let cat_total_bytes = fg_cat_progress.last().unwrap().bytes_total;
    assert!(cat_total_bytes > 0);
    assert_eq!(fg_cat_progress.last().unwrap().bytes_done, cat_total_bytes);
    assert!(fg_cat_progress
        .windows(2)
        .all(|pair| pair[0].bytes_done <= pair[1].bytes_done));

    let before_backfill = crate::conversation::event_index_progress(&fg_conn).unwrap();
    assert!(before_backfill.total >= 8);
    assert_eq!(before_backfill.indexed, 0);
    assert!(before_backfill.bytes_total > 0);
    assert_eq!(before_backfill.bytes_done, 0);

    assert!(crate::conversation::backfill_event_index_step(&fg_conn, home).unwrap());
    let after_one = crate::conversation::event_index_progress(&fg_conn).unwrap();
    assert_eq!(after_one.indexed, 1);
    assert!(after_one.bytes_done > 0);
    assert!(after_one.bytes_done < after_one.bytes_total);
}
