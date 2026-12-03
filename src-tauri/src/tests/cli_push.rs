use push_protocol::{PushSessionResponse, RemoteRole};

use crate::remote_server::store::{
    save_config, save_token, RemoteServerConfig, RemoteServerPaths, StoredToken,
};
use crate::test_support::http_stub::{json_reply, serve};

use super::cli_support::{code, refresh_codex, run, scratch, seed_codex};

const RAW_KEY: &str = "sk-abcdefghijklmnopqrstuv1234";

fn session_ok(id: &str) -> crate::test_support::http_stub::Reply {
    json_reply(
        200,
        PushSessionResponse {
            source: "codex".into(),
            session_id: id.into(),
            replaced: false,
        },
    )
}

fn login(env: &crate::cli::Env, base_url: &str) {
    let paths = RemoteServerPaths::in_dir(&env.app_data);
    save_config(
        &paths.config,
        &RemoteServerConfig {
            base_url: base_url.to_string(),
            account: "alice".to_string(),
            device_id: "device-cli".to_string(),
            device_name: "测试机".to_string(),
        },
    )
    .unwrap();
    save_token(
        &paths.token,
        &StoredToken {
            token: "tok-cli".to_string(),
            expires_at: "2099-01-01T00:00:00Z".to_string(),
            account: "alice".to_string(),
            role: RemoteRole::Member,
            rejected: false,
        },
    )
    .unwrap();
}

#[test]
fn preview_counts_sessions_without_printing_the_body() {
    let scratch = scratch();
    let (outcome, stdout, stderr) = run(&["push", "preview"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(dto["sessions"], 0);
    assert!(dto["notice"].as_str().unwrap().contains("管理员"));
    assert!(!scratch
        .env
        .app_data
        .join("remote_server_token.json")
        .exists());

    seed_codex(
        &scratch.env.home,
        "cli-1",
        &format!("用 {RAW_KEY} 试试"),
        "好",
    );
    refresh_codex(&scratch.env);
    let (outcome, stdout, stderr) = run(&["push", "preview"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(dto["sessions"], 1, "{stdout}");
    assert!(!stdout.contains(RAW_KEY), "{stdout}");
}

#[test]
fn run_rejects_a_logged_out_client_then_pushes_one_session() {
    let scratch = scratch();
    let (outcome, _, stderr) = run(&["push", "run"], &scratch.env);
    assert_eq!(code(outcome), 1);
    assert!(stderr.contains("还没有登录远程服务"), "{stderr}");

    seed_codex(
        &scratch.env.home,
        "cli-1",
        &format!("用 {RAW_KEY} 试试"),
        "好",
    );
    refresh_codex(&scratch.env);
    let stub = serve(vec![session_ok("cli-1")]);
    login(&scratch.env, &stub.base_url);
    let (outcome, stdout, stderr) = run(&["push", "run"], &scratch.env);
    assert_eq!(code(outcome), 0, "{stderr}");
    let dto: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(dto["sessions_succeeded"].as_u64().unwrap() >= 1, "{stdout}");
    assert!(!stdout.contains(RAW_KEY), "{stdout}");
}
