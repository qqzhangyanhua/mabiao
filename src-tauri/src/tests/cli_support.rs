use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, Utc};
use rusqlite::Connection;

use crate::cli::{dispatch, CompatExit, Env, Io, Outcome};
use crate::domain::{OfficialQuotaWindow, Source};
use crate::test_support::rec;

pub const QUOTA_CANARY: &str = "quota-secret-canary-9f3a";
pub const CUSTOM_CANARY: &str = "custom-secret-canary-9f3a";
pub const TOKEN_CANARY: &str = "remote-token-canary-9f3a";
pub const BODY_CANARY: &str = "BODY-CANARY-not-metadata";

pub struct Scratch {
    _root: tempfile::TempDir,
    pub env: Env,
}

pub fn scratch() -> Scratch {
    let root = tempfile::tempdir().unwrap();
    let app = root.path().join("app");
    let home = root.path().join("home");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    Scratch {
        env: Env {
            db: app.join("usage.sqlite"),
            home,
            app_data: app,
            now: fixed_now(),
            caller_env: BTreeMap::new(),
        },
        _root: root,
    }
}

pub fn fixed_now() -> DateTime<Utc> {
    "2026-12-03T00:00:00Z".parse().unwrap()
}

pub fn run(args: &[&str], env: &Env) -> (Outcome, String, String) {
    run_stdin(args, "", env)
}

pub fn run_stdin(args: &[&str], stdin: &str, env: &Env) -> (Outcome, String, String) {
    let mut io = Io::capture_with_stdin(stdin);
    let outcome = dispatch(
        args.iter().map(|item| (*item).to_string()).collect(),
        &mut io,
        env,
    );
    (outcome, io.stdout_str(), io.stderr_str())
}

pub fn code(outcome: Outcome) -> i32 {
    match outcome {
        Outcome::LaunchGui => panic!("不应启动图形界面"),
        Outcome::Exit(code) => code,
    }
}

pub fn open_db(env: &Env) -> Connection {
    crate::store::open_db(&env.db.to_string_lossy()).unwrap()
}

pub fn seed_quota(conn: &Connection) {
    let claude = OfficialQuotaWindow {
        kind: "5h".to_string(),
        label: "5 小时".to_string(),
        used_percent: Some(42.0),
        resets_at: Some("2026-12-04T00:00:00Z".to_string()),
        ..Default::default()
    };
    let codex = OfficialQuotaWindow {
        kind: "7d".to_string(),
        label: "7 天".to_string(),
        used_percent: Some(10.5),
        resets_at: Some("2026-12-10T00:00:00Z".to_string()),
        ..Default::default()
    };
    crate::store::upsert_official_quota(
        conn,
        "claude",
        &[claude],
        "2026-12-03T00:00:00Z",
        None,
        None,
    )
    .unwrap();
    crate::store::upsert_official_quota(
        conn,
        "codex",
        &[codex],
        "2026-12-03T00:00:00Z",
        None,
        None,
    )
    .unwrap();
}

pub fn seed_usage(conn: &Connection, total: i64) {
    let mut record = rec(
        "2026-09-01T00:30:00Z",
        Source::Codex,
        "gpt-5.5",
        "openai",
        "/proj",
        "s-usage",
        total,
    );
    record.output_tokens = 40;
    record.ttft_ms = Some(120);
    record.decode_ms = Some(400);
    crate::store::insert_records(conn, &[record]).unwrap();
}

pub fn seed_catalog(conn: &Connection) {
    conn.execute(
        "INSERT INTO conversation_sessions(
            source, session_id, title, project, model, started_at, ended_at, source_file
         ) VALUES('codex', 's-search', '目录标题甲', '/proj', 'gpt-5.5',
                   '2026-09-01T00:00:00Z', '2026-09-01T01:00:00Z', '/tmp/nope.jsonl')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO conversation_events(
            source, session_id, event_id, sequence, file_id, source_sequence, kind, text,
            capability_status, content_status, identity_hash, identity_occurrence, index_generation
         ) VALUES('codex', 's-search', 'e1', 1, 1, 1, 'message', ?1,
                   'full', 'full', 'h', 1, 1)",
        [BODY_CANARY],
    )
    .unwrap();
}

pub fn seed_codex(home: &Path, id: &str, user: &str, assistant: &str) {
    let lines = [
        serde_json::json!({"type":"session_meta","timestamp":"2026-09-01T00:00:00Z","payload":{"id":id,"cwd":"/w","model_provider":"openai"}}),
        serde_json::json!({"type":"turn_context","timestamp":"2026-09-01T00:00:00Z","payload":{"cwd":"/w","model":"gpt-5.5"}}),
        serde_json::json!({"type":"response_item","timestamp":"2026-09-01T00:00:01Z","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":user}]}}),
        serde_json::json!({"type":"response_item","timestamp":"2026-09-01T00:00:02Z","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":assistant}]}}),
    ];
    let path = home.join(format!(".codex/sessions/2026/09/rollout-{id}.jsonl"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let body = lines
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&path, format!("{body}\n")).unwrap();
}

pub fn refresh_codex(env: &Env) {
    let conn = open_db(env);
    crate::conversation::refresh_codex(&conn, &env.home).unwrap();
}

pub fn plant_secrets(app: &Path) {
    std::fs::write(app.join("quota_account_secrets.json"), QUOTA_CANARY).unwrap();
    std::fs::write(app.join("custom_quota_credentials.json"), CUSTOM_CANARY).unwrap();
    std::fs::write(app.join("remote_server_token.json"), TOKEN_CANARY).unwrap();
}

pub fn assert_no_canaries(text: &str) {
    assert!(!text.contains(QUOTA_CANARY), "{text}");
    assert!(!text.contains(CUSTOM_CANARY), "{text}");
    assert!(!text.contains(TOKEN_CANARY), "{text}");
}

pub fn stdout_of(exit: CompatExit) -> String {
    match exit {
        CompatExit::Stdout(text) => text,
        CompatExit::Stderr { code, text } => panic!("意外失败 {code}: {text}"),
    }
}
