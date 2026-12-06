use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::conversation::trusted_path::ensure_trusted_path;
use crate::domain::{CodexProviderResolutionDto, CodexProviderResolutionStatus, Source};
use crate::scan_paths::ScanEnv;

const DEFAULT_CODEX_PROVIDER: &str = "openai";
const BUILTIN_CODEX_PROVIDERS: &[&str] = &["openai", "ollama", "lmstudio", "amazon-bedrock"];
const MAX_ROLLOUT_HEADER_LINES: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexConfigSummary {
    pub current_provider: String,
    pub configured_providers: BTreeSet<String>,
}

/// 只读解析 Codex `config.toml` 的默认供应商与已配置供应商键名，不读取也不返回任何密钥字段。
pub fn read_codex_config_summary(config_path: &Path) -> Result<CodexConfigSummary, String> {
    let text = match fs::read_to_string(config_path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(CodexConfigSummary {
                current_provider: DEFAULT_CODEX_PROVIDER.to_string(),
                configured_providers: BTreeSet::new(),
            });
        }
        Err(_) => return Err("读取 Codex 配置文件失败".to_string()),
    };

    // 刻意不把底层 TOML 解析错误原样带出，避免畸形配置中的密钥片段进入日志或前端提示。
    let value =
        toml::from_str::<toml::Value>(&text).map_err(|_| "解析 Codex 配置文件失败".to_string())?;

    let active_profile = value
        .get("profile")
        .and_then(toml::Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty());

    let profile_provider = active_profile.and_then(|profile| {
        value
            .get("profiles")
            .and_then(toml::Value::as_table)
            .and_then(|profiles| profiles.get(profile))
            .and_then(toml::Value::as_table)
            .and_then(|table| table.get("model_provider"))
            .and_then(toml::Value::as_str)
    });

    let top_provider = value.get("model_provider").and_then(toml::Value::as_str);

    let current_provider = profile_provider
        .or(top_provider)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(DEFAULT_CODEX_PROVIDER)
        .to_string();

    let mut configured_providers = BTreeSet::new();
    if let Some(table) = value.get("model_providers").and_then(toml::Value::as_table) {
        for key in table.keys() {
            let trimmed = key.trim();
            if !trimmed.is_empty() {
                configured_providers.insert(trimmed.to_string());
            }
        }
    }

    Ok(CodexConfigSummary {
        current_provider,
        configured_providers,
    })
}

/// 只读扫描 Codex rollout 文件（`.jsonl` 或 `.jsonl.zst`）头部 `session_meta.payload.model_provider`。
pub fn read_rollout_model_provider(path: &Path) -> Option<String> {
    let is_zst = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".jsonl.zst"));
    let file = File::open(path).ok()?;
    if is_zst {
        let decoder = zstd::stream::read::Decoder::new(file).ok()?;
        scan_rollout_provider(BufReader::new(decoder))
    } else {
        scan_rollout_provider(BufReader::new(file))
    }
}

fn scan_rollout_provider<R: BufRead>(mut reader: R) -> Option<String> {
    let mut line = String::new();
    for _ in 0..MAX_ROLLOUT_HEADER_LINES {
        line.clear();
        let read = reader.read_line(&mut line).ok()?;
        if read == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.contains("session_meta") {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if value.get("type").and_then(Value::as_str) != Some("session_meta") {
            continue;
        }
        let Some(provider) = value
            .get("payload")
            .and_then(|payload| payload.get("model_provider"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
        else {
            continue;
        };
        if has_control_chars(provider) {
            return None;
        }
        return Some(provider.to_string());
    }
    None
}

pub fn resolve_codex_provider(
    rollout_provider: &str,
    config: &CodexConfigSummary,
) -> Option<CodexProviderResolutionDto> {
    let rollout = rollout_provider.trim();
    if rollout.is_empty() || has_control_chars(rollout) {
        return None;
    }
    let current = config.current_provider.trim();
    let current = if current.is_empty() {
        DEFAULT_CODEX_PROVIDER
    } else {
        current
    };

    let status = if rollout == current {
        CodexProviderResolutionStatus::Matched
    } else if is_builtin_codex_provider(rollout) || config.configured_providers.contains(rollout) {
        CodexProviderResolutionStatus::Overridden
    } else {
        CodexProviderResolutionStatus::Unavailable
    };

    Some(CodexProviderResolutionDto {
        status,
        rollout_provider: rollout.to_string(),
        current_provider: current.to_string(),
    })
}

pub fn resolve_codex_provider_for_session(
    env: &ScanEnv,
    source_files: &[String],
    is_wsl: bool,
) -> Option<CodexProviderResolutionDto> {
    let trust_roots = env.conversation_trust_roots(Source::Codex);
    let mut matched_rollout: Option<(PathBuf, String)> = None;
    for raw in source_files {
        let path = Path::new(raw);
        if ensure_trusted_path(path, &trust_roots).is_err() {
            continue;
        }
        if let Some(provider) = read_rollout_model_provider(path) {
            matched_rollout = Some((path.to_path_buf(), provider));
            break;
        }
    }
    let (rollout_path, rollout_provider) = matched_rollout?;
    let config_path = codex_config_path_for_rollout(env, &rollout_path, is_wsl);
    let summary = read_codex_config_summary(&config_path).ok()?;
    resolve_codex_provider(&rollout_provider, &summary)
}

fn codex_config_path_for_rollout(env: &ScanEnv, rollout_path: &Path, is_wsl: bool) -> PathBuf {
    let rollout_root = derive_codex_root_from_rollout(rollout_path);
    let primary = env
        .primary_client_config_root(Source::Codex)
        .join("config.toml");
    if is_wsl {
        if let Some(root) = rollout_root {
            return root.join("config.toml");
        }
        return primary;
    }
    if primary.is_file() {
        return primary;
    }
    if let Some(root) = rollout_root {
        let candidate = root.join("config.toml");
        if candidate.is_file() {
            return candidate;
        }
    }
    primary
}

fn derive_codex_root_from_rollout(rollout_path: &Path) -> Option<PathBuf> {
    for ancestor in rollout_path.ancestors() {
        let name = ancestor.file_name().and_then(|value| value.to_str());
        if matches!(name, Some("sessions" | "archived_sessions")) {
            return ancestor.parent().map(Path::to_path_buf);
        }
    }
    None
}

fn is_builtin_codex_provider(provider: &str) -> bool {
    BUILTIN_CODEX_PROVIDERS.contains(&provider)
}

fn has_control_chars(value: &str) -> bool {
    value.chars().any(|ch| matches!(ch, '\0' | '\r' | '\n'))
}
