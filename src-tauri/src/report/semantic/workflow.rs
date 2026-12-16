use std::collections::BTreeMap;

use chrono::{Duration, NaiveDate};

use crate::behavior_health::classify_tool_category;
use crate::domain::{BehaviorToolCategory, ReportToolSkillUsage, ReportUsageChange};

use super::redact::redact_tool_name;

#[derive(Default)]
pub(super) struct Workflow {
    days: BTreeMap<String, WorkflowDay>,
}

#[derive(Default)]
struct WorkflowDay {
    sessions: u32,
    tools: BTreeMap<BehaviorToolCategory, u64>,
    skills: BTreeMap<String, u64>,
}

impl Workflow {
    pub(super) fn ingest(
        &mut self,
        date: &str,
        tools: &[(String, u32)],
        skills: Vec<(String, u32)>,
    ) {
        let day = self.days.entry(date.to_string()).or_default();
        day.sessions += 1;
        for (tool, count) in tools {
            *day.tools.entry(classify_tool_category(tool)).or_default() += u64::from(*count);
        }
        for (name, count) in skills {
            *day.skills.entry(name).or_default() += u64::from(count);
        }
    }

    pub(super) fn finish(
        self,
        start_date: &str,
        end_date: &str,
        aliases: &BTreeMap<String, String>,
    ) -> Option<ReportToolSkillUsage> {
        let start = start_date.parse::<NaiveDate>().ok()?;
        let end = end_date.parse::<NaiveDate>().ok()?;
        let split_date = (start + Duration::days((end - start).num_days() / 2)).to_string();
        let mut sessions = [0; 2];
        let mut tools = BTreeMap::<_, [u64; 2]>::new();
        let mut skills = BTreeMap::<_, [u64; 2]>::new();
        for (date, day) in self
            .days
            .range(start_date.to_string()..=end_date.to_string())
        {
            let bucket = usize::from(date > &split_date);
            sessions[bucket] += day.sessions;
            for (key, count) in &day.tools {
                tools.entry(*key).or_default()[bucket] += count;
            }
            for (key, count) in &day.skills {
                skills.entry(key.as_str()).or_default()[bucket] += count;
            }
        }
        if tools.is_empty() && skills.is_empty() {
            return None;
        }
        Some(ReportToolSkillUsage {
            split_date,
            sessions,
            tools: ranked(tools, 5),
            skills: ranked(skills, 5)
                .into_iter()
                .map(|row| ReportUsageChange {
                    item: redact_tool_name(row.item, aliases),
                    calls: row.calls,
                })
                .collect(),
        })
    }
}

fn ranked<T: Ord>(rows: BTreeMap<T, [u64; 2]>, limit: usize) -> Vec<ReportUsageChange<T>> {
    let mut rows: Vec<_> = rows
        .into_iter()
        .map(|(item, calls)| ReportUsageChange { item, calls })
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.calls.iter().sum::<u64>()));
    rows.truncate(limit);
    rows
}
