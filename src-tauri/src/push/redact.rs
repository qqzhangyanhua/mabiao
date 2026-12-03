//! 推送前对正文与注入原文打码常见密钥（ADR 0026「脱敏」）。
//!
//! 内置规则覆盖常见密钥、数据库连接串和主流令牌前缀。用户可以再存一条自定义正则。
//! 绝对路径与项目名不打码：复盘需要它们。打码是兜底，没被规则命中的密钥仍会离开本机。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};

pub const PLACEHOLDER: &str = "[REDACTED]";

const DB_SCHEME: &str = "postgres(?:ql)?|mysql|mongodb|redis|rediss|amqp|amqps|mssql|sqlserver";
const MAX_CUSTOM_MATCHES: usize = 1_000;

struct Rules {
    private_key: Regex,
    /// 整串替换：这些格式本身就是密钥。
    whole_token: Vec<Regex>,
    /// `postgres:\/\/` 与 `postgres%3A%2F%2F` 先归一成 `scheme://`，再交给上面的连接串规则。
    escaped_scheme: Regex,
    percent_scheme: Regex,
    bearer: Regex,
    /// `password=xxx`、`GITHUB_TOKEN=xxx`、`"api_key": "xxx"`：保留键名，只替换值。
    assignment: Regex,
}

fn rules() -> &'static Rules {
    static RULES: OnceLock<Rules> = OnceLock::new();
    RULES.get_or_init(|| Rules {
        private_key: compile(
            r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?(?:-----END [A-Z ]*PRIVATE KEY-----|\z)",
        ),
        whole_token: {
            let mut compiled: Vec<Regex> = [
                // OpenAI / Anthropic 等：sk-、sk-ant-、sk-proj-
                r"\bsk-[A-Za-z0-9_\-]{16,}",
                r"\bgh[pousr]_[A-Za-z0-9]{30,}",
                r"\bgithub_pat_[A-Za-z0-9_]{20,}",
                r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b",
                r"\bxox[abprs]-[A-Za-z0-9\-]{10,}",
                r"\bAIza[0-9A-Za-z_\-]{35}\b",
                r"\beyJ[A-Za-z0-9_\-]{8,}\.eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]+",
                // 主流平台令牌前缀。长度门槛避开 hf_hub、glpat 这种短标识。
                r"\bglpat-[A-Za-z0-9_\-]{16,}",
                r"\bgldt-[A-Za-z0-9_\-]{16,}",
                r"\bnpm_[A-Za-z0-9]{20,}",
                r"\bhf_[A-Za-z0-9]{20,}",
                r"\b(?:sk|rk)_(?:live|test)_[A-Za-z0-9]{16,}",
                r"\bdop_v1_[A-Za-z0-9]{20,}",
                r"\bshpat_[A-Za-z0-9]{16,}",
                r"\bSG\.[A-Za-z0-9_\-]{16,}\.[A-Za-z0-9_\-]{16,}",
                r"\bgsk_[A-Za-z0-9]{20,}",
                r"\bsbp_[A-Za-z0-9]{20,}",
                r"\bpypi-[A-Za-z0-9_\-]{16,}",
            ]
            .into_iter()
            .map(compile)
            .collect();
            // 带用户信息的数据库连接串。scheme 后可以有 +驱动，不碰 postgres_client 这类标识符。
            compiled.insert(
                7,
                compile(&format!(
                    r#"(?i)\b(?:{DB_SCHEME})(?:\+[A-Za-z0-9]+)?://[^\s'"<>]+"#
                )),
            );
            compiled
        },
        escaped_scheme: compile(&format!(
            r"(?i)\b((?:{DB_SCHEME})(?:\+[A-Za-z0-9]+)?):\\/\\/"
        )),
        percent_scheme: compile(&format!(
            r"(?i)\b((?:{DB_SCHEME})(?:\+[A-Za-z0-9]+)?)%3A%2F%2F"
        )),
        bearer: compile(r"(?i)\b(Bearer)\s+[A-Za-z0-9._~+/=\-]{16,}"),
        // 值的几种写法各占一个捕获组（3 转义引号、4 双引号、5 单引号、6 已是占位符、7 裸值），
        // 好让替换保留原来的引号。转义引号是为了处理嵌在 JSON 字符串里的 JSON。
        assignment: compile(
            r#"(?i)\b([A-Za-z0-9_\-]*(?:password|passwd|secret|api[_-]?key|access[_-]?token|auth[_-]?token|token))((?:\\?["'])?\s*[=:]\s*)(?:(\\")[^"\\\n]+\\"|(")[^"\n]+"|(')[^'\n]+'|(\[REDACTED\])|[^\s"',;&\)\]\}\\]+)"#,
        ),
    })
}

fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).expect("内置打码规则必须是合法正则")
}

/// 返回打码后的文本与打码处数。只跑内置规则。
pub fn redact(text: &str) -> (String, u32) {
    redact_with(text, None).expect("内置规则不会因自定义匹配中止")
}

pub fn redact_with(text: &str, custom: Option<&Regex>) -> Result<(String, u32), String> {
    let rules = rules();
    let mut count = 0u32;
    let mut current = reveal_database_schemes(text);

    current = replace_counted(&rules.private_key, &current, &mut count, |_| {
        PLACEHOLDER.to_string()
    });
    for rule in &rules.whole_token {
        current = replace_counted(rule, &current, &mut count, |_| PLACEHOLDER.to_string());
    }
    current = replace_counted(&rules.bearer, &current, &mut count, |caps| {
        format!("{} {PLACEHOLDER}", &caps[1])
    });
    current = replace_counted(&rules.assignment, &current, &mut count, |caps| {
        if caps.get(6).is_some() {
            return caps[0].to_string();
        }
        let quote = (3..=5)
            .find_map(|group| caps.get(group))
            .map_or("", |m| m.as_str());
        format!("{}{}{quote}{PLACEHOLDER}{quote}", &caps[1], &caps[2])
    });
    if let Some(rule) = custom {
        current = apply_custom(&current, rule, &mut count)?;
    }
    Ok((current, count))
}

/// `postgres:\/\/` 与 `postgres%3A%2F%2F` 先归一成 `scheme://`，再走连接串规则。
fn reveal_database_schemes(text: &str) -> String {
    let rules = rules();
    let once = rules.escaped_scheme.replace_all(text, "$1://");
    rules
        .percent_scheme
        .replace_all(&once, "$1://")
        .into_owned()
}

/// 已经打成占位符的区间不再匹配，保证二次打码不改文本、也不再计数。
/// 匹配次数超过上限就中止，不把半截结果交出去。
fn apply_custom(text: &str, rule: &Regex, count: &mut u32) -> Result<String, String> {
    let ranges = placeholder_ranges(text);
    let mut hits = Vec::new();
    for matched in rule.find_iter(text) {
        hits.push((matched.start(), matched.end()));
        if hits.len() > MAX_CUSTOM_MATCHES {
            return Err("自定义规则匹配过多，这次预览或推送已中止".to_string());
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (start, end) in hits {
        if overlaps_placeholder(&ranges, start, end) {
            continue;
        }
        out.push_str(&text[last..start]);
        out.push_str(PLACEHOLDER);
        last = end;
        *count += 1;
    }
    out.push_str(&text[last..]);
    Ok(out)
}

fn placeholder_ranges(text: &str) -> Vec<(usize, usize)> {
    text.match_indices(PLACEHOLDER)
        .map(|(start, _)| (start, start + PLACEHOLDER.len()))
        .collect()
}

fn overlaps_placeholder(ranges: &[(usize, usize)], start: usize, end: usize) -> bool {
    let from = ranges.partition_point(|&(_, range_end)| range_end <= start);
    let to = ranges.partition_point(|&(range_start, _)| range_start < end);
    ranges[from..to]
        .iter()
        .any(|&(range_start, range_end)| start < range_end && end > range_start)
}

const MAX_PATTERN_CHARS: usize = 256;

/// 空串不是一条规则。能匹配空文本的正则会把正文打成占位符，保存前拒绝。
pub fn compile_custom(pattern: &str) -> Result<Regex, String> {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return Err("正则不能为空".to_string());
    }
    if pattern.chars().count() > MAX_PATTERN_CHARS {
        return Err(format!("正则最多 {MAX_PATTERN_CHARS} 个字符"));
    }
    let rule = Regex::new(pattern).map_err(|error| format!("正则不合法：{error}"))?;
    if rule.is_match("") {
        return Err("正则不能匹配空串".to_string());
    }
    let dense = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 .,";
    let dense_hits = rule.find_iter(dense).take(dense.len()).count();
    if dense_hits > dense.len() / 4 {
        return Err("正则匹配太密，不能当作脱敏规则".to_string());
    }
    let probe = format!("custom-secret-42 {PLACEHOLDER}");
    let (once, _) = redact_with(&probe, Some(&rule))?;
    let (twice, second) = redact_with(&once, Some(&rule))?;
    if twice != once || second != 0 {
        return Err("这个正则二次打码还会改文本".to_string());
    }
    Ok(rule)
}

/// 只数这条自定义正则会打掉几处，不含内置规则。
pub fn preview_custom(pattern: &str, sample: &str) -> Result<u32, String> {
    let rule = compile_custom(pattern)?;
    let mut count = 0;
    apply_custom(sample, &rule, &mut count)?;
    Ok(count)
}

pub const CONFIG_FILE: &str = "push_redaction.json";

pub fn config_beside_history(history: &Path) -> PathBuf {
    history.with_file_name(CONFIG_FILE)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionConfig {
    #[serde(default)]
    pub pattern: String,
}

pub fn read_config(path: &Path) -> Result<RedactionConfig, String> {
    match fs::read_to_string(path) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|error| format!("自定义脱敏配置不是 JSON：{error}"))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(RedactionConfig::default())
        }
        Err(error) => Err(format!("读取自定义脱敏失败：{error}")),
    }
}

/// 空正则表示清掉自定义规则。不合法的正则不会落盘。
pub fn write_config(path: &Path, pattern: &str) -> Result<RedactionConfig, String> {
    let pattern = pattern.trim();
    if !pattern.is_empty() {
        compile_custom(pattern)?;
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let config = RedactionConfig {
        pattern: pattern.to_string(),
    };
    let temp = path.with_extension("json.tmp");
    fs::write(
        &temp,
        serde_json::to_string_pretty(&config).map_err(|error| error.to_string())?,
    )
    .map_err(|error| format!("保存自定义脱敏失败：{error}"))?;
    fs::rename(&temp, path).map_err(|error| {
        let _ = fs::remove_file(&temp);
        format!("保存自定义脱敏失败：{error}")
    })?;
    Ok(config)
}

pub fn load_rule(path: &Path) -> Result<Option<Regex>, String> {
    let pattern = read_config(path)?.pattern;
    if pattern.trim().is_empty() {
        return Ok(None);
    }
    compile_custom(&pattern).map(Some)
}

fn replace_counted(
    rule: &Regex,
    text: &str,
    count: &mut u32,
    replacement: impl Fn(&Captures<'_>) -> String,
) -> String {
    rule.replace_all(text, |caps: &Captures<'_>| {
        let replaced = replacement(caps);
        // 值本来就是占位符的赋值不算新的一处，否则二次打码会虚增数字。
        if replaced != caps[0] {
            *count += 1;
        }
        replaced
    })
    .into_owned()
}
