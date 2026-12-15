use std::collections::BTreeMap;
use std::sync::LazyLock;

use pricing::PriceIndex;
use rusqlite::{params, params_from_iter, types::Value, Connection};

use crate::domain::{Filter, PriceEntry, PriceTable};
use crate::rollup_source::dimension_clauses;

#[path = "tier_sql.rs"]
mod tier_sql;

pub(crate) use tier_sql::{PRICE_JOINS, ROLLUP_PRICE_JOINS};

pub(crate) static ROLLUP_SPEED_TIER_UNMET_EXPR: SqlText =
    SqlText(LazyLock::new(tier_sql::rollup_speed_tier_unmet_expr));

/// `COALESCE(pe.col, pf.col)`：精确条目优先，否则兜底。
macro_rules! p {
    ($col:ident) => {
        concat!(
            "COALESCE(pe.",
            stringify!($col),
            ", pf.",
            stringify!($col),
            ")"
        )
    };
}
macro_rules! p0 {
    ($col:ident) => {
        concat!(
            "COALESCE(pe.",
            stringify!($col),
            ", pf.",
            stringify!($col),
            ", 0)"
        )
    };
}
macro_rules! pb {
    ($col:ident) => {
        concat!(
            "COALESCE(pe_base.",
            stringify!($col),
            ", pf_base.",
            stringify!($col),
            ")"
        )
    };
}
macro_rules! pb0 {
    ($col:ident) => {
        concat!(
            "COALESCE(pe_base.",
            stringify!($col),
            ", pf_base.",
            stringify!($col),
            ", 0)"
        )
    };
}

macro_rules! raw_one_h {
    () => {
        &pricing::one_hour_tokens_sql("r.cache_creation_1h_tokens", "r.cache_creation_tokens")
    };
}
macro_rules! raw_five_m {
    () => {
        &pricing::five_minute_tokens_sql("r.cache_creation_1h_tokens", "r.cache_creation_tokens")
    };
}

macro_rules! tiered_raw {
    ($tokens:expr, $base:expr, $above:expr) => {
        pricing::tiered_sql($tokens, $base, $above)
    };
}

/// 预聚合分层：`above_tokens` 已是逐行超出阈值部分的和。
macro_rules! tiered_split {
    ($tokens:expr, $above_tokens:expr, $base:expr, $above:expr) => {
        pricing::tiered_preaggregated_sql($tokens, $above_tokens, $base, $above)
    };
}

pub(crate) struct SqlText(LazyLock<String>);

impl std::fmt::Display for SqlText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// 档位行的 1h 单价已经叠好；标准行仍按未配置时 `2 × input` 回落。
fn charged_rate(stored: &str, fallback: &str) -> String {
    format!(
        "(CASE WHEN COALESCE(pe.service_tier, pf.service_tier, '') != '' THEN {stored} ELSE {fallback} END)"
    )
}

fn charged_one_h_rate() -> String {
    charged_rate(
        p0!(cache_creation_1h),
        &pricing::one_hour_rate_sql(p0!(cache_creation_1h), p!(input)),
    )
}

fn charged_one_h_above() -> String {
    charged_rate(
        p0!(cache_creation_1h_above_200k),
        &pricing::one_hour_above_rate_sql(p0!(cache_creation_1h_above_200k), p0!(input_above_200k)),
    )
}

fn build_cost_expr() -> String {
    let one_h_rate = charged_one_h_rate();
    let one_h_above = charged_one_h_above();
    format!(
        "
    CASE
        WHEN r.native_cost IS NOT NULL THEN r.native_cost
        WHEN COALESCE(pe.input, pf.input) IS NOT NULL THEN {input} + {output} + {cache_read} + {five_m} + {one_h}
        ELSE NULL
    END",
        input = tiered_raw!("r.input_tokens", p!(input), p0!(input_above_200k)),
        output = tiered_raw!("r.output_tokens", p!(output), p0!(output_above_200k)),
        cache_read = tiered_raw!(
            "r.cache_read_tokens",
            p!(cache_read),
            p0!(cache_read_above_200k)
        ),
        five_m = tiered_raw!(
            raw_five_m!(),
            p!(cache_creation),
            p0!(cache_creation_above_200k)
        ),
        one_h = tiered_raw!(raw_one_h!(), &one_h_rate, &one_h_above),
    )
}

pub(crate) static COST_EXPR: SqlText = SqlText(LazyLock::new(build_cost_expr));

/// 未定价标志（每行 0/1）。
pub(crate) const UNPRICED_EXPR: &str = "
    CASE
        WHEN r.native_cost IS NOT NULL THEN 0
        WHEN COALESCE(pe.input, pf.input) IS NOT NULL THEN 0
        ELSE 1
    END";

/// 费用来源：native > 精确匹配条目 origin > 兜底条目 origin > none。
pub(crate) const COST_SOURCE_EXPR: &str = "
    CASE
        WHEN r.native_cost IS NOT NULL THEN 'native'
        WHEN pe.model IS NOT NULL THEN COALESCE(pe.origin, 'user')
        WHEN pf.model IS NOT NULL THEN COALESCE(pf.origin, 'user')
        ELSE 'none'
    END";

/// 把价目表按库内实际出现过的模型预解后装进临时表 `price_rows`，供 `PRICE_JOINS` 取价。
///
/// 两个关键不变量：
/// 1. 每模型经 [`pricing::PriceIndex::resolve_model_rows`] 预解，与内存路径 [`pricing::find_price`]
///    共用同一套确定性归一（去厂商前缀、去末尾日期、版本收点分）与精确/兜底优先级；
/// 2. 两条部分唯一索引把 `(model, provider, service_tier)`（非空 provider）与
///    `(model, service_tier)`（`provider IS NULL`）各钉死为至多一行，从表结构上杜绝
///    `LEFT JOIN` 笛卡尔翻倍（哪怕用户价表里填了大小写重复项）。
///
/// 库内去重模型数经 `idx_usage_model` 跳跃索引扫描通常只有几十个，比原先把 1400+ 条快照整张灌入
/// 临时表更快，且免掉了在 SQL 里逐行做字符串归一的开销。
///
/// 别名在 [`PriceIndex`] 里展成目标单价后再写入。标准行带目标的阶梯价和 `max_input_tokens`。
/// 加速行另写，`fast` 没有自己的单价时写入 `priority`。展不开的别名不插入，避免被当成 $0。
pub(crate) fn install_prices(conn: &Connection, prices: &PriceTable) -> Result<(), String> {
    conn.execute_batch(
        "DROP TABLE IF EXISTS price_rows;
         CREATE TEMP TABLE price_rows (
             model TEXT NOT NULL,
             provider TEXT,
             service_tier TEXT NOT NULL DEFAULT '',
             input REAL NOT NULL DEFAULT 0,
             output REAL NOT NULL DEFAULT 0,
             cache_read REAL NOT NULL DEFAULT 0,
             cache_creation REAL NOT NULL DEFAULT 0,
             cache_creation_1h REAL NOT NULL DEFAULT 0,
             input_above_200k REAL NOT NULL DEFAULT 0,
             output_above_200k REAL NOT NULL DEFAULT 0,
             cache_read_above_200k REAL NOT NULL DEFAULT 0,
             cache_creation_above_200k REAL NOT NULL DEFAULT 0,
             cache_creation_1h_above_200k REAL NOT NULL DEFAULT 0,
             max_input_tokens INTEGER,
             origin TEXT NOT NULL DEFAULT 'user'
         );
         CREATE UNIQUE INDEX price_rows_exact
             ON price_rows(model, provider, service_tier) WHERE provider IS NOT NULL;
         CREATE UNIQUE INDEX price_rows_fallback
             ON price_rows(model, service_tier) WHERE provider IS NULL;",
    )
    .map_err(|e| e.to_string())?;
    if prices.prices.is_empty() {
        return Ok(());
    }
    let models = distinct_values(conn, "model", true)?;
    if models.is_empty() {
        return Ok(());
    }
    let index = PriceIndex::new(prices);
    let mut stmt = conn
        .prepare(
            "INSERT INTO price_rows (
                model, provider, service_tier, input, output, cache_read, cache_creation,
                cache_creation_1h, input_above_200k, output_above_200k, cache_read_above_200k,
                cache_creation_above_200k, cache_creation_1h_above_200k,
                max_input_tokens, origin
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        )
        .map_err(|e| e.to_string())?;
    let mut insert =
        |model: &str, provider: Option<&str>, entry: &PriceEntry| -> Result<(), String> {
            let max_input_tokens = entry
                .max_input_tokens
                .map(|value| i64::try_from(value).map_err(|err| err.to_string()))
                .transpose()?;
            for tier in pricing::service_tier_prices(entry) {
                stmt.execute(params![
                    model,
                    provider,
                    tier.service_tier,
                    tier.input,
                    tier.output,
                    tier.cache_read,
                    tier.cache_creation,
                    tier.cache_creation_1h,
                    tier.input_above_200k,
                    tier.output_above_200k,
                    tier.cache_read_above_200k,
                    tier.cache_creation_above_200k,
                    tier.cache_creation_1h_above_200k,
                    max_input_tokens,
                    entry.origin.as_str(),
                ])
                .map(|_| ())
                .map_err(|e| e.to_string())?;
            }
            Ok(())
        };
    for model in &models {
        let (fallback, exact) = index.resolve_model_rows(model);
        if let Some(entry) = fallback {
            insert(model, None, entry)?;
        }
        for (provider, entry) in exact {
            insert(model, Some(provider.as_str()), entry)?;
        }
    }
    Ok(())
}

/// Filter → (WHERE 子句片段列表, 参数)。时间条件加在明细表 `r.` 上，维度过滤与工厂共用。
pub(crate) fn filter_clauses(filter: &Filter) -> (Vec<String>, Vec<Value>) {
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<Value> = Vec::new();
    if let Some(from) = &filter.from {
        clauses.push("r.occurred_at >= ?".to_string());
        params.push(Value::Text(from.clone()));
    }
    if let Some(to) = &filter.to {
        clauses.push("r.occurred_at <= ?".to_string());
        params.push(Value::Text(to.clone()));
    }
    let (dim_clauses, dim_params) = dimension_clauses(filter, "r");
    clauses.extend(dim_clauses);
    params.extend(dim_params);
    (clauses, params)
}

pub(crate) struct SessionUsageTotals {
    pub total_tokens: i64,
    pub non_cache_tokens: i64,
    pub cost: Option<f64>,
    pub unpriced: bool,
}

/// 按精确 `(source, session_id)` 聚合消耗记录。对话目录挂用量，不改变会话管理口径。
pub(crate) fn usage_rollups_for_sessions(
    conn: &Connection,
    prices: &PriceTable,
    keys: &[(String, String)],
) -> Result<BTreeMap<(String, String), SessionUsageTotals>, String> {
    let mut totals = BTreeMap::new();
    if keys.is_empty() {
        return Ok(totals);
    }
    install_prices(conn, prices)?;
    let mut clauses = Vec::with_capacity(keys.len());
    let mut params: Vec<Value> = Vec::with_capacity(keys.len() * 2);
    for (source, session_id) in keys {
        clauses.push("(r.source = ? AND r.session_id = ?)".to_string());
        params.push(Value::Text(source.clone()));
        params.push(Value::Text(session_id.clone()));
    }
    let sql = format!(
        "SELECT r.source, r.session_id,
            COALESCE(SUM(r.total_tokens), 0),
            SUM({COST_EXPR}),
            COALESCE(SUM({UNPRICED_EXPR}), 0),
            COALESCE(SUM(r.cache_read_tokens), 0),
            COALESCE(SUM(r.cache_creation_tokens), 0)
         FROM usage_records r
         {PRICE_JOINS}
         WHERE {}
         GROUP BY r.source, r.session_id",
        clauses.join(" OR "),
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(params.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<f64>>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    for (source, session_id, total_tokens, cost, unpriced_count, cache_read, cache_creation) in rows
    {
        totals.insert(
            (source, session_id),
            SessionUsageTotals {
                total_tokens,
                non_cache_tokens: crate::domain::non_cache_tokens(
                    total_tokens,
                    cache_read,
                    cache_creation,
                ),
                cost,
                unpriced: unpriced_count > 0,
            },
        );
    }
    Ok(totals)
}

/// 转义 LIKE 通配符，避免用户输入的 `%`/`_` 被解释为通配符。
pub(crate) fn escape_like(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub(crate) fn where_sql(clauses: &[String]) -> String {
    if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    }
}

pub(crate) fn ratio(numerator: i64, denominator: i64) -> Option<f64> {
    if denominator <= 0 {
        None
    } else {
        Some(numerator as f64 / denominator as f64)
    }
}

/// 预聚合表上的费用表达式。与 `COST_EXPR` 逐行版语义一一对应：
/// `has_native` 进了主键，所以一组行要么全带 native_cost（直接取和），
/// 要么全不带（按 token 计价），两类不会混在同一行里。
///
/// 与逐行版有一处无法消除的差别：这里是「先把 token 加起来再乘单价」，逐行版是
/// 「每行乘完单价再相加」。数学上等价，浮点下不是——实测两者的费用差在 1e-14 量级
/// （token 数与占比完全一致）。金额以美元计，这个差比一分钱的十亿分之一还小，
/// 界面上取不到；但比对两条路径的测试得用容差，不能要求 f64 逐位相等。
fn rollup_case(native: &str, body: String) -> String {
    format!(
        "
    CASE
        WHEN d.has_native = 1 THEN {native}
        WHEN COALESCE(pe.input, pf.input) IS NOT NULL THEN {body}
        ELSE NULL
    END"
    )
}

fn rollup_parts(rates: [&str; 10]) -> String {
    format!(
        "{} + {} + {} + {} + {}",
        tiered_split!(
            "d.input_tokens",
            "d.input_tokens_above_200k",
            rates[0],
            rates[1]
        ),
        tiered_split!(
            "d.output_tokens",
            "d.output_tokens_above_200k",
            rates[2],
            rates[3]
        ),
        tiered_split!(
            "d.cache_read_tokens",
            "d.cache_read_tokens_above_200k",
            rates[4],
            rates[5]
        ),
        tiered_split!(
            "(MAX(d.cache_creation_tokens, 0) - MAX(d.cache_creation_1h_tokens, 0))",
            "d.cache_creation_tokens_above_200k",
            rates[6],
            rates[7]
        ),
        tiered_split!(
            "MAX(d.cache_creation_1h_tokens, 0)",
            "d.cache_creation_1h_tokens_above_200k",
            rates[8],
            rates[9]
        ),
    )
}

fn rollup_charged_body() -> String {
    let one_h = charged_one_h_rate();
    let one_h_above = charged_one_h_above();
    rollup_parts([
        p!(input),
        p0!(input_above_200k),
        p!(output),
        p0!(output_above_200k),
        p!(cache_read),
        p0!(cache_read_above_200k),
        p!(cache_creation),
        p0!(cache_creation_above_200k),
        &one_h,
        &one_h_above,
    ])
}

fn rollup_standard_body() -> String {
    let one_h = pricing::one_hour_rate_sql(pb0!(cache_creation_1h), pb!(input));
    let one_h_above = pricing::one_hour_above_rate_sql(
        pb0!(cache_creation_1h_above_200k),
        pb0!(input_above_200k),
    );
    rollup_parts([
        pb!(input),
        pb0!(input_above_200k),
        pb!(output),
        pb0!(output_above_200k),
        pb!(cache_read),
        pb0!(cache_read_above_200k),
        pb!(cache_creation),
        pb0!(cache_creation_above_200k),
        &one_h,
        &one_h_above,
    ])
}

fn rollup_standard_total() -> String {
    format!(
        "CASE WHEN COALESCE(pe_base.input, pf_base.input) IS NOT NULL THEN {} ELSE NULL END",
        rollup_standard_body()
    )
}

fn build_rollup_cost_expr() -> String {
    rollup_case("d.native_cost", rollup_charged_body())
}

pub(crate) static ROLLUP_COST_EXPR: SqlText = SqlText(LazyLock::new(build_rollup_cost_expr));

fn build_rollup_cache_savings_expr() -> String {
    format!(
        "
    CASE
        WHEN COALESCE(pe.input, pf.input) IS NOT NULL THEN {}
        ELSE NULL
    END",
        pricing::cache_savings_sql("d.cache_read_tokens", pb!(input), pb0!(cache_read)),
    )
}

pub(crate) static ROLLUP_CACHE_SAVINGS_EXPR: SqlText =
    SqlText(LazyLock::new(build_rollup_cache_savings_expr));

/// 未定价计数。逐行版每行贡献 0/1，聚合版一组贡献 `record_count`，求和结果一致。
pub(crate) const ROLLUP_UNPRICED_EXPR: &str = "
    CASE
        WHEN d.has_native = 1 THEN 0
        WHEN COALESCE(pe.input, pf.input) IS NOT NULL THEN 0
        ELSE d.record_count
    END";

/// 已定价行的 Token，条件与 `ROLLUP_UNPRICED_EXPR` 相反。
pub(crate) const ROLLUP_PRICED_TOKENS_EXPR: &str = "
    CASE
        WHEN d.has_native = 1 THEN d.total_tokens
        WHEN COALESCE(pe.input, pf.input) IS NOT NULL THEN d.total_tokens
        ELSE 0
    END";

/// 预聚合表上的费用来源，与逐行 `COST_SOURCE_EXPR` 同口径。
pub(crate) const ROLLUP_COST_SOURCE_EXPR: &str = "
    CASE
        WHEN d.has_native = 1 THEN 'native'
        WHEN pe.model IS NOT NULL THEN COALESCE(pe.origin, 'user')
        WHEN pf.model IS NOT NULL THEN COALESCE(pf.origin, 'user')
        ELSE 'none'
    END";

fn rollup_component(standard_component: String) -> String {
    tier_sql::bucket_sql("d.has_native = 1", &standard_component)
}

fn cache_creation_parts(
    creation: &str,
    creation_above: &str,
    one_h: &str,
    one_h_above: &str,
) -> String {
    format!(
        "{} + {}",
        tiered_split!(
            "(MAX(d.cache_creation_tokens, 0) - MAX(d.cache_creation_1h_tokens, 0))",
            "d.cache_creation_tokens_above_200k",
            creation,
            creation_above
        ),
        tiered_split!(
            "MAX(d.cache_creation_1h_tokens, 0)",
            "d.cache_creation_1h_tokens_above_200k",
            one_h,
            one_h_above
        ),
    )
}

/// 用户单价 / 快照按口径拆出的费用。native 整笔不进这四档。四档始终是标准基准。
fn build_rollup_cost_input_expr() -> String {
    rollup_component(tiered_split!(
        "d.input_tokens",
        "d.input_tokens_above_200k",
        pb!(input),
        pb0!(input_above_200k)
    ))
}

fn build_rollup_cost_output_expr() -> String {
    rollup_component(tiered_split!(
        "d.output_tokens",
        "d.output_tokens_above_200k",
        pb!(output),
        pb0!(output_above_200k)
    ))
}

fn build_rollup_cost_cache_read_expr() -> String {
    rollup_component(tiered_split!(
        "d.cache_read_tokens",
        "d.cache_read_tokens_above_200k",
        pb!(cache_read),
        pb0!(cache_read_above_200k)
    ))
}

fn build_rollup_cost_cache_creation_expr() -> String {
    let standard_one_h = pricing::one_hour_rate_sql(pb0!(cache_creation_1h), pb!(input));
    let standard_one_h_above = pricing::one_hour_above_rate_sql(
        pb0!(cache_creation_1h_above_200k),
        pb0!(input_above_200k),
    );
    rollup_component(cache_creation_parts(
        pb!(cache_creation),
        pb0!(cache_creation_above_200k),
        &standard_one_h,
        &standard_one_h_above,
    ))
}

fn build_rollup_speed_premium_expr() -> String {
    tier_sql::premium_sql(
        "d.has_native = 1",
        &tier_sql::rollup_tier_hit(),
        &build_rollup_cost_expr(),
        &rollup_standard_total(),
    )
}

pub(crate) static ROLLUP_SPEED_PREMIUM_EXPR: SqlText =
    SqlText(LazyLock::new(build_rollup_speed_premium_expr));

pub(crate) static ROLLUP_COST_INPUT_EXPR: SqlText =
    SqlText(LazyLock::new(build_rollup_cost_input_expr));
pub(crate) static ROLLUP_COST_OUTPUT_EXPR: SqlText =
    SqlText(LazyLock::new(build_rollup_cost_output_expr));
pub(crate) static ROLLUP_COST_CACHE_READ_EXPR: SqlText =
    SqlText(LazyLock::new(build_rollup_cost_cache_read_expr));
pub(crate) static ROLLUP_COST_CACHE_CREATION_EXPR: SqlText =
    SqlText(LazyLock::new(build_rollup_cost_cache_creation_expr));

pub(crate) fn bucket_expr(grain: &str) -> &'static str {
    match grain {
        "hour" => "substr(d.first_at, 1, 13)",
        "week" => "strftime('%G-W%V', d.day)",
        "month" => "substr(d.day, 1, 7)",
        _ => "d.day",
    }
}

pub(crate) fn latest_nonempty_key_sql(column: &str) -> String {
    format!("MAX(CASE WHEN r.{column} != '' THEN r.occurred_at || char(31) || r.{column} END)")
}

pub(crate) fn unwrap_latest_key_sql(alias: &str) -> String {
    format!("COALESCE(substr({alias}, instr({alias}, char(31)) + 1), '')")
}

/// 分组或单行的不含缓存 Token。负缓存按 0，结果不为负，也不超过非负总量。
pub(crate) fn non_cache_sum_sql(total: &str, cache_read: &str, cache_creation: &str) -> String {
    format!(
        "MAX(0, MAX(COALESCE({total}, 0), 0) - MAX(COALESCE({cache_read}, 0), 0) - MAX(COALESCE({cache_creation}, 0), 0))"
    )
}

pub(crate) fn session_rollup_sql(
    inner_sql: &str,
    include_cost: bool,
    limit_top: bool,
    basis: crate::domain::TokenDisplayBasis,
) -> String {
    let project = unwrap_latest_key_sql("project_key");
    let model = unwrap_latest_key_sql("model_key");
    let source_file = unwrap_latest_key_sql("file_key");
    let (cost_select, joins) = if include_cost {
        (
            format!(
                "SUM({ROLLUP_COST_EXPR}) AS cost, COALESCE(SUM({ROLLUP_UNPRICED_EXPR}), 0) AS unpriced_count"
            ),
            ROLLUP_PRICE_JOINS,
        )
    } else {
        (
            "CAST(NULL AS REAL) AS cost, 0 AS unpriced_count".to_string(),
            "",
        )
    };
    let rank = match basis {
        crate::domain::TokenDisplayBasis::WithoutCache => "non_cache_tokens",
        crate::domain::TokenDisplayBasis::WithCache => "total_tokens",
    };
    let order_limit = if limit_top {
        format!("ORDER BY {rank} DESC, source ASC, session_id ASC\n            LIMIT ?")
    } else {
        String::new()
    };
    let non_cache = non_cache_sum_sql(
        "SUM(d.total_tokens)",
        "SUM(d.cache_read_tokens)",
        "SUM(d.cache_creation_tokens)",
    );
    format!(
        "SELECT source, session_id, total_tokens, started_at, ended_at,
            {project} AS project,
            {model} AS model,
            {source_file} AS source_file,
            cost, unpriced_count, non_cache_tokens
         FROM (
            SELECT d.source AS source, d.session_id AS session_id,
                SUM(d.total_tokens) AS total_tokens,
                MIN(d.first_at) AS started_at,
                MAX(d.last_at) AS ended_at,
                MAX(CASE WHEN d.project != '' THEN d.last_at || char(31) || d.project END) AS project_key,
                MAX(CASE WHEN d.model != '' THEN d.last_at || char(31) || d.model END) AS model_key,
                MAX(d.file_key) AS file_key,
                {cost_select},
                {non_cache} AS non_cache_tokens
            FROM ({inner_sql}) d
            {joins}
            GROUP BY d.source, d.session_id
            {order_limit}
         )"
    )
}

pub(crate) fn distinct_values(
    conn: &Connection,
    column: &str,
    skip_empty: bool,
) -> Result<Vec<String>, String> {
    let seed_where = if skip_empty {
        format!(" WHERE {column} != ''")
    } else {
        String::new()
    };
    let step_and = if skip_empty {
        format!(" AND {column} != ''")
    } else {
        String::new()
    };
    let sql = format!(
        "WITH RECURSIVE distinct_scan(value) AS (
            SELECT MIN({column}) FROM usage_records{seed_where}
            UNION ALL
            SELECT (
                SELECT MIN({column}) FROM usage_records
                WHERE {column} > distinct_scan.value{step_and}
            )
            FROM distinct_scan WHERE distinct_scan.value IS NOT NULL
         )
         SELECT value FROM distinct_scan WHERE value IS NOT NULL"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}
