use std::collections::BTreeMap;

use rusqlite::Connection;

use crate::domain::{
    Filter, ModelLatencyAccumulator, NamedAmount, ProjectUsageRow, ReportCostLeader,
    ReportRedactedText, ReportResponseSpeed, ReportUsageMetrics,
};
use crate::query::speed::load_timed_latency_samples;

use super::semantic::redact::redact_pair;
use super::unlabeled_model;

pub(super) fn build(
    conn: &Connection,
    filter: &Filter,
    models: &[NamedAmount],
    projects: &[ProjectUsageRow],
    aliases: &BTreeMap<String, String>,
) -> Result<ReportUsageMetrics, String> {
    let mut model_costs: Vec<_> = models
        .iter()
        .filter_map(|row| Some((&row.name, row.cost.filter(|cost| *cost > 0.0)?)))
        .collect();
    let mut project_costs: Vec<_> = projects
        .iter()
        .filter(|row| aliases.contains_key(&row.project))
        .filter_map(|row| Some((&row.project, row.cost.filter(|cost| *cost > 0.0)?)))
        .collect();
    for rows in [&mut model_costs, &mut project_costs] {
        rows.sort_by(|(a, a_cost), (b, b_cost)| b_cost.total_cmp(a_cost).then_with(|| a.cmp(b)));
    }

    let model_leaders = model_costs
        .iter()
        .take(3)
        .map(|(name, cost)| ReportCostLeader::Model {
            name: redact_pair(if unlabeled_model(name) { "" } else { name }, aliases),
            cost: *cost,
        });
    let project_leaders =
        project_costs
            .iter()
            .take(3)
            .map(|(name, cost)| ReportCostLeader::Project {
                name: ReportRedactedText {
                    baseline: redact_pair(name, aliases).baseline,
                    privacy: aliases[*name].clone(),
                },
                cost: *cost,
            });

    let mut groups = BTreeMap::<_, ModelLatencyAccumulator>::new();
    for sample in load_timed_latency_samples(conn, filter)? {
        if unlabeled_model(&sample.model)
            || (sample.metrics.ttft_ms.is_none() && sample.metrics.tokens_per_second.is_none())
        {
            continue;
        }
        groups
            .entry((sample.source, sample.model))
            .or_default()
            .add(sample.metrics);
    }
    let mut response_speed: Vec<_> = groups
        .into_iter()
        .map(|((source, model), group)| {
            let group = group.finish();
            ReportResponseSpeed {
                source,
                model: redact_pair(&model, aliases),
                ttft_ms: group.ttft_ms,
                tokens_per_second: group.tokens_per_second,
            }
        })
        .collect();
    // 保留覆盖最多的来源 / 模型组合。首字与速度各自保留有效样本数。
    response_speed.sort_by_key(|row| {
        std::cmp::Reverse(
            row.ttft_ms
                .sample_count
                .max(row.tokens_per_second.sample_count),
        )
    });
    response_speed.truncate(4);
    Ok(ReportUsageMetrics {
        cost_leaders: model_leaders.chain(project_leaders).collect(),
        response_speed,
    })
}

#[cfg(test)]
mod tests {
    use chrono::{Local, TimeZone};

    use crate::domain::{PriceTable, ReportCardId, ReportPeriod, ReportPeriodKind, Source};
    use crate::store;
    use crate::test_support::{local_time_iso, rec};

    use super::*;

    #[test]
    fn report_keeps_priced_cost_and_source_specific_timing_samples() {
        let conn = store::open_memory().unwrap();
        let date = "2026-08-12".parse().unwrap();
        let at = local_time_iso(date, 10, 0, 0);
        let mut claude = rec(
            &at,
            Source::Claude,
            "model-a",
            "",
            "/private/atlas",
            "a",
            1_000,
        );
        claude.native_cost = Some(4.0);
        claude.ttft_ms = Some(100);
        claude.cache_read_tokens = 250;
        let mut codex = rec(
            &at,
            Source::Codex,
            "model-a",
            "",
            "/private/atlas",
            "b",
            100,
        );
        codex.input_tokens = 0;
        codex.output_tokens = 100;
        codex.decode_ms = Some(2_000);
        let unpriced = rec(
            &at,
            Source::Claude,
            "unknown",
            "",
            "/private/other",
            "c",
            100,
        );
        store::insert_records(&conn, &[claude, codex, unpriced]).unwrap();

        let report = crate::report::build(
            &conn,
            &PriceTable::default(),
            ReportPeriod {
                kind: ReportPeriodKind::Month,
                offset: 0,
                include_current: true,
                from: None,
                to: None,
            },
            Local.with_ymd_and_hms(2026, 8, 15, 12, 0, 0).unwrap(),
        )
        .unwrap();
        assert_eq!(report.totals.cost, Some(4.0));
        assert_eq!(report.totals.cost_sources.unpriced_records, 2);
        assert_eq!(report.totals.cache_read_tokens, 250);
        for id in [ReportCardId::CostCache, ReportCardId::ResponseSpeed] {
            assert!(report
                .wrapped
                .cards_manifest
                .iter()
                .any(|card| card.id == id && card.enabled));
        }
        let metrics = report.wrapped.metrics.unwrap();
        assert!(matches!(
            &metrics.cost_leaders[1],
            ReportCostLeader::Project { name, cost }
                if name.privacy == "Project-01" && *cost == 4.0
        ));
        assert_eq!(metrics.response_speed.len(), 2);
        let claude = &metrics.response_speed[0];
        assert_eq!(claude.source, "claude");
        assert_eq!(claude.ttft_ms.median, Some(100.0));
        assert_eq!(claude.tokens_per_second.sample_count, 0);
        let codex = &metrics.response_speed[1];
        assert_eq!(codex.source, "codex");
        assert_eq!(codex.ttft_ms.sample_count, 0);
        assert_eq!(codex.tokens_per_second.sample_count, 1);
    }
}
