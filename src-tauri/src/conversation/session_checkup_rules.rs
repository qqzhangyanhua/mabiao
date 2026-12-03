//! 会话体检的阈值判定。输入是已经读好的事件和用量，不访问数据库。

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use serde_json::Value as Json;

use crate::domain::{cache_hit_rate, SessionCheckupFinding, SessionCheckupKind};

const TOOL_LOOP_MIN: u32 = 5;
const ERROR_STREAK_MIN: u32 = 3;
const CACHE_TOKEN_MIN: i64 = 20_000;
const CACHE_HIT_MAX: f64 = 0.20;
const GAP_5M_SECS: i64 = 5 * 60;
const GAP_1H_SECS: i64 = 60 * 60;
const COST_MIN: f64 = 0.50;
const REASONING_MIN: i64 = 20_000;
const REASONING_SHARE_MIN: f64 = 0.60;
const TURN_MIN: u32 = 3;
const NOISE_SESSION_MIN: usize = 2;
const CLUE_5M: &str = "轮次间隔超过 5 分钟";
const CLUE_1H: &str = "轮次间隔超过 1 小时";

#[derive(Debug, Clone)]
pub(crate) struct CheckEvent {
    pub event_id: String,
    pub sequence: u32,
    pub kind: String,
    pub actor: Option<String>,
    pub name: Option<String>,
    pub occurred_at: Option<String>,
    pub tool_text: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct UsageSnap {
    pub input: i64,
    pub cache_read: i64,
    pub cache_creation: i64,
    pub reasoning: i64,
    pub total: i64,
    pub cost: Option<f64>,
}

pub(crate) fn find_tool_loops(
    source: &str,
    session_id: &str,
    title: &str,
    events: &[CheckEvent],
) -> Vec<SessionCheckupFinding> {
    let mut findings = Vec::new();
    let mut tool: Option<ToolStreak> = None;
    let mut errors: Option<ErrorStreak> = None;
    for event in events {
        if is_user_message(event) {
            flush_tool(&mut findings, source, session_id, title, tool.take());
            flush_errors(&mut findings, source, session_id, title, errors.take());
            continue;
        }
        if is_tool_error(event) {
            match &mut errors {
                Some(streak) => streak.count += 1,
                None => {
                    errors = Some(ErrorStreak {
                        count: 1,
                        event_id: event.event_id.clone(),
                        sequence: event.sequence,
                    });
                }
            }
        } else if errors.is_some() {
            flush_errors(&mut findings, source, session_id, title, errors.take());
        }
        if event.kind == "tool_call" {
            let Some(name) = event.name.as_deref().filter(|name| !name.is_empty()) else {
                continue;
            };
            let target = tool_target(event.tool_text.as_deref());
            match &mut tool {
                Some(streak) if streak.name == name && streak.target == target => streak.count += 1,
                Some(_) => {
                    flush_tool(&mut findings, source, session_id, title, tool.take());
                    tool = Some(ToolStreak::start(name, target, event));
                }
                None => tool = Some(ToolStreak::start(name, target, event)),
            }
        }
    }
    flush_tool(&mut findings, source, session_id, title, tool);
    flush_errors(&mut findings, source, session_id, title, errors);
    findings
}

pub(crate) fn find_cache_drop(
    source: &str,
    session_id: &str,
    title: &str,
    usage: &UsageSnap,
    events: &[CheckEvent],
) -> Option<SessionCheckupFinding> {
    let size = usage.input + usage.cache_read + usage.cache_creation;
    if size < CACHE_TOKEN_MIN {
        return None;
    }
    let rate = cache_hit_rate(usage.cache_read, usage.cache_creation, usage.input)?;
    if rate >= CACHE_HIT_MAX {
        return None;
    }
    let (clues, pin) = gap_clues(events);
    let mut summary = format!("输入加缓存 {size}，命中率 {:.0}%", rate * 100.0);
    for clue in &clues {
        summary.push('，');
        summary.push_str(clue);
    }
    Some(finding(
        SessionCheckupKind::CacheDrop,
        source,
        session_id,
        title,
        summary,
        pin,
        clues,
    ))
}

pub(crate) fn find_high_reasoning(
    source: &str,
    session_id: &str,
    title: &str,
    usage: &UsageSnap,
    events: &[CheckEvent],
) -> Option<SessionCheckupFinding> {
    let turns = events.iter().filter(|event| is_user_message(event)).count() as u32;
    if turns < TURN_MIN {
        return None;
    }
    if events.iter().any(|event| {
        event.kind == "tool_call" && event.name.as_deref().is_some_and(is_file_edit_tool)
    }) {
        return None;
    }
    let share = if usage.total <= 0 {
        return None;
    } else {
        usage.reasoning as f64 / usage.total as f64
    };
    if share < REASONING_SHARE_MIN {
        return None;
    }
    let cost_hit = usage.cost.is_some_and(|cost| cost >= COST_MIN);
    let reasoning_hit = usage.reasoning >= REASONING_MIN;
    if !cost_hit && !reasoning_hit {
        return None;
    }
    let cost = usage
        .cost
        .map(|cost| format!("费用 ${cost:.2}"))
        .unwrap_or_else(|| "费用未定价".to_string());
    Some(finding(
        SessionCheckupKind::HighReasoningZeroEdit,
        source,
        session_id,
        title,
        format!(
            "{cost}，推理 {}，占比 {:.0}%，{turns} 轮，没有文件写入",
            usage.reasoning,
            share * 100.0
        ),
        Pin {
            event_id: events.first().map(|event| event.event_id.clone()),
            sequence: events.first().map(|event| event.sequence),
            context_item_key: None,
        },
        Vec::new(),
    ))
}

pub(crate) fn rank_noise(rows: &[NoiseSighting]) -> Vec<SessionCheckupFinding> {
    rank_grouped(rows, true)
}

pub(crate) fn rank_unused(rows: &[NoiseSighting]) -> Vec<SessionCheckupFinding> {
    rank_grouped(rows, false)
}

fn rank_grouped(rows: &[NoiseSighting], noise: bool) -> Vec<SessionCheckupFinding> {
    let mut groups: BTreeMap<(String, String), Group> = BTreeMap::new();
    for row in rows {
        if noise && !row.injected && !row.called {
            continue;
        }
        let group = groups
            .entry((row.kind.clone(), row.label.clone()))
            .or_default();
        if row.injected {
            group
                .injected
                .insert((row.source.clone(), row.session_id.clone()));
        }
        if row.called {
            group
                .called
                .insert((row.source.clone(), row.session_id.clone()));
        }
        let replace = match &group.example {
            None => true,
            Some(current) => row_before(row, current),
        };
        if replace {
            group.example = Some(row.clone());
        }
    }
    let mut findings = Vec::new();
    for ((kind, label), group) in groups {
        let Some(example) = group.example else {
            continue;
        };
        if noise {
            if group.injected.len() < NOISE_SESSION_MIN || !group.called.is_empty() {
                continue;
            }
            findings.push(finding(
                SessionCheckupKind::ContextNoise,
                &example.source,
                &example.session_id,
                &example.session_title,
                format!("{label} 在 {} 场注入、0 次调用", group.injected.len()),
                Pin::key(format!("injected:{kind}:{}", example.item_id)),
                Vec::new(),
            ));
        } else if !group.injected.is_empty() {
            findings.push(finding(
                SessionCheckupKind::UnusedInstall,
                &example.source,
                &example.session_id,
                &example.session_title,
                format!("{label} 白装 {} 场", group.injected.len()),
                Pin::key(format!("on_disk_possible:{kind}:{}", example.item_id)),
                Vec::new(),
            ));
        }
    }
    findings
}

#[derive(Debug, Clone)]
pub(crate) struct NoiseSighting {
    pub kind: String,
    pub item_id: String,
    pub label: String,
    pub source: String,
    pub session_id: String,
    pub session_title: String,
    pub injected: bool,
    pub called: bool,
}

#[derive(Default)]
struct Group {
    injected: BTreeSet<(String, String)>,
    called: BTreeSet<(String, String)>,
    example: Option<NoiseSighting>,
}

fn row_before(row: &NoiseSighting, example: &NoiseSighting) -> bool {
    (row.source.as_str(), row.session_id.as_str())
        < (example.source.as_str(), example.session_id.as_str())
}

struct ToolStreak {
    name: String,
    target: String,
    count: u32,
    event_id: String,
    sequence: u32,
}

impl ToolStreak {
    fn start(name: &str, target: String, event: &CheckEvent) -> Self {
        Self {
            name: name.to_string(),
            target,
            count: 1,
            event_id: event.event_id.clone(),
            sequence: event.sequence,
        }
    }
}

struct ErrorStreak {
    count: u32,
    event_id: String,
    sequence: u32,
}

fn flush_tool(
    findings: &mut Vec<SessionCheckupFinding>,
    source: &str,
    session_id: &str,
    title: &str,
    streak: Option<ToolStreak>,
) {
    let Some(streak) = streak else { return };
    if streak.count < TOOL_LOOP_MIN {
        return;
    }
    let mut summary = format!("连续 {} 次调用 {}", streak.count, streak.name);
    if !streak.target.is_empty() {
        summary.push_str("，目标 ");
        summary.push_str(&display_target(&streak.target));
    }
    findings.push(finding(
        SessionCheckupKind::ToolLoop,
        source,
        session_id,
        title,
        summary,
        Pin::event(streak.event_id, streak.sequence),
        Vec::new(),
    ));
}

fn flush_errors(
    findings: &mut Vec<SessionCheckupFinding>,
    source: &str,
    session_id: &str,
    title: &str,
    streak: Option<ErrorStreak>,
) {
    let Some(streak) = streak else { return };
    if streak.count < ERROR_STREAK_MIN {
        return;
    }
    findings.push(finding(
        SessionCheckupKind::ToolLoop,
        source,
        session_id,
        title,
        format!("连续 {} 次工具执行错误", streak.count),
        Pin::event(streak.event_id, streak.sequence),
        Vec::new(),
    ));
}

fn is_user_message(event: &CheckEvent) -> bool {
    event.kind == "message" && event.actor.as_deref() == Some("user")
}

fn is_tool_error(event: &CheckEvent) -> bool {
    event.kind == "error" && event.actor.as_deref() == Some("tool")
}

fn tool_target(text: Option<&str>) -> String {
    let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
        return String::new();
    };
    if let Ok(value) = serde_json::from_str::<Json>(text) {
        for key in [
            "file_path",
            "filePath",
            "path",
            "target_file",
            "notebook_path",
            "command",
        ] {
            if let Some(found) = value.get(key).and_then(Json::as_str) {
                return found.trim().to_string();
            }
        }
        return String::new();
    }
    text.lines()
        .next()
        .unwrap_or("")
        .trim()
        .chars()
        .take(200)
        .collect()
}

fn display_target(target: &str) -> String {
    target.chars().take(80).collect()
}

pub(crate) fn is_file_edit_tool(name: &str) -> bool {
    let leaf = name.rsplit("__").next().unwrap_or(name);
    let normalized: String = leaf
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .flat_map(|ch| ch.to_lowercase())
        .collect();
    "write,edit,multiedit,strreplace,applypatch,notebookedit,editnotebook"
        .split(',')
        .chain("writefile,searchreplace,createfile,deletefile,editfile".split(','))
        .any(|tool| tool == normalized)
}

fn gap_clues(events: &[CheckEvent]) -> (Vec<String>, Pin) {
    let turns: Vec<&CheckEvent> = events
        .iter()
        .filter(|event| is_user_message(event))
        .collect();
    let mut over_5m = false;
    let mut over_1h = false;
    let mut pin = Pin::none();
    for pair in turns.windows(2) {
        let gap = gap_seconds(pair[0], pair[1]);
        if gap > GAP_5M_SECS {
            over_5m = true;
            if pin.event_id.is_none() {
                pin = Pin::event(pair[1].event_id.clone(), pair[1].sequence);
            }
        }
        if gap > GAP_1H_SECS {
            over_1h = true;
        }
    }
    let mut clues = Vec::new();
    if over_5m {
        clues.push(CLUE_5M.to_string());
    }
    if over_1h {
        clues.push(CLUE_1H.to_string());
    }
    (clues, pin)
}

fn gap_seconds(left: &CheckEvent, right: &CheckEvent) -> i64 {
    let (Some(start), Some(end)) = (left.occurred_at.as_deref(), right.occurred_at.as_deref())
    else {
        return 0;
    };
    let (Ok(start), Ok(end)) = (
        DateTime::parse_from_rfc3339(start),
        DateTime::parse_from_rfc3339(end),
    ) else {
        return 0;
    };
    (end.with_timezone(&Utc) - start.with_timezone(&Utc)).num_seconds()
}

struct Pin {
    event_id: Option<String>,
    sequence: Option<u32>,
    context_item_key: Option<String>,
}

impl Pin {
    fn none() -> Self {
        Self {
            event_id: None,
            sequence: None,
            context_item_key: None,
        }
    }

    fn event(event_id: String, sequence: u32) -> Self {
        Self {
            event_id: Some(event_id),
            sequence: Some(sequence),
            context_item_key: None,
        }
    }

    fn key(context_item_key: String) -> Self {
        Self {
            event_id: None,
            sequence: None,
            context_item_key: Some(context_item_key),
        }
    }
}

fn finding(
    kind: SessionCheckupKind,
    source: &str,
    session_id: &str,
    title: &str,
    summary: String,
    pin: Pin,
    clues: Vec<String>,
) -> SessionCheckupFinding {
    SessionCheckupFinding {
        kind,
        source: source.to_string(),
        session_id: session_id.to_string(),
        session_title: title.to_string(),
        summary,
        event_id: pin.event_id,
        event_sequence: pin.sequence,
        context_item_key: pin.context_item_key,
        clues,
    }
}
