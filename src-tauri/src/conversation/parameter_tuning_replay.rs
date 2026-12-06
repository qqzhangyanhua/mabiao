//! 参数调优的纯计算。调用方先把筛选后的消耗记录和压缩事件读出来。

use std::collections::BTreeMap;

use chrono::DateTime;
use pricing::find_price;

use crate::domain::{
    AutoCompactGroup, AutoCompactPoint, AutoCompactRecommendation, CacheTtlLane,
    CacheTtlRecommendation, CacheTtlReplay, CacheTtlRole, ParameterTuningReport, PriceTable,
};

const MIN_CALLS: u64 = 50;
const KEEP_RATIO: f64 = 0.03;
const BAND_RATIO: f64 = 0.01;
const SCALE: f64 = 1_000_000.0;
const FALLBACK_5M: f64 = 1.25;
const FALLBACK_1H: f64 = 2.0;
const FALLBACK_READ: f64 = 0.1;
const FIVE_MIN_SECS: i64 = 300;
const ONE_HOUR_SECS: i64 = 3_600;
const HEURISTIC_FLOOR: i64 = 20_000;
const SCAN_FLOOR: u64 = 20_000;
const SCAN_STEPS: u64 = 15;
const REWORK_TURNS: usize = 10;

#[derive(Debug, Clone)]
pub(crate) struct TuningCall {
    pub source: String,
    pub session_id: String,
    pub is_subagent: bool,
    pub occurred_at: String,
    pub model: String,
    pub provider: String,
    pub input_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    pub record_id: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct TuningCompaction {
    pub source: String,
    pub session_id: String,
    pub occurred_at: String,
}

pub(crate) fn replay(
    calls: &[TuningCall],
    compactions: &[TuningCompaction],
    prices: &PriceTable,
    windows: &PriceTable,
) -> ParameterTuningReport {
    ParameterTuningReport {
        cache_ttl: cache_ttl(calls, prices),
        auto_compact: auto_compact(calls, compactions, prices, windows),
    }
}

fn cache_ttl(calls: &[TuningCall], prices: &PriceTable) -> CacheTtlReplay {
    CacheTtlReplay {
        lanes: vec![
            cache_lane(CacheTtlRole::Main, false, calls, prices),
            cache_lane(CacheTtlRole::Subagent, true, calls, prices),
        ],
    }
}

fn cache_source(source: &str) -> bool {
    matches!(source, "claude" | "qoder" | "qoder_cn")
}

struct TimedCall<'a> {
    time: i64,
    call: &'a TuningCall,
}

fn cache_lane(
    role: CacheTtlRole,
    subagent: bool,
    calls: &[TuningCall],
    prices: &PriceTable,
) -> CacheTtlLane {
    let mut by_session: BTreeMap<(&str, &str), Vec<TimedCall<'_>>> = BTreeMap::new();
    for call in calls {
        if call.is_subagent != subagent || !cache_source(&call.source) {
            continue;
        }
        if prompt_tokens(call) <= 0 {
            continue;
        }
        let Some(time) = unix_secs(&call.occurred_at) else {
            continue;
        };
        by_session
            .entry((call.source.as_str(), call.session_id.as_str()))
            .or_default()
            .push(TimedCall { time, call });
    }
    let mut call_count = 0u64;
    let mut within_5m = 0u64;
    let mut mid = 0u64;
    let mut over_1h = 0u64;
    let mut weighted_5m = 0.0;
    let mut weighted_1h = 0.0;
    let mut fallback_5m = false;
    let mut fallback_1h = false;
    for rows in by_session.values_mut() {
        rows.sort_by(|left, right| {
            left.time
                .cmp(&right.time)
                .then(left.call.record_id.cmp(&right.call.record_id))
        });
        call_count += rows.len() as u64;
        let mut previous: Option<(i64, i64)> = None;
        for row in rows {
            let prefix = cache_prefix(row.call);
            let (write_5m, write_1h, read, fell_5m, fell_1h) =
                cache_weights(&row.call.model, &row.call.provider, prices);
            fallback_5m |= fell_5m;
            fallback_1h |= fell_1h;
            if let Some((prev_time, prev_prefix)) = previous {
                let gap = (row.time - prev_time).max(0);
                if gap <= FIVE_MIN_SECS {
                    within_5m += 1;
                } else if gap <= ONE_HOUR_SECS {
                    mid += 1;
                } else {
                    over_1h += 1;
                }
                weighted_5m +=
                    prefix_cost(prefix, prev_prefix, gap <= FIVE_MIN_SECS, write_5m, read);
                weighted_1h +=
                    prefix_cost(prefix, prev_prefix, gap <= ONE_HOUR_SECS, write_1h, read);
            } else {
                weighted_5m += prefix as f64 * write_5m;
                weighted_1h += prefix as f64 * write_1h;
            }
            previous = Some((row.time, prefix));
        }
    }
    let recommendation = if call_count < MIN_CALLS {
        CacheTtlRecommendation::Insufficient
    } else if ratio_below(
        weighted_5m.min(weighted_1h),
        weighted_5m.max(weighted_1h),
        KEEP_RATIO,
    ) {
        CacheTtlRecommendation::Keep
    } else if weighted_5m < weighted_1h {
        CacheTtlRecommendation::Use5m
    } else {
        CacheTtlRecommendation::Use1h
    };
    let savings_ratio = if recommendation == CacheTtlRecommendation::Insufficient {
        0.0
    } else {
        savings(weighted_5m.max(weighted_1h), weighted_5m.min(weighted_1h))
    };
    CacheTtlLane {
        role,
        call_count,
        pauses_within_5m: within_5m,
        pauses_5m_to_1h: mid,
        pauses_over_1h: over_1h,
        fallback_5m,
        fallback_1h,
        weighted_5m,
        weighted_1h,
        savings_ratio,
        recommendation,
    }
}

fn cache_weights(model: &str, provider: &str, prices: &PriceTable) -> (f64, f64, f64, bool, bool) {
    let Some(entry) = find_price(model, provider, prices) else {
        return (FALLBACK_5M, FALLBACK_1H, FALLBACK_READ, true, true);
    };
    let (write_5m, fell_5m) = if entry.input > 0.0 && entry.cache_creation > 0.0 {
        (entry.cache_creation / entry.input, false)
    } else {
        (FALLBACK_5M, true)
    };
    let (write_1h, fell_1h) = if entry.input > 0.0 && entry.cache_creation_1h > 0.0 {
        (entry.cache_creation_1h / entry.input, false)
    } else {
        (FALLBACK_1H, true)
    };
    let read = if entry.input > 0.0 && entry.cache_read > 0.0 {
        entry.cache_read / entry.input
    } else {
        FALLBACK_READ
    };
    (write_5m, write_1h, read, fell_5m, fell_1h)
}

fn cache_prefix(call: &TuningCall) -> i64 {
    call.cache_read_tokens
        .max(0)
        .saturating_add(call.cache_creation_tokens.max(0))
}

fn prefix_cost(prefix: i64, previous: i64, hit: bool, write: f64, read: f64) -> f64 {
    let prefix = prefix.max(0) as f64;
    if !hit {
        return prefix * write;
    }
    let previous = previous.max(0) as f64;
    let reused = prefix.min(previous);
    let fresh = (prefix - previous).max(0.0);
    reused * read + fresh * write
}

struct Sequence {
    prompts: Vec<i64>,
    times: Vec<i64>,
    events: Vec<i64>,
    rate: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct SequenceKey<'a> {
    source: &'a str,
    session_id: &'a str,
    model: &'a str,
    provider: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct TimedPrompt {
    time: i64,
    record_id: i64,
    prompt: i64,
}

fn auto_compact(
    calls: &[TuningCall],
    compactions: &[TuningCompaction],
    prices: &PriceTable,
    windows: &PriceTable,
) -> Vec<AutoCompactGroup> {
    let mut events: BTreeMap<(&str, &str), Vec<i64>> = BTreeMap::new();
    for mark in compactions {
        if let Some(time) = unix_secs(&mark.occurred_at) {
            events
                .entry((mark.source.as_str(), mark.session_id.as_str()))
                .or_default()
                .push(time);
        }
    }
    let mut grouped: BTreeMap<SequenceKey<'_>, Vec<TimedPrompt>> = BTreeMap::new();
    for call in calls {
        let prompt = prompt_tokens(call);
        if prompt <= 0 {
            continue;
        }
        let Some(time) = unix_secs(&call.occurred_at) else {
            continue;
        };
        grouped
            .entry(SequenceKey {
                source: call.source.as_str(),
                session_id: call.session_id.as_str(),
                model: call.model.as_str(),
                provider: call.provider.as_str(),
            })
            .or_default()
            .push(TimedPrompt {
                time,
                record_id: call.record_id,
                prompt,
            });
    }
    let mut by_model: BTreeMap<(&str, &str), Vec<Sequence>> = BTreeMap::new();
    for (key, mut rows) in grouped {
        rows.sort_unstable();
        let prompts = rows.iter().map(|row| row.prompt).collect();
        let times = rows.iter().map(|row| row.time).collect();
        by_model
            .entry((key.source, key.model))
            .or_default()
            .push(Sequence {
                prompts,
                times,
                events: events
                    .get(&(key.source, key.session_id))
                    .cloned()
                    .unwrap_or_default(),
                rate: input_rate(key.model, key.provider, prices),
            });
    }
    by_model
        .into_iter()
        .map(|((source, model), sequences)| compact_group(source, model, sequences, windows))
        .collect()
}

fn compact_group(
    source: &str,
    model: &str,
    sequences: Vec<Sequence>,
    windows: &PriceTable,
) -> AutoCompactGroup {
    let call_count = sequences.iter().map(|seq| seq.prompts.len() as u64).sum();
    let observed = observe(&sequences);
    let window = max_input(model, windows);
    if call_count < MIN_CALLS {
        return empty_group(
            source,
            model,
            call_count,
            &observed,
            false,
            window,
            AutoCompactRecommendation::Insufficient,
        );
    }
    let Some(window_tokens) = window else {
        return empty_group(
            source,
            model,
            call_count,
            &observed,
            false,
            None,
            AutoCompactRecommendation::WindowUnknown,
        );
    };
    let priced = sequences.iter().all(|seq| seq.rate.is_some());
    let post = observed.post.unwrap_or(observed.base);
    let status_threshold = observed
        .peak
        .unwrap_or(i64::try_from(window_tokens).unwrap_or(i64::MAX));
    let prepared = prepare_sequences(&sequences, &observed);
    let status_cost = simulate_all(&prepared, status_threshold, post, observed.rework, priced);
    let mut points = Vec::new();
    for threshold in candidates(window_tokens) {
        let threshold_i64 = i64::try_from(threshold).unwrap_or(i64::MAX);
        let (cost, compactions) =
            simulate_all_parts(&prepared, threshold_i64, post, observed.rework, priced);
        points.push(AutoCompactPoint {
            threshold_tokens: threshold,
            weighted_cost: cost,
            compaction_count: compactions,
        });
    }
    let min_cost = points
        .iter()
        .map(|point| point.weighted_cost)
        .fold(f64::INFINITY, f64::min);
    let chosen = points
        .iter()
        .filter(|point| within_upper(point.weighted_cost, min_cost, BAND_RATIO))
        .max_by_key(|point| point.threshold_tokens);
    let (recommendation, recommended_threshold, savings_ratio) = match chosen {
        Some(point) if !ratio_below(point.weighted_cost, status_cost, KEEP_RATIO) => (
            AutoCompactRecommendation::Threshold,
            Some(point.threshold_tokens),
            savings(status_cost, point.weighted_cost),
        ),
        Some(point) => (
            AutoCompactRecommendation::Keep,
            None,
            savings(status_cost, point.weighted_cost),
        ),
        None => (AutoCompactRecommendation::Keep, None, 0.0),
    };
    AutoCompactGroup {
        source: source.to_string(),
        model: model.to_string(),
        call_count,
        base_context_tokens: as_u64(observed.base),
        median_growth_tokens: as_u64(observed.growth),
        compaction_peak_tokens: observed.peak.and_then(|value| u64::try_from(value).ok()),
        post_baseline_tokens: observed.post.and_then(|value| u64::try_from(value).ok()),
        rework_tokens: observed.rework,
        observed_compactions: observed.compactions,
        priced,
        window_tokens: Some(window_tokens),
        points,
        savings_ratio,
        recommended_threshold,
        recommendation,
    }
}

struct Observed {
    base: i64,
    growth: i64,
    peak: Option<i64>,
    post: Option<i64>,
    rework: f64,
    compactions: u64,
}

fn observe(sequences: &[Sequence]) -> Observed {
    let mut bases = Vec::new();
    let mut flags = Vec::new();
    for seq in sequences {
        if let Some(first) = seq.prompts.first() {
            bases.push(*first);
        }
        flags.push(boundary_flags(&seq.prompts, &seq.times, &seq.events));
    }
    let mut rework_indexes = Vec::new();
    for flag in &flags {
        let mut marked = vec![false; flag.len()];
        for (index, is_boundary) in flag.iter().enumerate() {
            if !*is_boundary {
                continue;
            }
            for step in 0..REWORK_TURNS {
                if index + step < marked.len() {
                    marked[index + step] = true;
                }
            }
        }
        rework_indexes.push(marked);
    }
    let mut deltas = Vec::new();
    for (seq, (flag, rework)) in sequences.iter().zip(flags.iter().zip(&rework_indexes)) {
        for index in 1..seq.prompts.len() {
            if flag[index] || rework[index] {
                continue;
            }
            deltas.push((seq.prompts[index] - seq.prompts[index - 1]).max(0));
        }
    }
    let growth = median(&deltas);
    let mut peaks = Vec::new();
    let mut posts = Vec::new();
    let mut rework_sum = 0i64;
    let mut compactions = 0u64;
    for (seq, flag) in sequences.iter().zip(&flags) {
        for (index, is_boundary) in flag.iter().enumerate() {
            if !*is_boundary || index == 0 {
                continue;
            }
            compactions += 1;
            let post = seq.prompts[index];
            peaks.push(seq.prompts[index - 1]);
            posts.push(post);
            for step in 0..REWORK_TURNS {
                let cursor = index + step;
                if cursor >= seq.prompts.len() {
                    break;
                }
                let expected = post.saturating_add(growth.saturating_mul(step as i64));
                rework_sum += (seq.prompts[cursor] - expected).max(0);
            }
        }
    }
    let rework = if compactions == 0 {
        0.0
    } else {
        rework_sum as f64 / compactions as f64
    };
    Observed {
        base: median(&bases),
        growth,
        peak: (!peaks.is_empty()).then(|| median(&peaks)),
        post: (!posts.is_empty()).then(|| median(&posts)),
        rework,
        compactions,
    }
}

fn boundary_flags(prompts: &[i64], times: &[i64], events: &[i64]) -> Vec<bool> {
    let mut flags = vec![false; prompts.len()];
    for event in events {
        let Some(index) = times.iter().position(|time| time >= event) else {
            continue;
        };
        if index >= 1 && times[index - 1] < *event {
            flags[index] = true;
        }
    }
    for index in 1..prompts.len() {
        let previous = prompts[index - 1];
        let current = prompts[index];
        if previous >= HEURISTIC_FLOOR && (current as i128) * 5 < (previous as i128) * 3 {
            flags[index] = true;
        }
    }
    flags
}

struct PreparedSeq {
    prompts: Vec<i64>,
    growth: Vec<i64>,
    rate: Option<f64>,
}

fn prepare_sequences(sequences: &[Sequence], observed: &Observed) -> Vec<PreparedSeq> {
    sequences
        .iter()
        .map(|seq| {
            let flags = boundary_flags(&seq.prompts, &seq.times, &seq.events);
            let growth = flags
                .iter()
                .enumerate()
                .skip(1)
                .map(|(index, is_boundary)| {
                    if *is_boundary {
                        observed.growth
                    } else {
                        (seq.prompts[index] - seq.prompts[index - 1]).max(0)
                    }
                })
                .collect();
            PreparedSeq {
                prompts: seq.prompts.clone(),
                growth,
                rate: seq.rate,
            }
        })
        .collect()
}

fn simulate_all(
    sequences: &[PreparedSeq],
    threshold: i64,
    post: i64,
    rework: f64,
    priced: bool,
) -> f64 {
    simulate_all_parts(sequences, threshold, post, rework, priced).0
}

fn simulate_all_parts(
    sequences: &[PreparedSeq],
    threshold: i64,
    post: i64,
    rework: f64,
    priced: bool,
) -> (f64, u64) {
    let mut cost = 0.0;
    let mut compactions = 0u64;
    for seq in sequences {
        let (tokens, count) = simulate(seq, threshold, post, rework);
        compactions += count;
        let weight = if priced { seq.rate.unwrap_or(1.0) } else { 1.0 };
        cost += tokens * weight;
    }
    (cost, compactions)
}

fn simulate(seq: &PreparedSeq, threshold: i64, post: i64, rework: f64) -> (f64, u64) {
    let Some(first) = seq.prompts.first().copied() else {
        return (0.0, 0);
    };
    let mut context = first;
    let mut tokens = first as f64;
    let mut compactions = 0u64;
    for step in &seq.growth {
        if context >= threshold {
            compactions += 1;
            tokens += rework;
            context = post;
        }
        context = context.saturating_add(*step);
        tokens += context as f64;
    }
    (tokens, compactions)
}

fn empty_group(
    source: &str,
    model: &str,
    call_count: u64,
    observed: &Observed,
    priced: bool,
    window_tokens: Option<u64>,
    recommendation: AutoCompactRecommendation,
) -> AutoCompactGroup {
    AutoCompactGroup {
        source: source.to_string(),
        model: model.to_string(),
        call_count,
        base_context_tokens: as_u64(observed.base),
        median_growth_tokens: as_u64(observed.growth),
        compaction_peak_tokens: observed.peak.and_then(|value| u64::try_from(value).ok()),
        post_baseline_tokens: observed.post.and_then(|value| u64::try_from(value).ok()),
        rework_tokens: observed.rework,
        observed_compactions: observed.compactions,
        priced,
        window_tokens,
        points: Vec::new(),
        savings_ratio: 0.0,
        recommended_threshold: None,
        recommendation,
    }
}

fn candidates(max_input: u64) -> Vec<u64> {
    if max_input < SCAN_FLOOR {
        return vec![max_input];
    }
    let mut points = Vec::new();
    for step in 0..=SCAN_STEPS {
        let threshold = SCAN_FLOOR + (max_input - SCAN_FLOOR) * step / SCAN_STEPS;
        if points.last().copied() != Some(threshold) {
            points.push(threshold);
        }
    }
    if points.last().copied() != Some(max_input) {
        points.push(max_input);
    }
    points
}

fn input_rate(model: &str, provider: &str, prices: &PriceTable) -> Option<f64> {
    let rate = find_price(model, provider, prices)?.input;
    (rate > 0.0).then_some(rate)
}

fn max_input(model: &str, windows: &PriceTable) -> Option<u64> {
    let max = find_price(model, "", windows)?.max_input_tokens?;
    (max > 0).then_some(max)
}

fn prompt_tokens(call: &TuningCall) -> i64 {
    call.input_tokens
        .max(0)
        .saturating_add(call.cache_read_tokens.max(0))
        .saturating_add(call.cache_creation_tokens.max(0))
}

fn unix_secs(raw: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(raw.trim())
        .ok()
        .map(|time| time.timestamp())
}

fn median(values: &[i64]) -> i64 {
    if values.is_empty() {
        return 0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted[sorted.len() / 2]
}

fn as_u64(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

fn savings(high: f64, low: f64) -> f64 {
    if high <= 0.0 {
        0.0
    } else {
        (high - low) / high
    }
}

/// 差额按百万分之一四舍五入后，严格小于 `ratio`。正好 3% 不算「低于」。
fn ratio_below(low: f64, high: f64, ratio: f64) -> bool {
    if high <= 0.0 {
        return true;
    }
    let gap = ((high - low).max(0.0) * SCALE).round();
    let bar = (high * ratio * SCALE).round();
    gap < bar
}

fn within_upper(cost: f64, best: f64, ratio: f64) -> bool {
    if !cost.is_finite() || !best.is_finite() {
        return false;
    }
    (cost * SCALE).round() <= (best * (1.0 + ratio) * SCALE).round()
}
