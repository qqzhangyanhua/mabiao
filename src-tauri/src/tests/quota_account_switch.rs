use std::sync::{Arc, Mutex};

use base64::Engine;
use chrono::{TimeZone, Utc};
use serde_json::{json, Value};

use crate::domain::OfficialQuotaProvider;
use crate::ingest::PathOverrides;
use crate::official_quota::accounts::{
    import_pasted_at, isolated_launch_spec, save_profile_dir, switch_account_in,
    SaveProfileDirAccount,
};
use crate::official_quota::{
    claude_usage, codex_usage, grok, opencode, HttpRequest, HttpResponse, QuotaEnv, QuotaPaths,
    QuotaTransport,
};
use crate::scan_paths::ScanEnv;
use crate::user_files;

fn jwt(payload_json: &str) -> String {
    let header = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256"}"#);
    let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload_json);
    format!("{header}.{payload}.sig")
}

struct RecordingTransport {
    keychain_token: Mutex<Option<String>>,
    writes: Mutex<Vec<String>>,
    antigravity_blob: Mutex<Option<String>>,
    antigravity_writes: Mutex<Vec<String>>,
}

impl RecordingTransport {
    fn new(initial: Option<String>) -> Arc<Self> {
        Arc::new(Self {
            keychain_token: Mutex::new(initial),
            writes: Mutex::new(Vec::new()),
            antigravity_blob: Mutex::new(None),
            antigravity_writes: Mutex::new(Vec::new()),
        })
    }

    fn with_antigravity_blob(initial_blob: Option<String>) -> Arc<Self> {
        Arc::new(Self {
            keychain_token: Mutex::new(None),
            writes: Mutex::new(Vec::new()),
            antigravity_blob: Mutex::new(initial_blob),
            antigravity_writes: Mutex::new(Vec::new()),
        })
    }

    fn written_tokens(&self) -> Vec<String> {
        self.writes.lock().unwrap().clone()
    }

    fn written_antigravity_blobs(&self) -> Vec<String> {
        self.antigravity_writes.lock().unwrap().clone()
    }
}

impl QuotaTransport for RecordingTransport {
    fn http(&self, _request: &HttpRequest) -> Result<HttpResponse, String> {
        Err("unexpected network call in switch test".to_string())
    }

    fn cursor_agent_keychain_token(&self) -> Option<String> {
        self.keychain_token.lock().unwrap().clone()
    }

    fn write_cursor_agent_keychain_token(&self, token: &str) -> Result<(), String> {
        self.writes.lock().unwrap().push(token.to_string());
        *self.keychain_token.lock().unwrap() = Some(token.to_string());
        Ok(())
    }

    fn antigravity_keychain_blob(&self) -> Option<String> {
        self.antigravity_blob.lock().unwrap().clone()
    }

    fn write_antigravity_keychain_blob(&self, blob: &str) -> Result<(), String> {
        self.antigravity_writes
            .lock()
            .unwrap()
            .push(blob.to_string());
        *self.antigravity_blob.lock().unwrap() = Some(blob.to_string());
        Ok(())
    }
}

fn isolated_env(
    home: &std::path::Path,
    data_dir: &std::path::Path,
    now: chrono::DateTime<Utc>,
    transport: Arc<dyn QuotaTransport>,
) -> QuotaEnv {
    QuotaEnv::isolated(
        ScanEnv::from_overrides(home, &PathOverrides::default()),
        QuotaPaths::in_dir(data_dir),
        now,
    )
    .with_config_dir(home.join("config"))
    .with_transport(transport)
}

fn collect_files(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(collect_files(&path));
        } else if path.is_file() {
            out.push(path);
        }
    }
    out
}

#[test]
fn quota_auth_writer_enforces_allowlist_mtime_and_private_backups() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();

    // 禁止写入第三方数据库、指令文件和含 .. 的路径。
    let vscdb = home.path().join("Cursor/User/globalStorage/state.vscdb");
    let err =
        user_files::write_quota_auth_file(home.path(), data.path(), &vscdb, &vscdb, b"x", None)
            .unwrap_err();
    assert!(err.contains("不在可写名单"), "unexpected err: {err}");

    let instruction = home.path().join(".claude/CLAUDE.md");
    assert!(user_files::write_quota_auth_file(
        home.path(),
        data.path(),
        &instruction,
        &instruction,
        b"x",
        None,
    )
    .is_err());

    let traversal = home.path().join(".codex/../.codex/auth.json");
    assert!(!user_files::is_allowed_quota_auth_path(&traversal));

    // 正常写 auth.json：初次写入、mtime 不匹配拒绝、匹配时做 0600 备份与 0600 替换。
    let auth_path = home.path().join(".codex/auth.json");
    let first = user_files::write_quota_auth_file(
        home.path(),
        data.path(),
        &auth_path,
        &auth_path,
        br#"{"step":1}"#,
        None,
    )
    .unwrap();
    assert!(first.modified_at.is_some());

    let stale = user_files::write_quota_auth_file(
        home.path(),
        data.path(),
        &auth_path,
        &auth_path,
        br#"{"step":2}"#,
        Some("2020-01-01T00:00:00Z"),
    )
    .unwrap_err();
    assert!(
        stale.contains("外部被修改过"),
        "unexpected stale err: {stale}"
    );
    assert_eq!(
        std::fs::read_to_string(&auth_path).unwrap(),
        r#"{"step":1}"#
    );

    user_files::write_quota_auth_file(
        home.path(),
        data.path(),
        &auth_path,
        &auth_path,
        br#"{"step":2}"#,
        first.modified_at.as_deref(),
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(&auth_path).unwrap(),
        r#"{"step":2}"#
    );

    // 验证 0600 权限与备份目录存在。
    let backup_root = data.path().join(user_files::QUOTA_AUTH_BACKUP_DIR);
    assert!(backup_root.is_dir());
    let backup_files = collect_files(&backup_root);
    assert_eq!(backup_files.len(), 1);
    assert_eq!(
        std::fs::read_to_string(&backup_files[0]).unwrap(),
        r#"{"step":1}"#
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&auth_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::metadata(&backup_files[0])
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}

#[test]
fn codex_switch_auto_saves_displaced_login_preserves_id_token_and_supports_undo() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 5, 0, 0).unwrap();
    let transport = RecordingTransport::new(None);
    let env = isolated_env(home.path(), data.path(), now, transport);

    // 本机当前是未纳管的账号 A。
    let codex_auth = env.codex_auth_path();
    std::fs::create_dir_all(codex_auth.parent().unwrap()).unwrap();
    let id_a = jwt(
        r#"{"email":"alpha@example.com","https://api.openai.com/auth":{"chatgpt_account_id":"acct-alpha"}}"#,
    );
    let access_a = jwt(r#"{"sub":"user-alpha","exp":1890000000}"#);
    std::fs::write(
        &codex_auth,
        json!({
            "auth_mode": "chatgpt",
            "OPENAI_API_KEY": null,
            "tokens": {
                "id_token": id_a,
                "access_token": access_a,
                "refresh_token": "rt-alpha",
                "account_id": "acct-alpha"
            }
        })
        .to_string(),
    )
    .unwrap();

    // 粘贴导入账号 B。
    let id_b = jwt(
        r#"{"email":"beta@example.com","https://api.openai.com/auth":{"chatgpt_account_id":"acct-beta"}}"#,
    );
    let access_b = jwt(r#"{"sub":"user-beta","exp":1890000000}"#);
    let pasted_b = json!({
        "auth_mode": "chatgpt",
        "tokens": {
            "id_token": id_b,
            "access_token": access_b,
            "refresh_token": "rt-beta",
            "account_id": "acct-beta"
        }
    })
    .to_string();
    let imported_b = import_pasted_at(
        &env.paths.accounts,
        OfficialQuotaProvider::Codex,
        &pasted_b,
        Some("备用号 B"),
        &env.paths.backoff,
        now,
    )
    .unwrap();

    // 切到 B：应自动保存原账号 A，备份原文件，并写入完整的 B auth.json。
    let switched = switch_account_in(&env, data.path(), &imported_b.saved.saved_id).unwrap();
    assert_eq!(switched.switched_id, imported_b.saved.saved_id);
    assert!(switched.auto_saved_previous);
    assert!(switched.backed_up_original);
    let prev_id = switched
        .previous_account_id
        .clone()
        .expect("auto-saved A id");
    assert_eq!(switched.panel.accounts.len(), 2);

    let active_after_b = codex_usage::load_auth(&codex_auth).unwrap();
    assert_eq!(active_after_b.access_token, access_b);
    assert_eq!(active_after_b.account_id.as_deref(), Some("acct-beta"));
    let written_json: Value =
        serde_json::from_str(&std::fs::read_to_string(&codex_auth).unwrap()).unwrap();
    assert_eq!(
        written_json
            .pointer("/tokens/refresh_token")
            .and_then(Value::as_str),
        Some("rt-beta")
    );
    assert_eq!(
        written_json.get("auth_mode").and_then(Value::as_str),
        Some("chatgpt")
    );
    // 密钥文件不留存 id_token，遵守既有隐私边界。
    let secrets_text = std::fs::read_to_string(&env.paths.accounts.secrets).unwrap();
    assert!(!secrets_text.contains(&id_b));

    // 一键「切回上一个」恢复账号 A，且不会再重复创建新账号。
    let undone = switch_account_in(&env, data.path(), &prev_id).unwrap();
    assert!(!undone.auto_saved_previous);
    assert_eq!(
        undone.previous_account_id.as_deref(),
        Some(imported_b.saved.saved_id.as_str())
    );
    assert_eq!(undone.panel.accounts.len(), 2);
    let active_after_undo = codex_usage::load_auth(&codex_auth).unwrap();
    assert_eq!(active_after_undo.access_token, access_a);
    assert_eq!(active_after_undo.account_id.as_deref(), Some("acct-alpha"));
}

#[test]
fn claude_grok_and_opencode_switch_preserve_schema_and_other_entries() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 5, 0, 0).unwrap();
    let transport = RecordingTransport::new(None);
    let env = isolated_env(home.path(), data.path(), now, transport);

    // 1. Claude Code：保留 scopes 与 expiresAt 并通过 load_access_token_at 校验。
    let claude_json = json!({
        "claudeAiOauth": {
            "accessToken": "sk-ant-oat01-claude-b",
            "refreshToken": "sk-ant-ort01-claude-b",
            "expiresAt": 1_890_000_000_000_i64,
            "scopes": ["user:inference", "user:profile"],
            "subscriptionType": "max"
        }
    })
    .to_string();
    let claude_saved = import_pasted_at(
        &env.paths.accounts,
        OfficialQuotaProvider::Claude,
        &claude_json,
        Some("Claude 备用"),
        &env.paths.backoff,
        now,
    )
    .unwrap();
    switch_account_in(&env, data.path(), &claude_saved.saved.saved_id).unwrap();
    let claude_path = env.claude_credentials_path();
    assert_eq!(
        claude_usage::load_access_token_at(&claude_path, now).unwrap(),
        "sk-ant-oat01-claude-b"
    );
    let parsed_claude: Value =
        serde_json::from_str(&std::fs::read_to_string(&claude_path).unwrap()).unwrap();
    assert_eq!(
        parsed_claude
            .pointer("/claudeAiOauth/subscriptionType")
            .and_then(Value::as_str),
        Some("max")
    );

    // 2. Grok：保留 OIDC 刷新三件套并通过 grok::load_session_at 校验。
    let grok_json = json!({
        "https://auth.x.ai": {
            "access_token": "grok-tok-b",
            "refresh_token": "grok-rt-b",
            "oidc_issuer": "https://accounts.x.ai",
            "oidc_client_id": "grok-cli",
            "user_id": "grok-user-b",
            "expires_at": "2030-01-01T00:00:00Z"
        }
    })
    .to_string();
    let grok_saved = import_pasted_at(
        &env.paths.accounts,
        OfficialQuotaProvider::Grok,
        &grok_json,
        Some("Grok 备用"),
        &env.paths.backoff,
        now,
    )
    .unwrap();
    switch_account_in(&env, data.path(), &grok_saved.saved.saved_id).unwrap();
    let grok_session = grok::load_session_at(&env.grok_auth_path(), now).unwrap();
    assert_eq!(grok_session.token, "grok-tok-b");
    assert_eq!(grok_session.user_id.as_deref(), Some("grok-user-b"));
    assert_eq!(
        grok_session
            .refresh
            .as_ref()
            .map(|r| r.refresh_token.as_str()),
        Some("grok-rt-b")
    );

    // 3. OpenCode：只更新 opencode-go，绝不抹掉同一文件里的其它模型商密钥。
    let opencode_path = env.opencode_auth_path();
    std::fs::create_dir_all(opencode_path.parent().unwrap()).unwrap();
    std::fs::write(
        &opencode_path,
        json!({
            "anthropic": { "type": "api", "key": "keep-anthropic-key" },
            "opencode-go": { "type": "api", "key": "old-opencode-key" }
        })
        .to_string(),
    )
    .unwrap();
    let opencode_saved = import_pasted_at(
        &env.paths.accounts,
        OfficialQuotaProvider::OpenCode,
        "new-opencode-key-123456",
        Some("OpenCode 备用"),
        &env.paths.backoff,
        now,
    )
    .unwrap();
    switch_account_in(&env, data.path(), &opencode_saved.saved.saved_id).unwrap();
    assert_eq!(
        opencode::load_api_key(&opencode_path).unwrap().as_deref(),
        Some("new-opencode-key-123456")
    );
    let parsed_opencode: Value =
        serde_json::from_str(&std::fs::read_to_string(&opencode_path).unwrap()).unwrap();
    assert_eq!(
        parsed_opencode
            .pointer("/anthropic/key")
            .and_then(Value::as_str),
        Some("keep-anthropic-key")
    );
}

#[test]
fn cursor_cli_switch_updates_cli_auth_and_keychain_without_touching_state_vscdb() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 5, 0, 0).unwrap();
    let jwt_old = jwt(r#"{"sub":"google-oauth2|user_01OLD","exp":1890000000}"#);
    let jwt_new = jwt(r#"{"sub":"google-oauth2|user_01NEW","exp":1890000000}"#);
    let transport = RecordingTransport::new(Some(jwt_old.clone()));
    let env = isolated_env(home.path(), data.path(), now, transport.clone());

    // 放一个模拟 Cursor 桌面端 state.vscdb，切号前后必须字节不变。
    let vscdb_dir = env.cursor_storage_dir().unwrap();
    std::fs::create_dir_all(&vscdb_dir).unwrap();
    let vscdb_path = vscdb_dir.join("state.vscdb");
    std::fs::write(&vscdb_path, b"desktop-sqlite-sentinel").unwrap();

    let saved_new = import_pasted_at(
        &env.paths.accounts,
        OfficialQuotaProvider::Cursor,
        &jwt_new,
        Some("Cursor 备用"),
        &env.paths.backoff,
        now,
    )
    .unwrap();

    let result = switch_account_in(&env, data.path(), &saved_new.saved.saved_id).unwrap();
    assert!(result.auto_saved_previous);
    assert!(result.note.contains("未改动 Cursor 桌面端 state.vscdb"));
    assert_eq!(
        std::fs::read(&vscdb_path).unwrap(),
        b"desktop-sqlite-sentinel"
    );
    assert_eq!(transport.written_tokens(), vec![jwt_new.clone()]);

    let cli_auth_path = env.cursor_cli_auth_paths().into_iter().next().unwrap();
    let written: Value =
        serde_json::from_str(&std::fs::read_to_string(&cli_auth_path).unwrap()).unwrap();
    assert_eq!(
        written.get("accessToken").and_then(Value::as_str),
        Some(jwt_new.as_str())
    );
}

#[test]
fn profile_dir_switch_and_isolated_launch_spec_follow_boundaries() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let profile = tempfile::tempdir().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 5, 0, 0).unwrap();
    let transport = RecordingTransport::new(None);
    let env = isolated_env(home.path(), data.path(), now, transport);

    // Codex 隔离目录账号也能直接切为当前默认登录。
    let profile_access = jwt(r#"{"sub":"user-prof","exp":1890000000}"#);
    std::fs::write(
        profile.path().join("auth.json"),
        json!({
            "auth_mode": "chatgpt",
            "tokens": {
                "access_token": profile_access,
                "refresh_token": "rt-prof",
                "account_id": "acct-prof"
            }
        })
        .to_string(),
    )
    .unwrap();
    let saved_profile = save_profile_dir(
        &env.paths.accounts,
        SaveProfileDirAccount {
            id: None,
            provider: "codex".to_string(),
            name: "隔离目录 Codex".to_string(),
            profile_dir: profile.path().to_string_lossy().into_owned(),
        },
        &env.paths.backoff,
    )
    .unwrap();
    switch_account_in(&env, data.path(), &saved_profile.saved_id).unwrap();
    assert_eq!(
        codex_usage::load_auth(&env.codex_auth_path())
            .unwrap()
            .access_token,
        profile_access
    );

    // Devin / Windsurf 拒绝原地覆盖写库，引导使用隔离目录多开。
    let devin_saved = import_pasted_at(
        &env.paths.accounts,
        OfficialQuotaProvider::Devin,
        "sk-devin-test-key-123456",
        Some("Windsurf 号"),
        &env.paths.backoff,
        now,
    )
    .unwrap();
    let err = switch_account_in(&env, data.path(), &devin_saved.saved.saved_id).unwrap_err();
    assert!(
        err.contains("state.vscdb") && err.contains("启动实例"),
        "err={err}"
    );

    // 隔离目录启动参数校验（macOS & Linux）。
    let mac = isolated_launch_spec(
        OfficialQuotaProvider::Antigravity,
        "/tmp/my profile",
        "macos",
    )
    .unwrap();
    assert_eq!(mac.program, "open");
    assert_eq!(
        mac.args,
        vec![
            "-n",
            "-a",
            "Antigravity",
            "--args",
            "--user-data-dir",
            "/tmp/my profile"
        ]
    );
    assert_eq!(
        mac.command_preview,
        "open -n -a Antigravity --args --user-data-dir '/tmp/my profile'"
    );

    let linux = isolated_launch_spec(OfficialQuotaProvider::Cursor, "/tmp/c1", "linux").unwrap();
    assert_eq!(linux.program, "cursor");
    assert_eq!(linux.args, vec!["--user-data-dir", "/tmp/c1"]);

    assert!(isolated_launch_spec(OfficialQuotaProvider::Codex, "/tmp/cx", "macos").is_err());
}

#[test]
fn antigravity_keychain_switch_updates_go_keyring_blob_auto_saves_previous_and_leaves_vscdb_untouched(
) {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 5, 0, 0).unwrap();

    let initial_blob = crate::official_quota::antigravity::encode_keyring_blob(
        None,
        "ya29.agy-old",
        Some("1//agy-old-refresh"),
        Some("old@example.com"),
        None,
        now,
    )
    .unwrap();
    let transport = RecordingTransport::with_antigravity_blob(Some(initial_blob));
    let env = isolated_env(home.path(), data.path(), now, transport.clone());

    // 放置模拟的桌面端 state.vscdb，切换 AGY 钥匙串不得改动它。
    let vscdb_dir = env.antigravity_storage_dirs().into_iter().next().unwrap();
    std::fs::create_dir_all(&vscdb_dir).unwrap();
    let vscdb_path = vscdb_dir.join("state.vscdb");
    std::fs::write(&vscdb_path, b"antigravity-vscdb-sentinel").unwrap();

    let saved_new = import_pasted_at(
        &env.paths.accounts,
        OfficialQuotaProvider::Antigravity,
        r#"{"access_token":"ya29.agy-new","refresh_token":"1//agy-new-refresh","email":"new@example.com"}"#,
        Some("AGY 备用"),
        &env.paths.backoff,
        now,
    )
    .unwrap();

    let switched = switch_account_in(&env, data.path(), &saved_new.saved.saved_id).unwrap();
    assert_eq!(switched.target_path, "keychain://gemini/antigravity");
    assert!(switched.auto_saved_previous);
    assert!(switched.previous_account_id.is_some());
    assert!(switched.note.contains("未改动桌面端 state.vscdb"));
    assert_eq!(
        std::fs::read(&vscdb_path).unwrap(),
        b"antigravity-vscdb-sentinel"
    );

    let blobs = transport.written_antigravity_blobs();
    assert_eq!(blobs.len(), 1);
    let decoded = crate::official_quota::antigravity::parse_keyring_blob(&blobs[0]).unwrap();
    assert_eq!(decoded.access_token.as_deref(), Some("ya29.agy-new"));
    assert_eq!(decoded.refresh_token.as_deref(), Some("1//agy-new-refresh"));
    assert_eq!(decoded.email.as_deref(), Some("new@example.com"));

    // 一键切回上一个 AGY 账号。
    let prev_id = switched.previous_account_id.unwrap();
    let undone = switch_account_in(&env, data.path(), &prev_id).unwrap();
    assert!(!undone.auto_saved_previous);
    let blobs_after = transport.written_antigravity_blobs();
    assert_eq!(blobs_after.len(), 2);
    let restored = crate::official_quota::antigravity::parse_keyring_blob(&blobs_after[1]).unwrap();
    assert_eq!(restored.access_token.as_deref(), Some("ya29.agy-old"));
    assert_eq!(restored.email.as_deref(), Some("old@example.com"));
}
