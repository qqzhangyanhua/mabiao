use crate::domain::{OverviewDto, ServiceTierRate, ServiceTiers};
use crate::test_support::*;

fn snapshot_target() -> PriceEntry {
    PriceEntry {
        model: "gpt-4o".into(),
        provider: None,
        input: 3e-6,
        output: 1.2e-5,
        cache_read: 0.3e-6,
        cache_creation: 3.75e-6,
        cache_creation_1h: 5e-6,
        input_above_200k: 6e-6,
        service_tiers: Some(ServiceTiers {
            fast: Some(ServiceTierRate {
                output: 3e-5,
                ..ServiceTierRate::default()
            }),
            ..ServiceTiers::default()
        }),
        max_input_tokens: Some(128_000),
        origin: PriceOrigin::Snapshot,
        ..Default::default()
    }
}

fn alias(model: &str, provider: Option<&str>, target: &str) -> PriceEntry {
    PriceEntry {
        model: model.into(),
        provider: provider.map(str::to_owned),
        input: 9.0,
        output: 9.0,
        cache_read: 9.0,
        cache_creation: 9.0,
        cache_creation_1h: 9.0,
        input_above_200k: 9.0,
        max_input_tokens: Some(1),
        alias_of: Some(target.into()),
        origin: PriceOrigin::User,
        ..Default::default()
    }
}

fn usage(model: &str, provider: &str, input: i64) -> UsageRecord {
    let mut record = rec(
        "2026-08-01T10:00:00Z",
        Source::Codex,
        model,
        provider,
        "/proj/a",
        "s-alias",
        input,
    );
    record.input_tokens = input;
    record
}

fn parity(records: Vec<UsageRecord>, prices: PriceTable) -> (OverviewDto, OverviewDto) {
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    store::rebuild_rollup(&conn).unwrap();
    let sql = query::overview(&conn, &Filter::default(), &prices).unwrap();
    let mem = aggregate::overview(&records, &Filter::default(), &prices);
    (sql, mem)
}

#[test]
fn alias_flat_price_table_matches_memory_parity() {
    let mut record = usage("My-GPT", "OpenRouter", 250_000);
    record.cache_creation_tokens = 100;
    record.cache_creation_1h_tokens = 40;
    record.total_tokens = 250_100;
    let prices = PriceTable {
        prices: vec![
            snapshot_target(),
            alias("my-gpt", Some("openrouter"), "gpt-4o"),
        ],
    };
    let conn = store::open_memory().unwrap();
    let records = vec![record];
    store::insert_records(&conn, &records).unwrap();
    store::rebuild_rollup(&conn).unwrap();
    let sql = query::overview(&conn, &Filter::default(), &prices).unwrap();
    let mem = aggregate::overview(&records, &Filter::default(), &prices);

    // 250_000 输入：20 万按 3e-6，超出按 6e-6 = 0.9。
    // 5 分钟缓存写 60 × 3.75e-6 + 1h 缓存写 40 × 5e-6 = 0.000425。
    assert_opt_f64_eq(sql.cost, Some(0.900425));
    assert_opt_f64_eq(mem.cost, Some(0.900425));
    assert!(!sql.unpriced);
    assert!(!mem.unpriced);
    assert_opt_f64_eq(sql.cost_sources.snapshot, Some(0.900425));
    assert_opt_f64_eq(mem.cost_sources.snapshot, Some(0.900425));
    assert_eq!(sql.cost_sources.user, None);
    assert_eq!(mem.cost_sources.user, None);

    let (input, origin, window): (f64, String, Option<i64>) = conn
        .query_row(
            "SELECT input, origin, max_input_tokens
             FROM price_rows
             WHERE model = 'my-gpt' AND provider = 'openrouter' AND service_tier = ''",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(input, 3e-6);
    assert_eq!(origin, "snapshot");
    assert_eq!(window, Some(128_000));
    let (fast_input, fast_output): (f64, f64) = conn
        .query_row(
            "SELECT input, output FROM price_rows
             WHERE model = 'my-gpt' AND provider = 'openrouter' AND service_tier = 'fast'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(fast_input, 3e-6);
    assert_eq!(fast_output, 3e-5);
}

#[test]
fn alias_user_override_beats_snapshot_parity() {
    let record = usage("my-gpt", "openrouter", 1_000_000);
    let prices = PriceTable {
        prices: vec![
            PriceEntry {
                model: "gpt-4o".into(),
                input: 1e-6,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
            PriceEntry {
                model: "gpt-4o".into(),
                input: 4e-6,
                origin: PriceOrigin::User,
                ..Default::default()
            },
            alias("my-gpt", Some("openrouter"), "gpt-4o"),
        ],
    };
    let (sql, mem) = parity(vec![record], prices);
    assert_opt_f64_eq(sql.cost, Some(4.0));
    assert_opt_f64_eq(mem.cost, Some(4.0));
    assert_opt_f64_eq(sql.cost_sources.user, Some(4.0));
    assert_opt_f64_eq(mem.cost_sources.user, Some(4.0));
    assert_eq!(sql.cost_sources.snapshot, None);
    assert!(!sql.unpriced);
}

#[test]
fn unresolved_alias_stays_unpriced_not_zero_parity() {
    let records = vec![
        usage("loop-a", "openrouter", 100),
        usage("other-provider", "anthropic", 100),
        usage("missing-target", "openrouter", 100),
    ];
    let prices = PriceTable {
        prices: vec![
            alias("loop-a", Some("openrouter"), "loop-b"),
            alias("loop-b", Some("openrouter"), "loop-a"),
            alias("other-provider", Some("openai"), "gpt-4o"),
            alias("missing-target", Some("openrouter"), "no-such-model"),
            snapshot_target(),
        ],
    };
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();
    store::rebuild_rollup(&conn).unwrap();
    let sql = query::overview(&conn, &Filter::default(), &prices).unwrap();
    let mem = aggregate::overview(&records, &Filter::default(), &prices);
    assert_eq!(sql.cost, None);
    assert_eq!(mem.cost, None);
    assert!(sql.unpriced);
    assert!(mem.unpriced);
    assert_eq!(sql.cost_sources.unpriced_records, 3);
    assert_eq!(mem.cost_sources.unpriced_records, 3);

    let parked: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM price_rows
             WHERE model IN ('loop-a', 'loop-b', 'missing-target')
                OR (model = 'other-provider' AND provider = 'anthropic')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(parked, 0);
    let (input, origin): (f64, String) = conn
        .query_row(
            "SELECT input, origin FROM price_rows
             WHERE model = 'other-provider' AND provider = 'openai' AND service_tier = ''",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(input, 3e-6);
    assert_eq!(origin, "snapshot");
}
