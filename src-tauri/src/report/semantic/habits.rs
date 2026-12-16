//! Stage 2 双向对话习惯分析：AI 助手口头禅、用户最常发消息、高频 `/命令` 与互动节奏（ADR 0039）。
//!
//! 约束：
//! - AI 口头禅仅对非 `Deferred` 的 `assistant` 消息做模式表匹配，绝不将原始助手正文写入 DTO 或缓存；
//! - 用户常发消息与斜杠命令先经基线密钥脱敏与代码/路径过滤，再成对产出基线/隐私双字段脱敏文本。

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::{
    ReportCatchphrase, ReportDialogueHabits, ReportFrequentPrompt, ReportFrequentPromptKind,
    ReportSlashCommandCount,
};
use crate::report::wrapped::share_pct;

use super::filter::TurnDisposition;
use super::patterns::CatchphraseSpec;
use super::redact::{redact_baseline, redact_pair};

const TOP_AI_CATCHPHRASES_LIMIT: usize = 6;
const TOP_FREQUENT_PROMPTS_LIMIT: usize = 8;
const TOP_SLASH_COMMANDS_LIMIT: usize = 6;
const MAX_FREQUENT_PROMPT_CHARS: usize = 24;
const ASSISTANT_HEAD_LINES: usize = 8;
const ASSISTANT_TAIL_LINES: usize = 6;
const ASSISTANT_SCAN_CHAR_LIMIT: usize = 1_200;

/// 中英双语 AI 助手口头禅模式表（仅匹配 `assistant` 回复中的自然语言行）。
const AI_CATCHPHRASE_SPECS: &[CatchphraseSpec] = &[
    CatchphraseSpec {
        id: "ai_zh_let_me_help",
        display: "我来帮你",
        needles: &["我来帮你", "我来为你", "我来先帮你"],
    },
    CatchphraseSpec {
        id: "ai_zh_ok_i_will",
        display: "好的，我来",
        needles: &["好的，我来", "好的, 我来", "好的，让我", "好的, 让我"],
    },
    CatchphraseSpec {
        id: "ai_zh_let_me_check",
        display: "让我先看看",
        needles: &[
            "让我先看",
            "让我检查",
            "我先看下",
            "我先看一下",
            "让我来检查",
        ],
    },
    CatchphraseSpec {
        id: "ai_zh_looks_like",
        display: "看起来是",
        needles: &["看起来是", "看起来这个", "问题出在", "原因在于"],
    },
    CatchphraseSpec {
        id: "ai_zh_already_fixed",
        display: "已经修复",
        needles: &["已经修复", "已修复", "已完成修改", "已经改好", "已经更新"],
    },
    CatchphraseSpec {
        id: "ai_zh_summary",
        display: "总结一下",
        needles: &["总结一下", "改动总结", "本次修改", "修改总结"],
    },
    CatchphraseSpec {
        id: "ai_zh_no_problem",
        display: "没问题",
        needles: &["没问题", "好的没问题"],
    },
    CatchphraseSpec {
        id: "ai_zh_you_are_right",
        display: "你说得对",
        needles: &["你说得对", "你是对的", "确实如此", "非常好的问题", "好问题"],
    },
    CatchphraseSpec {
        id: "ai_zh_sorry",
        display: "抱歉",
        needles: &["抱歉", "不好意思", "非常抱歉"],
    },
    CatchphraseSpec {
        id: "ai_zh_note_that",
        display: "需要注意",
        needles: &["需要注意", "值得注意的是", "温馨提示"],
    },
    CatchphraseSpec {
        id: "ai_zh_all_green",
        display: "全部通过",
        needles: &["全部通过", "测试通过", "编译通过", "均已通过"],
    },
    CatchphraseSpec {
        id: "ai_en_absolutely_right",
        display: "You're absolutely right",
        needles: &[
            "you're absolutely right",
            "you are absolutely right",
            "great point",
            "good point",
        ],
    },
    CatchphraseSpec {
        id: "ai_en_let_me_check",
        display: "Let me check",
        needles: &[
            "let me check",
            "let me inspect",
            "let me look",
            "let's check",
            "let's take a look",
        ],
    },
    CatchphraseSpec {
        id: "ai_en_great_question",
        display: "Great question",
        needles: &["great question", "good question"],
    },
    CatchphraseSpec {
        id: "ai_en_good_catch",
        display: "Good catch",
        needles: &["good catch", "nice catch"],
    },
    CatchphraseSpec {
        id: "ai_en_apologize",
        display: "I apologize",
        needles: &["i apologize", "my apologies", "sorry about", "sorry for"],
    },
    CatchphraseSpec {
        id: "ai_en_ill_help",
        display: "I'll help",
        needles: &["i'll help", "i will help", "i'll fix", "i'll update"],
    },
    CatchphraseSpec {
        id: "ai_en_looks_like",
        display: "Looks like",
        needles: &["looks like", "it looks like", "it seems like"],
    },
    CatchphraseSpec {
        id: "ai_en_heres_what",
        display: "Here's what",
        needles: &["here's what", "here is what", "here's a summary"],
    },
    CatchphraseSpec {
        id: "ai_en_all_passed",
        display: "All tests pass",
        needles: &[
            "all tests pass",
            "tests passed",
            "build succeeded",
            "all checks pass",
        ],
    },
    CatchphraseSpec {
        id: "ai_en_make_sure",
        display: "Make sure",
        needles: &["make sure", "keep in mind", "note that"],
    },
];

#[derive(Default)]
struct CountPair {
    count: u32,
    session_count: u32,
}

#[derive(Default)]
struct PromptStat {
    display_counts: BTreeMap<String, u32>,
    kind: Option<ReportFrequentPromptKind>,
    count: u32,
    session_count: u32,
}

#[derive(Default)]
pub(crate) struct SessionHabitsSeen {
    user_turns: u32,
    ai_catchphrases: BTreeSet<&'static str>,
    frequent_prompts: BTreeSet<String>,
    slash_commands: BTreeSet<String>,
}

#[derive(Default)]
pub(crate) struct HabitsSummary {
    pub(crate) ai_catchphrases: Vec<ReportCatchphrase>,
    pub(crate) frequent_prompts: Vec<ReportFrequentPrompt>,
    pub(crate) slash_commands: Vec<ReportSlashCommandCount>,
    pub(crate) dialogue_habits: Option<ReportDialogueHabits>,
}

#[derive(Default)]
pub(crate) struct HabitsAccumulator {
    total_sessions: usize,
    total_user_turns: u32,
    assistant_turn_count: u32,
    nudge_turn_count: u32,
    slash_command_count: u32,
    longest_session_turns: u32,
    ai_catchphrases: BTreeMap<&'static str, (&'static str, CountPair)>,
    frequent_prompts: BTreeMap<String, PromptStat>,
    slash_commands: BTreeMap<String, CountPair>,
}

impl HabitsAccumulator {
    pub(crate) fn ingest_user_turn(
        &mut self,
        raw: &str,
        disposition: TurnDisposition,
        seen: &mut SessionHabitsSeen,
    ) {
        if disposition == TurnDisposition::Template {
            return;
        }
        self.total_user_turns = self.total_user_turns.saturating_add(1);
        seen.user_turns = seen.user_turns.saturating_add(1);

        match disposition {
            TurnDisposition::SlashCommand => {
                self.slash_command_count = self.slash_command_count.saturating_add(1);
                if let Some(cmd) = extract_slash_command(raw) {
                    let entry = self.slash_commands.entry(cmd.clone()).or_default();
                    entry.count = entry.count.saturating_add(1);
                    seen.slash_commands.insert(cmd);
                }
            }
            TurnDisposition::Mechanical => {
                self.nudge_turn_count = self.nudge_turn_count.saturating_add(1);
                if let Some((key, display)) = normalize_frequent_prompt(raw) {
                    self.record_prompt(key, display, ReportFrequentPromptKind::Nudge, seen);
                }
            }
            TurnDisposition::Keep => {
                if let Some((key, display)) = normalize_frequent_prompt(raw) {
                    self.record_prompt(key, display, ReportFrequentPromptKind::Phrase, seen);
                }
            }
            TurnDisposition::Template => {}
        }
    }

    pub(crate) fn ingest_assistant_turn(&mut self, raw: &str, seen: &mut SessionHabitsSeen) {
        if raw.trim().is_empty() {
            return;
        }
        self.assistant_turn_count = self.assistant_turn_count.saturating_add(1);
        let sample = extract_assistant_prose_sample(raw);
        if sample.is_empty() {
            return;
        }
        let lowered = sample.to_ascii_lowercase();
        for spec in AI_CATCHPHRASE_SPECS {
            let matched = spec.needles.iter().any(|needle| {
                if needle.is_ascii() {
                    lowered.contains(needle)
                } else {
                    sample.contains(needle)
                }
            });
            if matched {
                let entry = self
                    .ai_catchphrases
                    .entry(spec.id)
                    .or_insert_with(|| (spec.display, CountPair::default()));
                entry.1.count = entry.1.count.saturating_add(1);
                seen.ai_catchphrases.insert(spec.id);
            }
        }
    }

    pub(crate) fn finish_session(&mut self, seen: SessionHabitsSeen) {
        if seen.user_turns > 0 {
            self.total_sessions += 1;
            self.longest_session_turns = self.longest_session_turns.max(seen.user_turns);
        }
        for id in seen.ai_catchphrases {
            if let Some((_, pair)) = self.ai_catchphrases.get_mut(id) {
                pair.session_count = pair.session_count.saturating_add(1);
            }
        }
        for key in seen.frequent_prompts {
            if let Some(stat) = self.frequent_prompts.get_mut(&key) {
                stat.session_count = stat.session_count.saturating_add(1);
            }
        }
        for cmd in seen.slash_commands {
            if let Some(pair) = self.slash_commands.get_mut(&cmd) {
                pair.session_count = pair.session_count.saturating_add(1);
            }
        }
    }

    pub(crate) fn finish(self, project_aliases: &BTreeMap<String, String>) -> HabitsSummary {
        let ai_catchphrases = rank_ai_catchphrases(&self.ai_catchphrases, project_aliases);
        let frequent_prompts =
            rank_frequent_prompts(&self.frequent_prompts, self.total_sessions, project_aliases);
        let slash_commands = rank_slash_commands(&self.slash_commands, project_aliases);
        let dialogue_habits = (self.total_user_turns > 0).then(|| ReportDialogueHabits {
            total_user_turns: self.total_user_turns,
            assistant_turn_count: self.assistant_turn_count,
            nudge_turn_count: self.nudge_turn_count,
            nudge_pct: share_pct(
                i64::from(self.nudge_turn_count),
                i64::from(self.total_user_turns),
            ),
            slash_command_count: self.slash_command_count,
            longest_session_turns: self.longest_session_turns,
        });

        HabitsSummary {
            ai_catchphrases,
            frequent_prompts,
            slash_commands,
            dialogue_habits,
        }
    }

    fn record_prompt(
        &mut self,
        key: String,
        display: String,
        kind: ReportFrequentPromptKind,
        seen: &mut SessionHabitsSeen,
    ) {
        let entry = self.frequent_prompts.entry(key.clone()).or_default();
        entry.count = entry.count.saturating_add(1);
        *entry.display_counts.entry(display).or_insert(0) += 1;
        // 优先保留 Nudge 分类（同一短语有时因标点差异落在 Keep / Mechanical）。
        if entry.kind.is_none() || kind == ReportFrequentPromptKind::Nudge {
            entry.kind = Some(kind);
        }
        seen.frequent_prompts.insert(key);
    }
}

/// 从 `/commit ...` 或 Claude Code `<command-name>/commit</command-name>` 中提取规范化斜杠命令名。
pub(crate) fn extract_slash_command(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    let body = if lower.starts_with("<command-name>/") {
        let after_open = &trimmed["<command-name>".len()..];
        let end = after_open.find('<').unwrap_or(after_open.len());
        after_open[..end].trim()
    } else {
        trimmed
    };
    let rest = body.strip_prefix('/')?;
    let cmd_end = rest
        .find(|ch: char| ch.is_whitespace())
        .unwrap_or(rest.len());
    let cmd = &rest[..cmd_end];
    if cmd.is_empty()
        || cmd.len() > 32
        || !cmd
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':'))
    {
        return None;
    }
    Some(format!("/{}", cmd.to_ascii_lowercase()))
}

/// 提取适合归并统计的用户高频短消息（<= 24 字符，不含代码围栏、路径、URL、邮箱或密钥）。
pub(crate) fn normalize_frequent_prompt(raw: &str) -> Option<(String, String)> {
    let baseline = redact_baseline(raw);
    let trimmed = baseline.trim();
    if trimmed.is_empty()
        || trimmed.contains("```")
        || trimmed.contains('\n')
        || trimmed.contains("://")
        || trimmed.contains('@')
        || trimmed.contains("[REDACTED]")
        || trimmed.starts_with('{')
        || trimmed.starts_with('[')
        || trimmed.starts_with('<')
        || trimmed.starts_with('/')
        || trimmed.contains(":\\")
    {
        return None;
    }
    // 跳过明显带路径段的短消息
    if trimmed.contains('/')
        && trimmed
            .split_whitespace()
            .any(|tok| tok.contains('/') && tok.contains('.'))
    {
        return None;
    }
    let collapsed: String = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    let stripped = collapsed.trim_matches(|ch: char| {
        matches!(
            ch,
            '.' | ','
                | '!'
                | '?'
                | ';'
                | ':'
                | '~'
                | '…'
                | '。'
                | '，'
                | '！'
                | '？'
                | '；'
                | '：'
                | '、'
                | '"'
                | '\''
                | '“'
                | '”'
        )
    });
    let char_len = stripped.chars().count();
    if char_len == 0 || char_len > MAX_FREQUENT_PROMPT_CHARS {
        return None;
    }
    // 纯数字或单字符符号无意义
    if !stripped
        .chars()
        .any(|ch| ch.is_alphabetic() || ('\u{4E00}'..='\u{9FFF}').contains(&ch))
    {
        return None;
    }
    let key = stripped.to_ascii_lowercase();
    Some((key, stripped.to_string()))
}

/// 从助手回复中抽取首尾自然语言行（跳过围栏代码块），高效识别 AI 口头禅。
fn extract_assistant_prose_sample(raw: &str) -> String {
    let mut prose_lines: Vec<&str> = Vec::new();
    let mut in_fence = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || trimmed.is_empty() {
            continue;
        }
        prose_lines.push(trimmed);
    }
    if prose_lines.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    let head_count = prose_lines.len().min(ASSISTANT_HEAD_LINES);
    for line in &prose_lines[..head_count] {
        push_bounded(&mut out, line, ASSISTANT_SCAN_CHAR_LIMIT);
    }
    if prose_lines.len() > head_count {
        let tail_start = prose_lines
            .len()
            .saturating_sub(ASSISTANT_TAIL_LINES)
            .max(head_count);
        for line in &prose_lines[tail_start..] {
            push_bounded(&mut out, line, ASSISTANT_SCAN_CHAR_LIMIT);
        }
    }
    out
}

fn push_bounded(buf: &mut String, line: &str, max_chars: usize) {
    let current = buf.chars().count();
    if current >= max_chars {
        return;
    }
    if !buf.is_empty() {
        buf.push('\n');
    }
    let remain = max_chars.saturating_sub(current + 1);
    for ch in line.chars().take(remain) {
        buf.push(ch);
    }
}

fn rank_ai_catchphrases(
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
        .take(TOP_AI_CATCHPHRASES_LIMIT)
        .map(|(id, display, count, session_count)| ReportCatchphrase {
            id: id.to_string(),
            text: redact_pair(display, project_aliases),
            count,
            session_count,
        })
        .collect()
}

fn rank_frequent_prompts(
    stats: &BTreeMap<String, PromptStat>,
    total_sessions: usize,
    project_aliases: &BTreeMap<String, String>,
) -> Vec<ReportFrequentPrompt> {
    let mut rows: Vec<(&String, &PromptStat)> =
        stats.iter().filter(|(_, stat)| stat.count >= 2).collect();
    if total_sessions >= 3 {
        let multi: Vec<(&String, &PromptStat)> = rows
            .iter()
            .copied()
            .filter(|(_, stat)| stat.session_count >= 2 || stat.count >= 3)
            .collect();
        if multi.len() >= 2 {
            rows = multi;
        }
    }
    rows.sort_by(|a, b| {
        b.1.count
            .cmp(&a.1.count)
            .then_with(|| b.1.session_count.cmp(&a.1.session_count))
            .then_with(|| a.0.cmp(b.0))
    });
    rows.into_iter()
        .take(TOP_FREQUENT_PROMPTS_LIMIT)
        .map(|(key, stat)| {
            let display = stat
                .display_counts
                .iter()
                .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
                .map(|(text, _)| text.as_str())
                .unwrap_or(key.as_str());
            ReportFrequentPrompt {
                text: redact_pair(display, project_aliases),
                kind: stat.kind.unwrap_or(ReportFrequentPromptKind::Phrase),
                count: stat.count,
                session_count: stat.session_count,
            }
        })
        .collect()
}

fn rank_slash_commands(
    stats: &BTreeMap<String, CountPair>,
    project_aliases: &BTreeMap<String, String>,
) -> Vec<ReportSlashCommandCount> {
    let mut rows: Vec<(&String, u32, u32)> = stats
        .iter()
        .filter(|(_, pair)| pair.count >= 2)
        .map(|(cmd, pair)| (cmd, pair.count, pair.session_count))
        .collect();
    rows.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.0.cmp(b.0))
    });
    rows.into_iter()
        .take(TOP_SLASH_COMMANDS_LIMIT)
        .map(|(cmd, count, session_count)| ReportSlashCommandCount {
            command: redact_pair(cmd, project_aliases),
            count,
            session_count,
        })
        .collect()
}
