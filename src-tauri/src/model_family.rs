//! 模型名到供应商。桌面图标读生成表，规则只在这里。

#[derive(Clone, Copy)]
pub(crate) enum Pattern {
    Contains(&'static str),
    Equals(&'static str),
    StartsWith(&'static str),
    /// 前缀之后必须结束，或紧跟 `.` / `-`。
    AnchoredBoundary(&'static str),
    ContainsUnless {
        needle: &'static str,
        unless: &'static str,
    },
}

pub(crate) struct FamilyRule {
    pub(crate) provider: &'static str,
    pub(crate) any: &'static [Pattern],
}

pub(crate) const REJECT_EQUALS: &[&str] = &["", "其他"];
pub(crate) const REJECT_CONTAINS: &[&str] = &["未知", "未标注"];

pub(crate) const RULES: &[FamilyRule] = &[
    FamilyRule {
        provider: "anthropic",
        any: &[Pattern::Contains("claude"), Pattern::Contains("anthropic")],
    },
    FamilyRule {
        provider: "xai",
        any: &[Pattern::Contains("grok"), Pattern::Contains("xai")],
    },
    FamilyRule {
        provider: "deepseek",
        any: &[Pattern::Contains("deepseek")],
    },
    FamilyRule {
        provider: "moonshot",
        any: &[Pattern::Contains("kimi"), Pattern::Contains("moonshot")],
    },
    FamilyRule {
        provider: "qwen",
        any: &[Pattern::Contains("qwen"), Pattern::Contains("qwq")],
    },
    FamilyRule {
        provider: "google",
        any: &[
            Pattern::Contains("gemini"),
            Pattern::Contains("gemma"),
            Pattern::Equals("google"),
        ],
    },
    FamilyRule {
        provider: "meta",
        any: &[Pattern::Contains("llama"), Pattern::Contains("meta")],
    },
    FamilyRule {
        provider: "mistral",
        any: &[
            Pattern::Contains("mistral"),
            Pattern::Contains("mixtral"),
            Pattern::Contains("codestral"),
        ],
    },
    FamilyRule {
        provider: "openai",
        any: &[
            Pattern::Contains("openai"),
            Pattern::Contains("chatgpt"),
            Pattern::Contains("gpt-"),
            Pattern::StartsWith("gpt"),
            Pattern::Contains("dall-e"),
            Pattern::Contains("dalle"),
            Pattern::Contains("whisper"),
            Pattern::AnchoredBoundary("o1"),
            Pattern::AnchoredBoundary("o2"),
            Pattern::AnchoredBoundary("o3"),
            Pattern::AnchoredBoundary("o4"),
            Pattern::ContainsUnless {
                needle: "codex",
                unless: "claude",
            },
        ],
    },
];

impl Pattern {
    fn matches(self, name: &str) -> bool {
        match self {
            Pattern::Contains(text) => name.contains(text),
            Pattern::Equals(text) => name == text,
            Pattern::StartsWith(text) => name.starts_with(text),
            Pattern::AnchoredBoundary(text) => anchored_boundary(name, text),
            Pattern::ContainsUnless { needle, unless } => {
                name.contains(needle) && !name.contains(unless)
            }
        }
    }
}

fn anchored_boundary(name: &str, text: &str) -> bool {
    let Some(rest) = name.strip_prefix(text) else {
        return false;
    };
    rest.is_empty() || rest.starts_with('.') || rest.starts_with('-')
}

/// 空串、`其他`、含 `未知` 或 `未标注` 时不认。先命中的规则生效。
pub fn provider_for_model(model: &str) -> Option<&'static str> {
    let name = model.trim().to_ascii_lowercase();
    if REJECT_EQUALS.iter().any(|item| name == *item)
        || REJECT_CONTAINS.iter().any(|item| name.contains(item))
    {
        return None;
    }
    RULES.iter().find_map(|rule| {
        rule.any
            .iter()
            .any(|pattern| pattern.matches(&name))
            .then_some(rule.provider)
    })
}
