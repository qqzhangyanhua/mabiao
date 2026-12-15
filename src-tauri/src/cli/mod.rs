mod args;
mod console;
mod export_cmd;
mod format;
mod mcp;
mod mcp_self;
mod mcp_window;
mod push_cmd;
mod quota;
mod readonly;
mod search;
mod stats;

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

use chrono::{DateTime, Utc};

pub use quota::{quota_compat, CompatExit};

use crate::backup;
use crate::paths;

const ROOT_HELP: &str = "\
用法: mabiao [子命令]

无参数时启动图形界面。
mabiao --open main|today|conversation  仍启动图形界面，并打开对应页面。

子命令:
  statusline  接收 Claude Code statusline JSON
  quota       读本机官方额度缓存
  stats       区间用量、缓存省钱、耗时与会话体检
  search      检索对话目录元数据
  export      导出日报或单场会话
  push        预览或执行远程推送
  mcp         本机 stdio MCP

mabiao <子命令> --help  查看该子命令的参数
";

const STATUSLINE_HELP: &str = "\
用法: mabiao statusline
  从标准输入读取 Claude Code statusline JSON，并写入本机捕获文件。
";

pub enum Outcome {
    LaunchGui,
    Exit(i32),
}

enum CommandError {
    Usage(String),
    Failed(String),
}

fn usage_error(text: impl Into<String>) -> CommandError {
    CommandError::Usage(text.into())
}

fn fail(text: impl Into<String>) -> CommandError {
    CommandError::Failed(text.into())
}

pub struct Env {
    pub db: PathBuf,
    pub home: PathBuf,
    pub app_data: PathBuf,
    pub now: DateTime<Utc>,
    pub caller_env: BTreeMap<String, String>,
}

impl Env {
    pub fn live() -> Self {
        let app_data = paths::app_data_dir();
        Self {
            db: app_data.join(backup::DB_NAME),
            home: dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")),
            app_data,
            now: Utc::now(),
            caller_env: mcp_self::read_live_caller_env(),
        }
    }
}

pub struct Io {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    stdin: Vec<u8>,
    capture: bool,
    failed: bool,
}

impl Io {
    pub fn capture() -> Self {
        Self {
            stdout: Vec::new(),
            stderr: Vec::new(),
            stdin: Vec::new(),
            capture: true,
            failed: false,
        }
    }

    pub fn capture_with_stdin(stdin: &str) -> Self {
        let mut io = Self::capture();
        io.stdin = stdin.as_bytes().to_vec();
        io
    }

    pub fn stdio() -> Self {
        Self {
            stdout: Vec::new(),
            stderr: Vec::new(),
            stdin: Vec::new(),
            capture: false,
            failed: false,
        }
    }

    pub fn is_capture(&self) -> bool {
        self.capture
    }

    pub fn take_stdin(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.stdin)
    }

    pub fn stdout_str(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    pub fn stderr_str(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }

    pub fn write_stdout(&mut self, bytes: &[u8]) {
        if self.capture {
            self.stdout.extend_from_slice(bytes);
            return;
        }
        let mut out = std::io::stdout().lock();
        if out.write_all(bytes).and_then(|()| out.flush()).is_err() {
            self.failed = true;
        }
    }

    pub fn write_stdout_text(&mut self, text: &str) {
        self.write_stdout(text.as_bytes());
    }

    fn write_stderr_line(&mut self, text: &str) {
        let mut bytes = text.as_bytes().to_vec();
        if !text.ends_with('\n') {
            bytes.push(b'\n');
        }
        if self.capture {
            self.stderr.extend_from_slice(&bytes);
            return;
        }
        let mut err = std::io::stderr().lock();
        if err.write_all(&bytes).and_then(|()| err.flush()).is_err() {
            self.failed = true;
        }
    }
}

fn exit_outcome(io: &Io, outcome: Outcome) -> Outcome {
    if io.failed {
        Outcome::Exit(1)
    } else {
        outcome
    }
}

pub fn dispatch(raw: Vec<String>, io: &mut Io, env: &Env) -> Outcome {
    if raw.is_empty() {
        return Outcome::LaunchGui;
    }
    if !io.capture {
        console::attach_for_cli();
    }
    if raw.len() == 1 && matches!(raw[0].as_str(), "-h" | "--help") {
        io.write_stdout_text(ROOT_HELP);
        return exit_outcome(io, Outcome::Exit(0));
    }
    if raw.first().map(String::as_str) == Some("--open") {
        return match crate::shell::parse_gui_open(&raw) {
            Ok(_) => Outcome::LaunchGui,
            Err(text) => {
                io.write_stderr_line(&text);
                Outcome::Exit(2)
            }
        };
    }
    let command = raw[0].as_str();
    let rest = &raw[1..];
    let result = match command {
        "statusline" => statusline(rest, io),
        "quota" => quota::run(rest, io, env),
        "stats" => stats::run(rest, io, env),
        "search" => search::run(rest, io, env),
        "export" => export_cmd::run(rest, io, env),
        "push" => push_cmd::run(rest, io, env),
        "mcp" => mcp::run(rest, io, env),
        other if other.starts_with('-') => Err(usage_error(format!("未知参数：{other}"))),
        other => Err(usage_error(format!("未知子命令：{other}"))),
    };
    let outcome = match result {
        Ok(()) => Outcome::Exit(0),
        Err(CommandError::Usage(text)) => {
            io.write_stderr_line(&text);
            Outcome::Exit(2)
        }
        Err(CommandError::Failed(text)) => {
            io.write_stderr_line(&text);
            Outcome::Exit(1)
        }
    };
    exit_outcome(io, outcome)
}

fn statusline(raw: &[String], io: &mut Io) -> Result<(), CommandError> {
    let args = args::parse(raw).map_err(usage_error)?;
    if args::has(&args, "help") {
        io.write_stdout_text(STATUSLINE_HELP);
        return Ok(());
    }
    args::reject_unknown(&args, &["help"]).map_err(usage_error)?;
    args::reject_rest(&args).map_err(usage_error)?;
    crate::official_quota::claude::run_statusline().map_err(fail)
}

#[cfg(test)]
mod source_guard {
    use std::fs;

    #[test]
    fn cli_sources_do_not_open_a_local_listener() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cli");
        let needles = [
            ["Tcp", "Listener"].concat(),
            ["Udp", "Socket"].concat(),
            ["43", "18"].concat(),
        ];
        for entry in fs::read_dir(&root).unwrap() {
            let path = entry.unwrap().path();
            let text = fs::read_to_string(&path).unwrap();
            for banned in &needles {
                assert!(!text.contains(banned), "{} 包含 {banned}", path.display());
            }
        }
    }
}
