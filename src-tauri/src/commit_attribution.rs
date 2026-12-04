//! 按需读取 Git 历史。输出只活在一条查询内。

mod git;

use git::{history, repository, Commit};
use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::Value;

use crate::domain::{
    AttributedCommit, AttributionGroup, AttributionSummary, AttributionTotals, ConversationEvent,
    ConversationEventKind, ConversationSessionRow,
};

const TIMEOUT: Duration = Duration::from_secs(20);

fn window(start: &str, end: &str) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let start = DateTime::parse_from_rfc3339(start).ok()?.to_utc();
    let end = DateTime::parse_from_rfc3339(end).ok()?.to_utc();
    if end < start {
        return None;
    }
    Some((start, end.checked_add_signed(TimeDelta::minutes(15))?))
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
    let project = dunce::canonicalize(project).unwrap_or_else(|_| project.to_path_buf());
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
            let project = if session.canonical_project.is_empty() {
                session.project.as_str()
            } else {
                session.canonical_project.as_str()
            };
            if !project.is_empty() {
                projects
                    .entry(project)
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
