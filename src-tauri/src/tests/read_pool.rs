use crate::test_support::*;
use crate::ReadPool;

/// 池化最危险的一处：换库时若只替换了池中一条连接，其余连接的文件句柄仍指向旧库，
/// 之后的查询会按轮询随机读到新旧两份数据——恢复备份后界面时对时错，极难排查。
/// 这条锁住「整池替换」这个不变量。
#[test]
fn replacing_the_pool_swaps_every_connection() {
    let dir = tempfile::tempdir().unwrap();
    let old_db = dir.path().join("old.sqlite");
    let new_db = dir.path().join("new.sqlite");
    let old_path = old_db.to_string_lossy().to_string();
    let new_path = new_db.to_string_lossy().to_string();

    let seed = |path: &str, tokens: i64| {
        let conn = store::open_db(path).unwrap();
        let mut record = rec(
            "2026-08-01T10:00:00Z",
            Source::Codex,
            "gpt-5.1-codex",
            "official",
            "/proj/a",
            "s1",
            tokens,
        );
        record.total_tokens = tokens;
        store::insert_records(&conn, &[record]).unwrap();
    };
    seed(&old_path, 100);
    seed(&new_path, 999);

    let pool = ReadPool::open(&old_path, 4).unwrap();
    let prices = PriceTable::default();
    let filter = Filter::default();

    // 取的次数要多于池大小，才能轮到每一条连接。
    let read_all = |pool: &ReadPool| {
        (0..12)
            .map(|_| {
                let conn = pool.get().unwrap();
                query::overview(&conn, &filter, &prices)
                    .unwrap()
                    .total_tokens
            })
            .collect::<Vec<_>>()
    };

    assert_eq!(read_all(&pool), vec![100; 12], "换库前每条连接都读旧库");

    pool.replace_all(|| store::open_readonly(&new_path))
        .unwrap();

    // 漏换任何一条，这里就会混进 100。
    assert_eq!(read_all(&pool), vec![999; 12], "换库后每条连接都必须读新库");
}

/// 池至少要有一条连接，否则 `get()` 会对空 slice 取模除零。
#[test]
fn pool_size_zero_still_yields_a_usable_connection() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("db.sqlite");
    let path = db.to_string_lossy().to_string();
    store::open_db(&path).unwrap();

    let pool = ReadPool::open(&path, 0).unwrap();
    let conn = pool.get().unwrap();
    assert_eq!(
        query::overview(&conn, &Filter::default(), &PriceTable::default())
            .unwrap()
            .total_tokens,
        0
    );
}

#[test]
fn price_snapshot_cache_evicts_and_rebuilds_from_disk_or_bundled_on_demand() {
    use crate::domain::{PriceEntry, PriceOrigin, PriceSnapshot};
    use crate::PriceSnapshotCache;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("litellm_prices.json");
    let cache = PriceSnapshotCache::new(path.clone());

    let bundled_count = cache.with_snapshot(|snapshot| snapshot.entries.len());
    assert!(bundled_count > 0, "按需加载应命中内置快照");
    assert!(cache.is_loaded());

    assert!(cache.evict(), "首次回收应释放内存中的价目快照");
    assert!(!cache.is_loaded());
    assert!(!cache.evict(), "已回收状态下重复回收应为幂等空操作");

    // 磁盘写入自定义快照后按需重建应读取磁盘版本。
    let custom = PriceSnapshot {
        as_of: "2026-12-06".to_string(),
        source: "litellm".to_string(),
        entries: vec![PriceEntry {
            model: "custom-rebuilt-model".to_string(),
            provider: None,
            input: 1e-6,
            output: 2e-6,
            cache_read: 0.0,
            cache_creation: 0.0,
            cache_creation_1h: 0.0,
            input_above_200k: 0.0,
            output_above_200k: 0.0,
            cache_read_above_200k: 0.0,
            cache_creation_above_200k: 0.0,
            cache_creation_1h_above_200k: 0.0,
            max_input_tokens: Some(128_000),
            alias_of: None,
            service_tiers: Default::default(),
            origin: PriceOrigin::Snapshot,
        }],
    };
    crate::litellm::save_snapshot(&path, &custom).unwrap();

    let rebuilt_models: Vec<String> = cache.with_snapshot(|snapshot| {
        snapshot
            .entries
            .iter()
            .map(|entry| entry.model.clone())
            .collect()
    });
    assert_eq!(rebuilt_models, vec!["custom-rebuilt-model".to_string()]);
    assert!(cache.is_loaded());
}

#[test]
fn read_pool_try_shrink_memory_skips_busy_slot_without_blocking() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("db.sqlite");
    let path = db.to_string_lossy().to_string();
    store::open_db(&path).unwrap();

    let pool = ReadPool::open(&path, 2).unwrap();
    let held = pool.get().unwrap();
    // 持有一条连接时调用非阻塞回收不得死锁或阻塞。
    pool.try_shrink_memory();
    drop(held);

    let conn = pool.get().unwrap();
    assert_eq!(
        query::overview(&conn, &Filter::default(), &PriceTable::default())
            .unwrap()
            .total_tokens,
        0
    );
}
