//! 按需读取 Git 历史。输出只活在一条查询内。

use std::collections::{BTreeMap, HashSet};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::Value;

use crate::domain::{
    AttributedCommit, AttributionGroup, AttributionSummary, AttributionTotals, ConversationEvent,
    ConversationEventKind, ConversationSessionRow,
};

const TIMEOUT: Duration = Duration::from_secs(20);

struct Commit {
    hash: String,
    time: DateTime<Utc>,
    additions: u64,
    deletions: u64,
    paths: HashSet<PathBuf>,
}

fn window(start: &str, end: &str) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let start = DateTime::parse_from_rfc3339(start).ok()?.to_utc();
    let end = DateTime::parse_from_rfc3339(end).ok()?.to_utc();
    if end < start {
        return None;
    }
    Some((start, end.checked_add_signed(TimeDelta::minutes(15))?))
}

fn git(project: &Path, args: &[&str], deadline: Instant) -> Result<Option<std::fs::File>, String> {
    if Instant::now() >= deadline {
        return Err("扫描 Git 提交历史超时，请缩小项目或时间筛选范围".into());
    }
    let mut output = tempfile::tempfile().map_err(|e| format!("无法读取 Git 历史输出：{e}"))?;
    let mut command = Command::new("git");
    command
        .current_dir(project)
        .env_remove("GIT_DIR")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env_remove("GIT_CONFIG_COUNT")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .args([
            "--no-optional-locks",
            "--no-pager",
            "-c",
            "protocol.allow=never",
        ])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(output.try_clone().map_err(|e| e.to_string())?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let Ok(mut child) = command.spawn() else {
        return Ok(None);
    };
    let outcome = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status.success()),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(15)),
            Ok(None) => break Err("扫描 Git 提交历史超时，请缩小项目或时间筛选范围".into()),
            Err(error) => break Err(format!("读取 Git 历史失败：{error}")),
        }
    };
    if outcome.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    if !outcome? {
        return Ok(None);
    }
    output.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    Ok(Some(output))
}

fn repository(project: &Path, deadline: Instant) -> Result<Option<PathBuf>, String> {
    if !project.is_absolute() || !project.is_dir() {
        return Ok(None);
    }
    let Some(mut output) = git(project, &["rev-parse", "--show-toplevel"], deadline)? else {
        return Ok(None);
    };
    let mut text = String::new();
    output
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    Ok(Some(PathBuf::from(text.trim_end_matches(['\r', '\n']))))
}

fn history(
    root: &Path,
    min: DateTime<Utc>,
    max: DateTime<Utc>,
    with_paths: bool,
    deadline: Instant,
) -> Result<Vec<Commit>, String> {
    // --since 按提交者时间过滤，归因使用作者时间，所以在读取后筛选。
    let Some(output) = git(
        root,
        &[
            "log",
            "--all",
            "HEAD",
            "--format=%x00%H%x00%at",
            "--numstat",
            "-z",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--find-renames",
            "--no-decorate",
            "--no-notes",
            "--no-show-signature",
            "--diff-merges=first-parent",
        ],
        deadline,
    )?
    else {
        return Ok(Vec::new());
    };
    let mut tokens = BufReader::new(output).split(0);
    let mut current: Option<Commit> = None;
    let mut commits = Vec::new();
    while let Some(token) = tokens.next() {
        if Instant::now() >= deadline {
            return Err("扫描 Git 提交历史超时，请缩小项目或时间筛选范围".into());
        }
        let token = token.map_err(|e| e.to_string())?;
        if token.is_empty() {
            if let Some(commit) = current.take() {
                commits.push(commit);
            }
            let Some(Ok(hash)) = tokens.next() else { break };
            let Some(Ok(timestamp)) = tokens.next() else {
                break;
            };
            let time = std::str::from_utf8(&timestamp)
                .ok()
                .and_then(|value| value.parse().ok())
                .and_then(|unix| DateTime::from_timestamp(unix, 0));
            current = time
                .filter(|time| *time >= min && *time <= max)
                .map(|time| Commit {
                    hash: String::from_utf8_lossy(&hash).into_owned(),
                    time,
                    additions: 0,
                    deletions: 0,
                    paths: HashSet::new(),
                });
        } else {
            let line = String::from_utf8_lossy(&token);
            let mut columns = line.trim_start_matches('\n').splitn(3, '\t');
            let (Some(additions), Some(deletions), Some(path)) =
                (columns.next(), columns.next(), columns.next())
            else {
                continue;
            };
            // numstat -z 的重命名记录先留空路径，再跟两个以 NUL 分隔的路径。
            let renamed = if path.is_empty() {
                let (Some(old), Some(new)) = (tokens.next(), tokens.next()) else {
                    return Err("Git 返回了不完整的重命名记录".into());
                };
                Some((
                    old.map_err(|e| e.to_string())?,
                    new.map_err(|e| e.to_string())?,
                ))
            } else {
                None
            };
            if let Some(commit) = &mut current {
                commit.additions += additions.parse::<u64>().unwrap_or(0);
                commit.deletions += deletions.parse::<u64>().unwrap_or(0);
                if with_paths {
                    match renamed {
                        Some((old, new)) => {
                            commit
                                .paths
                                .insert(PathBuf::from(String::from_utf8_lossy(&old).as_ref()));
                            commit
                                .paths
                                .insert(PathBuf::from(String::from_utf8_lossy(&new).as_ref()));
                        }
                        None => {
                            commit.paths.insert(PathBuf::from(path));
                        }
                    }
                }
            }
        }
    }
    if let Some(commit) = current {
        commits.push(commit);
    }
    commits.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| a.hash.cmp(&b.hash)));
    Ok(commits)
}

const EDIT_TOOLS: &[&str] = &[
    "write",
    "edit",
    "multiedit",
    "writefile",
    "editfile",
    "createfile",
    "write_to_file",
    "write_file",
    "edit_file",
    "create_file",
    "delete_file",
    "replace",
    "replace_in_file",
    "replace_string_in_file",
    "multi_replace_string_in_file",
    "str_replace",
    "str_replace_editor",
    "apply_diff",
    "apply_patch",
    "notebookedit",
];

fn collect_paths(value: &Value, output: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (key, value) in fields {
                if matches!(
                    key.as_str(),
                    "path"
                        | "file"
                        | "filepath"
                        | "file_path"
                        | "filePath"
                        | "target_file"
                        | "absolutePath"
                        | "notebook_path"
                ) {
                    if let Some(path) = value.as_str() {
                        output.push(path.to_string());
                    }
                }
                if matches!(
                    key.as_str(),
                    "arguments"
                        | "input"
                        | "parameters"
                        | "params"
                        | "edits"
                        | "patch"
                        | "patchText"
                        | "patch_text"
                        | "function"
                ) {
                    collect_paths(value, output);
                }
            }
        }
        Value::Array(values) => values.iter().for_each(|value| collect_paths(value, output)),
        Value::String(text) => {
            if let Ok(object @ (Value::Object(_) | Value::Array(_))) = serde_json::from_str(text) {
                collect_paths(&object, output);
            } else {
                for line in text.lines() {
                    for prefix in [
                        "*** Add File: ",
                        "*** Update File: ",
                        "*** Delete File: ",
                        "*** Move to: ",
                    ] {
                        if let Some(path) = line.strip_prefix(prefix) {
                            output.push(path.to_string());
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

fn relative_path(path: &str, project: &Path, root: &Path) -> Option<PathBuf> {
    let mut normalized = PathBuf::new();
    for component in project.join(path).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            _ => normalized.push(component),
        }
    }
    normalized.strip_prefix(root).ok().map(Path::to_path_buf)
}

pub(crate) fn for_session(
    session: &ConversationSessionRow,
    load_edits: impl FnOnce() -> Result<Vec<ConversationEvent>, String>,
) -> Result<Vec<AttributedCommit>, String> {
    let Some((start, end)) = window(&session.started_at, &session.ended_at) else {
        return Ok(Vec::new());
    };
    let deadline = Instant::now() + TIMEOUT;
    let project = Path::new(&session.project);
    let Some(root) = repository(project, deadline)? else {
        return Ok(Vec::new());
    };
    let commits = history(&root, start, end, true, deadline)?;
    if commits.is_empty() {
        return Ok(Vec::new());
    }
    let events = load_edits()?;
    let project = project
        .canonicalize()
        .unwrap_or_else(|_| project.to_path_buf());
    let mut paths = Vec::new();
    for event in events
        .iter()
        .filter(|event| event.kind == ConversationEventKind::ToolCall)
    {
        if event
            .name
            .as_ref()
            .is_some_and(|name| EDIT_TOOLS.contains(&name.to_ascii_lowercase().as_str()))
        {
            collect_paths(&event.details, &mut paths);
            if let Some(text) = &event.text {
                collect_paths(&Value::String(text.clone()), &mut paths);
            }
        }
    }
    let paths = paths
        .into_iter()
        .filter_map(|path| relative_path(&path, &project, &root))
        .collect::<HashSet<_>>();
    Ok(commits
        .into_iter()
        .map(|commit| AttributedCommit {
            path_overlap: !commit.paths.is_disjoint(&paths),
            hash: commit.hash,
            authored_at: commit.time.to_rfc3339(),
            additions: commit.additions,
            deletions: commit.deletions,
        })
        .collect())
}

type Windows<'a> = Vec<(&'a str, DateTime<Utc>, DateTime<Utc>)>;

pub(crate) fn summarize(sessions: &[ConversationSessionRow]) -> Result<AttributionSummary, String> {
    let mut projects = BTreeMap::<&str, Windows<'_>>::new();
    for session in sessions {
        if let Some((start, end)) = window(&session.started_at, &session.ended_at) {
            if !session.project.is_empty() {
                projects
                    .entry(&session.project)
                    .or_default()
                    .push((&session.source, start, end));
            }
        }
    }

    let deadline = Instant::now() + TIMEOUT;
    let mut repositories = BTreeMap::<PathBuf, Vec<(&str, Windows<'_>)>>::new();
    for (project, windows) in projects {
        if let Some(root) = repository(Path::new(project), deadline)? {
            repositories
                .entry(root)
                .or_default()
                .push((project, windows));
        }
    }
    let mut total = Accumulator::default();
    let mut by_project = BTreeMap::<&str, Accumulator>::new();
    let mut by_source = BTreeMap::<&str, Accumulator>::new();
    for (root, projects) in repositories {
        let windows = || projects.iter().flat_map(|(_, windows)| windows.iter());
        let min = windows().map(|(_, start, _)| *start).min().unwrap();
        let max = windows().map(|(_, _, end)| *end).max().unwrap();
        for commit in history(&root, min, max, false, deadline)? {
            for (project, windows) in &projects {
                for (source, _, _) in windows
                    .iter()
                    .filter(|(_, start, end)| (*start..=*end).contains(&commit.time))
                {
                    total.record(&commit);
                    by_project.entry(project).or_default().record(&commit);
                    by_source.entry(source).or_default().record(&commit);
                }
            }
        }
    }
    Ok(AttributionSummary {
        total: total.totals,
        by_project: groups(by_project),
        by_source: groups(by_source),
    })
}

#[derive(Default)]
struct Accumulator {
    hashes: HashSet<String>,
    totals: AttributionTotals,
}

impl Accumulator {
    fn record(&mut self, commit: &Commit) {
        if self.hashes.insert(commit.hash.clone()) {
            self.totals.commits += 1;
            self.totals.additions += commit.additions;
            self.totals.deletions += commit.deletions;
        }
    }
}

fn groups(map: BTreeMap<&str, Accumulator>) -> Vec<AttributionGroup> {
    map.into_iter()
        .map(|(name, value)| AttributionGroup {
            name: name.to_string(),
            totals: value.totals,
        })
        .collect()
}
