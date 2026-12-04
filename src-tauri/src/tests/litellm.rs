use crate::test_support::*;

// ---------- LiteLLM 价目快照 ----------

const LITELLM_RAW_SAMPLE: &str = r#"{
    "sample_spec": {"note": "占位，应被跳过"},
    "gpt-4o": {
        "litellm_provider": "openai",
        "mode": "chat",
        "input_cost_per_token": 2.5e-06,
        "output_cost_per_token": 1e-05,
        "cache_read_input_token_cost": 1.25e-06
    },
    "anthropic/claude-3-5-sonnet": {
        "litellm_provider": "anthropic",
        "mode": "chat",
        "input_cost_per_token": 3e-06,
        "output_cost_per_token": 1.5e-05,
        "cache_creation_input_token_cost": 3.75e-06,
        "cache_creation_input_token_cost_above_1hr": 6e-06,
        "input_cost_per_token_above_200k_tokens": 6e-06,
        "output_cost_per_token_above_200k_tokens": 2.25e-05
    },
    "claude-sonnet-4-5": {
        "litellm_provider": "anthropic",
        "mode": "chat",
        "input_cost_per_token": 3e-06,
        "output_cost_per_token": 1.5e-05,
        "cache_creation_input_token_cost": 3.75e-06,
        "cache_creation_input_token_cost_above_1hr": 6e-06,
        "input_cost_per_token_above_200k_tokens": 6e-06,
        "output_cost_per_token_above_200k_tokens": 2.25e-05,
        "cache_read_input_token_cost_above_200k_tokens": 6e-07,
        "cache_creation_input_token_cost_above_200k_tokens": 7.5e-06,
        "cache_creation_input_token_cost_above_1hr_above_200k_tokens": 1.2e-05
    },
    "claude-3-5-sonnet": {
        "litellm_provider": "anthropic",
        "mode": "chat",
        "input_cost_per_token": 3e-06,
        "output_cost_per_token": 1.5e-05
    },
    "text-embedding-3-small": {
        "litellm_provider": "openai",
        "mode": "embedding",
        "input_cost_per_token": 2e-08
    },
    "free-local-model": {
        "litellm_provider": "ollama",
        "mode": "chat",
        "input_cost_per_token": 0,
        "output_cost_per_token": 0
    }
}"#;

#[test]
fn litellm_snapshot_normalizes_upstream_and_skips_noise() {
    let snapshot = crate::litellm::parse_litellm_raw(LITELLM_RAW_SAMPLE, "2026-08-17")
        .expect("parse litellm sample");
    assert_eq!(snapshot.as_of, "2026-08-17");
    assert_eq!(snapshot.source, "litellm");

    let by_model: std::collections::HashMap<&str, &PriceEntry> = snapshot
        .entries
        .iter()
        .map(|e| (e.model.as_str(), e))
        .collect();

    // sample_spec、embedding 模式、纯零价条目都应被跳过。
    assert!(!by_model.contains_key("sample_spec"));
    assert!(!by_model.contains_key("text-embedding-3-small"));
    assert!(!by_model.contains_key("free-local-model"));

    // 归一后 provider 一律为空，充当按模型兜底。
    let gpt = by_model.get("gpt-4o").expect("gpt-4o present");
    assert_eq!(gpt.provider, None);
    assert_eq!(gpt.input, 2.5e-06);
    assert_eq!(gpt.output, 1e-05);
    assert_eq!(gpt.cache_read, 1.25e-06);

    // 同一模型同时有裸键与带前缀键时，只保留裸键那条（无 cache_creation）。
    let claude = by_model.get("claude-3-5-sonnet").expect("claude present");
    assert_eq!(claude.provider, None);
    assert_eq!(claude.cache_creation, 0.0);
    // 裸键没有 cache 分层字段，带前缀的那条被丢掉。
    let sonnet = by_model
        .get("claude-sonnet-4-5")
        .expect("sonnet 4.5 present");
    assert_eq!(sonnet.cache_creation, 3.75e-06);
    assert_eq!(sonnet.cache_creation_1h, 6e-06);
    assert_eq!(sonnet.input_above_200k, 6e-06);
    assert_eq!(sonnet.output_above_200k, 2.25e-05);
    assert_eq!(sonnet.cache_read_above_200k, 6e-07);
    assert_eq!(sonnet.cache_creation_above_200k, 7.5e-06);
    assert_eq!(sonnet.cache_creation_1h_above_200k, 1.2e-05);
    // 去重后每个模型只有一条。
    assert_eq!(
        snapshot
            .entries
            .iter()
            .filter(|e| e.model == "claude-3-5-sonnet")
            .count(),
        1
    );
}

#[test]
fn litellm_parse_extracts_tier_rates_and_ignores_legacy_max_tokens() {
    let raw = r#"{
        "gpt-5.4": {
            "mode": "chat",
            "input_cost_per_token": 2.5e-6,
            "output_cost_per_token": 1.5e-5,
            "cache_read_input_token_cost": 2.5e-7,
            "max_input_tokens": 1050000,
            "max_tokens": 128000,
            "max_output_tokens": 128000,
            "input_cost_per_token_priority": 5e-6,
            "output_cost_per_token_priority": 3e-5,
            "cache_read_input_token_cost_priority": 5e-7,
            "cache_creation_input_token_cost_priority": 6.25e-6,
            "cache_creation_input_token_cost_above_1hr_priority": 1e-5,
            "input_cost_per_token_above_200k_tokens_priority": 1e-5,
            "output_cost_per_token_above_200k_tokens_priority": 4.5e-5,
            "cache_read_input_token_cost_above_200k_tokens_priority": 1e-6,
            "cache_creation_input_token_cost_above_200k_tokens_priority": 1.25e-5,
            "cache_creation_input_token_cost_above_1hr_above_200k_tokens_priority": 2e-5,
            "input_cost_per_token_flex": 1.25e-6,
            "output_cost_per_token_flex": 7.5e-6,
            "cache_read_input_token_cost_flex": 1.3e-7,
            "input_cost_per_token_ultrafast": 6e-5,
            "output_cost_per_token_ultrafast": 3e-4,
            "cache_read_input_token_cost_ultrafast": 6e-6,
            "cache_creation_input_token_cost_ultrafast": 7.5e-5
        },
        "legacy-window-only": {
            "mode": "chat",
            "input_cost_per_token": 1e-6,
            "output_cost_per_token": 2e-6,
            "max_tokens": 8192,
            "max_output_tokens": 4096
        }
    }"#;
    let snapshot = crate::litellm::parse_litellm_raw(raw, "2026-12-04").unwrap();
    let by_model: std::collections::HashMap<&str, &PriceEntry> = snapshot
        .entries
        .iter()
        .map(|entry| (entry.model.as_str(), entry))
        .collect();

    let gpt = by_model["gpt-5.4"];
    assert_eq!(gpt.input, 2.5e-6);
    assert_eq!(gpt.output, 1.5e-5);
    assert_eq!(gpt.max_input_tokens, Some(1_050_000));
    let tiers = gpt.service_tiers.as_ref().expect("tier rates");
    let priority = tiers.priority.as_ref().expect("priority");
    assert_eq!(priority.input, 5e-6);
    assert_eq!(priority.output, 3e-5);
    assert_eq!(priority.cache_read, 5e-7);
    assert_eq!(priority.cache_creation, 6.25e-6);
    assert_eq!(priority.cache_creation_1h, 1e-5);
    assert_eq!(priority.input_above_200k, 1e-5);
    assert_eq!(priority.output_above_200k, 4.5e-5);
    assert_eq!(priority.cache_read_above_200k, 1e-6);
    assert_eq!(priority.cache_creation_above_200k, 1.25e-5);
    assert_eq!(priority.cache_creation_1h_above_200k, 2e-5);
    let flex = tiers.flex.as_ref().expect("flex");
    assert_eq!(flex.input, 1.25e-6);
    assert_eq!(flex.output, 7.5e-6);
    assert_eq!(flex.cache_read, 1.3e-7);
    let ultrafast = tiers.ultrafast.as_ref().expect("ultrafast");
    assert_eq!(ultrafast.input, 6e-5);
    assert_eq!(ultrafast.output, 3e-4);
    assert_eq!(ultrafast.cache_read, 6e-6);
    assert_eq!(ultrafast.cache_creation, 7.5e-5);
    assert!(tiers.fast.is_none(), "没有 *_fast 键时不抄 priority");

    let legacy = by_model["legacy-window-only"];
    assert_eq!(legacy.max_input_tokens, None);
    assert!(legacy.service_tiers.is_none());
}

#[test]
fn litellm_merge_lets_user_prices_win_and_fills_the_rest() {
    let snapshot = crate::litellm::parse_litellm_raw(LITELLM_RAW_SAMPLE, "2026-08-17").unwrap();
    let user = PriceTable {
        prices: vec![PriceEntry {
            model: "gpt-4o".into(),
            provider: None,
            input: 9.9,
            output: 9.9,
            cache_read: 0.0,
            cache_creation: 0.0,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    };
    let merged = crate::litellm::merge(&user, &snapshot);

    // 用户配置过的 gpt-4o 不被快照覆盖，只保留用户那条。
    let gpt: Vec<&PriceEntry> = merged
        .prices
        .iter()
        .filter(|e| e.model == "gpt-4o")
        .collect();
    assert_eq!(gpt.len(), 1);
    assert_eq!(gpt[0].input, 9.9);
    assert_eq!(gpt[0].origin, PriceOrigin::User);
    // 用户没配的模型由快照补齐，并打上 snapshot 来源。
    let claude = merged
        .prices
        .iter()
        .find(|e| e.model == "claude-3-5-sonnet")
        .expect("snapshot fills missing model");
    assert_eq!(claude.origin, PriceOrigin::Snapshot);
}

#[test]
fn litellm_snapshot_fills_cost_for_models_without_native_or_user_price() {
    let snapshot = crate::litellm::parse_litellm_raw(LITELLM_RAW_SAMPLE, "2026-08-17").unwrap();
    // 空的用户单价表：完全依赖快照兜底。
    let effective = crate::litellm::merge(&PriceTable::default(), &snapshot);

    // Codex 类记录：无 native_cost、provider 为空，模型名与快照一致。
    let mut record = rec(
        "2026-08-01T10:00:00Z",
        Source::Codex,
        "gpt-4o",
        "",
        "/proj/a",
        "s1",
        0,
    );
    record.input_tokens = 1_000_000;
    record.output_tokens = 1_000_000;

    let derived = derive_cost(&record, &effective);
    assert!(!derived.unpriced, "快照应把该模型标记为已定价");
    assert!(!derived.source_native, "快照兜底不是来源自带费用");
    assert_eq!(derived.cost_source, CostSource::Snapshot);
    assert_eq!(derived.amount, Some(2.5 + 10.0));

    // 有来源自带费用时优先 native。
    let native = UsageRecord {
        native_cost: Some(4.2),
        ..record.clone()
    };
    let native_derived = derive_cost(&native, &effective);
    assert_eq!(native_derived.amount, Some(4.2));
    assert_eq!(native_derived.cost_source, CostSource::Native);

    // 快照没有的模型仍然是未定价。
    let unknown = rec(
        "2026-08-01T10:00:00Z",
        Source::Codex,
        "totally-unknown-model",
        "",
        "/proj/a",
        "s2",
        100,
    );
    let unknown_derived = derive_cost(&unknown, &effective);
    assert!(unknown_derived.unpriced);
    assert_eq!(unknown_derived.cost_source, CostSource::None);
}

#[test]
fn cost_source_labels_native_user_snapshot_and_none_on_sql_and_memory() {
    let snapshot = crate::litellm::parse_litellm_raw(LITELLM_RAW_SAMPLE, "2026-08-17").unwrap();
    let user = PriceTable {
        prices: vec![PriceEntry {
            model: "user-only-model".into(),
            provider: None,
            input: 0.001,
            output: 0.0,
            cache_read: 0.0,
            cache_creation: 0.0,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    };
    let prices = crate::litellm::merge(&user, &snapshot);

    let mut native = rec(
        "2026-08-01T10:00:00Z",
        Source::Codex,
        "gpt-4o",
        "",
        "/proj/a",
        "s-native",
        0,
    );
    native.native_cost = Some(1.25);
    native.input_tokens = 10;

    let mut user_priced = rec(
        "2026-08-01T10:01:00Z",
        Source::Codex,
        "user-only-model",
        "",
        "/proj/a",
        "s-user",
        0,
    );
    user_priced.input_tokens = 1000;

    let mut snapshot_priced = rec(
        "2026-08-01T10:02:00Z",
        Source::Codex,
        "gpt-4o",
        "",
        "/proj/a",
        "s-snapshot",
        0,
    );
    snapshot_priced.input_tokens = 1_000_000;

    let unpriced = rec(
        "2026-08-01T10:03:00Z",
        Source::Codex,
        "totally-unknown-model",
        "",
        "/proj/a",
        "s-none",
        0,
    );

    let records = vec![
        native.clone(),
        user_priced.clone(),
        snapshot_priced.clone(),
        unpriced.clone(),
    ];
    let conn = store::open_memory().unwrap();
    store::insert_records(&conn, &records).unwrap();

    let cases = [
        ("s-native", CostSource::Native, "来源自带", Some(1.25)),
        ("s-user", CostSource::User, "用户单价", Some(1.0)),
        (
            "s-snapshot",
            CostSource::Snapshot,
            "LiteLLM 快照",
            Some(2.5),
        ),
        ("s-none", CostSource::None, "单价未配置", None),
    ];
    for (session_id, source, note, cost) in cases {
        let mem = aggregate::session_turns(
            &records,
            session_id,
            Some("codex"),
            &Filter::default(),
            &prices,
        );
        let sql = query::session_turns(
            &conn,
            session_id,
            Some("codex"),
            &Filter::default(),
            &prices,
        )
        .unwrap();
        assert_eq!(mem, sql, "session_turns cost_source 不一致：{session_id}");
        assert_eq!(mem[0].cost_source, source);
        assert_eq!(mem[0].cost_note.as_deref(), Some(note));
        assert_eq!(mem[0].cost, cost);
    }
}

#[test]
fn bundled_litellm_snapshot_is_valid_and_covers_common_models() {
    let bundled = crate::litellm::bundled_snapshot();
    assert!(
        bundled.entries.len() > 200,
        "内置快照应包含大量模型，实际 {}",
        bundled.entries.len()
    );
    assert_eq!(bundled.source, "litellm");
    let models: std::collections::HashSet<&str> =
        bundled.entries.iter().map(|e| e.model.as_str()).collect();
    for expected in ["gpt-4o", "claude-3-5-sonnet-20241022", "gemini-2.5-pro"] {
        assert!(models.contains(expected), "内置快照缺少常见模型 {expected}");
    }
    // 所有条目都应有非零单价且不超合理上限，且不存在大小写重复模型键。
    let mut seen_lower = std::collections::HashSet::new();
    for entry in &bundled.entries {
        assert!(
            entry.input > 0.0 || entry.output > 0.0,
            "零价条目应已过滤：{}",
            entry.model
        );
        assert_eq!(
            entry.model,
            entry.model.to_ascii_lowercase(),
            "快照模型键应规范为 ASCII 小写：{}",
            entry.model
        );
        assert!(
            seen_lower.insert(entry.model.clone()),
            "快照存在重复模型键：{}",
            entry.model
        );
        for rate in [
            entry.input,
            entry.output,
            entry.cache_read,
            entry.cache_creation,
            entry.cache_creation_1h,
            entry.input_above_200k,
            entry.output_above_200k,
            entry.cache_read_above_200k,
            entry.cache_creation_above_200k,
            entry.cache_creation_1h_above_200k,
        ] {
            assert!(
                rate.is_finite()
                    && (0.0..=crate::litellm::MAX_SNAPSHOT_PRICE_PER_TOKEN).contains(&rate),
                "模型 {} 存在异常单价 {}",
                entry.model,
                rate
            );
        }
    }
    let glm45 = bundled
        .entries
        .iter()
        .find(|e| e.model == "glm-4.5")
        .expect("bundled snapshot should keep sane glm-4.5");
    assert!((glm45.input - 6e-7).abs() < 1e-12);
    let r1 = bundled
        .entries
        .iter()
        .find(|e| e.model == "deepseek-r1")
        .expect("bundled snapshot should keep canonical deepseek-r1");
    assert!((r1.input - 5.5e-7).abs() < 1e-12);

    let sonnet = bundled
        .entries
        .iter()
        .find(|e| e.model == "claude-sonnet-4-5")
        .expect("claude-sonnet-4-5");
    assert_eq!(sonnet.cache_creation_1h, 6e-6);
    assert_eq!(sonnet.max_input_tokens, Some(200_000));

    let gemini = bundled
        .entries
        .iter()
        .find(|e| e.model == "gemini-2.5-pro")
        .expect("gemini-2.5-pro");
    assert_eq!(gemini.input_above_200k, 2.5e-6);
    assert_eq!(gemini.output_above_200k, 1.5e-5);
    assert_eq!(gemini.max_input_tokens, Some(1_048_576));
    let gemini_priority = gemini
        .service_tiers
        .as_ref()
        .and_then(|tiers| tiers.priority.as_ref())
        .expect("gemini-2.5-pro priority");
    assert_eq!(gemini_priority.input, 2.25e-6);
    assert_eq!(gemini_priority.input_above_200k, 4.5e-6);
    assert_eq!(gemini_priority.cache_read_above_200k, 4.5e-7);
    let gemini_flex = gemini
        .service_tiers
        .as_ref()
        .and_then(|tiers| tiers.flex.as_ref())
        .expect("gemini-2.5-pro flex");
    assert_eq!(gemini_flex.input, 6.25e-7);
    assert_eq!(gemini_flex.output_above_200k, 7.5e-6);

    let astra = bundled
        .entries
        .iter()
        .find(|e| e.model == "gpt-6-astra")
        .expect("gpt-6-astra");
    assert_eq!(astra.max_input_tokens, Some(922_000));
    let ultrafast = astra
        .service_tiers
        .as_ref()
        .and_then(|tiers| tiers.ultrafast.as_ref())
        .expect("gpt-6-astra ultrafast");
    assert_eq!(ultrafast.input, 6e-5);
    assert_eq!(ultrafast.output, 3e-4);
    assert_eq!(ultrafast.cache_creation, 7.5e-5);
}

#[test]
fn litellm_parse_and_load_reject_corrupt_prices_and_dedup_case_insensitively() {
    let raw = r#"{
        "together_ai/zai/GLM-4.5": {
            "mode": "chat",
            "input_cost_per_token": 0.055,
            "output_cost_per_token": 0.2
        },
        "zai/glm-4.5": {
            "mode": "chat",
            "input_cost_per_token": 6e-7,
            "output_cost_per_token": 2.2e-6
        },
        "together_ai/deepseek-ai/DeepSeek-R1": {
            "mode": "chat",
            "input_cost_per_token": 3e-6,
            "output_cost_per_token": 7e-6
        },
        "deepseek/deepseek-r1": {
            "mode": "chat",
            "input_cost_per_token": 5.5e-7,
            "output_cost_per_token": 2.19e-6
        },
        "o1-pro": {
            "mode": "chat",
            "input_cost_per_token": 0.00015,
            "output_cost_per_token": 0.0006
        },
        "corrupt-only-model": {
            "mode": "chat",
            "input_cost_per_token": 0.135,
            "output_cost_per_token": 0.54
        }
    }"#;
    let parsed = crate::litellm::parse_litellm_raw(raw, "2026-11-28").unwrap();
    assert_eq!(parsed.entries.len(), 3);
    let by_model: std::collections::HashMap<&str, &PriceEntry> = parsed
        .entries
        .iter()
        .map(|e| (e.model.as_str(), e))
        .collect();
    assert!(!by_model.contains_key("corrupt-only-model"));
    assert_eq!(by_model["glm-4.5"].input, 6e-7);
    assert_eq!(by_model["deepseek-r1"].input, 5.5e-7);
    assert_eq!(by_model["o1-pro"].output, 0.0006);

    // 已经落盘的旧格式脏缓存，load_snapshot 读盘时也必须自动清洗。
    let dir = tempfile::tempdir().unwrap();
    let cache_path = dir.path().join("litellm_prices.json");
    let dirty = crate::domain::PriceSnapshot {
        as_of: "2026-08-17".into(),
        source: "litellm".into(),
        entries: vec![
            PriceEntry {
                model: "GLM-4.5".into(),
                input: 0.055,
                output: 0.2,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
            PriceEntry {
                model: "glm-4.5".into(),
                input: 6e-7,
                output: 2.2e-6,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
            PriceEntry {
                model: "Kimi-K2.5".into(),
                input: 9e-7,
                output: 3e-6,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
            PriceEntry {
                model: "kimi-k2.5".into(),
                input: 6e-7,
                output: 3e-6,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
        ],
    };
    crate::litellm::save_snapshot(&cache_path, &dirty).unwrap();
    let (loaded, bundled) = crate::litellm::load_snapshot(&cache_path);
    assert!(!bundled);
    assert_eq!(loaded.entries.len(), 2);
    assert_eq!(loaded.entries[0].model, "glm-4.5");
    assert_eq!(loaded.entries[0].input, 6e-7);
    assert_eq!(loaded.entries[1].model, "kimi-k2.5");
    assert_eq!(loaded.entries[1].input, 6e-7);
}

#[test]
fn litellm_merge_excludes_user_models_case_insensitively() {
    let snapshot = crate::domain::PriceSnapshot {
        as_of: "2026-11-28".into(),
        source: "litellm".into(),
        entries: vec![
            PriceEntry {
                model: "GLM-4.5".into(),
                input: 9e-7,
                output: 9e-7,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
            PriceEntry {
                model: "glm-4.5".into(),
                input: 6e-7,
                output: 2.2e-6,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
            PriceEntry {
                model: "other-model".into(),
                input: 1e-6,
                output: 2e-6,
                origin: PriceOrigin::Snapshot,
                ..Default::default()
            },
        ],
    };
    let user = PriceTable {
        prices: vec![PriceEntry {
            model: "Glm-4.5".into(),
            provider: Some("custom".into()),
            input: 1e-6,
            output: 2e-6,
            origin: PriceOrigin::User,
            ..Default::default()
        }],
    };
    let merged = crate::litellm::merge(&user, &snapshot);
    let glm_rows: Vec<&PriceEntry> = merged
        .prices
        .iter()
        .filter(|e| e.model.eq_ignore_ascii_case("glm-4.5"))
        .collect();
    assert_eq!(
        glm_rows.len(),
        1,
        "用户配置过的模型不分大小写均不得再漏进快照"
    );
    assert_eq!(glm_rows[0].origin, PriceOrigin::User);
    assert_eq!(merged.prices.len(), 2);
}
