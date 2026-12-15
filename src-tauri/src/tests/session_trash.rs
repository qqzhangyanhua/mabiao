//! 会话回收站（Session Trash）与按低 Token 批量清理端到端测试（#529 / ADR 0037 / ADR 0004）。
//!
//! 全部在 `tempfile` 沙盒、内存 SQLite 与显式 `ScanEnv` 中运行，绝不触碰真实用户会话目录。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::domain::{ConversationQuery, SessionTrashSkipReason, SessionTrashTargetRef};
use crate::scan_paths::ScanEnv;
use crate::{ingest, session_trash, store};

fn write_text(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn claude_session_jsonl(
    session_id: &str,
    title: &str,
    input_tokens: i64,
    output_tokens: i64,
) -> String {
    format!(
        "{{\"type\":\"user\",\"uuid\":\"u-{session_id}\",\"sessionId\":\"{session_id}\",\"cwd\":\"/workspace/demo\",\"timestamp\":\"2026-12-01T10:00:00Z\",\"message\":{{\"role\":\"user\",\"content\":\"{title}\"}}}}\n\
         {{\"type\":\"assistant\",\"uuid\":\"a-{session_id}\",\"parentUuid\":\"u-{session_id}\",\"sessionId\":\"{session_id}\",\"cwd\":\"/workspace/demo\",\"timestamp\":\"2026-12-01T10:00:05Z\",\"message\":{{\"id\":\"msg-{session_id}\",\"role\":\"assistant\",\"model\":\"claude-sonnet-4-5\",\"content\":[{{\"type\":\"text\",\"text\":\"ok\"}}],\"usage\":{{\"input_tokens\":{input_tokens},\"output_tokens\":{output_tokens}}}}}}}\n"
    )
}

fn codex_session_jsonl(
    session_id: &str,
    title: &str,
    input_tokens: i64,
    output_tokens: i64,
) -> String {
    let total = input_tokens + output_tokens;
    format!(
        "{{\"timestamp\":\"2026-12-01T11:00:00Z\",\"type\":\"session_meta\",\"payload\":{{\"id\":\"{session_id}\",\"timestamp\":\"2026-12-01T11:00:00Z\",\"cwd\":\"/workspace/demo\"}}}}\n\
         {{\"timestamp\":\"2026-12-01T11:00:01Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"{title}\"}}]}}}}\n\
         {{\"timestamp\":\"2026-12-01T11:00:02Z\",\"type\":\"turn_context\",\"payload\":{{\"model\":\"gpt-5\"}}}}\n\
         {{\"timestamp\":\"2026-12-01T11:00:03Z\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"token_count\",\"info\":{{\"total_token_usage\":{{\"input_tokens\":{input_tokens},\"output_tokens\":{output_tokens},\"total_tokens\":{total}}},\"last_token_usage\":{{\"input_tokens\":{input_tokens},\"output_tokens\":{output_tokens},\"total_tokens\":{total}}}}}}}}}\n\
         {{\"timestamp\":\"2026-12-01T11:00:04Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"assistant\",\"content\":[{{\"type\":\"output_text\",\"text\":\"done\"}}]}}}}\n"
    )
}

fn seed_claude(home: &Path, name: &str, session_id: &str, title: &str, tokens: i64) -> PathBuf {
    let path = home.join(format!(".claude/projects/-workspace-demo/{name}.jsonl"));
    write_text(&path, &claude_session_jsonl(session_id, title, tokens, 0));
    path
}

fn seed_codex(home: &Path, name: &str, session_id: &str, title: &str, tokens: i64) -> PathBuf {
    let path = home.join(format!(".codex/sessions/2026/12/01/{name}.jsonl"));
    write_text(&path, &codex_session_jsonl(session_id, title, tokens, 0));
    path
}

#[test]
fn low_token_quick_select_respects_thresholds_and_skips_active_locked_and_readonly_sources() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let env = ScanEnv::new(&home);
    let conn = store::open_memory().unwrap();

    // 1. 纯文件低 Token 会话（分别落入 <10k / <20k / <50k / <100k / >=100k）
    let s_5k = seed_claude(&home, "s-5k", "claude-5k", "tiny scratch", 5_000);
    let _s_15k = seed_claude(&home, "s-15k", "claude-15k", "small scratch", 15_000);
    let _s_40k = seed_claude(&home, "s-40k", "claude-40k", "medium session", 40_000);
    let _s_80k = seed_claude(&home, "s-80k", "claude-80k", "larger session", 80_000);
    let _s_150k = seed_claude(&home, "s-150k", "claude-150k", "huge session", 150_000);

    // 2. Codex 锁目录（将使 Codex 5k 会话被自动跳过）
    let codex_locked = seed_codex(&home, "locked-5k", "codex-locked", "locked codex", 4_000);
    write_text(&home.join(".codex/thread-writer-locks/active.lock"), "1");

    // 3. 只读数据库型来源（Cursor Agent transcript，虽是 0 token，必须跳过且给出原因）
    let cursor_transcript =
        home.join(".cursor/projects/demo/agent-transcripts/cursor-low/cursor-low.jsonl");
    write_text(
        &cursor_transcript,
        "{\"role\":\"user\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"cursor test\"}]}}\n\
         {\"role\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"ok\"}]}}\n",
    );

    ingest::ingest_all_with_env(&conn, &env).unwrap();

    // 4. 活跃写入会话：把 s-active 的 mtime 留成比 now 仅早 10 秒，其它文件早于 now 120 秒
    let base_mtime = fs::metadata(&s_5k).unwrap().modified().unwrap();
    let safe_now = base_mtime + Duration::from_secs(120);

    // 使用另一个文件作为活跃写入：单独建目录并在 safe_now - 10s 内；最简单是验证 now = mtime + 10s
    // 为保证同一 now 同时覆盖安全文件与活跃文件，我们先测所有文件都在 120s 外的正常阈值分档
    let under_10k = session_trash::select_low_token_sessions_with_env(
        &conn,
        &env,
        &ConversationQuery::default(),
        10_000,
        safe_now,
    )
    .unwrap();
    let ids_10k: Vec<&str> = under_10k
        .eligible
        .iter()
        .map(|item| item.session_id.as_str())
        .collect();
    assert_eq!(ids_10k, vec!["claude-5k"]);
    assert_eq!(under_10k.skipped.locked, 1, "持锁 Codex 会话应被跳过");
    assert_eq!(
        under_10k.skipped.readonly_database, 1,
        "只读数据库型来源（Cursor）应被跳过"
    );

    let under_20k = session_trash::select_low_token_sessions_with_env(
        &conn,
        &env,
        &ConversationQuery::default(),
        20_000,
        safe_now,
    )
    .unwrap();
    assert_eq!(under_20k.eligible.len(), 2);

    let under_50k = session_trash::select_low_token_sessions_with_env(
        &conn,
        &env,
        &ConversationQuery::default(),
        50_000,
        safe_now,
    )
    .unwrap();
    assert_eq!(under_50k.eligible.len(), 3);

    let under_100k = session_trash::select_low_token_sessions_with_env(
        &conn,
        &env,
        &ConversationQuery::default(),
        100_000,
        safe_now,
    )
    .unwrap();
    assert_eq!(under_100k.eligible.len(), 4);
    assert!(
        under_100k
            .eligible
            .iter()
            .all(|item| item.session_id != "claude-150k"),
        ">=100k 会话不应被 <100k 选中"
    );

    // 5. 当 now 落入 60 秒活跃写入窗口内时，claude-5k 也必须被自动排除并记入 active_write
    let active_now = base_mtime + Duration::from_secs(15);
    let while_active = session_trash::select_low_token_sessions_with_env(
        &conn,
        &env,
        &ConversationQuery::default(),
        10_000,
        active_now,
    )
    .unwrap();
    assert!(while_active.eligible.is_empty());
    assert!(while_active.skipped.active_write >= 1);

    // 6. 单行可用性检查返回明确禁用原因
    let inspected = session_trash::inspect_sessions_with_env(
        &conn,
        &env,
        &[
            SessionTrashTargetRef {
                source: "claude".to_string(),
                session_id: "claude-5k".to_string(),
            },
            SessionTrashTargetRef {
                source: "codex".to_string(),
                session_id: "codex-locked".to_string(),
            },
            SessionTrashTargetRef {
                source: "cursor_agent".to_string(),
                session_id: "cursor-low".to_string(),
            },
        ],
        safe_now,
    )
    .unwrap();
    assert_eq!(inspected.len(), 3);
    assert!(inspected[0].eligible);
    assert!(!inspected[1].eligible);
    assert_eq!(
        inspected[1].skip_reason,
        Some(SessionTrashSkipReason::Locked)
    );
    assert!(!inspected[2].eligible);
    assert_eq!(
        inspected[2].skip_reason,
        Some(SessionTrashSkipReason::ReadonlyDatabase)
    );
    assert!(inspected[2]
        .reason_text
        .as_deref()
        .unwrap_or("")
        .contains("数据库"));

    // codex 文件仍完好
    assert!(codex_locked.exists());
}

#[test]
fn preview_does_not_mutate_and_confirm_revalidates_archives_usage_and_cleans_catalog() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    fs::create_dir_all(&data).unwrap();
    let env = ScanEnv::new(&home);
    let conn = store::open_memory().unwrap();

    let claude_a = seed_claude(&home, "a", "claude-a", "trash me a", 3_200);
    let claude_b = seed_claude(&home, "b", "claude-b", "keep me b", 25_000);
    let codex_c = seed_codex(&home, "c", "codex-c", "trash me c", 4_800);
    let cursor_transcript =
        home.join(".cursor/projects/demo/agent-transcripts/cursor-ro/cursor-ro.jsonl");
    write_text(
        &cursor_transcript,
        "{\"role\":\"user\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"cursor ro\"}]}}\n\
         {\"role\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"ok\"}]}}\n",
    );

    ingest::ingest_all_with_env(&conn, &env).unwrap();
    let initial_tokens: i64 = store::load_all(&conn)
        .unwrap()
        .iter()
        .map(|r| r.total_tokens)
        .sum();
    assert_eq!(initial_tokens, 3_200 + 25_000 + 4_800);

    let safe_now = fs::metadata(&codex_c).unwrap().modified().unwrap() + Duration::from_secs(120);

    // 1. 预览不改磁盘也不改 SQLite，且按来源汇总并列出自动跳过项
    let preview = session_trash::preview_move_to_trash_with_env(
        &conn,
        &env,
        &[
            SessionTrashTargetRef {
                source: "claude".to_string(),
                session_id: "claude-a".to_string(),
            },
            SessionTrashTargetRef {
                source: "codex".to_string(),
                session_id: "codex-c".to_string(),
            },
            SessionTrashTargetRef {
                source: "cursor_agent".to_string(),
                session_id: "cursor-ro".to_string(),
            },
        ],
        safe_now,
    )
    .unwrap();
    assert_eq!(preview.eligible.len(), 2);
    assert_eq!(preview.skipped.len(), 1);
    assert_eq!(
        preview.skipped[0].reason,
        SessionTrashSkipReason::ReadonlyDatabase
    );
    assert_eq!(preview.by_source.len(), 2);
    assert_eq!(preview.total_tokens, 3_200 + 4_800);
    assert!(claude_a.exists() && codex_c.exists());

    // 2. 执行前若目标进入 60 秒活跃写入窗口（TOCTOU），确认阶段必须重新校验并整批拒绝、零移动
    let active_now = fs::metadata(&codex_c).unwrap().modified().unwrap() + Duration::from_secs(10);
    let active_err = session_trash::move_to_trash_with_env(
        &conn,
        &env,
        &data,
        &[
            SessionTrashTargetRef {
                source: "claude".to_string(),
                session_id: "claude-a".to_string(),
            },
            SessionTrashTargetRef {
                source: "codex".to_string(),
                session_id: "codex-c".to_string(),
            },
        ],
        active_now,
    )
    .unwrap_err();
    assert!(active_err.contains("活跃写入"), "{active_err}");
    assert!(claude_a.exists() && codex_c.exists());

    // 3. 正式确认移入回收站
    let moved = session_trash::move_to_trash_with_env(
        &conn,
        &env,
        &data,
        &[
            SessionTrashTargetRef {
                source: "claude".to_string(),
                session_id: "claude-a".to_string(),
            },
            SessionTrashTargetRef {
                source: "codex".to_string(),
                session_id: "codex-c".to_string(),
            },
        ],
        safe_now,
    )
    .unwrap();
    assert_eq!(moved.moved_count, 2);
    assert_eq!(moved.archived_usage_records, 2);
    assert!(!claude_a.exists());
    assert!(!codex_c.exists());
    assert!(claude_b.exists());

    // 4. ADR 0004：历史消耗记录完整保留，总账不缩水，已归档计数准确；目录已清理对应会话
    let after_tokens: i64 = store::load_all(&conn)
        .unwrap()
        .iter()
        .map(|r| r.total_tokens)
        .sum();
    assert_eq!(after_tokens, initial_tokens);
    let diag = ingest::source_diagnostics_with_env(&conn, &env).unwrap();
    let claude_diag = diag.iter().find(|d| d.source == "claude").unwrap();
    let codex_diag = diag.iter().find(|d| d.source == "codex").unwrap();
    assert_eq!(claude_diag.archived_record_count, 1);
    assert_eq!(codex_diag.archived_record_count, 1);

    let catalog = crate::conversation::sessions_page(&conn, &ConversationQuery::default()).unwrap();
    let catalog_ids: Vec<&str> = catalog.rows.iter().map(|r| r.session_id.as_str()).collect();
    assert!(!catalog_ids.contains(&"claude-a"));
    assert!(!catalog_ids.contains(&"codex-c"));
    assert!(catalog_ids.contains(&"claude-b"));

    // 再跑一轮完整摄取对账，总账仍恒定且不会重复归档或恢复幽灵行
    let re_ingest = ingest::ingest_all_with_env(&conn, &env).unwrap();
    assert_eq!(re_ingest.records_archived, 0);
    let after_reingest_tokens: i64 = store::load_all(&conn)
        .unwrap()
        .iter()
        .map(|r| r.total_tokens)
        .sum();
    assert_eq!(after_reingest_tokens, initial_tokens);
}

#[test]
fn mid_move_failure_rolls_back_all_moved_files_and_keeps_sqlite_untouched() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    fs::create_dir_all(&data).unwrap();
    let env = ScanEnv::new(&home);
    let conn = store::open_memory().unwrap();

    let claude_a = seed_claude(&home, "a", "claude-a", "session a", 1_000);
    let codex_b = seed_codex(&home, "b", "codex-b", "session b", 2_000);
    let a_bytes = fs::read(&claude_a).unwrap();
    let b_bytes = fs::read(&codex_b).unwrap();

    ingest::ingest_all_with_env(&conn, &env).unwrap();
    let safe_now = fs::metadata(&codex_b).unwrap().modified().unwrap() + Duration::from_secs(120);

    // 第 1 个会话移入成功，第 2 个会话移入时失败 -> 必须整批逆序回滚第 1 个会话，且 SQLite 零变更
    let mut move_calls = 0usize;
    let err = session_trash::move_to_trash_with_mover(
        &conn,
        &env,
        &data,
        &[
            SessionTrashTargetRef {
                source: "claude".to_string(),
                session_id: "claude-a".to_string(),
            },
            SessionTrashTargetRef {
                source: "codex".to_string(),
                session_id: "codex-b".to_string(),
            },
        ],
        safe_now,
        |src, dst| {
            move_calls += 1;
            if move_calls == 2 {
                return Err("模拟第 2 场会话移动 I/O 失败".to_string());
            }
            fs::rename(src, dst).map_err(|e| e.to_string())
        },
    )
    .unwrap_err();
    assert!(err.contains("模拟第 2 场会话移动 I/O 失败"), "{err}");
    assert!(err.contains("回滚"), "{err}");

    // 两个原文件全部完整回到原位、回收站无残留、SQLite 未归档且目录仍在
    assert_eq!(fs::read(&claude_a).unwrap(), a_bytes);
    assert_eq!(fs::read(&codex_b).unwrap(), b_bytes);
    assert!(crate::user_files::list_trashed_sessions(&data)
        .unwrap()
        .is_empty());

    let catalog = crate::conversation::sessions_page(&conn, &ConversationQuery::default()).unwrap();
    assert_eq!(catalog.total, 2);
    let diag = ingest::source_diagnostics_with_env(&conn, &env).unwrap();
    assert_eq!(
        diag.iter()
            .find(|d| d.source == "claude")
            .unwrap()
            .archived_record_count,
        0
    );

    // 单场多文件会话（Factory .jsonl + .settings.json）在第 2 个文件移动时失败 -> 必须回滚第 1 个文件
    let fac_jsonl = home.join(".factory/sessions/-workspace-demo/fac-fail.jsonl");
    let fac_settings = home.join(".factory/sessions/-workspace-demo/fac-fail.settings.json");
    write_text(
        &fac_jsonl,
        "{\"type\":\"session_start\",\"id\":\"fac-fail\",\"title\":\"factory multi\",\"cwd\":\"/workspace/demo\"}\n\
         {\"type\":\"message\",\"id\":\"m1\",\"timestamp\":\"2026-12-01T12:00:00Z\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"hi\"}]}}\n",
    );
    write_text(
        &fac_settings,
        r#"{"model":"claude-sonnet-4-5","providerLock":"anthropic","tokenUsage":{"inputTokens":500,"outputTokens":100,"cacheCreationTokens":0,"cacheReadTokens":0,"thinkingTokens":0}}"#,
    );
    let fac_jsonl_bytes = fs::read(&fac_jsonl).unwrap();
    let fac_settings_bytes = fs::read(&fac_settings).unwrap();
    ingest::ingest_all_with_env(&conn, &env).unwrap();
    let fac_now =
        fs::metadata(&fac_settings).unwrap().modified().unwrap() + Duration::from_secs(120);
    let mut fac_steps = 0usize;
    let fac_err = session_trash::move_to_trash_with_mover(
        &conn,
        &env,
        &data,
        &[SessionTrashTargetRef {
            source: "factory".to_string(),
            session_id: "fac-fail".to_string(),
        }],
        fac_now,
        |src, dst| {
            fac_steps += 1;
            if fac_steps == 2 {
                return Err("模拟单场多文件第 2 项移动失败".to_string());
            }
            fs::rename(src, dst).map_err(|e| e.to_string())
        },
    )
    .unwrap_err();
    assert!(
        fac_err.contains("模拟单场多文件第 2 项移动失败"),
        "{fac_err}"
    );
    assert!(fac_err.contains("回滚"), "{fac_err}");
    assert_eq!(fs::read(&fac_jsonl).unwrap(), fac_jsonl_bytes);
    assert_eq!(fs::read(&fac_settings).unwrap(), fac_settings_bytes);
    assert!(crate::user_files::list_trashed_sessions(&data)
        .unwrap()
        .is_empty());
}

#[test]
fn shared_file_sessions_are_rejected_without_touching_sibling_session() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    fs::create_dir_all(&data).unwrap();
    let env = ScanEnv::new(&home);
    let conn = store::open_memory().unwrap();

    // Qwen tmp/*/logs.json 可在一个文件内包含多场会话，禁止单独移走导致连带破坏另一场会话
    let logs_path = home.join(".qwen/tmp/hash1/logs.json");
    write_text(
        &logs_path,
        r#"[
            {"sessionId":"q-1","type":"user","timestamp":"2026-12-01T10:00:00Z","message":"hello 1"},
            {"sessionId":"q-2","type":"user","timestamp":"2026-12-01T10:05:00Z","message":"hello 2"}
        ]"#,
    );
    ingest::ingest_all_with_env(&conn, &env).unwrap();
    let safe_now = fs::metadata(&logs_path).unwrap().modified().unwrap() + Duration::from_secs(120);

    let inspected = session_trash::inspect_sessions_with_env(
        &conn,
        &env,
        &[SessionTrashTargetRef {
            source: "qwen".to_string(),
            session_id: "q-1".to_string(),
        }],
        safe_now,
    )
    .unwrap();
    assert!(!inspected[0].eligible);
    assert_eq!(
        inspected[0].skip_reason,
        Some(SessionTrashSkipReason::SharedFile)
    );
    assert!(logs_path.exists());
}

#[test]
fn restore_returns_files_reappears_in_catalog_and_zero_double_counts_across_file_and_dir_sources() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    fs::create_dir_all(&data).unwrap();
    let env = ScanEnv::new(&home);
    let conn = store::open_memory().unwrap();

    // 1. 单文件 Claude 会话
    let claude_path = seed_claude(&home, "r1", "claude-restore", "restore claude", 6_400);
    // 2. 目录型 Grok 会话（包含 updates.jsonl + summary.json 侧车）
    let grok_dir = home.join(".grok/sessions/proj/grok-restore");
    write_text(
        &grok_dir.join("updates.jsonl"),
        "{\"timestamp\":1785938172913,\"method\":\"_x.ai/session/update\",\"params\":{\"update\":{\"sessionUpdate\":\"user_message_chunk\",\"content\":{\"type\":\"text\",\"text\":\"grok hello\"}}}}\n\
         {\"timestamp\":1785938173913,\"method\":\"_x.ai/session/update\",\"params\":{\"update\":{\"sessionUpdate\":\"turn_completed\",\"prompt_id\":\"p1\",\"usage\":{\"inputTokens\":1200,\"outputTokens\":300,\"totalTokens\":1500}}}}\n",
    );
    write_text(
        &grok_dir.join("summary.json"),
        r#"{"current_model_id":"grok-4"}"#,
    );
    // 3. 配对侧车 Factory 会话（.jsonl + .settings.json）
    let factory_jsonl = home.join(".factory/sessions/-workspace-demo/fac-1.jsonl");
    let factory_settings = home.join(".factory/sessions/-workspace-demo/fac-1.settings.json");
    write_text(
        &factory_jsonl,
        "{\"type\":\"session_start\",\"id\":\"fac-1\",\"title\":\"factory test\",\"cwd\":\"/workspace/demo\"}\n\
         {\"type\":\"message\",\"id\":\"m1\",\"timestamp\":\"2026-12-01T12:00:00Z\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"hi factory\"}]}}\n\
         {\"type\":\"message\",\"id\":\"m2\",\"timestamp\":\"2026-12-01T12:00:05Z\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"ok\"}]}}\n",
    );
    write_text(
        &factory_settings,
        r#"{"model":"claude-sonnet-4-5","providerLock":"anthropic","tokenUsage":{"inputTokens":900,"outputTokens":100,"cacheCreationTokens":0,"cacheReadTokens":0,"thinkingTokens":0}}"#,
    );

    ingest::ingest_all_with_env(&conn, &env).unwrap();
    let expected_total_tokens = 6_400 + 1_500 + 1_000;
    let overview_before = crate::query::overview(
        &conn,
        &crate::domain::Filter::default(),
        &crate::domain::PriceTable::default(),
    )
    .unwrap();
    assert_eq!(overview_before.total_tokens, expected_total_tokens);
    let catalog_before =
        crate::conversation::sessions_page(&conn, &ConversationQuery::default()).unwrap();
    assert_eq!(catalog_before.total, 3);

    let safe_now =
        fs::metadata(&factory_settings).unwrap().modified().unwrap() + Duration::from_secs(120);

    // 全部 3 场移入回收站
    let moved = session_trash::move_to_trash_with_env(
        &conn,
        &env,
        &data,
        &[
            SessionTrashTargetRef {
                source: "claude".to_string(),
                session_id: "claude-restore".to_string(),
            },
            SessionTrashTargetRef {
                source: "grok".to_string(),
                session_id: "grok-restore".to_string(),
            },
            SessionTrashTargetRef {
                source: "factory".to_string(),
                session_id: "fac-1".to_string(),
            },
        ],
        safe_now,
    )
    .unwrap();
    assert_eq!(moved.moved_count, 3);
    assert!(!claude_path.exists());
    assert!(!grok_dir.exists(), "Grok 整目录应一并移入回收站");
    assert!(!factory_jsonl.exists());
    assert!(
        !factory_settings.exists(),
        "Factory 配对 .settings.json 侧车应一并移入回收站"
    );

    // 回收站列表展示 3 条条目，带原路径与移入时间
    let listed = session_trash::list_trashed(&conn, &data).unwrap();
    assert_eq!(listed.entries.len(), 3);
    assert!(listed.pure_file_sources.contains(&"claude".to_string()));
    assert!(!listed.pure_file_sources.contains(&"opencode".to_string()));
    assert!(listed.disabled_source_reasons.contains_key("cursor_agent"));
    assert!(listed.disabled_source_reasons.contains_key("opencode"));
    assert!(listed.disabled_source_reasons.contains_key("hermes"));
    assert!(listed.disabled_source_reasons.contains_key("zed"));
    for entry in &listed.entries {
        assert!(!entry.original_paths.is_empty());
        assert!(!entry.trashed_at.is_empty());
    }

    // 移入回收站后，概览总账仍保留历史用量，对话目录清空
    let overview_trashed = crate::query::overview(
        &conn,
        &crate::domain::Filter::default(),
        &crate::domain::PriceTable::default(),
    )
    .unwrap();
    assert_eq!(overview_trashed.total_tokens, expected_total_tokens);
    let catalog_trashed =
        crate::conversation::sessions_page(&conn, &ConversationQuery::default()).unwrap();
    assert_eq!(catalog_trashed.total, 0);

    // 逐条一键恢复
    for entry in &listed.entries {
        let restored = session_trash::restore_from_trash_with_env(
            &conn,
            &env,
            &data,
            &entry.source,
            &entry.entry_id,
        )
        .unwrap();
        assert_eq!(restored.source, entry.source);
        assert!(!restored.restored_paths.is_empty());
    }

    // 原路径全部回归、回收站清空
    assert!(claude_path.exists());
    assert!(grok_dir.join("updates.jsonl").exists());
    assert!(grok_dir.join("summary.json").exists());
    assert!(factory_jsonl.exists());
    assert!(factory_settings.exists());
    assert!(session_trash::list_trashed(&conn, &data)
        .unwrap()
        .entries
        .is_empty());

    // 恢复后消耗记录总账零双计，对话目录正常重新出现
    let overview_restored = crate::query::overview(
        &conn,
        &crate::domain::Filter::default(),
        &crate::domain::PriceTable::default(),
    )
    .unwrap();
    assert_eq!(overview_restored.total_tokens, expected_total_tokens);
    let catalog_restored =
        crate::conversation::sessions_page(&conn, &ConversationQuery::default()).unwrap();
    assert_eq!(catalog_restored.total, 3);
    assert!(catalog_restored.rows.iter().all(|r| r.file_available));

    // 再跑一轮全量 ingest_all_with_env 对账，总账依然零双计、archived_record_count 归零
    ingest::ingest_all_with_env(&conn, &env).unwrap();
    let overview_reingested = crate::query::overview(
        &conn,
        &crate::domain::Filter::default(),
        &crate::domain::PriceTable::default(),
    )
    .unwrap();
    assert_eq!(overview_reingested.total_tokens, expected_total_tokens);
    let raw_sum: i64 = store::load_all(&conn)
        .unwrap()
        .iter()
        .map(|r| r.total_tokens)
        .sum();
    assert_eq!(raw_sum, expected_total_tokens);
    let diag_after = ingest::source_diagnostics_with_env(&conn, &env).unwrap();
    for slug in ["claude", "grok", "factory"] {
        assert_eq!(
            diag_after
                .iter()
                .find(|d| d.source == slug)
                .unwrap()
                .archived_record_count,
            0,
            "{slug} 恢复对账后不应残留归档计数"
        );
    }
}

#[test]
fn restore_rejects_traversal_and_ensure_trash_dir_guards_symlinks() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let data = tmp.path().join("app-data");
    fs::create_dir_all(&data).unwrap();
    let env = ScanEnv::new(&home);
    let conn = store::open_memory().unwrap();

    // 路径穿越 entry_id 与非纯文件来源必须被拒绝
    assert!(
        session_trash::restore_from_trash_with_env(&conn, &env, &data, "claude", "../escape")
            .is_err()
    );
    assert!(
        session_trash::restore_from_trash_with_env(&conn, &env, &data, "opencode", "valid-id")
            .is_err()
    );

    // 打开回收站目录前创建并校验真实目录
    let opened_dir = session_trash::ensure_trash_dir_for_open(&data).unwrap();
    assert!(opened_dir.is_dir());
    assert_eq!(
        dunce::canonicalize(&opened_dir).unwrap(),
        dunce::canonicalize(crate::user_files::session_trash_root(&data)).unwrap()
    );

    #[cfg(unix)]
    {
        let linked_data = tmp.path().join("linked-data");
        let outside = tmp.path().join("outside-dir");
        fs::create_dir_all(&linked_data).unwrap();
        fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(
            &outside,
            linked_data.join(crate::user_files::SESSION_TRASH_DIR),
        )
        .unwrap();
        let err = session_trash::ensure_trash_dir_for_open(&linked_data).unwrap_err();
        assert!(err.contains("符号链接"), "{err}");
    }
}

#[test]
fn session_trash_orchestration_and_commands_contain_no_permanent_delete() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = [
        "src/session_trash/mod.rs",
        "src/session_trash/targets.rs",
        "src/session_trash/ops.rs",
        "src/commands/session_trash.rs",
    ];
    for rel in files {
        let path = manifest_dir.join(rel);
        let src = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("应能读取 {}：{e}", path.display()));
        for line in src.lines() {
            let code = line.split("//").next().unwrap_or("");
            assert!(
                !code.contains("remove_file")
                    && !code.contains("remove_dir")
                    && !code.contains("remove_dir_all"),
                "{rel} 严禁调用任何文件/目录永久删除 API：{line}"
            );
            assert!(
                !code.contains("empty_trash")
                    && !code.contains("delete_trash")
                    && !code.contains("purge_trash")
                    && !code.contains("permanently_delete"),
                "{rel} 严禁暴露永久删除回收站能力：{line}"
            );
        }
    }
}
