use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};

pub(super) struct Commit {
    pub(super) hash: String,
    pub(super) time: DateTime<Utc>,
    pub(super) additions: u64,
    pub(super) deletions: u64,
    pub(super) paths: HashSet<PathBuf>,
}

fn git(
    project: &Path,
    args: &[&str],
    input: Option<std::fs::File>,
    deadline: Instant,
) -> Result<Option<std::fs::File>, String> {
    if Instant::now() >= deadline {
        return Err("扫描 Git 提交历史超时，请缩小项目或时间筛选范围".into());
    }
    let mut output = tempfile::tempfile().map_err(|e| format!("无法读取 Git 历史输出：{e}"))?;
    let mut stderr = tempfile::tempfile().map_err(|e| format!("无法读取 Git 错误输出：{e}"))?;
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
        .env("LC_ALL", "C")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .args([
            "--no-optional-locks",
            "--no-pager",
            "-c",
            "protocol.allow=never",
        ])
        .args(args)
        .stdin(input.map_or_else(Stdio::null, Stdio::from))
        .stderr(stderr.try_clone().map_err(|e| e.to_string())?)
        .stdout(output.try_clone().map_err(|e| e.to_string())?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("无法启动 Git：{error}")),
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
        stderr.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let mut reason = String::new();
        stderr
            .take(8192)
            .read_to_string(&mut reason)
            .map_err(|e| e.to_string())?;
        if args.first() == Some(&"rev-parse") && reason.contains("not a git repository") {
            return Ok(None);
        }
        return Err("Git 无法读取此项目的提交历史".to_string());
    }
    output.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    Ok(Some(output))
}

pub(super) fn repository(project: &Path, deadline: Instant) -> Result<Option<PathBuf>, String> {
    if !project.is_absolute() || !project.is_dir() {
        return Ok(None);
    }
    let Some(mut output) = git(project, &["rev-parse", "--show-toplevel"], None, deadline)? else {
        return Ok(None);
    };
    let mut text = String::new();
    output
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    let root = PathBuf::from(text.trim_end_matches(['\r', '\n']));
    Ok(Some(dunce::canonicalize(&root).unwrap_or(root)))
}

fn log_selection(
    root: &Path,
    min: DateTime<Utc>,
    max: DateTime<Utc>,
    deadline: Instant,
) -> Result<Option<std::fs::File>, String> {
    // Git 的 --since 按提交者时间过滤。先筛作者时间，再对命中的提交读取 numstat。
    let Some(output) = git(
        root,
        &[
            "log",
            "--all",
            "--format=%H %at",
            "--no-color",
            "--no-decorate",
            "--no-notes",
            "--no-show-signature",
        ],
        None,
        deadline,
    )?
    else {
        return Ok(None);
    };
    let mut selection = tempfile::tempfile().map_err(|e| e.to_string())?;
    let mut selected = false;
    for line in BufReader::new(output).lines() {
        if Instant::now() >= deadline {
            return Err("扫描 Git 提交历史超时，请缩小项目或时间筛选范围".into());
        }
        let line = line.map_err(|e| e.to_string())?;
        let Some((hash, seconds)) = line.split_once(' ') else {
            continue;
        };
        let author_time = seconds
            .parse()
            .ok()
            .and_then(|time| DateTime::from_timestamp(time, 0));
        if author_time.is_some_and(|time| (min..=max).contains(&time)) {
            writeln!(selection, "{hash}").map_err(|e| e.to_string())?;
            selected = true;
        }
    }
    selection.rewind().map_err(|e| e.to_string())?;
    Ok(selected.then_some(selection))
}

pub(super) fn history(
    root: &Path,
    min: DateTime<Utc>,
    max: DateTime<Utc>,
    with_paths: bool,
    deadline: Instant,
) -> Result<Vec<Commit>, String> {
    let Some(selection) = log_selection(root, min, max, deadline)? else {
        return Ok(Vec::new());
    };
    let Some(output) = git(
        root,
        &[
            "log",
            "--no-walk=unsorted",
            "--stdin",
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
        Some(selection),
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
