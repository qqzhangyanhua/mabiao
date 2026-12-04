use std::path::Path;
use std::process::Command;

use serde_json::json;

use crate::commit_attribution::{for_session, summarize};
use crate::domain::{ConversationEvent, ConversationSessionRow};

fn git(repo: &Path, args: &[&str], author_date: &str) {
    let output = Command::new("git")
        .current_dir(repo)
        .env("GIT_AUTHOR_DATE", author_date)
        .env("GIT_COMMITTER_DATE", "2026-11-01T12:00:00Z")
        .args([
            "-c",
            "user.name=Author",
            "-c",
            "user.email=author@example.com",
            "-c",
            "commit.gpgSign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn git_attribution_matches_author_time_and_edit_paths_then_deduplicates() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    let dates = [
        ("outside", "2026-10-31T11:59:59Z"),
        ("edited.txt", "2026-10-31T12:00:00Z"),
        ("other.txt", "2026-10-31T12:25:00Z"),
        ("after", "2026-10-31T12:25:01Z"),
    ];
    git(repo, &["init", "-q"], dates[0].1);
    for (path, date) in dates {
        std::fs::write(repo.join(path), "one\ntwo\n").unwrap();
        git(repo, &["add", "--", path], date);
        git(repo, &["commit", "-qm", path], date);
    }
    let index = std::fs::read(repo.join(".git/index")).unwrap();

    let session = ConversationSessionRow {
        source: "codex".into(),
        project: repo.to_string_lossy().into_owned(),
        started_at: "2026-10-31T12:00:00Z".into(),
        ended_at: "2026-10-31T12:10:00Z".into(),
        ..Default::default()
    };
    let event: ConversationEvent = serde_json::from_value(json!({
        "event_id": "edit", "sequence": 0, "source_file": "session.jsonl", "source_sequence": 0,
        "kind": "tool_call", "name": "apply_patch", "details": {
            "input": "*** Begin Patch\n*** Update File: edited.txt\n*** End Patch",
        },
        "attachments": [], "capability_status": "complete", "content_status": "complete",
    }))
    .unwrap();
    let commits = for_session(&session, || Ok(vec![event])).unwrap();
    assert_eq!(commits.len(), 2);
    assert_eq!(commits[0].authored_at, "2026-10-31T12:25:00+00:00");
    assert!(!commits[0].path_overlap);
    assert_eq!(commits[1].authored_at, "2026-10-31T12:00:00+00:00");
    assert!(commits[1].path_overlap);

    let other = ConversationSessionRow {
        source: "claude".into(),
        ..session.clone()
    };
    let summary = summarize(&[session.clone(), session, other]).unwrap();
    assert_eq!(summary.total.commits, 2);
    assert_eq!(summary.total.additions, 4);
    assert_eq!(summary.by_project[0].totals.additions, 4);
    assert_eq!(summary.by_source.len(), 2);
    assert!(summary
        .by_source
        .iter()
        .all(|group| group.totals.commits == 2));
    assert_eq!(std::fs::read(repo.join(".git/index")).unwrap(), index);
    assert!(!repo.join(".git/index.lock").exists());
}

#[test]
fn summarize_scans_the_stored_canonical_repo_once() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    git(repo, &["init", "-q"], "2026-10-31T12:00:00Z");
    std::fs::write(repo.join("file.txt"), "one\n").unwrap();
    git(repo, &["add", "--", "file.txt"], "2026-10-31T12:00:00Z");
    git(repo, &["commit", "-qm", "one"], "2026-10-31T12:00:00Z");
    let repo_text = repo.to_string_lossy().into_owned();
    let session = |source: &str, project: &str| ConversationSessionRow {
        source: source.into(),
        project: project.into(),
        canonical_project: repo_text.clone(),
        started_at: "2026-10-31T12:00:00Z".into(),
        ended_at: "2026-10-31T12:10:00Z".into(),
        ..Default::default()
    };
    let summary = summarize(&[
        session("codex", "/missing/worktree-a"),
        session("claude", "/missing/worktree-b"),
    ])
    .unwrap();
    assert_eq!(summary.total.commits, 1);
    assert_eq!(summary.by_project.len(), 1);
    assert_eq!(summary.by_project[0].name, repo_text);
    assert_eq!(summary.by_project[0].totals.commits, 1);
}

#[test]
fn missing_and_non_git_project_stay_empty() {
    let temp = tempfile::tempdir().unwrap();
    let mut session = ConversationSessionRow {
        project: temp.path().to_string_lossy().into_owned(),
        started_at: "2026-10-31T12:00:00Z".into(),
        ended_at: "2026-10-31T12:01:00Z".into(),
        ..Default::default()
    };
    assert!(
        for_session(&session, || panic!("should not load edit events"))
            .unwrap()
            .is_empty()
    );
    assert_eq!(summarize(&[session.clone()]).unwrap().total.commits, 0);
    session.project = temp.path().join("missing").to_string_lossy().into_owned();
    assert!(
        for_session(&session, || panic!("should not load edit events"))
            .unwrap()
            .is_empty()
    );
}
