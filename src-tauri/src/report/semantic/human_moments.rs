//! Stage 2 有趣人类发言录与破防瞬间（`human_moments`）确定性精选引擎（ADR 0039）。
//!
//! 从过滤模板与短确认后的真实人类提问中，按高辨识度表达信号精选：
//! - 1–3 条通用人类高光原话（`moments`）；
//! - 1–2 条用户破防瞬间原话（`meltdown_moments`）及周期内去重破防总次数（`meltdown_count`）。
//!
//! 所有片段成对提供基线密钥脱敏版与隐私全打码版；两类均无合格候选时返回 `None`。

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::{ReportHumanMomentItem, ReportHumanMomentTagId, ReportHumanMomentsDto};

use super::distill::{
    project_redacted_fields, redact_and_truncate_excerpt, score_signal_patterns,
    strip_code_for_excerpt,
};
use super::SemanticSessionCard;

const MAX_HUMAN_MOMENTS: usize = 3;
const MAX_MELTDOWN_MOMENTS: usize = 2;
const MIN_QUOTE_CHARS: usize = 10;
const MAX_QUOTE_CHARS: usize = 136;
const MAX_RAW_NATURAL_CHARS: usize = 420;
const MIN_MOMENT_SCORE: u32 = 4;
const MIN_MELTDOWN_SCORE: u32 = 5;

struct TagPattern {
    tag: ReportHumanMomentTagId,
    needles: &'static [(&'static str, u32)],
}

const TAG_PATTERNS: &[TagPattern] = &[
    TagPattern {
        tag: ReportHumanMomentTagId::Eureka,
        needles: &[
            ("太爽了", 5),
            ("破案了", 5),
            ("一次过", 5),
            ("一把过", 5),
            ("居然直接", 5),
            ("居然真的", 5),
            ("绝了", 4),
            ("神了", 4),
            ("没想到", 4),
            ("终于搞定", 5),
            ("终于跑通", 5),
            ("终于绿了", 5),
            ("eureka", 5),
            ("worked on the first try", 5),
            ("first try", 4),
            ("mind blown", 5),
            ("nailed it", 5),
            ("it actually worked", 5),
            ("finally works", 4),
            ("aha!", 4),
        ],
    },
    TagPattern {
        tag: ReportHumanMomentTagId::PlotTwist,
        needles: &[
            ("绕了一大圈", 5),
            ("绕了一圈", 5),
            ("搞反了", 5),
            ("全搞错了", 5),
            ("反转了", 5),
            ("居然不是", 5),
            ("原来问题在", 4),
            ("原来根本不是", 5),
            ("等一下", 4),
            ("等等，不对", 5),
            ("不对不对", 5),
            ("笑死，原来", 5),
            ("plot twist", 5),
            ("wait a second", 4),
            ("hold on", 4),
            ("turns out it was", 5),
            ("turns out", 4),
            ("actually never mind", 5),
            ("wrong the whole time", 5),
            ("the whole time", 4),
        ],
    },
    TagPattern {
        tag: ReportHumanMomentTagId::SoulQuestion,
        needles: &[
            ("为什么当初", 5),
            ("到底是谁", 5),
            ("到底为什么", 5),
            ("本质上是不是", 5),
            ("岂不是", 4),
            ("难道不是", 4),
            ("灵魂发问", 5),
            ("有没有一种可能", 5),
            ("真的需要这么复杂", 5),
            ("why on earth", 5),
            ("how on earth", 5),
            ("what if we just", 4),
            ("does it even make sense", 5),
            ("who wrote this", 5),
            ("why does this even", 5),
            ("fundamentally", 4),
        ],
    },
    TagPattern {
        tag: ReportHumanMomentTagId::StrictConstraint,
        needles: &[
            ("千万不要", 4),
            ("千万别", 4),
            ("绝对不能", 5),
            ("绝对不要", 5),
            ("严禁", 5),
            ("别再给我", 5),
            ("不要再猜了", 5),
            ("别瞎改", 5),
            ("零容忍", 5),
            ("一步都不能少", 5),
            ("不许偷懒", 5),
            ("under no circumstances", 5),
            ("never ever", 5),
            ("stop guessing", 5),
            ("do not touch", 4),
            ("strictly forbidden", 5),
            ("no shortcuts", 4),
            ("no hacks", 4),
        ],
    },
    TagPattern {
        tag: ReportHumanMomentTagId::HumorousBanter,
        needles: &[
            ("离大谱", 5),
            ("离谱", 4),
            ("绷不住", 5),
            ("笑死", 5),
            ("哈哈", 4),
            ("卧槽", 5),
            ("头秃", 5),
            ("什么鬼", 4),
            ("太抽象了", 5),
            ("屎山", 5),
            ("魔法数字", 4),
            ("玄学", 5),
            ("lmao", 5),
            ("lol", 4),
            ("haha", 4),
            ("wtf", 5),
            ("cursed", 5),
            ("spaghetti", 5),
            ("black magic", 5),
            ("help me", 4),
        ],
    },
];

/// 用户破防瞬间词表：
/// - 权重 5：明确的人类崩溃/破防/红温/求饶表达（单独命中即可触发）；
/// - 权重 3：中等挫败信号（需叠加其它挫败词、密集标点或同会话多次受挫才计入，避免误伤平实报错描述）。
const MELTDOWN_PATTERNS: &[(&str, u32)] = &[
    // 强破防信号（权重 5）
    ("破防了", 5),
    ("快破防", 5),
    ("让我破防", 5),
    ("心态崩", 5),
    ("心态炸", 5),
    ("要崩溃", 5),
    ("快崩溃", 5),
    ("我崩溃", 5),
    ("搞崩溃", 5),
    ("整崩溃", 5),
    ("太崩溃", 5),
    ("要疯了", 5),
    ("快疯了", 5),
    ("逼疯", 5),
    ("疯了吧", 5),
    ("受不了", 5),
    ("求求你", 5),
    ("求你了", 5),
    ("越改越", 5),
    ("越修越", 5),
    ("怀疑人生", 5),
    ("血压上来", 5),
    ("血压高", 5),
    ("血压拉满", 5),
    ("红温", 5),
    ("救命", 5),
    ("人麻了", 5),
    ("我麻了", 5),
    ("人裂开", 5),
    ("心态裂开", 5),
    ("吐血", 5),
    ("原地爆炸", 5),
    ("别折磨", 5),
    ("太折磨", 5),
    ("摆烂", 5),
    ("我放弃了", 5),
    ("放弃挣扎", 5),
    ("气死了", 5),
    ("气死我", 5),
    ("彻底服了", 5),
    ("真的服了", 5),
    ("整不会了", 5),
    ("i give up", 5),
    ("losing my mind", 5),
    ("going insane", 5),
    ("driving me crazy", 5),
    ("driving me nuts", 5),
    ("are you kidding", 5),
    ("what the hell", 5),
    ("so frustrated", 5),
    ("i'm done", 5),
    ("i am done", 5),
    ("broke it again", 5),
    ("broken again", 5),
    ("not again", 5),
    ("ffs", 5),
    ("fml", 5),
    // 中等挫败信号（权重 3）
    ("无语", 3),
    ("又报错", 3),
    ("又挂了", 3),
    ("又崩了", 3),
    ("怎么又", 3),
    ("为什么又", 3),
    ("改了半天", 3),
    ("搞了半天", 3),
    ("调了半天", 3),
    ("还是不行", 3),
    ("还是报错", 3),
    ("还是挂", 3),
    ("能不能认真", 3),
    ("你到底", 3),
    ("别乱改", 3),
    ("裂开了", 3),
    ("still broken", 3),
    ("still failing", 3),
    ("why is it still", 3),
    ("you broke", 3),
    ("still doesn't work", 3),
    ("makes no sense", 3),
    ("waste of time", 3),
];

struct MomentCandidate<'a> {
    card: &'a SemanticSessionCard,
    tag: ReportHumanMomentTagId,
    quote: String,
    normalized_key: String,
    score: u32,
    turn_index: usize,
}

/// 从真实人类提问中精选高光原话与破防瞬间；两类均无合格候选时返回 `None`。
pub(crate) fn analyze_human_moments(
    sessions: &[SemanticSessionCard],
    project_aliases: &BTreeMap<String, String>,
) -> Option<ReportHumanMomentsDto> {
    let mut general_candidates: Vec<MomentCandidate<'_>> = Vec::new();
    let mut meltdown_candidates: Vec<MomentCandidate<'_>> = Vec::new();

    for card in sessions {
        let session_frustration_hits = count_session_frustration_turns(card);
        for (turn_index, turn) in card.turns.iter().enumerate() {
            if let Some(meltdown) =
                evaluate_meltdown_turn(card, turn_index, turn, session_frustration_hits)
            {
                meltdown_candidates.push(meltdown);
                continue;
            }
            if let Some(candidate) = evaluate_turn(card, turn_index, turn) {
                general_candidates.push(candidate);
            }
        }
    }

    if general_candidates.is_empty() && meltdown_candidates.is_empty() {
        return None;
    }

    let unique_general = sort_and_dedup_candidates(general_candidates);
    let unique_meltdowns = sort_and_dedup_candidates(meltdown_candidates);
    if unique_general.is_empty() && unique_meltdowns.is_empty() {
        return None;
    }

    let meltdown_count = u32::try_from(unique_meltdowns.len()).unwrap_or(u32::MAX);
    let candidate_count =
        u32::try_from(unique_general.len().saturating_add(unique_meltdowns.len()))
            .unwrap_or(u32::MAX);

    let moments = build_moment_items(
        pick_diverse_top(unique_general, MAX_HUMAN_MOMENTS),
        "moment",
        project_aliases,
    );
    let meltdown_moments = build_moment_items(
        pick_diverse_top(unique_meltdowns, MAX_MELTDOWN_MOMENTS),
        "meltdown",
        project_aliases,
    );

    if moments.is_empty() && meltdown_moments.is_empty() {
        return None;
    }

    Some(ReportHumanMomentsDto {
        moments,
        meltdown_moments,
        meltdown_count,
        candidate_count,
    })
}

fn sort_and_dedup_candidates<'a>(
    mut candidates: Vec<MomentCandidate<'a>>,
) -> Vec<MomentCandidate<'a>> {
    candidates.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.card.source.cmp(&b.card.source))
            .then_with(|| a.card.session_id.cmp(&b.card.session_id))
            .then_with(|| a.turn_index.cmp(&b.turn_index))
            .then_with(|| a.quote.cmp(&b.quote))
    });
    let mut unique: Vec<MomentCandidate<'_>> = Vec::with_capacity(candidates.len());
    let mut seen_quotes: BTreeSet<String> = BTreeSet::new();
    for item in candidates {
        if seen_quotes.insert(item.normalized_key.clone()) {
            unique.push(item);
        }
    }
    unique
}

fn build_moment_items(
    chosen: Vec<MomentCandidate<'_>>,
    id_prefix: &str,
    project_aliases: &BTreeMap<String, String>,
) -> Vec<ReportHumanMomentItem> {
    chosen
        .into_iter()
        .enumerate()
        .map(|(idx, item)| {
            let (project, project_alias) =
                project_redacted_fields(item.card.primary_project(), project_aliases);
            ReportHumanMomentItem {
                id: format!("{id_prefix}-{}", idx + 1),
                tag: item.tag,
                quote: redact_and_truncate_excerpt(&item.quote, MAX_QUOTE_CHARS, project_aliases),
                date: item.card.local_date.clone(),
                source: item.card.source.clone(),
                project,
                project_alias,
            }
        })
        .collect()
}

fn count_session_frustration_turns(card: &SemanticSessionCard) -> usize {
    card.turns
        .iter()
        .filter(|turn| {
            if looks_like_code_or_dump(turn) {
                return false;
            }
            let cleaned = strip_code_for_excerpt(turn);
            let len = cleaned.chars().count();
            if !(MIN_QUOTE_CHARS..=MAX_RAW_NATURAL_CHARS).contains(&len) {
                return false;
            }
            let lowered = cleaned.to_ascii_lowercase();
            score_signal_patterns(&cleaned, &lowered, MELTDOWN_PATTERNS) > 0
        })
        .count()
}

fn extract_candidate_quote<F>(raw_baseline: &str, sentence_scorer: F) -> Option<String>
where
    F: Fn(&str, &str) -> Option<u32>,
{
    // 跳过代码块占比过高或日志/堆栈/JSON 粘贴块
    if looks_like_code_or_dump(raw_baseline) {
        return None;
    }

    // 完整剥离代码块（不提前截断），防止跨截断边界的项目名/邮箱/IP 在脱敏前被截断。
    let cleaned_full = strip_code_for_excerpt(raw_baseline);
    let full_chars = cleaned_full.chars().count();
    if full_chars < MIN_QUOTE_CHARS {
        return None;
    }

    // 超长粘贴规格文本不做原话摘录（仅在适中长度段落内提取最有辨识度的完整单句）
    let candidate_text = if full_chars <= MAX_QUOTE_CHARS {
        cleaned_full
    } else if full_chars <= MAX_RAW_NATURAL_CHARS {
        pick_punchy_sentence_with(&cleaned_full, sentence_scorer)?
    } else {
        return None;
    };

    let char_count = candidate_text.chars().count();
    if !(MIN_QUOTE_CHARS..=MAX_QUOTE_CHARS).contains(&char_count) {
        return None;
    }
    Some(candidate_text)
}

fn has_intense_punctuation(text: &str) -> bool {
    const INTENSE_MARKS: &[&str] = &["!!", "！！", "??", "？？", "?!", "!?", "？！", "！？"];
    INTENSE_MARKS.iter().any(|mark| text.contains(mark))
}

fn normalize_quote_key(lowered: &str) -> String {
    lowered
        .chars()
        .filter(|ch| !ch.is_whitespace() && !ch.is_ascii_punctuation())
        .collect()
}

fn evaluate_meltdown_turn<'a>(
    card: &'a SemanticSessionCard,
    turn_index: usize,
    raw_baseline: &str,
    session_frustration_hits: usize,
) -> Option<MomentCandidate<'a>> {
    let candidate_text = extract_candidate_quote(raw_baseline, |text, lowered| {
        let s = score_signal_patterns(text, lowered, MELTDOWN_PATTERNS);
        (s > 0).then_some(s)
    })?;
    let char_count = candidate_text.chars().count();
    let lowered = candidate_text.to_ascii_lowercase();
    let base_score = score_signal_patterns(&candidate_text, &lowered, MELTDOWN_PATTERNS);
    if base_score == 0 {
        return None;
    }

    let intense = has_intense_punctuation(&candidate_text);
    // 单一中等挫败词必须配合密集情绪标点或同会话多次受挫，防止平实排障语句误判
    if base_score < 5 && !(intense || session_frustration_hits >= 2) {
        return None;
    }

    let mut score = base_score;
    if intense {
        score = score.saturating_add(2);
    } else {
        if candidate_text.contains('!') || candidate_text.contains('！') {
            score = score.saturating_add(1);
        }
        if candidate_text.contains('?') || candidate_text.contains('？') {
            score = score.saturating_add(1);
        }
    }
    if (16..=96).contains(&char_count) {
        score = score.saturating_add(1);
    }
    if matches!(card.local_hour, Some(0..=4)) {
        score = score.saturating_add(1);
    }
    if session_frustration_hits >= 2 {
        score = score.saturating_add(1);
    }

    if score < MIN_MELTDOWN_SCORE {
        return None;
    }

    Some(MomentCandidate {
        card,
        tag: ReportHumanMomentTagId::Meltdown,
        quote: candidate_text,
        normalized_key: normalize_quote_key(&lowered),
        score,
        turn_index,
    })
}

fn evaluate_turn<'a>(
    card: &'a SemanticSessionCard,
    turn_index: usize,
    raw_baseline: &str,
) -> Option<MomentCandidate<'a>> {
    let candidate_text = extract_candidate_quote(raw_baseline, |text, lowered| {
        best_tag_match(text, lowered).map(|(_, score)| score)
    })?;
    let char_count = candidate_text.chars().count();

    let lowered = candidate_text.to_ascii_lowercase();
    let (tag, base_score) = best_tag_match(&candidate_text, &lowered)?;

    let mut score = base_score;
    // 强烈情绪或追问标点微幅加权
    if candidate_text.contains('!') || candidate_text.contains('！') {
        score = score.saturating_add(1);
    }
    if candidate_text.contains('?') || candidate_text.contains('？') {
        score = score.saturating_add(1);
    }
    // 简洁凝练的 16–96 字发言可读性最佳
    if (16..=96).contains(&char_count) {
        score = score.saturating_add(1);
    }

    if score < MIN_MOMENT_SCORE {
        return None;
    }

    Some(MomentCandidate {
        card,
        tag,
        quote: candidate_text,
        normalized_key: normalize_quote_key(&lowered),
        score,
        turn_index,
    })
}

fn looks_like_code_or_dump(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lowered = trimmed.to_ascii_lowercase();
    if trimmed.starts_with('{')
        || trimmed.starts_with('[')
        || trimmed.starts_with("diff --git")
        || lowered.starts_with("traceback (most recent call last)")
        || lowered.starts_with("error[e")
        || lowered.starts_with("at ")
    {
        return true;
    }
    // 若包含围栏代码块，检查去除代码块后剩余自然语言占比，过低说明主要是贴代码
    if raw.contains("```") {
        let natural = strip_code_for_excerpt(raw);
        if natural.chars().count() < MIN_QUOTE_CHARS || natural.len() * 3 < trimmed.len() {
            return true;
        }
    }
    false
}

fn pick_punchy_sentence_with<F>(stripped_full: &str, sentence_scorer: F) -> Option<String>
where
    F: Fn(&str, &str) -> Option<u32>,
{
    let mut best: Option<(u32, String)> = None;
    for piece in split_sentences(stripped_full) {
        let trimmed = piece.trim();
        let len = trimmed.chars().count();
        if !(MIN_QUOTE_CHARS..=MAX_QUOTE_CHARS).contains(&len) {
            continue;
        }
        let lowered = trimmed.to_ascii_lowercase();
        if let Some(score) = sentence_scorer(trimmed, &lowered) {
            if best
                .as_ref()
                .is_none_or(|(best_score, _)| score > *best_score)
            {
                best = Some((score, trimmed.to_string()));
            }
        }
    }
    best.map(|(_, text)| text)
}

fn split_sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    for (idx, ch) in text.char_indices() {
        if matches!(ch, '。' | '！' | '？' | '!' | '?' | '\n') {
            let end = idx + ch.len_utf8();
            out.push(&text[start..end]);
            start = end;
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

fn best_tag_match(text: &str, lowered: &str) -> Option<(ReportHumanMomentTagId, u32)> {
    let mut best: Option<(ReportHumanMomentTagId, u32)> = None;
    for pattern in TAG_PATTERNS {
        let score = score_signal_patterns(text, lowered, pattern.needles);
        if score > 0 {
            let replace = match best {
                None => true,
                Some((prev_tag, prev_score)) => {
                    score > prev_score || (score == prev_score && pattern.tag < prev_tag)
                }
            };
            if replace {
                best = Some((pattern.tag, score));
            }
        }
    }
    best
}

fn pick_diverse_top<'a>(
    candidates: Vec<MomentCandidate<'a>>,
    limit: usize,
) -> Vec<MomentCandidate<'a>> {
    let mut chosen: Vec<MomentCandidate<'a>> = Vec::with_capacity(limit);
    let mut used_sessions: BTreeSet<(String, String)> = BTreeSet::new();
    let mut used_tags: BTreeSet<ReportHumanMomentTagId> = BTreeSet::new();
    let mut deferred: Vec<MomentCandidate<'a>> = Vec::new();

    // 第一轮：优先不同会话 + 不同标签，展现多样视角
    for item in candidates {
        if chosen.len() >= limit {
            break;
        }
        let session_key = (item.card.source.clone(), item.card.session_id.clone());
        if !used_sessions.contains(&session_key) && !used_tags.contains(&item.tag) {
            used_sessions.insert(session_key);
            used_tags.insert(item.tag);
            chosen.push(item);
        } else {
            deferred.push(item);
        }
    }

    // 第二轮：放宽标签唯一性，仍优先不同会话
    let mut still_deferred: Vec<MomentCandidate<'a>> = Vec::new();
    for item in deferred {
        if chosen.len() >= limit {
            break;
        }
        let session_key = (item.card.source.clone(), item.card.session_id.clone());
        if !used_sessions.contains(&session_key) {
            used_sessions.insert(session_key);
            chosen.push(item);
        } else {
            still_deferred.push(item);
        }
    }

    // 第三轮：如周期内仅 1–2 场会话有高光，再补齐同会话其它高分原话
    for item in still_deferred {
        if chosen.len() >= limit {
            break;
        }
        chosen.push(item);
    }

    chosen
}
