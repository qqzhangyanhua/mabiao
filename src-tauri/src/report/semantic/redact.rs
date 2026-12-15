//! Stage 2 双字段隐私脱敏管线（ADR 0039）。
//!
//! 1. 基线脱敏：强制复用 `crate::push::redact::redact`，所有密钥、令牌、私钥与数据库连接串
//!    永远不会以明文进入返回 DTO；
//! 2. 隐私全打码版：在基线之上叠加用户名路径归一（`/Users/x`、`/home/x`、`C:\Users\x` -> `~`）、
//!    邮箱打码（`[EMAIL]`）、私网/回环 IPv4 打码（`[PRIVATE_IP]`）与周期内一致的
//!    `Project-01`… 项目匿名代号替换，供前端零正则 0ms 切换。

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

use regex::{Captures, Regex};

use crate::domain::ReportRedactedText;
use crate::report::wrapped::is_placeholder_project;

pub const EMAIL_PLACEHOLDER: &str = "[EMAIL]";
pub const PRIVATE_IP_PLACEHOLDER: &str = "[PRIVATE_IP]";

struct PrivacyRules {
    unix_home: Regex,
    windows_home: Regex,
    email: Regex,
    private_ip: Regex,
}

fn privacy_rules() -> &'static PrivacyRules {
    static RULES: OnceLock<PrivacyRules> = OnceLock::new();
    RULES.get_or_init(|| PrivacyRules {
        // macOS `/Users/<user>` 与 Linux `/home/<user>`（避免误伤 `/Users/Shared`）
        unix_home: compile(r"(?i)(/(?:Users|home)/)([^/\s'`\x22<>()\[\]{}:;,]+)"),
        // Windows `C:\Users\<user>` 或 `C:/Users/<user>`
        windows_home: compile(r"(?i)([A-Za-z]:[\\/]+Users[\\/]+)([^\\/\s'`\x22<>()\[\]{}:;,]+)"),
        // 常见邮箱地址；要求 `@` 前有本地名、`@` 后有域名+TLD，不误伤 `@scope/pkg`
        email: compile(r"\b[A-Za-z0-9._%+\-]+@[A-Za-z0-9](?:[A-Za-z0-9\-]*[A-Za-z0-9])?(?:\.[A-Za-z0-9](?:[A-Za-z0-9\-]*[A-Za-z0-9])?)*\.[A-Za-z]{2,}\b"),
        // 私网与回环 IPv4（10/8、172.16-31/12、192.168/16、127/8，可选 :port）；
        // 边界校验在 `mask_private_ips` 中进行，避免 `v10.0.0.1` 或 `1.10.0.0.1` 误判。
        private_ip: compile(
            r"(?:(?:10|127)\.(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\.(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\.(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)|192\.168\.(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\.(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)|172\.(?:1[6-9]|2\d|3[0-1])\.(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\.(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d))(?::\d{1,5})?",
        ),
    })
}

fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).expect("报告隐私脱敏规则必须是合法正则")
}

/// 基线脱敏：复用推送内置密钥/令牌/数据库连接串规则。
pub fn redact_baseline(text: &str) -> String {
    crate::push::redact::redact(text).0
}

/// 隐私全打码版：基线密钥脱敏 + 用户名路径归一 + 邮箱 + 私网 IP + 真实项目名替换。
pub fn redact_privacy(text: &str, project_aliases: &BTreeMap<String, String>) -> String {
    let baseline = redact_baseline(text);
    redact_privacy_from_baseline(&baseline, project_aliases)
}

fn redact_privacy_from_baseline(
    baseline: &str,
    project_aliases: &BTreeMap<String, String>,
) -> String {
    let rules = privacy_rules();
    // 先归一化用户家目录路径，再替换项目路径与项目名，确保 `/Users/alice/foo` 与 `~/foo` 都能命别名。
    let mut current = normalize_home_paths(baseline, rules);
    current = replace_project_names(&current, project_aliases, rules);
    current = rules
        .email
        .replace_all(&current, EMAIL_PLACEHOLDER)
        .into_owned();
    current = mask_private_ips(&current, &rules.private_ip);
    current
}

fn mask_private_ips(text: &str, rule: &Regex) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for matched in rule.find_iter(text) {
        let start = matched.start();
        let end = matched.end();
        let left_ok = text[..start]
            .chars()
            .next_back()
            .is_none_or(|ch| !ch.is_ascii_alphanumeric() && ch != '_' && ch != '.');
        let right_ok = text[end..]
            .chars()
            .next()
            .is_none_or(|ch| !ch.is_ascii_alphanumeric() && ch != '_' && ch != '.');
        if left_ok && right_ok {
            out.push_str(&text[last..start]);
            out.push_str(PRIVATE_IP_PLACEHOLDER);
            last = end;
        }
    }
    if last == 0 {
        return text.to_string();
    }
    out.push_str(&text[last..]);
    out
}

/// 成对脱敏工具调用名（对 MCP 的 `__` 分段边界同样生效，防止 `mcp__proj__token` 绕过词边界）。
pub fn redact_tool_name(
    name: &str,
    project_aliases: &BTreeMap<String, String>,
) -> ReportRedactedText {
    if !name.contains("__") {
        return redact_pair(name, project_aliases);
    }
    let parts: Vec<ReportRedactedText> = name
        .split("__")
        .map(|segment| redact_pair(segment, project_aliases))
        .collect();
    ReportRedactedText {
        baseline: parts
            .iter()
            .map(|p| p.baseline.as_str())
            .collect::<Vec<_>>()
            .join("__"),
        privacy: parts
            .iter()
            .map(|p| p.privacy.as_str())
            .collect::<Vec<_>>()
            .join("__"),
    }
}

/// 成对输出基线脱敏版与隐私全打码版（基线只跑一次）。
pub fn redact_pair(text: &str, project_aliases: &BTreeMap<String, String>) -> ReportRedactedText {
    let baseline = redact_baseline(text);
    let privacy = redact_privacy_from_baseline(&baseline, project_aliases);
    ReportRedactedText { baseline, privacy }
}

fn normalize_home_paths(text: &str, rules: &PrivacyRules) -> String {
    let unix = rules
        .unix_home
        .replace_all(text, |caps: &Captures<'_>| {
            let user = &caps[2];
            if user.eq_ignore_ascii_case("shared") {
                caps[0].to_string()
            } else {
                "~".to_string()
            }
        })
        .into_owned();
    rules
        .windows_home
        .replace_all(&unix, |caps: &Captures<'_>| {
            let user = &caps[2];
            if user.eq_ignore_ascii_case("public") || user.eq_ignore_ascii_case("default") {
                caps[0].to_string()
            } else {
                "~".to_string()
            }
        })
        .into_owned()
}

struct ProjectReplacement {
    needle: String,
    alias: String,
    ascii_boundary: bool,
}

fn replace_project_names(
    text: &str,
    project_aliases: &BTreeMap<String, String>,
    rules: &PrivacyRules,
) -> String {
    if project_aliases.is_empty() {
        return text.to_string();
    }
    let mut replacements: Vec<ProjectReplacement> = Vec::new();
    for (raw_project, alias) in project_aliases {
        let trimmed = raw_project.trim();
        if trimmed.is_empty() {
            continue;
        }
        let normalized_path = normalize_home_paths(trimmed, rules);
        if normalized_path.len() >= 3 {
            replacements.push(ProjectReplacement {
                needle: normalized_path.clone(),
                alias: alias.clone(),
                ascii_boundary: false,
            });
        }
        if trimmed != normalized_path && trimmed.len() >= 3 {
            replacements.push(ProjectReplacement {
                needle: trimmed.to_string(),
                alias: alias.clone(),
                ascii_boundary: false,
            });
        }
        if !is_placeholder_project(trimmed) {
            if let Some(base) = project_basename(trimmed) {
                // 过短的目录名（< 3 字符）易误伤常规缩写，仅对 >= 3 字符的独立项目名按词边界替换。
                if base.chars().count() >= 3 {
                    replacements.push(ProjectReplacement {
                        needle: base,
                        alias: alias.clone(),
                        ascii_boundary: true,
                    });
                }
            }
        }
    }
    // 最长匹配优先，避免短名截断完整路径或复合项目名。
    replacements.sort_by(|a, b| {
        b.needle
            .len()
            .cmp(&a.needle.len())
            .then_with(|| a.needle.cmp(&b.needle))
    });
    replacements.dedup_by(|a, b| a.needle.eq_ignore_ascii_case(&b.needle));

    let mut current = text.to_string();
    for item in replacements {
        current =
            replace_case_insensitive(&current, &item.needle, &item.alias, item.ascii_boundary);
    }
    current
}

fn project_basename(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return None;
    }
    Path::new(trimmed)
        .file_name()
        .map(|name| name.to_string_lossy().trim().to_string())
        .filter(|name| !name.is_empty())
}

fn replace_case_insensitive(
    haystack: &str,
    needle: &str,
    replacement: &str,
    ascii_boundary: bool,
) -> String {
    if needle.is_empty() || haystack.len() < needle.len() {
        return haystack.to_string();
    }
    // 仅当 needle 是纯 ASCII 时走安全的零偏移 ASCII 大小写匹配；含非 ASCII 时走精确匹配避免字节偏移错位。
    if !needle.is_ascii() {
        return haystack.replace(needle, replacement);
    }
    let hay_bytes = haystack.as_bytes();
    let needle_lower: Vec<u8> = needle.bytes().map(|b| b.to_ascii_lowercase()).collect();
    let nlen = needle_lower.len();
    let mut out = String::with_capacity(haystack.len());
    let mut index = 0usize;
    let mut last = 0usize;
    while index + nlen <= hay_bytes.len() {
        let matched = hay_bytes[index..index + nlen]
            .iter()
            .zip(needle_lower.iter())
            .all(|(h, n)| h.to_ascii_lowercase() == *n);
        if matched && (!ascii_boundary || has_ascii_word_boundary(haystack, index, index + nlen)) {
            out.push_str(&haystack[last..index]);
            out.push_str(replacement);
            index += nlen;
            last = index;
        } else {
            index += 1;
            while index < hay_bytes.len() && !haystack.is_char_boundary(index) {
                index += 1;
            }
        }
    }
    if last == 0 {
        return haystack.to_string();
    }
    out.push_str(&haystack[last..]);
    out
}

fn has_ascii_word_boundary(text: &str, start: usize, end: usize) -> bool {
    let left_ok = text[..start]
        .chars()
        .next_back()
        .is_none_or(|ch| !is_ident_ascii(ch));
    let right_ok = text[end..]
        .chars()
        .next()
        .is_none_or(|ch| !is_ident_ascii(ch));
    left_ok && right_ok
}

fn is_ident_ascii(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
}
