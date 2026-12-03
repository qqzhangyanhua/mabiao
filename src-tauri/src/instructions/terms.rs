use std::collections::BTreeSet;

const STOPWORDS: &[&str] = &[
    "also", "always", "avoid", "been", "both", "code", "does", "each", "file", "files", "from",
    "have", "into", "just", "like", "make", "more", "must", "need", "never", "only", "other",
    "please", "prefer", "same", "should", "such", "text", "than", "that", "them", "then", "this",
    "used", "using", "very", "when", "will", "with", "your",
];

/// 连续中文里整词命中才丢弃。两字及以下本来就不进关键词。
const CJK_STOPWORDS: &[&str] = &[
    "的时候",
    "是因为",
    "也就是",
    "或者说",
    "不仅仅",
    "换句话说",
    "与此同时",
    "除此之外",
    "不仅如此",
    "一般来说",
    "总的来说",
    "也就是说",
    "需要注意",
    "请注意",
    "尽可能",
    "为什么",
    "什么时候",
    "怎么样",
    "一方面",
    "另一方面",
    "事实上",
    "实际上",
    "基本上",
    "一定要",
    "最好是",
    "不可以",
    "不应该",
    "请不要",
    "请务必",
    "一下子",
    "这样一来",
    "相对来说",
    "总体来说",
    "有时候",
    "之所以",
    "是不是",
    "能不能",
    "会不会",
    "要不要",
    "不得不",
    "没什么",
    "什么样",
    "不要紧",
    "而不是",
    "就可以",
    "接下来",
    "比如说",
];

pub(crate) fn keywords(text: &str) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let mut current = String::new();
    for ch in text.chars() {
        if is_token_char(ch) {
            current.push(ch);
        } else {
            take_keyword(&mut keys, &current);
            current.clear();
        }
    }
    take_keyword(&mut keys, &current);
    keys
}

fn is_token_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.')
}

fn is_cjk(ch: char) -> bool {
    matches!(
        ch,
        '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}'
    )
}

fn take_keyword(keys: &mut BTreeSet<String>, raw: &str) {
    let trimmed = raw.trim_matches(|ch: char| matches!(ch, '.' | '-' | '_'));
    if trimmed.is_empty() || trimmed.chars().all(|ch| ch.is_ascii_digit() || ch == '.') {
        return;
    }
    let char_count = trimmed.chars().count();
    if trimmed.chars().any(is_cjk) {
        if char_count < 3 || CJK_STOPWORDS.contains(&trimmed) {
            return;
        }
        keys.insert(trimmed.to_string());
        return;
    }
    if char_count < 4 {
        return;
    }
    let key = trimmed.to_ascii_lowercase();
    if STOPWORDS.contains(&key.as_str()) {
        return;
    }
    keys.insert(key);
}
