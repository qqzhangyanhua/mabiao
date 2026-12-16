use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Months, NaiveDate};
use rusqlite::Connection;

use crate::domain::{AnnualLeader, AnnualPeriod, AnnualProject, ReportRedactedText};
use crate::query::{annual_activity, AnnualActivity};
use crate::report::{
    next_day, period_filter,
    semantic::redact::redact_pair,
    unlabeled_model,
    wrapped::{share_pct, RankedProjects},
};

#[derive(Default)]
struct Model<'a> {
    days: BTreeSet<&'a str>,
    tokens: i64,
}

pub(super) struct Journey {
    pub leaders: Vec<AnnualLeader>,
    pub monthly_models: Vec<Option<ReportRedactedText>>,
    pub projects: Vec<AnnualProject>,
    pub history: Vec<AnnualPeriod>,
}

fn period(year: i32, activity: &AnnualActivity) -> AnnualPeriod {
    let dates: BTreeSet<_> = activity.keys().map(|(date, _, _)| date).collect();
    let active_days = dates.len() as u32;
    let total_tokens = activity.values().sum();
    AnnualPeriod {
        year,
        active_months: dates.iter().map(|d| &d[..7]).collect::<BTreeSet<_>>().len(),
        active_days,
        total_tokens,
        daily_average: (active_days > 0).then(|| total_tokens as f64 / f64::from(active_days)),
    }
}

pub(super) fn build(
    conn: &Connection,
    start: NaiveDate,
    end: NaiveDate,
    ranked: &RankedProjects,
    total: i64,
    precomputed: Option<AnnualActivity>,
) -> Result<Journey, String> {
    let activity = match precomputed {
        Some(activity) => activity,
        None => {
            let filter = period_filter(start, next_day(end, "年周期超出范围")?);
            annual_activity(conn, &filter)?
        }
    };
    let mut history = vec![period(start.year(), &activity)];
    let mut projects = Vec::new();
    for row in ranked.top_projects.iter().take(3) {
        let dates: BTreeSet<_> = activity
            .keys()
            .filter(|(_, _, name)| name == &row.name)
            .map(|(date, _, _)| date)
            .collect();
        let mut monthly_days = vec![0; end.month() as usize];
        for date in dates {
            let day = date.parse::<NaiveDate>().map_err(|e| e.to_string())?;
            monthly_days[day.month0() as usize] += 1;
        }
        projects.push(AnnualProject {
            name: ReportRedactedText {
                baseline: redact_pair(&row.name, &ranked.aliases).baseline,
                privacy: row.alias.clone(),
            },
            monthly_days,
            consecutive_years: 1,
        });
    }

    // 同一日历截止日，缺年时中断连续计数。关联使用规范项目，不跨年匹配匿名代号。
    for offset in 1..=2 {
        let months = Months::new(offset * 12);
        let Some((from, to)) = start
            .checked_sub_months(months)
            .zip(end.checked_sub_months(months))
        else {
            break;
        };
        let prior = annual_activity(conn, &period_filter(from, next_day(to, "年周期超出范围")?))?;
        if prior.is_empty() {
            continue;
        }
        history.push(period(from.year(), &prior));
        let names: BTreeSet<_> = prior.keys().map(|(_, _, name)| name).collect();
        for (project, row) in projects.iter_mut().zip(&ranked.top_projects) {
            if project.consecutive_years == offset && names.contains(&row.name) {
                project.consecutive_years += 1;
            }
        }
    }
    let (leaders, monthly_models) = models(&activity, ranked, total, end)?;
    Ok(Journey {
        leaders,
        monthly_models,
        projects,
        history,
    })
}

fn models(
    activity: &AnnualActivity,
    ranked: &RankedProjects,
    total: i64,
    end: NaiveDate,
) -> Result<(Vec<AnnualLeader>, Vec<Option<ReportRedactedText>>), String> {
    let mut models = BTreeMap::<&str, Model>::new();
    let mut months = vec![BTreeMap::<&str, i64>::new(); end.month() as usize];
    for ((date, name, _), tokens) in activity {
        if unlabeled_model(name.trim()) {
            continue;
        }
        let day = date.parse::<NaiveDate>().map_err(|e| e.to_string())?;
        let model = models.entry(name).or_default();
        model.days.insert(date);
        model.tokens += tokens;
        *months[day.month0() as usize].entry(name).or_default() += tokens;
    }
    let by_days = models.iter().max_by_key(|(_, m)| (m.days.len(), m.tokens));
    let by_tokens = models.iter().max_by_key(|(_, m)| (m.tokens, m.days.len()));
    let mut leaders = Vec::new();
    for (&name, model) in [by_days, by_tokens].into_iter().flatten() {
        let most_days = by_days.is_some_and(|(_, m)| m.days.len() == model.days.len());
        let most_tokens = by_tokens.is_some_and(|(_, m)| m.tokens == model.tokens);
        leaders.push(AnnualLeader {
            model: redact_pair(name, &ranked.aliases),
            active_days: model.days.len(),
            total_tokens: model.tokens,
            share_pct: share_pct(model.tokens, total),
            most_days,
            most_tokens,
        });
        if most_days && most_tokens {
            break;
        }
    }
    let monthly_models = months
        .iter()
        .map(|month| {
            let (&name, &max) = month.iter().max_by_key(|(_, tokens)| *tokens)?;
            (month.values().filter(|&&v| v == max).count() == 1)
                .then(|| redact_pair(name, &ranked.aliases))
        })
        .collect();
    Ok((leaders, monthly_models))
}
