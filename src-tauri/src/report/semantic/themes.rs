//! Stage 2 本地 TF-IDF 球面聚类与自适应周期阶段演进引擎（ADR 0039）。
//!
//! 特点：
//! 1. 纯 Rust 零随机数、100% 确定性（按最远优先 deterministic farthest-first 初始化 + 球面 k-means 迭代）；
//! 2. 最多提取 5 大核心探索方向（占比、会话数、关键词、高峰阶段/时段、关联项目与匿名代号、确定性领域枚举 ID）；
//! 3. 自适应周期演进时间轴：
//!    - 年报（`year`）：按季度 `Q1`–`Q4`；
//!    - 月报（`month`）：按月内周 `W1`–`W5`；
//!    - 跨 ≥2 个自然月的自定义区间（`custom`）：按月 `YYYY-MM`；
//!    - 周报（`week`）与短自定义区间（单自然月内）：省略演进轴（`granularity = none`）。

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};

use crate::domain::{
    ReportEvolutionGranularity, ReportPeriodKind, ReportRedactedText, ReportThemeBucketCount,
    ReportThemeCluster, ReportThemeDomainId, ReportThemeEvolutionPoint, ReportThemeProjectRef,
    ReportThemesDto,
};
use crate::report::wrapped::{is_placeholder_project, share_pct};

use super::distill::project_redacted_pair;
use super::redact::redact_pair;
use super::theme_domains::classify_theme_domain;
use super::vocabulary::{extract_terms_from_turns, preferred_display_from_map};
use super::SemanticSessionCard;

const MIN_SESSIONS_FOR_THEMES: usize = 2;
const MAX_THEMES: usize = 5;
const MAX_KEYWORDS_PER_THEME: usize = 5;
const MAX_PROJECTS_PER_THEME: usize = 3;
const SPHERICAL_KMEANS_MAX_ITERS: usize = 15;
const SEED_SIMILARITY_STOP_THRESHOLD: f64 = 0.80;
const MERGE_CENTROID_SIMILARITY_THRESHOLD: f64 = 0.88;
const PER_SESSION_TF_CAP: u32 = 5;
/// 自定义区间启用按月演进的最短跨度（同时满足跨 ≥2 个自然月），避免 2 天跨月短区间出现演进轴。
const MIN_DAYS_FOR_CUSTOM_MONTH_EVOLUTION: i64 = 35;

type SparseVec = BTreeMap<String, f64>;

struct EvolutionPlan {
    granularity: ReportEvolutionGranularity,
    buckets: Vec<String>,
    start: Option<NaiveDate>,
    end: Option<NaiveDate>,
}

impl EvolutionPlan {
    fn from_period(period_kind: ReportPeriodKind, start_date: &str, end_date: &str) -> Self {
        let Ok(start) = NaiveDate::parse_from_str(start_date, "%Y-%m-%d") else {
            return Self::none();
        };
        let Ok(end) = NaiveDate::parse_from_str(end_date, "%Y-%m-%d") else {
            return Self::none();
        };
        if end < start {
            return Self::none();
        }
        let span_days = (end - start).num_days() + 1;
        let (granularity, buckets) = match period_kind {
            ReportPeriodKind::Week => (ReportEvolutionGranularity::None, Vec::new()),
            ReportPeriodKind::Year => {
                let start_q = quarter_of_month(start.month());
                let end_q = quarter_of_month(end.month());
                (
                    ReportEvolutionGranularity::Quarter,
                    (start_q..=end_q).map(|q| format!("Q{q}")).collect(),
                )
            }
            ReportPeriodKind::Month => {
                let start_w = week_of_month(start.day());
                let end_w = week_of_month(end.day());
                (
                    ReportEvolutionGranularity::MonthWeek,
                    (start_w..=end_w).map(|w| format!("W{w}")).collect(),
                )
            }
            ReportPeriodKind::Custom => {
                let months = enumerate_months(start, end);
                if months.len() >= 2 && span_days >= MIN_DAYS_FOR_CUSTOM_MONTH_EVOLUTION {
                    (ReportEvolutionGranularity::Month, months)
                } else {
                    (ReportEvolutionGranularity::None, Vec::new())
                }
            }
        };
        Self {
            granularity,
            buckets,
            start: Some(start),
            end: Some(end),
        }
    }

    fn none() -> Self {
        Self {
            granularity: ReportEvolutionGranularity::None,
            buckets: Vec::new(),
            start: None,
            end: None,
        }
    }

    fn bucket_for_date(&self, date_str: &str) -> Option<String> {
        if self.granularity == ReportEvolutionGranularity::None {
            return None;
        }
        let (start, end) = (self.start?, self.end?);
        let parsed = NaiveDate::parse_from_str(date_str, "%Y-%m-%d").unwrap_or(start);
        let clamped = parsed.clamp(start, end);
        match self.granularity {
            ReportEvolutionGranularity::None => None,
            ReportEvolutionGranularity::Quarter => {
                Some(format!("Q{}", quarter_of_month(clamped.month())))
            }
            ReportEvolutionGranularity::MonthWeek => {
                Some(format!("W{}", week_of_month(clamped.day())))
            }
            ReportEvolutionGranularity::Month => {
                Some(format!("{:04}-{:02}", clamped.year(), clamped.month()))
            }
        }
    }
}

struct RawThemeCluster {
    session_count: usize,
    sort_keyword: String,
    domain: ReportThemeDomainId,
    keywords: Vec<ReportRedactedText>,
    peak_bucket: Option<String>,
    peak_hour: Option<u8>,
    projects: Vec<ReportThemeProjectRef>,
    member_indices: Vec<usize>,
}

struct SessionDoc<'a> {
    card: &'a SemanticSessionCard,
    vector: SparseVec,
    distinct_terms: usize,
    raw_term_sum: u32,
}

fn quarter_of_month(month: u32) -> u32 {
    ((month.saturating_sub(1)) / 3) + 1
}

fn week_of_month(day: u32) -> u32 {
    ((day.saturating_sub(1)) / 7) + 1
}

fn enumerate_months(start: NaiveDate, end: NaiveDate) -> Vec<String> {
    let mut months = Vec::new();
    let mut year = start.year();
    let mut month = start.month();
    while (year, month) <= (end.year(), end.month()) {
        months.push(format!("{year:04}-{month:02}"));
        if month == 12 {
            year += 1;
            month = 1;
        } else {
            month += 1;
        }
    }
    months
}

/// 基于有效会话卡构建本地 TF-IDF 球面聚类与周期阶段演进时间轴。
pub(crate) fn analyze_themes(
    sessions: &[SemanticSessionCard],
    period_kind: ReportPeriodKind,
    start_date: &str,
    end_date: &str,
    project_aliases: &BTreeMap<String, String>,
) -> Option<ReportThemesDto> {
    let mut ordered_cards: Vec<&SemanticSessionCard> = sessions
        .iter()
        .filter(|card| !card.turns.is_empty())
        .collect();
    ordered_cards.sort_by(|a, b| {
        a.source
            .cmp(&b.source)
            .then_with(|| a.session_id.cmp(&b.session_id))
    });

    let mut per_session_terms = Vec::with_capacity(ordered_cards.len());
    let mut doc_freq: BTreeMap<String, u32> = BTreeMap::new();
    let mut global_displays: BTreeMap<String, BTreeMap<String, u32>> = BTreeMap::new();
    let mut is_cjk_term: BTreeMap<String, bool> = BTreeMap::new();

    for card in &ordered_cards {
        let terms = extract_terms_from_turns(&card.turns);
        if terms.is_empty() {
            continue;
        }
        for (key, acc) in &terms {
            *doc_freq.entry(key.clone()).or_insert(0) += 1;
            let disp_map = global_displays.entry(key.clone()).or_default();
            for (display, count) in &acc.displays {
                *disp_map.entry(display.clone()).or_insert(0) += *count;
            }
            if acc.is_cjk {
                is_cjk_term.insert(key.clone(), true);
            }
        }
        per_session_terms.push((*card, terms));
    }

    if per_session_terms.len() < MIN_SESSIONS_FOR_THEMES {
        return None;
    }

    let n_docs = per_session_terms.len();
    let n_f64 = n_docs as f64;
    let mut docs: Vec<SessionDoc<'_>> = Vec::with_capacity(n_docs);
    for (card, terms) in per_session_terms {
        let mut vector = SparseVec::new();
        let mut raw_term_sum = 0u32;
        for (key, acc) in &terms {
            raw_term_sum = raw_term_sum.saturating_add(acc.count);
            let df = f64::from(doc_freq.get(key).copied().unwrap_or(1));
            let tf = f64::from(acc.count.min(PER_SESSION_TF_CAP)).ln_1p();
            let idf = 1.0 + ((n_f64 + 1.0) / (df + 1.0)).ln();
            let boost = if acc.is_curated { 1.25 } else { 1.0 };
            let weight = tf * idf * boost;
            if weight > 0.0 {
                vector.insert(key.clone(), weight);
            }
        }
        normalize_l2(&mut vector);
        if !vector.is_empty() {
            docs.push(SessionDoc {
                card,
                distinct_terms: vector.len(),
                vector,
                raw_term_sum,
            });
        }
    }

    if docs.len() < MIN_SESSIONS_FOR_THEMES {
        return None;
    }

    let target_k = choose_cluster_count(docs.len());
    let assignments = run_spherical_kmeans(&docs, target_k);
    let merged_groups = group_and_merge_clusters(&docs, &assignments);
    if merged_groups.is_empty() {
        return None;
    }

    let plan = EvolutionPlan::from_period(period_kind, start_date, end_date);
    let total_clustered = docs.len();

    let mut raw_clusters = Vec::with_capacity(merged_groups.len());
    for member_indices in merged_groups {
        let session_count = member_indices.len();
        let (keyword_keys, keywords) = extract_cluster_keywords(
            &docs,
            &member_indices,
            &global_displays,
            &is_cjk_term,
            project_aliases,
        );
        let domain = classify_domain(&docs, &member_indices, &keyword_keys);
        let projects = extract_cluster_projects(&docs, &member_indices, project_aliases);
        let peak_hour = compute_peak_hour(&docs, &member_indices);
        let peak_bucket = compute_peak_bucket(&docs, &member_indices, &plan);
        let sort_keyword = keyword_keys.first().cloned().unwrap_or_default();
        raw_clusters.push(RawThemeCluster {
            session_count,
            sort_keyword,
            domain,
            keywords,
            peak_bucket,
            peak_hour,
            projects,
            member_indices,
        });
    }

    raw_clusters.sort_by(|a, b| {
        b.session_count
            .cmp(&a.session_count)
            .then_with(|| a.sort_keyword.cmp(&b.sort_keyword))
            .then_with(|| a.domain.cmp(&b.domain))
    });
    raw_clusters.truncate(MAX_THEMES);

    let included_total: usize = raw_clusters.iter().map(|item| item.session_count).sum();
    let share_denom = i64::try_from(included_total.max(1)).unwrap_or(i64::MAX);

    let mut themes = Vec::with_capacity(raw_clusters.len());
    let mut doc_to_theme: Vec<Option<usize>> = vec![None; total_clustered];
    for (idx, item) in raw_clusters.into_iter().enumerate() {
        let theme_id = format!("theme-{}", idx + 1);
        for &doc_idx in &item.member_indices {
            if let Some(slot) = doc_to_theme.get_mut(doc_idx) {
                *slot = Some(idx);
            }
        }
        let session_count = u32::try_from(item.session_count).unwrap_or(u32::MAX);
        themes.push(ReportThemeCluster {
            id: theme_id,
            domain: item.domain,
            session_count,
            share_pct: share_pct(i64::from(session_count), share_denom),
            keywords: item.keywords,
            peak_bucket: item.peak_bucket,
            peak_hour: item.peak_hour,
            projects: item.projects,
        });
    }

    let evolution = build_evolution(&docs, &doc_to_theme, &themes, &plan);

    Some(ReportThemesDto {
        clustered_sessions: u32::try_from(included_total).unwrap_or(u32::MAX),
        themes,
        evolution_granularity: plan.granularity,
        evolution,
    })
}

fn choose_cluster_count(n_docs: usize) -> usize {
    match n_docs {
        0..=2 => 1,
        3..=4 => 2,
        5..=7 => 3,
        8..=11 => 4,
        _ => MAX_THEMES,
    }
}

fn run_spherical_kmeans(docs: &[SessionDoc<'_>], target_k: usize) -> Vec<usize> {
    if docs.is_empty() || target_k <= 1 {
        return vec![0; docs.len()];
    }

    // 确定性最远优先初始化（unit sphere farthest-first seeding）
    let first_seed = (0..docs.len())
        .max_by(|&a, &b| {
            docs[a]
                .distinct_terms
                .cmp(&docs[b].distinct_terms)
                .then_with(|| docs[a].raw_term_sum.cmp(&docs[b].raw_term_sum))
                .then_with(|| b.cmp(&a))
        })
        .unwrap_or(0);

    let mut chosen_seeds = vec![first_seed];
    let mut centroids: Vec<SparseVec> = vec![docs[first_seed].vector.clone()];

    while centroids.len() < target_k {
        let mut best_candidate: Option<(usize, f64)> = None;
        for (idx, doc) in docs.iter().enumerate() {
            if chosen_seeds.contains(&idx) {
                continue;
            }
            let max_sim = centroids
                .iter()
                .map(|c| cosine_similarity(&doc.vector, c))
                .fold(0.0_f64, f64::max);
            match best_candidate {
                None => best_candidate = Some((idx, max_sim)),
                Some((best_idx, best_sim)) => {
                    if max_sim < best_sim - 1e-12
                        || ((max_sim - best_sim).abs() <= 1e-12 && idx < best_idx)
                    {
                        best_candidate = Some((idx, max_sim));
                    }
                }
            }
        }
        let Some((next_idx, max_sim)) = best_candidate else {
            break;
        };
        if max_sim >= SEED_SIMILARITY_STOP_THRESHOLD {
            break;
        }
        chosen_seeds.push(next_idx);
        centroids.push(docs[next_idx].vector.clone());
    }

    let mut assignments = vec![0usize; docs.len()];
    for _ in 0..SPHERICAL_KMEANS_MAX_ITERS {
        let mut changed = false;
        for (doc_idx, doc) in docs.iter().enumerate() {
            let mut best_cluster = 0usize;
            let mut best_sim = f64::NEG_INFINITY;
            for (c_idx, centroid) in centroids.iter().enumerate() {
                let sim = cosine_similarity(&doc.vector, centroid);
                if sim > best_sim + 1e-12 {
                    best_sim = sim;
                    best_cluster = c_idx;
                }
            }
            if assignments[doc_idx] != best_cluster {
                assignments[doc_idx] = best_cluster;
                changed = true;
            }
        }
        if !changed {
            break;
        }

        let mut next_centroids = vec![SparseVec::new(); centroids.len()];
        for (doc_idx, &cluster_idx) in assignments.iter().enumerate() {
            for (term, weight) in &docs[doc_idx].vector {
                *next_centroids[cluster_idx]
                    .entry(term.clone())
                    .or_insert(0.0) += *weight;
            }
        }
        for (c_idx, centroid) in next_centroids.iter_mut().enumerate() {
            if centroid.is_empty() {
                *centroid = centroids[c_idx].clone();
            } else {
                normalize_l2(centroid);
            }
        }
        centroids = next_centroids;
    }

    assignments
}

fn group_and_merge_clusters(docs: &[SessionDoc<'_>], assignments: &[usize]) -> Vec<Vec<usize>> {
    let mut by_cluster: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (doc_idx, &cluster_idx) in assignments.iter().enumerate() {
        by_cluster.entry(cluster_idx).or_default().push(doc_idx);
    }
    let mut groups: Vec<Vec<usize>> = by_cluster.into_values().filter(|g| !g.is_empty()).collect();
    groups.sort_by(|a, b| {
        b.len()
            .cmp(&a.len())
            .then_with(|| a.first().cmp(&b.first()))
    });

    // 合并余弦相似度极高的近似重复簇
    let mut merged: Vec<(Vec<usize>, SparseVec)> = Vec::new();
    for group in groups {
        let centroid = compute_centroid(docs, &group);
        if let Some((target_group, target_centroid)) = merged.iter_mut().find(|(_, existing)| {
            cosine_similarity(existing, &centroid) >= MERGE_CENTROID_SIMILARITY_THRESHOLD
        }) {
            target_group.extend(group);
            *target_centroid = compute_centroid(docs, target_group);
        } else {
            merged.push((group, centroid));
        }
    }

    merged.into_iter().map(|(group, _)| group).collect()
}

fn compute_centroid(docs: &[SessionDoc<'_>], indices: &[usize]) -> SparseVec {
    let mut sum = SparseVec::new();
    for &idx in indices {
        for (term, weight) in &docs[idx].vector {
            *sum.entry(term.clone()).or_insert(0.0) += *weight;
        }
    }
    normalize_l2(&mut sum);
    sum
}

fn normalize_l2(vec: &mut SparseVec) {
    let norm_sq: f64 = vec.values().map(|v| v * v).sum();
    if norm_sq <= 0.0 {
        return;
    }
    let inv = 1.0 / norm_sq.sqrt();
    for value in vec.values_mut() {
        *value *= inv;
    }
}

fn cosine_similarity(a: &SparseVec, b: &SparseVec) -> f64 {
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let mut dot = 0.0;
    for (key, value) in small {
        if let Some(other) = large.get(key) {
            dot += value * other;
        }
    }
    dot
}

fn extract_cluster_keywords(
    docs: &[SessionDoc<'_>],
    member_indices: &[usize],
    global_displays: &BTreeMap<String, BTreeMap<String, u32>>,
    is_cjk_term: &BTreeMap<String, bool>,
    project_aliases: &BTreeMap<String, String>,
) -> (Vec<String>, Vec<ReportRedactedText>) {
    let mut weights: BTreeMap<&str, f64> = BTreeMap::new();
    for &idx in member_indices {
        for (term, weight) in &docs[idx].vector {
            *weights.entry(term.as_str()).or_insert(0.0) += *weight;
        }
    }
    let mut ranked: Vec<(&str, f64)> = weights.into_iter().collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));

    let mut chosen_keys: Vec<String> = Vec::with_capacity(MAX_KEYWORDS_PER_THEME);
    let mut chosen_displays: Vec<String> = Vec::with_capacity(MAX_KEYWORDS_PER_THEME);
    for (key, _) in ranked {
        if chosen_keys.len() >= MAX_KEYWORDS_PER_THEME {
            break;
        }
        let display = global_displays
            .get(key)
            .and_then(preferred_display_from_map)
            .unwrap_or_else(|| key.to_string());
        let cjk = is_cjk_term.get(key).copied().unwrap_or(false);
        if cjk
            && chosen_displays
                .iter()
                .any(|existing| existing != &display && existing.contains(&display))
        {
            continue;
        }
        chosen_keys.push(key.to_string());
        chosen_displays.push(display);
    }

    let keywords = chosen_displays
        .iter()
        .map(|display| redact_pair(display, project_aliases))
        .collect();
    (chosen_keys, keywords)
}

fn classify_domain(
    docs: &[SessionDoc<'_>],
    member_indices: &[usize],
    top_keywords: &[String],
) -> ReportThemeDomainId {
    let mut term_weights: BTreeMap<String, f64> = BTreeMap::new();
    for &idx in member_indices {
        for (term, weight) in &docs[idx].vector {
            *term_weights.entry(term.to_ascii_lowercase()).or_insert(0.0) += *weight;
        }
    }
    classify_theme_domain(&term_weights, top_keywords)
}

fn extract_cluster_projects(
    docs: &[SessionDoc<'_>],
    member_indices: &[usize],
    project_aliases: &BTreeMap<String, String>,
) -> Vec<ReportThemeProjectRef> {
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for &idx in member_indices {
        let primary = docs[idx].card.primary_project();
        if primary.is_empty() || is_placeholder_project(primary) {
            continue;
        }
        *counts.entry(primary.to_string()).or_insert(0) += 1;
    }

    let mut rows: Vec<(String, u32)> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    rows.into_iter()
        .take(MAX_PROJECTS_PER_THEME)
        .filter_map(|(project, session_count)| {
            let (name, alias) = project_redacted_pair(&project, project_aliases)?;
            Some(ReportThemeProjectRef {
                name,
                alias,
                session_count,
            })
        })
        .collect()
}

fn compute_peak_hour(docs: &[SessionDoc<'_>], member_indices: &[usize]) -> Option<u8> {
    let mut hour_counts = [0u32; 24];
    let mut any = false;
    for &idx in member_indices {
        if let Some(hour) = docs[idx].card.local_hour {
            if usize::from(hour) < 24 {
                hour_counts[usize::from(hour)] += 1;
                any = true;
            }
        }
    }
    if !any {
        return None;
    }
    hour_counts
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(&a.0)))
        .map(|(hour, _)| hour as u8)
}

fn compute_peak_bucket(
    docs: &[SessionDoc<'_>],
    member_indices: &[usize],
    plan: &EvolutionPlan,
) -> Option<String> {
    if plan.granularity == ReportEvolutionGranularity::None || plan.buckets.is_empty() {
        return None;
    }
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for &idx in member_indices {
        if let Some(bucket) = plan.bucket_for_date(&docs[idx].card.local_date) {
            *counts.entry(bucket).or_insert(0) += 1;
        }
    }
    plan.buckets
        .iter()
        .filter_map(|bucket| counts.get(bucket).map(|&count| (bucket, count)))
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(bucket, _)| bucket.clone())
}

fn build_evolution(
    docs: &[SessionDoc<'_>],
    doc_to_theme: &[Option<usize>],
    themes: &[ReportThemeCluster],
    plan: &EvolutionPlan,
) -> Vec<ReportThemeEvolutionPoint> {
    if plan.granularity == ReportEvolutionGranularity::None || plan.buckets.is_empty() {
        return Vec::new();
    }
    let mut bucket_map: BTreeMap<&str, BTreeMap<usize, u32>> = plan
        .buckets
        .iter()
        .map(|bucket| (bucket.as_str(), BTreeMap::new()))
        .collect();

    for (doc_idx, doc) in docs.iter().enumerate() {
        let Some(theme_idx) = doc_to_theme.get(doc_idx).copied().flatten() else {
            continue;
        };
        if let Some(bucket) = plan.bucket_for_date(&doc.card.local_date) {
            if let Some(slot) = bucket_map.get_mut(bucket.as_str()) {
                *slot.entry(theme_idx).or_insert(0) += 1;
            }
        }
    }

    plan.buckets
        .iter()
        .map(|bucket| {
            let counts = bucket_map.get(bucket.as_str());
            let mut ranked: Vec<(usize, u32)> = counts
                .map(|m| m.iter().map(|(&idx, &cnt)| (idx, cnt)).collect())
                .unwrap_or_default();
            ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

            let total_sessions: u32 = ranked.iter().map(|(_, cnt)| *cnt).sum();
            let dominant = ranked.first().and_then(|&(idx, _)| themes.get(idx));
            let theme_counts = ranked
                .into_iter()
                .filter_map(|(idx, cnt)| {
                    themes.get(idx).map(|theme| ReportThemeBucketCount {
                        theme_id: theme.id.clone(),
                        session_count: cnt,
                    })
                })
                .collect();

            ReportThemeEvolutionPoint {
                bucket: bucket.clone(),
                total_sessions,
                dominant_theme_id: dominant.map(|theme| theme.id.clone()),
                dominant_domain: dominant.map(|theme| theme.domain),
                theme_counts,
            }
        })
        .collect()
}
