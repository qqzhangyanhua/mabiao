//! 纯 Rust 轻量双语词频、AI 口头禅、编程语言提及与提问风格画像引擎。
//!
//! 流程：
//! 1. 剥离围栏代码块、URL、文件路径、脱敏占位符、HTML/XML 标签与十六进制哈希；
//! 2. 结合技术专有词大小写保护表提取英文技术标识符与 CJK 2–4 字高频词组；
//! 3. 按单会话词频封顶（`PER_SESSION_TERM_CAP`）计算 TF-IDF 得分，产出 Top 技术词；
//! 4. 统计中英双语 AI 口头禅、编程语言提及与确定性提问风格画像枚举 ID。

mod dialogue;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use regex::Regex;

use crate::domain::{
    ReportAnnualDialogue, ReportCatchphrase, ReportMentionedLanguage, ReportPeriodKind,
    ReportPromptStyleId, ReportPromptStyleProfile, ReportVocabularyDto, ReportVocabularyTerm,
};
use crate::report::wrapped::share_pct;

use super::habits::HabitsSummary;
use super::lexicon::{canonical_tech_term, is_en_stopword};
use super::patterns::{
    is_cjk_edge_stopchar, is_cjk_stopword, CATCHPHRASE_SPECS, CJK_TECH_PHRASES, LANGUAGE_SPECS,
};
use super::redact::redact_pair;
use super::SemanticSessionCard;

const PER_SESSION_TERM_CAP: u32 = 5;
const TOP_TERMS_LIMIT: usize = 16;
const TOP_CATCHPHRASES_LIMIT: usize = 6;
const TOP_LANGUAGES_LIMIT: usize = 6;

/// 启用 `vocabulary` 卡片的最低样本门槛：避免在无正文或零星轮次时渲染空卡。
pub(crate) const MIN_KEPT_TURNS_FOR_VOCABULARY: u32 = 3;
pub(crate) const MIN_TERMS_FOR_VOCABULARY: usize = 3;

struct StripRules {
    fenced_code: Regex,
    inline_long_code: Regex,
    url: Regex,
    unix_path: Regex,
    windows_path: Regex,
    relative_path: Regex,
    xml_tag: Regex,
    placeholder: Regex,
    hex_hash: Regex,
    email: Regex,
}

fn strip_rules() -> &'static StripRules {
    static RULES: OnceLock<StripRules> = OnceLock::new();
    RULES.get_or_init(|| StripRules {
        fenced_code: compile(r"(?s)```.*?```"),
        inline_long_code: compile(r"`[^`\n]{40,}`"),
        url: compile(r"(?i)\b(?:https?|ftp|file|ws|wss)://[^\s<>()'\x22]+"),
        unix_path: compile(r"(?:^|[\s(])(?:/[A-Za-z0-9._@+\-]+){2,}"),
        windows_path: compile(r"[A-Za-z]:\\(?:[^\\\s'\x22<>()]+\\)*[^\\\s'\x22<>()]+"),
        relative_path: compile(
            r"(?:^|[\s(])(?:\.\.?/|[A-Za-z0-9_\-]+/)[A-Za-z0-9._/\-]+\.[A-Za-z0-9]{1,8}",
        ),
        xml_tag: compile(r"</?[A-Za-z][A-Za-z0-9_\-]*(?:\s[^>\n]*)?>"),
        placeholder: compile(r"\[(?:REDACTED|EMAIL|PRIVATE_IP)\]"),
        hex_hash: compile(r"\b[0-9a-fA-F]{8,}\b"),
        email: compile(r"\b[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}\b"),
    })
}

fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).expect("词频剥离正则必须合法")
}

#[derive(Default)]
struct TermStat {
    display_counts: BTreeMap<String, u32>,
    raw_count: u32,
    capped_tf: u32,
    session_count: u32,
    is_curated: bool,
    is_cjk: bool,
}

#[derive(Default)]
pub(crate) struct SessionTermAcc {
    pub(crate) count: u32,
    pub(crate) is_curated: bool,
    pub(crate) is_cjk: bool,
    pub(crate) displays: BTreeMap<String, u32>,
}

/// 从单场会话的保留用户轮次中提取归一化词项计数，供词频统计与 TF-IDF 球面聚类共用。
pub(crate) fn extract_terms_from_turns(turns: &[String]) -> BTreeMap<String, SessionTermAcc> {
    let rules = strip_rules();
    let mut session_terms = BTreeMap::new();
    for turn in turns {
        let cleaned = strip_noise_for_nlp(turn, rules);
        extract_session_terms(&cleaned, &mut session_terms);
    }
    session_terms
}

/// 为某个词项聚合选择最常见展示形态。
pub(crate) fn preferred_display_from_map(displays: &BTreeMap<String, u32>) -> Option<String> {
    displays
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(text, _)| text.clone())
}

#[derive(Default)]
struct CountPair {
    count: u32,
    session_count: u32,
}

/// 从已保留且已过基线脱敏的会话用户轮次中蒸馏 `ReportVocabularyDto`。
/// 样本不足时返回 `None`，供 `cards_manifest` 优雅隐藏 `vocabulary` 卡片。
pub(crate) fn analyze_vocabulary(
    kind: ReportPeriodKind,
    sessions: &[SemanticSessionCard],
    project_aliases: &BTreeMap<String, String>,
    habits: HabitsSummary,
) -> (Option<ReportVocabularyDto>, Option<ReportAnnualDialogue>) {
    let total_sessions = sessions
        .iter()
        .filter(|session| !session.turns.is_empty())
        .count();
    let total_turns: u32 = sessions
        .iter()
        .map(|session| u32::try_from(session.turns.len()).unwrap_or(u32::MAX))
        .sum();
    if total_sessions == 0 || total_turns < MIN_KEPT_TURNS_FOR_VOCABULARY {
        return (None, None);
    }

    let mut dialogue = (kind == ReportPeriodKind::Year && total_sessions >= 2)
        .then(dialogue::AnnualDialogue::default);
    let rules = strip_rules();
    let mut term_stats: BTreeMap<String, TermStat> = BTreeMap::new();
    let mut catchphrase_stats: BTreeMap<&'static str, (&'static str, CountPair)> = BTreeMap::new();
    let mut lang_stats: BTreeMap<&'static str, CountPair> = BTreeMap::new();

    let mut prompt_lengths: Vec<u32> = Vec::with_capacity(total_turns as usize);
    let mut question_turns = 0u32;
    let mut polite_turns = 0u32;
    let mut code_block_turns = 0u32;

    for session in sessions {
        if session.turns.is_empty() {
            continue;
        }
        let mut session_terms: BTreeMap<String, SessionTermAcc> = BTreeMap::new();
        let mut session_catchphrases: BTreeSet<&'static str> = BTreeSet::new();
        let mut session_langs: BTreeSet<&'static str> = BTreeSet::new();

        for turn in &session.turns {
            if turn.contains("```") {
                code_block_turns += 1;
            }
            let cleaned = strip_noise_for_nlp(turn, rules);
            let char_len = u32::try_from(cleaned.trim().chars().count()).unwrap_or(u32::MAX);
            prompt_lengths.push(char_len);
            if is_question_turn(&cleaned) {
                question_turns += 1;
            }
            if is_polite_turn(&cleaned) {
                polite_turns += 1;
            }

            // 编程语言提及在路径剥离前也检查扩展名（如 `.rs` / `.tsx`），提高准确度。
            extract_languages(turn, &cleaned, &mut lang_stats, &mut session_langs);
            extract_catchphrases(&cleaned, &mut catchphrase_stats, &mut session_catchphrases);
            extract_session_terms(&cleaned, &mut session_terms);
        }

        for (key, acc) in session_terms {
            let entry = term_stats.entry(key).or_default();
            entry.raw_count = entry.raw_count.saturating_add(acc.count);
            entry.capped_tf = entry
                .capped_tf
                .saturating_add(acc.count.min(PER_SESSION_TERM_CAP));
            entry.session_count = entry.session_count.saturating_add(1);
            entry.is_curated |= acc.is_curated;
            entry.is_cjk |= acc.is_cjk;
            for (display, cnt) in acc.displays {
                *entry.display_counts.entry(display).or_insert(0) += cnt;
            }
        }
        if let Some(stats) = &mut dialogue {
            stats.record(&session_catchphrases, session.turns.len());
        }
        for id in session_catchphrases {
            if let Some((_, pair)) = catchphrase_stats.get_mut(id) {
                pair.session_count = pair.session_count.saturating_add(1);
            }
        }
        for lang in session_langs {
            if let Some(pair) = lang_stats.get_mut(lang) {
                pair.session_count = pair.session_count.saturating_add(1);
            }
        }
    }

    let top_terms = rank_terms(&term_stats, total_sessions, project_aliases);
    if top_terms.len() < MIN_TERMS_FOR_VOCABULARY {
        return (None, None);
    }

    let catchphrases = rank_catchphrases(&catchphrase_stats, project_aliases);
    let languages = rank_languages(&lang_stats);
    let prompt_style = build_prompt_style(
        &mut prompt_lengths,
        question_turns,
        polite_turns,
        code_block_turns,
        total_turns,
        total_sessions,
    );

    let annual_dialogue = dialogue.map(|stats| stats.finish(&prompt_style, &catchphrases));
    let vocabulary = ReportVocabularyDto {
        top_terms,
        catchphrases,
        ai_catchphrases: habits.ai_catchphrases,
        frequent_prompts: habits.frequent_prompts,
        slash_commands: habits.slash_commands,
        dialogue_habits: habits.dialogue_habits,
        languages,
        prompt_style,
    };
    (Some(vocabulary), annual_dialogue)
}

fn strip_noise_for_nlp(text: &str, rules: &StripRules) -> String {
    let s = rules.fenced_code.replace_all(text, " ");
    let s = rules.inline_long_code.replace_all(&s, " ");
    let s = rules.url.replace_all(&s, " ");
    let s = rules.email.replace_all(&s, " ");
    let s = rules.windows_path.replace_all(&s, " ");
    let s = rules.unix_path.replace_all(&s, " ");
    let s = rules.relative_path.replace_all(&s, " ");
    let s = rules.xml_tag.replace_all(&s, " ");
    let s = rules.placeholder.replace_all(&s, " ");
    let s = rules.hex_hash.replace_all(&s, " ");
    s.replace('`', " ")
}

fn extract_session_terms(cleaned: &str, session_terms: &mut BTreeMap<String, SessionTermAcc>) {
    // 1) 英文与技术标识符（保留 C++ / C# / Node.js / Next.js / CI/CD 等复合形态）
    for raw_token in split_ascii_tokens(cleaned) {
        let lower = raw_token.to_ascii_lowercase();
        if lower.len() < 2 || lower.len() > 32 {
            continue;
        }
        if !lower.bytes().any(|b| b.is_ascii_alphabetic()) {
            continue;
        }
        if is_en_stopword(&lower) {
            continue;
        }
        let (canonical, is_curated) = match canonical_tech_term(&lower) {
            Some(proper) => (proper.to_string(), true),
            None => (raw_token.to_string(), false),
        };
        let key = canonical.to_ascii_lowercase();
        let entry = session_terms.entry(key).or_default();
        entry.count = entry.count.saturating_add(1);
        entry.is_curated |= is_curated;
        *entry.displays.entry(canonical).or_insert(0) += 1;
    }

    // 2) CJK 2–4 字高频词组切分（内置工程短语优先，其余走受停用字约束的 2–4 字组）
    for run in split_han_runs(cleaned) {
        let chars: Vec<char> = run.chars().collect();
        if chars.len() < 2 {
            continue;
        }
        let mut matched_curated: Vec<(usize, usize)> = Vec::new();
        for &phrase in CJK_TECH_PHRASES {
            if run.contains(phrase) {
                for (byte_idx, _) in run.match_indices(phrase) {
                    let start_char = run[..byte_idx].chars().count();
                    let len_char = phrase.chars().count();
                    matched_curated.push((start_char, start_char + len_char));
                    let entry = session_terms.entry(phrase.to_string()).or_default();
                    entry.count = entry.count.saturating_add(1);
                    entry.is_curated = true;
                    entry.is_cjk = true;
                    *entry.displays.entry(phrase.to_string()).or_insert(0) += 1;
                }
            }
        }
        // 对长中文串提取 2–3 字候选短语（避开首尾虚字和停用词），补足未在固定词表中的个人高频词。
        for n in [2usize, 3, 4] {
            if chars.len() < n {
                continue;
            }
            for start in 0..=chars.len() - n {
                let end = start + n;
                if is_cjk_edge_stopchar(chars[start]) || is_cjk_edge_stopchar(chars[end - 1]) {
                    continue;
                }
                if matched_curated
                    .iter()
                    .any(|&(cs, ce)| start >= cs && end <= ce)
                {
                    continue;
                }
                let phrase: String = chars[start..end].iter().collect();
                if is_cjk_stopword(&phrase) || CJK_TECH_PHRASES.contains(&phrase.as_str()) {
                    continue;
                }
                // 避免 4 字串包含明显虚字碎片
                if n >= 3
                    && chars[start + 1..end - 1]
                        .iter()
                        .any(|&c| c == '的' || c == '了')
                {
                    continue;
                }
                let entry = session_terms.entry(phrase.clone()).or_default();
                entry.count = entry.count.saturating_add(1);
                entry.is_cjk = true;
                *entry.displays.entry(phrase).or_insert(0) += 1;
            }
        }
    }
}

fn split_ascii_tokens(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if is_token_start(bytes[i]) {
            let start = i;
            i += 1;
            while i < bytes.len() && is_token_inner(bytes[i]) {
                i += 1;
            }
            let raw = &text[start..i];
            let trimmed = raw.trim_matches(|ch: char| matches!(ch, '.' | '-' | '_' | '/'));
            if !trimmed.is_empty() {
                tokens.push(trimmed);
            }
        } else {
            i += 1;
        }
    }
    tokens
}

fn is_token_start(b: u8) -> bool {
    b.is_ascii_alphabetic()
}

fn is_token_inner(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+' | b'#' | b'.' | b'/')
}

fn split_han_runs(text: &str) -> Vec<&str> {
    let mut runs = Vec::new();
    let mut start: Option<usize> = None;
    for (idx, ch) in text.char_indices() {
        if is_han(ch) {
            if start.is_none() {
                start = Some(idx);
            }
        } else if let Some(s) = start.take() {
            runs.push(&text[s..idx]);
        }
    }
    if let Some(s) = start {
        runs.push(&text[s..]);
    }
    runs
}

fn is_han(ch: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&ch)
}

struct ScoredTerm<'a> {
    key: &'a String,
    stat: &'a TermStat,
    score: f64,
}

struct ChosenTerm {
    key: String,
    display: String,
    count: u32,
    session_count: u32,
    score: f64,
}

fn rank_terms(
    stats: &BTreeMap<String, TermStat>,
    total_sessions: usize,
    project_aliases: &BTreeMap<String, String>,
) -> Vec<ReportVocabularyTerm> {
    let n = total_sessions.max(1) as f64;
    let mut scored: Vec<ScoredTerm<'_>> = stats
        .iter()
        .filter(|(_, stat)| {
            // 非内置 CJK 泛 n-gram 至少需要出现 2 次，减少偶发碎片噪音。
            if stat.is_cjk && !stat.is_curated {
                stat.raw_count >= 2 && (total_sessions == 1 || stat.session_count >= 2)
            } else {
                stat.raw_count >= 2 || (stat.is_curated && stat.raw_count >= 1)
            }
        })
        .map(|(key, stat)| {
            let df = stat.session_count.max(1) as f64;
            // 单会话封顶 TF × 平滑 IDF（>= 1.0，避免高频核心技术栈词被归零）
            let smooth_idf = 1.0 + ((n + 1.0) / (df + 1.0)).ln();
            let curated_boost = if stat.is_curated { 1.35 } else { 1.0 };
            let spread_boost = 1.0 + 0.15 * (df.ln());
            let score = f64::from(stat.capped_tf) * smooth_idf * curated_boost * spread_boost;
            ScoredTerm { key, stat, score }
        })
        .collect();

    scored.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| b.stat.session_count.cmp(&a.stat.session_count))
            .then_with(|| b.stat.raw_count.cmp(&a.stat.raw_count))
            .then_with(|| a.key.cmp(b.key))
    });

    // 抑制冗余 CJK 子串（如已选入「单元测试」则跳过被其完全覆盖的低分碎片）
    let mut chosen: Vec<ChosenTerm> = Vec::with_capacity(TOP_TERMS_LIMIT);
    for item in scored {
        if chosen.len() >= TOP_TERMS_LIMIT {
            break;
        }
        let display = preferred_display(item.stat).unwrap_or_else(|| item.key.clone());
        if item.stat.is_cjk
            && chosen.iter().any(|existing| {
                existing.display != display
                    && existing.display.contains(&display)
                    && existing.count * 4 >= item.stat.raw_count * 3
            })
        {
            continue;
        }
        chosen.push(ChosenTerm {
            key: item.key.clone(),
            display,
            count: item.stat.raw_count,
            session_count: item.stat.session_count,
            score: item.score,
        });
    }

    let max_score = chosen
        .first()
        .map(|item| item.score)
        .unwrap_or(1.0)
        .max(1.0);
    chosen
        .into_iter()
        .map(|item| {
            let ratio = item.score / max_score;
            let weight_tier = if ratio >= 0.72 {
                3
            } else if ratio >= 0.42 {
                2
            } else {
                1
            };
            ReportVocabularyTerm {
                key: item.key,
                text: redact_pair(&item.display, project_aliases),
                count: item.count,
                session_count: item.session_count,
                weight_tier,
            }
        })
        .collect()
}

fn preferred_display(stat: &TermStat) -> Option<String> {
    stat.display_counts
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(text, _)| text.clone())
}

fn extract_catchphrases(
    cleaned: &str,
    stats: &mut BTreeMap<&'static str, (&'static str, CountPair)>,
    session_seen: &mut BTreeSet<&'static str>,
) {
    let lowered = cleaned.to_ascii_lowercase();
    for spec in CATCHPHRASE_SPECS {
        let matched = spec.needles.iter().any(|needle| {
            if needle.is_ascii() {
                lowered.contains(needle)
            } else {
                cleaned.contains(needle)
            }
        });
        if matched {
            let entry = stats
                .entry(spec.id)
                .or_insert_with(|| (spec.display, CountPair::default()));
            entry.1.count = entry.1.count.saturating_add(1);
            session_seen.insert(spec.id);
        }
    }
}

fn rank_catchphrases(
    stats: &BTreeMap<&'static str, (&'static str, CountPair)>,
    project_aliases: &BTreeMap<String, String>,
) -> Vec<ReportCatchphrase> {
    let mut rows: Vec<(&'static str, &'static str, u32, u32)> = stats
        .iter()
        .filter(|(_, (_, pair))| pair.count >= 2)
        .map(|(&id, &(display, ref pair))| (id, display, pair.count, pair.session_count))
        .collect();
    rows.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| b.3.cmp(&a.3))
            .then_with(|| a.0.cmp(b.0))
    });
    rows.into_iter()
        .take(TOP_CATCHPHRASES_LIMIT)
        .map(|(id, display, count, session_count)| ReportCatchphrase {
            id: id.to_string(),
            text: redact_pair(display, project_aliases),
            count,
            session_count,
        })
        .collect()
}

fn extract_languages(
    raw_turn: &str,
    cleaned: &str,
    stats: &mut BTreeMap<&'static str, CountPair>,
    session_seen: &mut BTreeSet<&'static str>,
) {
    let tokens: BTreeSet<String> = split_ascii_tokens(cleaned)
        .into_iter()
        .map(|token| token.to_ascii_lowercase())
        .collect();
    let raw_lower = raw_turn.to_ascii_lowercase();
    for spec in LANGUAGE_SPECS {
        let token_hit = spec.tokens.iter().any(|tok| tokens.contains(*tok));
        let ext_hit = spec
            .extensions
            .iter()
            .any(|ext| contains_extension(&raw_lower, ext));
        if token_hit || ext_hit {
            let entry = stats.entry(spec.name).or_default();
            entry.count = entry.count.saturating_add(1);
            session_seen.insert(spec.name);
        }
    }
}

fn contains_extension(lower_text: &str, ext: &str) -> bool {
    for (idx, _) in lower_text.match_indices(ext) {
        let before_ok = lower_text[..idx]
            .chars()
            .next_back()
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'));
        let after_ok = lower_text[idx + ext.len()..]
            .chars()
            .next()
            .is_none_or(|ch| !ch.is_ascii_alphanumeric() && ch != '_');
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

fn rank_languages(stats: &BTreeMap<&'static str, CountPair>) -> Vec<ReportMentionedLanguage> {
    let mut rows: Vec<(&'static str, u32, u32)> = stats
        .iter()
        .filter(|(_, pair)| pair.count > 0)
        .map(|(&name, pair)| (name, pair.count, pair.session_count))
        .collect();
    rows.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.0.cmp(b.0))
    });
    let total: i64 = rows
        .iter()
        .take(TOP_LANGUAGES_LIMIT)
        .map(|row| i64::from(row.1))
        .sum();
    rows.into_iter()
        .take(TOP_LANGUAGES_LIMIT)
        .map(|(name, count, session_count)| ReportMentionedLanguage {
            name: name.to_string(),
            count,
            session_count,
            share_pct: share_pct(i64::from(count), total),
        })
        .collect()
}

fn is_question_turn(cleaned: &str) -> bool {
    if cleaned.contains('?') || cleaned.contains('？') {
        return true;
    }
    let lowered = cleaned.to_ascii_lowercase();
    [
        "为什么",
        "怎么",
        "为啥",
        "能否",
        "是否",
        "有没有",
        "why ",
        "how ",
        "what ",
        "which ",
    ]
    .iter()
    .any(|marker| lowered.contains(marker))
}

fn is_polite_turn(cleaned: &str) -> bool {
    let lowered = cleaned.to_ascii_lowercase();
    [
        "请",
        "麻烦",
        "帮我",
        "帮忙",
        "谢谢",
        "感谢",
        "please",
        "thank",
        "could you",
    ]
    .iter()
    .any(|marker| lowered.contains(marker))
}

fn build_prompt_style(
    lengths: &mut [u32],
    question_turns: u32,
    polite_turns: u32,
    code_block_turns: u32,
    total_turns: u32,
    total_sessions: usize,
) -> ReportPromptStyleProfile {
    lengths.sort_unstable();
    let sum: u64 = lengths.iter().map(|&v| u64::from(v)).sum();
    let avg_prompt_chars = if lengths.is_empty() {
        0
    } else {
        (sum / lengths.len() as u64) as u32
    };
    let median_prompt_chars = if lengths.is_empty() {
        0
    } else {
        lengths[lengths.len() / 2]
    };
    let question_pct = share_pct(i64::from(question_turns), i64::from(total_turns));
    let polite_pct = share_pct(i64::from(polite_turns), i64::from(total_turns));
    let code_block_pct = share_pct(i64::from(code_block_turns), i64::from(total_turns));
    let avg_turns_per_session =
        ((f64::from(total_turns) / total_sessions.max(1) as f64) * 10.0).round() / 10.0;

    let id = if avg_prompt_chars >= 180 || median_prompt_chars >= 140 {
        ReportPromptStyleId::DetailedArchitect
    } else if question_pct >= 45 {
        ReportPromptStyleId::CuriousExplorer
    } else if polite_pct >= 50 {
        ReportPromptStyleId::PoliteCollaborator
    } else if avg_prompt_chars <= 55 && question_pct < 35 {
        ReportPromptStyleId::ConciseCommander
    } else {
        ReportPromptStyleId::IterativeRefiner
    };

    ReportPromptStyleProfile {
        id,
        avg_prompt_chars,
        median_prompt_chars,
        question_pct,
        polite_pct,
        code_block_pct,
        kept_turn_count: total_turns,
        avg_turns_per_session,
    }
}
