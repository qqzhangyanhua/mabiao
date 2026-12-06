use std::time::Duration;

use super::cli_support::{
    self, assert_no_canaries, code, open_db, plant_secrets, run, run_stdin, scratch,
};

fn query_commands() -> Vec<Vec<&'static str>> {
    vec![
        vec!["quota"],
        vec!["quota", "--provider", "claude", "--compact"],
        vec!["stats"],
        vec!["stats", "--format", "table"],
        vec!["search", "--query", "目录"],
        vec!["export", "daily"],
        vec![
            "export",
            "session",
            "--source",
            "codex",
            "--session",
            "missing",
        ],
    ]
}

fn mcp_stdin() -> String {
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"mabiao_usage","arguments":{}}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"mabiao_quota","arguments":{}}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"mabiao_search","arguments":{"query":"x"}}}
{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"mabiao_checkup","arguments":{}}}
{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"mabiao_session_events","arguments":{"source":"codex","session_id":"nope","find":"登录","max_chars":4000}}}
"#
    .to_string()
}

#[test]
fn query_and_mcp_do_not_serialize_secret_files() {
    let scratch = scratch();
    open_db(&scratch.env);
    plant_secrets(&scratch.env.app_data);
    for args in query_commands() {
        let (outcome, stdout, stderr) = run(&args, &scratch.env);
        let status = code(outcome);
        assert!(status == 0 || status == 1, "{args:?} {status} {stderr}");
        assert_no_canaries(&stdout);
        assert_no_canaries(&stderr);
    }
    let (outcome, stdout, stderr) = run_stdin(&["mcp"], &mcp_stdin(), &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    assert_no_canaries(&stdout);
    assert_no_canaries(&stderr);
    let mut allow_body_env = crate::cli::Env {
        db: scratch.env.db.clone(),
        home: scratch.env.home.clone(),
        app_data: scratch.env.app_data.clone(),
        now: scratch.env.now,
        caller_env: std::collections::BTreeMap::new(),
    };
    allow_body_env
        .caller_env
        .insert("CODEX_SESSION_ID".to_string(), "self-canary".to_string());
    let (outcome, stdout, stderr) =
        run_stdin(&["mcp", "--allow-body"], &mcp_stdin(), &allow_body_env);
    assert_eq!(code(outcome), 0, "{stderr}");
    assert_no_canaries(&stdout);
    assert_no_canaries(&stderr);
    for name in [
        "quota_account_secrets.json",
        "custom_quota_credentials.json",
        "remote_server_token.json",
    ] {
        let text = std::fs::read_to_string(scratch.env.app_data.join(name)).unwrap();
        assert!(text.contains("canary"), "{name} 被改写了");
    }
}

#[cfg(unix)]
#[test]
fn query_and_mcp_do_not_open_secret_files() {
    let scratch = scratch();
    open_db(&scratch.env);
    for name in [
        "quota_account_secrets.json",
        "custom_quota_credentials.json",
        "remote_server_token.json",
    ] {
        let path = scratch.env.app_data.join(name);
        let status = std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "{name}");
    }
    let db = scratch.env.db.clone();
    let home = scratch.env.home.clone();
    let app_data = scratch.env.app_data.clone();
    let now = scratch.env.now;
    for args in query_commands() {
        finish_before_secret_open(
            db.clone(),
            home.clone(),
            app_data.clone(),
            now,
            args.into_iter().map(str::to_string).collect(),
            String::new(),
        );
    }
    finish_before_secret_open(
        db.clone(),
        home.clone(),
        app_data.clone(),
        now,
        vec!["mcp".to_string()],
        mcp_stdin(),
    );
    finish_before_secret_open(
        db,
        home,
        app_data,
        now,
        vec!["mcp".to_string(), "--allow-body".to_string()],
        mcp_stdin(),
    );
}

#[cfg(unix)]
fn finish_before_secret_open(
    db: std::path::PathBuf,
    home: std::path::PathBuf,
    app_data: std::path::PathBuf,
    now: chrono::DateTime<chrono::Utc>,
    args: Vec<String>,
    stdin: String,
) {
    let label = args.join(" ");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let env = crate::cli::Env {
            db,
            home,
            app_data,
            now,
            caller_env: std::collections::BTreeMap::new(),
        };
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let (outcome, stdout, stderr) = run_stdin(&refs, &stdin, &env);
        let _ = tx.send((code(outcome), stdout, stderr));
    });
    let (status, stdout, stderr) = rx
        .recv_timeout(Duration::from_secs(2))
        .unwrap_or_else(|_| panic!("{label} 打开了密钥文件"));
    assert!(status == 0 || status == 1, "{label} {status} {stderr}");
    assert_no_canaries(&stdout);
    assert_no_canaries(&stderr);
    let _ = cli_support::QUOTA_CANARY;
}
