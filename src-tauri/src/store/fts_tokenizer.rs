//! 统一的 FTS5 `unicode61` 词元预处理器与查询构造器（ADR 0038）。
//!
//! 写入侧与查询侧共用同一套切分规则：
//! - CJK（汉字 / 假名 / 谚文）连续串切出重叠 2-gram，写入时另保留尾字 1-gram；
//! - 非 CJK 字母数字标识符保留原词，并在存在 camelCase / PascalCase 边界时拆分词段；
//! - 含 `%XX` URL 编码的片段同时解码后按同一规则切分。

const MIN_UNICODE61_QUERY_CHARS: usize = 2;
const ASCII_PREFIX_MIN_CHARS: usize = 3;
const MAX_UNICODE61_QUERY_TERMS: usize = 24;
const MAX_QUERY_CHARS: usize = 512;

const TRIGRAM_MIN_CHARS: usize = 3;
const MAX_TRIGRAM_TERMS: usize = 16;
const MAX_TRIGRAM_CHARS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokenAtom {
    CjkRun(String),
    Word {
        raw: String,
        camel_parts: Vec<String>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CharKind {
    Cjk,
    Word,
    Separator,
}

fn is_cjk(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xF900..=0xFAFF
            | 0x20000..=0x2A6DF
            | 0x2A700..=0x2B73F
            | 0x2B740..=0x2B81F
            | 0x2B820..=0x2CEAF
            | 0x2CEB0..=0x2EBEF
            | 0x30000..=0x3134F
            | 0x2F800..=0x2FA1F
            | 0x3041..=0x3096
            | 0x309D..=0x309F
            | 0x30A1..=0x30FA
            | 0x30FC..=0x30FF
            | 0x31F0..=0x31FF
            | 0xFF66..=0xFF9F
            | 0x1100..=0x11FF
            | 0x3130..=0x318F
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7AF
            | 0xD7B0..=0xD7FF
    )
}

fn classify_char(ch: char) -> CharKind {
    if is_cjk(ch) {
        CharKind::Cjk
    } else if ch.is_alphanumeric() {
        CharKind::Word
    } else {
        CharKind::Separator
    }
}

fn split_camel_case(word: &str) -> Vec<String> {
    if !word.chars().any(char::is_uppercase) {
        return Vec::new();
    }
    let chars: Vec<char> = word.chars().collect();
    if chars.len() < 2 {
        return Vec::new();
    }
    let mut parts = Vec::new();
    let mut start = 0usize;
    for i in 1..chars.len() {
        let prev = chars[i - 1];
        let curr = chars[i];
        let next_is_lower = chars.get(i + 1).is_some_and(|ch| ch.is_lowercase());
        let is_boundary = (!prev.is_uppercase() && curr.is_uppercase())
            || (prev.is_uppercase() && curr.is_uppercase() && next_is_lower);
        if is_boundary {
            parts.push(chars[start..i].iter().collect());
            start = i;
        }
    }
    if start == 0 {
        return Vec::new();
    }
    parts.push(chars[start..].iter().collect());
    parts
}

fn tokenize_atoms(input: &str) -> (Vec<TokenAtom>, bool) {
    let mut atoms = Vec::new();
    let mut kind = CharKind::Separator;
    let mut start = 0usize;

    let flush = |atoms: &mut Vec<TokenAtom>, kind: CharKind, slice: &str| {
        if slice.is_empty() {
            return;
        }
        match kind {
            CharKind::Cjk => atoms.push(TokenAtom::CjkRun(slice.to_string())),
            CharKind::Word => atoms.push(TokenAtom::Word {
                raw: slice.to_string(),
                camel_parts: split_camel_case(slice),
            }),
            CharKind::Separator => {}
        }
    };

    for (idx, ch) in input.char_indices() {
        let next_kind = classify_char(ch);
        if next_kind != kind {
            flush(&mut atoms, kind, &input[start..idx]);
            kind = next_kind;
            start = idx;
        }
    }
    flush(&mut atoms, kind, &input[start..]);
    let ends_with_atom = kind != CharKind::Separator;
    (atoms, ends_with_atom)
}

pub(crate) fn decode_percent_byte(hi: u8, lo: u8) -> Option<u8> {
    let hex = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    };
    Some((hex(hi)? << 4) | hex(lo)?)
}

pub(crate) fn decode_percent_text(input: &str) -> Option<String> {
    if !input.contains('%') {
        return None;
    }
    let bytes = input.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut changed = false;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(value) = decode_percent_byte(bytes[i + 1], bytes[i + 2]) {
                decoded.push(value);
                changed = true;
                i += 3;
                continue;
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    if !changed {
        return None;
    }
    Some(String::from_utf8_lossy(&decoded).into_owned())
}

pub(crate) fn encode_non_ascii_and_spaces(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut utf8 = [0u8; 4];
    for ch in input.chars() {
        if !ch.is_ascii() || ch.is_ascii_whitespace() {
            for &byte in ch.encode_utf8(&mut utf8).as_bytes() {
                use std::fmt::Write as _;
                let _ = write!(&mut out, "%{byte:02X}");
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn push_index_token(out: &mut String, token: &str) {
    if token.is_empty() {
        return;
    }
    if !out.is_empty() {
        out.push(' ');
    }
    out.push_str(token);
}

fn emit_cjk_run_for_index(out: &mut String, run: &str) {
    let mut prev: Option<char> = None;
    for ch in run.chars() {
        if let Some(first) = prev {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push(first);
            out.push(ch);
        }
        prev = Some(ch);
    }
    if let Some(last) = prev {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push(last);
    }
}

fn emit_camel_parts_for_index(out: &mut String, word: &str) {
    if !word.chars().any(char::is_uppercase) {
        return;
    }
    let mut iter = word.char_indices().peekable();
    let Some((_, mut prev)) = iter.next() else {
        return;
    };
    if iter.peek().is_none() {
        return;
    }
    let mut start = 0usize;
    let mut found_boundary = false;
    while let Some((idx, curr)) = iter.next() {
        let next_is_lower = iter.peek().is_some_and(|&(_, ch)| ch.is_lowercase());
        let is_boundary = (!prev.is_uppercase() && curr.is_uppercase())
            || (prev.is_uppercase() && curr.is_uppercase() && next_is_lower);
        if is_boundary {
            push_index_token(out, &word[start..idx]);
            start = idx;
            found_boundary = true;
        }
        prev = curr;
    }
    if found_boundary {
        push_index_token(out, &word[start..]);
    }
}

/// 流式扫描切词并直接写入 `out`，省掉写入路径上的 `Vec<TokenAtom>` / per-word `String` / `Vec<char>` 分配。
fn emit_text_for_index(out: &mut String, input: &str) {
    let mut kind = CharKind::Separator;
    let mut start = 0usize;

    let flush = |out: &mut String, kind: CharKind, slice: &str| {
        if slice.is_empty() {
            return;
        }
        match kind {
            CharKind::Cjk => emit_cjk_run_for_index(out, slice),
            CharKind::Word => {
                push_index_token(out, slice);
                emit_camel_parts_for_index(out, slice);
            }
            CharKind::Separator => {}
        }
    };

    for (idx, ch) in input.char_indices() {
        let next_kind = classify_char(ch);
        if next_kind != kind {
            flush(out, kind, &input[start..idx]);
            kind = next_kind;
            start = idx;
        }
    }
    flush(out, kind, &input[start..]);
}

/// 写入侧预处理：输出空格分隔的词元串，交由 SQLite `unicode61 remove_diacritics 2` 建倒排。
pub(crate) fn preprocess_for_fts_index(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(input.len() + input.len() / 2);
    emit_text_for_index(&mut out, input);

    if input.contains('%') {
        for segment in input.split_whitespace() {
            if let Some(decoded) = decode_percent_text(segment) {
                emit_text_for_index(&mut out, &decoded);
            }
        }
    }
    out
}

fn quote_fts_term(term: &str) -> String {
    format!("\"{}\"", term.replace('"', "\"\""))
}

fn format_word_term(word: &str, allow_prefix: bool) -> String {
    if allow_prefix && word.chars().count() >= ASCII_PREFIX_MIN_CHARS {
        format!("{}*", quote_fts_term(word))
    } else {
        quote_fts_term(word)
    }
}

fn build_atoms_match_clause(text: &str) -> Option<String> {
    let (atoms, ends_with_atom) = tokenize_atoms(text);
    if atoms.is_empty() {
        return None;
    }
    if atoms.len() == 1 {
        let single_len = match &atoms[0] {
            TokenAtom::CjkRun(run) => run.chars().count(),
            TokenAtom::Word { raw, .. } => raw.chars().count(),
        };
        if single_len < MIN_UNICODE61_QUERY_CHARS {
            return None;
        }
    }

    let mut clauses = Vec::<String>::new();
    let push_unique = |clauses: &mut Vec<String>, clause: String| -> bool {
        if clauses.len() >= MAX_UNICODE61_QUERY_TERMS {
            return false;
        }
        if !clauses.contains(&clause) {
            clauses.push(clause);
        }
        true
    };

    for (idx, atom) in atoms.iter().enumerate() {
        if clauses.len() >= MAX_UNICODE61_QUERY_TERMS {
            break;
        }
        let is_last_at_end = idx == atoms.len() - 1 && ends_with_atom;
        match atom {
            TokenAtom::CjkRun(run) => {
                let chars: Vec<char> = run.chars().collect();
                if chars.len() >= 2 {
                    for window in chars.windows(2) {
                        let bigram: String = window.iter().collect();
                        if !push_unique(&mut clauses, quote_fts_term(&bigram)) {
                            break;
                        }
                    }
                } else if !chars.is_empty() {
                    let clause = if is_last_at_end {
                        format!("{}*", quote_fts_term(run))
                    } else {
                        quote_fts_term(run)
                    };
                    push_unique(&mut clauses, clause);
                }
            }
            TokenAtom::Word { raw, camel_parts } => {
                if camel_parts.len() >= 2 {
                    let whole = format_word_term(raw, is_last_at_end);
                    let mut parts_clauses = Vec::with_capacity(camel_parts.len());
                    for (part_idx, part) in camel_parts.iter().enumerate() {
                        let part_prefix = is_last_at_end && part_idx == camel_parts.len() - 1;
                        parts_clauses.push(format_word_term(part, part_prefix));
                    }
                    let combined = format!("({whole} OR ({}))", parts_clauses.join(" AND "));
                    push_unique(&mut clauses, combined);
                } else {
                    push_unique(&mut clauses, format_word_term(raw, is_last_at_end));
                }
            }
        }
    }

    if clauses.is_empty() {
        None
    } else {
        Some(clauses.join(" AND "))
    }
}

/// 查询侧 `unicode61` FTS5 MATCH 构造器：复用统一预处理器，并强制 CJK ≥ 2、ASCII ≥ 3 前缀、
/// 2 字符 ASCII 精确词、1 字符仅搜标题的查询护栏。
pub(crate) fn build_unicode61_match_query(search: &str) -> Option<String> {
    let trimmed = search.trim();
    if trimmed.chars().count() < MIN_UNICODE61_QUERY_CHARS {
        return None;
    }
    let bounded: String = trimmed.chars().take(MAX_QUERY_CHARS).collect();
    let raw_clause = build_atoms_match_clause(&bounded);
    let decoded_clause = decode_percent_text(&bounded)
        .filter(|decoded| decoded != &bounded)
        .and_then(|decoded| build_atoms_match_clause(&decoded));

    match (raw_clause, decoded_clause) {
        (Some(raw), Some(decoded)) if raw != decoded => Some(format!("({raw}) OR ({decoded})")),
        (Some(raw), _) => Some(raw),
        (None, Some(decoded)) => Some(decoded),
        (None, None) => None,
    }
}

/// 过渡期旧 `trigram` 实表的查询构造器：与 ADR 0014 口径一致，仅在后台迁移完成前使用。
pub(crate) fn build_trigram_match_query(search: &str) -> Option<String> {
    let trimmed = search.trim();
    let chars: Vec<char> = trimmed.chars().take(MAX_TRIGRAM_CHARS).collect();
    if chars.len() < TRIGRAM_MIN_CHARS {
        return None;
    }
    let mut terms = Vec::<String>::new();
    for window in chars.windows(TRIGRAM_MIN_CHARS) {
        if terms.len() == MAX_TRIGRAM_TERMS {
            break;
        }
        let term = window.iter().collect::<String>().replace('"', "\"\"");
        if !terms.contains(&term) {
            terms.push(term);
        }
    }
    if terms.is_empty() {
        None
    } else {
        Some(
            terms
                .iter()
                .map(|term| format!("\"{term}\""))
                .collect::<Vec<_>>()
                .join(" AND "),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preprocess_splits_cjk_overlapping_bigrams_with_trailing_unigram() {
        assert_eq!(preprocess_for_fts_index("登录"), "登录 录");
        assert_eq!(
            preprocess_for_fts_index("这次重构了鉴权中间件"),
            "这次 次重 重构 构了 了鉴 鉴权 权中 中间 间件 件"
        );
        assert_eq!(preprocess_for_fts_index("用"), "用");
        assert_eq!(preprocess_for_fts_index("「登录」"), "登录 录");
        assert_eq!(preprocess_for_fts_index("ログイン"), "ログ グイ イン ン");
        assert_eq!(preprocess_for_fts_index("로그인"), "로그 그인 인");
    }

    #[test]
    fn preprocess_keeps_original_word_and_splits_camel_case_parts() {
        assert_eq!(preprocess_for_fts_index("auth"), "auth");
        assert_eq!(preprocess_for_fts_index("read_file"), "read file");
        assert_eq!(preprocess_for_fts_index("useAuth"), "useAuth use Auth");
        assert_eq!(
            preprocess_for_fts_index("getHTTPResponse"),
            "getHTTPResponse get HTTP Response"
        );
        assert_eq!(
            preprocess_for_fts_index("XMLParser"),
            "XMLParser XML Parser"
        );
        assert_eq!(
            preprocess_for_fts_index("oauth2Token"),
            "oauth2Token oauth2 Token"
        );
        assert_eq!(preprocess_for_fts_index("v2Api"), "v2Api v2 Api");
        assert_eq!(preprocess_for_fts_index("useId"), "useId use Id");
        assert_eq!(
            preprocess_for_fts_index("使用useAuth登录"),
            "使用 用 useAuth use Auth 登录 录"
        );
    }

    #[test]
    fn preprocess_indexes_url_decoded_tokens_alongside_originals() {
        let indexed = preprocess_for_fts_index("https://example.com/docs/%E7%99%BB%E5%BD%95");
        let tokens: Vec<&str> = indexed.split_whitespace().collect();
        assert!(tokens.contains(&"https"));
        assert!(tokens.contains(&"E7"));
        assert!(tokens.contains(&"登录"), "实际词元：{tokens:?}");
        assert!(tokens.contains(&"录"), "实际词元：{tokens:?}");

        let camel_url = preprocess_for_fts_index("https://example.com/use%41uth");
        let camel_tokens: Vec<&str> = camel_url.split_whitespace().collect();
        assert!(camel_tokens.contains(&"useAuth"), "{camel_tokens:?}");
        assert!(camel_tokens.contains(&"use"), "{camel_tokens:?}");
        assert!(camel_tokens.contains(&"Auth"), "{camel_tokens:?}");

        let spaced_url = preprocess_for_fts_index("q=hello%20world");
        let spaced_tokens: Vec<&str> = spaced_url.split_whitespace().collect();
        assert!(spaced_tokens.contains(&"hello"), "{spaced_tokens:?}");
        assert!(spaced_tokens.contains(&"world"), "{spaced_tokens:?}");

        assert_eq!(preprocess_for_fts_index("100% done %ZZ"), "100 done ZZ");

        let partial_invalid = preprocess_for_fts_index("bad%FF%E7%99%BB%E5%BD%95");
        assert!(partial_invalid.split_whitespace().any(|t| t == "登录"));
    }

    #[test]
    fn unicode61_query_enforces_cjk_and_ascii_length_guardrails() {
        assert_eq!(build_unicode61_match_query(""), None);
        assert_eq!(build_unicode61_match_query("   "), None);
        assert_eq!(build_unicode61_match_query("a"), None);
        assert_eq!(build_unicode61_match_query("登"), None);
        assert_eq!(build_unicode61_match_query("a!"), None);
        assert_eq!(build_unicode61_match_query("登!"), None);
        assert_eq!(build_unicode61_match_query("()"), None);

        // CJK >= 2 enters FTS without trailing 1-gram
        assert_eq!(
            build_unicode61_match_query("登录").as_deref(),
            Some("\"登录\"")
        );
        assert_eq!(
            build_unicode61_match_query("鉴权中间件").as_deref(),
            Some("\"鉴权\" AND \"权中\" AND \"中间\" AND \"间件\"")
        );

        // 2-char ASCII uses exact word match (never wildcard prefix scan)
        assert_eq!(build_unicode61_match_query("db").as_deref(), Some("\"db\""));
        assert_eq!(build_unicode61_match_query("go").as_deref(), Some("\"go\""));
        assert_eq!(build_unicode61_match_query("v2").as_deref(), Some("\"v2\""));
        assert_eq!(
            build_unicode61_match_query("db go").as_deref(),
            Some("\"db\" AND \"go\"")
        );

        // >= 3-char ASCII at query end uses prefix match
        assert_eq!(
            build_unicode61_match_query("use").as_deref(),
            Some("\"use\"*")
        );
        assert_eq!(
            build_unicode61_match_query("auth").as_deref(),
            Some("\"auth\"*")
        );
        assert_eq!(
            build_unicode61_match_query("auth!").as_deref(),
            Some("\"auth\"")
        );
        assert_eq!(
            build_unicode61_match_query("fn main").as_deref(),
            Some("\"fn\" AND \"main\"*")
        );

        // camelCase supports both whole-word prefix and split parts
        assert_eq!(
            build_unicode61_match_query("useAuth").as_deref(),
            Some("(\"useAuth\"* OR (\"use\" AND \"Auth\"*))")
        );
        assert_eq!(
            build_unicode61_match_query("useGo").as_deref(),
            Some("(\"useGo\"* OR (\"use\" AND \"Go\"))")
        );

        // Mixed CJK + ASCII
        assert_eq!(
            build_unicode61_match_query("用auth").as_deref(),
            Some("\"用\" AND \"auth\"*")
        );
        assert_eq!(
            build_unicode61_match_query("auth使").as_deref(),
            Some("\"auth\" AND \"使\"*")
        );

        // Reserved FTS5 keywords are quoted safely
        assert_eq!(
            build_unicode61_match_query("not or").as_deref(),
            Some("\"not\" AND \"or\"")
        );

        // URL-encoded query matches either raw hex tokens or decoded tokens
        let encoded_query = build_unicode61_match_query("%E7%99%BB%E5%BD%95").unwrap();
        assert!(encoded_query.contains("\"登录\""), "{encoded_query}");
        assert!(encoded_query.contains(" OR "), "{encoded_query}");

        // Invalid UTF-8 partial hex query falls back cleanly to raw hex tokens
        assert_eq!(
            build_unicode61_match_query("%E7%99").as_deref(),
            Some("\"E7\" AND \"99\"")
        );
    }

    #[test]
    fn trigram_query_preserves_legacy_three_char_window_semantics() {
        assert_eq!(build_trigram_match_query("ab"), None);
        assert_eq!(build_trigram_match_query("登录"), None);
        assert_eq!(
            build_trigram_match_query("auth").as_deref(),
            Some("\"aut\" AND \"uth\"")
        );
        assert_eq!(
            build_trigram_match_query("鉴权中间件").as_deref(),
            Some("\"鉴权中\" AND \"权中间\" AND \"中间件\"")
        );
    }
}
