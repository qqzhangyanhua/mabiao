use chrono::{DateTime, Utc};
use pricing::{PriceCache, PriceTable, PricedUsage};
use push_protocol::{PricingSource, UsageRecordPayload};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::error::AppError;
use crate::team_pricing::unify;

/// 一次 UNNEST INSERT 的行数（固定 28 个数组参数，永不击穿 PostgreSQL 预处理语句缓存）。
const ROWS_PER_STATEMENT: usize = 1000;

pub fn pricing_source_str(source: PricingSource) -> &'static str {
    match source {
        PricingSource::Native => "native",
        PricingSource::Exact => "exact",
        PricingSource::Fallback => "fallback",
        PricingSource::Unpriced => "unpriced",
    }
}

/// 已校验、已解析的一行，连同它所属的项目。
pub struct PreparedUsage<'a> {
    pub record: &'a UsageRecordPayload,
    pub occurred_at: DateTime<Utc>,
    pub project_id: Option<i64>,
}

/// 按（账号, 设备, 指纹）去重插入，返回真正新增的行数。
///
/// 费用快照、`native_cost`、定价来源和各口径 token 原样入库，不改写；另按 `table`
/// 算出统一费用及已有的首字/速度计时一并写入。
/// 全部新写入且批内无重复指纹时跳过后续回填 UPDATE（1 次 SQL 完成，零写放大）；
/// 仅对已存在或批内重复的冲突指纹按原语义补齐 1 小时拆分、加速档位与计时。
pub async fn insert_new(
    conn: &mut PgConnection,
    account_id: i64,
    device_pk: i64,
    rows: &[PreparedUsage<'_>],
    table: &PriceTable,
) -> Result<u64, AppError> {
    let mut inserted = 0u64;
    let mut cache = PriceCache::new(table);
    for chunk in rows.chunks(ROWS_PER_STATEMENT) {
        let len = chunk.len();
        let mut fingerprints: Vec<&str> = Vec::with_capacity(len);
        let mut occurred_ats: Vec<DateTime<Utc>> = Vec::with_capacity(len);
        let mut sources: Vec<&str> = Vec::with_capacity(len);
        let mut models: Vec<&str> = Vec::with_capacity(len);
        let mut providers: Vec<&str> = Vec::with_capacity(len);
        let mut project_paths: Vec<&str> = Vec::with_capacity(len);
        let mut project_ids: Vec<Option<i64>> = Vec::with_capacity(len);
        let mut session_ids: Vec<&str> = Vec::with_capacity(len);
        let mut source_files: Vec<&str> = Vec::with_capacity(len);
        let mut input_tokens: Vec<i64> = Vec::with_capacity(len);
        let mut output_tokens: Vec<i64> = Vec::with_capacity(len);
        let mut cache_read_tokens: Vec<i64> = Vec::with_capacity(len);
        let mut cache_creation_tokens: Vec<i64> = Vec::with_capacity(len);
        let mut reasoning_tokens: Vec<i64> = Vec::with_capacity(len);
        let mut total_tokens: Vec<i64> = Vec::with_capacity(len);
        let mut native_costs: Vec<Option<f64>> = Vec::with_capacity(len);
        let mut cost_snapshots: Vec<Option<f64>> = Vec::with_capacity(len);
        let mut pricing_sources: Vec<&str> = Vec::with_capacity(len);
        let mut cache_1h_tokens: Vec<i64> = Vec::with_capacity(len);
        let mut ttft_ms: Vec<Option<i64>> = Vec::with_capacity(len);
        let mut tokens_per_second: Vec<Option<f64>> = Vec::with_capacity(len);
        let mut decode_ms: Vec<Option<i64>> = Vec::with_capacity(len);
        let mut service_tiers: Vec<&str> = Vec::with_capacity(len);
        let mut unified_costs: Vec<Option<f64>> = Vec::with_capacity(len);
        let mut unified_pricing_sources: Vec<&str> = Vec::with_capacity(len);
        let mut unified_cost_sources: Vec<&str> = Vec::with_capacity(len);

        let mut fp_counts: HashMap<&str, usize> = HashMap::with_capacity(len);
        for item in chunk {
            let r = item.record;
            *fp_counts.entry(r.fingerprint.as_str()).or_insert(0) += 1;
            let one_hour = r.cache_creation_1h_tokens.unwrap_or(0);
            let tier = explicit_service_tier(r.service_tier.as_deref()).unwrap_or("");
            let unified = unify(&mut cache, priced_usage(r, one_hour, tier));
            fingerprints.push(r.fingerprint.as_str());
            occurred_ats.push(item.occurred_at);
            sources.push(r.source.as_str());
            models.push(r.model.as_str());
            providers.push(r.provider.as_str());
            project_paths.push(r.project.as_str());
            project_ids.push(item.project_id);
            session_ids.push(r.session_id.as_str());
            source_files.push(r.source_file.as_str());
            input_tokens.push(r.tokens.input);
            output_tokens.push(r.tokens.output);
            cache_read_tokens.push(r.tokens.cache_read);
            cache_creation_tokens.push(r.tokens.cache_creation);
            reasoning_tokens.push(r.tokens.reasoning);
            total_tokens.push(r.tokens.total);
            native_costs.push(r.native_cost);
            cost_snapshots.push(r.cost_snapshot);
            pricing_sources.push(pricing_source_str(r.pricing_source));
            cache_1h_tokens.push(one_hour);
            ttft_ms.push(r.ttft_ms);
            tokens_per_second.push(r.tokens_per_second);
            decode_ms.push(r.decode_ms.filter(|ms| *ms > 0));
            service_tiers.push(tier);
            unified_costs.push(unified.cost);
            unified_pricing_sources.push(pricing_source_str(unified.pricing_source));
            unified_cost_sources.push(unified.cost_source);
        }

        let inserted_fps: Vec<String> = sqlx::query_scalar(
            "INSERT INTO usage_records (
                 account_id, device_pk, fingerprint, occurred_at, source, model, provider,
                 project_path, project_id, session_id, source_file,
                 input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
                 reasoning_tokens, total_tokens, native_cost, cost_snapshot, pricing_source,
                 cache_creation_1h_tokens, ttft_ms, tokens_per_second, decode_ms, service_tier,
                 unified_cost, unified_pricing_source, unified_cost_source)
             SELECT $1, $2,
                    v.fingerprint, v.occurred_at, v.source, v.model, v.provider,
                    v.project_path, v.project_id, v.session_id, v.source_file,
                    v.input_tokens, v.output_tokens, v.cache_read_tokens, v.cache_creation_tokens,
                    v.reasoning_tokens, v.total_tokens, v.native_cost, v.cost_snapshot, v.pricing_source,
                    v.cache_1h_tokens, v.ttft_ms, v.tokens_per_second, v.decode_ms, v.service_tier,
                    v.unified_cost, v.unified_pricing_source, v.unified_cost_source
             FROM UNNEST(
                 $3::text[], $4::timestamptz[], $5::text[], $6::text[], $7::text[],
                 $8::text[], $9::bigint[], $10::text[], $11::text[],
                 $12::bigint[], $13::bigint[], $14::bigint[], $15::bigint[],
                 $16::bigint[], $17::bigint[], $18::float8[], $19::float8[], $20::text[],
                 $21::bigint[], $22::bigint[], $23::float8[], $24::bigint[], $25::text[],
                 $26::float8[], $27::text[], $28::text[]
             ) AS v(
                 fingerprint, occurred_at, source, model, provider,
                 project_path, project_id, session_id, source_file,
                 input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
                 reasoning_tokens, total_tokens, native_cost, cost_snapshot, pricing_source,
                 cache_1h_tokens, ttft_ms, tokens_per_second, decode_ms, service_tier,
                 unified_cost, unified_pricing_source, unified_cost_source
             )
             ON CONFLICT (account_id, device_pk, fingerprint) DO NOTHING
             RETURNING fingerprint",
        )
        .bind(account_id)
        .bind(device_pk)
        .bind(&fingerprints)
        .bind(&occurred_ats)
        .bind(&sources)
        .bind(&models)
        .bind(&providers)
        .bind(&project_paths)
        .bind(&project_ids)
        .bind(&session_ids)
        .bind(&source_files)
        .bind(&input_tokens)
        .bind(&output_tokens)
        .bind(&cache_read_tokens)
        .bind(&cache_creation_tokens)
        .bind(&reasoning_tokens)
        .bind(&total_tokens)
        .bind(&native_costs)
        .bind(&cost_snapshots)
        .bind(&pricing_sources)
        .bind(&cache_1h_tokens)
        .bind(&ttft_ms)
        .bind(&tokens_per_second)
        .bind(&decode_ms)
        .bind(&service_tiers)
        .bind(&unified_costs)
        .bind(&unified_pricing_sources)
        .bind(&unified_cost_sources)
        .fetch_all(&mut *conn)
        .await?;

        let newly_inserted = inserted_fps.len();
        inserted += newly_inserted as u64;
        if newly_inserted == len {
            // 整批指纹均唯一且全部新写入，1h/档位/计时已在 INSERT 中完整落库，无需二次 UPDATE。
            continue;
        }
        let fresh_set: HashSet<&str> = inserted_fps.iter().map(String::as_str).collect();
        let conflicted: Vec<&PreparedUsage<'_>> = chunk
            .iter()
            .filter(|item| {
                let fp = item.record.fingerprint.as_str();
                !fresh_set.contains(fp) || fp_counts.get(fp).copied().unwrap_or(0) > 1
            })
            .collect();
        store_explicit_pricing_fields(&mut *conn, account_id, device_pk, &conflicted, table)
            .await?;
        store_present_response_timing(&mut *conn, account_id, device_pk, &conflicted).await?;
    }
    Ok(inserted)
}

#[derive(Default)]
struct TimingSample {
    ttft: Option<i64>,
    speed: Option<f64>,
    decode: Option<i64>,
}

/// 新客户端可用原指纹补齐旧记录，缺值不覆盖已存的另一项计时。
async fn store_present_response_timing(
    conn: &mut PgConnection,
    account_id: i64,
    device_pk: i64,
    chunk: &[&PreparedUsage<'_>],
) -> Result<(), AppError> {
    let mut samples: BTreeMap<&str, TimingSample> = BTreeMap::new();
    for item in chunk {
        let record = item.record;
        if record.ttft_ms.is_none()
            && record.tokens_per_second.is_none()
            && record.decode_ms.is_none()
        {
            continue;
        }
        let sample = samples.entry(record.fingerprint.as_str()).or_default();
        sample.ttft = record.ttft_ms.or(sample.ttft);
        sample.speed = record.tokens_per_second.or(sample.speed);
        sample.decode = record.decode_ms.filter(|ms| *ms > 0).or(sample.decode);
    }
    if samples.is_empty() {
        return Ok(());
    }
    let mut fingerprints = Vec::new();
    let mut ttft = Vec::new();
    let mut speed = Vec::new();
    let mut decode = Vec::new();
    for (fingerprint, sample) in samples {
        fingerprints.push(fingerprint);
        ttft.push(sample.ttft);
        speed.push(sample.speed);
        decode.push(sample.decode);
    }
    sqlx::query(
        "UPDATE usage_records AS u
         SET ttft_ms = COALESCE(v.ttft_ms, u.ttft_ms),
             tokens_per_second = COALESCE(v.tokens_per_second, u.tokens_per_second),
             decode_ms = COALESCE(v.decode_ms, u.decode_ms)
         FROM UNNEST($3::text[], $4::bigint[], $5::float8[], $6::bigint[])
              AS v(fingerprint, ttft_ms, tokens_per_second, decode_ms)
         WHERE u.account_id = $1 AND u.device_pk = $2 AND u.fingerprint = v.fingerprint
           AND ((v.ttft_ms IS NOT NULL AND v.ttft_ms IS DISTINCT FROM u.ttft_ms)
             OR (v.tokens_per_second IS NOT NULL AND v.tokens_per_second IS DISTINCT FROM u.tokens_per_second)
             OR (v.decode_ms IS NOT NULL AND v.decode_ms IS DISTINCT FROM u.decode_ms))",
    )
    .bind(account_id)
    .bind(device_pk)
    .bind(fingerprints)
    .bind(ttft)
    .bind(speed)
    .bind(decode)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

fn priced_usage<'a>(
    record: &'a UsageRecordPayload,
    one_hour: i64,
    tier: &'a str,
) -> PricedUsage<'a> {
    PricedUsage {
        model: &record.model,
        provider: &record.provider,
        input_tokens: record.tokens.input,
        output_tokens: record.tokens.output,
        cache_read_tokens: record.tokens.cache_read,
        cache_creation_tokens: record.tokens.cache_creation,
        cache_creation_1h_tokens: one_hour,
        native_cost: record.native_cost,
        service_tier: tier,
    }
}

fn canonical_service_tier(raw: &str) -> &'static str {
    pricing::canonical_service_tier(raw)
}

/// 缺键是旧客户端。键存在时，未知值记成标准档，显式空串也算标准档。
fn explicit_service_tier(raw: Option<&str>) -> Option<&'static str> {
    raw.map(canonical_service_tier)
}

struct ExplicitPricing<'a> {
    record: &'a UsageRecordPayload,
    one_hour: Option<i64>,
    tier: Option<&'static str>,
}

/// 1 小时拆分或档位键存在的行覆盖对应列并重算统一费用。缺的那一列沿用已存值。
async fn store_explicit_pricing_fields(
    conn: &mut PgConnection,
    account_id: i64,
    device_pk: i64,
    chunk: &[&PreparedUsage<'_>],
    table: &PriceTable,
) -> Result<(), AppError> {
    let mut cache = PriceCache::new(table);
    let mut pending: BTreeMap<&str, ExplicitPricing<'_>> = BTreeMap::new();
    for item in chunk {
        let record = item.record;
        let one_hour = record.cache_creation_1h_tokens;
        let tier = explicit_service_tier(record.service_tier.as_deref());
        if one_hour.is_none() && tier.is_none() {
            continue;
        }
        let entry = pending
            .entry(record.fingerprint.as_str())
            .or_insert(ExplicitPricing {
                record,
                one_hour: None,
                tier: None,
            });
        entry.record = record;
        if one_hour.is_some() {
            entry.one_hour = one_hour;
        }
        if tier.is_some() {
            entry.tier = tier;
        }
    }
    if pending.is_empty() {
        return Ok(());
    }
    let keys: Vec<&str> = pending.keys().copied().collect();
    let stored_rows: Vec<(String, i64, String)> = sqlx::query_as(
        "SELECT fingerprint, cache_creation_1h_tokens, service_tier
         FROM usage_records
         WHERE account_id = $1 AND device_pk = $2 AND fingerprint = ANY($3)",
    )
    .bind(account_id)
    .bind(device_pk)
    .bind(&keys)
    .fetch_all(&mut *conn)
    .await?;
    let stored: BTreeMap<String, (i64, String)> = stored_rows
        .into_iter()
        .map(|(fingerprint, one_hour, tier)| (fingerprint, (one_hour, tier)))
        .collect();

    let mut fingerprints = Vec::new();
    let mut hour_set = Vec::new();
    let mut hours = Vec::new();
    let mut tier_set = Vec::new();
    let mut tiers = Vec::new();
    let mut costs = Vec::new();
    let mut sources = Vec::new();
    let mut origins = Vec::new();
    for (fingerprint, item) in &pending {
        let (stored_hour, stored_tier) = stored
            .get(*fingerprint)
            .map(|(hour, tier)| (*hour, tier.as_str()))
            .unwrap_or((0, ""));
        let hour = item.one_hour.unwrap_or(stored_hour);
        let tier = item.tier.unwrap_or(canonical_service_tier(stored_tier));
        let unified = unify(&mut cache, priced_usage(item.record, hour, tier));
        fingerprints.push(*fingerprint);
        hour_set.push(item.one_hour.is_some());
        hours.push(item.one_hour.unwrap_or(0));
        tier_set.push(item.tier.is_some());
        tiers.push(tier);
        costs.push(unified.cost);
        sources.push(pricing_source_str(unified.pricing_source));
        origins.push(unified.cost_source);
    }
    sqlx::query(
        "UPDATE usage_records AS u SET
             cache_creation_1h_tokens = CASE WHEN v.hour_set THEN v.one_h ELSE u.cache_creation_1h_tokens END,
             service_tier = CASE WHEN v.tier_set THEN v.tier ELSE u.service_tier END,
             unified_cost = v.cost,
             unified_pricing_source = v.source,
             unified_cost_source = v.origin
         FROM UNNEST(
             $3::text[], $4::boolean[], $5::bigint[], $6::boolean[],
             $7::text[], $8::float8[], $9::text[], $10::text[]
         ) AS v(fingerprint, hour_set, one_h, tier_set, tier, cost, source, origin)
         WHERE u.account_id = $1
           AND u.device_pk = $2
           AND u.fingerprint = v.fingerprint",
    )
    .bind(account_id)
    .bind(device_pk)
    .bind(&fingerprints)
    .bind(&hour_set)
    .bind(&hours)
    .bind(&tier_set)
    .bind(&tiers)
    .bind(&costs)
    .bind(&sources)
    .bind(&origins)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pricing_source_strings_match_the_wire_names_and_the_check_constraint() {
        for source in [
            PricingSource::Native,
            PricingSource::Exact,
            PricingSource::Fallback,
            PricingSource::Unpriced,
        ] {
            let wire = serde_json::to_value(source).unwrap();
            assert_eq!(wire.as_str(), Some(pricing_source_str(source)));
        }
    }
}
