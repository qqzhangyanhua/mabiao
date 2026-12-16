//! 报告 Wrapped 消耗记录底座：规范项目排行与匿名代号、规则基础编程人格与初始卡片清单。
//! 本模块仅产出枚举 ID、数值与规范路径，不含自然语言文案（ADR 0015 / 0039）。

use std::collections::BTreeMap;

use crate::domain::{
    cache_hit_rate, NamedAmount, OverviewDto, ProjectUsageRow, ReportAnnualReview, ReportCardId,
    ReportCardManifestItem, ReportChronotypeId, ReportCircadian, ReportDayPoint, ReportLateNight,
    ReportPersona, ReportPersonaId, ReportPersonaSpectrum, ReportPersonaTrait, ReportProjectRank,
    ReportRedactedText, ReportRhythm, ReportShareSlice, ReportUsageMetrics, ReportWrappedDto,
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
    pub model_rows: &'a [NamedAmount],
    pub night_pct: i64,
    pub peak_start_hour: u8,
    pub peak_end_hour: u8,
    pub ranked_projects: &'a RankedProjects,
    pub rhythm: Option<ReportRhythm>,
    pub annual_review: Option<ReportAnnualReview>,
    pub metrics: Option<ReportUsageMetrics>,
    pub circadian: Option<ReportCircadian>,
    pub late_night: Option<ReportLateNight>,
}

pub(super) fn build_wrapped(input: WrappedInput<'_>) -> ReportWrappedDto {
    let cards_manifest = [
        (ReportCardId::Cover, input.has_data),
        (ReportCardId::Overview, input.has_data),
        (ReportCardId::CostCache, input.metrics.is_some()),
        (
            ReportCardId::ResponseSpeed,
            input
                .metrics
                .as_ref()
                .is_some_and(|m| !m.response_speed.is_empty()),
        ),
        (ReportCardId::Rhythm, input.has_data),
        (ReportCardId::AnnualReview, input.annual_review.is_some()),
        (
            ReportCardId::AnnualMoments,
            input
                .annual_review
                .as_ref()
                .is_some_and(|a| !a.highlights.is_empty() || a.marathon.is_some()),
        ),
        (
            ReportCardId::AnnualJourney,
            input
                .annual_review
                .as_ref()
                .is_some_and(|a| !a.leaders.is_empty() || !a.projects.is_empty()),
        ),
        (ReportCardId::Circadian, input.has_data),
        (ReportCardId::LateNight, input.late_night.is_some()),
        (ReportCardId::Persona, input.has_data),
    ]
    .into_iter()
    .map(|(id, enabled)| ReportCardManifestItem { id, enabled })
    .collect();
    let persona = input.has_data.then(|| build_persona(&input));
    let models = super::top_models(input.model_rows)
        .into_iter()
        .map(|name| {
            super::semantic::redact::redact_pair(name.trim(), &input.ranked_projects.aliases)
        })
        .collect();
    ReportWrappedDto {
        top_projects: input.ranked_projects.top_projects.clone(),
        models,
        rhythm: input.rhythm,
        annual_review: input.annual_review,
        metrics: input.metrics,
        circadian: input.circadian,
        late_night: input.late_night,
        persona,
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
    model_count: u32,
    top_model_pct: i64,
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
    let named_models: Vec<&NamedAmount> = input
        .model_rows
        .iter()
        .filter(|row| row.total_tokens > 0 && !super::unlabeled_model(row.name.trim()))
        .collect();
    let model_count = u32::try_from(named_models.len()).unwrap_or(u32::MAX);
    let top_model_raw = named_models.first().copied();
    let top_model_pct = top_model_raw
        .map(|row| share_pct(row.total_tokens, input.totals.total_tokens))
        .unwrap_or(0);
    let top_model = top_model_raw.map(|row| {
        super::semantic::redact::redact_pair(row.name.trim(), &input.ranked_projects.aliases)
    });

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
        model_count,
        top_model_pct,
        project_count: input.ranked_projects.valid_project_count,
        top_project_pct: input
            .ranked_projects
            .top_projects
            .first()
            .map(|p| p.share_pct)
            .unwrap_or(0),
    };

    let spectrum = compute_persona_spectrum(&metrics);
    let (id, secondary_id) = classify_persona_with_secondary(&metrics, &spectrum);
    let traits = pick_persona_traits(id, &metrics, top_model.as_ref());

    ReportPersona {
        id,
        secondary_id,
        traits,
        active_days: metrics.active_days,
        total_days: metrics.total_days,
        longest_streak_days: metrics.longest_streak_days,
        chronotype: metrics.chronotype,
        avg_tokens_per_session: metrics.avg_tokens_per_session,
        cache_hit_pct: metrics.cache_hit_pct,
        source_count: metrics.source_count,
        model_count: metrics.model_count,
        top_source: top_source.map(|s| s.name.clone()),
        top_model,
        project_count: metrics.project_count,
        night_pct: metrics.night_pct,
        spectrum,
    }
}

fn compute_persona_spectrum(m: &PersonaMetrics<'_>) -> ReportPersonaSpectrum {
    let source_pts = i64::from(m.source_count.saturating_sub(1) * 28).min(56);
    let model_pts = i64::from(m.model_count.saturating_sub(1) * 14).min(42);
    let balance_bonus = if m.source_count >= 2 {
        (100 - m.top_source_pct).clamp(0, 60) * 20 / 60
    } else if m.model_count >= 2 {
        (100 - m.top_model_pct).clamp(0, 60) * 20 / 60
    } else {
        0
    };
    let orchestration = (12 + source_pts + model_pts + balance_bonus).clamp(0, 100) as u8;

    let session_pts = ((m.avg_tokens_per_session.clamp(0, 600_000) * 85) / 500_000).min(88);
    let reasoning_pts = ((m.reasoning_pct.clamp(0, 25) * 85) / 15).min(88);
    let depth = (10 + session_pts.max(reasoning_pts)).clamp(0, 100) as u8;

    let night_flow = if m.night_pct <= 0 {
        6
    } else {
        (15 + (m.night_pct.clamp(0, 45) * 85) / 35).clamp(0, 100) as u8
    };

    let raw_cache = m.cache_hit_pct.unwrap_or(0);
    let cache_craft = if raw_cache <= 0 {
        8
    } else if m.total_tokens < 100_000 {
        (raw_cache * 55 / 100).clamp(8, 100) as u8
    } else {
        raw_cache.clamp(8, 100) as u8
    };

    let active_pts = (m.active_days_pct * 75 / 100).clamp(0, 75);
    let streak_pts = (i64::from(m.longest_streak_days.min(21)) * 25 / 14).clamp(0, 25);
    let cadence = (10 + active_pts + streak_pts).clamp(10, 100) as u8;

    ReportPersonaSpectrum {
        orchestration,
        depth,
        night_flow,
        cache_craft,
        cadence,
    }
}

fn is_orchestrator(m: &PersonaMetrics<'_>) -> bool {
    (m.source_count >= 3 && m.top_source_pct <= 65)
        || (m.model_count >= 4 && m.top_model_pct <= 70)
        || (m.source_count >= 2
            && m.model_count >= 3
            && m.top_source_pct <= 75
            && m.top_model_pct <= 75)
}

fn classify_persona_with_secondary(
    m: &PersonaMetrics<'_>,
    spectrum: &ReportPersonaSpectrum,
) -> (ReportPersonaId, Option<ReportPersonaId>) {
    let mut candidates: Vec<(ReportPersonaId, u8, u8)> = Vec::with_capacity(5);
    if m.night_pct >= 25 {
        candidates.push((
            ReportPersonaId::NightArchitect,
            spectrum.night_flow.max(75),
            0,
        ));
    }
    if is_orchestrator(m) {
        candidates.push((
            ReportPersonaId::PolyglotOrchestrator,
            spectrum.orchestration.max(76),
            1,
        ));
    }
    if m.avg_tokens_per_session >= 500_000 || m.reasoning_pct >= 15 {
        candidates.push((ReportPersonaId::DeepDiver, spectrum.depth.max(74), 2));
    }
    if m.cache_hit_pct.is_some_and(|pct| pct >= 75) && m.total_tokens >= 100_000 {
        candidates.push((
            ReportPersonaId::CacheAlchemist,
            spectrum.cache_craft.max(73),
            3,
        ));
    }
    if m.active_days_pct >= 70 && m.session_count >= 5 {
        candidates.push((ReportPersonaId::SprintBuilder, spectrum.cadence.max(72), 4));
    }

    candidates.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
    let primary = candidates
        .first()
        .map(|(id, _, _)| *id)
        .unwrap_or(ReportPersonaId::FocusedCraftsman);
    let secondary = candidates.get(1).map(|(id, _, _)| *id);
    (primary, secondary)
}

fn pick_persona_traits(
    persona: ReportPersonaId,
    m: &PersonaMetrics<'_>,
    top_model: Option<&ReportRedactedText>,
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
            if m.source_count >= 2 {
                if let Some(top) = m.top_source {
                    push_unique(ReportPersonaTrait::SourceDiversity {
                        source_count: m.source_count,
                        top_source: top.name.clone(),
                        top_source_pct: top.pct,
                    });
                }
            }
            if m.model_count >= 3 {
                if let Some(model) = top_model {
                    push_unique(ReportPersonaTrait::ModelDiversity {
                        model_count: m.model_count,
                        top_model: model.clone(),
                        top_model_pct: m.top_model_pct,
                    });
                }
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
    if m.model_count >= 3 {
        if let Some(model) = top_model {
            push_unique(ReportPersonaTrait::ModelDiversity {
                model_count: m.model_count,
                top_model: model.clone(),
                top_model_pct: m.top_model_pct,
            });
        }
    }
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
