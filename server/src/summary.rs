//! 管理网页用的聚合：按天、人、来源、模型、项目拆分消耗记录。
//!
//! 聚合在服务端做，网页只展示。费用并列给统一价与客户端快照，两者都只是求和，
//! 计价规则本体仍在 `team_pricing` / `crates/pricing`。

use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use crate::error::AppError;
use crate::scope::{self, Scope};
use crate::usage_query::Totals;

/// 单个维度最多返回的条数。按费用从高到低截断，长尾不重要。
pub const MAX_BREAKDOWN_ROWS: i64 = 200;
/// 按天趋势最多十年，防止无界区间拖垮查询。
const MAX_DAYS: i64 = 3660;
/// 小时桶保留最近约 400 天。再长就丢掉更早的小时，并在响应里标明截断。
const MAX_HOURS: i64 = 24 * 400;

/// 网页允许选的 UTC 偏移范围（分钟），对应 UTC-12:00 到 UTC+14:00。
pub const MIN_TZ_OFFSET_MINUTES: i32 = -12 * 60;
pub const MAX_TZ_OFFSET_MINUTES: i32 = 14 * 60;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, sqlx::FromRow)]
pub struct BreakdownRow {
    /// 分组键：日期、账号名、来源、模型、项目 key（没有项目为空串）。
    pub key: String,
    pub label: String,
    /// 账号或项目的 id，其它维度为空。
    pub id: Option<i64>,
    pub record_count: i64,
    pub total_tokens: i64,
    pub cost_snapshot: f64,
    pub unified_cost: f64,
    pub unpriced_count: i64,
    /// 同一分组里的已推送会话数。只有「按来源」有数，其它维度是 0。
    /// 没有消耗记录的来源（例如只推了会话的 Qoder、Cursor Agent）靠它出现在按 Agent 工具的统计里。
    pub session_count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub totals: Totals,
    pub by_day: Vec<BreakdownRow>,
    pub by_account: Vec<BreakdownRow>,
    pub by_source: Vec<BreakdownRow>,
    pub by_model: Vec<BreakdownRow>,
    pub by_provider: Vec<BreakdownRow>,
    pub by_project: Vec<BreakdownRow>,
    pub timing: Vec<TimingRow>,
    /// 趋势桶超过该粒度的上限。小时粒度保留最近的桶。
    #[serde(default)]
    pub by_day_truncated: bool,
}

/// 汇总的时间粒度。默认按天，和原来的 `by_day` 键一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grain {
    Hour,
    Day,
    Week,
    Month,
}

impl Grain {
    pub fn parse(value: Option<&str>) -> Result<Self, AppError> {
        match value.unwrap_or("day") {
            "hour" => Ok(Self::Hour),
            "day" => Ok(Self::Day),
            "week" => Ok(Self::Week),
            "month" => Ok(Self::Month),
            _ => Err(AppError::invalid("grain 只能是 hour、day、week 或 month")),
        }
    }

    fn sql(self) -> (&'static str, &'static str) {
        match self {
            Self::Hour => ("hour", "YYYY-MM-DD HH24:00"),
            Self::Day => ("day", "YYYY-MM-DD"),
            Self::Week => ("week", "IYYY-\"W\"IW"),
            Self::Month => ("month", "YYYY-MM"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, sqlx::FromRow)]
pub struct TimingRow {
    pub group_name: String,
    pub key: String,
    pub ttft_mean: Option<f64>,
    pub ttft_p50: Option<f64>,
    pub ttft_p95: Option<f64>,
    pub decode_mean: Option<f64>,
    pub decode_p50: Option<f64>,
    pub decode_p95: Option<f64>,
    pub speed_mean: Option<f64>,
    pub speed_p50: Option<f64>,
    pub speed_p95: Option<f64>,
}

const USAGE_METRICS: &str = "count(*)::bigint AS record_count,
    COALESCE(sum(u.total_tokens), 0)::bigint AS total_tokens,
    COALESCE(sum(u.cost_snapshot), 0)::float8 AS cost_snapshot,
    COALESCE(sum(u.unified_cost), 0)::float8 AS unified_cost,
    (count(*) FILTER (WHERE u.unified_pricing_source = 'unpriced'))::bigint AS unpriced_count";

/// 消耗记录聚合没有会话数。`session_count` 只在按来源时另算。
const METRICS: &str = "count(*)::bigint AS record_count,
    COALESCE(sum(u.total_tokens), 0)::bigint AS total_tokens,
    COALESCE(sum(u.cost_snapshot), 0)::float8 AS cost_snapshot,
    COALESCE(sum(u.unified_cost), 0)::float8 AS unified_cost,
    (count(*) FILTER (WHERE u.unified_pricing_source = 'unpriced'))::bigint AS unpriced_count,
    0::bigint AS session_count";

const RANKED: &str = "ORDER BY unified_cost DESC, total_tokens DESC, key ASC";

async fn dimension(
    pool: &PgPool,
    filter: &Scope,
    select_and_group: &str,
) -> Result<Vec<BreakdownRow>, AppError> {
    // 拼进去的都是本文件里的常量片段，没有任何用户输入。
    let sql = format!("{select_and_group} {RANKED} LIMIT {MAX_BREAKDOWN_ROWS}");
    Ok(filter.bind_query_as(&sql).fetch_all(pool).await?)
}

fn trend_scan(grain: Grain) -> (&'static str, i64) {
    match grain {
        Grain::Hour => ("DESC", MAX_HOURS),
        _ => ("ASC", MAX_DAYS),
    }
}

/// `newest_first` 时输入已按键降序。超限丢掉更早的桶，再翻回时间顺序。
fn take_trend<T>(mut rows: Vec<T>, limit: usize, newest_first: bool) -> (Vec<T>, bool) {
    let truncated = rows.len() > limit;
    if truncated {
        rows.truncate(limit);
    }
    if newest_first {
        rows.reverse();
    }
    (rows, truncated)
}

async fn by_day(
    pool: &PgPool,
    filter: &Scope,
    tz_offset_minutes: i32,
    grain: Grain,
) -> Result<(Vec<BreakdownRow>, bool), AppError> {
    let (unit, fmt) = grain.sql();
    let (direction, limit) = trend_scan(grain);
    let fetch_limit = limit + 1;
    let sql = format!(
        "SELECT to_char(date_trunc('{unit}', (u.occurred_at AT TIME ZONE 'UTC')
                        + $5::int * interval '1 minute'), '{fmt}') AS key,
                to_char(date_trunc('{unit}', (u.occurred_at AT TIME ZONE 'UTC')
                        + $5::int * interval '1 minute'), '{fmt}') AS label,
                NULL::bigint AS id, {METRICS}
         FROM usage_records u WHERE {usage_where}
         GROUP BY 1 ORDER BY key {direction} LIMIT {fetch_limit}",
        usage_where = scope::USAGE_WHERE,
    );
    let rows = filter
        .bind_query_as(&sql)
        .bind(tz_offset_minutes)
        .fetch_all(pool)
        .await?;
    Ok(take_trend(rows, limit as usize, direction == "DESC"))
}

#[derive(sqlx::FromRow)]
struct CoreAggRow {
    grp: i32,
    key: Option<String>,
    record_count: i64,
    total_tokens: i64,
    cost_snapshot: f64,
    unified_cost: f64,
    unpriced_count: i64,
}

fn rank_and_truncate(mut rows: Vec<BreakdownRow>) -> Vec<BreakdownRow> {
    rows.sort_by(|a, b| {
        b.unified_cost
            .total_cmp(&a.unified_cost)
            .then_with(|| b.total_tokens.cmp(&a.total_tokens))
            .then_with(|| a.key.cmp(&b.key))
    });
    rows.truncate(MAX_BREAKDOWN_ROWS as usize);
    rows
}

/// 单遍 `GROUPING SETS` 同时算出 totals、by_provider 与 by_model，把三次全扫描合并为一次。
async fn core_aggregates(
    pool: &PgPool,
    filter: &Scope,
) -> Result<(Totals, Vec<BreakdownRow>, Vec<BreakdownRow>), AppError> {
    let usage_where = scope::USAGE_WHERE;
    let sql = format!(
        "SELECT GROUPING(u.provider, u.model)::int AS grp,
                CASE
                    WHEN GROUPING(u.provider) = 0 THEN u.provider
                    WHEN GROUPING(u.model) = 0 THEN u.model
                    ELSE NULL
                END AS key,
                {USAGE_METRICS}
         FROM usage_records u
         WHERE {usage_where}
         GROUP BY GROUPING SETS ((), (u.provider), (u.model))"
    );
    let rows: Vec<CoreAggRow> = filter.bind_query_as(&sql).fetch_all(pool).await?;
    let mut totals = Totals {
        record_count: 0,
        total_tokens: 0,
        cost_snapshot_total: 0.0,
        unified_cost_total: 0.0,
        unified_unpriced_count: 0,
    };
    let mut by_provider = Vec::new();
    let mut by_model = Vec::new();
    for row in rows {
        match row.grp {
            // 3 = 0b11: 两者皆聚合 -> totals
            3 => {
                totals = Totals {
                    record_count: row.record_count,
                    total_tokens: row.total_tokens,
                    cost_snapshot_total: row.cost_snapshot,
                    unified_cost_total: row.unified_cost,
                    unified_unpriced_count: row.unpriced_count,
                };
            }
            // 1 = 0b01: provider 分组
            1 => {
                let key = row.key.unwrap_or_default();
                by_provider.push(BreakdownRow {
                    label: key.clone(),
                    key,
                    id: None,
                    record_count: row.record_count,
                    total_tokens: row.total_tokens,
                    cost_snapshot: row.cost_snapshot,
                    unified_cost: row.unified_cost,
                    unpriced_count: row.unpriced_count,
                    session_count: 0,
                });
            }
            // 2 = 0b10: model 分组
            2 => {
                let key = row.key.unwrap_or_default();
                by_model.push(BreakdownRow {
                    label: key.clone(),
                    key,
                    id: None,
                    record_count: row.record_count,
                    total_tokens: row.total_tokens,
                    cost_snapshot: row.cost_snapshot,
                    unified_cost: row.unified_cost,
                    unpriced_count: row.unpriced_count,
                    session_count: 0,
                });
            }
            _ => {}
        }
    }
    Ok((
        totals,
        rank_and_truncate(by_provider),
        rank_and_truncate(by_model),
    ))
}

/// `tz_offset_minutes` 只影响「按天」怎么切日界；调用方先用上面的范围常量校验。
pub async fn build(
    pool: &PgPool,
    filter: &Scope,
    tz_offset_minutes: i32,
    grain: Grain,
) -> Result<Summary, AppError> {
    let usage_where = scope::USAGE_WHERE;
    let by_account_sql = format!(
        "SELECT a.account AS key, a.account AS label, a.id AS id, {METRICS}
         FROM usage_records u JOIN remote_accounts a ON a.id = u.account_id
         WHERE {usage_where} GROUP BY a.id, a.account"
    );
    let by_project_sql = format!(
        "SELECT COALESCE(p.key, '') AS key, COALESCE(p.name, '未归属项目') AS label,
                p.id AS id, {METRICS}
         FROM usage_records u LEFT JOIN projects p ON p.id = u.project_id
         WHERE {usage_where} GROUP BY p.id, p.key, p.name"
    );
    let (
        (totals, by_provider, by_model),
        by_account,
        by_source,
        by_project,
        (by_day, by_day_truncated),
        timing,
    ) = tokio::try_join!(
        core_aggregates(pool, filter),
        dimension(pool, filter, &by_account_sql),
        source_rows(pool, filter),
        dimension(pool, filter, &by_project_sql),
        by_day(pool, filter, tz_offset_minutes, grain),
        timing(pool, filter),
    )?;
    Ok(Summary {
        totals,
        by_day,
        by_account,
        by_source,
        by_model,
        by_provider,
        by_project,
        timing,
        by_day_truncated,
    })
}

async fn timing(pool: &PgPool, filter: &Scope) -> Result<Vec<TimingRow>, AppError> {
    let usage_where = scope::USAGE_WHERE;
    let metrics = "avg(u.ttft_ms)::float8 AS ttft_mean,
        percentile_cont(0.5) WITHIN GROUP (ORDER BY u.ttft_ms)::float8 AS ttft_p50,
        percentile_cont(0.95) WITHIN GROUP (ORDER BY u.ttft_ms)::float8 AS ttft_p95,
        avg(u.decode_ms)::float8 AS decode_mean,
        percentile_cont(0.5) WITHIN GROUP (ORDER BY u.decode_ms)::float8 AS decode_p50,
        percentile_cont(0.95) WITHIN GROUP (ORDER BY u.decode_ms)::float8 AS decode_p95,
        avg(u.tokens_per_second)::float8 AS speed_mean,
        percentile_cont(0.5) WITHIN GROUP (ORDER BY u.tokens_per_second)::float8 AS speed_p50,
        percentile_cont(0.95) WITHIN GROUP (ORDER BY u.tokens_per_second)::float8 AS speed_p95";
    let sql = format!(
        "SELECT CASE WHEN GROUPING(u.model) = 0 THEN 'model' ELSE 'provider' END AS group_name,
                CASE WHEN GROUPING(u.model) = 0 THEN u.model ELSE u.provider END AS key,
                {metrics}
         FROM usage_records u
         WHERE {usage_where}
           AND (u.ttft_ms IS NOT NULL OR u.decode_ms IS NOT NULL OR u.tokens_per_second IS NOT NULL)
         GROUP BY GROUPING SETS ((u.model), (u.provider))
         ORDER BY group_name ASC, key ASC"
    );
    Ok(filter.bind_query_as(&sql).fetch_all(pool).await?)
}

/// 按来源：消耗记录与已推送会话取并集。
///
/// 只有会话、没有消耗记录的来源（Qoder、Cursor Agent 常见）token 与费用是 0，
/// `session_count` 仍让它们出现在「按 Agent 工具」里。费用与 token 仍只加总消耗记录。
async fn source_rows(pool: &PgPool, filter: &Scope) -> Result<Vec<BreakdownRow>, AppError> {
    let sql = format!(
        "SELECT COALESCE(usage.key, sessions.key) AS key,
                COALESCE(usage.key, sessions.key) AS label,
                NULL::bigint AS id,
                COALESCE(usage.record_count, 0)::bigint AS record_count,
                COALESCE(usage.total_tokens, 0)::bigint AS total_tokens,
                COALESCE(usage.cost_snapshot, 0)::float8 AS cost_snapshot,
                COALESCE(usage.unified_cost, 0)::float8 AS unified_cost,
                COALESCE(usage.unpriced_count, 0)::bigint AS unpriced_count,
                COALESCE(sessions.session_count, 0)::bigint AS session_count
         FROM (
             SELECT u.source AS key, {USAGE_METRICS}
             FROM usage_records u WHERE {usage_where}
             GROUP BY u.source
         ) AS usage
         FULL OUTER JOIN (
             SELECT s.source AS key, count(*)::bigint AS session_count
             FROM sessions s WHERE {session_where}
             GROUP BY s.source
         ) AS sessions ON sessions.key = usage.key
         {RANKED} LIMIT {MAX_BREAKDOWN_ROWS}",
        usage_where = scope::USAGE_WHERE,
        session_where = scope::SESSION_WHERE,
    );
    Ok(filter.bind_query_as(&sql).fetch_all(pool).await?)
}

/// 一场会话自己的消耗：按模型拆开，合计由调用方求和。
///
/// 消耗记录与会话靠（账号, 设备, 来源, session_id）对上，与推送时的去重维度一致。
pub async fn for_session(
    pool: &PgPool,
    account_id: i64,
    device_pk: i64,
    source: &str,
    session_id: &str,
) -> Result<Vec<BreakdownRow>, AppError> {
    let sql = format!(
        "SELECT u.model AS key, u.model AS label, NULL::bigint AS id, {METRICS}
         FROM usage_records u
         WHERE u.account_id = $1 AND u.device_pk = $2 AND u.source = $3 AND u.session_id = $4
         GROUP BY u.model {RANKED} LIMIT {MAX_BREAKDOWN_ROWS}"
    );
    Ok(sqlx::query_as(&sql)
        .bind(account_id)
        .bind(device_pk)
        .bind(source)
        .bind(session_id)
        .fetch_all(pool)
        .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hour_trend_keeps_the_newest_buckets() {
        let (direction, limit) = trend_scan(Grain::Hour);
        assert_eq!(direction, "DESC");
        assert!(limit >= 24 * 400);
        let (keys, truncated) = take_trend(vec!["03", "02", "01"], 2, true);
        assert!(truncated);
        assert_eq!(keys, ["02", "03"]);
    }

    #[test]
    fn day_trend_keeps_the_oldest_buckets() {
        let (direction, limit) = trend_scan(Grain::Day);
        assert_eq!(direction, "ASC");
        assert_eq!(limit, MAX_DAYS);
        let (keys, truncated) = take_trend(vec!["01", "02", "03"], 2, false);
        assert!(truncated);
        assert_eq!(keys, ["01", "02"]);
    }
}
