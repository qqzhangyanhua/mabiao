use std::fs;
use std::path::{Path, PathBuf};

use crate::adapters::finish;
use crate::domain::{Source, UsageRecord};
use crate::model_family::{provider_for_model, Pattern, REJECT_CONTAINS, REJECT_EQUALS, RULES};

const UPDATE_ENV: &str = "MABIAO_UPDATE_MODEL_FAMILY";
const REGEN_COMMAND: &str = "MABIAO_UPDATE_MODEL_FAMILY=1 cargo test --manifest-path src-tauri/Cargo.toml --lib tests::model_family::model_family_file_matches_committed_snapshot -- --exact";

fn model_family_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("src-tauri has a parent")
        .join("src/generated/modelFamily.ts")
}

fn js_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn render_pattern(pattern: Pattern) -> String {
    match pattern {
        Pattern::Contains(text) => format!("{{ kind: \"contains\", text: {} }}", js_string(text)),
        Pattern::Equals(text) => format!("{{ kind: \"equals\", text: {} }}", js_string(text)),
        Pattern::StartsWith(text) => {
            format!("{{ kind: \"startsWith\", text: {} }}", js_string(text))
        }
        Pattern::AnchoredBoundary(text) => {
            format!(
                "{{ kind: \"anchoredBoundary\", text: {} }}",
                js_string(text)
            )
        }
        Pattern::ContainsUnless { needle, unless } => format!(
            "{{ kind: \"containsUnless\", needle: {}, unless: {} }}",
            js_string(needle),
            js_string(unless)
        ),
    }
}

fn render_string_array(name: &str, values: &[&str]) -> String {
    let mut out = format!("export const {name} = [\n");
    for value in values {
        out.push_str("  ");
        out.push_str(&js_string(value));
        out.push_str(",\n");
    }
    out.push_str("] as const;\n");
    out
}

fn render_model_family() -> String {
    let mut out = String::new();
    out.push_str("// 由模型族快照测试生成。不要手改。\n");
    out.push_str("// 重新生成：\n// ");
    out.push_str(REGEN_COMMAND);
    out.push_str("\n\n");
    out.push_str(&render_string_array(
        "MODEL_FAMILY_REJECT_EQUALS",
        REJECT_EQUALS,
    ));
    out.push('\n');
    out.push_str(&render_string_array(
        "MODEL_FAMILY_REJECT_CONTAINS",
        REJECT_CONTAINS,
    ));
    out.push_str("\nexport const MODEL_FAMILY_RULES = [\n");
    for rule in RULES {
        out.push_str("  {\n    provider: ");
        out.push_str(&js_string(rule.provider));
        out.push_str(",\n    any: [\n");
        for pattern in rule.any {
            out.push_str("      ");
            out.push_str(&render_pattern(*pattern));
            out.push_str(",\n");
        }
        out.push_str("    ],\n  },\n");
    }
    out.push_str("] as const;\n\n");
    out.push_str(
        "export type ModelFamilyProvider = (typeof MODEL_FAMILY_RULES)[number][\"provider\"];\n\n",
    );
    out.push_str(
        "export type ModelFamilyPattern = (typeof MODEL_FAMILY_RULES)[number][\"any\"][number];\n",
    );
    out
}

fn write_generated(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create model family dir");
    }
    let tmp = path.with_extension("ts.tmp");
    fs::write(&tmp, contents).expect("write model family tmp");
    fs::rename(&tmp, path).expect("replace model family file");
}

fn record(model: &str, provider: &str) -> UsageRecord {
    UsageRecord {
        occurred_at: "2026-01-01T00:00:00Z".into(),
        source: Source::Agy,
        model: model.into(),
        provider: provider.into(),
        project: String::new(),
        session_id: "s".into(),
        source_file: "f".into(),
        input_tokens: 1,
        output_tokens: 0,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        cache_creation_1h_tokens: 0,
        reasoning_tokens: 0,
        total_tokens: 0,
        native_cost: None,
        ttft_ms: None,
        decode_ms: None,
        service_tier: String::new(),
    }
}

#[test]
fn provider_for_model_matches_known_families_and_rejects_blanks() {
    let cases = [
        ("claude-opus-4", Some("anthropic")),
        ("Anthropic-sonnet", Some("anthropic")),
        ("Grok-4.7", Some("xai")),
        ("xai-fast", Some("xai")),
        ("deepseek-v4-flash", Some("deepseek")),
        ("kimi-k2", Some("moonshot")),
        ("moonshot-v1", Some("moonshot")),
        ("qwen2.5", Some("qwen")),
        ("qwq-32b", Some("qwen")),
        ("gemini-4-neon", Some("google")),
        ("gemma-2", Some("google")),
        ("google", Some("google")),
        ("llama-3", Some("meta")),
        ("meta-llama", Some("meta")),
        ("mistral-large", Some("mistral")),
        ("mixtral-8x7b", Some("mistral")),
        ("codestral", Some("mistral")),
        ("gpt-5.4", Some("openai")),
        ("  GPT-5 ", Some("openai")),
        ("gpt5", Some("openai")),
        ("chatgpt-4o", Some("openai")),
        ("o3-mini", Some("openai")),
        ("o1", Some("openai")),
        ("o4.1", Some("openai")),
        ("whisper-1", Some("openai")),
        ("dall-e-3", Some("openai")),
        ("dalle-3", Some("openai")),
        ("codex-mini", Some("openai")),
        ("something-gpt-4", Some("openai")),
        ("claude-codex", Some("anthropic")),
        ("openrouter/claude-3", Some("anthropic")),
        ("", None),
        ("   ", None),
        ("其他", None),
        (" 其他 ", None),
        ("未知模型", None),
        ("未标注", None),
        ("default-model", None),
        ("o3mini", None),
        ("o5", None),
        ("google-cloud", None),
        ("custom/unknown-model", None),
    ];
    for (model, expected) in cases {
        assert_eq!(provider_for_model(model), expected, "{model}");
    }
}

#[test]
fn finish_fills_only_empty_provider() {
    assert_eq!(finish(record("gemini-4-neon", "")).provider, "google");
    assert_eq!(
        finish(record("gpt-5", "codex_local_access")).provider,
        "codex_local_access"
    );
    assert_eq!(finish(record("claude-opus-4", "中转")).provider, "中转");
    assert_eq!(finish(record("default-model", "")).provider, "");
    assert_eq!(finish(record("", "")).provider, "");
}

#[test]
fn model_family_file_matches_committed_snapshot() {
    let path = model_family_path();
    let rendered = render_model_family();
    if std::env::var(UPDATE_ENV).ok().as_deref() == Some("1") {
        write_generated(&path, &rendered);
        return;
    }
    let committed = fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "读不到模型族生成文件 {}：{error}\n重新生成：\n  {REGEN_COMMAND}",
            path.display()
        );
    });
    assert_eq!(
        committed,
        rendered,
        "模型族生成文件与 Rust 规则不一致：{}\n重新生成：\n  {}",
        path.display(),
        REGEN_COMMAND
    );
}
