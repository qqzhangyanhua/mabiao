use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(test)]
use std::collections::VecDeque;
#[cfg(test)]
use std::sync::atomic::AtomicUsize;
#[cfg(test)]
use std::sync::Mutex;

use crate::domain::{DetectedEngine, EngineCommand, EngineProfile, WORK_NOTES_ENGINE_DIR};

use super::job::CANCELLED_MESSAGE;
use super::narrative_schemas;

const TIMEOUT: Duration = Duration::from_secs(180);
const VERSION_TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(200);
const WORK_DIR_NAME: &str = WORK_NOTES_ENGINE_DIR;
const GROK_DISALLOWED_TOOLS: &str = "read_file,search_replace,grep,list_dir,run_terminal_command,run_terminal_cmd,web_search,web_fetch,todo_write,spawn_subagent,memory_search,Agent";

struct EngineSpec {
    id: &'static str,
    program: &'static str,
    writes_session_dir: bool,
    concurrency: u32,
    secs_per_call: u32,
    model: &'static str,
    provider: &'static str,
    build: fn(&Path, SchemaKind, String, Option<&str>) -> Result<EngineCommand, String>,
}

impl EngineSpec {
    fn profile(&self) -> EngineProfile {
        EngineProfile {
            id: self.id.to_string(),
            program: self.program.to_string(),
            writes_session_dir: self.writes_session_dir,
            concurrency: self.concurrency,
            secs_per_call: self.secs_per_call,
            model: self.model.to_string(),
            provider: self.provider.to_string(),
        }
    }

    fn detected(&self, installed: bool, version: Option<String>) -> DetectedEngine {
        let profile = self.profile();
        DetectedEngine {
            id: profile.id,
            program: profile.program,
            writes_session_dir: profile.writes_session_dir,
            installed,
            version,
        }
    }
}

const ENGINES: &[EngineSpec] = &[
    EngineSpec {
        id: "codex",
        program: "codex",
        writes_session_dir: false,
        concurrency: 3,
        secs_per_call: 20,
        model: "gpt-5.1-codex",
        provider: "official",
        build: codex_command,
    },
    EngineSpec {
        id: "claude",
        program: "claude",
        writes_session_dir: false,
        concurrency: 3,
        secs_per_call: 20,
        model: "claude-sonnet-4-5",
        provider: "official",
        build: claude_command,
    },
    EngineSpec {
        id: "grok",
        program: "grok",
        writes_session_dir: true,
        concurrency: 3,
        secs_per_call: 20,
        model: "grok-4",
        provider: "official",
        build: grok_command,
    },
    EngineSpec {
        id: "cursor-agent",
        program: "cursor-agent",
        writes_session_dir: true,
        concurrency: 3,
        secs_per_call: 20,
        model: "",
        provider: "official",
        build: cursor_agent_command,
    },
    EngineSpec {
        id: "gemini",
        program: "gemini",
        writes_session_dir: true,
        concurrency: 3,
        secs_per_call: 20,
        model: "gemini-2.5-pro",
        provider: "official",
        build: gemini_command,
    },
    EngineSpec {
        id: "opencode",
        program: "opencode",
        writes_session_dir: true,
        concurrency: 3,
        secs_per_call: 20,
        model: "",
        provider: "official",
        build: opencode_command,
    },
    EngineSpec {
        id: "qwen",
        program: "qwen",
        writes_session_dir: false,
        concurrency: 3,
        secs_per_call: 20,
        model: "qwen3-coder",
        provider: "official",
        build: qwen_command,
    },
];

pub fn writes_session_dir(engine_id: &str) -> bool {
    spec(engine_id)
        .map(|item| item.writes_session_dir)
        .unwrap_or(false)
}

fn spec(engine_id: &str) -> Result<&'static EngineSpec, String> {
    ENGINES
        .iter()
        .find(|item| item.id == engine_id)
        .ok_or_else(|| format!("未知的纪要引擎：{engine_id}"))
}

pub fn require(engine_id: &str) -> Result<(), String> {
    spec(engine_id).map(|_| ())
}

pub fn profile(engine_id: &str) -> Result<EngineProfile, String> {
    spec(engine_id).map(EngineSpec::profile)
}

pub fn codex_profile() -> EngineProfile {
    profile("codex").expect("codex 是内置引擎")
}

pub fn command(
    engine_id: &str,
    work_dir: &Path,
    schema: SchemaKind,
    stdin: String,
    model: Option<&str>,
) -> Result<EngineCommand, String> {
    let spec = spec(engine_id)?;
    (spec.build)(work_dir, schema, stdin, model)
}

pub fn detect_engines() -> Vec<DetectedEngine> {
    detect_with(which_named, read_version)
}

pub fn detect_with(
    which: impl Fn(&str) -> Option<PathBuf>,
    version: impl Fn(&Path) -> Result<String, String>,
) -> Vec<DetectedEngine> {
    ENGINES
        .iter()
        .map(|item| match which(item.program) {
            Some(path) => item.detected(true, version(&path).ok().map(|raw| first_line(&raw))),
            None => item.detected(false, None),
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    Cancelled,
    Failed(String),
}

impl EngineError {
    pub fn message(self) -> String {
        match self {
            EngineError::Cancelled => CANCELLED_MESSAGE.to_string(),
            EngineError::Failed(error) => error,
        }
    }
}

pub trait EngineRunner: Sync {
    fn run(&self, command: &EngineCommand, cancel: &AtomicBool) -> Result<String, EngineError>;
}

pub struct ProcessRunner;

impl EngineRunner for ProcessRunner {
    fn run(&self, command: &EngineCommand, cancel: &AtomicBool) -> Result<String, EngineError> {
        spawn(command, cancel)
    }
}

#[cfg(test)]
pub struct ScriptedRunner {
    maps: Mutex<VecDeque<Result<String, String>>>,
    reduce: Mutex<VecDeque<Result<String, String>>>,
    recorded: Mutex<Vec<EngineCommand>>,
    fail_contains: Option<String>,
    fail_error: String,
    delay: Duration,
    in_flight: AtomicUsize,
    max_in_flight: AtomicUsize,
    cancel_after_maps: Option<usize>,
}

#[cfg(test)]
impl ScriptedRunner {
    pub fn queued(
        maps: impl IntoIterator<Item = Result<String, String>>,
        reduce: impl IntoIterator<Item = Result<String, String>>,
    ) -> Self {
        Self {
            maps: Mutex::new(maps.into_iter().collect()),
            reduce: Mutex::new(reduce.into_iter().collect()),
            recorded: Mutex::new(Vec::new()),
            fail_contains: None,
            fail_error: String::new(),
            delay: Duration::ZERO,
            in_flight: AtomicUsize::new(0),
            max_in_flight: AtomicUsize::new(0),
            cancel_after_maps: None,
        }
    }

    pub fn succeeding(
        maps: impl IntoIterator<Item = impl Into<String>>,
        reduce: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self::queued(
            maps.into_iter().map(|item| Ok(item.into())),
            reduce.into_iter().map(|item| Ok(item.into())),
        )
    }

    pub fn fail_when(mut self, needle: impl Into<String>, error: impl Into<String>) -> Self {
        self.fail_contains = Some(needle.into());
        self.fail_error = error.into();
        self
    }

    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    pub fn cancel_after_maps(mut self, n: usize) -> Self {
        self.cancel_after_maps = Some(n);
        self
    }

    pub fn recorded(&self) -> Vec<EngineCommand> {
        self.recorded.lock().expect("scripted runner").clone()
    }

    pub fn max_in_flight(&self) -> usize {
        self.max_in_flight.load(Ordering::SeqCst)
    }

    fn is_reduce(command: &EngineCommand) -> bool {
        command
            .args
            .iter()
            .any(|arg| arg.ends_with("reduce.schema.json"))
            || command.stdin.contains("下面是一段时间内各会话的一句话摘要")
            || command.stdin.contains("Below are one-sentence summaries")
            || command.args.iter().any(|arg| {
                arg.contains("下面是一段时间内各会话的一句话摘要")
                    || arg.contains("Below are one-sentence summaries")
            })
    }
}

#[cfg(test)]
impl EngineRunner for ScriptedRunner {
    fn run(&self, command: &EngineCommand, cancel: &AtomicBool) -> Result<String, EngineError> {
        if cancel.load(Ordering::SeqCst) {
            return Err(EngineError::Cancelled);
        }
        let current = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_in_flight.fetch_max(current, Ordering::SeqCst);
        if !self.delay.is_zero() {
            thread::sleep(self.delay);
        }
        let recorded_len = {
            let mut recorded = self.recorded.lock().expect("scripted runner");
            recorded.push(command.clone());
            recorded.len()
        };
        if let Some(after) = self.cancel_after_maps {
            if !Self::is_reduce(command) && recorded_len == after {
                cancel.store(true, Ordering::SeqCst);
            }
        }
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
        if let Some(after) = self.cancel_after_maps {
            if !Self::is_reduce(command) && recorded_len > after && cancel.load(Ordering::SeqCst) {
                return Err(EngineError::Cancelled);
            }
        }
        if let Some(needle) = &self.fail_contains {
            let haystack = format!("{}{}", command.stdin, command.args.join(" "));
            if haystack.contains(needle) {
                return Err(EngineError::Failed(self.fail_error.clone()));
            }
        }
        let next = if Self::is_reduce(command) {
            self.reduce.lock().expect("scripted runner").pop_front()
        } else {
            self.maps.lock().expect("scripted runner").pop_front()
        };
        match next {
            Some(Ok(stdout)) => Ok(stdout),
            Some(Err(error)) => Err(EngineError::Failed(error)),
            None => Err(EngineError::Failed("没有预置的引擎输出".to_string())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaKind {
    Map,
    Reduce,
    ReportNarrativeThemes,
    ReportNarrativeHighlights,
    ReportNarrativePersona,
}

pub fn ensure_work_dir(app_data_dir: &Path) -> Result<PathBuf, String> {
    let dir = app_data_dir.join(WORK_DIR_NAME);
    fs::create_dir_all(&dir).map_err(|error| format!("无法创建纪要工作目录：{error}"))?;
    Ok(dir)
}

pub fn write_schemas(work_dir: &Path) -> Result<(), String> {
    fs::write(work_dir.join("map.schema.json"), MAP_SCHEMA)
        .map_err(|error| format!("无法写入 map schema：{error}"))?;
    fs::write(work_dir.join("reduce.schema.json"), REDUCE_SCHEMA)
        .map_err(|error| format!("无法写入 reduce schema：{error}"))?;
    Ok(())
}

pub fn write_narrative_schemas(work_dir: &Path) -> Result<(), String> {
    for (file, content) in [
        (
            narrative_schemas::THEMES_SCHEMA_FILE,
            narrative_schemas::THEMES_SCHEMA,
        ),
        (
            narrative_schemas::HIGHLIGHTS_SCHEMA_FILE,
            narrative_schemas::HIGHLIGHTS_SCHEMA,
        ),
        (
            narrative_schemas::PERSONA_SCHEMA_FILE,
            narrative_schemas::PERSONA_SCHEMA,
        ),
    ] {
        fs::write(work_dir.join(file), content)
            .map_err(|error| format!("无法写入报告叙事 schema ({file})：{error}"))?;
    }
    Ok(())
}

pub fn claude_command(
    work_dir: &Path,
    schema: SchemaKind,
    stdin: String,
    model: Option<&str>,
) -> Result<EngineCommand, String> {
    let mut args = vec![
        "-p".to_string(),
        "--no-session-persistence".to_string(),
        "--tools".to_string(),
        String::new(),
        "--json-schema".to_string(),
        schema_json(schema).to_string(),
    ];
    push_model(&mut args, model);
    Ok(EngineCommand {
        program: "claude".to_string(),
        args,
        stdin,
        cwd: work_dir.to_path_buf(),
        session_id: None,
    })
}

pub fn grok_command(
    work_dir: &Path,
    schema: SchemaKind,
    stdin: String,
    model: Option<&str>,
) -> Result<EngineCommand, String> {
    let session_id = new_session_uuid();
    let mut args = vec![
        "-p".to_string(),
        stdin,
        "--json-schema".to_string(),
        schema_json(schema).to_string(),
        "--disallowed-tools".to_string(),
        GROK_DISALLOWED_TOOLS.to_string(),
        "-s".to_string(),
        session_id.clone(),
    ];
    push_model(&mut args, model);
    Ok(EngineCommand {
        program: "grok".to_string(),
        args,
        stdin: String::new(),
        cwd: work_dir.to_path_buf(),
        session_id: Some(session_id),
    })
}

pub fn cursor_agent_command(
    work_dir: &Path,
    _schema: SchemaKind,
    stdin: String,
    model: Option<&str>,
) -> Result<EngineCommand, String> {
    let mut args = vec![
        "-p".to_string(),
        "--mode".to_string(),
        "ask".to_string(),
        "--trust".to_string(),
    ];
    push_model(&mut args, model);
    args.push(stdin);
    Ok(EngineCommand {
        program: "cursor-agent".to_string(),
        args,
        stdin: String::new(),
        cwd: work_dir.to_path_buf(),
        session_id: None,
    })
}

/// Gemini CLI 没有不落盘开关，也没有 JSON Schema。`--approval-mode plan` 是只读，
/// 会话仍会写进 `~/.gemini/tmp`，靠专用工作目录识别。
pub fn gemini_command(
    work_dir: &Path,
    _schema: SchemaKind,
    stdin: String,
    model: Option<&str>,
) -> Result<EngineCommand, String> {
    let mut args = vec![
        "--skip-trust".to_string(),
        "--approval-mode".to_string(),
        "plan".to_string(),
    ];
    push_model(&mut args, model);
    args.push("-p".to_string());
    args.push(stdin);
    Ok(EngineCommand {
        program: "gemini".to_string(),
        args,
        stdin: String::new(),
        cwd: work_dir.to_path_buf(),
        session_id: None,
    })
}

/// OpenCode `run` 会把会话写进自己的库，项目键是工作目录。`plan` 代理不改文件，
/// 非交互时未显式放行的工具会被拒绝。没有 JSON Schema，输出是事件流。
pub fn opencode_command(
    work_dir: &Path,
    _schema: SchemaKind,
    stdin: String,
    model: Option<&str>,
) -> Result<EngineCommand, String> {
    let dir = work_dir
        .to_str()
        .ok_or_else(|| "纪要工作目录路径不是合法 UTF-8".to_string())?
        .to_string();
    let mut args = vec![
        "run".to_string(),
        "--format".to_string(),
        "json".to_string(),
        "--agent".to_string(),
        "plan".to_string(),
        "--dir".to_string(),
        dir,
    ];
    push_model(&mut args, model);
    args.push(stdin);
    Ok(EngineCommand {
        program: "opencode".to_string(),
        args,
        stdin: String::new(),
        cwd: work_dir.to_path_buf(),
        session_id: None,
    })
}

/// Qwen Code 1.x：`-p` 是打印模式，空 `--tools` 禁用全部工具，`--no-session-persistence`
/// 不写会话目录，所以不必登记落盘身份。`--json-schema` 约束结构。
pub fn qwen_command(
    work_dir: &Path,
    schema: SchemaKind,
    stdin: String,
    model: Option<&str>,
) -> Result<EngineCommand, String> {
    let mut args = vec![
        "-p".to_string(),
        "--tools".to_string(),
        String::new(),
        "--no-session-persistence".to_string(),
        "--json-schema".to_string(),
        schema_json(schema).to_string(),
    ];
    push_model(&mut args, model);
    args.push("--".to_string());
    args.push(stdin);
    Ok(EngineCommand {
        program: "qwen".to_string(),
        args,
        stdin: String::new(),
        cwd: work_dir.to_path_buf(),
        session_id: None,
    })
}

pub fn codex_command(
    work_dir: &Path,
    schema: SchemaKind,
    stdin: String,
    model: Option<&str>,
) -> Result<EngineCommand, String> {
    let schema_name = match schema {
        SchemaKind::Map => "map.schema.json",
        SchemaKind::Reduce => "reduce.schema.json",
        SchemaKind::ReportNarrativeThemes => narrative_schemas::THEMES_SCHEMA_FILE,
        SchemaKind::ReportNarrativeHighlights => narrative_schemas::HIGHLIGHTS_SCHEMA_FILE,
        SchemaKind::ReportNarrativePersona => narrative_schemas::PERSONA_SCHEMA_FILE,
    };
    let schema_path = work_dir.join(schema_name);
    let schema_arg = schema_path
        .to_str()
        .ok_or_else(|| "纪要工作目录路径不是合法 UTF-8".to_string())?
        .to_string();
    let mut args = vec![
        "-a".to_string(),
        "never".to_string(),
        "exec".to_string(),
        "--json".to_string(),
        "--ephemeral".to_string(),
        "-s".to_string(),
        "read-only".to_string(),
        "--skip-git-repo-check".to_string(),
        "--color".to_string(),
        "never".to_string(),
        "--output-schema".to_string(),
        schema_arg,
    ];
    push_model(&mut args, model);
    args.push("-".to_string());
    Ok(EngineCommand {
        program: "codex".to_string(),
        args,
        stdin,
        cwd: work_dir.to_path_buf(),
        session_id: None,
    })
}

fn schema_json(schema: SchemaKind) -> &'static str {
    match schema {
        SchemaKind::Map => MAP_SCHEMA,
        SchemaKind::Reduce => REDUCE_SCHEMA,
        SchemaKind::ReportNarrativeThemes => narrative_schemas::THEMES_SCHEMA,
        SchemaKind::ReportNarrativeHighlights => narrative_schemas::HIGHLIGHTS_SCHEMA,
        SchemaKind::ReportNarrativePersona => narrative_schemas::PERSONA_SCHEMA,
    }
}

fn new_session_uuid() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&nanos.to_be_bytes());
    bytes[8..].copy_from_slice(&n.to_be_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

fn push_model(args: &mut Vec<String>, model: Option<&str>) {
    let Some(model) = model.map(str::trim).filter(|value| !value.is_empty()) else {
        return;
    };
    args.push("--model".to_string());
    args.push(model.to_string());
}

fn which_named(name: &str) -> Option<PathBuf> {
    which_in_dirs(name, &bin_search_dirs())
}

/// Dock / Finder 打开的 GUI 进程往往只有 `/usr/bin:/bin`，找不到 Homebrew、pnpm、`~/.local/bin`。
pub fn extra_bin_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = dirs::home_dir() {
        for rel in [
            ".local/bin",
            ".cargo/bin",
            ".claude/bin",
            ".grok/bin",
            ".npm-global/bin",
            ".bun/bin",
            ".deno/bin",
            ".volta/bin",
            ".local/share/pnpm",
            "bin",
            "Library/pnpm",
            "AppData/Local/pnpm",
            "AppData/Roaming/npm",
        ] {
            dirs.push(home.join(rel));
        }
        dirs.extend(version_manager_bin_dirs(&home));
    }
    if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
    }
    if cfg!(target_os = "linux") {
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/home/linuxbrew/.linuxbrew/bin"));
    }
    dirs
}

/// nvm、fnm、mise、asdf 的可执行文件不在 PATH 里时，设置页检测仍要能找到。
/// 只返回已经存在的目录。nvm / fnm 的版本目录是扫出来的，默认别名排在前面。
pub fn version_manager_bin_dirs(home: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    push_nvm_bins(home, &mut dirs);
    push_fnm_bins(home, &mut dirs);
    for rel in [
        ".local/share/mise/shims",
        ".mise/shims",
        "Library/Application Support/mise/shims",
        "AppData/Local/mise/shims",
        "AppData/Roaming/mise/shims",
    ] {
        push_dir(&mut dirs, home.join(rel));
    }
    push_dir(&mut dirs, home.join(".asdf/shims"));
    // nvm-windows 的 node.exe 直接放在版本目录里，没有 bin/。
    push_sorted_child_bins(&mut dirs, &home.join("AppData/Roaming/nvm"), "");
    for rel in [
        "AppData/Roaming/fnm/aliases/default",
        "AppData/Local/fnm/aliases/default",
    ] {
        push_dir(&mut dirs, home.join(rel));
    }
    for root in [
        home.join("AppData/Roaming/fnm/node-versions"),
        home.join("AppData/Local/fnm/node-versions"),
    ] {
        push_sorted_child_bins(&mut dirs, &root, "installation");
    }
    dirs
}

fn push_nvm_bins(home: &Path, dirs: &mut Vec<PathBuf>) {
    let root = home.join(".nvm/versions/node");
    // 别名是本机可写文本。只接受单个目录名，避免绝对路径或 `..` 经 Path::join 换根。
    if let Some(name) = read_trimmed(&home.join(".nvm/alias/default")) {
        if !name.contains(['/', '\\', '\0']) && !name.contains("..") {
            push_dir(dirs, root.join(name).join("bin"));
        }
    }
    push_sorted_child_bins(dirs, &root, "bin");
}

fn push_fnm_bins(home: &Path, dirs: &mut Vec<PathBuf>) {
    for rel in [
        ".fnm/aliases/default/bin",
        ".local/share/fnm/aliases/default/bin",
        "Library/Application Support/fnm/aliases/default/bin",
    ] {
        push_dir(dirs, home.join(rel));
    }
    for root in [
        home.join(".fnm/node-versions"),
        home.join(".local/share/fnm/node-versions"),
        home.join("Library/Application Support/fnm/node-versions"),
    ] {
        push_sorted_child_bins(dirs, &root, "installation/bin");
    }
}

fn push_sorted_child_bins(dirs: &mut Vec<PathBuf>, root: &Path, rel: &str) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    children.sort();
    children.reverse();
    for child in children {
        let dir = if rel.is_empty() {
            child
        } else {
            child.join(rel)
        };
        push_dir(dirs, dir);
    }
}

fn push_dir(dirs: &mut Vec<PathBuf>, dir: PathBuf) {
    if dir.is_dir() && !dirs.contains(&dir) {
        dirs.push(dir);
    }
}

fn read_trimmed(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn merge_search_dirs(
    path_dirs: impl IntoIterator<Item = PathBuf>,
    extras: impl IntoIterator<Item = PathBuf>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for dir in path_dirs.into_iter().chain(extras) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

fn bin_search_dirs() -> Vec<PathBuf> {
    let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    merge_search_dirs(path_dirs, extra_bin_dirs())
}

fn path_osstring() -> Option<OsString> {
    std::env::join_paths(bin_search_dirs()).ok()
}

pub fn which_in_dirs(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let mut names = vec![name.to_string()];
    if cfg!(windows) && !name.ends_with(".exe") && !name.ends_with(".cmd") {
        names.push(format!("{name}.exe"));
        names.push(format!("{name}.cmd"));
    }
    for dir in dirs {
        for candidate in &names {
            let file = dir.join(candidate);
            if file.is_file() {
                return Some(file);
            }
        }
    }
    None
}

fn resolve_program(program: &str) -> PathBuf {
    let path = Path::new(program);
    if path.is_absolute() {
        return path.to_path_buf();
    }
    which_named(program).unwrap_or_else(|| path.to_path_buf())
}

fn read_version(program: &Path) -> Result<String, String> {
    let mut process = Command::new(program);
    process
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(path) = path_osstring() {
        process.env("PATH", path);
    }
    let mut child = process.spawn().map_err(|error| error.to_string())?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取 --version stdout".to_string())?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = String::new();
        let _ = stdout.read_to_string(&mut buf);
        let _ = tx.send(buf);
    });
    match rx.recv_timeout(VERSION_TIMEOUT) {
        Ok(buf) => {
            let _ = child.wait();
            if buf.trim().is_empty() {
                Err("空的版本输出".to_string())
            } else {
                Ok(buf)
            }
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            Err("版本探测超时".to_string())
        }
    }
}

fn first_line(raw: &str) -> String {
    raw.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or(raw.trim())
        .to_string()
}

fn spawn(command: &EngineCommand, cancel: &AtomicBool) -> Result<String, EngineError> {
    let mut process = Command::new(resolve_program(&command.program));
    process
        .args(&command.args)
        .current_dir(&command.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(path) = path_osstring() {
        process.env("PATH", path);
    }
    let mut child = process
        .spawn()
        .map_err(|error| EngineError::Failed(error.to_string()))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| EngineError::Failed("无法写入引擎 stdin".to_string()))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| EngineError::Failed("无法读取引擎 stdout".to_string()))?;
    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| EngineError::Failed("无法读取引擎 stderr".to_string()))?;

    stdin
        .write_all(command.stdin.as_bytes())
        .map_err(|error| EngineError::Failed(error.to_string()))?;
    drop(stdin);

    let (out_tx, out_rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = String::new();
        let _ = stdout.read_to_string(&mut buf);
        let _ = out_tx.send(buf);
    });
    let (err_tx, err_rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = String::new();
        let _ = stderr.read_to_string(&mut buf);
        let _ = err_tx.send(buf);
    });

    let started = std::time::Instant::now();
    let stdout = loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(EngineError::Cancelled);
        }
        if started.elapsed() >= TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(EngineError::Failed("引擎调用超时".to_string()));
        }
        match out_rx.recv_timeout(POLL) {
            Ok(value) => break value,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => {
                return Err(EngineError::Failed("引擎 stdout 已关闭".to_string()));
            }
        }
    };
    let stderr = err_rx
        .recv_timeout(Duration::from_secs(2))
        .unwrap_or_default();
    let status = child
        .wait()
        .map_err(|error| EngineError::Failed(error.to_string()))?;
    if status.success() {
        return Ok(stdout);
    }
    if !stderr.trim().is_empty() {
        return Err(EngineError::Failed(stderr));
    }
    if !stdout.trim().is_empty() {
        return Err(EngineError::Failed(stdout));
    }
    Err(EngineError::Failed(format!(
        "引擎退出码 {}",
        status.code().unwrap_or(-1)
    )))
}

const MAP_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "summary": { "type": "string" }
  },
  "required": ["summary"],
  "additionalProperties": false
}"#;

const REDUCE_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "headline": { "type": "string" },
    "entries": {
      "type": "array",
      "minItems": 3,
      "maxItems": 6,
      "items": {
        "type": "object",
        "properties": {
          "title": { "type": "string" },
          "detail": { "type": "string" },
          "project": { "type": "string" }
        },
        "required": ["title", "detail", "project"],
        "additionalProperties": false
      }
    },
    "closing": { "type": "string" }
  },
  "required": ["headline", "entries", "closing"],
  "additionalProperties": false
}"#;
