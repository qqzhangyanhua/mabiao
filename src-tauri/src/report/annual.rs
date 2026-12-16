mod journey;

use chrono::{Datelike, Months, NaiveDate};
use rusqlite::Connection;

use crate::domain::{
    AnnualHighlight, AnnualMarathon, MarathonSessionQuerySummary, OverviewDto, PriceTable,
    ReportAnnualComparison, ReportAnnualMetric, ReportAnnualQuarter, ReportAnnualReview,
    ReportRedactedText, ReportRhythm,
};
use crate::query;

use super::semantic::redact::redact_pair;
use super::wrapped::{is_placeholder_project, project_alias_for};
use super::{next_day, period_filter};

#[allow(clippy::too_many_arguments)]
pub(super) fn build(
    conn: &Connection,
    prices: &PriceTable,
    start: NaiveDate,
    end: NaiveDate,
    totals: &OverviewDto,
    rhythm: &ReportRhythm,
    ranked: &super::wrapped::RankedProjects,
    annual_activity: Option<query::AnnualActivity>,
    precomputed_marathon: Option<MarathonSessionQuerySummary>,
) -> Result<ReportAnnualReview, String> {
    let elapsed_quarters = (end.month0() / 3 + 1) as usize;
    let quarters = rhythm
        .months
        .chunks(3)
        .take(elapsed_quarters)
        .zip(1..=4)
        .map(|(months, quarter)| ReportAnnualQuarter {
            quarter,
            total_tokens: months.iter().map(|month| month.total_tokens).sum(),
            active_days: months.iter().map(|month| month.active_days).sum(),
        })
        .collect();
    let comparison = compare(conn, prices, start, end, totals, rhythm.active_days)?;
    let journey = journey::build(
        conn,
        start,
        end,
        ranked,
        totals.total_tokens,
        annual_activity,
    )?;
    let max_days = rhythm
        .months
        .iter()
        .map(|m| m.active_days)
        .max()
        .unwrap_or(0);
    let mut winners = rhythm
        .months
        .iter()
        .enumerate()
        .filter(|(_, m)| m.active_days == max_days);
    let quiz_month = winners.next().and_then(|(index, _)| {
        (winners.next().is_none()
            && rhythm.months.iter().filter(|m| m.active_days > 0).count() >= 2)
            .then_some(index as u32 + 1)
    });
    let marathon = build_marathon(precomputed_marathon, ranked);
    let sparse_comparison = comparison.as_ref().is_some_and(|c| {
        c.active_days.previous <= 1
            || journey
                .history
                .iter()
                .filter(|p| p.year >= start.year() - 1)
                .any(|p| p.active_days <= 1 || (elapsed_quarters > 1 && p.active_months <= 1))
    });
    Ok(ReportAnnualReview {
        sparse_comparison,
        history: journey.history,
        leaders: journey.leaders,
        projects: journey.projects,
        monthly_models: journey.monthly_models,
        highlights: highlights(rhythm),
        marathon,
        quiz_month,
        quarters,
        comparison,
    })
}

fn build_marathon(
    raw: Option<MarathonSessionQuerySummary>,
    ranked: &super::wrapped::RankedProjects,
) -> Option<AnnualMarathon> {
    let summary = raw?;
    let trimmed = summary.project.trim();
    let project = if trimmed.is_empty() || is_placeholder_project(trimmed) {
        None
    } else {
        let alias =
            project_alias_for(trimmed, &ranked.aliases).unwrap_or_else(|| "Project-01".to_string());
        Some(ReportRedactedText {
            baseline: redact_pair(trimmed, &ranked.aliases).baseline,
            privacy: alias,
        })
    };
    Some(AnnualMarathon {
        date: summary.local_date,
        source: summary.source,
        turn_count: summary.turn_count,
        total_tokens: summary.total_tokens,
        duration_minutes: summary.duration_minutes,
        project,
    })
}

fn highlights(rhythm: &ReportRhythm) -> Vec<AnnualHighlight> {
    let active: Vec<_> = rhythm.days.iter().filter(|d| d.total_tokens > 0).collect();
    let target_milestone = if active.len() >= 100 {
        Some((99usize, 100u32))
    } else if active.len() >= 50 {
        Some((49usize, 50u32))
    } else {
        None
    };
    let max_sessions = active.iter().map(|d| d.session_count).max().unwrap_or(0);
    let mut peaks = active.iter().filter(|d| d.session_count == max_sessions);
    let peak = peaks.next().filter(|_| max_sessions > 1);
    let tied = peaks.next().is_some();
    let streak = rhythm.longest_streak.as_ref().filter(|s| s.days > 1);
    active
        .iter()
        .enumerate()
        .filter_map(|(index, day)| {
            let milestone = target_milestone
                .and_then(|(target_idx, label)| (index == target_idx).then_some(label));
            let sessions = peak.filter(|p| p.date == day.date).map(|p| p.session_count);
            let streak = streak.filter(|s| s.end_date == day.date).map(|s| s.days);
            (milestone.is_some() || sessions.is_some() || streak.is_some()).then(|| {
                AnnualHighlight {
                    date: day.date.clone(),
                    milestone,
                    sessions,
                    streak,
                    tied: sessions.is_some() && tied,
                }
            })
        })
        .collect()
}

fn compare(
    conn: &Connection,
    prices: &PriceTable,
    start: NaiveDate,
    end: NaiveDate,
    totals: &OverviewDto,
    active_days: u32,
) -> Result<Option<ReportAnnualComparison>, String> {
    let year = Months::new(12);
    let Some((start, end)) = start
        .checked_sub_months(year)
        .zip(end.checked_sub_months(year))
    else {
        return Ok(None);
    };
    let filter = period_filter(start, next_day(end, "年周期超出范围")?);
    let mut lookup = query::stream::FastPriceLookup::new(prices);
    let previous = query::stream::stream_overview(conn, &filter, &mut lookup)?;
    if previous.session_count == 0 {
        return Ok(None);
    }
    let previous_active_days = query::local_day_activity(conn, &filter)?
        .iter()
        .filter(|day| day.total_tokens > 0)
        .count() as i64;

    Ok(Some(ReportAnnualComparison {
        start_date: start.to_string(),
        end_date: end.to_string(),
        total_tokens: compare_metric(totals.total_tokens, previous.total_tokens),
        output_tokens: compare_metric(totals.output_tokens, previous.output_tokens),
        sessions: compare_metric(totals.session_count, previous.session_count),
        active_days: compare_metric(i64::from(active_days), previous_active_days),
    }))
}

fn compare_metric(current: i64, previous: i64) -> ReportAnnualMetric {
    ReportAnnualMetric {
        current,
        previous,
        change_ratio: (previous > 0).then(|| current as f64 / previous as f64 - 1.0),
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Local};

    use crate::domain::{PriceTable, ReportCardId, ReportPeriod, ReportPeriodKind, Source};
    use crate::store;
    use crate::test_support::{local_time_iso, rec};

    use super::*;

    fn date(value: &str) -> NaiveDate {
        value.parse().unwrap()
    }

    fn local_noon(value: &str) -> DateTime<Local> {
        date(value)
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_local_timezone(Local)
            .single()
            .unwrap()
    }

    #[test]
    fn annual_journey_deduplicates_days_and_preserves_gaps() {
        let conn = store::open_memory().unwrap();
        for (i, (day, source, model, tokens)) in [
            ("2022-01-01", Source::Claude, "a", 50),
            ("2024-01-01", Source::Claude, "a", 10),
            ("2024-01-01", Source::Codex, "a", 20),
            ("2024-01-02", Source::Codex, "a", 10),
            ("2024-02-02", Source::Codex, "b", 100),
        ]
        .into_iter()
        .enumerate()
        {
            let record = rec(
                &local_time_iso(date(day), 12, 0, 0),
                source,
                model,
                "",
                "/work/alpha",
                &i.to_string(),
                tokens,
            );
            store::insert_records(&conn, &[record]).unwrap();
        }
        let year = ReportPeriod {
            kind: ReportPeriodKind::Year,
            offset: 0,
            include_current: true,
            from: None,
            to: None,
        };
        let dto = crate::report::build(
            &conn,
            &PriceTable::default(),
            year,
            local_noon("2024-03-01"),
        )
        .unwrap();
        let review = dto.wrapped.annual_review.unwrap();
        assert_eq!(review.history.len(), 2);
        assert_eq!(review.history[0].active_months, 2);
        assert_eq!(review.leaders[0].active_days, 2);
        assert_eq!(review.leaders[1].total_tokens, 100);
        assert_eq!(review.leaders[1].share_pct, 71);
        assert_eq!(review.highlights[0].sessions, Some(2));
        assert_eq!(review.highlights[1].streak, Some(2));
        assert_eq!(review.quiz_month, Some(1));
        assert_eq!(review.projects[0].monthly_days, [2, 1, 0]);
        assert_eq!(review.projects[0].consecutive_years, 1);
        assert_eq!(review.projects[0].name.privacy, "Project-01");
        assert!(review.monthly_models[2].is_none());
        assert!(review.comparison.is_none());
    }

    #[test]
    fn report_annual_uses_local_quarters_and_same_calendar_cutoff() {
        let conn = store::open_memory().unwrap();
        for (day, session, total, output) in [
            ("2023-02-28", "prior", 200, 0),
            ("2023-03-01", "after-cutoff", 400, 10),
            ("2024-02-28", "current", 100, 20),
            ("2024-02-29", "current", 200, 30),
            ("2024-09-01", "later-quarter", 500, 40),
        ] {
            let mut record = rec(
                &local_time_iso(date(day), 0, 1, 0),
                Source::Claude,
                "sonnet",
                "anthropic",
                "/proj/annual",
                session,
                total,
            );
            record.input_tokens -= output;
            record.output_tokens = output;
            store::insert_records(&conn, &[record]).unwrap();
        }

        let year = ReportPeriod {
            kind: ReportPeriodKind::Year,
            offset: 0,
            include_current: true,
            from: None,
            to: None,
        };
        let prices = PriceTable::default();
        let leap_day =
            crate::report::build(&conn, &prices, year.clone(), local_noon("2024-02-29")).unwrap();
        assert!(leap_day
            .wrapped
            .cards_manifest
            .iter()
            .any(|item| { item.id == ReportCardId::AnnualReview && item.enabled }));
        let review = leap_day.wrapped.annual_review.unwrap();
        assert_eq!(
            review.quarters,
            vec![ReportAnnualQuarter {
                quarter: 1,
                total_tokens: 300,
                active_days: 2,
            }]
        );
        let comparison = review.comparison.unwrap();
        assert_eq!(comparison.start_date, "2023-01-01");
        assert_eq!(comparison.end_date, "2023-02-28");
        assert_eq!(comparison.total_tokens.previous, 200);
        assert_eq!(comparison.total_tokens.change_ratio, Some(0.5));
        assert_eq!(comparison.output_tokens.current, 50);
        assert_eq!(comparison.output_tokens.change_ratio, None);
        assert_eq!(comparison.sessions.current, 1);
        assert_eq!(comparison.sessions.change_ratio, Some(0.0));
        assert_eq!(comparison.active_days.change_ratio, Some(1.0));

        let historical = ReportPeriod {
            include_current: false,
            ..year.clone()
        };
        let completed =
            crate::report::build(&conn, &prices, historical.clone(), local_noon("2025-01-01"))
                .unwrap();
        let review = completed.wrapped.annual_review.unwrap();
        assert_eq!(
            review
                .quarters
                .iter()
                .map(|q| q.total_tokens)
                .collect::<Vec<_>>(),
            [300, 0, 500, 0]
        );
        assert_eq!(review.comparison.unwrap().total_tokens.previous, 600);

        let first_year =
            crate::report::build(&conn, &prices, historical, local_noon("2024-01-01")).unwrap();
        assert!(first_year
            .wrapped
            .annual_review
            .unwrap()
            .comparison
            .is_none());

        let month = ReportPeriod {
            kind: ReportPeriodKind::Month,
            ..year
        };
        let month = crate::report::build(&conn, &prices, month, local_noon("2024-02-29")).unwrap();
        assert!(month.wrapped.annual_review.is_none());
    }
}
