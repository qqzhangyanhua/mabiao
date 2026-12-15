use crate::conversation::build_export;
use crate::domain::ConversationExportFormat;
use crate::query;

use super::args::{self, Args};
use super::readonly::{filter_from, prices, with_readonly};
use super::{fail, usage_error, CommandError, Env, Io};

const HELP: &str = "\
用法:
  mabiao export daily [--from <RFC3339>] [--to <RFC3339>]
  mabiao export session --source <id> --session <id> [--format json|markdown]
  daily 输出与 ccusage daily --json 同构的本机日报。
  session 导出单场原始 JSON，或 Markdown。只读受信任路径上的会话文件。
";

pub(super) fn run(raw: &[String], io: &mut Io, env: &Env) -> Result<(), CommandError> {
    if raw.is_empty() || (raw.iter().any(|arg| arg == "-h" || arg == "--help") && raw.len() == 1) {
        io.write_stdout_text(HELP);
        return Ok(());
    }
    let command = raw[0].as_str();
    let rest = &raw[1..];
    match command {
        "daily" => daily(rest, io, env),
        "session" => session(rest, io, env),
        "-h" | "--help" => {
            io.write_stdout_text(HELP);
            Ok(())
        }
        other => Err(usage_error(format!(
            "未知导出对象：{other}（可用：daily、session）"
        ))),
    }
}

fn daily(raw: &[String], io: &mut Io, env: &Env) -> Result<(), CommandError> {
    let args = checked(raw, &["help", "from", "to"])?;
    if args::has(&args, "help") {
        io.write_stdout_text(HELP);
        return Ok(());
    }
    let from = args::one(&args, "from").map_err(usage_error)?;
    let to = args::one(&args, "to").map_err(usage_error)?;
    let prices = prices(env);
    let json = with_readonly(env, empty_daily, |conn| {
        query::ccusage_daily_json(conn, &filter_from(from, to), &prices)
    })
    .map_err(fail)?;
    io.write_stdout_text(&json);
    io.write_stdout(b"\n");
    Ok(())
}

fn session(raw: &[String], io: &mut Io, env: &Env) -> Result<(), CommandError> {
    let args = checked(raw, &["help", "source", "session", "format"])?;
    if args::has(&args, "help") {
        io.write_stdout_text(HELP);
        return Ok(());
    }
    let source = args::one(&args, "source")
        .map_err(usage_error)?
        .ok_or_else(|| usage_error("缺少 --source"))?;
    let session_id = args::one(&args, "session")
        .map_err(usage_error)?
        .ok_or_else(|| usage_error("缺少 --session"))?;
    let format = match args::one(&args, "format").map_err(usage_error)? {
        None | Some("json") => ConversationExportFormat::Json,
        Some("markdown") => ConversationExportFormat::Markdown,
        Some("markdown-messages" | "markdown_messages") => {
            ConversationExportFormat::MarkdownMessages
        }
        Some(other) => {
            return Err(usage_error(format!(
                "未知格式：{other}（可用：json、markdown、markdown-messages）"
            )))
        }
    };
    if !env.db.exists() {
        return Err(fail("未找到该对话记录"));
    }
    let bytes = with_readonly(env, Vec::new, |conn| {
        build_export(conn, &env.home, source, session_id, format).map(|dto| dto.content)
    })
    .map_err(fail)?;
    io.write_stdout(&bytes);
    if !bytes.ends_with(b"\n") {
        io.write_stdout(b"\n");
    }
    Ok(())
}

fn empty_daily() -> String {
    crate::ccusage_export::to_pretty_json(&crate::ccusage_export::from_model_rows(Vec::new()))
        .expect("空日报可以序列化")
}

fn checked(raw: &[String], allowed: &[&str]) -> Result<Args, CommandError> {
    let args = args::parse(raw).map_err(usage_error)?;
    args::reject_unknown(&args, allowed).map_err(usage_error)?;
    args::reject_rest(&args).map_err(usage_error)?;
    Ok(args)
}
