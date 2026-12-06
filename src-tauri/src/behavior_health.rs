//! 行为画像与上下文健康纯计算模块。
//!
//! 保持纯函数与零数据库依赖，供索引汇总、查询聚合与单元测试共用。

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Utc};
use serde_json::Value;

use crate::domain::{
    BehaviorHistogramBinDto, BehaviorHistogramDto, BehaviorToolCategory, BehaviorToolWeekDto,
    ContextHealthTag, LeanStartMethod, Source, SourceContextHealthDto,
};

const WEIGHT_CACHE: f64 = 0.30;
const WEIGHT_LEAN_START: f64 = 0.25;
const WEIGHT_PACE: f64 = 0.25;
const WEIGHT_RELIABILITY: f64 = 0.20;
const TREND_WEEKS: usize = 16;

/// 从 `tool_call` 事件的 `(name, text)` 中提取规范化 Skill 名。
///
/// 识别四类证据：
/// 1. `Skill` 工具的 JSON `input`（`skill` / `skill_name` / `name`）或纯文本参数；
/// 2. 工具名或正文的 `Skill: <id>` 字面前缀；
/// 3. 工具参数中引用的 `.../<skill>/SKILL.md` 路径（归一化为父目录名）。
pub(crate) fn extract_skill_name(tool_name: &str, text: Option<&str>) -> Option<String> {
    if tool_name.eq_ignore_ascii_case("skill") {
        if let Some(id) = skill_from_tool_payload(text) {
            return Some(id);
        }
    }
    if let Some(id) = literal_skill_prefix(tool_name) {
        return Some(id);
    }
    let text = text?;
    if let Some(id) = literal_skill_prefix(text) {
        return Some(id);
    }
    skill_from_skill_md_path(text)
}

fn skill_from_tool_payload(text: Option<&str>) -> Option<String> {
    let trimmed = text?.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('{') {
        if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
            for key in ["skill", "skill_name", "name"] {
                if let Some(found) = value.get(key).and_then(Value::as_str) {
                    if let Some(normalized) = normalize_skill_token(found) {
                        return Some(normalized);
                    }
                }
            }
            if let Some(input) = value.get("input") {
                for key in ["skill", "skill_name", "name"] {
                    if let Some(found) = input.get(key).and_then(Value::as_str) {
                        if let Some(normalized) = normalize_skill_token(found) {
                            return Some(normalized);
                        }
                    }
                }
            }
            return None;
        }
    }
    if let Some(prefixed) = literal_skill_prefix(trimmed) {
        return Some(prefixed);
    }
    if let Some(path_skill) = skill_from_skill_md_path(trimmed) {
        return Some(path_skill);
    }
    normalize_skill_token(trimmed)
}

fn literal_skill_prefix(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    for prefix in ["Skill:", "skill:", "SKILL:"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            let line = rest.lines().next().unwrap_or(rest);
            return normalize_skill_token(line);
        }
    }
    None
}

fn skill_from_skill_md_path(raw: &str) -> Option<String> {
    let index = raw.find("SKILL.md")?;
    let start = raw[..index]
        .rfind(|ch: char| {
            ch.is_whitespace()
                || matches!(
                    ch,
                    '"' | '\'' | ',' | '{' | '}' | '(' | ')' | '[' | ']' | ';'
                )
        })
        .map(|pos| pos + 1)
        .unwrap_or(0);
    let end = index + "SKILL.md".len();
    let token = raw[start..end].trim_matches(|ch: char| matches!(ch, '"' | '\'' | ','));
    let normalized = token.replace('\\', "/");
    let parts: Vec<&str> = normalized
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() < 2 {
        return None;
    }
    normalize_skill_token(parts[parts.len() - 2])
}

fn normalize_skill_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches(|ch: char| matches!(ch, '"' | '\''));
    let cleaned = trimmed.strip_prefix('/').unwrap_or(trimmed).trim();
    if cleaned.is_empty()
        || cleaned.eq_ignore_ascii_case("skill")
        || cleaned == "."
        || cleaned == ".."
    {
        return None;
    }
    Some(cleaned.to_string())
}

/// 跨 39 个来源的 9 大工具类别归类器。
pub(crate) fn classify_tool_category(name: &str) -> BehaviorToolCategory {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return BehaviorToolCategory::Other;
    }
    if is_mcp_tool_name(trimmed) {
        return BehaviorToolCategory::Mcp;
    }
    let normalized: String = trimmed
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .flat_map(|ch| ch.to_lowercase())
        .collect();
    match normalized.as_str() {
        "read" | "readfile" | "viewfile" | "view" | "cat" | "notebookread" | "readnotebook"
        | "readlints" | "listdir" | "listfiles" | "ls" | "readresource" | "getfile"
        | "openfile" | "inspectfile" => BehaviorToolCategory::Read,

        "edit"
        | "editfile"
        | "write"
        | "writefile"
        | "writetofile"
        | "strreplace"
        | "strreplaceeditor"
        | "multiedit"
        | "replacefilecontent"
        | "multireplacefilecontent"
        | "applypatch"
        | "patch"
        | "createfile"
        | "deletefile"
        | "delete"
        | "removefile"
        | "notebookedit"
        | "editnotebook"
        | "inserteditintofile"
        | "updatefile"
        | "rewritefile"
        | "searchreplace" => BehaviorToolCategory::Write,

        "grep"
        | "grepsearch"
        | "grepfiles"
        | "glob"
        | "rg"
        | "ripgrep"
        | "find"
        | "findfiles"
        | "findbyname"
        | "filesearch"
        | "searchfiles"
        | "semanticsearch"
        | "codebasesearch"
        | "searchconversations"
        | "listcodedefinitionnames"
        | "viewfileoutline"
        | "viewcodeitem"
        | "findreferences"
        | "gotodefinition"
        | "symbols" => BehaviorToolCategory::Search,

        "bash" | "shell" | "shellcommand" | "execcommand" | "runcommand" | "runterminalcmd"
        | "executecommand" | "terminal" | "awaitshell" | "await" | "writestdin"
        | "commandstatus" | "sendcommandinput" | "sh" | "zsh" | "powershell" | "cmd" | "gh"
        | "git" | "computerbash" => BehaviorToolCategory::Shell,

        "webfetch" | "websearch" | "searchweb" | "readurlcontent" | "fetchurl" | "fetch"
        | "browser" | "navigate" | "openurl" | "curl" | "httprequest" | "web" => {
            BehaviorToolCategory::Web
        }

        "task"
        | "agent"
        | "subagent"
        | "spawnagent"
        | "invokesubagent"
        | "definesubagent"
        | "managesubagents"
        | "sendmessage"
        | "waitagent"
        | "closeagent"
        | "forkagent"
        | "delegate"
        | "dispatchagent"
        | "callsubagent"
        | "askuserquestion"
        | "askquestion"
        | "requestuserinput"
        | "askfollowupquestion"
        | "swarm" => BehaviorToolCategory::Agent,

        "todowrite" | "todoread" | "todo" | "updateplan" | "writeplan" | "enterplanmode"
        | "exitplanmode" | "updatesteps" | "taskcreate" | "taskupdate" | "tasklist" | "taskget"
        | "taskoutput" | "taskstop" | "skill" | "loadskill" | "switchmode"
        | "attemptcompletion" | "planmoderespond" => BehaviorToolCategory::Plan,

        "callmcptool" | "listmcpresources" | "readmcpresource" | "listresources" => {
            BehaviorToolCategory::Mcp
        }

        _ => {
            if normalized.starts_with("mcp") {
                BehaviorToolCategory::Mcp
            } else if normalized.contains("grep")
                || normalized.contains("search")
                || normalized.contains("glob")
            {
                BehaviorToolCategory::Search
            } else if normalized.contains("shell")
                || normalized.contains("bash")
                || normalized.contains("terminal")
            {
                BehaviorToolCategory::Shell
            } else if normalized.contains("fetch")
                || normalized.contains("browser")
                || normalized.contains("url")
            {
                BehaviorToolCategory::Web
            } else {
                BehaviorToolCategory::Other
            }
        }
    }
}

fn is_mcp_tool_name(name: &str) -> bool {
    if name.starts_with("mcp__") || name.starts_with("mcp_") {
        return true;
    }
    if let Some((server, tool)) = name.split_once("__") {
        if !server.is_empty() && !tool.is_empty() {
            return true;
        }
    }
    false
}

pub(crate) fn build_message_histogram(values: &[i64]) -> BehaviorHistogramDto {
    let specs = [
        ("m_le_5", "≤ 5"),
        ("m_6_15", "6–15"),
        ("m_16_30", "16–30"),
        ("m_31_60", "31–60"),
        ("m_61_120", "61–120"),
        ("m_gt_120", "> 120"),
    ];
    let mut counts = [0_i64; 6];
    let mut floats = Vec::with_capacity(values.len());
    for &value in values {
        let clamped = value.max(0);
        let bucket = match clamped {
            0..=5 => 0,
            6..=15 => 1,
            16..=30 => 2,
            31..=60 => 3,
            61..=120 => 4,
            _ => 5,
        };
        counts[bucket] += 1;
        floats.push(clamped as f64);
    }
    finish_histogram(specs, counts, floats)
}

pub(crate) fn build_active_duration_histogram(minutes: &[f64]) -> BehaviorHistogramDto {
    let specs = [
        ("d_lt_2m", "< 2m"),
        ("d_2_5m", "2–5m"),
        ("d_5_15m", "5–15m"),
        ("d_15_30m", "15–30m"),
        ("d_30_60m", "30–60m"),
        ("d_ge_60m", "≥ 60m"),
    ];
    let mut counts = [0_i64; 6];
    let mut floats = Vec::with_capacity(minutes.len());
    for &value in minutes {
        if !value.is_finite() {
            continue;
        }
        let mins = value.max(0.0);
        let bucket = if mins < 2.0 {
            0
        } else if mins < 5.0 {
            1
        } else if mins < 15.0 {
            2
        } else if mins < 30.0 {
            3
        } else if mins < 60.0 {
            4
        } else {
            5
        };
        counts[bucket] += 1;
        floats.push(mins);
    }
    finish_histogram(specs, counts, floats)
}

pub(crate) fn build_autonomy_histogram(ratios: &[f64]) -> BehaviorHistogramDto {
    let specs = [
        ("a_0", "0"),
        ("a_0_1", "0–1"),
        ("a_1_3", "1–3"),
        ("a_3_8", "3–8"),
        ("a_8_20", "8–20"),
        ("a_gt_20", "> 20"),
    ];
    let mut counts = [0_i64; 6];
    let mut floats = Vec::with_capacity(ratios.len());
    for &value in ratios {
        if !value.is_finite() {
            continue;
        }
        let ratio = value.max(0.0);
        let bucket = if ratio <= 0.0 {
            0
        } else if ratio <= 1.0 {
            1
        } else if ratio <= 3.0 {
            2
        } else if ratio <= 8.0 {
            3
        } else if ratio <= 20.0 {
            4
        } else {
            5
        };
        counts[bucket] += 1;
        floats.push(ratio);
    }
    finish_histogram(specs, counts, floats)
}

fn finish_histogram(
    specs: [(&str, &str); 6],
    counts: [i64; 6],
    mut values: Vec<f64>,
) -> BehaviorHistogramDto {
    let sample_count: i64 = counts.iter().sum();
    let max_count = counts.iter().copied().max().unwrap_or(0);
    let bins = specs
        .into_iter()
        .zip(counts)
        .map(|((key, label), count)| BehaviorHistogramBinDto {
            key: key.to_string(),
            label: label.to_string(),
            count,
            is_mode: max_count > 0 && count == max_count,
        })
        .collect();
    let median = if values.is_empty() {
        None
    } else {
        values.sort_by(|a, b| a.total_cmp(b));
        Some(quantile_f64(&values, 0.5))
    };
    BehaviorHistogramDto {
        bins,
        sample_count,
        median,
    }
}

pub(crate) fn quantile_f64(sorted: &[f64], q: f64) -> f64 {
    debug_assert!(!sorted.is_empty());
    let last = sorted.len() - 1;
    if last == 0 {
        return sorted[0];
    }
    let pos = q * last as f64;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - lo as f64;
    sorted[lo] + (sorted[hi] - sorted[lo]) * frac
}

/// 生成近 16 周的工具类别堆叠趋势。锚点优先取筛选结束周，否则取最新工具会话周，
/// 避免历史夹具或离线窗口被当前系统日期裁空。
pub(crate) fn build_tool_trend_weeks(
    entries: &[(DateTime<Utc>, BehaviorToolCategory, i64)],
    anchor_to: Option<DateTime<Utc>>,
) -> Vec<BehaviorToolWeekDto> {
    if entries.is_empty() {
        return Vec::new();
    }
    let anchor = anchor_to
        .or_else(|| entries.iter().map(|(at, _, _)| *at).max())
        .map(local_week_monday);
    let Some(anchor_monday) = anchor else {
        return Vec::new();
    };
    let start_monday = anchor_monday - Duration::weeks((TREND_WEEKS - 1) as i64);
    let mut weeks: BTreeMap<NaiveDate, BehaviorToolWeekDto> = BTreeMap::new();
    for offset in 0..TREND_WEEKS {
        let monday = start_monday + Duration::weeks(offset as i64);
        weeks.insert(
            monday,
            BehaviorToolWeekDto {
                week: iso_week_key(monday),
                total_calls: 0,
                categories: BTreeMap::new(),
            },
        );
    }
    let mut any_in_window = false;
    for &(at, category, calls) in entries {
        if calls <= 0 {
            continue;
        }
        let monday = local_week_monday(at);
        if let Some(bucket) = weeks.get_mut(&monday) {
            any_in_window = true;
            bucket.total_calls += calls;
            *bucket
                .categories
                .entry(category.as_str().to_string())
                .or_default() += calls;
        }
    }
    if !any_in_window {
        return Vec::new();
    }
    weeks.into_values().collect()
}

fn local_week_monday(at: DateTime<Utc>) -> NaiveDate {
    let date = at.with_timezone(&Local).date_naive();
    let offset = i64::from(date.weekday().num_days_from_monday());
    date - Duration::days(offset)
}

fn iso_week_key(monday: NaiveDate) -> String {
    let iso = monday.iso_week();
    format!("{:04}-W{:02}", iso.year(), iso.week())
}

pub(crate) struct SourceHealthInputs {
    pub source: Source,
    pub session_count: i64,
    pub indexed_session_count: i64,
    pub cache_hit_rate: Option<f64>,
    pub lean_start_ratio: Option<f64>,
    pub lean_start_method: Option<LeanStartMethod>,
    pub median_growth_per_turn_ratio: Option<f64>,
    pub p90_peak_fill_ratio: Option<f64>,
    pub compaction_session_rate: Option<f64>,
    pub tool_calls: i64,
    pub tool_failures: i64,
    pub mcp_share: Option<f64>,
    pub mcp_tool_calls: i64,
}

/// 按来源计算 4 维上下文健康评分与确定性行为标签。
///
/// 缺失任一维度时仅对可用维度按基准权重重归一化，绝不判 0 分；4 维全缺时总分为 `None`。
pub(crate) fn score_source_context_health(input: SourceHealthInputs) -> SourceContextHealthDto {
    let cache_score = input
        .cache_hit_rate
        .filter(|rate| rate.is_finite())
        .map(|rate| (rate * 100.0).clamp(0.0, 100.0));

    let lean_start_score = input
        .lean_start_ratio
        .filter(|ratio| ratio.is_finite())
        .map(|ratio| ((0.45 - ratio.max(0.0)) / 0.40 * 100.0).clamp(0.0, 100.0));

    let pace_score = compute_pace_score(
        input.p90_peak_fill_ratio,
        input.median_growth_per_turn_ratio,
    );

    let tool_failure_rate = if input.tool_calls > 0 {
        Some((input.tool_failures.max(0) as f64 / input.tool_calls as f64).min(1.0))
    } else {
        None
    };
    let reliability_score =
        tool_failure_rate.map(|rate| ((0.25 - rate) / 0.25 * 100.0).clamp(0.0, 100.0));

    let dimensions = [
        (cache_score, WEIGHT_CACHE),
        (lean_start_score, WEIGHT_LEAN_START),
        (pace_score, WEIGHT_PACE),
        (reliability_score, WEIGHT_RELIABILITY),
    ];
    let mut weight_sum = 0.0;
    let mut weighted_score = 0.0;
    let mut available_dimensions = 0_u8;
    for (score, weight) in dimensions {
        if let Some(score) = score {
            available_dimensions += 1;
            weight_sum += weight;
            weighted_score += score * weight;
        }
    }
    let overall_score = if weight_sum > 0.0 {
        Some((weighted_score / weight_sum).clamp(0.0, 100.0))
    } else {
        None
    };

    let tags = derive_health_tags(&input, tool_failure_rate);

    SourceContextHealthDto {
        source: input.source.as_str().to_string(),
        application: input.source.application_name().to_string(),
        session_count: input.session_count,
        indexed_session_count: input.indexed_session_count,
        overall_score,
        available_dimensions,
        total_dimensions: 4,
        cache_score,
        cache_hit_rate: input.cache_hit_rate,
        lean_start_score,
        lean_start_ratio: input.lean_start_ratio,
        lean_start_method: lean_start_score.and(input.lean_start_method),
        pace_score,
        median_growth_per_turn_ratio: input.median_growth_per_turn_ratio,
        p90_peak_fill_ratio: input.p90_peak_fill_ratio,
        compaction_session_rate: input.compaction_session_rate,
        reliability_score,
        tool_failure_rate,
        mcp_share: input.mcp_share,
        tags,
    }
}

fn compute_pace_score(
    p90_peak_fill_ratio: Option<f64>,
    median_growth_per_turn_ratio: Option<f64>,
) -> Option<f64> {
    let peak = p90_peak_fill_ratio.filter(|value| value.is_finite())?;
    let peak_score = ((1.0 - peak.max(0.0)) / 0.60 * 100.0).clamp(0.0, 100.0);
    match median_growth_per_turn_ratio.filter(|value| value.is_finite()) {
        Some(growth) => {
            let growth_score = ((0.10 - growth.max(0.0)) / 0.09 * 100.0).clamp(0.0, 100.0);
            Some((0.60 * peak_score + 0.40 * growth_score).clamp(0.0, 100.0))
        }
        None => Some(peak_score),
    }
}

fn derive_health_tags(
    input: &SourceHealthInputs,
    tool_failure_rate: Option<f64>,
) -> Vec<ContextHealthTag> {
    let mut tags = Vec::new();
    if let Some(hit) = input.cache_hit_rate {
        if hit >= 0.70 {
            tags.push(ContextHealthTag::CacheFriendly);
        } else if hit < 0.35 {
            tags.push(ContextHealthTag::CacheMisses);
        }
    }
    if input.lean_start_ratio.is_some_and(|ratio| ratio >= 0.20) {
        tags.push(ContextHealthTag::HeavyStart);
    }
    let mcp_injected_heavy = input.mcp_share.is_some_and(|share| share >= 0.35);
    let mcp_call_heavy = input.mcp_tool_calls >= 5
        && input.tool_calls > 0
        && (input.mcp_tool_calls as f64 / input.tool_calls as f64) >= 0.25;
    if mcp_injected_heavy || mcp_call_heavy {
        tags.push(ContextHealthTag::McpHeavy);
    }
    if input
        .median_growth_per_turn_ratio
        .is_some_and(|growth| growth >= 0.06)
    {
        tags.push(ContextHealthTag::FillsFast);
    }
    if input.p90_peak_fill_ratio.is_some_and(|peak| peak >= 0.80) {
        tags.push(ContextHealthTag::RunsNearFull);
    }
    if input
        .compaction_session_rate
        .is_some_and(|rate| rate >= 0.20)
    {
        tags.push(ContextHealthTag::Compacts);
    }
    if let Some(rate) = tool_failure_rate {
        if input.tool_calls >= 5 && rate <= 0.03 {
            tags.push(ContextHealthTag::Steady);
        } else if input.tool_calls >= 5 && rate >= 0.15 {
            tags.push(ContextHealthTag::Flaky);
        }
    }
    tags
}
