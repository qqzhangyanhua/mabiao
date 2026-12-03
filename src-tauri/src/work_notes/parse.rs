use std::sync::atomic::AtomicBool;

use serde::de::DeserializeOwned;

use crate::domain::{EngineCommand, WorkNotesEntry};

use super::engines::{EngineError, EngineRunner};
use super::input::take_chars;
use super::usage::{self, EngineUsage};

pub enum ParseOutcome<T> {
    Parsed(T),
    Plain(String),
    Failed(String),
    Cancelled,
}

pub struct Parsed<T> {
    pub outcome: ParseOutcome<T>,
    pub usage: EngineUsage,
}

pub fn run<T: DeserializeOwned>(
    runner: &dyn EngineRunner,
    make: impl FnMut() -> Result<EngineCommand, String>,
    cancel: &AtomicBool,
) -> Parsed<T> {
    run_with(runner, make, cancel, parse_structured)
}

pub fn run_with<T>(
    runner: &dyn EngineRunner,
    mut make: impl FnMut() -> Result<EngineCommand, String>,
    cancel: &AtomicBool,
    parse: impl Fn(&str) -> Option<T>,
) -> Parsed<T> {
    let mut usage = EngineUsage::default();
    let first_command = match make() {
        Ok(command) => command,
        Err(error) => {
            return Parsed {
                outcome: ParseOutcome::Failed(error),
                usage,
            };
        }
    };
    let first = match runner.run(&first_command, cancel) {
        Ok(stdout) => stdout,
        Err(EngineError::Cancelled) => {
            return Parsed {
                outcome: ParseOutcome::Cancelled,
                usage,
            };
        }
        Err(EngineError::Failed(error)) => {
            return Parsed {
                outcome: ParseOutcome::Failed(error),
                usage,
            };
        }
    };
    let split = usage::split_output(&first);
    usage.add(&split.usage);
    if let Some(value) = parse(&split.payload) {
        return Parsed {
            outcome: ParseOutcome::Parsed(value),
            usage,
        };
    }
    let second_command = match make() {
        Ok(command) => command,
        Err(error) => {
            return Parsed {
                outcome: ParseOutcome::Failed(error),
                usage,
            };
        }
    };
    let second = match runner.run(&second_command, cancel) {
        Ok(stdout) => stdout,
        Err(EngineError::Cancelled) => {
            return Parsed {
                outcome: ParseOutcome::Cancelled,
                usage,
            };
        }
        Err(EngineError::Failed(error)) => {
            return Parsed {
                outcome: ParseOutcome::Failed(error),
                usage,
            };
        }
    };
    let split = usage::split_output(&second);
    usage.add(&split.usage);
    if let Some(value) = parse(&split.payload) {
        return Parsed {
            outcome: ParseOutcome::Parsed(value),
            usage,
        };
    }
    Parsed {
        outcome: ParseOutcome::Plain(split.payload),
        usage,
    }
}

pub fn parse_structured<T: DeserializeOwned>(raw: &str) -> Option<T> {
    let trimmed = raw.trim();
    if let Some(value) = parse_json_text(trimmed) {
        return Some(value);
    }
    // 没有 schema 的引擎（cursor-agent、Gemini、OpenCode）常把 JSON 夹在说明文字里，
    // 不一定有 ```json 围栏。按平衡括号把对象抠出来，对上结构的第一个算数。
    for candidate in json_object_slices(trimmed) {
        if let Some(value) = parse_json_text(candidate) {
            return Some(value);
        }
    }
    None
}

fn parse_json_text<T: DeserializeOwned>(trimmed: &str) -> Option<T> {
    if let Ok(value) = serde_json::from_str(trimmed) {
        return Some(value);
    }
    // grok 有时把 JSON 对象序列化为字符串后再放入 text 字段，split_output 拿到的是
    // 内层字符串（已 JSON 解码），直接 parse 即可；但如果拿到的仍是外层编码字符串
    // （形如 `"{ \"headline\": ... }"`），则需多解一层。
    if let Ok(serde_json::Value::String(inner)) = serde_json::from_str::<serde_json::Value>(trimmed)
    {
        if let Ok(value) = serde_json::from_str(&inner) {
            return Some(value);
        }
        if let Some(block) = extract_json_fence(&inner) {
            if let Ok(value) = serde_json::from_str(block) {
                return Some(value);
            }
        }
    }
    let block = extract_json_fence(trimmed)?;
    serde_json::from_str(block).ok()
}

fn json_object_slices(raw: &str) -> Vec<&str> {
    let bytes = raw.as_bytes();
    let mut slices = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'{' {
            if let Some(end) = balanced_object_end(bytes, index) {
                if let Some(slice) = raw.get(index..end) {
                    slices.push(slice);
                }
            }
        }
        index += 1;
    }
    slices
}

fn balanced_object_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escape = false;
    for (offset, byte) in bytes.iter().enumerate().skip(start) {
        if in_string {
            if escape {
                escape = false;
                continue;
            }
            if *byte == b'\\' {
                escape = true;
                continue;
            }
            if *byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match *byte {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(offset + 1);
                }
            }
            _ => {}
        }
    }
    None
}

pub fn degrade_reduce(raw: &str) -> (String, Vec<WorkNotesEntry>, String) {
    (
        String::new(),
        vec![WorkNotesEntry {
            title: "未能解析".to_string(),
            detail: take_chars(raw.trim(), 1000),
            project: String::new(),
        }],
        String::new(),
    )
}

fn extract_json_fence(raw: &str) -> Option<&str> {
    let lower = raw.to_ascii_lowercase();
    let start = if let Some(index) = lower.find("```json") {
        index + 7
    } else {
        lower.find("```").map(|index| index + 3)?
    };
    let rest = raw.get(start..)?;
    let rest = rest.trim_start_matches(['\r', '\n', ' ', '\t']);
    let close = rest.find("```")?;
    Some(rest.get(..close)?.trim())
}
