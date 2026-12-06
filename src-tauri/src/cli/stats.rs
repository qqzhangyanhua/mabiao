use serde::Serialize;

use crate::conversation::run_session_checkup;
use crate::domain::{
    ConversationQuery, ModelLatencyBenchmark, OverviewCostBreakdown, OverviewCostSources,
    OverviewDto, SessionCheckupKind, SessionCheckupReport,
};
use crate::query;

use super::args::{self, Args};
use super::format::{self, fmt_num};
use super::readonly::{filter_from, prices, with_readonly};
use super::{fail, usage_error, CommandError, Env, Io};

const HELP: &str = "\
用法: mabiao stats [--from <RFC3339>] [--to <RFC3339>] [--format json|table]
  输出区间聚合用量、缓存省钱估算、耗时基准与会话体检。
  默认 JSON。库还不存在时输出空结构。
";

#[derive(Debug, Serialize)]
struct StatsReport {
    usage: OverviewDto,
    cache_savings_usd: Option<f64>,
    timing: Vec<ModelLatencyBenchmark>,
    checkup: SessionCheckupReport,
}

pub(super) fn run(raw: &[String], io: &mut Io, env: &Env) -> Result<(), CommandError> {
    let args = args::parse(raw).map_err(usage_error)?;
    if args::has(&args, "help") {
        io.write_stdout_text(HELP);
        return Ok(());
    }
    args::reject_unknown(&args, &["help", "from", "to", "format"]).map_err(usage_error)?;
    args::reject_rest(&args).map_err(usage_error)?;
    let from = args::one(&args, "from").map_err(usage_error)?;
    let to = args::one(&args, "to").map_err(usage_error)?;
    let report = report(env, from, to).map_err(fail)?;
    match output_format(&args).map_err(usage_error)? {
        Output::Json => {
            let mut value =
                serde_json::to_value(&report).map_err(|error| fail(error.to_string()))?;
            strip_display_basis(&mut value);
            format::write_pretty(io, &value).map_err(fail)
        }
        Output::Table => {
            io.write_stdout_text(&table(&report));
            Ok(())
        }
    }
}

pub(crate) fn usage_json(
    env: &Env,
    from: Option<&str>,
    to: Option<&str>,
) -> Result<String, String> {
    let report = report(env, from, to)?;
    let mut value = serde_json::json!({
        "usage": report.usage,
        "cache_savings_usd": report.cache_savings_usd,
    });
    strip_display_basis(&mut value);
    format::write_compact(&value)
}

fn strip_display_basis(value: &mut serde_json::Value) {
    let Some(usage) = value.get_mut("usage").and_then(|item| item.as_object_mut()) else {
        return;
    };
    usage.remove("non_cache_tokens");
}

pub(crate) fn checkup_json(
    env: &Env,
    from: Option<&str>,
    to: Option<&str>,
) -> Result<String, String> {
    format::write_compact(&report(env, from, to)?.checkup)
}

fn report(env: &Env, from: Option<&str>, to: Option<&str>) -> Result<StatsReport, String> {
    let filter = filter_from(from, to);
    let prices = prices(env);
    with_readonly(env, empty_report, |conn| {
        let usage = query::overview(conn, &filter, &prices)?;
        let timing = query::model_latency_benchmarks(conn, &filter)?;
        let checkup = run_session_checkup(conn, &env.home, &prices, &query_for(&filter))?;
        Ok(StatsReport {
            cache_savings_usd: usage.cache_savings_usd,
            usage,
            timing,
            checkup,
        })
    })
}

fn query_for(filter: &crate::domain::Filter) -> ConversationQuery {
    ConversationQuery {
        from: filter.from.clone(),
        to: filter.to.clone(),
        ..ConversationQuery::default()
    }
}

fn empty_report() -> StatsReport {
    StatsReport {
        usage: OverviewDto {
            total_tokens: 0,
            input_tokens: 0,
            output_tokens: 0,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            reasoning_tokens: 0,
            session_count: 0,
            cost: None,
            cache_savings_usd: None,
            unpriced: false,
            cost_breakdown: OverviewCostBreakdown::default(),
            cost_sources: OverviewCostSources::default(),
            speed_premium_usd: 0.0,
            speed_tier_unmet: false,
            non_cache_tokens: 0,
        },
        cache_savings_usd: None,
        timing: Vec::new(),
        checkup: SessionCheckupReport {
            findings: Vec::new(),
        },
    }
}

enum Output {
    Json,
    Table,
}

fn output_format(args: &Args) -> Result<Output, String> {
    match args::one(args, "format")? {
        None | Some("json") => Ok(Output::Json),
        Some("table") => Ok(Output::Table),
        Some(other) => Err(format!("未知格式：{other}（可用：json、table）")),
    }
}

fn table(report: &StatsReport) -> String {
    let usage = &report.usage;
    let mut lines = vec![
        "用量".to_string(),
        format!("total_tokens: {}", usage.total_tokens),
        format!("input_tokens: {}", usage.input_tokens),
        format!("output_tokens: {}", usage.output_tokens),
        format!("cache_read_tokens: {}", usage.cache_read_tokens),
        format!("cache_creation_tokens: {}", usage.cache_creation_tokens),
        format!("reasoning_tokens: {}", usage.reasoning_tokens),
        format!("session_count: {}", usage.session_count),
        format!("cost: {}", fmt_num(usage.cost)),
        format!("缓存省钱: {}", fmt_num(report.cache_savings_usd)),
        "耗时".to_string(),
        "model\tsamples\tttft_p50\tspeed_p50".to_string(),
    ];
    for row in &report.timing {
        lines.push(format!(
            "{}\t{}\t{}\t{}",
            row.model,
            row.ttft_ms.sample_count,
            fmt_num(row.ttft_ms.median),
            fmt_num(row.tokens_per_second.median)
        ));
    }
    lines.push("体检".to_string());
    if report.checkup.findings.is_empty() {
        lines.push("(无)".to_string());
    }
    for finding in &report.checkup.findings {
        lines.push(format!(
            "{}\t{}\t{}\t{}",
            kind_name(finding.kind),
            finding.source,
            finding.session_id,
            finding.summary
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn kind_name(kind: SessionCheckupKind) -> &'static str {
    match kind {
        SessionCheckupKind::ToolLoop => "tool_loop",
        SessionCheckupKind::CacheDrop => "cache_drop",
        SessionCheckupKind::HighReasoningZeroEdit => "high_reasoning_zero_edit",
        SessionCheckupKind::ContextNoise => "context_noise",
        SessionCheckupKind::UnusedInstall => "unused_install",
    }
}

#[cfg(test)]
mod tests {
    use super::kind_name;
    use crate::domain::SessionCheckupKind;

    #[test]
    fn checkup_kind_table_uses_the_serde_name() {
        for kind in [
            SessionCheckupKind::ToolLoop,
            SessionCheckupKind::CacheDrop,
            SessionCheckupKind::HighReasoningZeroEdit,
            SessionCheckupKind::ContextNoise,
            SessionCheckupKind::UnusedInstall,
        ] {
            let json = serde_json::to_value(kind).unwrap();
            assert_eq!(json, kind_name(kind));
        }
    }
}
