use crate::test_support::*;

#[test]
fn sql_queries_match_in_memory_aggregates() {
    let conn = store::open_memory().unwrap();
    let records = diverse_records();
    store::insert_records(&conn, &records).unwrap();
    store::rebuild_rollup(&conn).unwrap();
    let prices = diverse_prices();

    // overview
    let sql_ov = query::overview(&conn, &Filter::default(), &prices).unwrap();
    let mem_ov = aggregate::overview(&records, &Filter::default(), &prices);
    assert_eq!(sql_ov.total_tokens, mem_ov.total_tokens);
    assert_eq!(sql_ov.input_tokens, mem_ov.input_tokens);
    assert_eq!(sql_ov.output_tokens, mem_ov.output_tokens);
    assert_eq!(sql_ov.cache_read_tokens, mem_ov.cache_read_tokens);
    assert_eq!(sql_ov.cache_creation_tokens, mem_ov.cache_creation_tokens);
    assert_eq!(sql_ov.reasoning_tokens, mem_ov.reasoning_tokens);
    assert_eq!(sql_ov.session_count, mem_ov.session_count);
    assert_eq!(sql_ov.unpriced, mem_ov.unpriced);
    assert_opt_f64_eq(sql_ov.cost, mem_ov.cost);
    assert_opt_f64_eq(sql_ov.cache_savings_usd, mem_ov.cache_savings_usd);
    assert_overview_cost_split_eq(&sql_ov, &mem_ov, "overview");

    // 未定价诊断：全库、不接筛选，逐字段对照
    let sql_ud = query::unpriced_diagnosis(&conn, &prices).unwrap();
    let mem_ud = aggregate::unpriced_diagnosis(&records, &prices);
    assert_eq!(sql_ud, mem_ud);
    assert_eq!(sql_ud.len(), mem_ud.len());
    for (sql_row, mem_row) in sql_ud.iter().zip(mem_ud.iter()) {
        assert_eq!(sql_row.model, mem_row.model);
        assert_eq!(sql_row.provider, mem_row.provider);
        assert_eq!(sql_row.sources, mem_row.sources);
        assert_eq!(sql_row.total_tokens, mem_row.total_tokens);
        assert_eq!(sql_row.record_count, mem_row.record_count);
        assert_eq!(sql_row.reason, mem_row.reason);
        assert_eq!(sql_row.candidate, mem_row.candidate);
    }

    // trend 四种粒度
    for grain in ["hour", "day", "week", "month"] {
        let sql_tr = query::trend(&conn, &Filter::default(), &prices, grain).unwrap();
        let mem_tr = aggregate::trend(&records, &Filter::default(), &prices, grain);
        assert_eq!(sql_tr, mem_tr, "trend grain={grain} 不一致");
    }

    // hour_of_day：按本地一天中的第几个小时跨天合并
    let sql_hod = query::hour_of_day(&conn, &Filter::default()).unwrap();
    let mem_hod = aggregate::hour_of_day(&records, &Filter::default());
    assert_eq!(sql_hod.len(), 24, "hour_of_day 必须覆盖 0–23");
    assert_eq!(mem_hod.len(), 24, "hour_of_day 必须覆盖 0–23");
    for hour in 0..24 {
        assert_eq!(
            sql_hod[hour], mem_hod[hour],
            "hour_of_day hour={hour} 不一致"
        );
    }

    // tokens_by_local_day：按本地日历日汇总，不含 Cursor 账号用量
    let sql_days = query::tokens_by_local_day(&conn, &Filter::default()).unwrap();
    let mem_days = aggregate::tokens_by_local_day(&records, &Filter::default());
    assert_eq!(sql_days, mem_days, "tokens_by_local_day 不一致");

    // local_day_activity：按本地 00:00 日历日汇总 token、会话数与主力来源
    let sql_day_act = query::local_day_activity(&conn, &Filter::default()).unwrap();
    let mem_day_act = aggregate::local_day_activity(&records, &Filter::default());
    assert_eq!(sql_day_act, mem_day_act, "local_day_activity 不一致");
    let day_act_totals: Vec<(String, i64)> = sql_day_act
        .iter()
        .map(|row| (row.date.clone(), row.total_tokens))
        .collect();
    assert_eq!(
        day_act_totals, sql_days,
        "local_day_activity 每日 token 必须与 tokens_by_local_day 完全一致"
    );

    // weekday_hour_matrix：7×24 本地星期×小时矩阵
    let sql_matrix = query::weekday_hour_matrix(&conn, &Filter::default()).unwrap();
    let mem_matrix = aggregate::weekday_hour_matrix(&records, &Filter::default());
    assert_eq!(sql_matrix, mem_matrix, "weekday_hour_matrix 不一致");
    for hour in 0..24 {
        let col_sum: i64 = (0..7).map(|weekday| sql_matrix[weekday][hour]).sum();
        assert_eq!(
            col_sum, sql_hod[hour],
            "weekday_hour_matrix 列和必须与 hour_of_day hour={hour} 一致"
        );
    }

    // late_night_summary：00:00–04:59 逻辑切日查询
    let sql_ln = query::late_night_summary(&conn, &Filter::default()).unwrap();
    let mem_ln = aggregate::late_night_summary(&records, &Filter::default());
    assert_eq!(sql_ln, mem_ln, "late_night_summary 不一致");

    // golden_moment_summary & marathon_session_summary
    assert_eq!(
        query::golden_moment_summary(&conn, &Filter::default()).unwrap(),
        aggregate::golden_moment_summary(&records, &Filter::default()),
        "golden_moment_summary 不一致"
    );
    assert_eq!(
        query::marathon_session_summary(&conn, &Filter::default()).unwrap(),
        aggregate::marathon_session_summary(&records, &Filter::default()),
        "marathon_session_summary 不一致"
    );

    let sql_cc = query::ccusage_daily(&conn, &Filter::default(), &prices).unwrap();
    let mem_cc = aggregate::ccusage_daily(&records, &Filter::default(), &prices);
    assert_ccusage_daily_eq(&sql_cc, &mem_cc);

    // breakdown 五个维度
    for dim in ["application", "source", "model", "provider", "project"] {
        let sql_bd = query::breakdown(&conn, &Filter::default(), &prices, dim).unwrap();
        let mem_bd = aggregate::by_name(&records, &Filter::default(), &prices, |r| match dim {
            "application" => r.source.application_name().to_string(),
            "source" => r.source.as_str().to_string(),
            "model" => r.model.clone(),
            "provider" => r.provider.clone(),
            "project" => crate::canonical_project::canonical_project(&r.project),
            _ => unreachable!(),
        });
        assert_eq!(sql_bd.len(), mem_bd.len(), "breakdown dim={dim} 行数不一致");
        for (s, m) in sql_bd.iter().zip(mem_bd.iter()) {
            assert_eq!(s.name, m.name);
            assert_eq!(s.total_tokens, m.total_tokens);
            assert!((s.share - m.share).abs() < 1e-9);
            assert_eq!(s.unpriced, m.unpriced);
            assert_eq!(
                s.priced_tokens, m.priced_tokens,
                "breakdown dim={dim} priced_tokens"
            );
            assert_opt_f64_eq(s.cost, m.cost);
            assert_opt_f64_eq(s.cache_savings_usd, m.cache_savings_usd);
        }
    }

    // application_analytics（含价目缓存省钱估算，DTO 整体相等）
    let sql_aa =
        query::application_analytics_with_prices(&conn, &Filter::default(), &prices, "day")
            .unwrap();
    let mem_aa =
        aggregate::application_analytics_with_prices(&records, &Filter::default(), &prices, "day");
    assert_eq!(sql_aa, mem_aa);

    // model_latency_benchmarks
    let sql_mlb = query::model_latency_benchmarks(&conn, &Filter::default()).unwrap();
    let mem_mlb = aggregate::model_latency_benchmarks(&records, &Filter::default());
    assert_eq!(sql_mlb, mem_mlb);

    // top_sessions
    let sql_top = query::top_sessions(&conn, &Filter::default(), &prices, 10).unwrap();
    let mem_top = aggregate::top_sessions(&records, &Filter::default(), &prices, 10);
    assert_eq!(sql_top, mem_top);

    // project_usage_summary（仅本地消耗记录，不叠加 Cursor 账号用量）
    let sql_proj = query::project_usage_summary(&conn, &Filter::default(), &prices).unwrap();
    let mem_proj = aggregate::project_usage_summary(&records, &Filter::default(), &prices);
    assert_eq!(
        sql_proj.len(),
        mem_proj.len(),
        "project_usage_summary 行数不一致"
    );
    for (s, m) in sql_proj.iter().zip(mem_proj.iter()) {
        assert_eq!(s.project, m.project);
        assert_eq!(s.total_tokens, m.total_tokens);
        assert_eq!(s.session_count, m.session_count);
        assert_opt_f64_eq(s.cost, m.cost);
    }

    // session_turns（含 source 过滤与无 source）
    for source in [Some("codex"), None] {
        let sql_turns =
            query::session_turns(&conn, "s1", source, &Filter::default(), &prices).unwrap();
        let mem_turns =
            aggregate::session_turns(&records, "s1", source, &Filter::default(), &prices);
        assert_eq!(
            sql_turns, mem_turns,
            "session_turns source={source:?} 不一致"
        );
    }

    // filter_options
    let sql_fo = query::filter_options(&conn).unwrap();
    let mem_fo = aggregate::filter_options(&records);
    assert_eq!(sql_fo.sources, mem_fo.sources);
    assert_eq!(sql_fo.models, mem_fo.models);
    assert_eq!(sql_fo.projects, mem_fo.projects);
    assert_eq!(sql_fo.providers, mem_fo.providers);

    // billing_windows（忽略日期筛选，按来源切 5h 窗）
    let window_now = Utc.with_ymd_and_hms(2026, 8, 17, 12, 0, 0).unwrap();
    let sql_bw = query::billing_windows(&conn, &Filter::default(), &prices, window_now).unwrap();
    let mem_bw = aggregate::billing_windows(&records, &Filter::default(), &prices, window_now);
    assert_eq!(sql_bw, mem_bw);
    let dated = Filter {
        from: Some("2026-08-09T00:00:00Z".into()),
        to: Some("2026-08-09T23:59:59Z".into()),
        ..Filter::default()
    };
    let sql_bw_dated = query::billing_windows(&conn, &dated, &prices, window_now).unwrap();
    let mem_bw_dated = aggregate::billing_windows(&records, &dated, &prices, window_now);
    assert_eq!(sql_bw_dated, mem_bw_dated);
    assert_eq!(sql_bw_dated, sql_bw);

    // 过滤条件的 overview 对照（覆盖 WHERE 子句）
    let filters = [
        Filter {
            from: Some("2026-08-02T00:00:00Z".into()),
            ..Filter::default()
        },
        Filter {
            to: Some("2026-08-02T00:00:00Z".into()),
            ..Filter::default()
        },
        Filter {
            projects: vec!["/proj/b".into()],
            ..Filter::default()
        },
        Filter {
            models: vec!["gpt-5.5".into()],
            ..Filter::default()
        },
        Filter {
            sources: vec!["codex".into()],
            ..Filter::default()
        },
        Filter {
            providers: vec!["official".into()],
            ..Filter::default()
        },
    ];
    for f in &filters {
        let sql_ov = query::overview(&conn, f, &prices).unwrap();
        let mem_ov = aggregate::overview(&records, f, &prices);
        assert_eq!(sql_ov.total_tokens, mem_ov.total_tokens, "filter={f:?}");
        assert_eq!(sql_ov.session_count, mem_ov.session_count);
        assert_eq!(sql_ov.unpriced, mem_ov.unpriced);
        assert_opt_f64_eq(sql_ov.cost, mem_ov.cost);
        assert_overview_cost_split_eq(&sql_ov, &mem_ov, &format!("filter={f:?}"));
        let sql_hod = query::hour_of_day(&conn, f).unwrap();
        let mem_hod = aggregate::hour_of_day(&records, f);
        assert_eq!(sql_hod, mem_hod, "hour_of_day filter={f:?}");
        let sql_days = query::tokens_by_local_day(&conn, f).unwrap();
        let mem_days = aggregate::tokens_by_local_day(&records, f);
        assert_eq!(sql_days, mem_days, "tokens_by_local_day filter={f:?}");
        assert_eq!(
            query::annual_activity(&conn, f).unwrap(),
            aggregate::annual_activity(&records, f),
            "annual_activity filter={f:?}"
        );
        let sql_act = query::local_day_activity(&conn, f).unwrap();
        let mem_act = aggregate::local_day_activity(&records, f);
        assert_eq!(sql_act, mem_act, "local_day_activity filter={f:?}");
        let sql_mat = query::weekday_hour_matrix(&conn, f).unwrap();
        let mem_mat = aggregate::weekday_hour_matrix(&records, f);
        assert_eq!(sql_mat, mem_mat, "weekday_hour_matrix filter={f:?}");
        let sql_ln = query::late_night_summary(&conn, f).unwrap();
        let mem_ln = aggregate::late_night_summary(&records, f);
        assert_eq!(sql_ln, mem_ln, "late_night_summary filter={f:?}");
        assert_eq!(
            query::golden_moment_summary(&conn, f).unwrap(),
            aggregate::golden_moment_summary(&records, f),
            "golden_moment_summary filter={f:?}"
        );
        assert_eq!(
            query::marathon_session_summary(&conn, f).unwrap(),
            aggregate::marathon_session_summary(&records, f),
            "marathon_session_summary filter={f:?}"
        );
    }

    // work_timeline：SQL 宽口径拉取 + Cursor 会话区间，与内存路径对同一批 records/spans 调 build 必须一致。
    for day in [
        "2026-08-01",
        "2026-08-02",
        "2026-08-08",
        "2026-08-09",
        "2026-08-15",
    ] {
        let sql_wt = query::work_timeline(&conn, day, &prices).unwrap();
        let extra = match crate::work_timeline::broad_date_bounds(day) {
            Some((from, to)) => query::work_session_spans(&conn, &from, &to).unwrap(),
            None => Vec::new(),
        };
        let mem_wt = aggregate::work_timeline_with_spans(&records, &extra, day, &prices);
        assert_eq!(sql_wt, mem_wt, "work_timeline day={day}");
        // 逐字段显式对照强度指标，避免 DTO 整体相等遮盖新字段回归。
        assert_eq!(sql_wt.turn_count, mem_wt.turn_count, "turn_count day={day}");
        assert_eq!(
            sql_wt.ai_exec_minutes, mem_wt.ai_exec_minutes,
            "ai_exec_minutes day={day}"
        );
        assert_eq!(
            sql_wt.active_minutes, mem_wt.active_minutes,
            "active_minutes day={day}"
        );
        assert_eq!(
            sql_wt.peak_parallel, mem_wt.peak_parallel,
            "peak_parallel day={day}"
        );
        assert_eq!(
            sql_wt.parallel_intensity, mem_wt.parallel_intensity,
            "parallel_intensity day={day}"
        );
    }

    // 行为画像的活跃时长与内存走同一套间隔并集；这组 fixture 没有对话目录行，
    // 索引覆盖与上下文健康由 SQL 侧从 usage_records 补齐，绝不把未索引会话伪造成 0 工具。
    let sql_portrait = query::behavior_portrait(&conn, &Filter::default()).unwrap();
    let samples = aggregate::apply_filter(&records, &Filter::default())
        .into_iter()
        .filter_map(crate::activity::ActivitySample::from_usage)
        .collect::<Vec<_>>();
    let mem_portrait = crate::activity::portrait(&samples);
    assert_eq!(sql_portrait.active_minutes, mem_portrait.active_minutes);
    assert_eq!(sql_portrait.heatmap_minutes, mem_portrait.heatmap_minutes);
    assert_eq!(sql_portrait.busiest_weekday, mem_portrait.busiest_weekday);
    assert_eq!(sql_portrait.busiest_hour, mem_portrait.busiest_hour);
    assert_eq!(sql_portrait.busiest_minutes, mem_portrait.busiest_minutes);
    assert_eq!(sql_portrait.streak_days, mem_portrait.streak_days);
    assert_eq!(sql_portrait.session_count, mem_portrait.session_count);
    assert_eq!(
        sql_portrait.session_token_median,
        mem_portrait.session_token_median
    );
    assert_eq!(
        sql_portrait.session_token_p90,
        mem_portrait.session_token_p90
    );
    assert_eq!(
        sql_portrait.active_duration_histogram,
        mem_portrait.active_duration_histogram
    );
    assert_eq!(
        sql_portrait.index_coverage.total_sessions,
        mem_portrait.session_count
    );
    assert_eq!(sql_portrait.index_coverage.indexed_sessions, 0);
    assert_eq!(sql_portrait.autonomy_histogram.sample_count, 0);
    assert!(sql_portrait.top_tools.is_empty());
}

/// 同会话同日混有原生费用与无原生费用：预聚合按 has_native 拆成两行，外层求和仍须对上。
fn mixed_native_same_day() -> UsageRecord {
    let mut extra = rec(
        "2026-08-01T12:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/a",
        "s1",
        80,
    );
    extra.input_tokens = 80;
    extra.native_cost = Some(0.4);
    extra
}

fn assert_ccusage_daily_eq(
    sql: &crate::ccusage_export::CcusageDailyJson,
    mem: &crate::ccusage_export::CcusageDailyJson,
) {
    assert_eq!(sql.daily.len(), mem.daily.len(), "ccusage daily 行数不一致");
    for (sql_row, mem_row) in sql.daily.iter().zip(mem.daily.iter()) {
        assert_eq!(sql_row.date, mem_row.date);
        assert_eq!(sql_row.input_tokens, mem_row.input_tokens);
        assert_eq!(sql_row.output_tokens, mem_row.output_tokens);
        assert_eq!(sql_row.cache_creation_tokens, mem_row.cache_creation_tokens);
        assert_eq!(sql_row.cache_read_tokens, mem_row.cache_read_tokens);
        assert_eq!(sql_row.total_tokens, mem_row.total_tokens);
        assert_eq!(sql_row.models_used, mem_row.models_used);
        assert_eq!(
            sql_row.model_breakdowns.len(),
            mem_row.model_breakdowns.len()
        );
        assert!((sql_row.total_cost - mem_row.total_cost).abs() < 1e-9);
        for (sql_model, mem_model) in sql_row
            .model_breakdowns
            .iter()
            .zip(mem_row.model_breakdowns.iter())
        {
            assert_eq!(sql_model.model_name, mem_model.model_name);
            assert_eq!(sql_model.input_tokens, mem_model.input_tokens);
            assert_eq!(sql_model.output_tokens, mem_model.output_tokens);
            assert_eq!(
                sql_model.cache_creation_tokens,
                mem_model.cache_creation_tokens
            );
            assert_eq!(sql_model.cache_read_tokens, mem_model.cache_read_tokens);
            assert!((sql_model.cost - mem_model.cost).abs() < 1e-9);
        }
    }
    assert_eq!(sql.totals.input_tokens, mem.totals.input_tokens);
    assert_eq!(sql.totals.output_tokens, mem.totals.output_tokens);
    assert_eq!(
        sql.totals.cache_creation_tokens,
        mem.totals.cache_creation_tokens
    );
    assert_eq!(sql.totals.cache_read_tokens, mem.totals.cache_read_tokens);
    assert_eq!(sql.totals.total_tokens, mem.totals.total_tokens);
    assert!((sql.totals.total_cost - mem.totals.total_cost).abs() < 1e-9);
}

fn overview_window_records() -> Vec<UsageRecord> {
    let mut records = diverse_records();
    records.push(mixed_native_same_day());
    records
}

fn assert_overview_parity(
    conn: &rusqlite::Connection,
    records: &[UsageRecord],
    prices: &PriceTable,
    filter: &Filter,
    label: &str,
) -> crate::domain::OverviewDto {
    let sql = query::overview(conn, filter, prices).unwrap();
    let mem = aggregate::overview(records, filter, prices);
    assert_eq!(sql.total_tokens, mem.total_tokens, "{label} total_tokens");
    assert_eq!(sql.input_tokens, mem.input_tokens, "{label} input_tokens");
    assert_eq!(
        sql.output_tokens, mem.output_tokens,
        "{label} output_tokens"
    );
    assert_eq!(
        sql.cache_read_tokens, mem.cache_read_tokens,
        "{label} cache_read_tokens"
    );
    assert_eq!(
        sql.cache_creation_tokens, mem.cache_creation_tokens,
        "{label} cache_creation_tokens"
    );
    assert_eq!(
        sql.reasoning_tokens, mem.reasoning_tokens,
        "{label} reasoning_tokens"
    );
    assert_eq!(
        sql.session_count, mem.session_count,
        "{label} session_count"
    );
    assert_eq!(sql.unpriced, mem.unpriced, "{label} unpriced");
    match (sql.cost, mem.cost) {
        (Some(x), Some(y)) => {
            assert!((x - y).abs() < 1e-9, "{label} cost {x} vs {y}")
        }
        (None, None) => {}
        (x, y) => panic!("{label} cost Option 不一致：{x:?} vs {y:?}"),
    }
    assert_opt_f64_eq(sql.cache_savings_usd, mem.cache_savings_usd);
    assert_overview_cost_split_eq(&sql, &mem, label);
    sql
}

/// 四种时间窗 + 未就绪：概览 SQL 与内存聚合逐字段一致。
#[test]
fn overview_matches_memory_across_rollup_window_shapes() {
    let conn = store::open_memory().unwrap();
    let records = overview_window_records();
    store::insert_records(&conn, &records).unwrap();
    store::backfill_rollup(&conn).unwrap();
    let prices = diverse_prices();

    let none = Filter::default();
    let aligned = Filter {
        from: Some("2026-08-01T00:00:00Z".into()),
        to: Some("2026-08-09T00:00:00Z".into()),
        ..Filter::default()
    };
    let split = Filter {
        from: Some("2026-08-01T09:00:00Z".into()),
        to: Some("2026-08-08T12:00:00Z".into()),
        ..Filter::default()
    };
    let intra_day = Filter {
        from: Some("2026-08-01T09:00:00Z".into()),
        to: Some("2026-08-01T11:30:00Z".into()),
        ..Filter::default()
    };
    let head_empty = Filter {
        from: Some("2026-08-01T00:00:00Z".into()),
        to: Some("2026-08-08T12:00:00Z".into()),
        ..Filter::default()
    };

    let none_sql = assert_overview_parity(&conn, &records, &prices, &none, "无时间窗");
    assert!(
        none_sql.unpriced,
        "全库含 unknown-model / 空模型，应标未定价"
    );

    let aligned_sql = assert_overview_parity(&conn, &records, &prices, &aligned, "对齐窗");
    // 08-01 priced(100)+native(80) + 08-02 native(50) + claude(200) + 08-08(300)
    assert_eq!(aligned_sql.total_tokens, 100 + 80 + 50 + 200 + 300);
    assert_eq!(aligned_sql.session_count, 3, "s1 跨天仍只计一次");
    assert!(!aligned_sql.unpriced);

    let split_sql = assert_overview_parity(&conn, &records, &prices, &split, "两端 partial 切分窗");
    // 头部 partial 含 s1 同日 priced(10:00)+native(12:00)；08-02 在完整天，须合并成一个会话。
    assert_eq!(split_sql.total_tokens, 100 + 80 + 200 + 50 + 300);
    assert_eq!(
        split_sql.session_count, 3,
        "跨 partial 边界的 s1 只计一次，加上 s2 / s3"
    );

    let intra_sql = assert_overview_parity(&conn, &records, &prices, &intra_day, "单日内窗");
    assert_eq!(intra_sql.total_tokens, 100 + 200);
    assert_eq!(intra_sql.session_count, 2);

    let head_empty_sql =
        assert_overview_parity(&conn, &records, &prices, &head_empty, "单端 partial 为空");
    assert_eq!(head_empty_sql.total_tokens, 100 + 80 + 50 + 200 + 300);
    assert_eq!(head_empty_sql.session_count, 3);

    conn.execute("UPDATE rollup_state SET ready = 0 WHERE id = 1", [])
        .unwrap();
    let not_ready = assert_overview_parity(&conn, &records, &prices, &split, "预聚合未就绪");
    assert_eq!(not_ready.total_tokens, split_sql.total_tokens);
    assert_eq!(not_ready.session_count, split_sql.session_count);
}

fn trend_window_records() -> Vec<UsageRecord> {
    let mut records = overview_window_records();
    // 同日更早一小时：切分窗 / 单日窗应从 09:00 裁掉，小时桶不能并进 10:00。
    records.push(rec(
        "2026-08-01T08:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/a",
        "s1",
        15,
    ));
    records
}

fn assert_trend_parity(
    conn: &rusqlite::Connection,
    records: &[UsageRecord],
    prices: &PriceTable,
    filter: &Filter,
    grain: &str,
    label: &str,
) -> Vec<crate::domain::SeriesPoint> {
    let sql = query::trend(conn, filter, prices, grain).unwrap();
    let mem = aggregate::trend(records, filter, prices, grain);
    assert_eq!(sql.len(), mem.len(), "{label} 桶数");
    for (s, m) in sql.iter().zip(mem.iter()) {
        assert_eq!(s.bucket, m.bucket, "{label} bucket");
        assert_eq!(
            s.total_tokens, m.total_tokens,
            "{label} {} total_tokens",
            s.bucket
        );
        assert_eq!(
            s.input_tokens, m.input_tokens,
            "{label} {} input_tokens",
            s.bucket
        );
        assert_eq!(
            s.output_tokens, m.output_tokens,
            "{label} {} output_tokens",
            s.bucket
        );
        assert_eq!(
            s.cache_read_tokens, m.cache_read_tokens,
            "{label} {} cache_read_tokens",
            s.bucket
        );
        assert_eq!(
            s.cache_creation_tokens, m.cache_creation_tokens,
            "{label} {} cache_creation_tokens",
            s.bucket
        );
        assert_eq!(
            s.reasoning_tokens, m.reasoning_tokens,
            "{label} {} reasoning_tokens",
            s.bucket
        );
        match (s.cost, m.cost) {
            (Some(x), Some(y)) => {
                assert!((x - y).abs() < 1e-9, "{label} {} cost {x} vs {y}", s.bucket)
            }
            (None, None) => {}
            (x, y) => panic!("{label} {} cost Option 不一致：{x:?} vs {y:?}", s.bucket),
        }
        assert_opt_f64_eq(s.cache_savings_usd, m.cache_savings_usd);
    }
    sql
}

fn point_tokens(points: &[crate::domain::SeriesPoint], bucket: &str) -> i64 {
    points
        .iter()
        .find(|point| point.bucket == bucket)
        .map(|point| point.total_tokens)
        .unwrap_or(0)
}

/// 四种时间窗 × 四种粒度 + 单端 partial / 未就绪：趋势与内存聚合逐字段一致；小时桶不得塌成天。
#[test]
fn trend_matches_memory_across_rollup_window_shapes() {
    let conn = store::open_memory().unwrap();
    let records = trend_window_records();
    store::insert_records(&conn, &records).unwrap();
    store::backfill_rollup(&conn).unwrap();
    let prices = diverse_prices();

    let none = Filter::default();
    let aligned = Filter {
        from: Some("2026-08-01T00:00:00Z".into()),
        to: Some("2026-08-09T00:00:00Z".into()),
        ..Filter::default()
    };
    let split = Filter {
        from: Some("2026-08-01T09:00:00Z".into()),
        to: Some("2026-08-08T12:00:00Z".into()),
        ..Filter::default()
    };
    let intra_day = Filter {
        from: Some("2026-08-01T09:00:00Z".into()),
        to: Some("2026-08-01T11:30:00Z".into()),
        ..Filter::default()
    };
    let head_empty = Filter {
        from: Some("2026-08-01T00:00:00Z".into()),
        to: Some("2026-08-08T12:00:00Z".into()),
        ..Filter::default()
    };
    let windows = [
        (&none, "无时间窗"),
        (&aligned, "对齐窗"),
        (&split, "两端 partial 切分窗"),
        (&intra_day, "单日内窗"),
        (&head_empty, "单端 partial 为空"),
    ];

    for grain in ["hour", "day", "week", "month"] {
        for (filter, label) in windows {
            assert_trend_parity(
                &conn,
                &records,
                &prices,
                filter,
                grain,
                &format!("{label} grain={grain}"),
            );
        }
    }

    let hour_none = assert_trend_parity(&conn, &records, &prices, &none, "hour", "无时间窗 hour");
    assert_eq!(point_tokens(&hour_none, "2026-08-01T08"), 15);
    assert_eq!(point_tokens(&hour_none, "2026-08-01T10"), 100);
    assert_eq!(point_tokens(&hour_none, "2026-08-01T11"), 200);
    assert_eq!(point_tokens(&hour_none, "2026-08-01T12"), 80);
    assert!(
        hour_none.iter().all(|point| point.bucket.contains('T')),
        "小时粒度桶必须带时刻，不能塌成 UTC 日"
    );

    let hour_split = assert_trend_parity(&conn, &records, &prices, &split, "hour", "切分窗 hour");
    assert_eq!(
        point_tokens(&hour_split, "2026-08-01T08"),
        0,
        "09:00 之前应裁掉"
    );
    assert_eq!(point_tokens(&hour_split, "2026-08-01T10"), 100);
    assert_eq!(point_tokens(&hour_split, "2026-08-01T11"), 200);
    assert_eq!(point_tokens(&hour_split, "2026-08-01T12"), 80);
    assert_eq!(point_tokens(&hour_split, "2026-08-02T10"), 50);
    assert_eq!(point_tokens(&hour_split, "2026-08-08T10"), 300);

    let hour_intra = assert_trend_parity(
        &conn,
        &records,
        &prices,
        &intra_day,
        "hour",
        "单日内窗 hour",
    );
    assert_eq!(hour_intra.len(), 2);
    assert_eq!(hour_intra[0].bucket, "2026-08-01T10");
    assert_eq!(hour_intra[0].total_tokens, 100);
    assert_eq!(hour_intra[1].bucket, "2026-08-01T11");
    assert_eq!(hour_intra[1].total_tokens, 200);

    let day_aligned = assert_trend_parity(&conn, &records, &prices, &aligned, "day", "对齐窗 day");
    assert_eq!(
        day_aligned
            .iter()
            .map(|point| point.bucket.as_str())
            .collect::<Vec<_>>(),
        ["2026-08-01", "2026-08-02", "2026-08-08"]
    );
    // 08-01：08:00(15)+priced(100)+native(80)+claude(200)
    assert_eq!(day_aligned[0].total_tokens, 15 + 100 + 80 + 200);
    assert_eq!(day_aligned[1].total_tokens, 50);
    assert_eq!(day_aligned[2].total_tokens, 300);

    let split_sql = assert_trend_parity(&conn, &records, &prices, &split, "day", "切分窗 day");
    conn.execute("UPDATE rollup_state SET ready = 0 WHERE id = 1", [])
        .unwrap();
    let not_ready =
        assert_trend_parity(&conn, &records, &prices, &split, "day", "预聚合未就绪 day");
    assert_eq!(
        not_ready
            .iter()
            .map(|point| (point.bucket.as_str(), point.total_tokens))
            .collect::<Vec<_>>(),
        split_sql
            .iter()
            .map(|point| (point.bucket.as_str(), point.total_tokens))
            .collect::<Vec<_>>(),
    );
    let hour_not_ready = assert_trend_parity(
        &conn,
        &records,
        &prices,
        &split,
        "hour",
        "预聚合未就绪 hour",
    );
    assert_eq!(point_tokens(&hour_not_ready, "2026-08-01T08"), 0);
    assert_eq!(point_tokens(&hour_not_ready, "2026-08-01T10"), 100);
    assert_eq!(point_tokens(&hour_not_ready, "2026-08-01T12"), 80);
}

fn breakdown_key(record: &UsageRecord, dim: &str) -> String {
    match dim {
        "source" => record.source.as_str().to_string(),
        "model" => record.model.clone(),
        "provider" => record.provider.clone(),
        "project" => crate::canonical_project::canonical_project(&record.project),
        _ => unreachable!("未知分布维度：{dim}"),
    }
}

fn assert_breakdown_parity(
    conn: &rusqlite::Connection,
    records: &[UsageRecord],
    prices: &PriceTable,
    filter: &Filter,
    dim: &str,
    label: &str,
) -> Vec<crate::domain::NamedAmount> {
    let sql = query::breakdown(conn, filter, prices, dim).unwrap();
    let mem = aggregate::by_name(records, filter, prices, |record| breakdown_key(record, dim));
    assert_eq!(sql.len(), mem.len(), "{label} dim={dim} 行数");
    for (s, m) in sql.iter().zip(mem.iter()) {
        assert_eq!(s.name, m.name, "{label} dim={dim} name");
        assert_eq!(
            s.total_tokens, m.total_tokens,
            "{label} dim={dim} {} total_tokens",
            s.name
        );
        assert!(
            (s.share - m.share).abs() < 1e-9,
            "{label} dim={dim} {} share {} vs {}",
            s.name,
            s.share,
            m.share
        );
        assert_eq!(
            s.unpriced, m.unpriced,
            "{label} dim={dim} {} unpriced",
            s.name
        );
        assert_eq!(
            s.priced_tokens, m.priced_tokens,
            "{label} dim={dim} {} priced_tokens",
            s.name
        );
        match (s.cost, m.cost) {
            (Some(x), Some(y)) => {
                assert!(
                    (x - y).abs() < 1e-9,
                    "{label} dim={dim} {} cost {x} vs {y}",
                    s.name
                )
            }
            (None, None) => {}
            (x, y) => panic!(
                "{label} dim={dim} {} cost Option 不一致：{x:?} vs {y:?}",
                s.name
            ),
        }
        assert_opt_f64_eq(s.cache_savings_usd, m.cache_savings_usd);
    }
    sql
}

fn named_tokens(rows: &[crate::domain::NamedAmount], name: &str) -> i64 {
    rows.iter()
        .find(|row| row.name == name)
        .map(|row| row.total_tokens)
        .unwrap_or(0)
}

/// 四种时间窗 × 四个分布维度 + 单端 partial / 未就绪：与内存聚合逐字段一致。
#[test]
fn breakdown_matches_memory_across_rollup_window_shapes() {
    let conn = store::open_memory().unwrap();
    let records = overview_window_records();
    store::insert_records(&conn, &records).unwrap();
    store::backfill_rollup(&conn).unwrap();
    let prices = diverse_prices();

    let none = Filter::default();
    let aligned = Filter {
        from: Some("2026-08-01T00:00:00Z".into()),
        to: Some("2026-08-09T00:00:00Z".into()),
        ..Filter::default()
    };
    let split = Filter {
        from: Some("2026-08-01T09:00:00Z".into()),
        to: Some("2026-08-08T12:00:00Z".into()),
        ..Filter::default()
    };
    let intra_day = Filter {
        from: Some("2026-08-01T09:00:00Z".into()),
        to: Some("2026-08-01T11:30:00Z".into()),
        ..Filter::default()
    };
    let head_empty = Filter {
        from: Some("2026-08-01T00:00:00Z".into()),
        to: Some("2026-08-08T12:00:00Z".into()),
        ..Filter::default()
    };
    let windows = [
        (&none, "无时间窗"),
        (&aligned, "对齐窗"),
        (&split, "两端 partial 切分窗"),
        (&intra_day, "单日内窗"),
        (&head_empty, "单端 partial 为空"),
    ];
    let dims = ["source", "model", "provider", "project"];

    for dim in dims {
        for (filter, label) in windows {
            assert_breakdown_parity(
                &conn,
                &records,
                &prices,
                filter,
                dim,
                &format!("{label} dim={dim}"),
            );
        }
    }

    let split_source =
        assert_breakdown_parity(&conn, &records, &prices, &split, "source", "切分窗 source");
    // 头部 partial 的 s1 priced+native 与完整天 08-02 的 s1 必须并进同一来源。
    assert_eq!(named_tokens(&split_source, "pi"), 300);
    assert_eq!(named_tokens(&split_source, "codex"), 100 + 80 + 50);
    assert_eq!(named_tokens(&split_source, "claude"), 200);
    assert_eq!(split_source.len(), 3);

    let split_model =
        assert_breakdown_parity(&conn, &records, &prices, &split, "model", "切分窗 model");
    assert_eq!(named_tokens(&split_model, "gpt-5.5"), 300);
    assert_eq!(named_tokens(&split_model, "gpt-5.1-codex"), 100 + 80 + 50);
    assert_eq!(named_tokens(&split_model, "claude-sonnet-5"), 200);
    let mixed = split_model
        .iter()
        .find(|row| row.name == "gpt-5.1-codex")
        .expect("切分窗应有 gpt-5.1-codex");
    // priced(0.1085) + 同日 native(0.4) + 次日 native(1.5)
    assert!(
        (mixed.cost.unwrap() - 2.0085).abs() < 1e-9,
        "同会话同日混原生费用：got {:?}",
        mixed.cost
    );
    assert!(!mixed.unpriced);

    let split_provider = assert_breakdown_parity(
        &conn,
        &records,
        &prices,
        &split,
        "provider",
        "切分窗 provider",
    );
    assert_eq!(named_tokens(&split_provider, "subapi"), 300);
    assert_eq!(named_tokens(&split_provider, "official"), 100 + 80 + 50);
    assert_eq!(named_tokens(&split_provider, "anthropic"), 200);

    let split_project = assert_breakdown_parity(
        &conn,
        &records,
        &prices,
        &split,
        "project",
        "切分窗 project",
    );
    assert_eq!(named_tokens(&split_project, "/proj/a"), 100 + 80 + 200 + 50);
    assert_eq!(named_tokens(&split_project, "/proj/b"), 300);

    let intra_source = assert_breakdown_parity(
        &conn,
        &records,
        &prices,
        &intra_day,
        "source",
        "单日内窗 source",
    );
    assert_eq!(intra_source.len(), 2);
    assert_eq!(named_tokens(&intra_source, "claude"), 200);
    assert_eq!(named_tokens(&intra_source, "codex"), 100);

    let none_model =
        assert_breakdown_parity(&conn, &records, &prices, &none, "model", "无时间窗 model");
    assert!(
        none_model
            .iter()
            .find(|row| row.name == "unknown-model")
            .is_some_and(|row| row.unpriced),
        "unknown-model 应标未定价"
    );
    assert!(
        none_model
            .iter()
            .find(|row| row.name == "（未标注）")
            .is_some_and(|row| row.unpriced),
        "空模型应标未定价"
    );

    conn.execute("UPDATE rollup_state SET ready = 0 WHERE id = 1", [])
        .unwrap();
    let not_ready = assert_breakdown_parity(
        &conn,
        &records,
        &prices,
        &split,
        "source",
        "预聚合未就绪 source",
    );
    assert_eq!(
        not_ready
            .iter()
            .map(|row| (row.name.as_str(), row.total_tokens))
            .collect::<Vec<_>>(),
        split_source
            .iter()
            .map(|row| (row.name.as_str(), row.total_tokens))
            .collect::<Vec<_>>(),
    );
}

fn assert_application_analytics_parity(
    conn: &rusqlite::Connection,
    records: &[UsageRecord],
    filter: &Filter,
    grain: &str,
    label: &str,
) -> crate::domain::ApplicationAnalyticsDto {
    let sql = query::application_analytics(conn, filter, grain).unwrap();
    let mem = aggregate::application_analytics(records, filter, grain);
    assert_eq!(sql.summary, mem.summary, "{label} grain={grain} summary");
    assert_eq!(
        sql.by_application, mem.by_application,
        "{label} grain={grain} by_application"
    );
    let pooled = crate::domain::SpeedHist::merged(
        mem.by_application.iter().map(|row| &row.metrics.speed_hist),
    );
    assert_eq!(
        pooled.median(),
        mem.summary.speed_median,
        "{label} grain={grain} pooled median"
    );
    assert_eq!(
        pooled, mem.summary.speed_hist,
        "{label} grain={grain} pooled hist"
    );
    assert_eq!(sql.trend, mem.trend, "{label} grain={grain} trend");
    assert_eq!(sql.projects, mem.projects, "{label} grain={grain} projects");
    sql
}

fn application_session_count(dto: &crate::domain::ApplicationAnalyticsDto, source: &str) -> i64 {
    dto.by_application
        .iter()
        .find(|row| row.source == source)
        .map(|row| row.metrics.session_count)
        .unwrap_or(0)
}

fn application_tokens(dto: &crate::domain::ApplicationAnalyticsDto, source: &str) -> i64 {
    dto.by_application
        .iter()
        .find(|row| row.source == source)
        .map(|row| row.metrics.total_tokens)
        .unwrap_or(0)
}

fn application_trend_tokens(dto: &crate::domain::ApplicationAnalyticsDto, bucket: &str) -> i64 {
    dto.trend
        .iter()
        .find(|point| point.bucket == bucket)
        .map(|point| point.total_tokens)
        .unwrap_or(0)
}

/// 四种时间窗 + 跨 partial 边界会话 + 未就绪：使用统计与内存聚合逐字段一致。
#[test]
fn application_analytics_matches_memory_across_rollup_window_shapes() {
    let conn = store::open_memory().unwrap();
    let records = trend_window_records();
    store::insert_records(&conn, &records).unwrap();
    store::backfill_rollup(&conn).unwrap();

    let none = Filter::default();
    let aligned = Filter {
        from: Some("2026-08-01T00:00:00Z".into()),
        to: Some("2026-08-09T00:00:00Z".into()),
        ..Filter::default()
    };
    let split = Filter {
        from: Some("2026-08-01T09:00:00Z".into()),
        to: Some("2026-08-08T12:00:00Z".into()),
        ..Filter::default()
    };
    let intra_day = Filter {
        from: Some("2026-08-01T09:00:00Z".into()),
        to: Some("2026-08-01T11:30:00Z".into()),
        ..Filter::default()
    };
    let head_empty = Filter {
        from: Some("2026-08-01T00:00:00Z".into()),
        to: Some("2026-08-08T12:00:00Z".into()),
        ..Filter::default()
    };
    let windows = [
        (&none, "无时间窗"),
        (&aligned, "对齐窗"),
        (&split, "两端 partial 切分窗"),
        (&intra_day, "单日内窗"),
        (&head_empty, "单端 partial 为空"),
    ];

    for grain in ["hour", "day", "week", "month"] {
        for (filter, label) in windows {
            assert_application_analytics_parity(&conn, &records, filter, grain, label);
        }
    }

    let split_sql =
        assert_application_analytics_parity(&conn, &records, &split, "day", "切分窗 day");
    // 头部 partial 的 s1 priced+native 与完整天 08-02 的 s1 必须并成一个会话。
    assert_eq!(split_sql.summary.total_tokens, 100 + 80 + 50 + 200 + 300);
    assert_eq!(
        split_sql.summary.session_count, 3,
        "跨 partial 边界的 s1 只计一次，加上 s2 / s3"
    );
    assert_eq!(application_tokens(&split_sql, "codex"), 100 + 80 + 50);
    assert_eq!(
        application_session_count(&split_sql, "codex"),
        1,
        "codex 跨 partial 边界的 s1 不得拆成两次"
    );
    assert_eq!(application_tokens(&split_sql, "claude"), 200);
    assert_eq!(application_session_count(&split_sql, "claude"), 1);
    assert_eq!(application_tokens(&split_sql, "pi"), 300);
    assert_eq!(split_sql.by_application.len(), 3);
    assert_eq!(split_sql.trend.len(), 3);
    assert_eq!(split_sql.trend[0].bucket, "2026-08-01");
    assert_eq!(split_sql.trend[0].total_tokens, 100 + 80 + 200);
    assert_eq!(split_sql.trend[0].values["codex"], 100 + 80);
    assert_eq!(split_sql.trend[0].values["claude"], 200);
    assert_eq!(split_sql.trend[1].bucket, "2026-08-02");
    assert_eq!(split_sql.trend[1].total_tokens, 50);
    assert_eq!(split_sql.projects[0].project, "/proj/a");
    assert_eq!(split_sql.projects[0].total_tokens, 100 + 80 + 200 + 50);
    assert_eq!(split_sql.projects[0].values["codex"], 100 + 80 + 50);

    let intra_sql =
        assert_application_analytics_parity(&conn, &records, &intra_day, "day", "单日内窗 day");
    assert_eq!(intra_sql.summary.total_tokens, 100 + 200);
    assert_eq!(intra_sql.summary.session_count, 2);
    assert_eq!(intra_sql.by_application.len(), 2);

    let aligned_sql =
        assert_application_analytics_parity(&conn, &records, &aligned, "day", "对齐窗 day");
    assert_eq!(
        aligned_sql.summary.total_tokens,
        15 + 100 + 80 + 50 + 200 + 300
    );
    assert_eq!(aligned_sql.summary.session_count, 3, "s1 跨天仍只计一次");

    let hour_none =
        assert_application_analytics_parity(&conn, &records, &none, "hour", "无时间窗 hour");
    assert_eq!(application_trend_tokens(&hour_none, "2026-08-01T08"), 15);
    assert_eq!(application_trend_tokens(&hour_none, "2026-08-01T10"), 100);
    assert_eq!(application_trend_tokens(&hour_none, "2026-08-01T12"), 80);
    assert!(
        hour_none
            .trend
            .iter()
            .all(|point| point.bucket.contains('T')),
        "小时粒度桶必须带时刻，不能塌成 UTC 日"
    );

    let hour_split =
        assert_application_analytics_parity(&conn, &records, &split, "hour", "切分窗 hour");
    assert_eq!(
        application_trend_tokens(&hour_split, "2026-08-01T08"),
        0,
        "09:00 之前应裁掉，且不得并进 10:00 桶"
    );
    assert_eq!(application_trend_tokens(&hour_split, "2026-08-01T10"), 100);
    assert_eq!(application_trend_tokens(&hour_split, "2026-08-01T11"), 200);
    assert_eq!(application_trend_tokens(&hour_split, "2026-08-01T12"), 80);

    conn.execute("UPDATE rollup_state SET ready = 0 WHERE id = 1", [])
        .unwrap();
    let not_ready =
        assert_application_analytics_parity(&conn, &records, &split, "day", "预聚合未就绪 day");
    assert_eq!(not_ready.summary, split_sql.summary);
    assert_eq!(not_ready.by_application, split_sql.by_application);
    assert_eq!(not_ready.trend, split_sql.trend);
    assert_eq!(not_ready.projects, split_sql.projects);
}

fn tier_usage_record(
    session_id: &str,
    model: &str,
    service_tier: &str,
    native_cost: Option<f64>,
) -> UsageRecord {
    let mut record = rec(
        "2026-08-01T00:00:00Z",
        crate::domain::Source::Codex,
        model,
        "p",
        "/proj/a",
        session_id,
        3,
    );
    record.input_tokens = 2;
    record.output_tokens = 1;
    record.service_tier = service_tier.to_string();
    record.native_cost = native_cost;
    record
}

fn rate(input: f64, output: f64) -> crate::domain::ServiceTierRate {
    crate::domain::ServiceTierRate {
        input,
        output,
        ..Default::default()
    }
}

/// 四档按标准基准价，加速溢价只记高于标准的差额，自带整笔另列。
///
/// fast 2×3+1×5=11，相对标准 4 溢价 7。flex 实收 2，四档仍是标准 4，溢价不是负数。
/// ultrafast 没有单价，按标准 4 并标未命中。priority 回退的 fast 是 2×4+1×4=12，溢价 8。
/// 别名沿用目标 fast，实收 11、溢价 7。native 9 不二次乘价。空档位仍是标准 4。
/// 六条非原生记录各贡献标准输入 2、输出 2。四档 24 + 溢价 22 + 原生 9 = 55，
/// 比实收 53 多 2，那是 flex 的标准价 4 减实收 2，不记成负溢价。
#[test]
fn overview_standard_buckets_plus_speed_premium_plus_native_equals_priced_total() {
    use crate::domain::{PriceEntry, PriceOrigin, PriceTable, ServiceTiers};

    let records = vec![
        tier_usage_record("fast", "m", "fast", None),
        tier_usage_record("flex", "m", "flex", None),
        tier_usage_record("ultra", "m", "ultrafast", None),
        tier_usage_record("native", "m", "fast", Some(9.0)),
        tier_usage_record("prio", "prio", "fast", None),
        tier_usage_record("alias", "my-gpt", "fast", None),
        tier_usage_record("std", "m", "", None),
    ];
    let prices = PriceTable {
        prices: vec![
            PriceEntry {
                model: "m".into(),
                provider: Some("p".into()),
                input: 1.0,
                output: 2.0,
                origin: PriceOrigin::User,
                service_tiers: Some(ServiceTiers {
                    fast: Some(rate(3.0, 5.0)),
                    flex: Some(rate(0.5, 1.0)),
                    ..Default::default()
                }),
                ..Default::default()
            },
            PriceEntry {
                model: "prio".into(),
                provider: Some("p".into()),
                input: 1.0,
                output: 2.0,
                origin: PriceOrigin::User,
                service_tiers: Some(ServiceTiers {
                    priority: Some(rate(4.0, 4.0)),
                    fast: Some(crate::domain::ServiceTierRate::default()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            PriceEntry {
                model: "gpt-4o".into(),
                provider: None,
                input: 1.0,
                output: 2.0,
                origin: PriceOrigin::Snapshot,
                service_tiers: Some(ServiceTiers {
                    fast: Some(rate(3.0, 5.0)),
                    ..Default::default()
                }),
                ..Default::default()
            },
            PriceEntry {
                model: "my-gpt".into(),
                provider: Some("p".into()),
                input: 9.0,
                output: 9.0,
                alias_of: Some("gpt-4o".into()),
                origin: PriceOrigin::User,
                service_tiers: Some(ServiceTiers {
                    priority: Some(rate(9.0, 9.0)),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
    };

    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    store::rebuild_rollup(&conn).unwrap();

    let assert_identity = |overview: &crate::domain::OverviewDto, label: &str| {
        assert_eq!(overview.cost, Some(53.0), "{label} cost");
        assert_eq!(overview.speed_premium_usd, 22.0, "{label} premium");
        assert!(overview.speed_tier_unmet, "{label} unmet");
        assert_eq!(overview.cost_breakdown.input, Some(12.0), "{label} input");
        assert_eq!(overview.cost_breakdown.output, Some(12.0), "{label} output");
        assert_eq!(
            overview.cost_breakdown.cache_read,
            Some(0.0),
            "{label} cache"
        );
        assert_eq!(
            overview.cost_breakdown.cache_creation,
            Some(0.0),
            "{label} creation"
        );
        assert_eq!(overview.cost_sources.native, Some(9.0), "{label} native");
        assert_eq!(overview.cost_sources.user, Some(33.0), "{label} user");
        assert_eq!(
            overview.cost_sources.snapshot,
            Some(11.0),
            "{label} snapshot"
        );
        let buckets = overview.cost_breakdown.input.unwrap_or(0.0)
            + overview.cost_breakdown.output.unwrap_or(0.0)
            + overview.cost_breakdown.cache_read.unwrap_or(0.0)
            + overview.cost_breakdown.cache_creation.unwrap_or(0.0);
        let composed =
            buckets + overview.speed_premium_usd + overview.cost_sources.native.unwrap_or(0.0);
        assert!(
            (composed - 55.0).abs() < 1e-9,
            "{label} buckets + premium + native"
        );
        assert!(
            (composed - overview.cost.unwrap() - 2.0).abs() < 1e-9,
            "{label} flex discount"
        );
    };

    let sql = query::overview(&conn, &Filter::default(), &prices).unwrap();
    let mem = aggregate::overview(&records, &Filter::default(), &prices);
    assert_identity(&sql, "rollup");
    assert_identity(&mem, "memory");

    conn.execute("UPDATE rollup_state SET ready = 0 WHERE id = 1", [])
        .unwrap();
    let raw = query::overview(&conn, &Filter::default(), &prices).unwrap();
    assert_identity(&raw, "raw");
}

/// 查询走只读连接（lock_read），切分窗也必须能算出结果。
#[test]
fn application_analytics_runs_on_readonly_connection() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("usage.sqlite");
    let path = path.to_str().unwrap();
    let write = store::open_db(path).unwrap();
    store::insert_records(&write, &diverse_records()).unwrap();
    store::rebuild_rollup(&write).unwrap();
    drop(write);

    let read = store::open_readonly(path).unwrap();
    let filter = Filter {
        from: Some("2026-08-01T09:00:00Z".into()),
        to: Some("2026-08-08T12:00:00Z".into()),
        ..Filter::default()
    };
    let dto = query::application_analytics(&read, &filter, "day").unwrap();
    assert_eq!(dto.summary.session_count, 3);

    let provider_dto =
        query::provider_analytics(&read, &filter, &PriceTable::default(), "day").unwrap();
    assert_eq!(provider_dto.summary.session_count, 3);
    assert!(!provider_dto.by_provider.is_empty());
}

fn session_window_records() -> Vec<UsageRecord> {
    let mut records = overview_window_records();
    // 跨 UTC 日且标签变化：中间一条空标签不得盖住更早的值，次日非空应胜出。
    let mut early = rec(
        "2026-08-01T10:30:00Z",
        Source::Codex,
        "old-model",
        "official",
        "/old-proj",
        "s-span",
        10,
    );
    early.source_file = "/old-span.jsonl".into();
    let mut blank = rec(
        "2026-08-01T12:00:00Z",
        Source::Codex,
        "",
        "official",
        "",
        "s-span",
        5,
    );
    blank.source_file = String::new();
    let mut late = rec(
        "2026-08-02T10:00:00Z",
        Source::Codex,
        "new-model",
        "official",
        "/new-proj",
        "s-span",
        20,
    );
    late.source_file = "/new-span.jsonl".into();
    records.push(early);
    records.push(blank);
    records.push(late);
    records
}

fn find_session<'a>(
    rows: &'a [crate::domain::SessionRow],
    source: &str,
    session_id: &str,
) -> &'a crate::domain::SessionRow {
    rows.iter()
        .find(|row| row.source == source && row.session_id == session_id)
        .unwrap_or_else(|| panic!("缺少会话 {source}/{session_id}"))
}

fn assert_session_row_eq(
    sql: &crate::domain::SessionRow,
    mem: &crate::domain::SessionRow,
    label: &str,
) {
    assert_eq!(sql.source, mem.source, "{label} source");
    assert_eq!(sql.session_id, mem.session_id, "{label} session_id");
    assert_eq!(sql.total_tokens, mem.total_tokens, "{label} total_tokens");
    assert_eq!(sql.started_at, mem.started_at, "{label} started_at");
    assert_eq!(sql.ended_at, mem.ended_at, "{label} ended_at");
    assert_eq!(sql.project, mem.project, "{label} project");
    assert_eq!(sql.model, mem.model, "{label} model");
    assert_eq!(sql.source_file, mem.source_file, "{label} source_file");
    assert_eq!(sql.unpriced, mem.unpriced, "{label} unpriced");
    assert_opt_f64_eq(sql.cost, mem.cost);
}

fn assert_top_sessions_parity(
    conn: &rusqlite::Connection,
    records: &[UsageRecord],
    prices: &PriceTable,
    filter: &Filter,
    label: &str,
) -> Vec<crate::domain::SessionRow> {
    let sql = query::top_sessions(conn, filter, prices, 20).unwrap();
    let mem = aggregate::top_sessions(records, filter, prices, 20);
    assert_eq!(sql.len(), mem.len(), "{label} 行数");
    for (s, m) in sql.iter().zip(mem.iter()) {
        assert_session_row_eq(s, m, &format!("{label} {}/{}", s.source, s.session_id));
    }
    sql
}

fn assert_sessions_page_parity(
    conn: &rusqlite::Connection,
    records: &[UsageRecord],
    prices: &PriceTable,
    filter: &Filter,
    label: &str,
) -> crate::domain::SessionPage {
    let page = query::sessions_page(
        conn,
        prices,
        &SessionQuery {
            filter: filter.clone(),
            include_cost: Some(true),
            page: Some(1),
            page_size: Some(20),
            ..Default::default()
        },
    )
    .unwrap();
    let mem = aggregate::top_sessions(records, filter, prices, 20);
    assert_eq!(page.total as usize, mem.len(), "{label} total");
    assert_eq!(page.rows.len(), mem.len(), "{label} 行数");
    assert_eq!(
        page.total_tokens,
        mem.iter().map(|row| row.total_tokens).sum::<i64>(),
        "{label} total_tokens"
    );
    let expected_last = mem.iter().map(|row| row.ended_at.as_str()).max();
    assert_eq!(
        page.last_ended.as_deref(),
        expected_last,
        "{label} last_ended"
    );
    for (s, m) in page.rows.iter().zip(mem.iter()) {
        assert_session_row_eq(s, m, &format!("{label} {}/{}", s.source, s.session_id));
    }
    page
}

/// 四种时间窗 + 跨 partial 边界会话 + 混合原生费用：Top 会话 / 会话列表与内存聚合逐字段一致。
#[test]
fn top_sessions_and_sessions_page_match_memory_across_rollup_window_shapes() {
    let conn = store::open_memory().unwrap();
    let records = session_window_records();
    store::insert_records(&conn, &records).unwrap();
    store::backfill_rollup(&conn).unwrap();
    let prices = diverse_prices();

    let none = Filter::default();
    let aligned = Filter {
        from: Some("2026-08-01T00:00:00Z".into()),
        to: Some("2026-08-09T00:00:00Z".into()),
        ..Filter::default()
    };
    let split = Filter {
        from: Some("2026-08-01T09:00:00Z".into()),
        to: Some("2026-08-08T12:00:00Z".into()),
        ..Filter::default()
    };
    let intra_day = Filter {
        from: Some("2026-08-01T09:00:00Z".into()),
        to: Some("2026-08-01T11:30:00Z".into()),
        ..Filter::default()
    };
    let head_empty = Filter {
        from: Some("2026-08-01T00:00:00Z".into()),
        to: Some("2026-08-08T12:00:00Z".into()),
        ..Filter::default()
    };
    let windows = [
        (&none, "无时间窗"),
        (&aligned, "对齐窗"),
        (&split, "两端 partial 切分窗"),
        (&intra_day, "单日内窗"),
        (&head_empty, "单端 partial 为空"),
    ];

    for (filter, label) in windows {
        assert_top_sessions_parity(&conn, &records, &prices, filter, label);
        assert_sessions_page_parity(&conn, &records, &prices, filter, label);
    }

    let split_top =
        assert_top_sessions_parity(&conn, &records, &prices, &split, "切分窗 top_sessions");
    assert_eq!(
        split_top.len(),
        4,
        "跨 partial 边界的会话必须合并，不得拆成两行"
    );
    let s1 = find_session(&split_top, "codex", "s1");
    assert_eq!(s1.total_tokens, 100 + 80 + 50);
    assert_eq!(s1.started_at, "2026-08-01T10:00:00Z");
    assert_eq!(s1.ended_at, "2026-08-02T10:00:00Z");
    assert_eq!(s1.project, "/proj/a");
    assert_eq!(s1.model, "gpt-5.1-codex");
    assert_eq!(s1.source_file, "/s1.jsonl");
    assert!(!s1.unpriced, "同会话同日混原生费用后整行仍应按价");
    // priced(0.1085) + 同日 native(0.4) + 次日 native(1.5)
    assert_opt_f64_eq(s1.cost, Some(2.0085));

    let span = find_session(&split_top, "codex", "s-span");
    assert_eq!(span.total_tokens, 35);
    assert_eq!(span.started_at, "2026-08-01T10:30:00Z");
    assert_eq!(span.ended_at, "2026-08-02T10:00:00Z");
    assert_eq!(span.project, "/new-proj");
    assert_eq!(span.model, "new-model");
    assert_eq!(span.source_file, "/new-span.jsonl");

    let aligned_top =
        assert_top_sessions_parity(&conn, &records, &prices, &aligned, "对齐窗 top_sessions");
    let aligned_s1 = find_session(&aligned_top, "codex", "s1");
    assert_eq!(aligned_s1.total_tokens, 230);
    assert!(!aligned_s1.unpriced);
    // 08-01 整天走预聚合：同日 priced + native 按 has_native 拆成两行，外层仍须并回。
    assert_opt_f64_eq(aligned_s1.cost, Some(2.0085));

    let split_page =
        assert_sessions_page_parity(&conn, &records, &prices, &split, "切分窗 sessions_page");
    assert_eq!(split_page.total, 4);
    assert_eq!(split_page.total_tokens, 300 + 230 + 200 + 35);
    assert_eq!(
        find_session(&split_page.rows, "codex", "s1").total_tokens,
        230
    );
    assert_eq!(
        find_session(&split_page.rows, "codex", "s-span").project,
        "/new-proj"
    );

    let by_session = query::sessions_page(
        &conn,
        &prices,
        &SessionQuery {
            filter: split.clone(),
            sort_by: Some("session".into()),
            sort_dir: Some("asc".into()),
            include_cost: Some(true),
            page: Some(1),
            page_size: Some(20),
            ..Default::default()
        },
    )
    .unwrap();
    let ids: Vec<&str> = by_session
        .rows
        .iter()
        .map(|row| row.session_id.as_str())
        .collect();
    assert_eq!(
        ids,
        ["s-span", "s1", "s2", "s3"],
        "排序必须作用在跨边界合并后的行上"
    );
    assert_eq!(by_session.total, 4);

    let by_latest = query::sessions_page(
        &conn,
        &prices,
        &SessionQuery {
            filter: split.clone(),
            search: Some("new-proj".into()),
            include_cost: Some(true),
            page: Some(1),
            page_size: Some(20),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(by_latest.total, 1, "搜索应对合并后的最晚项目");
    assert_eq!(by_latest.rows[0].session_id, "s-span");
    assert_eq!(by_latest.rows[0].project, "/new-proj");

    let by_stale = query::sessions_page(
        &conn,
        &prices,
        &SessionQuery {
            filter: split.clone(),
            search: Some("old-proj".into()),
            include_cost: Some(true),
            page: Some(1),
            page_size: Some(20),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        by_stale.total, 0,
        "已被更晚非空项目盖住的旧标签不得再命中搜索"
    );

    let page1 = query::sessions_page(
        &conn,
        &prices,
        &SessionQuery {
            filter: split.clone(),
            include_cost: Some(true),
            page: Some(1),
            page_size: Some(2),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(page1.total, 4);
    assert_eq!(page1.total_tokens, 300 + 230 + 200 + 35);
    assert_eq!(page1.rows.len(), 2);
    assert_eq!(page1.rows[0].session_id, "s3");
    assert_eq!(page1.rows[1].session_id, "s1");

    let intra_top = assert_top_sessions_parity(
        &conn,
        &records,
        &prices,
        &intra_day,
        "单日内窗 top_sessions",
    );
    assert_eq!(intra_top.len(), 3);
    let intra_span = find_session(&intra_top, "codex", "s-span");
    assert_eq!(intra_span.total_tokens, 10);
    assert_eq!(intra_span.project, "/old-proj");
    assert_eq!(intra_span.model, "old-model");
    assert_eq!(intra_span.source_file, "/old-span.jsonl");
    let intra_s1 = find_session(&intra_top, "codex", "s1");
    assert_eq!(
        intra_s1.total_tokens, 100,
        "12:00 的 native 行应被单日窗裁掉"
    );

    conn.execute("UPDATE rollup_state SET ready = 0 WHERE id = 1", [])
        .unwrap();
    let not_ready_top = assert_top_sessions_parity(
        &conn,
        &records,
        &prices,
        &split,
        "预聚合未就绪 top_sessions",
    );
    assert_eq!(not_ready_top.len(), split_top.len());
    assert_eq!(
        find_session(&not_ready_top, "codex", "s1").total_tokens,
        find_session(&split_top, "codex", "s1").total_tokens
    );
    let not_ready_page = assert_sessions_page_parity(
        &conn,
        &records,
        &prices,
        &split,
        "预聚合未就绪 sessions_page",
    );
    assert_eq!(not_ready_page.total, split_page.total);
    assert_eq!(not_ready_page.total_tokens, split_page.total_tokens);
}

#[test]
fn cache_savings_parity_covers_higher_equal_lower_rates_and_ignores_unpriced() {
    use crate::domain::{PriceEntry, PriceOrigin, PriceTable, Source};

    let conn = store::open_memory().unwrap();
    let mut r_higher = rec(
        "2026-08-02T10:00:00Z",
        Source::Claude,
        "m-higher",
        "anthropic",
        "/proj/a",
        "cs-1",
        200,
    );
    r_higher.input_tokens = 100;
    r_higher.cache_read_tokens = 100; // savings: 100 * (0.003 - 0.0003) = 0.27

    let mut r_native = rec(
        "2026-08-03T10:00:00Z",
        Source::Claude,
        "m-higher",
        "anthropic",
        "/proj/a",
        "cs-2",
        100,
    );
    r_native.input_tokens = 50;
    r_native.cache_read_tokens = 50; // savings: 50 * 0.0027 = 0.135
    r_native.native_cost = Some(0.5);

    let mut r_equal = rec(
        "2026-08-03T12:00:00Z",
        Source::Codex,
        "m-equal",
        "openai",
        "/proj/a",
        "cs-3",
        100,
    );
    r_equal.input_tokens = 20;
    r_equal.cache_read_tokens = 80; // savings: 0.0

    let mut r_lower = rec(
        "2026-08-04T10:00:00Z",
        Source::Codex,
        "m-lower",
        "openai",
        "/proj/b",
        "cs-4",
        100,
    );
    r_lower.input_tokens = 20;
    r_lower.cache_read_tokens = 80; // cache_read > input => clamped 0.0

    let mut r_unpriced = rec(
        "2026-08-05T10:00:00Z",
        Source::Gemini,
        "m-unpriced",
        "google",
        "/proj/b",
        "cs-5",
        500,
    );
    r_unpriced.input_tokens = 100;
    r_unpriced.cache_read_tokens = 400; // unpriced => ignored (None)

    let records = vec![r_higher, r_native, r_equal, r_lower, r_unpriced];
    store::insert_records(&conn, &records).unwrap();
    store::backfill_rollup(&conn).unwrap();

    let prices = PriceTable {
        prices: vec![
            PriceEntry {
                model: "m-higher".into(),
                provider: None,
                input: 0.003,
                output: 0.015,
                cache_read: 0.0003,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
            PriceEntry {
                model: "m-equal".into(),
                provider: None,
                input: 0.002,
                output: 0.008,
                cache_read: 0.002,
                origin: PriceOrigin::User,
                ..Default::default()
            },
            PriceEntry {
                model: "m-lower".into(),
                provider: None,
                input: 0.001,
                output: 0.004,
                cache_read: 0.0015,
                origin: PriceOrigin::User,
                ..Default::default()
            },
        ],
    };

    for ready in [1, 0] {
        conn.execute("UPDATE rollup_state SET ready = ?1 WHERE id = 1", [ready])
            .unwrap();
        let filter = Filter {
            from: Some("2026-08-02T09:00:00Z".into()),
            to: Some("2026-08-05T18:00:00Z".into()),
            ..Filter::default()
        };
        let sql_ov = query::overview(&conn, &filter, &prices).unwrap();
        let mem_ov = aggregate::overview(&records, &filter, &prices);
        assert_opt_f64_eq(sql_ov.cache_savings_usd, Some(0.405));
        assert_opt_f64_eq(sql_ov.cache_savings_usd, mem_ov.cache_savings_usd);

        let sql_tr = query::trend(&conn, &filter, &prices, "day").unwrap();
        let mem_tr = aggregate::trend(&records, &filter, &prices, "day");
        for (s, m) in sql_tr.iter().zip(mem_tr.iter()) {
            assert_opt_f64_eq(s.cache_savings_usd, m.cache_savings_usd);
        }
        let aug5 = sql_tr.iter().find(|p| p.bucket == "2026-08-05").unwrap();
        assert_eq!(aug5.cache_savings_usd, None, "纯未定价日应为 None");

        let sql_models = query::breakdown(&conn, &filter, &prices, "model").unwrap();
        let mem_models = aggregate::by_name(&records, &filter, &prices, |r| r.model.clone());
        for (s, m) in sql_models.iter().zip(mem_models.iter()) {
            assert_opt_f64_eq(s.cache_savings_usd, m.cache_savings_usd);
        }
        let equal_row = sql_models.iter().find(|r| r.name == "m-equal").unwrap();
        assert_eq!(equal_row.cache_savings_usd, Some(0.0));
        let lower_row = sql_models.iter().find(|r| r.name == "m-lower").unwrap();
        assert_eq!(lower_row.cache_savings_usd, Some(0.0));
        let unpriced_row = sql_models.iter().find(|r| r.name == "m-unpriced").unwrap();
        assert_eq!(unpriced_row.cache_savings_usd, None);

        let sql_aa =
            query::application_analytics_with_prices(&conn, &filter, &prices, "day").unwrap();
        let mem_aa =
            aggregate::application_analytics_with_prices(&records, &filter, &prices, "day");
        assert_opt_f64_eq(sql_aa.summary.cache_savings_usd, Some(0.405));
        assert_opt_f64_eq(
            sql_aa.summary.cache_savings_usd,
            mem_aa.summary.cache_savings_usd,
        );
        for (s, m) in sql_aa
            .by_application
            .iter()
            .zip(mem_aa.by_application.iter())
        {
            assert_opt_f64_eq(s.metrics.cache_savings_usd, m.metrics.cache_savings_usd);
        }

        let sql_pa = query::provider_analytics(&conn, &filter, &prices, "day").unwrap();
        assert_opt_f64_eq(sql_pa.summary.cache_savings_usd, mem_ov.cache_savings_usd);
        let mem_providers = aggregate::by_name(&records, &filter, &prices, |r| r.provider.clone());
        for prov_row in &sql_pa.by_provider {
            let mem_prov = mem_providers
                .iter()
                .find(|m| m.name == prov_row.display_name)
                .unwrap();
            assert_opt_f64_eq(prov_row.cache_savings_usd, mem_prov.cache_savings_usd);

            let prov_filter = Filter {
                providers: vec![prov_row.provider.clone()],
                ..filter.clone()
            };
            let mem_top_models =
                aggregate::by_name(&records, &prov_filter, &prices, |r| r.model.clone());
            for (s_model, m_model) in prov_row.top_models.iter().zip(mem_top_models.iter()) {
                assert_opt_f64_eq(s_model.cache_savings_usd, m_model.cache_savings_usd);
            }
        }
        let google = sql_pa
            .by_provider
            .iter()
            .find(|r| r.provider == "google")
            .unwrap();
        assert_eq!(google.cache_savings_usd, None);

        assert_eq!(sql_pa.trend.len(), sql_tr.len());
        for (pa_pt, tr_pt) in sql_pa.trend.iter().zip(sql_tr.iter()) {
            assert_eq!(pa_pt.bucket, tr_pt.bucket);
            assert_opt_f64_eq(pa_pt.total_cache_savings_usd, tr_pt.cache_savings_usd);
        }

        let sql_mt = query::model_trend(&conn, &filter, &prices, "day").unwrap();
        assert_eq!(sql_mt.len(), sql_tr.len());
        for (mt_pt, tr_pt) in sql_mt.iter().zip(sql_tr.iter()) {
            assert_eq!(mt_pt.bucket, tr_pt.bucket);
            assert_eq!(mt_pt.total_tokens, tr_pt.total_tokens);
            assert_opt_f64_eq(mt_pt.cost, tr_pt.cost);
            assert_opt_f64_eq(mt_pt.cache_savings_usd, tr_pt.cache_savings_usd);
            assert!(mt_pt.model_count >= 1);
        }
    }
}

#[test]
fn model_latency_benchmarks_match_in_memory_quantiles_and_skip_missing_samples() {
    use crate::domain::Source;

    let conn = store::open_memory().unwrap();
    let make = |idx: usize,
                model: &str,
                output_tokens: i64,
                ttft_ms: Option<i64>,
                decode_ms: Option<i64>| {
        let mut r = rec(
            &format!("2026-08-06T10:{idx:02}:00Z"),
            Source::Dsh,
            model,
            "official",
            "/proj",
            &format!("lat-{idx}"),
            output_tokens + 50,
        );
        r.input_tokens = 50;
        r.output_tokens = output_tokens;
        r.ttft_ms = ttft_ms;
        r.decode_ms = decode_ms;
        r
    };

    // fast-model：5 条有效样本 + 1 条缺失样本（不得当 0 计入！）
    // ttft 样本: [100, 200, 300, 400, 1000] -> mean=400, median=300, p95=400 + 0.8*(1000-400)=880
    // tps 样本:  [100, 150, 200, 250, 500]  -> mean=240, median=200, p95=250 + 0.8*(500-250)=450
    let mut records = vec![
        make(1, "fast-model", 100, Some(100), Some(1000)),
        make(2, "fast-model", 150, Some(200), Some(1000)),
        make(3, "fast-model", 200, Some(300), Some(1000)),
        make(4, "fast-model", 250, Some(400), Some(1000)),
        make(5, "fast-model", 500, Some(1000), Some(1000)),
        make(6, "fast-model", 300, None, None),
        // guardrail-model：只有有效首字（500ms），输出太短（50 < 100）无有效速度样本
        make(7, "guardrail-model", 50, Some(500), Some(1000)),
        // silent-model：全无耗时样本 -> sample_count=0, 全 None
        make(8, "silent-model", 400, None, None),
        // 单样本必须返回原速度，不取桶心。200 token / 1600ms = 125 tok/s。
        make(9, "exact-model", 200, Some(100), Some(1_600)),
    ];
    let mut whole_turn = rec(
        "2026-08-06T10:10:00Z",
        Source::Gemini,
        "whole-turn-model",
        "google",
        "/proj",
        "lat-whole",
        550,
    );
    whole_turn.output_tokens = 500;
    whole_turn.decode_ms = Some(2_000);
    records.push(whole_turn);
    store::insert_records(&conn, &records).unwrap();
    store::backfill_rollup(&conn).unwrap();

    let sql = query::model_latency_benchmarks(&conn, &Filter::default()).unwrap();
    let mem = aggregate::model_latency_benchmarks(&records, &Filter::default());
    assert_eq!(sql, mem);

    let fast = sql.iter().find(|row| row.model == "fast-model").unwrap();
    assert_eq!(fast.ttft_ms.sample_count, 5);
    assert_opt_f64_eq(fast.ttft_ms.mean, Some(400.0));
    assert_opt_f64_eq(fast.ttft_ms.median, Some(300.0));
    assert_opt_f64_eq(fast.ttft_ms.p95, Some(880.0));
    assert_eq!(fast.tokens_per_second.sample_count, 5);
    assert_opt_f64_eq(fast.tokens_per_second.mean, Some(240.0));
    assert_opt_f64_eq(fast.tokens_per_second.p95, Some(450.0));
    let median = fast
        .tokens_per_second
        .median
        .expect("fast-model pooled median");
    assert!(
        (median - 200.0).abs() / 200.0 <= 0.01,
        "pooled median {median} is outside ±1% of 200"
    );
    assert_eq!(fast.tokens_per_second.median, fast.speed_hist.median());
    assert_eq!(fast.speed_absent_reason, None);

    let guard = sql
        .iter()
        .find(|row| row.model == "guardrail-model")
        .unwrap();
    assert_eq!(guard.ttft_ms.sample_count, 1);
    assert_opt_f64_eq(guard.ttft_ms.median, Some(500.0));
    assert_eq!(guard.tokens_per_second.sample_count, 0);
    assert_eq!(guard.tokens_per_second.median, None);
    assert_eq!(guard.tokens_per_second.p95, None);
    assert_eq!(guard.tokens_per_second.mean, None);
    assert_eq!(
        guard.speed_absent_reason,
        Some(crate::domain::SpeedAbsentReason::OutputBelowMin)
    );

    let silent = sql.iter().find(|row| row.model == "silent-model").unwrap();
    assert_eq!(silent.ttft_ms.sample_count, 0);
    assert_eq!(silent.ttft_ms.mean, None);
    assert_eq!(silent.ttft_ms.median, None);
    assert_eq!(silent.ttft_ms.p95, None);
    assert_eq!(silent.tokens_per_second.sample_count, 0);
    assert_eq!(silent.tokens_per_second.mean, None);
    assert_eq!(
        silent.speed_absent_reason,
        Some(crate::domain::SpeedAbsentReason::MissingStreamAnchors)
    );

    let exact = sql.iter().find(|row| row.model == "exact-model").unwrap();
    assert_eq!(exact.tokens_per_second.sample_count, 1);
    assert_opt_f64_eq(exact.tokens_per_second.median, Some(125.0));
    assert_eq!(exact.speed_hist.median(), Some(125.0));

    let whole_turn = sql
        .iter()
        .find(|row| row.model == "whole-turn-model")
        .unwrap();
    assert_eq!(whole_turn.tokens_per_second.sample_count, 0);
    assert_eq!(whole_turn.tokens_per_second.median, None);
    assert_eq!(
        whole_turn.speed_absent_reason,
        Some(crate::domain::SpeedAbsentReason::SourceWithoutFirstTokenAnchor)
    );
}

/// 已定价 Token 只计有费用的行。同一模型里官方 8 token × $0.50 = $4，中转 4 token 无单价。
/// 来源摘要不含 Cursor 账号：已知模型 8 × $0.25 = $2，未知模型 2 token 不计入。
#[test]
fn priced_tokens_ignore_unpriced_rows_and_source_summary_excludes_cursor() {
    use crate::domain::CursorUsageEvent;

    let mut native = rec(
        "2026-08-16T11:00:00Z",
        Source::Pi,
        "native-model",
        "",
        "/proj/b",
        "s-native",
        2,
    );
    native.native_cost = Some(1.5);
    let records = vec![
        rec(
            "2026-08-16T09:00:00Z",
            Source::Claude,
            "mix",
            "official",
            "/proj/a",
            "s-priced",
            8,
        ),
        rec(
            "2026-08-16T10:00:00Z",
            Source::Codex,
            "mix",
            "relay",
            "/proj/a",
            "s-open",
            4,
        ),
        native,
    ];
    let prices = PriceTable {
        prices: vec![
            PriceEntry {
                model: "mix".into(),
                provider: Some("official".into()),
                input: 0.5,
                origin: PriceOrigin::User,
                ..Default::default()
            },
            PriceEntry {
                model: "cursor-known".into(),
                provider: None,
                input: 0.25,
                origin: PriceOrigin::User,
                ..Default::default()
            },
        ],
    };
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    store::rebuild_rollup(&conn).unwrap();
    store::upsert_cursor_account_events(
        &conn,
        &[
            CursorUsageEvent {
                occurred_at: "2026-08-16T12:00:00Z".into(),
                model: "cursor-known".into(),
                input_tokens: 8,
                output_tokens: 0,
                cache_read_tokens: 0,
                cache_creation_tokens: 0,
                is_headless: false,
            },
            CursorUsageEvent {
                occurred_at: "2026-08-16T12:30:00Z".into(),
                model: "cursor-unknown".into(),
                input_tokens: 2,
                output_tokens: 0,
                cache_read_tokens: 0,
                cache_creation_tokens: 0,
                is_headless: false,
            },
        ],
    )
    .unwrap();

    for ready in [1_i64, 0] {
        conn.execute("UPDATE rollup_state SET ready = ?1 WHERE id = 1", [ready])
            .unwrap();
        let label = if ready == 1 { "rollup" } else { "raw" };
        assert_priced_token_split(&conn, &records, &prices, label);
    }
}

fn assert_priced_token_split(
    conn: &rusqlite::Connection,
    records: &[UsageRecord],
    prices: &PriceTable,
    label: &str,
) {
    let filter = Filter::default();
    let sql_models = query::breakdown(conn, &filter, prices, "model").unwrap();
    let mem_models = aggregate::by_name(records, &filter, prices, |record| record.model.clone());
    assert_named_priced(
        &sql_models,
        &mem_models,
        priced("mix", 12, 8, Some(4.0), true),
        label,
    );
    assert_named_priced(
        &sql_models,
        &mem_models,
        priced("native-model", 2, 2, Some(1.5), false),
        label,
    );
    assert!(sql_models.iter().all(|row| row.name != "cursor-known"));

    let sql_sources = query::breakdown(conn, &filter, prices, "source").unwrap();
    let mem_sources = aggregate::by_name(records, &filter, prices, |record| {
        record.source.as_str().to_string()
    });
    assert_named_priced(
        &sql_sources,
        &mem_sources,
        priced("claude", 8, 8, Some(4.0), false),
        label,
    );
    assert_named_priced(
        &sql_sources,
        &mem_sources,
        priced("codex", 4, 0, None, true),
        label,
    );
    assert_named_priced(
        &sql_sources,
        &mem_sources,
        priced("pi", 2, 2, Some(1.5), false),
        label,
    );

    let events = crate::cursor_account::events_for_application_analytics(conn, &filter).unwrap();
    let sql_projects = query::breakdown(conn, &filter, prices, "project").unwrap();
    let mem_projects = crate::cursor_overlay::attach_cursor_project_breakdown(
        aggregate::by_name(records, &filter, prices, |record| {
            crate::canonical_project::canonical_project(&record.project)
        }),
        &events,
        prices,
        crate::domain::TokenDisplayBasis::WithCache,
    );
    assert_named_priced(
        &sql_projects,
        &mem_projects,
        priced("Cursor", 10, 8, Some(2.0), true),
        label,
    );

    let sql_apps = query::application_analytics_with_prices(conn, &filter, prices, "day").unwrap();
    let mem_apps = crate::cursor_overlay::attach_cursor_application(
        aggregate::application_analytics_with_prices(records, &filter, prices, "day"),
        &events,
        prices,
        "day",
        crate::domain::TokenDisplayBasis::WithCache,
    );
    assert_eq!(
        sql_apps.summary.total_tokens, 14,
        "{label} summary tokens exclude cursor"
    );
    assert_eq!(sql_apps.summary.priced_tokens, 10, "{label} summary priced");
    assert_opt_f64_eq(sql_apps.summary.cost, Some(5.5));
    assert!(sql_apps.summary.unpriced, "{label} summary unpriced");
    assert_eq!(sql_apps.summary, mem_apps.summary, "{label} summary parity");

    let sql_cursor = sql_apps
        .by_application
        .iter()
        .find(|row| row.source == "cursor")
        .expect("cursor row");
    let mem_cursor = mem_apps
        .by_application
        .iter()
        .find(|row| row.source == "cursor")
        .expect("cursor row");
    assert_eq!(sql_cursor.metrics.total_tokens, 10, "{label} cursor tokens");
    assert_eq!(sql_cursor.metrics.priced_tokens, 8, "{label} cursor priced");
    assert_opt_f64_eq(sql_cursor.metrics.cost, Some(2.0));
    assert!(sql_cursor.metrics.unpriced, "{label} cursor unpriced");
    assert_eq!(
        sql_cursor.metrics, mem_cursor.metrics,
        "{label} cursor parity"
    );
    let sql_claude = sql_apps
        .by_application
        .iter()
        .find(|row| row.source == "claude")
        .expect("claude row");
    assert_eq!(sql_claude.metrics.priced_tokens, 8);
    assert_opt_f64_eq(sql_claude.metrics.cost, Some(4.0));
    assert!(!sql_claude.metrics.unpriced);
    assert_eq!(
        sql_apps.by_application, mem_apps.by_application,
        "{label} application parity"
    );
}

struct NamedPriced {
    name: &'static str,
    total_tokens: i64,
    priced_tokens: i64,
    cost: Option<f64>,
    unpriced: bool,
}

fn priced(
    name: &'static str,
    total_tokens: i64,
    priced_tokens: i64,
    cost: Option<f64>,
    unpriced: bool,
) -> NamedPriced {
    NamedPriced {
        name,
        total_tokens,
        priced_tokens,
        cost,
        unpriced,
    }
}

fn assert_named_priced(
    sql_rows: &[crate::domain::NamedAmount],
    mem_rows: &[crate::domain::NamedAmount],
    expect: NamedPriced,
    label: &str,
) {
    let NamedPriced {
        name,
        total_tokens,
        priced_tokens,
        cost,
        unpriced,
    } = expect;
    let sql = sql_rows.iter().find(|row| row.name == name).expect(name);
    let mem = mem_rows.iter().find(|row| row.name == name).expect(name);
    assert_eq!(sql.total_tokens, total_tokens, "{label} {name} total");
    assert_eq!(sql.priced_tokens, priced_tokens, "{label} {name} priced");
    assert_opt_f64_eq(sql.cost, cost);
    assert_eq!(sql.unpriced, unpriced, "{label} {name} unpriced");
    assert_eq!(
        sql.priced_tokens, mem.priced_tokens,
        "{label} {name} parity"
    );
    assert_eq!(sql.cost, mem.cost, "{label} {name} cost parity");
    assert_eq!(sql.unpriced, mem.unpriced, "{label} {name} flag parity");
}

/// 报告时序新增查询（local_day_activity / weekday_hour_matrix / late_night_summary）在边界场景下
/// 与内存预言机完全一致，覆盖跨午夜会话（起点落在筛选窗前）、05:00 边界、同日多来源并列与预聚合未就绪。
#[test]
fn report_temporal_queries_match_memory_across_edge_cases() {
    let day = |y: i32, m: u32, d: u32| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap();
    let records = vec![
        // 8/09 23:40（在 8/10–8/16 筛选窗之前）：s-grind 跨午夜延续到 8/10 02:35
        rec(
            &local_time_iso(day(2026, 8, 9), 23, 40, 0),
            Source::Claude,
            "claude-sonnet-5",
            "anthropic",
            "/work/alpha",
            "s-grind",
            200,
        ),
        rec(
            &local_time_iso(day(2026, 8, 10), 2, 35, 12),
            Source::Claude,
            "claude-sonnet-5",
            "anthropic",
            "/work/alpha",
            "s-grind",
            300,
        ),
        // 同日 8/10 白天另一来源同 token：验证按来源字典序稳定平局（claude < codex）与跨来源会话计数
        rec(
            &local_time_iso(day(2026, 8, 10), 14, 0, 0),
            Source::Codex,
            "gpt-5",
            "official",
            "/work/alpha",
            "s-grind",
            300,
        ),
        // 8/11 04:20：全新会话，没有前一日活动 -> early_inspiration；且 04:20 > 02:35 成为最晚时刻
        rec(
            &local_time_iso(day(2026, 8, 11), 4, 20, 5),
            Source::Codex,
            "gpt-5",
            "official",
            "/work/beta",
            "s-early",
            150,
        ),
        // 8/12 05:00：恰好 05:00 属于新逻辑日，严禁进入 late_night_summary，但进入 weekday_hour_matrix[w][5]
        rec(
            &local_time_iso(day(2026, 8, 12), 5, 0, 0),
            Source::Gemini,
            "gemini-2.5",
            "google",
            "/work/gamma",
            "s-five",
            500,
        ),
        // 8/15 周六下午：用于验证周末行（index 5）
        rec(
            &local_time_iso(day(2026, 8, 15), 16, 15, 0),
            Source::Pi,
            "gpt-5",
            "subapi",
            "/work/gamma",
            "s-sat",
            400,
        ),
    ];

    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    store::backfill_rollup(&conn).unwrap();

    let week_from = crate::work_timeline::local_midnight_utc(day(2026, 8, 10));
    let week_to = crate::work_timeline::local_midnight_utc(day(2026, 8, 17))
        - chrono::Duration::milliseconds(1);
    let week_filter = Filter {
        from: Some(crate::work_timeline::rfc3339_millis(week_from)),
        to: Some(crate::work_timeline::rfc3339_millis(week_to)),
        ..Filter::default()
    };
    let only_mon_filter = Filter {
        from: Some(crate::work_timeline::rfc3339_millis(week_from)),
        to: Some(crate::work_timeline::rfc3339_millis(
            crate::work_timeline::local_midnight_utc(day(2026, 8, 11))
                - chrono::Duration::milliseconds(1),
        )),
        ..Filter::default()
    };
    let no_late_night_filter = Filter {
        from: Some(crate::work_timeline::rfc3339_millis(
            crate::work_timeline::local_midnight_utc(day(2026, 8, 12)),
        )),
        to: Some(crate::work_timeline::rfc3339_millis(week_to)),
        ..Filter::default()
    };

    for (filter, label) in [
        (&week_filter, "整周"),
        (&only_mon_filter, "仅周一（跨午夜会话）"),
        (&no_late_night_filter, "仅05:00及之后（无深夜）"),
    ] {
        let sql_act = query::local_day_activity(&conn, filter).unwrap();
        let mem_act = aggregate::local_day_activity(&records, filter);
        assert_eq!(sql_act, mem_act, "{label} local_day_activity");

        let sql_mat = query::weekday_hour_matrix(&conn, filter).unwrap();
        let mem_mat = aggregate::weekday_hour_matrix(&records, filter);
        assert_eq!(sql_mat, mem_mat, "{label} weekday_hour_matrix");

        let sql_ln = query::late_night_summary(&conn, filter).unwrap();
        let mem_ln = aggregate::late_night_summary(&records, filter);
        assert_eq!(sql_ln, mem_ln, "{label} late_night_summary");
        assert_eq!(
            query::golden_moment_summary(&conn, filter).unwrap(),
            aggregate::golden_moment_summary(&records, filter),
            "{label} golden_moment_summary"
        );
        assert_eq!(
            query::marathon_session_summary(&conn, filter).unwrap(),
            aggregate::marathon_session_summary(&records, filter),
            "{label} marathon_session_summary"
        );
    }

    // 显式核对关键语义：
    // 1. 仅周一筛选窗也能识别前一日 23:40 发起的跨午夜会话
    let mon_ln = query::late_night_summary(&conn, &only_mon_filter)
        .unwrap()
        .expect("周一 02:35 应命中");
    assert_eq!(mon_ln.latest_calendar_date, "2026-08-10");
    assert_eq!(mon_ln.latest_logical_date, "2026-08-09");
    assert_eq!((mon_ln.latest_hour, mon_ln.latest_minute), (2, 35));
    assert!(mon_ln.latest_session_crossed_midnight);
    assert_eq!(mon_ln.late_night_days, 1);
    assert_eq!(mon_ln.late_night_tokens, 300);

    // 2. 整周最晚是 8/11 04:20（early_inspiration），熬夜 2 天，05:00 记录不计入
    let week_ln = query::late_night_summary(&conn, &week_filter)
        .unwrap()
        .expect("整周应有深夜记录");
    assert_eq!(week_ln.latest_calendar_date, "2026-08-11");
    assert_eq!(week_ln.latest_logical_date, "2026-08-10");
    assert_eq!((week_ln.latest_hour, week_ln.latest_minute), (4, 20));
    assert!(!week_ln.latest_session_crossed_midnight);
    assert_eq!(week_ln.late_night_days, 2);
    assert_eq!(week_ln.late_night_tokens, 450);

    // 3. 8/12 05:00 及之后无 00:00–04:59 记录 -> None
    assert!(query::late_night_summary(&conn, &no_late_night_filter)
        .unwrap()
        .is_none());

    // 4. 8/10 同 session_id 分属 claude 与 codex -> 计 2 场会话，并列 300 token 时按字典序取 claude
    let week_act = query::local_day_activity(&conn, &week_filter).unwrap();
    assert_eq!(week_act[0].date, "2026-08-10");
    assert_eq!(week_act[0].total_tokens, 600);
    assert_eq!(week_act[0].session_count, 2);
    assert_eq!(week_act[0].top_source.as_deref(), Some("claude"));

    // 5. 预聚合未就绪时结果完全一致
    conn.execute("UPDATE rollup_state SET ready = 0 WHERE id = 1", [])
        .unwrap();
    assert_eq!(
        query::local_day_activity(&conn, &week_filter).unwrap(),
        aggregate::local_day_activity(&records, &week_filter)
    );
    assert_eq!(
        query::weekday_hour_matrix(&conn, &week_filter).unwrap(),
        aggregate::weekday_hour_matrix(&records, &week_filter)
    );
    assert_eq!(
        query::late_night_summary(&conn, &week_filter).unwrap(),
        aggregate::late_night_summary(&records, &week_filter)
    );
    assert_eq!(
        query::golden_moment_summary(&conn, &week_filter).unwrap(),
        aggregate::golden_moment_summary(&records, &week_filter)
    );
    assert_eq!(
        query::marathon_session_summary(&conn, &week_filter).unwrap(),
        aggregate::marathon_session_summary(&records, &week_filter)
    );
}
