use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// 各口径 token。与桌面端 `UsageRecord` 的五个口径加合计一一对应。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageTokens {
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_creation: i64,
    pub reasoning: i64,
    pub total: i64,
}

/// 费用快照的定价来源。服务端按团队价目重算，这个字段只说明客户端当时怎么算的。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PricingSource {
    /// 来源自带 `native_cost`。
    Native,
    /// 价目条目带 provider，且 model+provider 都对上。与 `pricing::PricingBasis::Exact` 同义。
    Exact,
    /// provider 为空的条目：按 model 兜底，含 LiteLLM 快照。与 `pricing::PricingBasis::Fallback` 同义。
    Fallback,
    Unpriced,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageRecordPayload {
    /// 见 [`usage_fingerprint`]。服务端按（远程账号, 设备, 指纹）去重。
    pub fingerprint: String,
    pub occurred_at: String,
    pub source: String,
    pub model: String,
    pub provider: String,
    pub project: String,
    pub session_id: String,
    pub source_file: String,
    pub tokens: UsageTokens,
    pub native_cost: Option<f64>,
    /// 推送当时本机算出的费用；未定价时为空。
    pub cost_snapshot: Option<f64>,
    pub pricing_source: PricingSource,
    /// 缓存写里的 1 小时拆分，不是第六个 Token 口径，不进入 [`usage_fingerprint`]。
    /// 缺键是旧客户端；显式 0 才是「没有 1 小时缓存」。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_creation_1h_tokens: Option<i64>,
    /// 可选响应耗时估算，不进入 [`usage_fingerprint`]。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttft_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_per_second: Option<f64>,
    /// 解码耗时（首块到完成）。空则省略。不进入 [`usage_fingerprint`]。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decode_ms: Option<i64>,
    /// 规范化前的仓库远程地址（凭据已由客户端剥掉）。空则省略。不进入 [`usage_fingerprint`]。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_remote_url: Option<String>,
    /// 规范化加速档位。缺键是旧客户端；显式空串是标准档。不进入 [`usage_fingerprint`]。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier: Option<String>,
}

const FINGERPRINT_TAG: &[u8] = b"mabiao.usage.fingerprint.v1";

fn put_str(hasher: &mut Sha256, value: &str) {
    hasher.update((value.len() as u64).to_le_bytes());
    hasher.update(value.as_bytes());
}

/// 消耗记录本机只有自增 id，没有稳定主键，客户端按内容算指纹给服务端去重。
///
/// 字符串字段带长度前缀、数字定宽，不同字段拼接不会撞出同一字节流。
/// `tokens.total` 必须是桌面端 `UsageRecord::with_total` 之后的值，否则两端会算出不同指纹。
/// 同一源文件同一时刻 model 与各口径 token 全相同的两条会得到同一指纹，服务端会当重复丢掉。
/// `service_tier` 不参与计算。以后不要把它加进来。
pub fn usage_fingerprint(
    source: &str,
    source_file: &str,
    occurred_at: &str,
    model: &str,
    tokens: &UsageTokens,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(FINGERPRINT_TAG);
    put_str(&mut hasher, source);
    put_str(&mut hasher, source_file);
    put_str(&mut hasher, occurred_at);
    put_str(&mut hasher, model);
    for n in [
        tokens.input,
        tokens.output,
        tokens.cache_read,
        tokens.cache_creation,
        tokens.reasoning,
        tokens.total,
    ] {
        hasher.update(n.to_le_bytes());
    }
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = hasher.finalize();
    let mut buf = [0u8; 64];
    for (i, &byte) in digest.iter().enumerate() {
        buf[i * 2] = HEX[(byte >> 4) as usize];
        buf[i * 2 + 1] = HEX[(byte & 0x0f) as usize];
    }
    // SAFETY: `HEX` 仅含 ASCII 十六进制字符。
    String::from_utf8(buf.to_vec()).expect("ascii hex")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> UsageTokens {
        UsageTokens {
            input: 100,
            output: 20,
            cache_read: 5,
            cache_creation: 3,
            reasoning: 7,
            total: 135,
        }
    }

    fn fp(source: &str, file: &str, at: &str, model: &str, t: &UsageTokens) -> String {
        usage_fingerprint(source, file, at, model, t)
    }

    #[test]
    fn fingerprint_is_deterministic_lowercase_sha256_hex() {
        let a = fp(
            "codex",
            "/a.jsonl",
            "2026-01-01T00:00:00Z",
            "gpt-5",
            &tokens(),
        );
        let b = fp(
            "codex",
            "/a.jsonl",
            "2026-01-01T00:00:00Z",
            "gpt-5",
            &tokens(),
        );
        assert_eq!(a, b);
        assert_eq!(a.len(), 64);
        assert!(a
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)));
    }

    #[test]
    fn fingerprint_is_pinned_so_client_and_server_cannot_drift() {
        let value = fp(
            "codex",
            "/a.jsonl",
            "2026-01-01T00:00:00Z",
            "gpt-5",
            &tokens(),
        );
        assert_eq!(
            value,
            "16dd737050410e368ff1eb42ddfb725e954f148971f7f0e55fe58babacc958ff"
        );
    }

    #[test]
    fn every_input_changes_the_fingerprint() {
        let base = fp("codex", "/a", "t", "m", &tokens());
        let mut seen = vec![base.clone()];
        let variants = [
            fp("claude", "/a", "t", "m", &tokens()),
            fp("codex", "/b", "t", "m", &tokens()),
            fp("codex", "/a", "u", "m", &tokens()),
            fp("codex", "/a", "t", "n", &tokens()),
            fp(
                "codex",
                "/a",
                "t",
                "m",
                &UsageTokens {
                    input: 101,
                    ..tokens()
                },
            ),
            fp(
                "codex",
                "/a",
                "t",
                "m",
                &UsageTokens {
                    output: 21,
                    ..tokens()
                },
            ),
            fp(
                "codex",
                "/a",
                "t",
                "m",
                &UsageTokens {
                    cache_read: 6,
                    ..tokens()
                },
            ),
            fp(
                "codex",
                "/a",
                "t",
                "m",
                &UsageTokens {
                    cache_creation: 4,
                    ..tokens()
                },
            ),
            fp(
                "codex",
                "/a",
                "t",
                "m",
                &UsageTokens {
                    reasoning: 8,
                    ..tokens()
                },
            ),
            fp(
                "codex",
                "/a",
                "t",
                "m",
                &UsageTokens {
                    total: 136,
                    ..tokens()
                },
            ),
        ];
        for variant in variants {
            assert!(!seen.contains(&variant), "指纹撞了");
            seen.push(variant);
        }
    }

    #[test]
    fn field_boundaries_cannot_be_shifted() {
        let t = tokens();
        assert_ne!(fp("ab", "c", "t", "m", &t), fp("a", "bc", "t", "m", &t));
        assert_ne!(fp("a", "b", "t", "m", &t), fp("a", "", "bt", "m", &t));
    }

    fn payload_json(one_hour: Option<i64>) -> serde_json::Value {
        let mut value = serde_json::json!({
            "fingerprint": "abc",
            "occurred_at": "2026-01-01T00:00:00Z",
            "source": "codex",
            "model": "gpt-5",
            "provider": "openai",
            "project": "/p",
            "session_id": "s",
            "source_file": "/a.jsonl",
            "tokens": tokens(),
            "native_cost": null,
            "cost_snapshot": 1.0,
            "pricing_source": "exact"
        });
        if let Some(split) = one_hour {
            value["cache_creation_1h_tokens"] = serde_json::json!(split);
        }
        value
    }

    #[test]
    fn omitted_one_hour_key_is_absent_and_explicit_zero_is_present() {
        let omitted: UsageRecordPayload = serde_json::from_value(payload_json(None)).unwrap();
        assert_eq!(omitted.cache_creation_1h_tokens, None);
        assert!(serde_json::to_value(&omitted)
            .unwrap()
            .get("cache_creation_1h_tokens")
            .is_none());

        let zero: UsageRecordPayload = serde_json::from_value(payload_json(Some(0))).unwrap();
        assert_eq!(zero.cache_creation_1h_tokens, Some(0));
        assert_eq!(
            serde_json::to_value(&zero).unwrap()["cache_creation_1h_tokens"],
            0
        );

        let split: UsageRecordPayload = serde_json::from_value(payload_json(Some(40))).unwrap();
        assert_eq!(split.cache_creation_1h_tokens, Some(40));
        assert_eq!(split.fingerprint, omitted.fingerprint);
        assert_eq!(split.tokens, omitted.tokens);
    }

    #[test]
    fn one_hour_split_is_not_a_token_bucket_or_fingerprint_input() {
        let json = serde_json::to_value(tokens()).unwrap();
        let mut keys: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "cache_creation",
                "cache_read",
                "input",
                "output",
                "reasoning",
                "total",
            ]
        );
        assert_eq!(
            fp(
                "codex",
                "/a.jsonl",
                "2026-01-01T00:00:00Z",
                "gpt-5",
                &tokens()
            ),
            "16dd737050410e368ff1eb42ddfb725e954f148971f7f0e55fe58babacc958ff"
        );
    }

    #[test]
    fn service_tier_is_optional_and_stays_out_of_the_pinned_fingerprint() {
        assert_eq!(crate::PROTOCOL_VERSION, 1);
        let old: UsageRecordPayload = serde_json::from_value(payload_json(None)).unwrap();
        assert_eq!(old.service_tier, None);
        assert!(serde_json::to_value(&old)
            .unwrap()
            .get("service_tier")
            .is_none());

        let mut standard = old.clone();
        standard.service_tier = Some(String::new());
        assert_eq!(serde_json::to_value(&standard).unwrap()["service_tier"], "");

        let mut fast = old.clone();
        fast.service_tier = Some("fast".into());
        assert_eq!(serde_json::to_value(&fast).unwrap()["service_tier"], "fast");
        assert_eq!(fast.fingerprint, old.fingerprint);
        assert_eq!(standard.fingerprint, old.fingerprint);
        assert_eq!(
            fp(
                "codex",
                "/a.jsonl",
                "2026-01-01T00:00:00Z",
                "gpt-5",
                &tokens()
            ),
            "16dd737050410e368ff1eb42ddfb725e954f148971f7f0e55fe58babacc958ff"
        );
    }

    #[test]
    fn decode_ms_and_git_remote_stay_out_of_the_pinned_fingerprint() {
        let old: UsageRecordPayload = serde_json::from_value(payload_json(None)).unwrap();
        assert_eq!(old.decode_ms, None);
        assert_eq!(old.git_remote_url, None);
        let wire = serde_json::to_value(&old).unwrap();
        assert!(wire.get("decode_ms").is_none());
        assert!(wire.get("git_remote_url").is_none());

        let mut with_fields = old.clone();
        with_fields.decode_ms = Some(1_800);
        with_fields.git_remote_url = Some("https://github.com/acme/app.git".into());
        let json = serde_json::to_value(&with_fields).unwrap();
        assert_eq!(json["decode_ms"], 1_800);
        assert_eq!(json["git_remote_url"], "https://github.com/acme/app.git");
        assert_eq!(with_fields.fingerprint, old.fingerprint);
        assert_eq!(
            fp(
                "codex",
                "/a.jsonl",
                "2026-01-01T00:00:00Z",
                "gpt-5",
                &tokens()
            ),
            "16dd737050410e368ff1eb42ddfb725e954f148971f7f0e55fe58babacc958ff"
        );
    }

    #[test]
    fn pricing_source_wire_names_are_snake_case() {
        let json = serde_json::to_string(&[
            PricingSource::Native,
            PricingSource::Exact,
            PricingSource::Fallback,
            PricingSource::Unpriced,
        ])
        .unwrap();
        assert_eq!(json, r#"["native","exact","fallback","unpriced"]"#);
    }
}
