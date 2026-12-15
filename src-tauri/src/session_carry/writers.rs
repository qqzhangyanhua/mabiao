//! 跨工具会话流转的各目标格式序列化器与受信任路径规划器。
//!
//! 全部写出内容遵守 ADR 0037 零双计红线：
//! - 助手消息标记 `<synthetic>` 且绝不携带计费 token；
//! - Grok 目标显式省略 `usage` 与 `_meta.totalTokens` 字段；
//! - 绝不写入思考块或厂商加密签名；
//! - 所有纯文件落盘必须经调用方走 `user_files::create_session_file` 原子新建。

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::{json, Value};

use crate::domain::Source;

use super::ir::{CarryEntry, CarryImage, CarryTranscript, SYNTHETIC_MODEL_TAG};

/// 单个待原子创建的纯文件输出项。
#[derive(Debug, Clone)]
pub struct PlannedFileWrite {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
}

/// 某纯文件目标的完整新建计划（Grok 需同时落盘 `summary.json` 与 `updates.jsonl`）。
#[derive(Debug, Clone)]
pub struct PlannedPureFileCarry {
    pub target_session_id: String,
    pub primary_path: PathBuf,
    pub files: Vec<PlannedFileWrite>,
}

/// 为 5 个纯文件 JSONL 目标构建路径与序列化字节（不触碰磁盘）。
pub fn plan_pure_file_carry(
    target: Source,
    trusted_root: &Path,
    transcript: &CarryTranscript,
    new_session_id: &str,
    now: DateTime<Utc>,
) -> Result<PlannedPureFileCarry, String> {
    match target {
        Source::Claude => {
            let dir = trusted_root.join(claude_project_slug(&transcript.cwd));
            let path = dir.join(format!("{new_session_id}.jsonl"));
            let bytes = render_claude_jsonl(transcript, new_session_id, now)?;
            Ok(PlannedPureFileCarry {
                target_session_id: new_session_id.to_string(),
                primary_path: path.clone(),
                files: vec![PlannedFileWrite { path, bytes }],
            })
        }
        Source::Codex => {
            let date_dir = trusted_root
                .join(now.format("%Y").to_string())
                .join(now.format("%m").to_string())
                .join(now.format("%d").to_string());
            let stamp = now.format("%Y-%m-%dT%H-%M-%S");
            let path = date_dir.join(format!("rollout-{stamp}-{new_session_id}.jsonl"));
            let bytes = render_codex_jsonl(transcript, new_session_id, now)?;
            Ok(PlannedPureFileCarry {
                target_session_id: new_session_id.to_string(),
                primary_path: path.clone(),
                files: vec![PlannedFileWrite { path, bytes }],
            })
        }
        Source::Grok => {
            let session_dir = trusted_root
                .join(grok_project_slug(&transcript.cwd))
                .join(new_session_id);
            let summary_path = session_dir.join("summary.json");
            let updates_path = session_dir.join("updates.jsonl");
            let summary_bytes = render_grok_summary(transcript, new_session_id, now)?;
            let updates_bytes = render_grok_updates_jsonl(transcript, now)?;
            // 先写 summary.json，再写 updates.jsonl（discover 只扫 updates.jsonl）。
            Ok(PlannedPureFileCarry {
                target_session_id: new_session_id.to_string(),
                primary_path: updates_path.clone(),
                files: vec![
                    PlannedFileWrite {
                        path: summary_path,
                        bytes: summary_bytes,
                    },
                    PlannedFileWrite {
                        path: updates_path,
                        bytes: updates_bytes,
                    },
                ],
            })
        }
        Source::Pi | Source::Omp => {
            let dir = trusted_root.join(pi_project_slug(&transcript.cwd));
            let stamp = now.format("%Y-%m-%dT%H-%M-%S-000Z");
            let path = dir.join(format!("{stamp}_{new_session_id}.jsonl"));
            let bytes = render_pi_omp_jsonl(transcript, new_session_id, now)?;
            Ok(PlannedPureFileCarry {
                target_session_id: new_session_id.to_string(),
                primary_path: path.clone(),
                files: vec![PlannedFileWrite { path, bytes }],
            })
        }
        _ => Err(format!(
            "目标 {} 不支持纯文件会话流转",
            target.application_name()
        )),
    }
}

/// 构造 `opencode session import <file>` 使用的标准导出 JSON（无 `tokens` / `cost` 字段）。
pub fn render_opencode_export_json(
    transcript: &CarryTranscript,
    candidate_session_id: &str,
    now: DateTime<Utc>,
) -> Result<Vec<u8>, String> {
    let created_ms = parse_ts_ms(&transcript.started_at, now);
    let updated_ms = parse_ts_ms(&transcript.ended_at, now).max(created_ms);
    let mut messages = Vec::new();
    let mut msg_seq = 0u32;
    let mut part_seq = 0u32;

    let mut next_msg_id = || {
        msg_seq += 1;
        format!("msg_carry_{msg_seq:04}")
    };
    let mut next_part_id = || {
        part_seq += 1;
        format!("prt_carry_{part_seq:04}")
    };

    for entry in &transcript.entries {
        match entry {
            CarryEntry::UserMessage {
                occurred_at,
                text,
                images,
            } => {
                let ts_ms = parse_ts_ms(occurred_at, now);
                let msg_id = next_msg_id();
                let mut parts = Vec::new();
                let body = text_with_image_fallback(text, images);
                if !body.is_empty() {
                    parts.push(json!({
                        "id": next_part_id(),
                        "sessionID": candidate_session_id,
                        "messageID": msg_id,
                        "type": "text",
                        "text": body,
                    }));
                }
                for (i, image) in images.iter().enumerate() {
                    let filename = image
                        .name
                        .clone()
                        .unwrap_or_else(|| format!("image-{}.png", i + 1));
                    parts.push(json!({
                        "id": next_part_id(),
                        "sessionID": candidate_session_id,
                        "messageID": msg_id,
                        "type": "file",
                        "mime": image.media_type,
                        "filename": filename,
                        "url": image_data_url(image),
                    }));
                }
                messages.push(json!({
                    "info": {
                        "id": msg_id,
                        "sessionID": candidate_session_id,
                        "role": "user",
                        "time": { "created": ts_ms },
                        "path": { "cwd": transcript.cwd, "root": transcript.cwd },
                    },
                    "parts": parts,
                }));
            }
            CarryEntry::AssistantMessage {
                occurred_at,
                text,
                images,
            } => {
                let ts_ms = parse_ts_ms(occurred_at, now);
                let msg_id = next_msg_id();
                let mut parts = Vec::new();
                let body = text_with_image_fallback(text, images);
                if !body.is_empty() {
                    parts.push(json!({
                        "id": next_part_id(),
                        "sessionID": candidate_session_id,
                        "messageID": msg_id,
                        "type": "text",
                        "text": body,
                    }));
                }
                for (i, image) in images.iter().enumerate() {
                    let filename = image
                        .name
                        .clone()
                        .unwrap_or_else(|| format!("image-{}.png", i + 1));
                    parts.push(json!({
                        "id": next_part_id(),
                        "sessionID": candidate_session_id,
                        "messageID": msg_id,
                        "type": "file",
                        "mime": image.media_type,
                        "filename": filename,
                        "url": image_data_url(image),
                    }));
                }
                messages.push(json!({
                    "info": {
                        "id": msg_id,
                        "sessionID": candidate_session_id,
                        "role": "assistant",
                        "modelID": SYNTHETIC_MODEL_TAG,
                        "providerID": "synthetic",
                        "time": { "created": ts_ms, "completed": ts_ms },
                        "path": { "cwd": transcript.cwd, "root": transcript.cwd },
                    },
                    "parts": parts,
                }));
            }
            CarryEntry::ShellTurn {
                occurred_at,
                result_occurred_at,
                call_id,
                command,
                output,
                is_error,
            } => {
                let start_ms = parse_ts_ms(occurred_at, now);
                let end_ms = parse_ts_ms(result_occurred_at, now).max(start_ms);
                let msg_id = next_msg_id();
                let state = if *is_error {
                    json!({
                        "status": "error",
                        "input": { "command": command },
                        "error": output,
                        "time": { "start": start_ms, "end": end_ms },
                    })
                } else {
                    json!({
                        "status": "completed",
                        "input": { "command": command },
                        "output": output,
                        "time": { "start": start_ms, "end": end_ms },
                    })
                };
                messages.push(json!({
                    "info": {
                        "id": msg_id,
                        "sessionID": candidate_session_id,
                        "role": "assistant",
                        "modelID": SYNTHETIC_MODEL_TAG,
                        "providerID": "synthetic",
                        "time": { "created": start_ms, "completed": end_ms },
                        "path": { "cwd": transcript.cwd, "root": transcript.cwd },
                    },
                    "parts": [{
                        "id": next_part_id(),
                        "sessionID": candidate_session_id,
                        "messageID": msg_id,
                        "type": "tool",
                        "callID": call_id,
                        "tool": "bash",
                        "state": state,
                    }],
                }));
            }
            CarryEntry::ToolNote {
                occurred_at,
                markdown,
                ..
            } => {
                let ts_ms = parse_ts_ms(occurred_at, now);
                let msg_id = next_msg_id();
                messages.push(json!({
                    "info": {
                        "id": msg_id,
                        "sessionID": candidate_session_id,
                        "role": "assistant",
                        "modelID": SYNTHETIC_MODEL_TAG,
                        "providerID": "synthetic",
                        "time": { "created": ts_ms, "completed": ts_ms },
                        "path": { "cwd": transcript.cwd, "root": transcript.cwd },
                    },
                    "parts": [{
                        "id": next_part_id(),
                        "sessionID": candidate_session_id,
                        "messageID": msg_id,
                        "type": "text",
                        "text": markdown,
                    }],
                }));
            }
        }
    }

    let payload = json!({
        "info": {
            "id": candidate_session_id,
            "title": transcript.title,
            "directory": transcript.cwd,
            "time": { "created": created_ms, "updated": updated_ms },
        },
        "messages": messages,
    });
    serde_json::to_vec_pretty(&payload).map_err(|e| format!("序列化 OpenCode 导入 JSON 失败：{e}"))
}

fn render_claude_jsonl(
    transcript: &CarryTranscript,
    session_id: &str,
    now: DateTime<Utc>,
) -> Result<Vec<u8>, String> {
    let mut lines: Vec<Value> = Vec::new();
    let mut parent_uuid: Option<String> = None;
    let mut seq = 0u32;

    let mut next_ids = || {
        seq += 1;
        (
            format!("{session_id}-e{seq:04}"),
            format!("msg_carry_{seq:04}"),
        )
    };

    let fallback_ts = now.to_rfc3339();
    if !transcript.title.trim().is_empty() {
        lines.push(json!({
            "type": "custom-title",
            "sessionId": session_id,
            "customTitle": transcript.title,
            "timestamp": non_empty_ts(&transcript.started_at, &fallback_ts),
        }));
    }

    for entry in &transcript.entries {
        match entry {
            CarryEntry::UserMessage {
                occurred_at,
                text,
                images,
            } => {
                let (uuid, _) = next_ids();
                let mut content = Vec::new();
                let body = text_with_image_fallback(text, images);
                if !body.is_empty() {
                    content.push(json!({ "type": "text", "text": body }));
                }
                for image in images {
                    content.push(json!({
                        "type": "image",
                        "source": {
                            "type": "base64",
                            "media_type": image.media_type,
                            "data": image.base64_data,
                        }
                    }));
                }
                lines.push(json!({
                    "type": "user",
                    "uuid": uuid,
                    "parentUuid": parent_uuid,
                    "isSidechain": false,
                    "userType": "external",
                    "cwd": transcript.cwd,
                    "sessionId": session_id,
                    "timestamp": non_empty_ts(occurred_at, &fallback_ts),
                    "message": {
                        "role": "user",
                        "content": content,
                    }
                }));
                parent_uuid = Some(uuid);
            }
            CarryEntry::AssistantMessage {
                occurred_at,
                text,
                images,
            } => {
                let (uuid, msg_id) = next_ids();
                let mut content = Vec::new();
                let body = text_with_image_fallback(text, images);
                if !body.is_empty() {
                    content.push(json!({ "type": "text", "text": body }));
                }
                for image in images {
                    content.push(json!({
                        "type": "image",
                        "source": {
                            "type": "base64",
                            "media_type": image.media_type,
                            "data": image.base64_data,
                        }
                    }));
                }
                lines.push(json!({
                    "type": "assistant",
                    "uuid": uuid,
                    "parentUuid": parent_uuid,
                    "isSidechain": false,
                    "cwd": transcript.cwd,
                    "sessionId": session_id,
                    "timestamp": non_empty_ts(occurred_at, &fallback_ts),
                    "message": {
                        "id": msg_id,
                        "type": "message",
                        "role": "assistant",
                        "model": SYNTHETIC_MODEL_TAG,
                        "stop_reason": "end_turn",
                        "content": content,
                    }
                }));
                parent_uuid = Some(uuid);
            }
            CarryEntry::ShellTurn {
                occurred_at,
                result_occurred_at,
                call_id,
                command,
                output,
                is_error,
            } => {
                let (call_uuid, msg_id) = next_ids();
                lines.push(json!({
                    "type": "assistant",
                    "uuid": call_uuid,
                    "parentUuid": parent_uuid,
                    "isSidechain": false,
                    "cwd": transcript.cwd,
                    "sessionId": session_id,
                    "timestamp": non_empty_ts(occurred_at, &fallback_ts),
                    "message": {
                        "id": msg_id,
                        "type": "message",
                        "role": "assistant",
                        "model": SYNTHETIC_MODEL_TAG,
                        "stop_reason": "tool_use",
                        "content": [{
                            "type": "tool_use",
                            "id": call_id,
                            "name": "Bash",
                            "input": { "command": command },
                        }],
                    }
                }));
                parent_uuid = Some(call_uuid);

                let (result_uuid, _) = next_ids();
                lines.push(json!({
                    "type": "user",
                    "uuid": result_uuid,
                    "parentUuid": parent_uuid,
                    "isSidechain": false,
                    "userType": "external",
                    "cwd": transcript.cwd,
                    "sessionId": session_id,
                    "timestamp": non_empty_ts(result_occurred_at, &fallback_ts),
                    "message": {
                        "role": "user",
                        "content": [{
                            "type": "tool_result",
                            "tool_use_id": call_id,
                            "is_error": is_error,
                            "content": output,
                        }],
                    }
                }));
                parent_uuid = Some(result_uuid);
            }
            CarryEntry::ToolNote {
                occurred_at,
                markdown,
                ..
            } => {
                let (uuid, msg_id) = next_ids();
                lines.push(json!({
                    "type": "assistant",
                    "uuid": uuid,
                    "parentUuid": parent_uuid,
                    "isSidechain": false,
                    "cwd": transcript.cwd,
                    "sessionId": session_id,
                    "timestamp": non_empty_ts(occurred_at, &fallback_ts),
                    "message": {
                        "id": msg_id,
                        "type": "message",
                        "role": "assistant",
                        "model": SYNTHETIC_MODEL_TAG,
                        "stop_reason": "end_turn",
                        "content": [{ "type": "text", "text": markdown }],
                    }
                }));
                parent_uuid = Some(uuid);
            }
        }
    }

    encode_jsonl(&lines)
}

fn render_codex_jsonl(
    transcript: &CarryTranscript,
    session_id: &str,
    now: DateTime<Utc>,
) -> Result<Vec<u8>, String> {
    let fallback_ts = now.to_rfc3339();
    let start_ts = non_empty_ts(&transcript.started_at, &fallback_ts);
    let mut lines: Vec<Value> = vec![
        json!({
            "timestamp": start_ts,
            "type": "session_meta",
            "payload": {
                "id": session_id,
                "timestamp": start_ts,
                "cwd": transcript.cwd,
                "title": transcript.title,
                "originator": "mabiao-session-carry",
                "source": "cli",
            }
        }),
        json!({
            "timestamp": start_ts,
            "type": "turn_context",
            "payload": {
                "cwd": transcript.cwd,
                "model": SYNTHETIC_MODEL_TAG,
            }
        }),
    ];

    for entry in &transcript.entries {
        match entry {
            CarryEntry::UserMessage {
                occurred_at,
                text,
                images,
            } => {
                let mut content = Vec::new();
                let body = text_with_image_fallback(text, images);
                if !body.is_empty() {
                    content.push(json!({ "type": "input_text", "text": body }));
                }
                for image in images {
                    content.push(json!({
                        "type": "input_image",
                        "image_url": image_data_url(image),
                    }));
                }
                lines.push(json!({
                    "timestamp": non_empty_ts(occurred_at, &fallback_ts),
                    "type": "response_item",
                    "payload": {
                        "type": "message",
                        "role": "user",
                        "content": content,
                    }
                }));
            }
            CarryEntry::AssistantMessage {
                occurred_at,
                text,
                images,
            } => {
                let mut content = Vec::new();
                let body = text_with_image_fallback(text, images);
                if !body.is_empty() {
                    content.push(json!({ "type": "output_text", "text": body }));
                }
                for image in images {
                    content.push(json!({
                        "type": "input_image",
                        "image_url": image_data_url(image),
                    }));
                }
                lines.push(json!({
                    "timestamp": non_empty_ts(occurred_at, &fallback_ts),
                    "type": "response_item",
                    "payload": {
                        "type": "message",
                        "role": "assistant",
                        "model": SYNTHETIC_MODEL_TAG,
                        "content": content,
                    }
                }));
            }
            CarryEntry::ShellTurn {
                occurred_at,
                result_occurred_at,
                call_id,
                command,
                output,
                is_error,
            } => {
                let args = serde_json::to_string(&json!({ "command": command }))
                    .unwrap_or_else(|_| "{}".to_string());
                lines.push(json!({
                    "timestamp": non_empty_ts(occurred_at, &fallback_ts),
                    "type": "response_item",
                    "payload": {
                        "type": "function_call",
                        "name": "shell_command",
                        "call_id": call_id,
                        "arguments": args,
                    }
                }));
                let mut output_payload = json!({
                    "type": "function_call_output",
                    "call_id": call_id,
                    "output": output,
                });
                if *is_error {
                    if let Value::Object(obj) = &mut output_payload {
                        obj.insert("is_error".to_string(), Value::Bool(true));
                    }
                }
                lines.push(json!({
                    "timestamp": non_empty_ts(result_occurred_at, &fallback_ts),
                    "type": "response_item",
                    "payload": output_payload,
                }));
            }
            CarryEntry::ToolNote {
                occurred_at,
                markdown,
                ..
            } => {
                lines.push(json!({
                    "timestamp": non_empty_ts(occurred_at, &fallback_ts),
                    "type": "response_item",
                    "payload": {
                        "type": "message",
                        "role": "assistant",
                        "model": SYNTHETIC_MODEL_TAG,
                        "content": [{ "type": "output_text", "text": markdown }],
                    }
                }));
            }
        }
    }

    encode_jsonl(&lines)
}

fn render_grok_summary(
    transcript: &CarryTranscript,
    session_id: &str,
    now: DateTime<Utc>,
) -> Result<Vec<u8>, String> {
    let fallback_ts = now.to_rfc3339();
    let payload = json!({
        "session_id": session_id,
        "cwd": transcript.cwd,
        "title": transcript.title,
        "current_model_id": SYNTHETIC_MODEL_TAG,
        "created_at": non_empty_ts(&transcript.started_at, &fallback_ts),
        "updated_at": non_empty_ts(&transcript.ended_at, &fallback_ts),
    });
    serde_json::to_vec_pretty(&payload).map_err(|e| format!("序列化 Grok summary.json 失败：{e}"))
}

/// Grok `updates.jsonl`：显式省略 `usage` 与 `_meta.totalTokens` 字段，确保零消耗记录、零未定价诊断。
fn render_grok_updates_jsonl(
    transcript: &CarryTranscript,
    now: DateTime<Utc>,
) -> Result<Vec<u8>, String> {
    let start_ms = parse_ts_ms(&transcript.started_at, now);
    let mut lines: Vec<Value> = vec![json!({
        "timestamp": start_ms,
        "method": "session/update",
        "params": {
            "_meta": {
                "eventId": "carry-model-0",
                "agentTimestampMs": start_ms,
            },
            "update": {
                "_meta": {
                    "modelId": SYNTHETIC_MODEL_TAG,
                }
            }
        }
    })];

    let mut seq = 0u32;
    let mut prompt_seq = 0u32;
    let mut current_prompt = "carry-p-1".to_string();

    for entry in &transcript.entries {
        match entry {
            CarryEntry::UserMessage {
                occurred_at,
                text,
                images,
            } => {
                prompt_seq += 1;
                current_prompt = format!("carry-p-{prompt_seq}");
                seq += 1;
                let ts_ms = parse_ts_ms(occurred_at, now);
                let content = grok_message_content(text, images);
                lines.push(json!({
                    "timestamp": ts_ms,
                    "method": "session/update",
                    "params": {
                        "_meta": {
                            "eventId": format!("carry-e-{seq}"),
                            "promptId": current_prompt,
                            "agentTimestampMs": ts_ms,
                        },
                        "update": {
                            "sessionUpdate": "user_message_chunk",
                            "message_id": format!("carry-m-{seq}"),
                            "content": content,
                        }
                    }
                }));
            }
            CarryEntry::AssistantMessage {
                occurred_at,
                text,
                images,
            } => {
                seq += 1;
                let ts_ms = parse_ts_ms(occurred_at, now);
                let content = grok_message_content(text, images);
                lines.push(json!({
                    "timestamp": ts_ms,
                    "method": "session/update",
                    "params": {
                        "_meta": {
                            "eventId": format!("carry-e-{seq}"),
                            "promptId": current_prompt,
                            "agentTimestampMs": ts_ms,
                        },
                        "update": {
                            "sessionUpdate": "agent_message_chunk",
                            "message_id": format!("carry-m-{seq}"),
                            "_meta": { "modelId": SYNTHETIC_MODEL_TAG },
                            "content": content,
                        }
                    }
                }));
            }
            CarryEntry::ShellTurn {
                occurred_at,
                result_occurred_at,
                call_id,
                command,
                output,
                is_error,
            } => {
                seq += 1;
                let call_ms = parse_ts_ms(occurred_at, now);
                lines.push(json!({
                    "timestamp": call_ms,
                    "method": "session/update",
                    "params": {
                        "_meta": {
                            "eventId": format!("carry-e-{seq}"),
                            "promptId": current_prompt,
                            "agentTimestampMs": call_ms,
                        },
                        "update": {
                            "sessionUpdate": "tool_call",
                            "toolCallId": call_id,
                            "title": "run_terminal_command",
                            "name": "run_terminal_command",
                            "rawInput": { "command": command },
                        }
                    }
                }));
                seq += 1;
                let res_ms = parse_ts_ms(result_occurred_at, now).max(call_ms);
                lines.push(json!({
                    "timestamp": res_ms,
                    "method": "session/update",
                    "params": {
                        "_meta": {
                            "eventId": format!("carry-e-{seq}"),
                            "promptId": current_prompt,
                            "agentTimestampMs": res_ms,
                        },
                        "update": {
                            "sessionUpdate": "tool_call_update",
                            "toolCallId": call_id,
                            "status": if *is_error { "failed" } else { "completed" },
                            "content": [{
                                "type": "content",
                                "content": { "type": "text", "text": output },
                            }],
                        }
                    }
                }));
            }
            CarryEntry::ToolNote {
                occurred_at,
                markdown,
                ..
            } => {
                seq += 1;
                let ts_ms = parse_ts_ms(occurred_at, now);
                lines.push(json!({
                    "timestamp": ts_ms,
                    "method": "session/update",
                    "params": {
                        "_meta": {
                            "eventId": format!("carry-e-{seq}"),
                            "promptId": current_prompt,
                            "agentTimestampMs": ts_ms,
                        },
                        "update": {
                            "sessionUpdate": "agent_message_chunk",
                            "message_id": format!("carry-m-{seq}"),
                            "_meta": { "modelId": SYNTHETIC_MODEL_TAG },
                            "content": { "type": "text", "text": markdown },
                        }
                    }
                }));
            }
        }
    }

    let end_ms = parse_ts_ms(&transcript.ended_at, now).max(start_ms);
    seq += 1;
    lines.push(json!({
        "timestamp": end_ms,
        "method": "_x.ai/session/update",
        "params": {
            "_meta": {
                "eventId": format!("carry-e-{seq}"),
                "promptId": current_prompt,
                "agentTimestampMs": end_ms,
            },
            "update": {
                "sessionUpdate": "turn_completed",
                "prompt_id": current_prompt,
                "stop_reason": "end_turn",
            }
        }
    }));

    encode_jsonl(&lines)
}

fn render_pi_omp_jsonl(
    transcript: &CarryTranscript,
    session_id: &str,
    now: DateTime<Utc>,
) -> Result<Vec<u8>, String> {
    let fallback_ts = now.to_rfc3339();
    let start_ts = non_empty_ts(&transcript.started_at, &fallback_ts);
    let mut lines: Vec<Value> = vec![json!({
        "type": "session",
        "version": 3,
        "id": session_id,
        "timestamp": start_ts,
        "cwd": transcript.cwd,
    })];
    if !transcript.title.trim().is_empty() {
        lines.push(json!({
            "type": "title",
            "id": "carry-title",
            "timestamp": start_ts,
            "title": transcript.title,
        }));
    }
    lines.push(json!({
        "type": "model_change",
        "id": "carry-model",
        "timestamp": start_ts,
        "provider": "synthetic",
        "modelId": SYNTHETIC_MODEL_TAG,
    }));

    let mut parent_id: Option<String> = Some("carry-model".to_string());
    let mut seq = 0u32;
    let mut next_id = || {
        seq += 1;
        format!("carry-m-{seq:04}")
    };

    for entry in &transcript.entries {
        match entry {
            CarryEntry::UserMessage {
                occurred_at,
                text,
                images,
            } => {
                let id = next_id();
                let mut content = Vec::new();
                let body = text_with_image_fallback(text, images);
                if !body.is_empty() {
                    content.push(json!({ "type": "text", "text": body }));
                }
                for image in images {
                    content.push(json!({
                        "type": "image",
                        "mimeType": image.media_type,
                        "data": image.base64_data,
                    }));
                }
                lines.push(json!({
                    "type": "message",
                    "id": id,
                    "parentId": parent_id,
                    "timestamp": non_empty_ts(occurred_at, &fallback_ts),
                    "message": {
                        "role": "user",
                        "content": content,
                    }
                }));
                parent_id = Some(id);
            }
            CarryEntry::AssistantMessage {
                occurred_at,
                text,
                images,
            } => {
                let id = next_id();
                let mut content = Vec::new();
                let body = text_with_image_fallback(text, images);
                if !body.is_empty() {
                    content.push(json!({ "type": "text", "text": body }));
                }
                for image in images {
                    content.push(json!({
                        "type": "image",
                        "mimeType": image.media_type,
                        "data": image.base64_data,
                    }));
                }
                lines.push(json!({
                    "type": "message",
                    "id": id,
                    "parentId": parent_id,
                    "timestamp": non_empty_ts(occurred_at, &fallback_ts),
                    "message": {
                        "role": "assistant",
                        "provider": "synthetic",
                        "model": SYNTHETIC_MODEL_TAG,
                        "content": content,
                    }
                }));
                parent_id = Some(id);
            }
            CarryEntry::ShellTurn {
                occurred_at,
                result_occurred_at,
                call_id,
                command,
                output,
                is_error,
            } => {
                let call_entry_id = next_id();
                lines.push(json!({
                    "type": "message",
                    "id": call_entry_id,
                    "parentId": parent_id,
                    "timestamp": non_empty_ts(occurred_at, &fallback_ts),
                    "message": {
                        "role": "assistant",
                        "provider": "synthetic",
                        "model": SYNTHETIC_MODEL_TAG,
                        "content": [{
                            "type": "toolCall",
                            "id": call_id,
                            "name": "bash",
                            "arguments": { "command": command },
                        }],
                    }
                }));
                parent_id = Some(call_entry_id);

                let result_entry_id = next_id();
                lines.push(json!({
                    "type": "message",
                    "id": result_entry_id,
                    "parentId": parent_id,
                    "timestamp": non_empty_ts(result_occurred_at, &fallback_ts),
                    "message": {
                        "role": "toolResult",
                        "toolCallId": call_id,
                        "toolName": "bash",
                        "isError": is_error,
                        "content": [{ "type": "text", "text": output }],
                    }
                }));
                parent_id = Some(result_entry_id);
            }
            CarryEntry::ToolNote {
                occurred_at,
                markdown,
                ..
            } => {
                let id = next_id();
                lines.push(json!({
                    "type": "message",
                    "id": id,
                    "parentId": parent_id,
                    "timestamp": non_empty_ts(occurred_at, &fallback_ts),
                    "message": {
                        "role": "assistant",
                        "provider": "synthetic",
                        "model": SYNTHETIC_MODEL_TAG,
                        "content": [{ "type": "text", "text": markdown }],
                    }
                }));
                parent_id = Some(id);
            }
        }
    }

    encode_jsonl(&lines)
}

fn grok_message_content(text: &str, images: &[CarryImage]) -> Value {
    let body = text_with_image_fallback(text, images);
    if images.is_empty() {
        return json!({ "type": "text", "text": body });
    }
    let mut parts = Vec::new();
    if !body.is_empty() {
        parts.push(json!({ "type": "text", "text": body }));
    }
    for image in images {
        parts.push(json!({
            "type": "image",
            "mimeType": image.media_type,
            "data": image.base64_data,
        }));
    }
    Value::Array(parts)
}

fn text_with_image_fallback(text: &str, images: &[CarryImage]) -> String {
    if !text.trim().is_empty() {
        return text.to_string();
    }
    if images.is_empty() {
        return String::new();
    }
    "[image]".to_string()
}

fn image_data_url(image: &CarryImage) -> String {
    format!("data:{};base64,{}", image.media_type, image.base64_data)
}

fn encode_jsonl(lines: &[Value]) -> Result<Vec<u8>, String> {
    let mut out = String::new();
    for line in lines {
        let serialized = serde_json::to_string(line)
            .map_err(|error| format!("序列化目标会话 JSONL 失败：{error}"))?;
        out.push_str(&serialized);
        out.push('\n');
    }
    Ok(out.into_bytes())
}

fn claude_project_slug(cwd: &str) -> String {
    let trimmed = cwd.trim();
    if trimmed.is_empty() {
        return "carry".to_string();
    }
    let slug: String = trimmed
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' {
                ch
            } else {
                '-'
            }
        })
        .collect();
    if slug.trim_matches('-').is_empty() {
        "carry".to_string()
    } else {
        slug
    }
}

fn pi_project_slug(cwd: &str) -> String {
    let trimmed = cwd.trim().trim_matches(|ch| matches!(ch, '/' | '\\'));
    if trimmed.is_empty() {
        return "--carry--".to_string();
    }
    let inner: String = trimmed
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' {
                ch
            } else {
                '-'
            }
        })
        .collect();
    let inner = inner.trim_matches('-');
    if inner.is_empty() {
        "--carry--".to_string()
    } else {
        format!("--{inner}--")
    }
}

fn grok_project_slug(cwd: &str) -> String {
    let trimmed = cwd.trim();
    if trimmed.is_empty() {
        return "carry".to_string();
    }
    let encoded = urlencoding::encode(trimmed).into_owned();
    if encoded.is_empty() || encoded == "." || encoded == ".." || encoded.contains(['/', '\\']) {
        "carry".to_string()
    } else {
        encoded
    }
}

fn non_empty_ts<'a>(value: &'a str, fallback: &'a str) -> &'a str {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        fallback
    } else {
        trimmed
    }
}

fn parse_ts_ms(value: &str, fallback: DateTime<Utc>) -> i64 {
    chrono::DateTime::parse_from_rfc3339(value.trim())
        .map(|dt| dt.timestamp_millis())
        .unwrap_or_else(|_| fallback.timestamp_millis())
}
