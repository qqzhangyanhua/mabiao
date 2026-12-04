use crate::domain::{CostSource, PriceEntry, PriceOrigin, PriceTable, Source};
use crate::test_support::{rec, store};

fn prices() -> PriceTable {
    PriceTable {
        prices: vec![PriceEntry {
            model: "priced-model".into(),
            input: 0.25,
            cache_creation_1h: 0.5,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    }
}

fn row(
    file: &str,
    model: &str,
    input: i64,
    cache_creation: i64,
    cache_creation_1h: i64,
    native_cost: Option<f64>,
    service_tier: &str,
) -> crate::domain::UsageRecord {
    let mut record = rec(
        "2026-08-21T00:00:00Z",
        Source::Codex,
        model,
        "openai",
        "/workspace/app",
        "sess-cost",
        input,
    );
    record.source_file = file.into();
    record.input_tokens = input;
    record.cache_creation_tokens = cache_creation;
    record.cache_creation_1h_tokens = cache_creation_1h;
    record.native_cost = native_cost;
    record.service_tier = service_tier.into();
    record
}

#[test]
fn conversation_usage_page_prices_each_row_and_keeps_tier_or_one_hour_splits() {
    let conn = store::open_memory().unwrap();
    store::insert_records(
        &conn,
        &[
            row("a.jsonl", "priced-model", 4, 0, 0, None, ""),
            row("b.jsonl", "priced-model", 4, 0, 0, None, "fast"),
            row("c.jsonl", "priced-model", 0, 2, 2, None, ""),
            row("d.jsonl", "priced-model", 0, 2, 0, None, ""),
            row("e.jsonl", "priced-model", 4, 0, 0, None, ""),
            row("f.jsonl", "unknown-model", 4, 0, 0, None, ""),
            row("g.jsonl", "priced-model", 4, 0, 0, Some(4.5), "fast"),
        ],
    )
    .unwrap();

    let page = crate::conversation::usage_records_page_with_prices(
        &conn,
        "codex",
        "sess-cost",
        1,
        20,
        &prices(),
    )
    .unwrap();

    assert_eq!(page.total, 6, "完全相同的两行去重，档位或 1h 不同的行留下");
    let tiers: Vec<_> = page
        .rows
        .iter()
        .map(|record| record.service_tier.as_str())
        .collect();
    assert_eq!(tiers, ["", "fast", "", "", "", "fast"]);

    let standard = &page.rows[0];
    assert_eq!(standard.cost, Some(1.0));
    assert!(!standard.unpriced);
    assert_eq!(standard.cost_source, CostSource::User);
    assert!(!standard.speed_tier_unmet);

    let unmet = &page.rows[1];
    assert_eq!(unmet.cost, Some(1.0));
    assert!(!unmet.unpriced);
    assert_eq!(unmet.cost_source, CostSource::User);
    assert!(unmet.speed_tier_unmet);

    let one_hour = &page.rows[2];
    assert_eq!(one_hour.cost, Some(1.0));
    assert_eq!(one_hour.cache_creation_1h_tokens, 2);

    let zero = &page.rows[3];
    assert_eq!(zero.cost, Some(0.0));
    assert!(!zero.unpriced);

    let unpriced = &page.rows[4];
    assert_eq!(unpriced.cost, None);
    assert!(unpriced.unpriced);
    assert_eq!(unpriced.cost_source, CostSource::None);
    assert!(!unpriced.speed_tier_unmet);

    let native = &page.rows[5];
    assert_eq!(native.cost, Some(4.5));
    assert!(!native.unpriced);
    assert_eq!(native.cost_source, CostSource::Native);
    assert!(!native.speed_tier_unmet);
}
