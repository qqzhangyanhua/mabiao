//! 报告 Wrapped 消耗记录底座：规范项目排行与匿名代号、规则基础编程人格与初始卡片清单。
//! 本模块仅产出枚举 ID、数值与规范路径，不含自然语言文案（ADR 0015 / 0039）。

use std::collections::BTreeMap;

use crate::domain::{
    cache_hit_rate, OverviewDto, ProjectUsageRow, ReportCardId, ReportCardManifestItem,
    ReportChronotypeId, ReportCircadian, ReportDayPoint, ReportLateNight, ReportPersona,
    ReportPersonaId, ReportPersonaTrait, ReportProjectRank, ReportRhythm, ReportShareSlice,
    ReportWrappedDto,
};

const TOP_PROJECTS_LIMIT: usize = 5;

const GENERIC_PLACEHOLDER_EXACT: &[&str] = &[
    "",
    "~",
    ".",
    "..",
    "（未标注）",
    "未标注",
    "unknown",
    "none",
    "null",
    "n/a",
    "default",
    "untitled",
];

const GENERIC_PLACEHOLDER_BASENAMES: &[&str] = &[
    "tmp",
    "temp",
    "var",
    "private",
    "desktop",
    "documents",
    "downloads",
    "home",
    "users",
    "user",
    "root",
    "workspace",
    "workspaces",
    "projects",
    "project",
    "repos",
    "repo",
    "code",
    "dev",
    "src",
    "work",
    "sandbox",
    "scratch",
    "test",
    "tests",
    "demo",
    "playground",
    "new folder",
    "untitled folder",
];

pub(in crate::report) struct RankedProjects {
    pub top_projects: Vec<ReportProjectRank>,
    pub valid_project_count: u32,
    pub aliases: BTreeMap<String, String>,
}

/// 过滤空名称与通用占位目录名，为周期内所有有效规范项目分配确定性 `Project-01`… 代号。
pub(in crate::report) fn rank_projects(
    rows: &[ProjectUsageRow],
    period_total_tokens: i64,
) -> RankedProjects {
    let mut valid: Vec<&ProjectUsageRow> = rows
        .iter()
        .filter(|row| row.total_tokens > 0 && !is_placeholder_project(&row.project))
        .collect();
    valid.sort_by(|a, b| {
        b.total_tokens
            .cmp(&a.total_tokens)
            .then_with(|| b.session_count.cmp(&a.session_count))
            .then_with(|| a.project.cmp(&b.project))
    });

    let mut aliases = BTreeMap::new();
    let mut top_projects = Vec::with_capacity(valid.len().min(TOP_PROJECTS_LIMIT));
    for (index, row) in valid.iter().enumerate() {
        let alias = format_project_alias(index + 1);
        aliases.insert(row.project.clone(), alias.clone());
        if index < TOP_PROJECTS_LIMIT {
            top_projects.push(ReportProjectRank {
                name: row.project.clone(),
                alias,
                total_tokens: row.total_tokens,
                session_count: row.session_count,
                share_pct: share_pct(row.total_tokens, period_total_tokens),
                cost: row.cost.filter(|amount| *amount > 0.0),
            });
        }
    }

    RankedProjects {
        top_projects,
        valid_project_count: u32::try_from(valid.len()).unwrap_or(u32::MAX),
        aliases,
    }
}

pub(in crate::report) fn format_project_alias(one_based_rank: usize) -> String {
    format!("Project-{one_based_rank:02}")
}

/// 为经典海报 `TopSession` 与深夜卡查找周期内确定性项目匿名代号。
/// 若项目为空返回 `None`；若命中有序规范项目表则复用同编号；否则分配紧随其后的确定性代号，确保隐私模式零泄漏。
pub(super) fn project_alias_for(
    raw_project: &str,
    aliases: &BTreeMap<String, String>,
) -> Option<String> {
    let trimmed = raw_project.trim();
    if trimmed.is_empty() {
        return None;
    }
    let canonical = crate::canonical_project::canonical_project(trimmed);
    if let Some(alias) = aliases.get(&canonical) {
        return Some(alias.clone());
    }
    if let Some(alias) = aliases.get(trimmed) {
        return Some(alias.clone());
    }
    Some(format_project_alias(aliases.len() + 1))
}

pub(in crate::report) fn is_placeholder_project(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lowered = trimmed.to_ascii_lowercase();
    if GENERIC_PLACEHOLDER_EXACT.contains(&lowered.as_str()) {
        return true;
    }
    let stripped = trimmed.trim_end_matches(['/', '\\']);
    if stripped.is_empty() {
        return true;
    }
    // 裸盘符如 `C:`
    if stripped.len() == 2
        && stripped.as_bytes()[0].is_ascii_alphabetic()
        && stripped.ends_with(':')
    {
        return true;
    }
    let segments: Vec<&str> = stripped
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .collect();
    if segments.is_empty() {
        return true;
    }
    if is_home_root_segments(&segments) {
        return true;
    }
    let basename = segments[segments.len() - 1].trim().to_ascii_lowercase();
    GENERIC_PLACEHOLDER_BASENAMES.contains(&basename.as_str())
}

fn is_home_root_segments(segments: &[&str]) -> bool {
    match segments {
        [only] => only.eq_ignore_ascii_case("root"),
        [parent, _user] => {
            parent.eq_ignore_ascii_case("users") || parent.eq_ignore_ascii_case("home")
        }
        [drive, parent, _user] => {
            drive.len() == 2
                && drive.as_bytes()[0].is_ascii_alphabetic()
                && drive.ends_with(':')
                && parent.eq_ignore_ascii_case("users")
        }
        _ => false,
    }
}

pub(in crate::report) fn share_pct(part: i64, total: i64) -> i64 {
    if part <= 0 || total <= 0 {
        return 0;
    }
    if part >= total {
        return 100;
    }
    let rounded = ((part as f64) * 100.0 / (total as f64)).round() as i64;
    rounded.clamp(1, 99)
}

pub(super) struct WrappedInput<'a> {
    pub has_data: bool,
    pub totals: &'a OverviewDto,
    pub days: &'a [ReportDayPoint],
    pub sources: &'a [ReportShareSlice],
    pub night_pct: i64,
    pub peak_start_hour: u8,
    pub peak_end_hour: u8,
    pub ranked_projects: &'a RankedProjects,
    pub rhythm: Option<ReportRhythm>,
    pub circadian: Option<ReportCircadian>,
    pub late_night: Option<ReportLateNight>,
}

pub(super) fn build_wrapped(input: WrappedInput<'_>) -> ReportWrappedDto {
    let has_late_night = input.has_data && input.late_night.is_some();
    let cards_manifest = vec![
        ReportCardManifestItem {
            id: ReportCardId::Cover,
            enabled: input.has_data,
        },
        ReportCardManifestItem {
            id: ReportCardId::Overview,
            enabled: input.has_data,
        },
        ReportCardManifestItem {
            id: ReportCardId::Rhythm,
            enabled: input.has_data,
        },
        ReportCardManifestItem {
            id: ReportCardId::Circadian,
            enabled: input.has_data,
        },
        ReportCardManifestItem {
            id: ReportCardId::LateNight,
            enabled: has_late_night,
        },
        ReportCardManifestItem {
            id: ReportCardId::Persona,
            enabled: input.has_data,
        },
    ];
    if !input.has_data {
        return ReportWrappedDto {
            top_projects: Vec::new(),
            rhythm: None,
            circadian: None,
            late_night: None,
            persona: None,
            cards_manifest,
        };
    }

    let persona = build_persona(&input);
    ReportWrappedDto {
        top_projects: input.ranked_projects.top_projects.clone(),
        rhythm: input.rhythm,
        circadian: input.circadian,
        late_night: input.late_night,
        persona: Some(persona),
        cards_manifest,
    }
}

struct PersonaMetrics<'a> {
    active_days: u32,
    total_days: u32,
    active_days_pct: i64,
    longest_streak_days: u32,
    chronotype: ReportChronotypeId,
    avg_tokens_per_session: i64,
    cache_hit_pct: Option<i64>,
    reasoning_pct: i64,
    total_tokens: i64,
    session_count: i64,
    night_pct: i64,
    peak_start_hour: u8,
    peak_end_hour: u8,
    source_count: u32,
    top_source: Option<&'a ReportShareSlice>,
    top_source_pct: i64,
    project_count: u32,
    top_project_pct: i64,
}

fn build_persona(input: &WrappedInput<'_>) -> ReportPersona {
    let total_days = input
        .rhythm
        .as_ref()
        .map(|r| r.total_days)
        .unwrap_or_else(|| u32::try_from(input.days.len()).unwrap_or(u32::MAX));
    let active_days = input
        .rhythm
        .as_ref()
        .map(|r| r.active_days)
        .unwrap_or_else(|| {
            u32::try_from(
                input
                    .days
                    .iter()
                    .filter(|point| point.total_tokens > 0)
                    .count(),
            )
            .unwrap_or(u32::MAX)
        });
    let longest_streak_days = input
        .rhythm
        .as_ref()
        .and_then(|r| r.longest_streak.as_ref())
        .map(|s| s.days)
        .unwrap_or(0);
    let chronotype = input
        .circadian
        .as_ref()
        .map(|c| c.chronotype)
        .unwrap_or(ReportChronotypeId::DaylightBuilder);
    let active_days_pct = if total_days == 0 {
        0
    } else {
        ((f64::from(active_days) * 100.0) / f64::from(total_days)).round() as i64
    };
    let avg_tokens_per_session = if input.totals.session_count <= 0 {
        0
    } else {
        input.totals.total_tokens / input.totals.session_count
    };
    let cache_hit_pct = cache_hit_rate(
        input.totals.cache_read_tokens,
        input.totals.cache_creation_tokens,
        input.totals.input_tokens,
    )
    .map(|ratio| (ratio * 100.0).round().clamp(0.0, 100.0) as i64);
    let top_source = input.sources.first();
    let metrics = PersonaMetrics {
        active_days,
        total_days,
        active_days_pct,
        longest_streak_days,
        chronotype,
        avg_tokens_per_session,
        cache_hit_pct,
        reasoning_pct: share_pct(input.totals.reasoning_tokens, input.totals.total_tokens),
        total_tokens: input.totals.total_tokens,
        session_count: input.totals.session_count,
        night_pct: input.night_pct,
        peak_start_hour: input.peak_start_hour,
        peak_end_hour: input.peak_end_hour,
        source_count: u32::try_from(input.sources.len()).unwrap_or(u32::MAX),
        top_source,
        top_source_pct: top_source.map(|s| s.pct).unwrap_or(0),
        project_count: input.ranked_projects.valid_project_count,
        top_project_pct: input
            .ranked_projects
            .top_projects
            .first()
            .map(|p| p.share_pct)
            .unwrap_or(0),
    };

    let id = classify_persona(&metrics);
    let traits = pick_persona_traits(id, &metrics);

    ReportPersona {
        id,
        traits,
        active_days: metrics.active_days,
        total_days: metrics.total_days,
        longest_streak_days: metrics.longest_streak_days,
        chronotype: metrics.chronotype,
        avg_tokens_per_session: metrics.avg_tokens_per_session,
        cache_hit_pct: metrics.cache_hit_pct,
        source_count: metrics.source_count,
        project_count: metrics.project_count,
        night_pct: metrics.night_pct,
    }
}

fn classify_persona(m: &PersonaMetrics<'_>) -> ReportPersonaId {
    if m.night_pct >= 25 {
        return ReportPersonaId::NightArchitect;
    }
    if m.source_count >= 3 && m.top_source_pct <= 65 {
        return ReportPersonaId::PolyglotOrchestrator;
    }
    if m.avg_tokens_per_session >= 500_000 || m.reasoning_pct >= 15 {
        return ReportPersonaId::DeepDiver;
    }
    if m.cache_hit_pct.is_some_and(|pct| pct >= 75) && m.total_tokens >= 100_000 {
        return ReportPersonaId::CacheAlchemist;
    }
    if m.active_days_pct >= 70 && m.session_count >= 5 {
        return ReportPersonaId::SprintBuilder;
    }
    ReportPersonaId::FocusedCraftsman
}

fn pick_persona_traits(
    persona: ReportPersonaId,
    m: &PersonaMetrics<'_>,
) -> Vec<ReportPersonaTrait> {
    let mut traits: Vec<ReportPersonaTrait> = Vec::with_capacity(3);
    let mut push_unique = |candidate: ReportPersonaTrait| {
        if traits.len() < 3
            && !traits
                .iter()
                .any(|item| std::mem::discriminant(item) == std::mem::discriminant(&candidate))
        {
            traits.push(candidate);
        }
    };

    // 首条特质与人格主因强关联
    match persona {
        ReportPersonaId::NightArchitect => {
            push_unique(ReportPersonaTrait::NightOwlRatio {
                night_pct: m.night_pct,
            });
        }
        ReportPersonaId::PolyglotOrchestrator => {
            if let Some(top) = m.top_source {
                push_unique(ReportPersonaTrait::SourceDiversity {
                    source_count: m.source_count,
                    top_source: top.name.clone(),
                    top_source_pct: top.pct,
                });
            }
        }
        ReportPersonaId::DeepDiver => {
            push_unique(ReportPersonaTrait::SessionDepth {
                avg_tokens: m.avg_tokens_per_session,
                session_count: m.session_count,
            });
        }
        ReportPersonaId::CacheAlchemist => {
            if let Some(pct) = m.cache_hit_pct {
                push_unique(ReportPersonaTrait::CacheEfficiency { cache_hit_pct: pct });
            }
        }
        ReportPersonaId::SprintBuilder => {
            push_unique(ReportPersonaTrait::ActiveCadence {
                active_days: m.active_days,
                total_days: m.total_days,
            });
        }
        ReportPersonaId::FocusedCraftsman => {
            if let Some(top) = m.top_source {
                if m.source_count == 1 || top.pct >= 80 {
                    push_unique(ReportPersonaTrait::SingleSourceLoyalty {
                        source: top.name.clone(),
                        pct: top.pct,
                    });
                }
            }
        }
    }

    // 按信号强度补足到 3 条不重复实证特质
    if m.night_pct >= 15 {
        push_unique(ReportPersonaTrait::NightOwlRatio {
            night_pct: m.night_pct,
        });
    }
    if m.longest_streak_days >= 3 {
        push_unique(ReportPersonaTrait::LongestStreak {
            days: m.longest_streak_days,
        });
    }
    if let Some(pct) = m.cache_hit_pct.filter(|pct| *pct >= 50) {
        push_unique(ReportPersonaTrait::CacheEfficiency { cache_hit_pct: pct });
    }
    if m.source_count >= 2 {
        if let Some(top) = m.top_source {
            push_unique(ReportPersonaTrait::SourceDiversity {
                source_count: m.source_count,
                top_source: top.name.clone(),
                top_source_pct: top.pct,
            });
        }
    } else if let Some(top) = m.top_source {
        push_unique(ReportPersonaTrait::SingleSourceLoyalty {
            source: top.name.clone(),
            pct: top.pct,
        });
    }
    if m.project_count >= 1 && m.top_project_pct > 0 {
        push_unique(ReportPersonaTrait::ProjectFocus {
            project_count: m.project_count,
            top_project_pct: m.top_project_pct,
        });
    }
    push_unique(ReportPersonaTrait::Chronotype {
        chronotype: m.chronotype,
    });
    push_unique(ReportPersonaTrait::PeakFocusWindow {
        start_hour: m.peak_start_hour,
        end_hour: m.peak_end_hour,
    });
    push_unique(ReportPersonaTrait::ActiveCadence {
        active_days: m.active_days,
        total_days: m.total_days,
    });
    push_unique(ReportPersonaTrait::SessionDepth {
        avg_tokens: m.avg_tokens_per_session,
        session_count: m.session_count,
    });

    traits
}
