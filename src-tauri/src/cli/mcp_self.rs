use std::collections::BTreeMap;

use serde::Serialize;

use crate::domain::Source;

/// AI 编程代理启动子进程时注入的常见当前会话环境变量（ADR 0034 抗循环自排除）。
pub(crate) const CALLER_SESSION_ENV_VARS: &[(&str, Source)] = &[
    ("CLAUDE_CODE_SESSION_ID", Source::Claude),
    ("CODEX_THREAD_ID", Source::Codex),
    ("CODEX_SESSION_ID", Source::Codex),
    ("OPENCODE_SESSION_ID", Source::Opencode),
    ("PI_SESSION_ID", Source::Pi),
    ("CURSOR_CONVERSATION_ID", Source::CursorAgent),
    ("ANTIGRAVITY_CONVERSATION_ID", Source::Agy),
    ("HERMES_SESSION_ID", Source::Hermes),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CallerSession {
    pub(crate) source: Source,
    pub(crate) session_id: String,
    pub(crate) env_var: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ExcludedSelfSession {
    pub(crate) source: String,
    pub(crate) session_id: String,
    pub(crate) env_var: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ExcludedSelfReport {
    pub(crate) sessions: Vec<ExcludedSelfSession>,
    pub(crate) excluded_count: u32,
}

impl ExcludedSelfReport {
    pub(crate) fn from_sessions(sessions: &[CallerSession], excluded_count: u32) -> Option<Self> {
        if sessions.is_empty() {
            return None;
        }
        Some(Self {
            sessions: sessions
                .iter()
                .map(|item| ExcludedSelfSession {
                    source: item.source.as_str().to_string(),
                    session_id: item.session_id.clone(),
                    env_var: item.env_var.to_string(),
                })
                .collect(),
            excluded_count,
        })
    }
}

/// 仅按白名单采集 8 个调用方会话环境变量，绝不读取其它环境变量或密钥。
pub(crate) fn read_live_caller_env() -> BTreeMap<String, String> {
    capture_caller_env_with(|key| std::env::var(key).ok())
}

pub(crate) fn capture_caller_env_with(
    mut read_var: impl FnMut(&str) -> Option<String>,
) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    for &(key, _) in CALLER_SESSION_ENV_VARS {
        if let Some(value) = read_var(key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                vars.insert(key.to_string(), trimmed.to_string());
            }
        }
    }
    vars
}

/// 按规范顺序识别调用方自身会话并按 `(source, session_id)` 去重。
pub(crate) fn detect_caller_sessions(env_vars: &BTreeMap<String, String>) -> Vec<CallerSession> {
    let mut detected: Vec<CallerSession> = Vec::new();
    for &(key, source) in CALLER_SESSION_ENV_VARS {
        let Some(raw) = env_vars.get(key) else {
            continue;
        };
        let session_id = raw.trim();
        if session_id.is_empty() {
            continue;
        }
        if detected
            .iter()
            .any(|existing| existing.source == source && existing.session_id == session_id)
        {
            continue;
        }
        detected.push(CallerSession {
            source,
            session_id: session_id.to_string(),
            env_var: key,
        });
    }
    detected
}

pub(crate) fn matches_caller_session(
    sessions: &[CallerSession],
    source: &str,
    session_id: &str,
) -> bool {
    sessions
        .iter()
        .any(|item| item.source.as_str() == source && item.session_id == session_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_caller_env_only_reads_allowlisted_keys() {
        let mut fake = BTreeMap::new();
        fake.insert("CLAUDE_CODE_SESSION_ID", "  s-claude  ");
        fake.insert("OPENAI_API_KEY", "sk-should-not-be-captured");
        fake.insert("HERMES_SESSION_ID", "   ");
        let captured = capture_caller_env_with(|key| fake.get(key).map(|v| (*v).to_string()));
        assert_eq!(captured.len(), 1);
        assert_eq!(
            captured.get("CLAUDE_CODE_SESSION_ID").map(String::as_str),
            Some("s-claude")
        );
        assert!(!captured.contains_key("OPENAI_API_KEY"));
        assert!(!captured.contains_key("HERMES_SESSION_ID"));
    }
}
