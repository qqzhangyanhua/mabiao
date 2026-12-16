//! 无代码摘录清洗、项目名成对脱敏与 Stage 3 蒸馏指纹/摘要包构建（ADR 0039）。

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use sha2::{Digest, Sha256};

use crate::domain::{
    ReportAnnualDialogue, ReportDebugStoryDto, ReportDistilledDebugAct, ReportDistilledDebugStory,
    ReportDistilledEvolutionBucket, ReportDistilledHumanMoment, ReportDistilledPack,
    ReportDistilledTheme, ReportEvolutionGranularity, ReportHumanMomentsDto, ReportRedactedText,
    ReportThemesDto, ReportVocabularyDto,
};
use crate::report::wrapped::{format_project_alias, is_placeholder_project};

use super::cache::ANALYZER_VERSION;
use super::redact::redact_baseline;

struct ExcerptRules {
    fenced_code: Regex,
    inline_code_long: Regex,
    xml_tag: Regex,
    whitespace: Regex,
}

fn excerpt_rules() -> &'static ExcerptRules {
    static RULES: OnceLock<ExcerptRules> = OnceLock::new();
    RULES.get_or_init(|| ExcerptRules {
        // 同时匹配闭合与未闭合围栏代码块，避免未闭合 ``` 将源代码漏进摘录或 Stage 3 蒸馏包。
        fenced_code: compile(r"(?s)```.*?(?:```|\z)"),
        inline_code_long: compile(r"`[^`\n]{36,}`"),
        xml_tag: compile(r"</?[A-Za-z][A-Za-z0-9_\-]*(?:\s[^>\n]*)?>"),
        whitespace: compile(r"\s+"),
    })
}

fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).expect("摘录清洗正则必须合法")
}

/// 仅剥离围栏代码块（含未闭合围栏）、过长内联代码与 XML 标签并折叠空白，不做截断。
/// 必须在脱敏之前调用，避免截断把项目名、邮箱或私网 IP 从中间切开导致漏脱敏。
pub(crate) fn strip_code_for_excerpt(baseline_text: &str) -> String {
    let rules = excerpt_rules();
    let without_fenced = rules.fenced_code.replace_all(baseline_text, " ");
    let without_inline = rules.inline_code_long.replace_all(&without_fenced, " ");
    let without_xml = rules.xml_tag.replace_all(&without_inline, " ");
    rules
        .whitespace
        .replace_all(without_xml.trim(), " ")
        .trim()
        .to_string()
}

/// 剥离代码块并按字符上限截断（仅用于已完成脱敏后的最终文本或 Stage 3 蒸馏包）。
pub(crate) fn clean_code_free_excerpt(text: &str, max_chars: usize) -> String {
    truncate_chars(&strip_code_for_excerpt(text), max_chars)
}

/// 先完整剥离代码块并执行基线/隐私双字段脱敏，再各自截断，确保跨截断边界的敏感字段零泄漏。
pub(crate) fn redact_and_truncate_excerpt(
    full_code_free_text: &str,
    max_chars: usize,
    project_aliases: &BTreeMap<String, String>,
) -> ReportRedactedText {
    let pair = super::redact::redact_pair(full_code_free_text, project_aliases);
    ReportRedactedText {
        baseline: truncate_chars(&pair.baseline, max_chars),
        privacy: truncate_chars(&pair.privacy, max_chars),
    }
}

/// ASCII 词边界匹配辅助：要求匹配片段两侧均非 ASCII 字母/数字，避免 `oom` 命中 `room`、`wait` 命中 `await`。
pub(crate) fn contains_ascii_phrase(lowered: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let bytes = lowered.as_bytes();
    for (start, _) in lowered.match_indices(needle) {
        let end = start + needle.len();
        let left_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
    }
    false
}

/// 对中英混合特征词表按权重求和（ASCII 走词边界匹配，非 ASCII 走精确子串匹配）。
pub(crate) fn score_signal_patterns(
    original: &str,
    lowered: &str,
    patterns: &[(&str, u32)],
) -> u32 {
    let mut total = 0u32;
    for &(needle, weight) in patterns {
        let hit = if needle.is_ascii() {
            contains_ascii_phrase(lowered, needle)
        } else {
            original.contains(needle)
        };
        if hit {
            total = total.saturating_add(weight);
        }
    }
    total
}

/// 将原始项目名解析为 `(Option<ReportRedactedText>, Option<String>)`，减少各语义模块重复匹配代码。
pub(crate) fn project_redacted_fields(
    raw_project: &str,
    project_aliases: &BTreeMap<String, String>,
) -> (Option<ReportRedactedText>, Option<String>) {
    match project_redacted_pair(raw_project, project_aliases) {
        Some((pair, alias)) => (Some(pair), Some(alias)),
        None => (None, None),
    }
}

pub(crate) fn truncate_chars(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let mut chars = text.chars();
    let mut out = String::new();
    for _ in 0..max_chars {
        let Some(ch) = chars.next() else {
            return text.to_string();
        };
        out.push(ch);
    }
    if chars.next().is_some() {
        let trimmed = out.trim_end();
        format!("{trimmed}…")
    } else {
        out
    }
}

/// 返回项目的 `(baseline展示名/privacy匿名代号, alias)`；空或占位目录名返回 `None`。
pub(crate) fn project_redacted_pair(
    raw_project: &str,
    project_aliases: &BTreeMap<String, String>,
) -> Option<(ReportRedactedText, String)> {
    let trimmed = raw_project.trim();
    if trimmed.is_empty() || is_placeholder_project(trimmed) {
        return None;
    }
    let canonical = crate::canonical_project::canonical_project(trimmed);
    let alias = project_aliases
        .get(&canonical)
        .or_else(|| project_aliases.get(trimmed))
        .cloned()
        .unwrap_or_else(|| format_project_alias(project_aliases.len() + 1));

    let display_base = Path::new(canonical.trim_end_matches(['/', '\\']))
        .file_name()
        .map(|name| name.to_string_lossy().trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| canonical.clone());

    let baseline = redact_baseline(&display_base);
    Some((
        ReportRedactedText {
            baseline,
            privacy: alias.clone(),
        },
        alias,
    ))
}

pub(crate) struct DistillInput<'a> {
    pub(crate) period_key: &'a str,
    pub(crate) start_date: &'a str,
    pub(crate) end_date: &'a str,
    pub(crate) sampled_sessions: u32,
    pub(crate) vocabulary: Option<&'a ReportVocabularyDto>,
    pub(crate) annual_dialogue: Option<ReportAnnualDialogue>,
    pub(crate) themes: Option<&'a ReportThemesDto>,
    pub(crate) debug_story: Option<&'a ReportDebugStoryDto>,
    pub(crate) human_moments: Option<&'a ReportHumanMomentsDto>,
}

/// 构造供 Stage 3 可选 CLI 增强复用的无代码、全隐私脱敏蒸馏摘要包及确定性 SHA-256 指纹。
/// 仅消费 `.privacy` 字段与 `Project-01`… 匿名代号，不带任何源代码、密钥、路径、邮箱、私网 IP 或真实项目名。
pub(crate) fn build_distilled_pack_and_fingerprint(
    input: DistillInput<'_>,
) -> (ReportDistilledPack, String) {
    let DistillInput {
        period_key,
        start_date,
        end_date,
        sampled_sessions,
        vocabulary,
        annual_dialogue,
        themes,
        debug_story,
        human_moments,
    } = input;
    let top_terms = vocabulary
        .map(|v| {
            v.top_terms
                .iter()
                .take(12)
                .map(|term| term.text.privacy.clone())
                .collect()
        })
        .unwrap_or_default();
    let catchphrases = vocabulary
        .map(|v| {
            v.catchphrases
                .iter()
                .take(5)
                .map(|item| item.text.privacy.clone())
                .collect()
        })
        .unwrap_or_default();
    let ai_catchphrases = vocabulary
        .map(|v| {
            v.ai_catchphrases
                .iter()
                .take(5)
                .map(|item| item.text.privacy.clone())
                .collect()
        })
        .unwrap_or_default();
    let frequent_prompts = vocabulary
        .map(|v| {
            v.frequent_prompts
                .iter()
                .take(6)
                .map(|item| item.text.privacy.clone())
                .collect()
        })
        .unwrap_or_default();
    let slash_commands = vocabulary
        .map(|v| {
            v.slash_commands
                .iter()
                .take(5)
                .map(|item| item.command.privacy.clone())
                .collect()
        })
        .unwrap_or_default();
    let languages = vocabulary
        .map(|v| {
            v.languages
                .iter()
                .take(6)
                .map(|lang| lang.name.clone())
                .collect()
        })
        .unwrap_or_default();
    let prompt_style = vocabulary.map(|v| v.prompt_style.id);

    let distilled_themes = themes
        .map(|t| {
            t.themes
                .iter()
                .map(|cluster| ReportDistilledTheme {
                    id: cluster.id.clone(),
                    domain: cluster.domain,
                    session_count: cluster.session_count,
                    share_pct: cluster.share_pct,
                    keywords: cluster
                        .keywords
                        .iter()
                        .map(|kw| kw.privacy.clone())
                        .collect(),
                    peak_bucket: cluster.peak_bucket.clone(),
                    project_aliases: cluster
                        .projects
                        .iter()
                        .map(|proj| proj.alias.clone())
                        .collect(),
                })
                .collect()
        })
        .unwrap_or_default();
    let evolution_granularity = themes
        .map(|t| t.evolution_granularity)
        .unwrap_or(ReportEvolutionGranularity::None);
    let evolution_buckets = themes
        .map(|t| {
            t.evolution
                .iter()
                .map(|point| ReportDistilledEvolutionBucket {
                    bucket: point.bucket.clone(),
                    total_sessions: point.total_sessions,
                    dominant_theme_id: point.dominant_theme_id.clone(),
                    dominant_domain: point.dominant_domain,
                })
                .collect()
        })
        .unwrap_or_default();

    let distilled_debug = debug_story.map(|story| ReportDistilledDebugStory {
        date: story.date.clone(),
        project_alias: story.project_alias.clone(),
        turn_count: story.turn_count,
        verdict_id: story.verdict_id,
        acts: story
            .acts
            .iter()
            .map(|act| ReportDistilledDebugAct {
                kind: act.kind,
                excerpt: clean_code_free_excerpt(&act.excerpt.privacy, 140),
            })
            .collect(),
    });

    let distilled_moments = human_moments
        .map(|hm| {
            hm.moments
                .iter()
                .chain(hm.meltdown_moments.iter())
                .map(|item| ReportDistilledHumanMoment {
                    id: item.id.clone(),
                    tag: item.tag,
                    date: item.date.clone(),
                    project_alias: item.project_alias.clone(),
                    quote: clean_code_free_excerpt(&item.quote.privacy, 140),
                })
                .collect()
        })
        .unwrap_or_default();

    let pack = ReportDistilledPack {
        period_key: period_key.to_string(),
        start_date: start_date.to_string(),
        end_date: end_date.to_string(),
        sampled_sessions,
        top_terms,
        catchphrases,
        ai_catchphrases,
        frequent_prompts,
        slash_commands,
        languages,
        prompt_style,
        annual_dialogue,
        themes: distilled_themes,
        evolution_granularity,
        evolution_buckets,
        debug_story: distilled_debug,
        human_moments: distilled_moments,
    };

    let fingerprint = compute_distilled_fingerprint(&pack);
    (pack, fingerprint)
}

fn compute_distilled_fingerprint(pack: &ReportDistilledPack) -> String {
    let serialized = serde_json::to_string(pack).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(format!("distilled:v{ANALYZER_VERSION}:").as_bytes());
    hasher.update(serialized.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
