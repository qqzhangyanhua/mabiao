//! Stage 2 硬核排障三幕剧（`debug_story`）确定性候选蒸馏引擎（ADR 0039）。
//!
//! 基于多轮报错（起因）/ 定位转向（转折）/ 修复收敛（破局）信号打分挑选最具代表性的排障会话，
//! 输出无代码块且成对脱敏的三幕摘录与收官短评枚举 ID；无合格排障会话时返回 `None`。

use std::collections::BTreeMap;

use crate::domain::{
    ReportDebugAct, ReportDebugActKind, ReportDebugStoryDto, ReportDebugVerdictId,
};

use super::distill::{
    project_redacted_fields, redact_and_truncate_excerpt, score_signal_patterns,
    strip_code_for_excerpt,
};
use super::SemanticSessionCard;

const MIN_TURNS_FOR_DEBUG_STORY: usize = 3;
const MAX_ACT_EXCERPT_CHARS: usize = 136;
const MIN_ACT_EXCERPT_CHARS: usize = 6;
const MIN_TOTAL_SESSION_DEBUG_SCORE: u32 = 8;

const ERROR_SIGNALS: &[(&str, u32)] = &[
    ("stack trace", 3),
    ("traceback", 3),
    ("segfault", 3),
    ("deadlock", 3),
    ("econnrefused", 3),
    ("panic", 3),
    ("panicked", 3),
    ("crash", 3),
    ("crashed", 3),
    ("exception", 2),
    ("typeerror", 3),
    ("referenceerror", 3),
    ("syntaxerror", 3),
    ("null pointer", 3),
    ("cannot read", 2),
    ("undefined is not", 3),
    ("build failed", 3),
    ("test failed", 3),
    ("compilation failed", 3),
    ("failed with", 2),
    ("timeout", 2),
    ("timed out", 2),
    ("500", 2),
    ("http 500", 3),
    ("http 403", 2),
    ("http 401", 2),
    ("oom", 3),
    ("memory leak", 3),
    ("error", 2),
    ("failed", 2),
    ("broken", 2),
    ("bug", 2),
    ("报错", 3),
    ("崩溃", 3),
    ("死锁", 3),
    ("内存泄漏", 3),
    ("空指针", 3),
    ("编译失败", 3),
    ("编译不过", 3),
    ("测试红了", 3),
    ("单测失败", 3),
    ("跑不通", 3),
    ("卡死", 3),
    ("挂了", 2),
    ("异常", 2),
    ("失败", 2),
    ("超时", 2),
    ("不生效", 2),
    ("找不到", 2),
    ("打不开", 2),
    ("越界", 2),
    ("出错", 2),
];

const TWIST_SIGNALS: &[(&str, u32)] = &[
    ("root cause", 3),
    ("turns out", 3),
    ("actually", 2),
    ("still failing", 3),
    ("still fails", 3),
    ("same error", 3),
    ("another error", 3),
    ("still broken", 3),
    ("reproduce", 2),
    ("bisect", 3),
    ("narrow down", 2),
    ("found that", 2),
    ("suspect", 2),
    ("check why", 2),
    ("trace", 2),
    ("debug", 2),
    ("log", 1),
    ("why", 1),
    ("wait", 1),
    ("问题出在", 3),
    ("原来是", 3),
    ("根因", 3),
    ("还是报错", 3),
    ("依然报错", 3),
    ("依然失败", 3),
    ("还是失败", 3),
    ("换个思路", 3),
    ("不是这个", 2),
    ("排查", 2),
    ("排障", 2),
    ("定位", 2),
    ("复现", 2),
    ("发现", 2),
    ("原因", 2),
    ("日志", 2),
    ("怪不得", 2),
    ("为什么", 1),
    ("等等", 1),
];

const RESOLUTION_SIGNALS: &[(&str, u32)] = &[
    ("all tests pass", 3),
    ("tests pass", 3),
    ("passed", 2),
    ("all green", 3),
    ("works now", 3),
    ("worked", 2),
    ("resolved", 3),
    ("fixed", 3),
    ("solved", 3),
    ("that did it", 3),
    ("no longer", 2),
    ("workaround", 2),
    ("fix", 2),
    ("patch", 2),
    ("switch to", 2),
    ("change to", 1),
    ("修好了", 3),
    ("解决了", 3),
    ("全绿", 3),
    ("绿了", 3),
    ("通过了", 3),
    ("跑通了", 3),
    ("破案了", 3),
    ("不再报错", 3),
    ("生效了", 2),
    ("正常了", 2),
    ("搞定", 2),
    ("修复", 2),
    ("没问题了", 2),
    ("可以了", 1),
    ("改成", 1),
    ("改用", 2),
];

struct ScoredTurn {
    index: usize,
    clean_excerpt: String,
    error_score: u32,
    twist_score: u32,
    resolution_score: u32,
}

struct DebugCandidate<'a> {
    card: &'a SemanticSessionCard,
    score: u32,
    error_signal_count: u32,
    twist_total: u32,
    act_setup: (usize, String),
    act_twist: (usize, String),
    act_resolution: (usize, String),
}

/// 从有效会话卡中挑出最具代表性的多轮排障会话并组装确定性三幕剧；无合格候选时返回 `None`。
pub(crate) fn analyze_debug_story(
    sessions: &[SemanticSessionCard],
    project_aliases: &BTreeMap<String, String>,
) -> Option<ReportDebugStoryDto> {
    let mut candidates: Vec<DebugCandidate<'_>> = sessions
        .iter()
        .filter_map(evaluate_session_candidate)
        .collect();
    if candidates.is_empty() {
        return None;
    }

    let candidate_count = u32::try_from(candidates.len()).unwrap_or(u32::MAX);
    candidates.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.error_signal_count.cmp(&a.error_signal_count))
            .then_with(|| b.card.turns.len().cmp(&a.card.turns.len()))
            .then_with(|| a.card.source.cmp(&b.card.source))
            .then_with(|| a.card.session_id.cmp(&b.card.session_id))
    });

    let best = candidates.into_iter().next()?;
    let turn_count = u32::try_from(best.card.turns.len()).unwrap_or(u32::MAX);
    let verdict_id = classify_verdict(best.card.local_hour, turn_count, best.twist_total);

    let (project, project_alias) =
        project_redacted_fields(best.card.primary_project(), project_aliases);

    let acts = vec![
        ReportDebugAct {
            kind: ReportDebugActKind::Setup,
            turn_index: u32::try_from(best.act_setup.0 + 1).unwrap_or(u32::MAX),
            excerpt: redact_and_truncate_excerpt(
                &best.act_setup.1,
                MAX_ACT_EXCERPT_CHARS,
                project_aliases,
            ),
        },
        ReportDebugAct {
            kind: ReportDebugActKind::Twist,
            turn_index: u32::try_from(best.act_twist.0 + 1).unwrap_or(u32::MAX),
            excerpt: redact_and_truncate_excerpt(
                &best.act_twist.1,
                MAX_ACT_EXCERPT_CHARS,
                project_aliases,
            ),
        },
        ReportDebugAct {
            kind: ReportDebugActKind::Resolution,
            turn_index: u32::try_from(best.act_resolution.0 + 1).unwrap_or(u32::MAX),
            excerpt: redact_and_truncate_excerpt(
                &best.act_resolution.1,
                MAX_ACT_EXCERPT_CHARS,
                project_aliases,
            ),
        },
    ];

    Some(ReportDebugStoryDto {
        date: best.card.local_date.clone(),
        source: best.card.source.clone(),
        project,
        project_alias,
        turn_count,
        error_signal_count: best.error_signal_count,
        verdict_id,
        acts,
        candidate_count,
    })
}

fn evaluate_session_candidate(card: &SemanticSessionCard) -> Option<DebugCandidate<'_>> {
    if card.turns.len() < MIN_TURNS_FOR_DEBUG_STORY {
        return None;
    }

    let scored_turns: Vec<ScoredTurn> = card
        .turns
        .iter()
        .enumerate()
        .filter_map(|(index, turn)| {
            // 保留完整无代码文本供后续先脱敏再截断，防止截断把项目名/邮箱/IP 从中间切开。
            let clean_excerpt = strip_code_for_excerpt(turn);
            if clean_excerpt.chars().count() < MIN_ACT_EXCERPT_CHARS {
                return None;
            }
            let lowered = clean_excerpt.to_ascii_lowercase();
            Some(ScoredTurn {
                index,
                error_score: signal_score(&clean_excerpt, &lowered, ERROR_SIGNALS),
                twist_score: signal_score(&clean_excerpt, &lowered, TWIST_SIGNALS),
                resolution_score: signal_score(&clean_excerpt, &lowered, RESOLUTION_SIGNALS),
                clean_excerpt,
            })
        })
        .collect();

    if scored_turns.len() < MIN_TURNS_FOR_DEBUG_STORY {
        return None;
    }

    let error_turns: u32 = scored_turns
        .iter()
        .filter(|turn| turn.error_score >= 2)
        .count() as u32;
    if error_turns == 0 {
        return None;
    }

    // 第一幕（起因）：在至少留出后续两幕的位置中，选报错信号最强且尽量靠前的轮次。
    let setup_pos = (0..=scored_turns.len() - 3)
        .filter(|&pos| scored_turns[pos].error_score >= 2)
        .max_by(|&a, &b| {
            scored_turns[a]
                .error_score
                .cmp(&scored_turns[b].error_score)
                .then_with(|| b.cmp(&a))
        })?;

    // 第三幕（破局）：必须包含明确修复/收敛信号，避免将未解决会话的末轮误标为破局。
    let resolution_pos = ((setup_pos + 2)..scored_turns.len())
        .filter(|&pos| scored_turns[pos].resolution_score > 0)
        .max_by(|&a, &b| {
            scored_turns[a]
                .resolution_score
                .cmp(&scored_turns[b].resolution_score)
                .then_with(|| a.cmp(&b))
        })?;

    // 第二幕（转折）：严格落在第一幕与第三幕之间，选定位/转向/再次报错信号最强的轮次。
    let twist_pos = ((setup_pos + 1)..resolution_pos).max_by(|&a, &b| {
        let sa = scored_turns[a].twist_score * 2 + scored_turns[a].error_score;
        let sb = scored_turns[b].twist_score * 2 + scored_turns[b].error_score;
        sa.cmp(&sb).then_with(|| b.cmp(&a))
    })?;

    let setup = &scored_turns[setup_pos];
    let twist = &scored_turns[twist_pos];
    let resolution = &scored_turns[resolution_pos];

    let twist_total: u32 = scored_turns.iter().map(|t| t.twist_score).sum();
    let has_twist_or_repeat_error =
        twist.twist_score > 0 || twist.error_score > 0 || twist_total >= 2;
    if !has_twist_or_repeat_error {
        return None;
    }

    let depth_bonus = u32::try_from((card.turns.len() / 2).min(4)).unwrap_or(4);
    let resolution_bonus = if resolution.resolution_score >= 2 {
        4
    } else {
        0
    };
    let twist_bonus = if twist.twist_score >= 2 { 3 } else { 0 };
    let score = setup.error_score * 2
        + error_turns * 2
        + twist.twist_score * 2
        + resolution.resolution_score * 2
        + twist_bonus
        + resolution_bonus
        + depth_bonus;

    if score < MIN_TOTAL_SESSION_DEBUG_SCORE {
        return None;
    }

    Some(DebugCandidate {
        card,
        score,
        error_signal_count: error_turns,
        twist_total,
        act_setup: (setup.index, setup.clean_excerpt.clone()),
        act_twist: (twist.index, twist.clean_excerpt.clone()),
        act_resolution: (resolution.index, resolution.clean_excerpt.clone()),
    })
}

fn signal_score(original: &str, lowered: &str, patterns: &[(&str, u32)]) -> u32 {
    score_signal_patterns(original, lowered, patterns).min(9)
}

fn classify_verdict(
    local_hour: Option<u8>,
    turn_count: u32,
    twist_total: u32,
) -> ReportDebugVerdictId {
    if local_hour.is_some_and(|hour| !(5..23).contains(&hour)) {
        return ReportDebugVerdictId::LateNightRescue;
    }
    if turn_count >= 8 {
        return ReportDebugVerdictId::MarathonDebug;
    }
    if twist_total >= 3 {
        return ReportDebugVerdictId::RootCauseHunter;
    }
    ReportDebugVerdictId::CleanBreakthrough
}
