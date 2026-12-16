//! 离线合成性能基准（不依赖本机数据或网络，可在 CI 与开发机重复运行）。
//!
//!   cargo run --release --bin bench_synth --manifest-path src-tauri/Cargo.toml

use std::fs;
use std::path::Path;
use std::time::Instant;

use chrono::{Duration, Local, TimeZone, Utc};
use mabiao_lib::domain::{
    BudgetConfig, Filter, OverviewBundleRequest, PriceTable, ReportPeriod, ReportPeriodKind,
    Source, UsageRecord,
};
use mabiao_lib::{ingest, litellm, push, query, report, store};
use push_protocol::{usage_fingerprint, UsageTokens};
use rusqlite::Connection;
use tempfile::tempdir;

fn main() {
    if let Err(err) = run() {
        eprintln!("bench_synth 失败：{err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let dir = tempdir().map_err(|e| e.to_string())?;
    let db_path = dir.path().join("bench.sqlite");
    let db_str = db_path.to_str().ok_or("non-utf8 temp path")?;

    println!("# bench_synth (offline reproducible baseline)");

    // 1. 合成 50,000 条 usage_records + backfill_rollup
    let t_seed = Instant::now();
    let conn = store::open_db(db_str)?;
    seed_usage(&conn, 50_000, 250)?;
    store::backfill_rollup(&conn)?;
    println!("seed_50k_and_rollup_ms={}", t_seed.elapsed().as_millis());
    drop(conn);

    // 用只读连接测典型查询路径（与桌面端 ReadPool 相同）
    let ro = store::open_readonly(db_str)?;
    let snapshot = litellm::bundled_snapshot();
    let user_prices = PriceTable::default();
    let effective = litellm::merge(&user_prices, &snapshot);

    // 2. price_merge_100x（模拟 effective_prices 反复克隆合并）
    let t0 = Instant::now();
    let mut merged_len = 0usize;
    for _ in 0..100 {
        merged_len += litellm::merge(&user_prices, &snapshot).prices.len();
    }
    println!(
        "price_merge_100x_ms={}  entries={}",
        t0.elapsed().as_millis(),
        merged_len / 100
    );

    // 3. overview_bundle (5 次平均)
    let now_utc = Utc.with_ymd_and_hms(2026, 6, 30, 12, 0, 0).unwrap();
    let now_local = Local::now();
    let req = OverviewBundleRequest {
        filter: Filter {
            from: Some("2026-06-01T00:00:00Z".into()),
            to: Some("2026-07-01T00:00:00Z".into()),
            ..Filter::default()
        },
        previous_filter: Some(Filter {
            from: Some("2026-05-01T00:00:00Z".into()),
            to: Some("2026-06-01T00:00:00Z".into()),
            ..Filter::default()
        }),
        heatmap_filter: Filter {
            from: Some("2026-01-01T00:00:00Z".into()),
            to: Some("2026-07-01T00:00:00Z".into()),
            ..Filter::default()
        },
        grain: "day".into(),
        top_sessions_limit: Some(8),
        include_options: true,
        token_basis: None,
    };
    let budget_cfg = BudgetConfig::default();
    let t_ov = Instant::now();
    for _ in 0..5 {
        let dto = query::overview_bundle(&ro, &req, &effective, &budget_cfg, now_utc, now_local)?;
        std::hint::black_box(dto.overview.total_tokens);
    }
    println!(
        "overview_bundle_50k_avg_ms={:.2}",
        t_ov.elapsed().as_secs_f64() * 1000.0 / 5.0
    );

    // 4. report::build (Annual / Custom 180d, 3 次平均)
    let period = ReportPeriod {
        kind: ReportPeriodKind::Custom,
        offset: 0,
        include_current: true,
        from: Some("2026-01-01".into()),
        to: Some("2026-06-30".into()),
    };
    let t_rep = Instant::now();
    for _ in 0..3 {
        let dto = report::build(&ro, &effective, period.clone(), now_local)?;
        std::hint::black_box(dto.totals.total_tokens);
    }
    println!(
        "report_180d_50k_avg_ms={:.2}",
        t_rep.elapsed().as_secs_f64() * 1000.0 / 3.0
    );

    // 5. lifetime_cost + model_latency_benchmarks
    let t_lc = Instant::now();
    for _ in 0..5 {
        let cost = query::lifetime_cost(&ro, &effective)?;
        std::hint::black_box(cost);
    }
    println!(
        "lifetime_cost_50k_avg_ms={:.2}",
        t_lc.elapsed().as_secs_f64() * 1000.0 / 5.0
    );
    let t_lat = Instant::now();
    for _ in 0..5 {
        let lat = query::model_latency_benchmarks(&ro, &Filter::default())?;
        std::hint::black_box(lat.len());
    }
    println!(
        "latency_benchmarks_50k_avg_ms={:.2}",
        t_lat.elapsed().as_secs_f64() * 1000.0 / 5.0
    );

    // 6. push::redact (5 MB 真实比例对话文本)
    let text_5mb = build_sample_text(5 * 1024 * 1024);
    let t_red = Instant::now();
    let (redacted, hits) = push::redact::redact(&text_5mb);
    println!(
        "redact_5mb_ms={}  hits={}  out_bytes={}",
        t_red.elapsed().as_millis(),
        hits,
        redacted.len()
    );

    // 7. usage_fingerprint × 50,000
    let sample_tokens = UsageTokens {
        input: 1200,
        output: 450,
        cache_read: 8000,
        cache_creation: 1000,
        reasoning: 0,
        total: 10650,
    };
    let t_fp = Instant::now();
    let mut fp_bytes = 0usize;
    for _ in 0..50_000 {
        fp_bytes += usage_fingerprint(
            "claude",
            "sess-0001",
            "2026-06-15T10:20:30Z",
            "claude-sonnet-4-5",
            &sample_tokens,
        )
        .len();
    }
    println!(
        "usage_fingerprint_50k_ms={}  bytes={}",
        t_fp.elapsed().as_millis(),
        fp_bytes
    );

    // 8. Claude 40 兄弟文件冷摄取（直接暴露 O(N²) 兄弟文件重扫）
    let home = dir.path().join("fake_home");
    seed_claude_siblings(&home, 40, 80)?;
    let ingest_db = dir.path().join("ingest.sqlite");
    let ingest_conn = store::open_db(ingest_db.to_str().ok_or("utf8")?)?;
    let t_cl = Instant::now();
    let report = ingest::ingest_usage(&ingest_conn, &home)?;
    println!(
        "claude_40_siblings_cold_ms={}  parsed={}  written={}",
        t_cl.elapsed().as_millis(),
        report.files_parsed,
        report.records_written
    );
    let t_cl_warm = Instant::now();
    let warm = ingest::ingest_usage(&ingest_conn, &home)?;
    println!(
        "claude_40_siblings_warm_ms={}  skipped={}",
        t_cl_warm.elapsed().as_millis(),
        warm.files_skipped
    );

    Ok(())
}

fn seed_usage(conn: &Connection, count: usize, sessions: usize) -> Result<(), String> {
    let models = [
        "claude-sonnet-4-5",
        "claude-opus-4-1",
        "gpt-5",
        "gpt-5-codex",
        "gemini-2.5-pro",
        "deepseek-reasoner",
        "grok-4",
        "qwen3-coder-plus",
    ];
    let sources = [
        Source::Claude,
        Source::Codex,
        Source::Gemini,
        Source::Grok,
        Source::Opencode,
    ];
    let providers = ["anthropic", "openai", "google", "xai", "openrouter"];
    let base = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();

    let mut records = Vec::with_capacity(count);
    for i in 0..count {
        let day_offset = (i * 180) / count;
        let sec_offset = ((i * 7919) % 86_400) as i64;
        let ts = base + Duration::days(day_offset as i64) + Duration::seconds(sec_offset);
        let s_idx = i % sessions;
        let src = sources[i % sources.len()];
        let model = models[i % models.len()];
        let provider = providers[i % providers.len()];
        let input = 800 + ((i * 37) % 4000) as i64;
        let output = 200 + ((i * 53) % 1500) as i64;
        let cache_read = 3000 + ((i * 97) % 20000) as i64;
        let cache_create = ((i * 19) % 1500) as i64;
        records.push(UsageRecord {
            occurred_at: ts.to_rfc3339(),
            source: src,
            model: model.to_string(),
            provider: provider.to_string(),
            project: format!("/workspace/project-{}", s_idx % 10),
            session_id: format!("sess-{s_idx:04}"),
            source_file: format!("/fake/path/sess-{s_idx:04}.jsonl"),
            input_tokens: input,
            output_tokens: output,
            cache_read_tokens: cache_read,
            cache_creation_tokens: cache_create,
            cache_creation_1h_tokens: 0,
            reasoning_tokens: if i % 4 == 0 { 300 } else { 0 },
            total_tokens: input + output + cache_read + cache_create,
            native_cost: if i % 5 == 0 { Some(0.015) } else { None },
            ttft_ms: if i % 3 == 0 {
                Some(250 + (i % 900) as i64)
            } else {
                None
            },
            decode_ms: if i % 3 == 0 {
                Some(1200 + (i % 4000) as i64)
            } else {
                None
            },
            service_tier: if i % 10 == 0 {
                "priority".into()
            } else {
                String::new()
            },
        });
    }
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    store::insert_records(&tx, &records)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

fn build_sample_text(target_bytes: usize) -> String {
    let clean_chunk = "fn process_batch(items: &[Record]) -> Result<Summary, Error> { // normal Rust code & Chinese log 处理批量记录，无任何敏感信息 }\n";
    let secret_chunk = "export OPENAI_API_KEY=sk-proj-1234567890abcdef1234567890abcdef\nDATABASE_URL=postgres://admin:supersecret@db.internal:5432/prod\n";
    let mut out = String::with_capacity(target_bytes + 512);
    let mut n = 0usize;
    while out.len() < target_bytes {
        if n % 2000 == 1000 {
            out.push_str(secret_chunk);
        } else {
            out.push_str(clean_chunk);
        }
        n += 1;
    }
    out
}

fn seed_claude_siblings(home: &Path, files: usize, turns_per_file: usize) -> Result<(), String> {
    let proj_dir = home.join(".claude").join("projects").join("-workspace-app");
    fs::create_dir_all(&proj_dir).map_err(|e| e.to_string())?;
    for f in 0..files {
        let mut content = String::with_capacity(turns_per_file * 320);
        for t in 0..turns_per_file {
            let line = format!(
                "{{\"type\":\"assistant\",\"sessionId\":\"cl-{f:03}\",\"cwd\":\"/workspace/app\",\"timestamp\":\"2026-06-{:02}T{:02}:{:02}:00Z\",\"requestId\":\"req-{f:03}-{t:04}\",\"message\":{{\"id\":\"msg-{f:03}-{t:04}\",\"model\":\"claude-sonnet-4-5\",\"stop_reason\":\"end_turn\",\"usage\":{{\"input_tokens\":1000,\"output_tokens\":300,\"cache_read_input_tokens\":5000,\"cache_creation_input_tokens\":200}}}}}}\n",
                1 + (f % 28),
                t % 24,
                t % 60
            );
            content.push_str(&line);
        }
        fs::write(proj_dir.join(format!("session-{f:03}.jsonl")), content)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
