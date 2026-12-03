use crate::push::{self, PushEnv, PushPreviewDto, PushRange, PushRunInput};
use crate::remote_server::{self, store::RemoteServerPaths};

use super::args::{self, Args};
use super::format;
use super::readonly::{self, ReadOnlyConnections};
use super::{fail, usage_error, CommandError, Env, Io};

const HISTORY_FILE: &str = "push_history.json";

const HELP: &str = "\
用法:
  mabiao push preview [--from <RFC3339>] [--to <RFC3339>] [--source <id>]
  mabiao push run [--from <RFC3339>] [--to <RFC3339>] [--source <id>]
  preview 只读本机并给出将推送的数量，不联网。
  run 执行已登录远程服务的推送。未登录时退出码为 1。
";

pub(super) fn run(raw: &[String], io: &mut Io, env: &Env) -> Result<(), CommandError> {
    if raw.is_empty() || matches!(raw.first().map(String::as_str), Some("-h" | "--help")) {
        io.write_stdout_text(HELP);
        return Ok(());
    }
    let command = raw[0].as_str();
    let rest = &raw[1..];
    match command {
        "preview" => preview(rest, io, env),
        "run" => execute(rest, io, env),
        other => Err(usage_error(format!(
            "未知推送动作：{other}（可用：preview、run）"
        ))),
    }
}

fn preview(raw: &[String], io: &mut Io, env: &Env) -> Result<(), CommandError> {
    let args = checked(raw)?;
    if args::has(&args, "help") {
        io.write_stdout_text(HELP);
        return Ok(());
    }
    let range = push_range(&args).map_err(usage_error)?;
    if !env.db.exists() {
        return format::write_pretty(io, &empty_preview()).map_err(fail);
    }
    let conns = ReadOnlyConnections::open(&env.db).map_err(fail)?;
    let prices = readonly::prices(env);
    let remote = RemoteServerPaths::in_dir(&env.app_data);
    let history = env.app_data.join(HISTORY_FILE);
    let dto = push::preview(
        &PushEnv {
            conns: &conns,
            home: &env.home,
            prices: &prices,
            remote: &remote,
            history: &history,
            now: env.now,
        },
        &range,
    )
    .map_err(fail)?;
    format::write_pretty(io, &dto).map_err(fail)
}

fn execute(raw: &[String], io: &mut Io, env: &Env) -> Result<(), CommandError> {
    let args = checked(raw)?;
    if args::has(&args, "help") {
        io.write_stdout_text(HELP);
        return Ok(());
    }
    let range = push_range(&args).map_err(usage_error)?;
    let history = env.app_data.join(HISTORY_FILE);
    let _guard = push::RunGuard::acquire(&push::ledger::path_beside(&history)).map_err(fail)?;
    remote_server::push_credentials(&RemoteServerPaths::in_dir(&env.app_data), env.now)
        .map_err(fail)?;
    if !env.db.exists() {
        return format::write_pretty(io, &empty_outcome()).map_err(fail);
    }
    let conns = ReadOnlyConnections::open(&env.db).map_err(fail)?;
    let prices = readonly::prices(env);
    let remote = RemoteServerPaths::in_dir(&env.app_data);
    let outcome = push::run(
        &PushEnv {
            conns: &conns,
            home: &env.home,
            prices: &prices,
            remote: &remote,
            history: &history,
            now: env.now,
        },
        &PushRunInput {
            range,
            only: Vec::new(),
            include_usage: true,
            force: false,
            exclude_project_prefixes: Vec::new(),
        },
        &|_| {},
    )
    .map_err(fail)?;
    format::write_pretty(io, &outcome).map_err(fail)
}

fn checked(raw: &[String]) -> Result<Args, CommandError> {
    let args = args::parse(raw).map_err(usage_error)?;
    args::reject_unknown(&args, &["help", "from", "to", "source"]).map_err(usage_error)?;
    args::reject_rest(&args).map_err(usage_error)?;
    Ok(args)
}

fn push_range(args: &Args) -> Result<PushRange, String> {
    Ok(PushRange {
        from: args::one(args, "from")?.map(str::to_string),
        to: args::one(args, "to")?.map(str::to_string),
        sources: args::many(args, "source").to_vec(),
    })
}

fn empty_preview() -> PushPreviewDto {
    PushPreviewDto {
        sessions: 0,
        events: 0,
        unchanged_sessions: 0,
        usage_records: 0,
        usage_already_pushed: 0,
        usage_skipped_invalid_time: 0,
        estimated_bytes: 0,
        redactions: 0,
        skipped: Vec::new(),
        notice: push::ADMIN_NOTICE.to_string(),
    }
}

fn empty_outcome() -> push::PushOutcome {
    push::PushOutcome {
        sessions_succeeded: 0,
        sessions_unchanged: 0,
        failed: Vec::new(),
        skipped: Vec::new(),
        usage_inserted: 0,
        usage_duplicates: 0,
        usage_unchanged: 0,
        usage_skipped_invalid_time: 0,
        usage_error: None,
        login_required: false,
    }
}
