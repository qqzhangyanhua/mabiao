use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde_json::Value;

use super::event_store::{is_tool_result_shadow_text, stream_events_for_export, ExportRecord};
#[cfg(test)]
use super::normalize::ParsedConversation;
#[cfg(test)]
use super::parse_conversation_files;
#[cfg(test)]
use super::session_store::ensure_matching_session;
use super::session_store::load_trusted_session_files;
use super::{qwen, raw_export_extension};
use crate::domain::{
    ConversationAttachment, ConversationAttachmentStatus as AttachmentStatus, ConversationEvent,
    ConversationEventActor as EventActor, ConversationEventKind as EventKind,
    ConversationExportDto, ConversationExportFormat, ConversationSessionRow, Source,
};
use crate::user_files;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MarkdownExportMode {
    Full,
    MessagesOnly,
}

pub fn build_export(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
    format: ConversationExportFormat,
) -> Result<ConversationExportDto, String> {
    let mut content = Vec::new();
    let default_name = stream_export(conn, home, source, session_id, format, &mut content)?;
    Ok(ConversationExportDto {
        default_name,
        content,
    })
}

#[cfg(test)]
pub fn parsed_export(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
    format: ConversationExportFormat,
) -> Result<ConversationExportDto, String> {
    let (source, session, paths) = prepare_export(conn, home, source, session_id, format)?;
    let content = match format {
        ConversationExportFormat::Json => raw_json_bytes(source, &session.session_id, &paths)?,
        ConversationExportFormat::Markdown => {
            let mut content = Vec::new();
            write_parsed_markdown(
                source,
                &session,
                &paths,
                MarkdownExportMode::Full,
                &mut content,
            )?;
            content
        }
        ConversationExportFormat::MarkdownMessages => {
            let mut content = Vec::new();
            write_parsed_markdown(
                source,
                &session,
                &paths,
                MarkdownExportMode::MessagesOnly,
                &mut content,
            )?;
            content
        }
    };
    Ok(ConversationExportDto {
        default_name: export_file_name(&session, source, format)?,
        content,
    })
}

pub fn export_default_name(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
    format: ConversationExportFormat,
) -> Result<String, String> {
    let (source, session, _) = prepare_export(conn, home, source, session_id, format)?;
    export_file_name(&session, source, format)
}

fn stream_export(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
    format: ConversationExportFormat,
    writer: &mut dyn Write,
) -> Result<String, String> {
    let (source, session, paths) = prepare_export(conn, home, source, session_id, format)?;
    match format {
        ConversationExportFormat::Json => {
            stream_raw_json(source, &session.session_id, &paths, writer)?
        }
        ConversationExportFormat::Markdown => {
            stream_markdown(
                conn,
                home,
                source,
                &session,
                &paths,
                MarkdownExportMode::Full,
                writer,
            )?;
        }
        ConversationExportFormat::MarkdownMessages => {
            stream_markdown(
                conn,
                home,
                source,
                &session,
                &paths,
                MarkdownExportMode::MessagesOnly,
                writer,
            )?;
        }
    }
    export_file_name(&session, source, format)
}

pub fn write_conversation_export(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
    format: ConversationExportFormat,
    path: &Path,
    expected_mtime: Option<&str>,
) -> Result<(), String> {
    user_files::write_export_with(path, expected_mtime, |writer| {
        stream_export(conn, home, source, session_id, format, writer).map(|_| ())
    })?;
    Ok(())
}

fn prepare_export(
    conn: &Connection,
    home: &Path,
    source: &str,
    session_id: &str,
    format: ConversationExportFormat,
) -> Result<(Source, ConversationSessionRow, Vec<PathBuf>), String> {
    let (source, session, paths) = load_trusted_session_files(conn, home, source, session_id)?;
    validate_export_format(source, &paths, format)?;
    Ok((source, session, paths))
}

fn validate_export_format(
    source: Source,
    paths: &[PathBuf],
    format: ConversationExportFormat,
) -> Result<(), String> {
    if format == ConversationExportFormat::Json {
        raw_export_availability(source, paths.len())?;
    }
    Ok(())
}

pub(super) fn raw_export_availability(
    source: Source,
    file_count: usize,
) -> Result<&'static str, String> {
    let extension = raw_export_extension(source)?.ok_or("该来源不支持导出单一原始对话文件")?;
    if file_count > 1 {
        return Err("该会话包含多个原始文件，无法导出为单一原始文件".to_string());
    }
    Ok(extension)
}

fn export_file_name(
    session: &ConversationSessionRow,
    source: Source,
    format: ConversationExportFormat,
) -> Result<String, String> {
    let base_name = safe_export_name(&session.title, &session.session_id);
    Ok(match format {
        ConversationExportFormat::Markdown => format!("{base_name}.md"),
        ConversationExportFormat::MarkdownMessages => format!("{base_name}-messages.md"),
        ConversationExportFormat::Json => format!(
            "{base_name}.{}",
            raw_export_extension(source)?.unwrap_or("jsonl")
        ),
    })
}

fn stream_markdown(
    conn: &Connection,
    home: &Path,
    source: Source,
    session: &ConversationSessionRow,
    paths: &[PathBuf],
    mode: MarkdownExportMode,
    writer: &mut dyn Write,
) -> Result<(), String> {
    match mode {
        MarkdownExportMode::Full => {
            stream_events_for_export(conn, home, source, session, paths, |record| match record {
                ExportRecord::Header(header_session) => {
                    write_markdown_header(writer, header_session)
                }
                ExportRecord::Event(event) => write_markdown_event(writer, event),
            })
        }
        MarkdownExportMode::MessagesOnly => {
            let mut batcher = MessagesOnlyBatcher::default();
            stream_events_for_export(conn, home, source, session, paths, |record| match record {
                ExportRecord::Header(header_session) => {
                    write_markdown_header(writer, header_session)
                }
                ExportRecord::Event(event) => batcher.push(writer, event),
            })?;
            batcher.flush(writer)
        }
    }
}

#[cfg(test)]
fn write_parsed_markdown(
    source: Source,
    session: &ConversationSessionRow,
    paths: &[PathBuf],
    mode: MarkdownExportMode,
    writer: &mut dyn Write,
) -> Result<(), String> {
    let parsed = parsed_conversation(source, session, paths)?;
    write_markdown_header(writer, &parsed.session)?;
    match mode {
        MarkdownExportMode::Full => {
            for event in &parsed.events {
                write_markdown_event(writer, event)?;
            }
            Ok(())
        }
        MarkdownExportMode::MessagesOnly => {
            let mut batcher = MessagesOnlyBatcher::default();
            for event in &parsed.events {
                batcher.push(writer, event)?;
            }
            batcher.flush(writer)
        }
    }
}

#[cfg(test)]
fn parsed_conversation(
    source: Source,
    session: &ConversationSessionRow,
    paths: &[PathBuf],
) -> Result<ParsedConversation, String> {
    let parsed = parse_conversation_files(source, paths, &session.session_id, true)?;
    ensure_matching_session(&parsed, session)?;
    Ok(parsed)
}

fn stream_raw_json(
    source: Source,
    session_id: &str,
    paths: &[PathBuf],
    writer: &mut dyn Write,
) -> Result<(), String> {
    if source == Source::Qwen {
        return writer
            .write_all(&qwen::export_session_records(&paths[0], session_id)?)
            .map_err(write_error);
    }
    let mut source_file =
        fs::File::open(&paths[0]).map_err(|error| format!("读取原始文件失败：{error}"))?;
    io::copy(&mut source_file, writer).map_err(|error| format!("导出原始文件失败：{error}"))?;
    Ok(())
}

#[cfg(test)]
fn raw_json_bytes(source: Source, session_id: &str, paths: &[PathBuf]) -> Result<Vec<u8>, String> {
    let mut content = Vec::new();
    stream_raw_json(source, session_id, paths, &mut content)?;
    Ok(content)
}

fn write_markdown_header(
    writer: &mut dyn Write,
    session: &ConversationSessionRow,
) -> Result<(), String> {
    write_fmt(
        writer,
        format_args!(
            "# {}\n\n- 来源：{}\n- 会话 ID：`{}`\n- 项目：{}\n- 模型：{}\n- 开始：{}\n- 结束：{}\n\n",
            session.title,
            session.source,
            session.session_id,
            explicit_value(&session.project),
            explicit_value(&session.model),
            explicit_value(&session.started_at),
            explicit_value(&session.ended_at),
        ),
    )
}

fn is_collapsible_full_event(event: &ConversationEvent) -> bool {
    matches!(
        event.kind,
        EventKind::Plan | EventKind::ToolCall | EventKind::ToolResult
    ) || (event.kind == EventKind::Error && event.actor == Some(EventActor::Tool))
}

fn write_markdown_event(writer: &mut dyn Write, event: &ConversationEvent) -> Result<(), String> {
    if is_collapsible_full_event(event) {
        return write_collapsed_markdown_event(writer, event);
    }
    write_fmt(
        writer,
        format_args!(
            "---\n\n## {} · {}\n\n- 时间：{}\n",
            event.sequence,
            event.kind.as_str(),
            event.occurred_at.as_deref().unwrap_or("时间缺失")
        ),
    )?;
    if let Some(actor) = event.actor {
        write_fmt(writer, format_args!("- 角色：{}\n", actor.as_str()))?;
    }
    if let Some(name) = &event.name {
        write_fmt(writer, format_args!("- 名称：`{name}`\n"))?;
    }
    if let Some(origin) = &event.prompt_origin {
        write_fmt(writer, format_args!("- 提示来源：`{origin}`\n"))?;
    }
    if let Some(text) = &event.text {
        write_str(writer, "\n")?;
        write_str(writer, text)?;
        if !text.ends_with('\n') {
            write_str(writer, "\n")?;
        }
    }
    write_attachments(writer, &event.attachments)?;
    if let Some(details) = export_details(&event.details) {
        write_str(writer, "\n<details>\n<summary>原始事件数据</summary>\n\n")?;
        write_fenced_block(writer, "json", &details)?;
        write_str(writer, "\n</details>\n")?;
    }
    Ok(())
}

fn write_collapsed_markdown_event(
    writer: &mut dyn Write,
    event: &ConversationEvent,
) -> Result<(), String> {
    let summary = escape_summary_text(&collapsed_summary(event));
    write_fmt(
        writer,
        format_args!("---\n\n<details>\n<summary>{summary}</summary>\n"),
    )?;
    if let Some(text) = event.text.as_deref().filter(|text| !text.is_empty()) {
        write_str(writer, "\n")?;
        if event.kind == EventKind::Plan {
            let safe = escape_closing_details_tag(text);
            write_str(writer, &safe)?;
            if !safe.ends_with('\n') {
                write_str(writer, "\n")?;
            }
        } else {
            let lang = if event.kind == EventKind::ToolCall {
                tool_call_code_lang(text)
            } else {
                ""
            };
            write_fenced_block(writer, lang, text)?;
        }
    }
    write_attachments(writer, &event.attachments)?;
    if let Some(details) = export_details(&event.details) {
        write_str(writer, "\n原始事件数据：\n\n")?;
        write_fenced_block(writer, "json", &details)?;
    }
    write_str(writer, "\n</details>\n")
}

fn collapsed_summary(event: &ConversationEvent) -> String {
    let time = event.occurred_at.as_deref().unwrap_or("时间缺失");
    let label = match event.kind {
        EventKind::Plan => match event.name.as_deref() {
            Some("redacted_thinking") => "思考（已隐藏）".to_string(),
            Some(name) if !name.trim().is_empty() => format!("思考：{name}"),
            _ => "思考".to_string(),
        },
        EventKind::ToolCall => match event.name.as_deref() {
            Some(name) if !name.trim().is_empty() => format!("工具调用：{name}"),
            _ => "工具调用".to_string(),
        },
        EventKind::ToolResult => match event.name.as_deref() {
            Some(name) if !name.trim().is_empty() => format!("工具结果：{name}"),
            _ => "工具结果".to_string(),
        },
        EventKind::Error => match event.name.as_deref() {
            Some(name) if !name.trim().is_empty() => format!("工具错误：{name}"),
            _ => "工具错误".to_string(),
        },
        other => other.as_str().to_string(),
    };
    format!("{label} · #{} · {time}", event.sequence)
}

/// 按 `(source_file, source_sequence)` 暂存同一原始行的事件，过滤 Claude/Anthropic 等来源把
/// `tool_result` 包装在 `role=user` 记录中产生的重复用户消息影子，避免把工具输出误导成人类提问。
#[derive(Default)]
struct MessagesOnlyBatcher {
    current_key: Option<(String, u32)>,
    pending: Vec<ConversationEvent>,
}

impl MessagesOnlyBatcher {
    fn push(&mut self, writer: &mut dyn Write, event: &ConversationEvent) -> Result<(), String> {
        let key = (event.source_file.clone(), event.source_sequence);
        if self.current_key.as_ref() != Some(&key) {
            self.flush(writer)?;
            self.current_key = Some(key);
        }
        self.pending.push(event.clone());
        Ok(())
    }

    fn flush(&mut self, writer: &mut dyn Write) -> Result<(), String> {
        if self.pending.is_empty() {
            return Ok(());
        }
        for event in &self.pending {
            if is_tool_result_shadow_message(event, &self.pending) {
                continue;
            }
            write_markdown_message_only(writer, event)?;
        }
        self.pending.clear();
        self.current_key = None;
        Ok(())
    }
}

pub(super) fn is_tool_result_shadow_message(
    event: &ConversationEvent,
    same_source_line: &[ConversationEvent],
) -> bool {
    if !event.is_human_turn() {
        return false;
    }
    let tool_siblings: Vec<(Option<&str>, bool)> = same_source_line
        .iter()
        .filter(|sibling| {
            sibling.kind == EventKind::ToolResult
                || (sibling.kind == EventKind::Error && sibling.actor == Some(EventActor::Tool))
        })
        .map(|sibling| {
            (
                sibling.text.as_deref(),
                sibling.content_status == crate::domain::ConversationEventContentStatus::Deferred,
            )
        })
        .collect();
    is_tool_result_shadow_text(
        event.text.as_deref(),
        event.content_status == crate::domain::ConversationEventContentStatus::Deferred,
        &tool_siblings,
    )
}

fn write_markdown_message_only(
    writer: &mut dyn Write,
    event: &ConversationEvent,
) -> Result<(), String> {
    let role_label = if event.is_human_turn() {
        "用户"
    } else if event.kind == EventKind::Message && event.actor == Some(EventActor::Assistant) {
        "助手"
    } else {
        return Ok(());
    };
    let Some(text) = event.text.as_deref().filter(|text| !text.trim().is_empty()) else {
        return Ok(());
    };
    let time = event.occurred_at.as_deref().unwrap_or("时间缺失");
    write_fmt(writer, format_args!("---\n\n## {role_label} · {time}\n\n"))?;
    write_str(writer, text)?;
    if !text.ends_with('\n') {
        write_str(writer, "\n")?;
    }
    write_str(writer, "\n")
}

fn write_attachments(
    writer: &mut dyn Write,
    attachments: &[ConversationAttachment],
) -> Result<(), String> {
    if attachments.is_empty() {
        return Ok(());
    }
    write_str(writer, "\n### 附件\n\n")?;
    for attachment in attachments {
        let status = match attachment.status {
            AttachmentStatus::Available => "可用",
            AttachmentStatus::Missing => "附件缺失",
            AttachmentStatus::Embedded => "内嵌",
            AttachmentStatus::Unsupported => "不支持应用内加载",
        };
        let size = attachment
            .size_bytes
            .map(|size| format!("{size} bytes"))
            .unwrap_or_else(|| "大小未知".to_string());
        write_fmt(
            writer,
            format_args!(
                "- **{}** · `{}` · {} · {} · {}\n",
                attachment.name, attachment.original_path, attachment.media_type, size, status
            ),
        )?;
    }
    Ok(())
}

/// 动态计算代码围栏长度：始终 >= 3 且严格大于正文中任意连续反引号长度。
fn dynamic_fence(content: &str) -> String {
    let mut max_run = 0usize;
    let mut current = 0usize;
    for byte in content.bytes() {
        if byte == b'`' {
            current += 1;
            if current > max_run {
                max_run = current;
            }
        } else {
            current = 0;
        }
    }
    "`".repeat(max_run.max(2) + 1)
}

fn write_fenced_block(writer: &mut dyn Write, lang: &str, content: &str) -> Result<(), String> {
    let fence = dynamic_fence(content);
    write_fmt(writer, format_args!("{fence}{lang}\n"))?;
    write_str(writer, content)?;
    if !content.ends_with('\n') {
        write_str(writer, "\n")?;
    }
    write_fmt(writer, format_args!("{fence}\n"))
}

fn tool_call_code_lang(text: &str) -> &'static str {
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        "json"
    } else {
        ""
    }
}

fn escape_summary_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace(['\r', '\n'], " ")
}

fn escape_closing_details_tag(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let needle = "</details>";
    if !lower.contains(needle) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 16);
    let mut cursor = 0;
    while let Some(rel) = lower[cursor..].find(needle) {
        let start = cursor + rel;
        out.push_str(&text[cursor..start]);
        out.push_str("&lt;/details&gt;");
        cursor = start + needle.len();
    }
    out.push_str(&text[cursor..]);
    out
}

fn safe_export_name(title: &str, session_id: &str) -> String {
    let source = if title.trim().is_empty() {
        session_id
    } else {
        title.trim()
    };
    let name: String = source
        .chars()
        .map(|character| match character {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => character,
        })
        .take(100)
        .collect();
    if name.is_empty() {
        "conversation".to_string()
    } else {
        name
    }
}

fn explicit_value(value: &str) -> &str {
    if value.is_empty() {
        "缺失"
    } else {
        value
    }
}

fn export_details(details: &Value) -> Option<String> {
    let mut details = details.clone();
    if let Value::Object(object) = &mut details {
        object.remove("content");
        object.remove("message");
        object.remove("output");
        object.remove("result");
        if object.is_empty() {
            return None;
        }
    } else if details.is_null() {
        return None;
    }
    serde_json::to_string_pretty(&details).ok()
}

fn write_fmt(writer: &mut dyn Write, args: std::fmt::Arguments<'_>) -> Result<(), String> {
    writer.write_fmt(args).map_err(write_error)
}

fn write_str(writer: &mut dyn Write, text: &str) -> Result<(), String> {
    writer.write_all(text.as_bytes()).map_err(write_error)
}

fn write_error(error: io::Error) -> String {
    format!("写入导出文件失败：{error}")
}
