use chrono::{DateTime, Utc};
use pricing::{PriceCache, PriceTable, PricedUsage};
use push_protocol::{PricingSource, UsageRecordPayload};
use sqlx::{PgConnection, QueryBuilder};
use std::collections::BTreeMap;

use crate::error::AppError;
use crate::team_pricing::{unify, UnifiedCost};

/// 一次 INSERT 的行数。每行 25 个绑定参数，远低于 PostgreSQL 的 65535 上限。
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
/// 算出统一费用一并写入。1 小时拆分缺键时新行写 0，冲突不改已存拆分；键存在时（含 0）
/// 只更新该列并重算统一费用三列。重复指纹不计入新增。
pub async fn insert_new(
    conn: &mut PgConnection,
    account_id: i64,
    device_pk: i64,
    rows: &[PreparedUsage<'_>],
    table: &PriceTable,
) -> Result<u64, AppError> {
    let mut inserted = 0;
    let mut cache = PriceCache::new(table);
    for chunk in rows.chunks(ROWS_PER_STATEMENT) {
        let priced: Vec<(Option<i64>, UnifiedCost)> = chunk
            .iter()
            .map(|item| {
                let r = item.record;
                let one_hour = r.cache_creation_1h_tokens;
                let unified = unify(
                    &mut cache,
                    PricedUsage {
                        model: &r.model,
                        provider: &r.provider,
                        input_tokens: r.tokens.input,
                        output_tokens: r.tokens.output,
                        cache_read_tokens: r.tokens.cache_read,
                        cache_creation_tokens: r.tokens.cache_creation,
                        cache_creation_1h_tokens: one_hour.unwrap_or(0),
                        native_cost: r.native_cost,
                        service_tier: "",
                    },
                );
                (one_hour, unified)
            })
            .collect();
        let mut query = QueryBuilder::new(
            "INSERT INTO usage_records (
                 account_id, device_pk, fingerprint, occurred_at, source, model, provider,
                 project_path, project_id, session_id, source_file,
                 input_tokens, output_tokens, cache_read_tokens, cache_creation_tokens,
                 reasoning_tokens, total_tokens, native_cost, cost_snapshot, pricing_source,
                 cache_creation_1h_tokens, decode_ms,
                 unified_cost, unified_pricing_source, unified_cost_source) ",
        );
        query.push_values(chunk.iter().zip(&priced), |mut row, (item, priced_row)| {
            let r = item.record;
            row.push_bind(account_id)
                .push_bind(device_pk)
                .push_bind(&r.fingerprint)
                .push_bind(item.occurred_at)
                .push_bind(&r.source)
                .push_bind(&r.model)
                .push_bind(&r.provider)
                .push_bind(&r.project)
                .push_bind(item.project_id)
                .push_bind(&r.session_id)
                .push_bind(&r.source_file)
                .push_bind(r.tokens.input)
                .push_bind(r.tokens.output)
                .push_bind(r.tokens.cache_read)
                .push_bind(r.tokens.cache_creation)
                .push_bind(r.tokens.reasoning)
                .push_bind(r.tokens.total)
                .push_bind(r.native_cost)
                .push_bind(r.cost_snapshot)
                .push_bind(pricing_source_str(r.pricing_source))
                .push_bind(priced_row.0.unwrap_or(0))
                .push_bind(r.decode_ms.filter(|ms| *ms > 0))
                .push_bind(priced_row.1.cost)
                .push_bind(pricing_source_str(priced_row.1.pricing_source))
                .push_bind(priced_row.1.cost_source);
        });
        query.push(" ON CONFLICT (account_id, device_pk, fingerprint) DO NOTHING");
        inserted += query.build().execute(&mut *conn).await?.rows_affected();
        store_present_one_hour_splits(&mut *conn, account_id, device_pk, chunk, &priced).await?;
        store_present_response_timing(&mut *conn, account_id, device_pk, chunk).await?;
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
    chunk: &[PreparedUsage<'_>],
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

/// 键存在的行（含显式 0）覆盖已存拆分并重算统一费用。缺键的行不进这次更新。
async fn store_present_one_hour_splits(
    conn: &mut PgConnection,
    account_id: i64,
    device_pk: i64,
    chunk: &[PreparedUsage<'_>],
    priced: &[(Option<i64>, UnifiedCost)],
) -> Result<(), AppError> {
    let mut seen = std::collections::HashSet::new();
    let mut fingerprints = Vec::new();
    let mut splits = Vec::new();
    let mut costs = Vec::new();
    let mut sources = Vec::new();
    let mut origins = Vec::new();
    for (item, (one_hour, unified)) in chunk.iter().zip(priced).rev() {
        let Some(one_hour) = *one_hour else {
            continue;
        };
        if !seen.insert(item.record.fingerprint.as_str()) {
            continue;
        }
        fingerprints.push(item.record.fingerprint.clone());
        splits.push(one_hour);
        costs.push(unified.cost);
        sources.push(pricing_source_str(unified.pricing_source));
        origins.push(unified.cost_source);
    }
    if fingerprints.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE usage_records AS u SET
             cache_creation_1h_tokens = v.one_h,
             unified_cost = v.cost,
             unified_pricing_source = v.source,
             unified_cost_source = v.origin
         FROM UNNEST($3::text[], $4::bigint[], $5::float8[], $6::text[], $7::text[])
              AS v(fingerprint, one_h, cost, source, origin)
         WHERE u.account_id = $1
           AND u.device_pk = $2
           AND u.fingerprint = v.fingerprint",
    )
    .bind(account_id)
    .bind(device_pk)
    .bind(&fingerprints)
    .bind(&splits)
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
