//! 推送前对正文与注入原文打码常见密钥（ADR 0026「脱敏」）。
//!
//! 内置规则覆盖常见密钥、数据库连接串和主流令牌前缀。用户可以再存一条自定义正则。
//! 绝对路径与项目名不打码：复盘需要它们。打码是兜底，没被规则命中的密钥仍会离开本机。

use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};

pub const PLACEHOLDER: &str = "[REDACTED]";

const DB_SCHEME: &str = "postgres(?:ql)?|mysql|mongodb|redis|rediss|amqp|amqps|mssql|sqlserver";
const MAX_CUSTOM_MATCHES: usize = 1_000;
const DB_URI_WHOLE_OFFSET: usize = 7;

struct Rules {
    private_key: Regex,
    /// 快速 ASCII 字面量预筛：一趟 SIMD 扫描标出 18 条定长前缀令牌中实际命中的规则。
    whole_prefix: Regex,
    /// 整串替换：这些格式本身就是密钥（不含 db_uri，db_uri 在 DB_URI_WHOLE_OFFSET 位置单独按 `://` 窗口扫描）。
    whole_token: Vec<Regex>,
    db_uri: Regex,
    /// `postgres:\/\/` 与 `postgres%3A%2F%2F` 先归一成 `scheme://`，再交给上面的连接串规则。
    escaped_scheme: Regex,
    percent_scheme: Regex,
    bearer_kw: Regex,
    bearer: Regex,
    /// 快速 ASCII 关键词预筛：只把紧跟 `=`/`:` 的候选窗口交给完整 `assignment` 正则。
    assignment_kw: Regex,
    /// `password=xxx`、`GITHUB_TOKEN=xxx`、`"api_key": "xxx"`：保留键名，只替换值。
    assignment: Regex,
}

fn rules() -> &'static Rules {
    static RULES: OnceLock<Rules> = OnceLock::new();
    RULES.get_or_init(|| {
        let escaped_scheme_pat =
            format!(r"(?i)\b((?:{DB_SCHEME})(?:\+[A-Za-z0-9]+)?):\\/\\/");
        let percent_scheme_pat =
            format!(r"(?i)\b((?:{DB_SCHEME})(?:\+[A-Za-z0-9]+)?)%3A%2F%2F");
        let private_key_pat =
            r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?(?:-----END [A-Z ]*PRIVATE KEY-----|\z)";
        let db_uri_pat = format!(r#"(?i)\b(?:{DB_SCHEME})(?:\+[A-Za-z0-9]+)?://[^\s'"<>]+"#);
        let whole_pats: [&str; 18] = [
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
        ];
        // 纯 ASCII 字面量分支，regex 内部会编译成 SIMD Teddy/Aho-Corasick 单趟扫描。
        let whole_prefix_pat = r"(?-u)sk-|gh[pousr]_|github_pat_|AKIA|ASIA|xox[abprs]-|AIza|eyJ|glpat-|gldt-|npm_|hf_|(?:sk|rk)_(?:live|test)_|dop_v1_|shpat_|SG\.|gsk_|sbp_|pypi-";
        let bearer_pat = r"(?i)\b(Bearer)\s+[A-Za-z0-9._~+/=\-]{16,}";
        // 值的几种写法各占一个捕获组（3 转义引号、4 双引号、5 单引号、6 已是占位符、7 裸值），
        // 好让替换保留原来的引号。转义引号是为了处理嵌在 JSON 字符串里的 JSON。
        let assignment_pat = r#"(?i)\b([A-Za-z0-9_\-]*(?:password|passwd|secret|api[_-]?key|access[_-]?token|auth[_-]?token|token))((?:\\?["'])?\s*[=:]\s*)(?:(\\")[^"\\\n]+\\"|(")[^"\n]+"|(')[^'\n]+'|(\[REDACTED\])|[^\s"',;&\)\]\}\\]+)"#;

        Rules {
            private_key: compile(private_key_pat),
            whole_prefix: compile(whole_prefix_pat),
            whole_token: whole_pats.into_iter().map(compile).collect(),
            db_uri: compile(&db_uri_pat),
            escaped_scheme: compile(&escaped_scheme_pat),
            percent_scheme: compile(&percent_scheme_pat),
            bearer_kw: compile(r"(?i-u)bearer"),
            bearer: compile(bearer_pat),
            assignment_kw: compile(r"(?i-u)password|passwd|secret|api[_-]?key|token"),
            assignment: compile(assignment_pat),
        }
    })
}

fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).expect("内置打码规则必须是合法正则")
}

/// 根据 `whole_prefix` 命中的前缀字面量返回对应的 `whole_token` 下标。
fn whole_token_index(prefix: &str) -> Option<usize> {
    match prefix.as_bytes() {
        b"sk-" => Some(0),
        [b'g', b'h', _, b'_'] => Some(1),
        b"github_pat_" => Some(2),
        b"AKIA" | b"ASIA" => Some(3),
        [b'x', b'o', b'x', _, b'-'] => Some(4),
        b"AIza" => Some(5),
        b"eyJ" => Some(6),
        b"glpat-" => Some(7),
        b"gldt-" => Some(8),
        b"npm_" => Some(9),
        b"hf_" => Some(10),
        b"sk_live_" | b"sk_test_" | b"rk_live_" | b"rk_test_" => Some(11),
        b"dop_v1_" => Some(12),
        b"shpat_" => Some(13),
        b"SG." => Some(14),
        b"gsk_" => Some(15),
        b"sbp_" => Some(16),
        b"pypi-" => Some(17),
        _ => None,
    }
}

/// 返回打码后的文本与打码处数。只跑内置规则。
pub fn redact(text: &str) -> (String, u32) {
    redact_with(text, None).expect("内置规则不会因自定义匹配中止")
}

pub fn redact_with(text: &str, custom: Option<&Regex>) -> Result<(String, u32), String> {
    let rules = rules();
    let mut count = 0u32;
    let mut current: Cow<'_, str> = Cow::Borrowed(text);

    // 1. 仅当出现转义/百分号编码分隔符时才归一连接串前缀（SIMD 子串预筛）。
    if current.contains(":\\/\\/") {
        if let Cow::Owned(next) = rules.escaped_scheme.replace_all(&current, "$1://") {
            current = Cow::Owned(next);
        }
    }
    if current.contains("%3") {
        if let Cow::Owned(next) = rules.percent_scheme.replace_all(&current, "$1://") {
            current = Cow::Owned(next);
        }
    }

    // 2. 私钥块：仅当出现精确字面量 `PRIVATE KEY-----` 时才扫描。
    if current.contains("PRIVATE KEY-----") {
        current = replace_counted(&rules.private_key, current, &mut count, |_| {
            PLACEHOLDER.to_string()
        });
    }

    // 3. 18 条定长前缀令牌 + `db_uri`（保持原顺序：`whole_token[0..7]` -> `db_uri` -> `whole_token[7..]`）。
    let mut whole_mask = 0u32;
    for matched in rules.whole_prefix.find_iter(&current) {
        if let Some(idx) = whole_token_index(matched.as_str()) {
            whole_mask |= 1u32 << idx;
        }
    }
    for (idx, rule) in rules.whole_token[..DB_URI_WHOLE_OFFSET].iter().enumerate() {
        if (whole_mask & (1u32 << idx)) != 0 {
            current = replace_counted(rule, current, &mut count, |_| PLACEHOLDER.to_string());
        }
    }
    if current.contains("://") {
        current = redact_db_uri_windows(rules, current, &mut count);
    }
    for (offset, rule) in rules.whole_token[DB_URI_WHOLE_OFFSET..].iter().enumerate() {
        let idx = DB_URI_WHOLE_OFFSET + offset;
        if (whole_mask & (1u32 << idx)) != 0 {
            current = replace_counted(rule, current, &mut count, |_| PLACEHOLDER.to_string());
        }
    }

    // 4. Bearer 令牌：ASCII 关键词预筛后只扫候选窗口。
    if rules.bearer_kw.is_match(&current) {
        current = redact_bearer_windows(rules, current, &mut count);
    }

    // 5. 键值赋值：ASCII 关键词 + 紧随 `=`/`:` 校验后，只对命中窗口跑完整正则。
    current = redact_assignment_windows(rules, current, &mut count);

    if let Some(rule) = custom {
        current = apply_custom(current, rule, &mut count)?;
    }
    Ok((current.into_owned(), count))
}

fn step_back_one_char(text: &str, byte_idx: usize) -> usize {
    if byte_idx == 0 {
        return 0;
    }
    let mut i = byte_idx - 1;
    while i > 0 && !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn push_merged_window(windows: &mut Vec<(usize, usize)>, start: usize, end: usize) {
    if let Some((_, last_end)) = windows.last_mut() {
        if start <= *last_end {
            if end > *last_end {
                *last_end = end;
            }
            return;
        }
    }
    windows.push((start, end));
}

fn apply_on_windows<'a>(
    rule: &Regex,
    text: Cow<'a, str>,
    windows: &[(usize, usize)],
    count: &mut u32,
    replacement: impl Fn(&Captures<'_>) -> String,
) -> Cow<'a, str> {
    if windows.is_empty() {
        return text;
    }
    let mut out: Option<String> = None;
    let mut copied_until = 0usize;
    for &(start, end) in windows {
        let slice = &text[start..end];
        let replaced = rule.replace_all(slice, |caps: &Captures<'_>| {
            let next = replacement(caps);
            // 值本来就是占位符的赋值不算新的一处，否则二次打码会虚增数字。
            if next != caps[0] {
                *count += 1;
            }
            next
        });
        if let Cow::Owned(owned) = replaced {
            let buf = out.get_or_insert_with(|| String::with_capacity(text.len()));
            buf.push_str(&text[copied_until..start]);
            buf.push_str(&owned);
            copied_until = end;
        }
    }
    match out {
        Some(mut buf) => {
            buf.push_str(&text[copied_until..]);
            Cow::Owned(buf)
        }
        None => text,
    }
}

fn redact_db_uri_windows<'a>(rules: &Rules, text: Cow<'a, str>, count: &mut u32) -> Cow<'a, str> {
    let bytes = text.as_bytes();
    let mut windows: Vec<(usize, usize)> = Vec::new();
    for (pos, _) in text.match_indices("://") {
        let mut scheme_start = pos;
        while scheme_start > 0
            && (bytes[scheme_start - 1].is_ascii_alphanumeric() || bytes[scheme_start - 1] == b'+')
        {
            scheme_start -= 1;
        }
        if scheme_start == pos {
            continue;
        }
        // 只保留已知数据库协议（含首字母快筛），直接跳过 https://、http://、file:// 等常见 URL。
        let first = bytes[scheme_start].to_ascii_lowercase();
        if !matches!(first, b'p' | b'm' | b'r' | b'a' | b's') {
            continue;
        }
        let win_start = step_back_one_char(&text, scheme_start);
        let mut win_end = pos + 3;
        while win_end < bytes.len() {
            let ch = text[win_end..].chars().next().unwrap();
            if ch.is_whitespace() || matches!(ch, '\'' | '"' | '<' | '>') {
                break;
            }
            win_end += ch.len_utf8();
        }
        push_merged_window(&mut windows, win_start, win_end);
    }
    apply_on_windows(&rules.db_uri, text, &windows, count, |_| {
        PLACEHOLDER.to_string()
    })
}

fn redact_bearer_windows<'a>(rules: &Rules, text: Cow<'a, str>, count: &mut u32) -> Cow<'a, str> {
    let bytes = text.as_bytes();
    let mut windows: Vec<(usize, usize)> = Vec::new();
    for matched in rules.bearer_kw.find_iter(&text) {
        let mut idx = matched.end();
        let after_kw = &text[idx..];
        let mut ws_len = 0usize;
        for ch in after_kw.chars() {
            if ch.is_whitespace() {
                ws_len += ch.len_utf8();
            } else {
                break;
            }
        }
        if ws_len == 0 {
            continue;
        }
        idx += ws_len;
        let tok_start = idx;
        while idx < bytes.len()
            && (bytes[idx].is_ascii_alphanumeric()
                || matches!(bytes[idx], b'.' | b'_' | b'~' | b'+' | b'/' | b'=' | b'-'))
        {
            idx += 1;
        }
        if idx - tok_start < 16 {
            continue;
        }
        let win_start = step_back_one_char(&text, matched.start());
        push_merged_window(&mut windows, win_start, idx);
    }
    apply_on_windows(&rules.bearer, text, &windows, count, |caps| {
        format!("{} {PLACEHOLDER}", &caps[1])
    })
}

/// 检查关键词之后是否紧跟 `((?:\\?["'])?\s*[=:]\s*)`，若是则返回跳过赋值符与空白后的字节偏移。
fn assignment_value_start(text: &str, after_kw: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut idx = after_kw;
    if idx < bytes.len() {
        if bytes[idx] == b'\\' && idx + 1 < bytes.len() && matches!(bytes[idx + 1], b'"' | b'\'') {
            idx += 2;
        } else if matches!(bytes[idx], b'"' | b'\'') {
            idx += 1;
        }
    }
    while idx < bytes.len() {
        let ch = text[idx..].chars().next().unwrap();
        if ch.is_whitespace() {
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    if idx >= bytes.len() || !matches!(bytes[idx], b'=' | b':') {
        return None;
    }
    idx += 1;
    while idx < bytes.len() {
        let ch = text[idx..].chars().next().unwrap();
        if ch.is_whitespace() {
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    Some(idx)
}

fn redact_assignment_windows<'a>(
    rules: &Rules,
    text: Cow<'a, str>,
    count: &mut u32,
) -> Cow<'a, str> {
    let bytes = text.as_bytes();
    let mut windows: Vec<(usize, usize)> = Vec::new();
    for matched in rules.assignment_kw.find_iter(&text) {
        let Some(val_start) = assignment_value_start(&text, matched.end()) else {
            continue;
        };
        let mut ident_start = matched.start();
        while ident_start > 0
            && (bytes[ident_start - 1].is_ascii_alphanumeric()
                || matches!(bytes[ident_start - 1], b'_' | b'-'))
        {
            ident_start -= 1;
        }
        let win_start = step_back_one_char(&text, ident_start);
        // 所有值分支都不跨换行，扫到该行末尾（含 `\n`）即可保证与全文匹配完全一致。
        let win_end = bytes[val_start..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |offset| val_start + offset + 1);
        push_merged_window(&mut windows, win_start, win_end);
    }
    apply_on_windows(&rules.assignment, text, &windows, count, |caps| {
        if caps.get(6).is_some() {
            return caps[0].to_string();
        }
        let quote = (3..=5)
            .find_map(|group| caps.get(group))
            .map_or("", |m| m.as_str());
        format!("{}{}{quote}{PLACEHOLDER}{quote}", &caps[1], &caps[2])
    })
}

/// 已经打成占位符的区间不再匹配，保证二次打码不改文本、也不再计数。
/// 匹配次数超过上限就中止，不把半截结果交出去。
fn apply_custom<'a>(
    text: Cow<'a, str>,
    rule: &Regex,
    count: &mut u32,
) -> Result<Cow<'a, str>, String> {
    let mut hits = Vec::new();
    for matched in rule.find_iter(&text) {
        hits.push((matched.start(), matched.end()));
        if hits.len() > MAX_CUSTOM_MATCHES {
            return Err("自定义规则匹配过多，这次预览或推送已中止".to_string());
        }
    }
    if hits.is_empty() {
        return Ok(text);
    }
    let ranges = placeholder_ranges(&text);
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
    if last == 0 {
        return Ok(text);
    }
    out.push_str(&text[last..]);
    Ok(Cow::Owned(out))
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
    apply_custom(Cow::Borrowed(sample), &rule, &mut count)?;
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

fn replace_counted<'a>(
    rule: &Regex,
    text: Cow<'a, str>,
    count: &mut u32,
    replacement: impl Fn(&Captures<'_>) -> String,
) -> Cow<'a, str> {
    match rule.replace_all(&text, |caps: &Captures<'_>| {
        let replaced = replacement(caps);
        // 值本来就是占位符的赋值不算新的一处，否则二次打码会虚增数字。
        if replaced != caps[0] {
            *count += 1;
        }
        replaced
    }) {
        Cow::Borrowed(_) => text,
        Cow::Owned(owned) => Cow::Owned(owned),
    }
}
