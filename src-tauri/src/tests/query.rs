use crate::test_support::*;

#[test]
fn filters_restrict_overview_to_matching_subset() {
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &seed_records()).unwrap();
    let records = store::load_all(&conn).unwrap();
    let prices = PriceTable::default();

    let all = aggregate::overview(&records, &Filter::default(), &prices);
    assert_eq!(all.total_tokens, 450);
    assert_eq!(all.session_count, 3);

    let from_aug2 = Filter {
        from: Some("2026-08-02T00:00:00Z".into()),
        ..Filter::default()
    };
    let dto = aggregate::overview(&records, &from_aug2, &prices);
    assert_eq!(dto.total_tokens, 350);
    assert_eq!(dto.session_count, 2);

    let until = Filter {
        to: Some("2026-08-02T00:00:00Z".into()),
        ..Filter::default()
    };
    assert_eq!(
        aggregate::overview(&records, &until, &prices).total_tokens,
        100
    );

    let by_source = Filter {
        sources: vec!["codex".into()],
        ..Filter::default()
    };
    assert_eq!(
        aggregate::overview(&records, &by_source, &prices).total_tokens,
        100
    );

    let by_model = Filter {
        models: vec!["gpt-5.5".into()],
        ..Filter::default()
    };
    assert_eq!(
        aggregate::overview(&records, &by_model, &prices).total_tokens,
        50
    );

    let by_project = Filter {
        projects: vec!["/proj/a".into()],
        ..Filter::default()
    };
    assert_eq!(
        aggregate::overview(&records, &by_project, &prices).total_tokens,
        400
    );

    let intersect = Filter {
        from: Some("2026-08-02T00:00:00Z".into()),
        projects: vec!["/proj/a".into()],
        ..Filter::default()
    };
    assert_eq!(
        aggregate::overview(&records, &intersect, &prices).total_tokens,
        300
    );
}

#[test]
fn filters_apply_across_trend_breakdown_and_sessions() {
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &seed_records()).unwrap();
    let records = store::load_all(&conn).unwrap();
    let prices = PriceTable::default();
    let by_project = Filter {
        projects: vec!["/proj/a".into()],
        ..Filter::default()
    };

    let days = aggregate::trend(&records, &by_project, &prices, "day");
    assert_eq!(days.len(), 2);
    assert_eq!(days[0].bucket, "2026-08-01");
    assert_eq!(days[0].total_tokens, 100);
    assert_eq!(days[1].bucket, "2026-08-02");
    assert_eq!(days[1].total_tokens, 300);

    let by_source = aggregate::by_name(&records, &by_project, &prices, |r| {
        r.source.as_str().to_string()
    });
    assert_eq!(by_source.len(), 2);
    assert_eq!(by_source[0].name, "claude");
    assert_eq!(by_source[0].total_tokens, 300);
    assert_eq!(by_source[1].name, "codex");
    assert_eq!(by_source[1].total_tokens, 100);

    let top = aggregate::top_sessions(&records, &by_project, &prices, 10);
    assert_eq!(top.len(), 2);
    assert_eq!(top[0].session_id, "s2");
    assert_eq!(top[1].session_id, "s1");
}

#[test]
fn filter_options_list_distinct_sources_models_projects() {
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &seed_records()).unwrap();
    let records = store::load_all(&conn).unwrap();
    let options = aggregate::filter_options(&records);
    assert_eq!(options.sources, vec!["claude", "codex", "pi"]);
    assert_eq!(
        options.models,
        vec!["claude-sonnet-5", "gpt-5.1-codex", "gpt-5.5"]
    );
    assert_eq!(options.projects, vec!["/proj/a", "/proj/b"]);
    assert_eq!(options.providers, vec!["anthropic", "official", "subapi"]);
}

#[test]
fn trend_buckets_by_day_and_week() {
    let mut records = seed_records();
    records[0].cache_read_tokens = 10;
    records[0].cache_creation_tokens = 4;
    records[0].reasoning_tokens = 6;
    records.push(rec(
        "2026-08-01T11:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/a",
        "s1",
        20,
    ));
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    let stored = store::load_all(&conn).unwrap();
    let prices = PriceTable::default();

    let days = aggregate::trend(&stored, &Filter::default(), &prices, "day");
    assert_eq!(days.len(), 3);
    assert_eq!(days[0].bucket, "2026-08-01");
    assert_eq!(days[0].total_tokens, 120);
    assert_eq!(days[0].input_tokens, 120);
    assert_eq!(days[0].output_tokens, 0);
    assert_eq!(days[0].cache_read_tokens, 10);
    assert_eq!(days[0].cache_creation_tokens, 4);
    assert_eq!(days[0].reasoning_tokens, 6);
    assert_eq!(days[1].bucket, "2026-08-02");
    assert_eq!(days[1].total_tokens, 300);
    assert_eq!(days[2].bucket, "2026-08-08");
    assert_eq!(days[2].total_tokens, 50);

    let months = aggregate::trend(&stored, &Filter::default(), &prices, "month");
    assert_eq!(months.len(), 1);
    assert_eq!(months[0].bucket, "2026-08");
    assert_eq!(months[0].total_tokens, 470);

    let hours = aggregate::trend(&stored, &Filter::default(), &prices, "hour");
    assert!(hours.iter().any(|point| point.bucket == "2026-08-01T11"));
    assert_eq!(
        hours
            .iter()
            .filter(|point| point.bucket == "2026-08-01T11")
            .map(|point| point.total_tokens)
            .sum::<i64>(),
        20
    );

    let weeks = aggregate::trend(&stored, &Filter::default(), &prices, "week");
    assert_eq!(weeks.len(), 2);
    assert_eq!(weeks[0].bucket, "2026-W31");
    assert_eq!(weeks[0].total_tokens, 420);
    assert_eq!(weeks[1].bucket, "2026-W32");
    assert_eq!(weeks[1].total_tokens, 50);

    let from_aug2 = Filter {
        from: Some("2026-08-02T00:00:00Z".into()),
        ..Filter::default()
    };
    let filtered_days = aggregate::trend(&stored, &from_aug2, &prices, "day");
    assert_eq!(filtered_days.len(), 2);
    assert_eq!(filtered_days[0].bucket, "2026-08-02");
    assert_eq!(filtered_days[0].total_tokens, 300);
    let filtered_weeks = aggregate::trend(&stored, &from_aug2, &prices, "week");
    assert_eq!(filtered_weeks.len(), 2);
    assert_eq!(filtered_weeks[0].bucket, "2026-W31");
    assert_eq!(filtered_weeks[0].total_tokens, 300);
    assert_eq!(filtered_weeks[1].bucket, "2026-W32");
    assert_eq!(filtered_weeks[1].total_tokens, 50);
}

#[test]
fn breakdowns_rank_source_model_provider_and_project() {
    let records = seed_records();
    let by_source = aggregate::by_name(&records, &Filter::default(), &PriceTable::default(), |r| {
        r.source.as_str().to_string()
    });
    assert_eq!(by_source[0].name, "claude");
    assert_eq!(by_source[0].total_tokens, 300);
    assert!((by_source[0].share - 300.0 / 450.0).abs() < 1e-9);

    let by_model = aggregate::by_name(&records, &Filter::default(), &PriceTable::default(), |r| {
        r.model.clone()
    });
    assert_eq!(by_model[0].name, "claude-sonnet-5");

    let by_provider =
        aggregate::by_name(&records, &Filter::default(), &PriceTable::default(), |r| {
            r.provider.clone()
        });
    assert_eq!(by_provider[0].name, "anthropic");

    let by_project =
        aggregate::by_name(&records, &Filter::default(), &PriceTable::default(), |r| {
            r.project.clone()
        });
    assert_eq!(by_project[0].name, "/proj/a");
    assert_eq!(by_project[0].total_tokens, 400);
}

#[test]
fn breakdown_by_source_ranks_share_and_follows_filter() {
    let mut records = seed_records();
    records.push(rec(
        "2026-08-01T11:00:00Z",
        Source::Claude,
        "claude-sonnet-5",
        "anthropic",
        "/proj/a",
        "s2",
        50,
    ));
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    let stored = store::load_all(&conn).unwrap();
    let prices = PriceTable::default();

    let rows = aggregate::by_name(&stored, &Filter::default(), &prices, |r| {
        r.source.as_str().to_string()
    });
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].name, "claude");
    assert_eq!(rows[0].total_tokens, 350);
    assert!((rows[0].share - 350.0 / 500.0).abs() < 1e-9);
    assert_eq!(rows[1].name, "codex");
    assert_eq!(rows[1].total_tokens, 100);
    assert!((rows[1].share - 100.0 / 500.0).abs() < 1e-9);
    assert_eq!(rows[2].name, "pi");
    assert_eq!(rows[2].total_tokens, 50);
    assert!((rows[2].share - 50.0 / 500.0).abs() < 1e-9);

    let from_aug2 = Filter {
        from: Some("2026-08-02T00:00:00Z".into()),
        ..Filter::default()
    };
    let filtered = aggregate::by_name(&stored, &from_aug2, &prices, |r| {
        r.source.as_str().to_string()
    });
    assert_eq!(filtered.len(), 2);
    assert_eq!(filtered[0].name, "claude");
    assert_eq!(filtered[0].total_tokens, 300);
    assert!((filtered[0].share - 300.0 / 350.0).abs() < 1e-9);
    assert_eq!(filtered[1].name, "pi");
    assert_eq!(filtered[1].total_tokens, 50);
    assert!((filtered[1].share - 50.0 / 350.0).abs() < 1e-9);
}

#[test]
fn breakdown_by_model_ranks_across_sources_and_follows_filter() {
    let mut records = seed_records();
    records.push(rec(
        "2026-08-01T11:00:00Z",
        Source::Codex,
        "gpt-5.5",
        "official",
        "/proj/a",
        "s1",
        80,
    ));
    records.push(rec(
        "2026-08-08T12:00:00Z",
        Source::Factory,
        "",
        "anthropic",
        "/proj/b",
        "s4",
        20,
    ));
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    let stored = store::load_all(&conn).unwrap();
    let prices = PriceTable::default();

    let rows = aggregate::by_name(&stored, &Filter::default(), &prices, |r| r.model.clone());
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].name, "claude-sonnet-5");
    assert_eq!(rows[0].total_tokens, 300);
    assert!((rows[0].share - 300.0 / 550.0).abs() < 1e-9);
    assert_eq!(rows[1].name, "gpt-5.5");
    assert_eq!(rows[1].total_tokens, 130);
    assert!((rows[1].share - 130.0 / 550.0).abs() < 1e-9);
    assert_eq!(rows[2].name, "gpt-5.1-codex");
    assert_eq!(rows[2].total_tokens, 100);
    assert_eq!(rows[3].name, "（未标注）");
    assert_eq!(rows[3].total_tokens, 20);

    let from_aug2 = Filter {
        from: Some("2026-08-02T00:00:00Z".into()),
        ..Filter::default()
    };
    let filtered = aggregate::by_name(&stored, &from_aug2, &prices, |r| r.model.clone());
    assert_eq!(filtered.len(), 3);
    assert_eq!(filtered[0].name, "claude-sonnet-5");
    assert_eq!(filtered[0].total_tokens, 300);
    assert!((filtered[0].share - 300.0 / 370.0).abs() < 1e-9);
    assert_eq!(filtered[1].name, "gpt-5.5");
    assert_eq!(filtered[1].total_tokens, 50);
    assert!((filtered[1].share - 50.0 / 370.0).abs() < 1e-9);
    assert_eq!(filtered[2].name, "（未标注）");
    assert_eq!(filtered[2].total_tokens, 20);
}

#[test]
fn breakdown_by_provider_ranks_and_follows_filter() {
    let mut records = seed_records();
    records.push(rec(
        "2026-08-01T11:00:00Z",
        Source::Factory,
        "claude-sonnet-5",
        "anthropic",
        "/proj/a",
        "s4",
        40,
    ));
    records.push(rec(
        "2026-08-08T12:00:00Z",
        Source::Pi,
        "gpt-5.5",
        "siliconflow",
        "/proj/b",
        "s3",
        70,
    ));
    records.push(rec(
        "2026-08-08T13:00:00Z",
        Source::Kimi,
        "",
        "",
        "/proj/b",
        "s5",
        20,
    ));
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    let stored = store::load_all(&conn).unwrap();
    let prices = PriceTable::default();

    let rows = aggregate::by_name(&stored, &Filter::default(), &prices, |r| r.provider.clone());
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0].name, "anthropic");
    assert_eq!(rows[0].total_tokens, 340);
    assert!((rows[0].share - 340.0 / 580.0).abs() < 1e-9);
    assert_eq!(rows[1].name, "official");
    assert_eq!(rows[1].total_tokens, 100);
    assert_eq!(rows[2].name, "siliconflow");
    assert_eq!(rows[2].total_tokens, 70);
    assert_eq!(rows[3].name, "subapi");
    assert_eq!(rows[3].total_tokens, 50);
    assert_eq!(rows[4].name, "（未标注）");
    assert_eq!(rows[4].total_tokens, 20);

    let from_aug2 = Filter {
        from: Some("2026-08-02T00:00:00Z".into()),
        ..Filter::default()
    };
    let filtered = aggregate::by_name(&stored, &from_aug2, &prices, |r| r.provider.clone());
    assert_eq!(filtered.len(), 4);
    assert_eq!(filtered[0].name, "anthropic");
    assert_eq!(filtered[0].total_tokens, 300);
    assert!((filtered[0].share - 300.0 / 440.0).abs() < 1e-9);
    assert_eq!(filtered[1].name, "siliconflow");
    assert_eq!(filtered[1].total_tokens, 70);
    assert_eq!(filtered[2].name, "subapi");
    assert_eq!(filtered[2].total_tokens, 50);
    assert_eq!(filtered[3].name, "（未标注）");
    assert_eq!(filtered[3].total_tokens, 20);

    let by_official = Filter {
        providers: vec!["official".into()],
        ..Filter::default()
    };
    let official_only = aggregate::by_name(&stored, &by_official, &prices, |r| r.provider.clone());
    assert_eq!(official_only.len(), 1);
    assert_eq!(official_only[0].name, "official");
    assert_eq!(official_only[0].total_tokens, 100);
}

#[test]
fn breakdown_by_project_ranks_and_follows_filter() {
    let mut records = seed_records();
    records.push(rec(
        "2026-08-01T11:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/c",
        "s6",
        80,
    ));
    records.push(rec(
        "2026-08-08T12:00:00Z",
        Source::Factory,
        "",
        "anthropic",
        "",
        "s7",
        20,
    ));
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    let stored = store::load_all(&conn).unwrap();
    let prices = PriceTable::default();

    let rows = aggregate::by_name(&stored, &Filter::default(), &prices, |r| r.project.clone());
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].name, "/proj/a");
    assert_eq!(rows[0].total_tokens, 400);
    assert!((rows[0].share - 400.0 / 550.0).abs() < 1e-9);
    assert_eq!(rows[1].name, "/proj/c");
    assert_eq!(rows[1].total_tokens, 80);
    assert_eq!(rows[2].name, "/proj/b");
    assert_eq!(rows[2].total_tokens, 50);
    assert_eq!(rows[3].name, "（未标注）");
    assert_eq!(rows[3].total_tokens, 20);

    let from_aug2 = Filter {
        from: Some("2026-08-02T00:00:00Z".into()),
        ..Filter::default()
    };
    let filtered = aggregate::by_name(&stored, &from_aug2, &prices, |r| r.project.clone());
    assert_eq!(filtered.len(), 3);
    assert_eq!(filtered[0].name, "/proj/a");
    assert_eq!(filtered[0].total_tokens, 300);
    assert!((filtered[0].share - 300.0 / 370.0).abs() < 1e-9);
    assert_eq!(filtered[1].name, "/proj/b");
    assert_eq!(filtered[1].total_tokens, 50);
    assert_eq!(filtered[2].name, "（未标注）");
    assert_eq!(filtered[2].total_tokens, 20);
}

#[test]
fn top_sessions_returns_highest_token_sessions_first() {
    let conn = store::open_memory().unwrap();
    let mut records = Vec::new();
    for index in 0..20 {
        records.push(rec(
            "2026-01-01T00:00:00+00:00",
            Source::Codex,
            "gpt",
            "openai",
            "/demo",
            &format!("s{index:02}"),
            i64::from(index + 1),
        ));
    }
    store::insert_records(&conn, &records).unwrap();
    let top = query::top_sessions(&conn, &Filter::default(), &PriceTable::default(), 3).unwrap();
    assert_eq!(
        top.iter()
            .map(|row| (row.session_id.as_str(), row.total_tokens))
            .collect::<Vec<_>>(),
        vec![("s19", 20), ("s18", 19), ("s17", 18)]
    );
    assert_eq!(top[0].project, "/demo");
    assert_eq!(top[0].model, "gpt");
}

#[test]
fn top_sessions_and_turns_preserve_source_file() {
    let mut records = seed_records();
    records.push(rec(
        "2026-08-01T11:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/a",
        "s1",
        20,
    ));
    records.push(rec(
        "2026-08-01T12:00:00Z",
        Source::Claude,
        "claude-sonnet-5",
        "anthropic",
        "/proj/a",
        "s1",
        99,
    ));
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    let stored = store::load_all(&conn).unwrap();
    let prices = PriceTable::default();

    let top = aggregate::top_sessions(&stored, &Filter::default(), &prices, 2);
    assert_eq!(top.len(), 2);
    assert_eq!(top[0].session_id, "s2");
    assert_eq!(top[0].source, "claude");
    assert_eq!(top[0].project, "/proj/a");
    assert_eq!(top[0].total_tokens, 300);
    assert_eq!(top[0].started_at, "2026-08-02T10:00:00Z");
    assert_eq!(top[0].ended_at, "2026-08-02T10:00:00Z");
    assert_eq!(top[0].source_file, "/s2.jsonl");
    assert_eq!(top[1].session_id, "s1");
    assert_eq!(top[1].source, "codex");
    assert_eq!(top[1].total_tokens, 120);
    assert_eq!(top[1].started_at, "2026-08-01T10:00:00Z");
    assert_eq!(top[1].ended_at, "2026-08-01T11:00:00Z");
    assert_eq!(top[1].source_file, "/s1.jsonl");

    let all = aggregate::top_sessions(&stored, &Filter::default(), &prices, 10);
    assert_eq!(all.len(), 4);
    assert_eq!(all[2].session_id, "s1");
    assert_eq!(all[2].source, "claude");
    assert_eq!(all[2].total_tokens, 99);

    let from_aug2 = Filter {
        from: Some("2026-08-02T00:00:00Z".into()),
        ..Filter::default()
    };
    let filtered_top = aggregate::top_sessions(&stored, &from_aug2, &prices, 10);
    assert_eq!(filtered_top.len(), 2);
    assert_eq!(filtered_top[0].session_id, "s2");
    assert_eq!(filtered_top[0].total_tokens, 300);
    assert_eq!(filtered_top[1].session_id, "s3");
    assert_eq!(filtered_top[1].total_tokens, 50);

    let turns = aggregate::session_turns(&stored, "s1", Some("codex"), &Filter::default(), &prices);
    assert_eq!(turns.len(), 2);
    assert_eq!(turns[0].occurred_at, "2026-08-01T10:00:00Z");
    assert_eq!(turns[0].model, "gpt-5.1-codex");
    assert_eq!(turns[0].total_tokens, 100);
    assert_eq!(turns[0].source_file, "/s1.jsonl");
    assert_eq!(turns[1].occurred_at, "2026-08-01T11:00:00Z");
    assert_eq!(turns[1].total_tokens, 20);

    let same_id_all_sources =
        aggregate::session_turns(&stored, "s1", None, &Filter::default(), &prices);
    assert_eq!(same_id_all_sources.len(), 3);
    let same_id_other_source =
        aggregate::session_turns(&stored, "s1", Some("codex"), &Filter::default(), &prices);
    assert_eq!(same_id_other_source.len(), 2);

    let recent = Filter {
        from: Some("2026-08-01T10:30:00Z".into()),
        ..Filter::default()
    };
    let filtered = aggregate::session_turns(&stored, "s1", Some("codex"), &recent, &prices);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].total_tokens, 20);
    assert_eq!(filtered[0].source_file, "/s1.jsonl");
}

#[test]
fn sessions_page_supports_search_sort_and_pagination() {
    let mut records = seed_records();
    records.push(rec(
        "2026-08-01T11:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/c",
        "s6",
        80,
    ));
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    let prices = PriceTable::default();

    // 默认排序：按 total_tokens 降序，分页返回第一页。
    let page1 = query::sessions_page(
        &conn,
        &prices,
        &SessionQuery {
            page: Some(1),
            page_size: Some(2),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(page1.total, 4);
    assert_eq!(page1.rows.len(), 2);
    assert_eq!(page1.rows[0].session_id, "s2");
    assert_eq!(page1.rows[0].total_tokens, 300);
    assert_eq!(page1.rows[1].session_id, "s1");
    assert_eq!(page1.total_tokens, 300 + 100 + 80 + 50);
    assert!(page1.rows[0].cost.is_none());
    assert!(!page1.rows[0].unpriced);

    let page2 = query::sessions_page(
        &conn,
        &prices,
        &SessionQuery {
            page: Some(2),
            page_size: Some(2),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(page2.rows.len(), 2);
    assert_eq!(page2.rows[0].session_id, "s6");
    assert_eq!(page2.rows[1].session_id, "s3");

    // 超出页码时仍返回汇总，避免 KPI 被清空。
    let empty_page = query::sessions_page(
        &conn,
        &prices,
        &SessionQuery {
            page: Some(99),
            page_size: Some(10),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(empty_page.total, 4);
    assert_eq!(empty_page.total_tokens, 300 + 100 + 80 + 50);
    assert!(empty_page.rows.is_empty());
    assert!(empty_page.last_ended.is_some());

    // 升序排序按 session_id。
    let asc_by_session = query::sessions_page(
        &conn,
        &prices,
        &SessionQuery {
            sort_by: Some("session".into()),
            sort_dir: Some("asc".into()),
            page: Some(1),
            page_size: Some(10),
            ..Default::default()
        },
    )
    .unwrap();
    let ids: Vec<&str> = asc_by_session
        .rows
        .iter()
        .map(|r| r.session_id.as_str())
        .collect();
    assert_eq!(ids, vec!["s1", "s2", "s3", "s6"]);

    // 搜索：只命中项目名包含 "proj/c" 的会话。
    let searched = query::sessions_page(
        &conn,
        &prices,
        &SessionQuery {
            search: Some("proj/c".into()),
            page: Some(1),
            page_size: Some(10),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(searched.total, 1);
    assert_eq!(searched.rows[0].session_id, "s6");

    // 搜索无匹配时返回空结果而非报错。
    let no_match = query::sessions_page(
        &conn,
        &prices,
        &SessionQuery {
            search: Some("不存在的关键字".into()),
            page: Some(1),
            page_size: Some(10),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(no_match.total, 0);
    assert!(no_match.rows.is_empty());
    assert_eq!(no_match.last_ended, None);
}

#[test]
fn sessions_page_search_finds_the_second_page_match() {
    let mut records = Vec::new();
    records.push(rec(
        "2026-08-01T10:00:00Z",
        Source::Claude,
        "needle-model",
        "anthropic",
        "/work/needle-project",
        "page-two-target",
        7,
    ));
    for minute in 1..19 {
        records.push(rec(
            &format!("2026-08-01T10:{minute:02}:00Z"),
            Source::Codex,
            "gpt-5.1",
            "official",
            "/work/other",
            &format!("fill-{minute:02}"),
            3,
        ));
    }
    records.push(rec(
        "2026-08-01T10:19:00Z",
        Source::Codex,
        "gpt-5.1",
        "official",
        "/work/other",
        "fill-19",
        500,
    ));
    records.push(rec(
        "2026-08-01T10:20:00Z",
        Source::Codex,
        "other-model",
        "official",
        "/work/needle-project",
        "page-one-also",
        11,
    ));
    records.push(rec(
        "2026-07-01T10:00:00Z",
        Source::Codex,
        "needle-model",
        "official",
        "/work/needle-project",
        "out-of-range",
        100,
    ));
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    let prices = PriceTable::default();
    let filter = Filter {
        from: Some("2026-08-01T00:00:00Z".into()),
        to: Some("2026-08-01T23:59:59Z".into()),
        ..Filter::default()
    };

    let listed = crate::commands::sessions_page_query(filter.clone(), None, Some(1), Some(20));
    assert_eq!(listed.search, None);
    assert_eq!(listed.sort_by.as_deref(), Some("time"));
    assert_eq!(listed.sort_dir.as_deref(), Some("desc"));
    let page1 = query::sessions_page(&conn, &prices, &listed).unwrap();
    assert_eq!(page1.total, 21);
    assert_eq!(page1.total_tokens, 572);
    assert_eq!(page1.rows.len(), 20);
    assert_eq!(page1.rows[0].session_id, "page-one-also");
    assert!(page1
        .rows
        .iter()
        .all(|row| row.session_id != "page-two-target"));

    let page2 = query::sessions_page(
        &conn,
        &prices,
        &crate::commands::sessions_page_query(filter.clone(), None, Some(2), Some(20)),
    )
    .unwrap();
    assert_eq!(page2.rows.len(), 1);
    assert_eq!(page2.rows[0].session_id, "page-two-target");
    assert_eq!(page2.rows[0].source, "claude");
    assert_eq!(page2.rows[0].project, "/work/needle-project");
    assert_eq!(page2.rows[0].model, "needle-model");
    assert_eq!(page2.rows[0].source_file, "/page-two-target.jsonl");
    assert_eq!(page2.total, 21);
    assert_eq!(page2.total_tokens, 572);

    let by_project = query::sessions_page(
        &conn,
        &prices,
        &crate::commands::sessions_page_query(
            filter.clone(),
            Some("needle-project".into()),
            Some(1),
            Some(1),
        ),
    )
    .unwrap();
    assert_eq!(by_project.rows.len(), 1);
    assert_eq!(by_project.rows[0].session_id, "page-one-also");
    assert_eq!(by_project.total, 2);
    assert_eq!(by_project.total_tokens, 18);

    let by_session = query::sessions_page(
        &conn,
        &prices,
        &crate::commands::sessions_page_query(
            filter.clone(),
            Some("page-two-target".into()),
            Some(1),
            Some(20),
        ),
    )
    .unwrap();
    assert_eq!(
        by_session
            .rows
            .iter()
            .map(|row| row.session_id.as_str())
            .collect::<Vec<_>>(),
        vec!["page-two-target"]
    );
    assert_eq!(by_session.total, 1);
    assert_eq!(by_session.total_tokens, 7);

    let by_model = query::sessions_page(
        &conn,
        &prices,
        &crate::commands::sessions_page_query(
            filter.clone(),
            Some("needle-model".into()),
            Some(1),
            Some(20),
        ),
    )
    .unwrap();
    assert_eq!(by_model.total, 1);
    assert_eq!(by_model.rows[0].session_id, "page-two-target");
    assert_eq!(by_model.total_tokens, 7);

    let by_source = query::sessions_page(
        &conn,
        &prices,
        &crate::commands::sessions_page_query(
            filter.clone(),
            Some("claude".into()),
            Some(1),
            Some(20),
        ),
    )
    .unwrap();
    assert_eq!(by_source.total, 1);
    assert_eq!(by_source.rows[0].session_id, "page-two-target");

    let by_file = query::sessions_page(
        &conn,
        &prices,
        &crate::commands::sessions_page_query(
            filter.clone(),
            Some("page-two-target.jsonl".into()),
            Some(1),
            Some(20),
        ),
    )
    .unwrap();
    assert_eq!(by_file.total, 1);
    assert_eq!(by_file.rows[0].source_file, "/page-two-target.jsonl");
    assert_eq!(by_file.total_tokens, 7);

    let blank = crate::commands::sessions_page_query(filter, Some("   ".into()), Some(1), Some(20));
    assert_eq!(blank.search, None);
    let unfiltered = query::sessions_page(&conn, &prices, &blank).unwrap();
    assert_eq!(unfiltered.total, 21);
    assert_eq!(unfiltered.total_tokens, 572);
}

#[test]
fn sessions_page_follows_project_filter_including_unlabeled() {
    let mut records = seed_records();
    records.push(rec(
        "2026-08-08T12:00:00Z",
        Source::Factory,
        "",
        "anthropic",
        "",
        "s7",
        20,
    ));
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    let prices = PriceTable::default();

    let by_project = query::sessions_page(
        &conn,
        &prices,
        &SessionQuery {
            filter: Filter {
                projects: vec!["/proj/a".into()],
                ..Filter::default()
            },
            include_cost: Some(true),
            page: Some(1),
            page_size: Some(20),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(by_project.total, 2);
    assert!(by_project.rows.iter().all(|row| row.project == "/proj/a"));

    let unlabeled = query::sessions_page(
        &conn,
        &prices,
        &SessionQuery {
            filter: Filter {
                projects: vec!["".into()],
                ..Filter::default()
            },
            include_cost: Some(true),
            page: Some(1),
            page_size: Some(20),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(unlabeled.total, 1);
    assert_eq!(unlabeled.rows[0].session_id, "s7");
    assert_eq!(unlabeled.rows[0].project, "");
}

#[test]
fn sessions_page_computes_cost_only_when_requested() {
    let mut priced = rec(
        "2026-08-01T10:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/a",
        "s1",
        0,
    );
    priced.input_tokens = 1000;
    priced.total_tokens = 1000;
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &[priced]).unwrap();
    let table = PriceTable {
        prices: vec![PriceEntry {
            model: "gpt-5.1-codex".into(),
            provider: Some("official".into()),
            input: 0.001,
            output: 0.0,
            cache_read: 0.0,
            cache_creation: 0.0,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    };

    let listed = query::sessions_page(&conn, &table, &SessionQuery::default()).unwrap();
    assert_eq!(listed.rows.len(), 1);
    assert_eq!(listed.rows[0].cost, None);
    assert!(!listed.rows[0].unpriced);

    let exported = query::sessions_page(
        &conn,
        &table,
        &SessionQuery {
            include_cost: Some(true),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(exported.rows[0].cost, Some(1.0));
    assert!(!exported.rows[0].unpriced);
}

#[test]
fn cost_prefers_native_and_marks_unpriced() {
    let priced = UsageRecord {
        native_cost: None,
        ..rec(
            "2026-08-01T10:00:00Z",
            Source::Codex,
            "gpt-5.1-codex",
            "official",
            "/proj/a",
            "s1",
            0,
        )
    };
    let mut priced = priced;
    priced.input_tokens = 1000;
    priced.output_tokens = 500;
    priced.cache_read_tokens = 200;
    priced.cache_creation_tokens = 100;
    let table = PriceTable {
        prices: vec![PriceEntry {
            model: "gpt-5.1-codex".into(),
            provider: Some("official".into()),
            input: 0.001,
            output: 0.002,
            cache_read: 0.0005,
            cache_creation: 0.003,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    };
    let derived = derive_cost(&priced, &table);
    assert_eq!(derived.amount, Some(1.0 + 1.0 + 0.1 + 0.3));
    assert!(!derived.unpriced);

    let native = UsageRecord {
        native_cost: Some(9.9),
        ..priced.clone()
    };
    let derived = derive_cost(&native, &table);
    assert_eq!(derived.amount, Some(9.9));
    assert!(derived.source_native);

    let missing = rec(
        "2026-08-01T10:00:00Z",
        Source::Claude,
        "claude-sonnet-5",
        "anthropic",
        "/proj/a",
        "s2",
        10,
    );
    let derived = derive_cost(&missing, &table);
    assert_eq!(derived.amount, None);
    assert!(derived.unpriced);

    priced.reasoning_tokens = 999;
    let derived = derive_cost(&priced, &table);
    assert_eq!(derived.amount, Some(2.4));

    let mut by_provider = rec(
        "2026-08-01T10:00:00Z",
        Source::Pi,
        "gpt-5.5",
        "subapi",
        "/proj/b",
        "s3",
        0,
    );
    by_provider.input_tokens = 100;
    let mixed = PriceTable {
        prices: vec![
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
    };
    assert_eq!(derive_cost(&by_provider, &mixed).amount, Some(2.0));
    by_provider.provider = "siliconflow".into();
    assert_eq!(derive_cost(&by_provider, &mixed).amount, Some(1.0));
    by_provider.model = "unknown-model".into();
    let unknown = derive_cost(&by_provider, &mixed);
    assert_eq!(unknown.amount, None);
    assert!(unknown.unpriced);
}

#[test]
fn cost_matches_model_and_provider_case_insensitively() {
    // 来源上报或用户价目表里的大小写不一致（如 "GPT-4o" vs "gpt-4o"）时仍应命中同一模型单价。
    let mut record = rec(
        "2026-08-01T10:00:00Z",
        Source::Codex,
        "GPT-4o",
        "OpenAI",
        "/proj/a",
        "s1",
        0,
    );
    record.input_tokens = 100;
    let table = PriceTable {
        prices: vec![PriceEntry {
            model: "gpt-4o".into(),
            provider: Some("openai".into()),
            input: 0.01,
            output: 0.0,
            cache_read: 0.0,
            cache_creation: 0.0,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    };
    let derived = derive_cost(&record, &table);
    assert_eq!(derived.amount, Some(1.0));
    assert!(!derived.unpriced);

    // provider 兜底档（价目表条目 provider 为 None）同样大小写不敏感。
    let table_bare = PriceTable {
        prices: vec![PriceEntry {
            model: "gpt-4o".into(),
            provider: None,
            input: 0.02,
            output: 0.0,
            cache_read: 0.0,
            cache_creation: 0.0,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    };
    let derived_bare = derive_cost(&record, &table_bare);
    assert_eq!(derived_bare.amount, Some(2.0));
}

#[test]
fn sql_overview_matches_memory_when_price_table_case_differs() {
    let mut record = rec(
        "2026-08-01T10:00:00Z",
        Source::Codex,
        "GPT-4o",
        "OpenAI",
        "/proj/a",
        "s1",
        0,
    );
    record.input_tokens = 100;
    record.total_tokens = 100;
    let prices = PriceTable {
        prices: vec![PriceEntry {
            model: "gpt-4o".into(),
            provider: Some("openai".into()),
            input: 0.01,
            output: 0.0,
            cache_read: 0.0,
            cache_creation: 0.0,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    };
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &[record.clone()]).unwrap();
    let sql = query::overview(&conn, &Filter::default(), &prices).unwrap();
    let mem = aggregate::overview(&[record.clone()], &Filter::default(), &prices);
    assert_eq!(sql.cost, mem.cost);
    assert_eq!(sql.cost, Some(1.0));
    assert!(!sql.unpriced);
    assert!(!mem.unpriced);

    let turns = query::session_turns(&conn, "s1", None, &Filter::default(), &prices).unwrap();
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0].cost, Some(1.0));
    assert!(!turns[0].unpriced);
    assert_eq!(turns[0].cost_source, CostSource::User);
}

#[test]
fn overview_and_turns_use_price_table_and_flag_unpriced() {
    let mut priced = rec(
        "2026-08-01T10:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/a",
        "s1",
        0,
    );
    priced.input_tokens = 1000;
    priced.total_tokens = 1000;
    let unpriced = rec(
        "2026-08-02T10:00:00Z",
        Source::Claude,
        "claude-sonnet-5",
        "anthropic",
        "/proj/a",
        "s2",
        10,
    );
    let mut native = rec(
        "2026-08-08T10:00:00Z",
        Source::Pi,
        "gpt-5.5",
        "subapi",
        "/proj/b",
        "s3",
        50,
    );
    native.native_cost = Some(0.5);
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &[priced, unpriced, native]).unwrap();
    let stored = store::load_all(&conn).unwrap();
    let table = PriceTable {
        prices: vec![PriceEntry {
            model: "gpt-5.1-codex".into(),
            provider: Some("official".into()),
            input: 0.001,
            output: 0.0,
            cache_read: 0.0,
            cache_creation: 0.0,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    };

    let dto = aggregate::overview(&stored, &Filter::default(), &table);
    assert_eq!(dto.cost, Some(1.5));
    assert!(dto.unpriced);

    let priced_turns =
        aggregate::session_turns(&stored, "s1", Some("codex"), &Filter::default(), &table);
    assert_eq!(priced_turns[0].cost, Some(1.0));
    assert_eq!(priced_turns[0].cost_source, CostSource::User);
    assert_eq!(priced_turns[0].cost_note.as_deref(), Some("用户单价"));
    let unpriced_turns =
        aggregate::session_turns(&stored, "s2", Some("claude"), &Filter::default(), &table);
    assert_eq!(unpriced_turns[0].cost, None);
    assert!(unpriced_turns[0].unpriced);
    assert_eq!(unpriced_turns[0].cost_source, CostSource::None);
    assert_eq!(unpriced_turns[0].cost_note.as_deref(), Some("单价未配置"));
    let native_turns =
        aggregate::session_turns(&stored, "s3", Some("pi"), &Filter::default(), &table);
    assert_eq!(native_turns[0].cost, Some(0.5));
    assert_eq!(native_turns[0].cost_source, CostSource::Native);
    assert_eq!(native_turns[0].cost_note.as_deref(), Some("来源自带"));

    let by_source = aggregate::by_name(&stored, &Filter::default(), &table, |r| {
        r.source.as_str().to_string()
    });
    assert_eq!(by_source[0].name, "codex");
    assert_eq!(by_source[0].cost, Some(1.0));
    assert!(!by_source[0].unpriced);
    assert_eq!(by_source[1].name, "pi");
    assert_eq!(by_source[1].cost, Some(0.5));
    assert_eq!(by_source[2].name, "claude");
    assert_eq!(by_source[2].cost, None);
    assert!(by_source[2].unpriced);

    let (lifetime_cost, lifetime_unpriced) = query::lifetime_cost(&conn, &table).unwrap();
    let overview = query::overview(&conn, &Filter::default(), &table).unwrap();
    assert_eq!(lifetime_cost, overview.cost);
    assert_eq!(lifetime_unpriced, overview.unpriced);
    assert_eq!(overview.cost_breakdown.input, Some(1.0));
    assert_eq!(overview.cost_sources.user, Some(1.0));
    assert_eq!(overview.cost_sources.native, Some(0.5));
    assert_eq!(overview.cost_sources.unpriced_records, 1);
}

#[test]
fn overview_splits_cost_buckets_and_sources_without_pricing_reasoning() {
    let mut user = rec(
        "2026-08-01T10:00:00Z",
        Source::Codex,
        "user-model",
        "official",
        "/proj/a",
        "s-user",
        0,
    );
    user.input_tokens = 100;
    user.output_tokens = 50;
    user.cache_read_tokens = 20;
    user.cache_creation_tokens = 10;
    user.reasoning_tokens = 40;
    user.total_tokens = 180;

    let mut snapshot = rec(
        "2026-08-01T10:01:00Z",
        Source::Codex,
        "snap-model",
        "",
        "/proj/a",
        "s-snap",
        0,
    );
    snapshot.input_tokens = 200;
    snapshot.total_tokens = 200;

    let mut native = rec(
        "2026-08-01T10:02:00Z",
        Source::Claude,
        "claude-native",
        "anthropic",
        "/proj/a",
        "s-native",
        0,
    );
    native.input_tokens = 999;
    native.output_tokens = 999;
    native.cache_read_tokens = 999;
    native.cache_creation_tokens = 999;
    native.reasoning_tokens = 100;
    native.native_cost = Some(2.5);
    native.total_tokens = 3000;

    let mut factory = rec(
        "2026-08-01T10:03:00Z",
        Source::Factory,
        "",
        "",
        "/proj/a",
        "s-factory",
        0,
    );
    factory.input_tokens = 30;
    factory.total_tokens = 30;

    let unknown = rec(
        "2026-08-01T10:04:00Z",
        Source::Codex,
        "totally-unknown-model",
        "",
        "/proj/a",
        "s-none",
        10,
    );

    let prices = PriceTable {
        prices: vec![
            PriceEntry {
                model: "user-model".into(),
                provider: Some("official".into()),
                input: 0.01,
                output: 0.02,
                cache_read: 0.001,
                cache_creation: 0.015,
                origin: PriceOrigin::User,
                ..Default::default()
            },
            PriceEntry {
                model: "snap-model".into(),
                provider: None,
                input: 0.005,
                output: 0.0,
                cache_read: 0.0,
                cache_creation: 0.0,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
        ],
    };
    let records = vec![
        user.clone(),
        snapshot.clone(),
        native.clone(),
        factory.clone(),
        unknown.clone(),
    ];
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    store::backfill_rollup(&conn).unwrap();

    let mem = aggregate::overview(&records, &Filter::default(), &prices);
    let sql = query::overview(&conn, &Filter::default(), &prices).unwrap();
    assert_overview_cost_split_eq(&sql, &mem, "cost split");
    assert_opt_f64_eq(sql.cost, mem.cost);

    assert_opt_f64_eq(mem.cost_breakdown.input, Some(2.0));
    assert_opt_f64_eq(mem.cost_breakdown.output, Some(1.0));
    assert_opt_f64_eq(mem.cost_breakdown.cache_read, Some(0.02));
    assert_opt_f64_eq(mem.cost_breakdown.cache_creation, Some(0.15));
    assert_opt_f64_eq(mem.cost_sources.native, Some(2.5));
    assert_opt_f64_eq(mem.cost_sources.user, Some(2.17));
    assert_opt_f64_eq(mem.cost_sources.snapshot, Some(1.0));
    assert_eq!(mem.cost_sources.unpriced_records, 2);
    assert_opt_f64_eq(mem.cost, Some(5.67));
    assert!(mem.unpriced);
    // 推理 40 token 不得再乘单价；四档之和等于用户+快照，不含 native。
    let buckets = mem.cost_breakdown.input.unwrap()
        + mem.cost_breakdown.output.unwrap()
        + mem.cost_breakdown.cache_read.unwrap()
        + mem.cost_breakdown.cache_creation.unwrap();
    assert!((buckets - 3.17).abs() < 1e-9);
}

#[test]
fn recent_projects_order_by_latest_activity() {
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &seed_records()).unwrap();
    assert_eq!(
        query::recent_projects(&conn).unwrap(),
        vec!["/proj/b".to_string(), "/proj/a".to_string()]
    );
}

#[test]
fn source_token_totals_order_by_usage() {
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &seed_records()).unwrap();
    let usage = query::source_token_totals(&conn).unwrap();
    assert_eq!(
        usage
            .sources
            .iter()
            .map(|row| (row.source.as_str(), row.total_tokens))
            .collect::<Vec<_>>(),
        vec![("claude", 300), ("codex", 100), ("pi", 50)]
    );
}

/// 同一个连接上换价表后，下一次查询必须用新价，不能吃到上一次装好的那份。
#[test]
fn price_table_changes_take_effect_on_the_same_connection() {
    let mut record = rec(
        "2026-08-01T10:00:00Z",
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/a",
        "s1",
        0,
    );
    record.input_tokens = 1000;
    record.total_tokens = 1000;
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &[record]).unwrap();

    let entry = |input: f64| PriceTable {
        prices: vec![PriceEntry {
            model: "gpt-5.1-codex".into(),
            provider: Some("official".into()),
            input,
            output: 0.0,
            cache_read: 0.0,
            cache_creation: 0.0,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    };
    let filter = Filter::default();

    let first = query::overview(&conn, &filter, &entry(0.001)).unwrap();
    assert_eq!(first.cost, Some(1.0));

    // 单价翻十倍：必须立刻反映新价。
    let raised = query::overview(&conn, &filter, &entry(0.01)).unwrap();
    assert_eq!(raised.cost, Some(10.0));

    // 同一张表再查一次，结果不能变。
    let repeated = query::overview(&conn, &filter, &entry(0.01)).unwrap();
    assert_eq!(repeated.cost, Some(10.0));

    // 清空价表：回到未定价。
    let cleared = query::overview(&conn, &filter, &PriceTable::default()).unwrap();
    assert_eq!(cleared.cost, None);
    assert!(cleared.unpriced);

    // 从空表换回有价表，反向也要生效。
    let restored = query::overview(&conn, &filter, &entry(0.001)).unwrap();
    assert_eq!(restored.cost, Some(1.0));
    assert!(!restored.unpriced);
}

#[test]
fn usage_calls_page_filters_and_paginates_newest_first() {
    let mut records = seed_records();
    records.push(rec(
        "2026-08-02T12:00:00Z",
        Source::Claude,
        "claude-sonnet-5",
        "anthropic",
        "/proj/a",
        "s2b",
        40,
    ));
    records.push(rec(
        "2026-08-03T09:00:00Z",
        Source::Claude,
        "claude-sonnet-5",
        "",
        "/proj/a",
        "s-unlabeled",
        10,
    ));
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    let prices = PriceTable::default();

    let by_provider = Filter {
        providers: vec!["anthropic".into()],
        ..Filter::default()
    };
    let first = query::usage_calls_page(&conn, &by_provider, &prices, 1, 1).unwrap();
    assert_eq!(first.total, 2);
    assert_eq!(first.rows.len(), 1);
    assert_eq!(first.rows[0].session_id, "s2b");
    assert_eq!(first.rows[0].provider, "anthropic");
    assert_eq!(first.rows[0].total_tokens, 40);

    let second = query::usage_calls_page(&conn, &by_provider, &prices, 2, 1).unwrap();
    assert_eq!(second.total, 2);
    assert_eq!(second.rows[0].session_id, "s2");

    let past_end = query::usage_calls_page(&conn, &by_provider, &prices, 4, 1).unwrap();
    assert_eq!(past_end.total, 2);
    assert!(past_end.rows.is_empty());

    let unlabeled = query::usage_calls_page(
        &conn,
        &Filter {
            providers: vec!["".into()],
            ..Filter::default()
        },
        &prices,
        1,
        20,
    )
    .unwrap();
    assert_eq!(unlabeled.total, 1);
    assert_eq!(unlabeled.rows[0].session_id, "s-unlabeled");
    assert_eq!(unlabeled.rows[0].provider, "");
}

#[test]
fn unpriced_diagnosis_groups_unpriced_parts_and_splits_reasons() {
    let mut records = diverse_records();
    // 同一 (unknown-model, official) 里再塞一条自带费用：只应统计未定价那部分。
    let mut native_same = rec(
        "2026-08-11T10:00:00Z",
        Source::Codex,
        "unknown-model",
        "official",
        "",
        "s5-native",
        99,
    );
    native_same.native_cost = Some(1.25);
    records.push(native_same);
    // 同一空模型名、不同 provider：应拆成两行结构性记录。
    let empty_other = rec(
        "2026-08-16T10:00:00Z",
        Source::Factory,
        "",
        "openai",
        "/proj/b",
        "s7",
        12,
    );
    records.push(empty_other);
    // 另一来源、同一 (空模型, anthropic)：来源列表合并。
    let empty_other_source = rec(
        "2026-08-16T11:00:00Z",
        Source::CursorAgent,
        "",
        "anthropic",
        "/proj/b",
        "s8",
        8,
    );
    records.push(empty_other_source);

    let prices = diverse_prices();
    let mem = aggregate::unpriced_diagnosis(&records, &prices);
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    let sql_raw = query::unpriced_diagnosis(&conn, &prices).unwrap();
    assert_eq!(sql_raw, mem);

    store::backfill_rollup(&conn).unwrap();
    let sql_rollup = query::unpriced_diagnosis(&conn, &prices).unwrap();
    assert_eq!(sql_rollup, mem);

    let pricable: Vec<_> = mem
        .iter()
        .filter(|row| row.reason == UnpricedReason::Pricable)
        .collect();
    let structural: Vec<_> = mem
        .iter()
        .filter(|row| row.reason == UnpricedReason::StructurallyUnbillable)
        .collect();
    assert_eq!(pricable.len(), 1);
    assert_eq!(pricable[0].model, "unknown-model");
    assert_eq!(pricable[0].provider, "official");
    assert_eq!(pricable[0].sources, vec!["codex".to_string()]);
    assert_eq!(pricable[0].total_tokens, 30);
    assert_eq!(pricable[0].record_count, 1);

    assert_eq!(structural.len(), 2);
    let anthropic = structural
        .iter()
        .find(|row| row.provider == "anthropic")
        .expect("anthropic 结构性分组");
    assert_eq!(anthropic.model, "");
    assert_eq!(
        anthropic.sources,
        vec!["cursor_agent".to_string(), "factory".to_string()]
    );
    assert_eq!(anthropic.total_tokens, 48);
    assert_eq!(anthropic.record_count, 2);
    let openai = structural
        .iter()
        .find(|row| row.provider == "openai")
        .expect("openai 结构性分组");
    assert_eq!(openai.model, "");
    assert_eq!(openai.sources, vec!["factory".to_string()]);
    assert_eq!(openai.total_tokens, 12);
    assert_eq!(openai.record_count, 1);

    let mut filled = prices.clone();
    filled.prices.push(PriceEntry {
        model: "unknown-model".into(),
        provider: None,
        input: 0.001,
        output: 0.0,
        cache_read: 0.0,
        cache_creation: 0.0,
        origin: PriceOrigin::User,
        ..Default::default()
    });
    let after = query::unpriced_diagnosis(&conn, &filled).unwrap();
    assert_eq!(after, aggregate::unpriced_diagnosis(&records, &filled));
    assert!(after
        .iter()
        .all(|row| row.reason == UnpricedReason::StructurallyUnbillable));
    assert_eq!(after.len(), 2);
}

#[test]
fn unpriced_diagnosis_attaches_signature_candidate_without_pricing_usage() {
    let mut record = rec(
        "2026-08-16T10:00:00Z",
        Source::Claude,
        "claude-4.6-sonnet",
        "anthropic",
        "/proj/a",
        "s-candidate",
        80,
    );
    record.input_tokens = 80;
    let prices = PriceTable {
        prices: vec![PriceEntry {
            model: "claude-sonnet-4-6".into(),
            provider: None,
            input: 3.0 / 1_000_000.0,
            output: 15.0 / 1_000_000.0,
            cache_read: 0.3 / 1_000_000.0,
            cache_creation: 3.75 / 1_000_000.0,
            origin: PriceOrigin::Snapshot,
            ..Default::default()
        }],
    };
    let mem = aggregate::unpriced_diagnosis(&[record.clone()], &prices);
    assert_eq!(mem.len(), 1);
    assert_eq!(mem[0].reason, UnpricedReason::Pricable);
    let candidate = mem[0]
        .candidate
        .as_ref()
        .expect("签名兼容快照应出现在可补组上");
    assert_eq!(candidate.model, "claude-sonnet-4-6");
    assert_eq!(candidate.origin, PriceOrigin::Snapshot);
    assert!((candidate.input - 3.0 / 1_000_000.0).abs() < 1e-12);

    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &[record.clone()]).unwrap();
    let sql = query::unpriced_diagnosis(&conn, &prices).unwrap();
    assert_eq!(sql, mem);

    // 消耗记录取价仍关闭签名匹配：精确名对不上就保持 unpriced。
    let overview = query::overview(&conn, &Filter::default(), &prices).unwrap();
    assert!(overview.unpriced);
    assert_eq!(overview.cost, None);

    let mut filled = prices.clone();
    filled.prices.push(PriceEntry {
        model: "claude-4.6-sonnet".into(),
        provider: Some("anthropic".into()),
        input: 3.0 / 1_000_000.0,
        output: 15.0 / 1_000_000.0,
        cache_read: 0.3 / 1_000_000.0,
        cache_creation: 3.75 / 1_000_000.0,
        origin: PriceOrigin::User,
        ..Default::default()
    });
    let after = query::unpriced_diagnosis(&conn, &filled).unwrap();
    assert!(after.is_empty());
    let priced = query::overview(&conn, &Filter::default(), &filled).unwrap();
    assert!(!priced.unpriced);
    assert!(priced.cost.is_some());
}

fn claude_snapshot_prices() -> PriceTable {
    PriceTable {
        prices: vec![PriceEntry {
            model: "claude-sonnet-4-5".into(),
            provider: None,
            input: 3e-6,
            output: 15e-6,
            cache_read: 0.3e-6,
            cache_creation: 3.75e-6,
            origin: PriceOrigin::Snapshot,
            ..Default::default()
        }],
    }
}

#[test]
fn sql_one_hour_cache_creation_matches_apply_and_ccusage_default() {
    let mut record = rec(
        "2026-04-01T10:00:08Z",
        Source::Claude,
        "claude-sonnet-4-5",
        "",
        "/Users/example/app",
        "sess-cache-1h",
        0,
    );
    record.input_tokens = 100;
    record.output_tokens = 50;
    record.cache_creation_tokens = 2000;
    record.cache_creation_1h_tokens = 500;
    record.total_tokens = 2150;
    let prices = claude_snapshot_prices();
    let expected = derive_cost(&record, &prices).amount.unwrap();
    // 100*3e-6 + 50*15e-6 + 1500*3.75e-6 + 500*(2*3e-6) = 0.009675
    assert!((expected - 0.009675).abs() < 1e-12);
    let without_split = {
        let mut flat = record.clone();
        flat.cache_creation_1h_tokens = 0;
        derive_cost(&flat, &prices).amount.unwrap()
    };
    // 修前把 1h 也按 5m 单价：2000*3.75e-6，少计 500*(6e-6-3.75e-6)=0.001125
    assert!((without_split - 0.00855).abs() < 1e-12);

    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, std::slice::from_ref(&record)).unwrap();
    store::rebuild_rollup(&conn).unwrap();
    conn.execute("UPDATE rollup_state SET ready = 1 WHERE id = 1", [])
        .unwrap();
    let dto = query::overview(&conn, &Filter::default(), &prices).unwrap();
    assert!((dto.cost.unwrap() - expected).abs() < 1e-12);
    assert_eq!(dto.cache_creation_tokens, 2000);
}

#[test]
fn sql_above_200k_is_marginal_per_record_not_on_rolled_sum() {
    let prices = PriceTable {
        prices: vec![PriceEntry {
            model: "claude-sonnet-4-5".into(),
            provider: None,
            input: 3e-6,
            output: 15e-6,
            cache_read: 0.0,
            cache_creation: 0.0,
            input_above_200k: 6e-6,
            origin: PriceOrigin::Snapshot,
            ..Default::default()
        }],
    };
    let mut long = rec(
        "2026-04-01T10:00:00Z",
        Source::Claude,
        "claude-sonnet-4-5",
        "",
        "/p",
        "s-long",
        0,
    );
    long.input_tokens = 250_000;
    long.output_tokens = 10;
    long.total_tokens = 250_010;
    let expected_long = 200_000.0 * 3e-6 + 50_000.0 * 6e-6 + 10.0 * 15e-6;
    assert!((derive_cost(&long, &prices).amount.unwrap() - expected_long).abs() < 1e-12);
    let linear = 250_000.0 * 3e-6 + 10.0 * 15e-6;
    assert!(linear < expected_long);

    let mut a = rec(
        "2026-04-02T10:00:00Z",
        Source::Claude,
        "claude-sonnet-4-5",
        "",
        "/p",
        "s-split",
        0,
    );
    a.input_tokens = 150_000;
    a.total_tokens = 150_000;
    let mut b = a.clone();
    b.occurred_at = "2026-04-02T11:00:00Z".into();
    b.session_id = "s-split-b".into();

    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &[long, a, b]).unwrap();
    store::rebuild_rollup(&conn).unwrap();
    conn.execute("UPDATE rollup_state SET ready = 1 WHERE id = 1", [])
        .unwrap();

    let long_dto = query::overview(
        &conn,
        &Filter {
            from: Some("2026-04-01T00:00:00Z".into()),
            to: Some("2026-04-01T23:59:59Z".into()),
            ..Filter::default()
        },
        &prices,
    )
    .unwrap();
    assert!((long_dto.cost.unwrap() - expected_long).abs() < 1e-9);

    let split_dto = query::overview(
        &conn,
        &Filter {
            from: Some("2026-04-02T00:00:00Z".into()),
            to: Some("2026-04-02T23:59:59Z".into()),
            ..Filter::default()
        },
        &prices,
    )
    .unwrap();
    // 两笔各 150k，合计 300k，但不应按聚合后的 300k 走 above 档。
    let expected_split = 300_000.0 * 3e-6;
    assert!((split_dto.cost.unwrap() - expected_split).abs() < 1e-9);
    assert_eq!(split_dto.input_tokens, 300_000);
}

#[test]
fn long_context_sql_threshold_matches_pricing_crate() {
    assert_eq!(
        crate::rollup_source::LONG_CONTEXT_SQL,
        pricing::LONG_CONTEXT_THRESHOLD
    );
}

#[test]
fn ccusage_daily_json_matches_ccusage_shape_and_excludes_reasoning() {
    let local_time = |day, hour| {
        chrono::NaiveDate::from_ymd_opt(2026, 8, day)
            .unwrap()
            .and_hms_opt(hour, 0, 0)
            .unwrap()
            .and_local_timezone(chrono::Local)
            .single()
            .unwrap()
            .to_utc()
            .to_rfc3339()
    };
    let mut morning = rec(
        &local_time(1, 10),
        Source::Claude,
        "claude-sonnet-4",
        "anthropic",
        "/proj/a",
        "s1",
        0,
    );
    morning.input_tokens = 10;
    morning.output_tokens = 4;
    morning.cache_creation_tokens = 2;
    morning.cache_read_tokens = 3;
    morning.reasoning_tokens = 7;
    morning.total_tokens = 26;
    morning.native_cost = Some(0.11);

    let mut afternoon = rec(
        &local_time(1, 18),
        Source::Claude,
        "claude-opus-4",
        "anthropic",
        "/proj/a",
        "s2",
        0,
    );
    afternoon.input_tokens = 5;
    afternoon.output_tokens = 1;
    afternoon.cache_creation_tokens = 0;
    afternoon.cache_read_tokens = 1;
    afternoon.reasoning_tokens = 9;
    afternoon.total_tokens = 16;
    afternoon.native_cost = Some(0.04);

    let mut next_day = rec(
        &local_time(2, 12),
        Source::Codex,
        "gpt-5.1-codex",
        "official",
        "/proj/b",
        "s3",
        0,
    );
    next_day.input_tokens = 8;
    next_day.output_tokens = 2;
    next_day.total_tokens = 10;
    next_day.native_cost = Some(0.02);

    let records = vec![morning, afternoon, next_day];
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    let prices = PriceTable::default();
    let report = query::ccusage_daily(&conn, &Filter::default(), &prices).unwrap();
    let json = query::ccusage_daily_json(&conn, &Filter::default(), &prices).unwrap();
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();

    assert_eq!(report.daily.len(), 2);
    assert_eq!(report.daily[0].date, "2026-08-01");
    assert_eq!(report.daily[0].input_tokens, 15);
    assert_eq!(report.daily[0].output_tokens, 5);
    assert_eq!(report.daily[0].cache_creation_tokens, 2);
    assert_eq!(report.daily[0].cache_read_tokens, 4);
    assert_eq!(
        report.daily[0].total_tokens, 26,
        "ccusage totalTokens excludes reasoning"
    );
    assert!((report.daily[0].total_cost - 0.15).abs() < 1e-12);
    assert_eq!(
        report.daily[0].models_used,
        vec!["claude-opus-4".to_string(), "claude-sonnet-4".to_string()]
    );
    assert_eq!(report.daily[0].model_breakdowns.len(), 2);
    assert_eq!(report.daily[1].date, "2026-08-02");
    assert_eq!(report.daily[1].total_tokens, 10);
    assert_eq!(report.totals.input_tokens, 23);
    assert_eq!(report.totals.output_tokens, 7);
    assert_eq!(report.totals.cache_creation_tokens, 2);
    assert_eq!(report.totals.cache_read_tokens, 4);
    assert_eq!(report.totals.total_tokens, 36);
    assert!((report.totals.total_cost - 0.17).abs() < 1e-12);

    assert!(value.get("daily").is_some());
    assert!(value.get("totals").is_some());
    assert!(value["daily"][0].get("inputTokens").is_some());
    assert!(value["daily"][0].get("cacheCreationTokens").is_some());
    assert!(value["daily"][0].get("modelsUsed").is_some());
    assert!(value["daily"][0].get("modelBreakdowns").is_some());
    assert!(value["daily"][0]["modelBreakdowns"][0]
        .get("modelName")
        .is_some());
    assert!(value["totals"].get("totalCost").is_some());
    assert!(value["totals"].get("totalTokens").is_some());
    assert!(
        value["daily"][0].get("reasoningTokens").is_none(),
        "ccusage daily JSON has no reasoningTokens field"
    );

    let claude_only = query::ccusage_daily(
        &conn,
        &Filter {
            sources: vec!["claude".into()],
            ..Filter::default()
        },
        &prices,
    )
    .unwrap();
    assert_eq!(claude_only.daily.len(), 1);
    assert_eq!(claude_only.daily[0].date, "2026-08-01");
    assert_eq!(claude_only.totals.total_tokens, 26);
    assert_eq!(claude_only.totals.input_tokens, 15);
}

#[test]
fn overview_bundle_matches_individual_queries_with_cursor_overlay_and_budget() {
    use crate::domain::{CursorUsageEvent, OverviewBundleRequest};

    let conn = store::open_memory().unwrap();
    let records = diverse_records();
    store::insert_records(&conn, &records).unwrap();
    store::rebuild_rollup(&conn).unwrap();

    // Seed Cursor account usage events to verify overlays in trend, heatmap, projects, weekly window, and summary.
    let cursor_events = vec![
        CursorUsageEvent {
            occurred_at: "2026-08-15T10:00:00.000Z".to_string(),
            model: "claude-opus-4".to_string(),
            input_tokens: 1_000,
            output_tokens: 500,
            cache_read_tokens: 200,
            cache_creation_tokens: 0,
            is_headless: false,
        },
        CursorUsageEvent {
            occurred_at: "2026-08-16T14:00:00.000Z".to_string(),
            model: "gpt-5".to_string(),
            input_tokens: 800,
            output_tokens: 200,
            cache_read_tokens: 0,
            cache_creation_tokens: 100,
            is_headless: true,
        },
    ];
    store::upsert_cursor_account_events(&conn, &cursor_events).unwrap();
    store::set_cursor_account_as_of(&conn, "2026-08-17T12:00:00.000Z").unwrap();

    let prices = diverse_prices();
    let budget_config = BudgetConfig {
        monthly_usd: Some(50.0),
        ..Default::default()
    };
    let current_filter = Filter {
        from: Some("2026-08-15T00:00:00.000Z".to_string()),
        to: Some("2026-08-17T23:59:59.999Z".to_string()),
        ..Filter::default()
    };
    let previous_filter = Filter {
        from: Some("2026-08-12T00:00:00.000Z".to_string()),
        to: Some("2026-08-14T23:59:59.999Z".to_string()),
        ..Filter::default()
    };
    let heatmap_filter = Filter {
        from: Some("2026-08-01T00:00:00.000Z".to_string()),
        to: Some("2026-08-17T23:59:59.999Z".to_string()),
        ..Filter::default()
    };
    let now_utc = Utc.with_ymd_and_hms(2026, 8, 17, 12, 0, 0).unwrap();
    let now_local = now_utc.with_timezone(&Local);

    let req = OverviewBundleRequest {
        filter: current_filter.clone(),
        previous_filter: Some(previous_filter.clone()),
        heatmap_filter: heatmap_filter.clone(),
        grain: "week".to_string(),
        top_sessions_limit: Some(8),
        include_options: true,
        token_basis: None,
    };

    let bundle =
        query::overview_bundle(&conn, &req, &prices, &budget_config, now_utc, now_local).unwrap();

    assert_eq!(bundle.options, Some(query::filter_options(&conn).unwrap()));
    assert_eq!(
        bundle.overview,
        query::overview(&conn, &current_filter, &prices).unwrap()
    );
    assert_eq!(
        bundle.previous,
        Some(query::overview(&conn, &previous_filter, &prices).unwrap())
    );
    assert_eq!(
        bundle.trend,
        query::trend(&conn, &current_filter, &prices, "week").unwrap()
    );
    assert_eq!(
        bundle.heatmap,
        query::trend(&conn, &heatmap_filter, &prices, "day").unwrap()
    );
    assert_eq!(
        bundle.models,
        query::breakdown(&conn, &current_filter, &prices, "model").unwrap()
    );
    assert_eq!(
        bundle.projects,
        query::breakdown(&conn, &current_filter, &prices, "project").unwrap()
    );
    assert_eq!(
        bundle.sessions,
        query::top_sessions(&conn, &current_filter, &prices, 8).unwrap()
    );
    assert_eq!(
        bundle.billing_windows,
        query::billing_windows(&conn, &current_filter, &prices, now_utc).unwrap()
    );
    assert_eq!(
        bundle.cursor_account_usage,
        crate::cursor_account::load_summary_filtered(&conn, Some(&current_filter)).unwrap()
    );
    assert_eq!(
        bundle.budget_status,
        budget::status(&conn, &prices, &budget_config, now_local).unwrap()
    );
    assert_eq!(bundle.cursor_account_usage.event_count, 2);

    // Optional fields omitted when requested; default top_sessions_limit = 8.
    let minimal_req = OverviewBundleRequest {
        filter: Filter::default(),
        previous_filter: None,
        heatmap_filter,
        grain: "day".to_string(),
        top_sessions_limit: None,
        include_options: false,
        token_basis: None,
    };
    let minimal = query::overview_bundle(
        &conn,
        &minimal_req,
        &prices,
        &budget_config,
        now_utc,
        now_local,
    )
    .unwrap();
    assert!(minimal.options.is_none());
    assert!(minimal.previous.is_none());
    assert!(minimal.sessions.len() <= 8);
}

#[test]
fn overview_bundle_reflects_updated_prices_and_cleared_cursor_cache_on_same_connection() {
    use crate::domain::{CursorUsageEvent, OverviewBundleRequest};

    let conn = store::open_memory().unwrap();
    let mut record = rec(
        "2026-08-15T10:00:00.000Z",
        Source::Codex,
        "custom-model",
        "openai",
        "/proj/price",
        "s-price",
        1_000_000,
    );
    record.input_tokens = 1_000_000;
    record.output_tokens = 0;
    record.cache_read_tokens = 0;
    record.cache_creation_tokens = 0;
    record.reasoning_tokens = 0;
    record.total_tokens = 1_000_000;
    record.native_cost = None;
    store::insert_records(&conn, &[record]).unwrap();
    store::rebuild_rollup(&conn).unwrap();

    store::upsert_cursor_account_events(
        &conn,
        &[CursorUsageEvent {
            occurred_at: "2026-08-15T11:00:00.000Z".to_string(),
            model: "custom-model".to_string(),
            input_tokens: 500_000,
            output_tokens: 0,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            is_headless: false,
        }],
    )
    .unwrap();
    store::set_cursor_account_as_of(&conn, "2026-08-15T12:00:00.000Z").unwrap();

    let now_utc = Utc.with_ymd_and_hms(2026, 8, 15, 12, 0, 0).unwrap();
    let now_local = now_utc.with_timezone(&Local);
    let req = OverviewBundleRequest {
        filter: Filter::default(),
        previous_filter: None,
        heatmap_filter: Filter::default(),
        grain: "day".to_string(),
        top_sessions_limit: Some(8),
        include_options: false,
        token_basis: None,
    };
    let budget_config = BudgetConfig {
        monthly_usd: Some(20.0),
        ..Default::default()
    };

    let price_v1 = PriceTable {
        prices: vec![PriceEntry {
            model: "custom-model".to_string(),
            provider: None,
            input: 2.0 / 1_000_000.0,
            output: 0.0,
            cache_read: 0.0,
            cache_creation: 0.0,
            cache_creation_1h: 0.0,
            input_above_200k: 0.0,
            output_above_200k: 0.0,
            cache_read_above_200k: 0.0,
            cache_creation_above_200k: 0.0,
            cache_creation_1h_above_200k: 0.0,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    };
    let first =
        query::overview_bundle(&conn, &req, &price_v1, &budget_config, now_utc, now_local).unwrap();
    assert!((first.overview.cost.unwrap() - 2.0).abs() < 1e-9);
    assert!((first.budget_status.month_to_date_cost - 2.0).abs() < 1e-9);
    assert_eq!(first.cursor_account_usage.event_count, 1);
    assert!(first
        .billing_windows
        .weekly
        .iter()
        .any(|w| w.source == "cursor"));

    let mut price_v2 = price_v1;
    price_v2.prices[0].input = 5.0 / 1_000_000.0;
    crate::cursor_account::clear_cache(&conn).unwrap();

    let second =
        query::overview_bundle(&conn, &req, &price_v2, &budget_config, now_utc, now_local).unwrap();
    assert!((second.overview.cost.unwrap() - 5.0).abs() < 1e-9);
    assert!((second.models[0].cost.unwrap() - 5.0).abs() < 1e-9);
    assert!((second.sessions[0].cost.unwrap() - 5.0).abs() < 1e-9);
    assert!((second.budget_status.month_to_date_cost - 5.0).abs() < 1e-9);
    assert_eq!(second.cursor_account_usage.event_count, 0);
    assert!(second
        .billing_windows
        .weekly
        .iter()
        .all(|w| w.source != "cursor"));
}

#[test]
fn sql_overview_does_not_multiply_rows_on_duplicate_or_case_colliding_prices() {
    let mut priced = rec(
        "2026-08-15T10:00:00Z",
        Source::Claude,
        "glm-4.5",
        "",
        "/proj/a",
        "s1",
        0,
    );
    priced.input_tokens = 1_000_000;
    priced.output_tokens = 1_000_000;
    priced.total_tokens = 2_000_000;

    let mut native = rec(
        "2026-08-15T11:00:00Z",
        Source::Claude,
        "glm-4.5",
        "anthropic",
        "/proj/a",
        "s2",
        0,
    );
    native.input_tokens = 500_000;
    native.total_tokens = 500_000;
    native.native_cost = Some(1.25);

    let records = vec![priced, native];
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    store::backfill_rollup(&conn).unwrap();

    // 刻意构造大小写冲突 + 同键重复价目（模拟旧脏快照或用户重复录入）。
    let duplicate_prices = PriceTable {
        prices: vec![
            PriceEntry {
                model: "glm-4.5".into(),
                provider: None,
                input: 6e-7,
                output: 2.2e-6,
                origin: PriceOrigin::User,
                ..Default::default()
            },
            PriceEntry {
                model: "GLM-4.5".into(),
                provider: None,
                input: 0.055,
                output: 0.2,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
            PriceEntry {
                model: "glm-4.5".into(),
                provider: Some("anthropic".into()),
                input: 1e-6,
                output: 1e-6,
                origin: PriceOrigin::User,
                ..Default::default()
            },
            PriceEntry {
                model: "GLM-4.5".into(),
                provider: Some("Anthropic".into()),
                input: 9e-6,
                output: 9e-6,
                origin: PriceOrigin::User,
                ..Default::default()
            },
        ],
    };

    let sql = query::overview(&conn, &Filter::default(), &duplicate_prices).unwrap();
    let mem = aggregate::overview(&records, &Filter::default(), &duplicate_prices);
    assert_eq!(sql.total_tokens, 2_500_000);
    assert_eq!(sql.total_tokens, mem.total_tokens);
    // 1M * 6e-7 + 1M * 2.2e-6 + 1.25 native = 4.05
    assert_opt_f64_eq(sql.cost, Some(4.05));
    assert_opt_f64_eq(sql.cost, mem.cost);
    assert_overview_cost_split_eq(&sql, &mem, "duplicate prices");

    // 内置快照下同样不得翻倍或命中天价脏单价。
    let effective =
        crate::litellm::merge(&PriceTable::default(), &crate::litellm::bundled_snapshot());
    let bundled_sql = query::overview(&conn, &Filter::default(), &effective).unwrap();
    let bundled_mem = aggregate::overview(&records, &Filter::default(), &effective);
    assert_eq!(bundled_sql.total_tokens, 2_500_000);
    assert_opt_f64_eq(bundled_sql.cost, Some(4.05));
    assert_opt_f64_eq(bundled_sql.cost, bundled_mem.cost);
    assert_overview_cost_split_eq(&bundled_sql, &bundled_mem, "bundled snapshot glm-4.5");
}

#[test]
fn sql_queries_match_memory_for_prefixed_dated_and_hyphen_version_models() {
    let mut prefixed = rec(
        "2026-08-15T10:00:00Z",
        Source::Opencode,
        "anthropic/claude-sonnet-4-6",
        "",
        "/proj/a",
        "s1",
        0,
    );
    prefixed.input_tokens = 1_000_000;
    prefixed.total_tokens = 1_000_000;

    let mut dated = rec(
        "2026-08-15T11:00:00Z",
        Source::Claude,
        "openrouter/anthropic/claude-sonnet-4-6-20250929",
        "openrouter",
        "/proj/a",
        "s2",
        0,
    );
    dated.input_tokens = 1_000_000;
    dated.total_tokens = 1_000_000;

    let mut hyphen_ver = rec(
        "2026-08-15T12:00:00Z",
        Source::Warp,
        "claude-4-5-sonnet",
        "warp",
        "/proj/a",
        "s3",
        0,
    );
    hyphen_ver.input_tokens = 1_000_000;
    hyphen_ver.total_tokens = 1_000_000;

    let records = vec![prefixed, dated, hyphen_ver];
    let prices = PriceTable {
        prices: vec![
            PriceEntry {
                model: "claude-sonnet-4-6".into(),
                provider: Some("openrouter".into()),
                input: 5.0 / 1_000_000.0,
                origin: PriceOrigin::User,
                ..Default::default()
            },
            PriceEntry {
                model: "claude-sonnet-4-6".into(),
                provider: None,
                input: 3.0 / 1_000_000.0,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
            PriceEntry {
                model: "claude-4.5-sonnet".into(),
                provider: None,
                input: 4.0 / 1_000_000.0,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
        ],
    };

    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();

    for ready in [false, true] {
        if ready {
            store::backfill_rollup(&conn).unwrap();
        }
        let sql_ov = query::overview(&conn, &Filter::default(), &prices).unwrap();
        let mem_ov = aggregate::overview(&records, &Filter::default(), &prices);
        assert!(
            !sql_ov.unpriced,
            "ready={ready} 所有归一命中模型都不应标未定价"
        );
        // 3.0 (snapshot) + 5.0 (user openrouter exact) + 4.0 (snapshot hyphen->dot) = 12.0
        assert_opt_f64_eq(sql_ov.cost, Some(12.0));
        assert_opt_f64_eq(sql_ov.cost, mem_ov.cost);
        assert_overview_cost_split_eq(&sql_ov, &mem_ov, &format!("normalized ready={ready}"));

        let sql_ud = query::unpriced_diagnosis(&conn, &prices).unwrap();
        let mem_ud = aggregate::unpriced_diagnosis(&records, &prices);
        assert!(sql_ud.is_empty(), "ready={ready} 不应再出现误报未定价");
        assert_eq!(sql_ud, mem_ud);
    }
}

#[test]
fn classify_provider_channel_handles_case_and_model_family_providers() {
    use crate::domain::{classify_provider_channel, ProviderChannel};

    assert_eq!(classify_provider_channel(""), ProviderChannel::Unlabeled);
    assert_eq!(
        classify_provider_channel("（未标注）"),
        ProviderChannel::Unlabeled
    );
    for official in [
        "anthropic",
        "Anthropic",
        "OpenAI",
        "deepseek",
        "deepseek-official",
        "moonshot",
        "qwen",
        "meta",
        "mistral",
        "cognition",
        "codex_local_access",
    ] {
        assert_eq!(
            classify_provider_channel(official),
            ProviderChannel::Official,
            "{official} should be official"
        );
    }
    for relay in ["openrouter", "cpaApi", "subapi", "custom-proxy"] {
        assert_eq!(
            classify_provider_channel(relay),
            ProviderChannel::Relay,
            "{relay} should be relay"
        );
    }
}

#[test]
fn provider_analytics_aggregates_channels_timing_models_and_trend_across_rollup_modes() {
    use crate::domain::ProviderChannel;

    let mut r1 = rec(
        "2026-08-10T10:00:00Z",
        Source::Claude,
        "claude-sonnet-4",
        "anthropic",
        "/work/a",
        "s1",
        1000,
    );
    r1.input_tokens = 200;
    r1.output_tokens = 200;
    r1.cache_read_tokens = 600;
    r1.total_tokens = 1000;
    r1.native_cost = Some(2.0);
    r1.ttft_ms = Some(500);
    r1.decode_ms = Some(2000); // 200 / 2s = 100 tok/s

    let mut r2 = rec(
        "2026-08-11T10:00:00Z",
        Source::Opencode,
        "deepseek-v3",
        "deepseek",
        "/work/a",
        "s2",
        500,
    );
    r2.input_tokens = 300;
    r2.output_tokens = 200;
    r2.total_tokens = 500;
    r2.native_cost = Some(0.5);
    r2.ttft_ms = Some(1000);
    r2.decode_ms = Some(1000); // 200 / 1s = 200 tok/s

    let mut r3 = rec(
        "2026-08-11T12:00:00Z",
        Source::Opencode,
        "gpt-5",
        "openrouter",
        "/work/b",
        "s3",
        400,
    );
    r3.input_tokens = 200;
    r3.output_tokens = 200;
    r3.total_tokens = 400;
    r3.ttft_ms = Some(800_000); // 超出 600s 护栏，应被剔除
    r3.decode_ms = Some(50); // 低于 200ms 护栏，应被剔除

    let mut r4 = rec(
        "2026-08-11T15:00:00Z",
        Source::Codex,
        "gpt-5",
        "",
        "/work/b",
        "s4",
        100,
    );
    r4.input_tokens = 100;
    r4.total_tokens = 100;

    let records = vec![r1, r2, r3, r4];
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    let prices = PriceTable::default();

    for ready in [false, true] {
        if ready {
            store::backfill_rollup(&conn).unwrap();
        }
        let dto = query::provider_analytics(&conn, &Filter::default(), &prices, "day").unwrap();
        assert_eq!(dto.summary.provider_count, 4, "ready={ready}");
        assert_eq!(dto.summary.call_count, 4, "ready={ready}");
        assert_eq!(dto.summary.session_count, 4, "ready={ready}");
        assert_eq!(dto.summary.total_tokens, 2000, "ready={ready}");
        assert_opt_f64_eq(dto.summary.cost, Some(2.5));
        assert_eq!(dto.summary.unpriced_count, 2, "ready={ready}");
        assert_eq!(dto.summary.channels.len(), 3, "ready={ready}");

        let official = dto
            .summary
            .channels
            .iter()
            .find(|c| c.channel == ProviderChannel::Official)
            .unwrap();
        assert_eq!(official.provider_count, 2); // anthropic + deepseek
        assert_eq!(official.total_tokens, 1500);
        assert_opt_f64_eq(official.cost, Some(2.5));

        let relay = dto
            .summary
            .channels
            .iter()
            .find(|c| c.channel == ProviderChannel::Relay)
            .unwrap();
        assert_eq!(relay.provider_count, 1); // openrouter
        assert_eq!(relay.total_tokens, 400);

        let anthropic = dto
            .by_provider
            .iter()
            .find(|r| r.provider == "anthropic")
            .unwrap();
        assert_eq!(anthropic.channel, ProviderChannel::Official);
        assert_opt_f64_eq(anthropic.cache_hit_rate, Some(600.0 / 800.0));
        assert_opt_f64_eq(anthropic.timing.ttft_ms, Some(500.0));
        assert_opt_f64_eq(anthropic.timing.tokens_per_second, Some(100.0));
        assert_eq!(anthropic.top_models.len(), 1);
        assert_eq!(anthropic.top_models[0].name, "claude-sonnet-4");
        assert_eq!(anthropic.sources, vec!["claude"]);

        let openrouter = dto
            .by_provider
            .iter()
            .find(|r| r.provider == "openrouter")
            .unwrap();
        assert_eq!(openrouter.timing.ttft_ms, None);
        assert_eq!(openrouter.timing.tokens_per_second, None);
        assert_eq!(
            openrouter.timing.speed_absent_reason,
            Some(crate::domain::SpeedAbsentReason::DecodeBelowMin)
        );
        assert!(openrouter.speed_hist.is_empty());

        let unlabeled = dto
            .by_provider
            .iter()
            .find(|r| r.provider.is_empty())
            .unwrap();
        assert_eq!(unlabeled.display_name, "（未标注）");
        assert_eq!(unlabeled.channel, ProviderChannel::Unlabeled);
        assert_eq!(unlabeled.timing.tokens_per_second, None);
        assert_eq!(
            unlabeled.timing.speed_absent_reason,
            Some(crate::domain::SpeedAbsentReason::MissingStreamAnchors)
        );

        assert_eq!(dto.trend.len(), 2);
        assert_eq!(dto.trend[0].bucket, "2026-08-10");
        assert_eq!(dto.trend[0].token_values.get("anthropic"), Some(&1000));
        assert_opt_f64_eq(dto.trend[0].total_cost, Some(2.0));
        assert_eq!(dto.trend[1].bucket, "2026-08-11");
        assert_eq!(dto.trend[1].total_tokens, 1000);
    }
}

#[test]
fn usage_calls_page_sorted_orders_metrics_and_keeps_invalid_timings_last() {
    let mut fast = rec(
        "2026-08-10T10:00:00Z",
        Source::Dsh,
        "deepseek-v3",
        "deepseek",
        "/p",
        "s-fast",
        300,
    );
    fast.output_tokens = 200;
    fast.total_tokens = 300;
    fast.native_cost = Some(0.1);
    fast.ttft_ms = Some(300);
    fast.decode_ms = Some(1000); // 200 tok/s

    let mut slow = rec(
        "2026-08-10T11:00:00Z",
        Source::Dsh,
        "deepseek-v3",
        "deepseek",
        "/p",
        "s-slow",
        900,
    );
    slow.output_tokens = 200;
    slow.total_tokens = 900;
    slow.native_cost = Some(0.8);
    slow.ttft_ms = Some(1500);
    slow.decode_ms = Some(4000); // 50 tok/s

    let mut missing = rec(
        "2026-08-10T12:00:00Z",
        Source::Dsh,
        "deepseek-v3",
        "deepseek",
        "/p",
        "s-none",
        500,
    );
    missing.output_tokens = 50; // 低于 100 token 护栏
    missing.total_tokens = 500;
    missing.ttft_ms = Some(999_999); // 超出 600s 护栏
    missing.decode_ms = Some(500);

    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &[fast, slow, missing]).unwrap();
    let prices = PriceTable::default();

    let by_ttft_asc = query::usage_calls_page_sorted(
        &conn,
        &Filter::default(),
        &prices,
        1,
        10,
        Some("ttft"),
        Some("asc"),
    )
    .unwrap();
    assert_eq!(
        by_ttft_asc
            .rows
            .iter()
            .map(|r| r.session_id.as_str())
            .collect::<Vec<_>>(),
        vec!["s-fast", "s-slow", "s-none"]
    );

    let by_speed_desc = query::usage_calls_page_sorted(
        &conn,
        &Filter::default(),
        &prices,
        1,
        10,
        Some("speed"),
        Some("desc"),
    )
    .unwrap();
    assert_eq!(
        by_speed_desc
            .rows
            .iter()
            .map(|r| r.session_id.as_str())
            .collect::<Vec<_>>(),
        vec!["s-fast", "s-slow", "s-none"]
    );

    let by_cost_desc = query::usage_calls_page_sorted(
        &conn,
        &Filter::default(),
        &prices,
        1,
        10,
        Some("cost"),
        Some("desc"),
    )
    .unwrap();
    assert_eq!(
        by_cost_desc
            .rows
            .iter()
            .map(|r| r.session_id.as_str())
            .collect::<Vec<_>>(),
        vec!["s-slow", "s-fast", "s-none"]
    );

    let by_tokens_desc = query::usage_calls_page_sorted(
        &conn,
        &Filter::default(),
        &prices,
        1,
        10,
        Some("tokens"),
        Some("desc"),
    )
    .unwrap();
    assert_eq!(
        by_tokens_desc
            .rows
            .iter()
            .map(|r| r.session_id.as_str())
            .collect::<Vec<_>>(),
        vec!["s-slow", "s-none", "s-fast"]
    );
}
