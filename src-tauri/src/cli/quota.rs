use crate::domain::{OfficialQuotaDto, OfficialQuotaProvider, OfficialQuotaWindow};
use crate::official_quota::{self, STALE_AFTER_MINUTES};
use crate::store;

use super::args;
use super::format::{self, fmt_num};
use super::readonly::with_readonly;
use super::{fail, usage_error, CommandError, Env, Io};

const HELP: &str = "\
用法: mabiao quota [--provider <id>] [--compact]
  读取本机已缓存的官方额度，不联网，不打开密钥文件。
  --provider <id>  只输出该提供方，可重复。例如 claude
  --compact        每个窗口一行：提供方、窗口、已用百分比、重置时间
  要联网刷新请用 mabiao-quota --refresh。
";

const COMPAT_HELP: &str = "\
用法: mabiao-quota [--refresh]
  不带参数  读本机缓存的官方额度，不联网
  --refresh 先取一次再输出（冷却中的账号会被跳过）
";

pub enum CompatExit {
    Stdout(String),
    Stderr { code: i32, text: String },
}

pub fn quota_compat(raw: &[String], env: &Env) -> CompatExit {
    match compat_text(raw, env) {
        Ok(text) => CompatExit::Stdout(text),
        Err(CommandError::Usage(text)) => CompatExit::Stderr { code: 2, text },
        Err(CommandError::Failed(text)) => CompatExit::Stderr { code: 1, text },
    }
}

fn compat_text(raw: &[String], env: &Env) -> Result<String, CommandError> {
    if raw.iter().any(|arg| arg == "-h" || arg == "--help") {
        return Ok(COMPAT_HELP.to_string());
    }
    let refresh = raw.iter().any(|arg| arg == "--refresh");
    if let Some(unknown) = raw
        .iter()
        .find(|arg| !matches!(arg.as_str(), "--refresh" | "-h" | "--help"))
    {
        return Err(usage_error(format!(
            "未知参数：{unknown}（可用：--refresh）"
        )));
    }
    let app_data = &env.app_data;
    let db_path = &env.db;
    let quota_env = official_quota::QuotaEnv::live(official_quota::QuotaPaths::in_dir(app_data));
    let dto = official_quota::run_cli_in(db_path, &quota_env, refresh).map_err(fail)?;
    serde_json::to_string_pretty(&dto)
        .map(|text| format!("{text}\n"))
        .map_err(|error| fail(format!("序列化额度失败：{error}")))
}

pub(super) fn run(raw: &[String], io: &mut Io, env: &Env) -> Result<(), CommandError> {
    let args = args::parse(raw).map_err(usage_error)?;
    if args::has(&args, "help") {
        io.write_stdout_text(HELP);
        return Ok(());
    }
    args::reject_unknown(&args, &["help", "provider", "compact"]).map_err(usage_error)?;
    args::reject_rest(&args).map_err(usage_error)?;
    let providers = args::many(&args, "provider").to_vec();
    let compact = args::has(&args, "compact");
    let dto = cached(env, &providers).map_err(fail)?;
    if compact {
        let text = compact_lines(&dto);
        if !text.is_empty() {
            io.write_stdout_text(&text);
            io.write_stdout(b"\n");
        }
        return Ok(());
    }
    format::write_pretty(io, &dto).map_err(fail)
}

fn cached(env: &Env, providers: &[String]) -> Result<OfficialQuotaDto, String> {
    with_readonly(env, empty_quota, |conn| {
        let mut ids = provider_ids(conn)?;
        if !providers.is_empty() {
            ids.retain(|id| providers.iter().any(|want| want == id));
        }
        let mut rows = Vec::new();
        for id in ids {
            let Some(stored) = store::load_official_quota_row(conn, &id)? else {
                continue;
            };
            let name = OfficialQuotaProvider::parse(&id)
                .map(|provider| provider.display_name().to_string())
                .unwrap_or_else(|| id.clone());
            rows.push(official_quota::row_from_stored(&id, &name, stored, env.now));
        }
        Ok(OfficialQuotaDto {
            rows,
            ..empty_quota()
        })
    })
}

fn provider_ids(conn: &rusqlite::Connection) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare("SELECT provider FROM official_quota ORDER BY provider")
        .map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

pub(super) fn empty_quota() -> OfficialQuotaDto {
    OfficialQuotaDto {
        rows: Vec::new(),
        alerts_enabled: false,
        stale_after_minutes: STALE_AFTER_MINUTES,
        undetected: Vec::new(),
        hidden_providers: Vec::new(),
    }
}

fn compact_lines(dto: &OfficialQuotaDto) -> String {
    let mut lines = Vec::new();
    for row in &dto.rows {
        if row.windows.is_empty() {
            lines.push(format!("{}\t-\t-\t-", row.provider));
            continue;
        }
        for window in &row.windows {
            lines.push(compact_window(&row.provider, window));
        }
    }
    lines.join("\n")
}

fn compact_window(provider: &str, window: &OfficialQuotaWindow) -> String {
    let resets = window.resets_at.as_deref().unwrap_or("-");
    format!(
        "{provider}\t{}\t{}\t{resets}",
        window.kind,
        fmt_num(window.used_percent)
    )
}

pub(crate) fn cached_dto(env: &Env, providers: &[String]) -> Result<OfficialQuotaDto, String> {
    cached(env, providers)
}
