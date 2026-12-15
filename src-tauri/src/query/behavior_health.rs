//! 行为画像的来源级上下文健康 4 维评分查询辅助。
//!
//! 从 `temp.behavior_scope` 内的本地会话组装 4 维输入（`Cache` / `Lean start` / `Pace` /
//! `Reliability`），优先读 `conversation_context_metrics` 注入快照缓存，缺失时退回首轮
//! prompt 估算并显式保留口径；绝不读 `cursor_account_usage`。

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::Connection;

use crate::behavior_health::{quantile_f64, score_source_context_health, SourceHealthInputs};
use crate::conversation::input_window;
use crate::domain::{
    cache_hit_rate, ConversationContextInjectionStatus, ConversationContextItem,
    ConversationContextKind, ConversationContextLayer, LeanStartMethod, PriceTable, Source,
    SourceContextHealthDto,
};
use crate::work_notes::CHARS_PER_TOKEN;

use super::behavior::{SessionCatalogMeta, UsageTurnRow};

const IMPLICIT_COMPACTION_MIN_PREV_TOKENS: i64 = 20_000;
const IMPLICIT_COMPACTION_DROP_RATIO: f64 = 0.60;

pub(super) struct InjectedSnapshotSummary {
    pub(super) injected_chars: u64,
    pub(super) mcp_chars: u64,
}

pub(super) struct ContextHealthScope<'a> {
    pub(super) scope_sessions: &'a BTreeSet<(String, String)>,
    pub(super) indexed_keys: &'a BTreeSet<(String, String)>,
    pub(super) usage_rows: &'a [UsageTurnRow],
    pub(super) catalog_meta: &'a BTreeMap<(String, String), SessionCatalogMeta>,
    pub(super) injected_metrics: &'a BTreeMap<(String, String), InjectedSnapshotSummary>,
    pub(super) cursor_models: &'a BTreeMap<String, String>,
    pub(super) mcp_calls_by_source: &'a BTreeMap<String, i64>,
    pub(super) windows: &'a PriceTable,
}

pub(super) fn load_scoped_context_metrics(
    conn: &Connection,
) -> Result<BTreeMap<(String, String), InjectedSnapshotSummary>, String> {
    let mut stmt = conn
        .prepare(
            r#"
            SELECT m.source, m.session_id, m.items_json
            FROM temp.behavior_scope sc
            JOIN conversation_context_metrics m
              ON m.source = sc.source AND m.session_id = sc.session_id
            "#,
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut out = BTreeMap::new();
    for row in rows {
        let (source, session_id, items_json) = row.map_err(|error| error.to_string())?;
        let Ok(items) = serde_json::from_str::<Vec<ConversationContextItem>>(&items_json) else {
            continue;
        };
        let mut injected_chars = 0_u64;
        let mut mcp_chars = 0_u64;
        for item in items {
            if item.layer != ConversationContextLayer::Injected {
                continue;
            }
            if item.kind == ConversationContextKind::McpServer
                && matches!(
                    item.injection_status,
                    Some(
                        ConversationContextInjectionStatus::Failed
                            | ConversationContextInjectionStatus::AuthRequired
                            | ConversationContextInjectionStatus::Disabled
                    )
                )
            {
                // ADR 0022：未连上的 MCP 不占上下文体积。
                continue;
            }
            let chars = item.char_count.unwrap_or(0);
            injected_chars = injected_chars.saturating_add(chars);
            if item.kind == ConversationContextKind::McpServer {
                mcp_chars = mcp_chars.saturating_add(chars);
            }
        }
        if injected_chars > 0 {
            out.insert(
                (source, session_id),
                InjectedSnapshotSummary {
                    injected_chars,
                    mcp_chars,
                },
            );
        }
    }
    Ok(out)
}

pub(super) fn load_scoped_cursor_models(
    conn: &Connection,
) -> Result<BTreeMap<String, String>, String> {
    let mut stmt = conn
        .prepare(
            r#"
            SELECT cs.session_id, cs.models_json
            FROM temp.behavior_scope sc
            JOIN cursor_sessions cs
              ON sc.source = 'cursor_agent' AND cs.session_id = sc.session_id
            "#,
        )
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?;
    let mut models = BTreeMap::new();
    for row in rows {
        let (session_id, models_json) = row.map_err(|error| error.to_string())?;
        if let Ok(list) = serde_json::from_str::<Vec<String>>(&models_json) {
            if let Some(first) = list.into_iter().find(|model| !model.trim().is_empty()) {
                models.entry(session_id).or_insert(first);
            }
        }
    }
    Ok(models)
}

#[derive(Default)]
struct SourceHealthAcc {
    session_count: i64,
    indexed_session_count: i64,
    total_tokens: i64,
    input_tokens: i64,
    cache_read_tokens: i64,
    cache_creation_tokens: i64,
    injected_start_ratios: Vec<f64>,
    first_turn_start_ratios: Vec<f64>,
    mcp_injected_shares: Vec<f64>,
    peak_fill_ratios: Vec<f64>,
    growth_per_turn_ratios: Vec<f64>,
    compaction_eligible_sessions: i64,
    compacted_sessions: i64,
    tool_calls: i64,
    tool_failures: i64,
}

pub(super) fn build_context_health(scope: &ContextHealthScope<'_>) -> Vec<SourceContextHealthDto> {
    let mut turns_by_session: BTreeMap<(&str, &str), Vec<&UsageTurnRow>> = BTreeMap::new();
    for row in scope.usage_rows {
        turns_by_session
            .entry((row.source.as_str(), row.session_id.as_str()))
            .or_default()
            .push(row);
    }

    let mut by_source: BTreeMap<String, SourceHealthAcc> = BTreeMap::new();
    for (source_slug, session_id) in scope.scope_sessions {
        if Source::parse(source_slug).is_none() {
            continue;
        }
        let acc = by_source.entry(source_slug.clone()).or_default();
        acc.session_count += 1;

        let key = (source_slug.clone(), session_id.clone());
        let is_indexed = scope.indexed_keys.contains(&key);
        let meta = scope.catalog_meta.get(&key);
        let mut explicit_compaction = false;
        if is_indexed {
            acc.indexed_session_count += 1;
            if let Some(stats) = meta.and_then(|row| row.stats) {
                acc.tool_calls += stats.tool_call_count;
                acc.tool_failures += stats.tool_failure_count;
                explicit_compaction = stats.compaction_count > 0;
            }
        }

        let turns = turns_by_session
            .get(&(source_slug.as_str(), session_id.as_str()))
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        let mut first_turn_model: Option<(&str, &str)> = None;
        let mut first_active_ratio: Option<f64> = None;
        let mut max_fill: Option<f64> = None;
        let mut prev_active: Option<i64> = None;
        let mut implicit_compaction = false;
        let mut active_turn_count = 0_usize;

        for turn in turns {
            acc.total_tokens += turn.total_tokens;
            acc.input_tokens += turn.input_tokens;
            acc.cache_read_tokens += turn.cache_read_tokens;
            acc.cache_creation_tokens += turn.cache_creation_tokens;

            if first_turn_model.is_none() && !turn.model.is_empty() {
                first_turn_model = Some((turn.model.as_str(), turn.provider.as_str()));
            }
            let active = turn
                .input_tokens
                .saturating_add(turn.cache_read_tokens)
                .saturating_add(turn.cache_creation_tokens);
            if active <= 0 {
                continue;
            }
            active_turn_count += 1;
            let max_input = input_window(&turn.model, &turn.provider, scope.windows);
            if let Some(max_in) = max_input {
                let fill = active as f64 / max_in as f64;
                if first_active_ratio.is_none() {
                    first_active_ratio = Some(fill);
                }
                max_fill = Some(max_fill.map_or(fill, |current| current.max(fill)));
                if let Some(prev) = prev_active {
                    if active > prev {
                        acc.growth_per_turn_ratios
                            .push((active - prev) as f64 / max_in as f64);
                    }
                }
            }
            if let Some(prev) = prev_active {
                if prev >= IMPLICIT_COMPACTION_MIN_PREV_TOKENS
                    && (active as f64) < (prev as f64) * IMPLICIT_COMPACTION_DROP_RATIO
                {
                    implicit_compaction = true;
                }
            }
            prev_active = Some(active);
        }

        if let Some(fill) = max_fill {
            acc.peak_fill_ratios.push(fill);
        }
        if let Some(ratio) = first_active_ratio {
            acc.first_turn_start_ratios.push(ratio);
        }
        if is_indexed || active_turn_count >= 2 {
            acc.compaction_eligible_sessions += 1;
            if explicit_compaction || implicit_compaction {
                acc.compacted_sessions += 1;
            }
        }

        if let Some(snapshot_summary) = scope.injected_metrics.get(&key) {
            acc.mcp_injected_shares
                .push(snapshot_summary.mcp_chars as f64 / snapshot_summary.injected_chars as f64);
            let session_window = first_turn_model
                .and_then(|(model, provider)| input_window(model, provider, scope.windows))
                .or_else(|| {
                    meta.filter(|row| !row.model.is_empty())
                        .and_then(|row| input_window(&row.model, "", scope.windows))
                })
                .or_else(|| {
                    (source_slug == "cursor_agent")
                        .then(|| scope.cursor_models.get(session_id))
                        .flatten()
                        .and_then(|model| input_window(model, "", scope.windows))
                });
            if let Some(max_in) = session_window {
                let est_tokens = snapshot_summary.injected_chars as f64 / CHARS_PER_TOKEN as f64;
                acc.injected_start_ratios.push(est_tokens / max_in as f64);
            }
        }
    }

    let mut results: Vec<(i64, SourceContextHealthDto)> = by_source
        .into_iter()
        .filter_map(|(source_slug, mut acc)| {
            let source = Source::parse(&source_slug)?;
            let cache_hit = cache_hit_rate(
                acc.cache_read_tokens,
                acc.cache_creation_tokens,
                acc.input_tokens,
            );
            let (lean_start_ratio, lean_start_method) = if !acc.injected_start_ratios.is_empty() {
                acc.injected_start_ratios.sort_by(|a, b| a.total_cmp(b));
                (
                    Some(quantile_f64(&acc.injected_start_ratios, 0.5)),
                    Some(LeanStartMethod::InjectedSnapshot),
                )
            } else if !acc.first_turn_start_ratios.is_empty() {
                acc.first_turn_start_ratios.sort_by(|a, b| a.total_cmp(b));
                (
                    Some(quantile_f64(&acc.first_turn_start_ratios, 0.5)),
                    Some(LeanStartMethod::FirstTurnPromptEstimate),
                )
            } else {
                (None, None)
            };
            let median_growth = if acc.growth_per_turn_ratios.is_empty() {
                None
            } else {
                acc.growth_per_turn_ratios.sort_by(|a, b| a.total_cmp(b));
                Some(quantile_f64(&acc.growth_per_turn_ratios, 0.5))
            };
            let p90_peak = if acc.peak_fill_ratios.is_empty() {
                None
            } else {
                acc.peak_fill_ratios.sort_by(|a, b| a.total_cmp(b));
                Some(quantile_f64(&acc.peak_fill_ratios, 0.9))
            };
            let compaction_rate = if acc.compaction_eligible_sessions > 0 {
                Some(acc.compacted_sessions as f64 / acc.compaction_eligible_sessions as f64)
            } else {
                None
            };
            let mcp_share = if acc.mcp_injected_shares.is_empty() {
                None
            } else {
                acc.mcp_injected_shares.sort_by(|a, b| a.total_cmp(b));
                Some(quantile_f64(&acc.mcp_injected_shares, 0.5))
            };
            let mcp_tool_calls = scope
                .mcp_calls_by_source
                .get(&source_slug)
                .copied()
                .unwrap_or(0);
            let total_tokens = acc.total_tokens;
            let dto = score_source_context_health(SourceHealthInputs {
                source,
                session_count: acc.session_count,
                indexed_session_count: acc.indexed_session_count,
                cache_hit_rate: cache_hit,
                lean_start_ratio,
                lean_start_method,
                median_growth_per_turn_ratio: median_growth,
                p90_peak_fill_ratio: p90_peak,
                compaction_session_rate: compaction_rate,
                tool_calls: acc.tool_calls,
                tool_failures: acc.tool_failures,
                mcp_share,
                mcp_tool_calls,
            });
            Some((total_tokens, dto))
        })
        .collect();

    results.sort_by(|a, b| {
        b.1.session_count
            .cmp(&a.1.session_count)
            .then_with(|| b.0.cmp(&a.0))
            .then_with(|| a.1.source.cmp(&b.1.source))
    });
    results.into_iter().map(|(_, dto)| dto).collect()
}
