//! 额度账号的显式文件导入与粘贴 JSON / 令牌导入。

use base64::Engine;
use chrono::Utc;

use crate::domain::OfficialQuotaProvider;
use crate::official_quota::accounts::{
    self, import_pasted_at, import_path_at, load_resolved, QuotaAccountPaths,
};

fn jwt(payload: &str) -> String {
    let encode =
        |raw: &str| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw.as_bytes());
    format!(
        "{}.{}.codex-sig-SECRET",
        encode(r#"{"alg":"none"}"#),
        encode(payload)
    )
}

fn paths(dir: &std::path::Path) -> QuotaAccountPaths {
    QuotaAccountPaths::in_dir(dir)
}

#[test]
fn codex_pasted_auth_json_extracts_email_and_deduplicates_with_file_import() {
    let app = tempfile::tempdir().unwrap();
    let backoff = app.path().join("backoff.json");
    let id_token = jwt(r#"{"email":"alice@example.com","chatgpt_account_id":"acct_01HZalice"}"#);
    let raw = serde_json::json!({
        "OPENAI_API_KEY": null,
        "tokens": {
            "access_token": "codex-ACCESS-SECRET-1111",
            "refresh_token": "codex-REFRESH-SECRET-1111",
            "id_token": id_token,
            "account_id": "acct_01HZalice"
        }
    })
    .to_string();

    let outcome = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Codex,
        &raw,
        None,
        &backoff,
        Utc::now(),
    )
    .unwrap();
    assert_eq!(
        outcome.saved_ids,
        vec![(outcome.saved.saved_id.clone(), true)]
    );
    assert_eq!(outcome.saved.panel.accounts.len(), 1);
    assert_eq!(outcome.saved.panel.accounts[0].name, "alice@example.com");
    assert_eq!(outcome.saved.panel.accounts[0].hint, "alice@example.com");

    let panel_json = serde_json::to_string(&outcome.saved.panel).unwrap();
    assert!(!panel_json.contains("codex-ACCESS-SECRET-1111"));
    assert!(!panel_json.contains("codex-REFRESH-SECRET-1111"));

    // 同一 account_id 再从文件导入，应更新原条目而非新增重复行。
    let source = tempfile::tempdir().unwrap();
    let auth_file = source.path().join("auth.json");
    std::fs::write(
        &auth_file,
        r#"{"tokens":{"access_token":"codex-ACCESS-SECRET-2222","refresh_token":"codex-REFRESH-2222","account_id":"acct_01HZalice"}}"#,
    )
    .unwrap();
    let before = std::fs::read(&auth_file).unwrap();
    let again = import_path_at(
        &paths(app.path()),
        OfficialQuotaProvider::Codex,
        &auth_file,
        Some("主力号"),
        &backoff,
        Utc::now(),
    )
    .unwrap();
    assert_eq!(std::fs::read(&auth_file).unwrap(), before);
    assert_eq!(again.saved_id, outcome.saved.saved_id);
    assert_eq!(again.panel.accounts.len(), 1);
    assert_eq!(again.panel.accounts[0].name, "主力号");

    let resolved = load_resolved(&paths(app.path()));
    assert_eq!(
        resolved[0].secret.as_ref().unwrap().access_token,
        "codex-ACCESS-SECRET-2222"
    );
}

#[test]
fn codex_pasted_flat_json_array_imports_batch_with_numbered_names() {
    let app = tempfile::tempdir().unwrap();
    let backoff = app.path().join("backoff.json");
    let raw = serde_json::json!([
        {
            "accessToken": "codex-FLAT-SECRET-aaaa",
            "refreshToken": "codex-REFRESH-aaaa",
            "accountId": "acct_batch_a"
        },
        {
            "access_token": "codex-FLAT-SECRET-bbbb",
            "refresh_token": "codex-REFRESH-bbbb",
            "account_id": "acct_batch_b"
        }
    ])
    .to_string();

    let outcome = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Codex,
        &raw,
        Some("工作号"),
        &backoff,
        Utc::now(),
    )
    .unwrap();
    assert_eq!(outcome.saved_ids.len(), 2);
    assert_eq!(outcome.saved.panel.accounts.len(), 2);
    assert_eq!(outcome.saved.panel.accounts[0].name, "工作号 1");
    assert_eq!(outcome.saved.panel.accounts[1].name, "工作号 2");
}

#[test]
fn rejected_paste_never_echoes_secret_text() {
    let app = tempfile::tempdir().unwrap();
    let backoff = app.path().join("backoff.json");

    let api_only = r#"{"OPENAI_API_KEY":"sk-proj-ULTRA-SECRET-KEY"}"#;
    let err = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Codex,
        api_only,
        None,
        &backoff,
        Utc::now(),
    )
    .err()
    .expect("API-key-only json should fail");
    assert_eq!(err, "当前 Codex 用的是 API key，没有订阅额度");
    assert!(!err.contains("ULTRA-SECRET"));

    let broken = "{broken-SUPER-SECRET-TOKEN";
    let err = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Codex,
        broken,
        None,
        &backoff,
        Utc::now(),
    )
    .err()
    .expect("broken json should fail");
    assert!(!err.contains("SUPER-SECRET"));

    let empty = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Codex,
        "   ",
        None,
        &backoff,
        Utc::now(),
    )
    .err()
    .expect("empty paste should fail");
    assert_eq!(empty, "请粘贴登录凭证内容");
}

#[test]
fn other_providers_support_pasted_json_and_bare_tokens() {
    let app = tempfile::tempdir().unwrap();
    let backoff = app.path().join("backoff.json");
    let now = Utc::now();

    let claude = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Claude,
        r#"{"claudeAiOauth":{"accessToken":"sk-ant-oat01-SECRET-1234","email":"dev@claude.ai"}}"#,
        None,
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(
        claude.saved.panel.accounts.last().unwrap().name,
        "dev@claude.ai"
    );

    let copilot = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Copilot,
        "gho_COPILOT_SECRET_9876",
        Some("Copilot 副号"),
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(
        copilot.saved.panel.accounts.last().unwrap().name,
        "Copilot 副号"
    );

    let droid = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Droid,
        r#"{"access_token":"droid-SECRET-5555","active_organization_id":"org_factory_1"}"#,
        None,
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(
        droid.saved.panel.accounts.last().unwrap().hint,
        "org_factory_1"
    );

    let agy = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Antigravity,
        r#"{"access_token":"ya29.SECRET-7777","refresh_token":"1//SECRET-7777","email":"agy@example.com"}"#,
        None,
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(
        agy.saved.panel.accounts.last().unwrap().name,
        "agy@example.com"
    );

    let cursor = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Cursor,
        "user_01CURSOR%3A%3Acursor-SESSION-SECRET",
        None,
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(
        cursor.saved.panel.accounts.last().unwrap().name,
        "user_01CURSOR"
    );

    let all = accounts::list(&paths(app.path()));
    assert_eq!(all.accounts.len(), 5);
}

fn write_vscdb(path: &std::path::Path, items: &[(&str, &str)]) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute(
        "CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB)",
        [],
    )
    .unwrap();
    for (key, value) in items {
        conn.execute(
            "INSERT INTO ItemTable (key, value) VALUES (?1, ?2)",
            [key, value],
        )
        .unwrap();
    }
}

#[test]
fn cursor_pasted_jwt_and_double_colon_normalize_to_session_cookie_and_dedup_with_vscdb() {
    let app = tempfile::tempdir().unwrap();
    let backoff = app.path().join("backoff.json");
    let now = Utc::now();

    let access_jwt = jwt(r#"{"sub":"google-oauth|user_01JCURSOR","email":"dev@cursor.sh"}"#);
    let pasted_jwt = serde_json::json!({
        "accessToken": access_jwt,
        "email": "dev@cursor.sh"
    })
    .to_string();

    let first = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Cursor,
        &pasted_jwt,
        None,
        &backoff,
        now,
    )
    .unwrap();
    let resolved = load_resolved(&paths(app.path()));
    assert_eq!(resolved.len(), 1);
    assert_eq!(resolved[0].config.fingerprint, "user_01JCURSOR");
    assert_eq!(resolved[0].config.name, "dev@cursor.sh");
    assert_eq!(
        resolved[0].secret.as_ref().unwrap().access_token,
        format!("user_01JCURSOR%3A%3A{access_jwt}")
    );

    // 粘贴 user::token 形态应规范化为 %3A%3A 并按同一 user_id 去重。
    let second = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Cursor,
        "user_01JCURSOR::rotated-SECRET-jwt",
        None,
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(second.saved.saved_id, first.saved.saved_id);
    let resolved = load_resolved(&paths(app.path()));
    assert_eq!(resolved.len(), 1);
    assert_eq!(
        resolved[0].secret.as_ref().unwrap().access_token,
        "user_01JCURSOR%3A%3Arotated-SECRET-jwt"
    );

    // 同一账号从 state.vscdb 导入应与粘贴记录指纹一致并去重。
    let db_dir = tempfile::tempdir().unwrap();
    write_vscdb(
        &db_dir.path().join("state.vscdb"),
        &[
            ("cursorAuth/accessToken", &access_jwt),
            ("cursorAuth/cachedEmail", "dev@cursor.sh"),
        ],
    );
    let third = import_path_at(
        &paths(app.path()),
        OfficialQuotaProvider::Cursor,
        &db_dir.path().join("state.vscdb"),
        None,
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(third.saved_id, first.saved.saved_id);
    assert_eq!(third.panel.accounts.len(), 1);

    // 无效 Cursor 裸串应报错且不回显密钥。
    let err = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Cursor,
        "not-a-valid-cursor-SECRET-token",
        None,
        &backoff,
        now,
    )
    .err()
    .expect("invalid cursor token should fail");
    assert!(!err.contains("SECRET"));
}

#[test]
fn import_path_reads_selected_renamed_vscdb_instead_of_sibling_state_vscdb() {
    let app = tempfile::tempdir().unwrap();
    let backoff = app.path().join("backoff.json");
    let dir = tempfile::tempdir().unwrap();
    let now = Utc::now();

    let jwt_a = jwt(r#"{"sub":"auth0|user_SIBLING_A"}"#);
    let jwt_b = jwt(r#"{"sub":"auth0|user_PICKED_B"}"#);
    write_vscdb(
        &dir.path().join("state.vscdb"),
        &[
            ("cursorAuth/accessToken", &jwt_a),
            ("cursorAuth/cachedEmail", "sibling@example.com"),
        ],
    );
    let picked = dir.path().join("state-work.vscdb");
    write_vscdb(
        &picked,
        &[
            ("cursorAuth/accessToken", &jwt_b),
            ("cursorAuth/cachedEmail", "picked@example.com"),
        ],
    );

    let saved = import_path_at(
        &paths(app.path()),
        OfficialQuotaProvider::Cursor,
        &picked,
        None,
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(saved.panel.accounts.len(), 1);
    assert_eq!(saved.panel.accounts[0].name, "picked@example.com");
    let resolved = load_resolved(&paths(app.path()));
    assert_eq!(resolved[0].config.fingerprint, "user_PICKED_B");
}

#[test]
fn codex_pasted_without_account_id_uses_refresh_token_or_email_for_fingerprint() {
    let app = tempfile::tempdir().unwrap();
    let backoff = app.path().join("backoff.json");
    let now = Utc::now();

    let first = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Codex,
        r#"{"access_token":"opaque-access-1","refresh_token":"stable-refresh-SECRET"}"#,
        None,
        &backoff,
        now,
    )
    .unwrap();
    let rotated = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Codex,
        r#"{"access_token":"opaque-access-2","refresh_token":"stable-refresh-SECRET"}"#,
        None,
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(rotated.saved.saved_id, first.saved.saved_id);
    assert_eq!(rotated.saved.panel.accounts.len(), 1);

    let by_email = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Codex,
        r#"{"access_token":"opaque-access-3","email":"solo@example.com"}"#,
        None,
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(by_email.saved.panel.accounts.len(), 2);
    assert_eq!(
        by_email.saved.panel.accounts.last().unwrap().name,
        "solo@example.com"
    );
    let by_email_rotated = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Codex,
        r#"{"access_token":"opaque-access-4","email":"solo@example.com"}"#,
        None,
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(by_email_rotated.saved.saved_id, by_email.saved.saved_id);
    assert_eq!(by_email_rotated.saved.panel.accounts.len(), 2);
}

#[test]
fn grok_copilot_and_opencode_paste_parse_in_memory_without_temp_files() {
    let app = tempfile::tempdir().unwrap();
    let backoff = app.path().join("backoff.json");
    let now = Utc::now();

    let grok_raw = serde_json::json!({
        "https://auth.x.ai": {
            "key": "grok-ACCESS-SECRET",
            "user_id": "grok_user_42",
            "refresh_token": "grok-REFRESH-SECRET",
            "oidc_issuer": "https://auth.x.ai",
            "oidc_client_id": "grok-cli"
        }
    })
    .to_string();
    let grok_saved = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Grok,
        &grok_raw,
        None,
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(grok_saved.saved.panel.accounts[0].name, "grok_user_42");

    let apps_json = r#"{"github.com:Iv1.abc":{"user":"octocat","oauth_token":"ghu_APPS_SECRET"}}"#;
    let copilot_apps = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Copilot,
        apps_json,
        None,
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(
        copilot_apps.saved.panel.accounts.last().unwrap().name,
        "octocat"
    );

    let hosts_yml = "github.com:\n  user: octocat\n  oauth_token: gho_HOSTS_SECRET\n";
    let copilot_hosts = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::Copilot,
        hosts_yml,
        None,
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(copilot_hosts.saved.saved_id, copilot_apps.saved.saved_id);

    let opencode_raw = r#"{"opencode-go":{"key":"zen-SECRET-key"}}"#;
    let opencode_saved = import_pasted_at(
        &paths(app.path()),
        OfficialQuotaProvider::OpenCode,
        opencode_raw,
        Some("Zen 主号"),
        &backoff,
        now,
    )
    .unwrap();
    assert_eq!(
        opencode_saved.saved.panel.accounts.last().unwrap().name,
        "Zen 主号"
    );

    let resolved = load_resolved(&paths(app.path()));
    let grok = resolved
        .iter()
        .find(|item| item.config.provider == "grok")
        .unwrap();
    assert_eq!(
        grok.secret.as_ref().unwrap().refresh_token.as_deref(),
        Some("grok-REFRESH-SECRET")
    );
    assert_eq!(
        grok.secret.as_ref().unwrap().refresh_issuer.as_deref(),
        Some("https://auth.x.ai")
    );
    let copilot = resolved
        .iter()
        .find(|item| item.config.provider == "copilot")
        .unwrap();
    assert_eq!(
        copilot.secret.as_ref().unwrap().access_token,
        "gho_HOSTS_SECRET"
    );
    let opencode = resolved
        .iter()
        .find(|item| item.config.provider == "opencode")
        .unwrap();
    assert_eq!(
        opencode.secret.as_ref().unwrap().access_token,
        "zen-SECRET-key"
    );
}
