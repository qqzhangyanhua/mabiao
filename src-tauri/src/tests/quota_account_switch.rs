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

#[test]
fn antigravity_keyring_parses_id_token_email_and_drops_stale_id_token_on_switch() {
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 5, 0, 0).unwrap();
    let old_id_token = jwt(r#"{"sub":"google-old","email":"old-id@gmail.com"}"#);
    let raw_payload = json!({
        "token": {
            "access_token": "ya29.old",
            "refresh_token": "1//old-rt",
            "token_type": "Bearer",
            "expiry": "2026-11-30T06:00:00Z"
        },
        "auth_method": "consumer",
        "id_token": old_id_token
    })
    .to_string();
    let encoded_old = format!(
        "go-keyring-base64:{}",
        base64::engine::general_purpose::STANDARD.encode(raw_payload.as_bytes())
    );

    // 即使旧钥匙串只带 id_token 而没有 email/id_token_email，也应解析出正确邮箱。
    let parsed_old = crate::official_quota::antigravity::parse_keyring_blob(&encoded_old).unwrap();
    assert_eq!(parsed_old.email.as_deref(), Some("old-id@gmail.com"));

    // 切到新账号后应移除上一个账号的 id_token，避免身份错配。
    let encoded_new = crate::official_quota::antigravity::encode_keyring_blob(
        Some(&encoded_old),
        "ya29.new",
        Some("1//new-rt"),
        Some("new@gmail.com"),
        None,
        now,
    )
    .unwrap();
    let b64 = encoded_new.strip_prefix("go-keyring-base64:").unwrap();
    let json_bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .unwrap();
    let written: Value = serde_json::from_slice(&json_bytes).unwrap();
    assert!(written.get("id_token").is_none());
    assert_eq!(
        written.get("id_token_email").and_then(Value::as_str),
        Some("new@gmail.com")
    );
    assert_eq!(
        written.get("auth_method").and_then(Value::as_str),
        Some("consumer")
    );
}

#[test]
fn official_quota_snapshot_marks_has_profile_dir_only_for_profile_dir_accounts() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let profile = tempfile::tempdir().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 5, 0, 0).unwrap();
    let transport = RecordingTransport::new(None);
    let env = isolated_env(home.path(), data.path(), now, transport);

    let saved_profile = save_profile_dir(
        &env.paths.accounts,
        SaveProfileDirAccount {
            id: None,
            provider: "devin".to_string(),
            name: "隔离 Windsurf".to_string(),
            profile_dir: profile.path().to_string_lossy().into_owned(),
        },
        &env.paths.backoff,
    )
    .unwrap();
    let saved_pasted = import_pasted_at(
        &env.paths.accounts,
        OfficialQuotaProvider::Devin,
        "sk-devin-pasted-123456",
        Some("粘贴 Windsurf"),
        &env.paths.backoff,
        now,
    )
    .unwrap();

    let conn = crate::store::open_memory().unwrap();
    let dto = crate::official_quota::snapshot(&conn, &env);
    let profile_row = dto
        .rows
        .iter()
        .find(|row| row.provider == saved_profile.saved_id)
        .expect("profile_dir row");
    let pasted_row = dto
        .rows
        .iter()
        .find(|row| row.provider == saved_pasted.saved.saved_id)
        .expect("pasted row");
    assert!(profile_row.has_profile_dir);
    assert!(!pasted_row.has_profile_dir);
    let serialized_pasted = serde_json::to_string(pasted_row).unwrap();
    assert!(!serialized_pasted.contains("has_profile_dir"));
}

type SwitchHttpHandler = Box<dyn Fn(&HttpRequest) -> Result<HttpResponse, String> + Send + Sync>;

struct HttpSwitchTransport {
    requests: Mutex<Vec<HttpRequest>>,
    handler: SwitchHttpHandler,
}

impl QuotaTransport for HttpSwitchTransport {
    fn http(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        self.requests.lock().unwrap().push(request.clone());
        (self.handler)(request)
    }
}

#[test]
fn codex_claude_and_grok_switch_pre_refresh_expired_tokens_and_record_last_switched_at() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 14, 10, 30, 0).unwrap();
    let fresh_codex_jwt = jwt(r#"{"sub":"user-b","exp":1890000000}"#);
    let fresh_codex_for_closure = fresh_codex_jwt.clone();
    let transport = Arc::new(HttpSwitchTransport {
        requests: Mutex::new(Vec::new()),
        handler: Box::new(move |req| {
            let body = if req.url.contains("openai.com") {
                json!({
                    "access_token": fresh_codex_for_closure,
                    "refresh_token": "rt-codex-rotated",
                    "expires_in": 3600
                })
                .to_string()
            } else if req.url.contains("claude.com") {
                json!({
                    "access_token": "sk-ant-oat01-claude-fresh",
                    "refresh_token": "sk-ant-ort01-claude-rotated",
                    "expires_in": 7200
                })
                .to_string()
            } else if req.url.contains("openid-configuration") {
                json!({
                    "token_endpoint": "https://accounts.x.ai/oauth/token"
                })
                .to_string()
            } else if req.url.contains("accounts.x.ai/oauth/token") {
                json!({
                    "access_token": "grok-tok-fresh",
                    "refresh_token": "grok-rt-rotated",
                    "expires_in": 3600
                })
                .to_string()
            } else {
                return Err(format!("unexpected url: {}", req.url));
            };
            Ok(HttpResponse {
                status: 200,
                headers: vec![("content-type".into(), "application/json".into())],
                body: body.into_bytes(),
            })
        }),
    });
    let env = isolated_env(home.path(), data.path(), now, transport.clone());

    // 1. Codex：已过期 JWT，切换前自动刷新并回写凭证文件与码表密钥。
    let expired_codex_jwt = jwt(r#"{"sub":"user-b","exp":1700000000}"#);
    let codex_pasted = json!({
        "auth_mode": "chatgpt",
        "tokens": {
            "access_token": expired_codex_jwt,
            "refresh_token": "rt-codex-old",
            "account_id": "acct-b"
        }
    })
    .to_string();
    let codex_saved = import_pasted_at(
        &env.paths.accounts,
        OfficialQuotaProvider::Codex,
        &codex_pasted,
        Some("Codex 备用"),
        &env.paths.backoff,
        now,
    )
    .unwrap();
    let codex_switched = switch_account_in(&env, data.path(), &codex_saved.saved.saved_id).unwrap();
    assert!(
        codex_switched.note.contains("切换前已自动续期访问令牌"),
        "note={}",
        codex_switched.note
    );
    assert_eq!(
        codex_usage::load_auth(&env.codex_auth_path())
            .unwrap()
            .access_token,
        fresh_codex_jwt
    );
    let codex_file: Value =
        serde_json::from_str(&std::fs::read_to_string(env.codex_auth_path()).unwrap()).unwrap();
    assert_eq!(
        codex_file
            .pointer("/tokens/refresh_token")
            .and_then(Value::as_str),
        Some("rt-codex-rotated")
    );
    let codex_dto = codex_switched
        .panel
        .accounts
        .iter()
        .find(|item| item.id == codex_saved.saved.saved_id)
        .unwrap();
    assert_eq!(
        codex_dto.last_switched_at.as_deref(),
        Some("2026-12-14T10:30:00+00:00")
    );

    // 2. Claude：expiresAt 已过期，切换前自动刷新并更新 expiresAt。
    let claude_pasted = json!({
        "claudeAiOauth": {
            "accessToken": "sk-ant-oat01-claude-old",
            "refreshToken": "sk-ant-ort01-claude-old",
            "expiresAt": 1_700_000_000_000_i64,
            "scopes": ["user:inference", "user:profile"]
        }
    })
    .to_string();
    let claude_saved = import_pasted_at(
        &env.paths.accounts,
        OfficialQuotaProvider::Claude,
        &claude_pasted,
        Some("Claude 备用"),
        &env.paths.backoff,
        now,
    )
    .unwrap();
    let claude_switched =
        switch_account_in(&env, data.path(), &claude_saved.saved.saved_id).unwrap();
    assert!(claude_switched.note.contains("切换前已自动续期访问令牌"));
    assert_eq!(
        claude_usage::load_access_token_at(&env.claude_credentials_path(), now).unwrap(),
        "sk-ant-oat01-claude-fresh"
    );

    // 3. Grok：expires_at 已过期，切换前自动刷新。
    let grok_pasted = json!({
        "https://auth.x.ai": {
            "access_token": "grok-tok-old",
            "refresh_token": "grok-rt-old",
            "oidc_issuer": "https://accounts.x.ai",
            "oidc_client_id": "grok-cli",
            "user_id": "grok-user-b",
            "expires_at": "2020-01-01T00:00:00Z"
        }
    })
    .to_string();
    let grok_saved = import_pasted_at(
        &env.paths.accounts,
        OfficialQuotaProvider::Grok,
        &grok_pasted,
        Some("Grok 备用"),
        &env.paths.backoff,
        now,
    )
    .unwrap();
    let grok_switched = switch_account_in(&env, data.path(), &grok_saved.saved.saved_id).unwrap();
    assert!(grok_switched.note.contains("切换前已自动续期访问令牌"));
    let grok_session = grok::load_session_at(&env.grok_auth_path(), now).unwrap();
    assert_eq!(grok_session.token, "grok-tok-fresh");
    assert_eq!(
        grok_session
            .refresh
            .as_ref()
            .map(|item| item.refresh_token.as_str()),
        Some("grok-rt-rotated")
    );

    // 快照行也带出 last_switched_at，且密钥文件已回写最新 token。
    let conn = crate::store::open_memory().unwrap();
    let snapshot = crate::official_quota::snapshot(&conn, &env);
    let codex_row = snapshot
        .rows
        .iter()
        .find(|row| row.provider == codex_saved.saved.saved_id)
        .expect("codex row");
    assert_eq!(
        codex_row.last_switched_at.as_deref(),
        Some("2026-12-14T10:30:00+00:00")
    );
    let secrets_text = std::fs::read_to_string(&env.paths.accounts.secrets).unwrap();
    assert!(secrets_text.contains("rt-codex-rotated"));
    assert!(secrets_text.contains("sk-ant-oat01-claude-fresh"));
    assert!(secrets_text.contains("grok-tok-fresh"));
    assert_eq!(transport.requests.lock().unwrap().len(), 4);
}

#[test]
fn switch_aborts_on_rejected_pre_refresh_and_falls_back_when_offline() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 14, 10, 30, 0).unwrap();

    // 现有本机 auth.json 作为哨兵，验证被拒绝时绝不覆盖。
    let codex_auth = home.path().join(".codex/auth.json");
    std::fs::create_dir_all(codex_auth.parent().unwrap()).unwrap();
    std::fs::write(&codex_auth, r#"{"sentinel":"keep-me"}"#).unwrap();

    let rejected_transport = Arc::new(HttpSwitchTransport {
        requests: Mutex::new(Vec::new()),
        handler: Box::new(|_| {
            Ok(HttpResponse {
                status: 400,
                headers: vec![("content-type".into(), "application/json".into())],
                body: br#"{"error":"invalid_grant"}"#.to_vec(),
            })
        }),
    });
    let env_rejected = isolated_env(home.path(), data.path(), now, rejected_transport);
    let expired_jwt = jwt(r#"{"sub":"user-revoked","exp":1700000000}"#);
    let pasted = json!({
        "auth_mode": "chatgpt",
        "tokens": {
            "access_token": expired_jwt,
            "refresh_token": "rt-revoked",
            "account_id": "acct-revoked"
        }
    })
    .to_string();
    let saved = import_pasted_at(
        &env_rejected.paths.accounts,
        OfficialQuotaProvider::Codex,
        &pasted,
        Some("已吊销号"),
        &env_rejected.paths.backoff,
        now,
    )
    .unwrap();

    let err = switch_account_in(&env_rejected, data.path(), &saved.saved.saved_id).unwrap_err();
    assert!(err.contains("登录已失效"), "err={err}");
    assert_eq!(
        std::fs::read_to_string(&codex_auth).unwrap(),
        r#"{"sentinel":"keep-me"}"#
    );

    // 离线网络异常时，只要目标已有 access_token，仍允许回落继续完成离线切号。
    let offline_transport = Arc::new(HttpSwitchTransport {
        requests: Mutex::new(Vec::new()),
        handler: Box::new(|_| Err("network unreachable".to_string())),
    });
    let env_offline = isolated_env(home.path(), data.path(), now, offline_transport);
    let switched = switch_account_in(&env_offline, data.path(), &saved.saved.saved_id).unwrap();
    assert!(!switched.note.contains("切换前已自动续期访问令牌"));
    assert_eq!(
        codex_usage::load_auth(&codex_auth).unwrap().access_token,
        expired_jwt
    );
}

struct SyncTestTransport {
    antigravity_blob: Mutex<Option<String>>,
    antigravity_writes: Mutex<Vec<String>>,
    antigravity_write_error: Option<String>,
    claude_keychain: Mutex<Option<String>>,
    claude_writes: Mutex<Vec<(String, String)>>,
    claude_write_result: Result<bool, String>,
}

impl QuotaTransport for SyncTestTransport {
    fn http(&self, _request: &HttpRequest) -> Result<HttpResponse, String> {
        Err("unexpected network call in sync test".to_string())
    }

    fn antigravity_keychain_blob(&self) -> Option<String> {
        self.antigravity_blob.lock().unwrap().clone()
    }

    fn write_antigravity_keychain_blob(&self, blob: &str) -> Result<(), String> {
        if let Some(error) = &self.antigravity_write_error {
            return Err(error.clone());
        }
        self.antigravity_writes
            .lock()
            .unwrap()
            .push(blob.to_string());
        *self.antigravity_blob.lock().unwrap() = Some(blob.to_string());
        Ok(())
    }

    fn claude_keychain_credentials(&self, _service: &str) -> Option<String> {
        self.claude_keychain.lock().unwrap().clone()
    }

    fn write_claude_keychain_credentials(
        &self,
        service: &str,
        payload_json: &str,
    ) -> Result<bool, String> {
        match &self.claude_write_result {
            Ok(synced) => {
                if *synced {
                    self.claude_writes
                        .lock()
                        .unwrap()
                        .push((service.to_string(), payload_json.to_string()));
                    *self.claude_keychain.lock().unwrap() = Some(payload_json.to_string());
                }
                Ok(*synced)
            }
            Err(error) => Err(error.clone()),
        }
    }
}

#[test]
fn antigravity_switch_syncs_existing_fallback_token_files_and_supports_fallback_only_env() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 17, 4, 0, 0).unwrap();

    // 1. 白名单边界：仅允许 ~/.gemini/ 下确切两处回退文件，其余路径一律拒绝。
    let jetski = home.path().join(".gemini/jetski-standalone-oauth-token");
    let agy_cli = home
        .path()
        .join(".gemini/antigravity-cli/antigravity-oauth-token");
    assert!(user_files::is_allowed_quota_auth_path(&jetski));
    assert!(user_files::is_allowed_quota_auth_path(&agy_cli));
    assert!(!user_files::is_allowed_quota_auth_path(
        &home.path().join(".gemini/other-token")
    ));
    assert!(!user_files::is_allowed_quota_auth_path(
        &home.path().join("tmp/jetski-standalone-oauth-token")
    ));
    assert!(!user_files::is_allowed_quota_auth_path(
        &home
            .path()
            .join(".gemini/../.gemini/jetski-standalone-oauth-token")
    ));

    // 准备两份已存在的回退文件（扁平 JSON + 嵌套 token JSON）以及只读 state.vscdb 哨兵。
    std::fs::create_dir_all(agy_cli.parent().unwrap()).unwrap();
    let stale_id_token = jwt(r#"{"sub":"old-sub","email":"old@gmail.com"}"#);
    std::fs::write(
        &jetski,
        json!({
            "access_token": "ya29.old-flat",
            "refresh_token": "1//old-flat-rt",
            "id_token": stale_id_token,
            "extra_flag": true
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        &agy_cli,
        json!({
            "token": {
                "access_token": "ya29.old-nested",
                "refresh_token": "1//old-nested-rt"
            },
            "auth_method": "consumer",
            "id_token": stale_id_token
        })
        .to_string(),
    )
    .unwrap();

    let transport = Arc::new(SyncTestTransport {
        antigravity_blob: Mutex::new(None),
        antigravity_writes: Mutex::new(Vec::new()),
        antigravity_write_error: None,
        claude_keychain: Mutex::new(None),
        claude_writes: Mutex::new(Vec::new()),
        claude_write_result: Ok(false),
    });
    let env = isolated_env(home.path(), data.path(), now, transport.clone());
    let vscdb_dir = env.antigravity_storage_dirs().into_iter().next().unwrap();
    std::fs::create_dir_all(&vscdb_dir).unwrap();
    let vscdb_path = vscdb_dir.join("state.vscdb");
    std::fs::write(&vscdb_path, b"keep-vscdb").unwrap();

    let saved = import_pasted_at(
        &env.paths.accounts,
        OfficialQuotaProvider::Antigravity,
        r#"{"access_token":"ya29.new-synced","refresh_token":"1//new-rt","email":"new@gmail.com"}"#,
        Some("AGY 新号"),
        &env.paths.backoff,
        now,
    )
    .unwrap();

    let switched = switch_account_in(&env, data.path(), &saved.saved.saved_id).unwrap();
    assert_eq!(switched.target_path, "keychain://gemini/antigravity");
    assert!(switched.backed_up_original);
    assert!(switched.note.contains("已同步更新 2 个本地回退凭据文件"));
    assert!(switched.note.contains("未改动桌面端 state.vscdb"));
    assert_eq!(std::fs::read(&vscdb_path).unwrap(), b"keep-vscdb");
    assert_eq!(transport.antigravity_writes.lock().unwrap().len(), 1);

    // 扁平 JSON 保持原格式、保留 extra_flag、更新令牌并清掉旧 id_token。
    let flat: Value = serde_json::from_str(&std::fs::read_to_string(&jetski).unwrap()).unwrap();
    assert_eq!(
        flat.get("access_token").and_then(Value::as_str),
        Some("ya29.new-synced")
    );
    assert_eq!(
        flat.get("refresh_token").and_then(Value::as_str),
        Some("1//new-rt")
    );
    assert_eq!(flat.get("extra_flag").and_then(Value::as_bool), Some(true));
    assert!(flat.get("id_token").is_none());

    // 嵌套 token JSON 保持嵌套结构、保留 auth_method 并清掉旧 id_token。
    let nested: Value = serde_json::from_str(&std::fs::read_to_string(&agy_cli).unwrap()).unwrap();
    assert_eq!(
        nested
            .pointer("/token/access_token")
            .and_then(Value::as_str),
        Some("ya29.new-synced")
    );
    assert_eq!(
        nested.get("auth_method").and_then(Value::as_str),
        Some("consumer")
    );
    assert!(nested.get("id_token").is_none());

    // 2. 无系统钥匙串（例如无头 Linux）但存在本地回退文件时，切号降级写回退文件成功，且可被读回。
    let headless_transport = Arc::new(SyncTestTransport {
        antigravity_blob: Mutex::new(None),
        antigravity_writes: Mutex::new(Vec::new()),
        antigravity_write_error: Some("secret-tool 不可用".to_string()),
        claude_keychain: Mutex::new(None),
        claude_writes: Mutex::new(Vec::new()),
        claude_write_result: Ok(false),
    });
    let env_headless = isolated_env(home.path(), data.path(), now, headless_transport);
    let saved_second = import_pasted_at(
        &env_headless.paths.accounts,
        OfficialQuotaProvider::Antigravity,
        r#"{"access_token":"ya29.headless-2","refresh_token":"1//headless-rt","email":"headless@gmail.com"}"#,
        Some("AGY 无头号"),
        &env_headless.paths.backoff,
        now,
    )
    .unwrap();
    let headless_switched =
        switch_account_in(&env_headless, data.path(), &saved_second.saved.saved_id).unwrap();
    assert!(headless_switched.note.contains("本地回退凭据文件"));
    assert!(headless_switched.note.contains("secret-tool 不可用"));
    let reloaded = crate::official_quota::antigravity::load_local_tokens_in(&env_headless).unwrap();
    assert_eq!(reloaded.access_token.as_deref(), Some("ya29.headless-2"));
}

#[test]
fn claude_switch_syncs_keychain_preserves_mcp_oauth_and_handles_custom_config_dir() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 17, 4, 0, 0).unwrap();

    // 默认目录 vs 自定义 CLAUDE_CONFIG_DIR 的 macOS 钥匙串 service 名。
    let default_path = home.path().join(".claude/.credentials.json");
    assert_eq!(
        claude_usage::keychain_service_name(&default_path, home.path()),
        "Claude Code-credentials"
    );
    let custom_path = home.path().join("custom-claude/.credentials.json");
    let custom_service = claude_usage::keychain_service_name(&custom_path, home.path());
    assert!(custom_service.starts_with("Claude Code-credentials-"));
    assert_eq!(custom_service.len(), "Claude Code-credentials-".len() + 8);

    // 现有 .credentials.json 与十六进制编码的钥匙串里都带有 mcpOAuth，切号后两边都必须保留。
    std::fs::create_dir_all(default_path.parent().unwrap()).unwrap();
    std::fs::write(
        &default_path,
        json!({
            "mcpOAuth": { "linear": { "accessToken": "mcp-file-tok" } },
            "claudeAiOauth": { "accessToken": "sk-ant-oat01-old" }
        })
        .to_string(),
    )
    .unwrap();
    let existing_keychain_json = json!({
        "mcpOAuth": { "github": { "accessToken": "mcp-kc-tok" } },
        "claudeAiOauth": { "accessToken": "sk-ant-oat01-old" }
    })
    .to_string();
    let existing_keychain_hex = claude_usage::encode_hex(existing_keychain_json.as_bytes());

    let transport_ok = Arc::new(SyncTestTransport {
        antigravity_blob: Mutex::new(None),
        antigravity_writes: Mutex::new(Vec::new()),
        antigravity_write_error: None,
        claude_keychain: Mutex::new(Some(existing_keychain_hex)),
        claude_writes: Mutex::new(Vec::new()),
        claude_write_result: Ok(true),
    });
    let env_ok = isolated_env(home.path(), data.path(), now, transport_ok.clone());

    let claude_json = json!({
        "claudeAiOauth": {
            "accessToken": "sk-ant-oat01-new",
            "refreshToken": "sk-ant-ort01-new",
            "expiresAt": 1_890_000_000_000_i64,
            "scopes": ["user:inference", "user:profile"],
            "subscriptionType": "max"
        }
    })
    .to_string();
    let saved = import_pasted_at(
        &env_ok.paths.accounts,
        OfficialQuotaProvider::Claude,
        &claude_json,
        Some("Claude Max"),
        &env_ok.paths.backoff,
        now,
    )
    .unwrap();

    let switched = switch_account_in(&env_ok, data.path(), &saved.saved.saved_id).unwrap();
    assert!(
        switched.note.contains("凭证文件与 macOS 钥匙串同步切换"),
        "note={}",
        switched.note
    );

    let file_value: Value =
        serde_json::from_str(&std::fs::read_to_string(&default_path).unwrap()).unwrap();
    assert_eq!(
        file_value
            .pointer("/mcpOAuth/linear/accessToken")
            .and_then(Value::as_str),
        Some("mcp-file-tok")
    );
    assert_eq!(
        file_value
            .pointer("/claudeAiOauth/accessToken")
            .and_then(Value::as_str),
        Some("sk-ant-oat01-new")
    );

    let kc_writes = transport_ok.claude_writes.lock().unwrap();
    assert_eq!(kc_writes.len(), 1);
    assert_eq!(kc_writes[0].0, "Claude Code-credentials");
    let kc_value: Value = serde_json::from_str(&kc_writes[0].1).unwrap();
    assert_eq!(
        kc_value
            .pointer("/mcpOAuth/github/accessToken")
            .and_then(Value::as_str),
        Some("mcp-kc-tok")
    );
    assert_eq!(
        kc_value
            .pointer("/claudeAiOauth/accessToken")
            .and_then(Value::as_str),
        Some("sk-ant-oat01-new")
    );

    // 钥匙串写入失败时文件切换仍成功，并在提示中明示钥匙串未同步原因。
    let transport_err = Arc::new(SyncTestTransport {
        antigravity_blob: Mutex::new(None),
        antigravity_writes: Mutex::new(Vec::new()),
        antigravity_write_error: None,
        claude_keychain: Mutex::new(None),
        claude_writes: Mutex::new(Vec::new()),
        claude_write_result: Err("登录钥匙串已锁定".to_string()),
    });
    let env_err = isolated_env(home.path(), data.path(), now, transport_err);
    let switched_err = switch_account_in(&env_err, data.path(), &saved.saved.saved_id).unwrap();
    assert!(switched_err.note.contains("macOS 钥匙串同步未完成"));
    assert!(switched_err.note.contains("登录钥匙串已锁定"));
}

struct SlottedAntigravityTransport {
    legacy_blob: Mutex<Option<String>>,
    unified_blob: Mutex<Option<String>>,
    legacy_writes: Mutex<Vec<String>>,
    unified_writes: Mutex<Vec<String>>,
    legacy_write_error: Option<String>,
    unified_write_error: Option<String>,
    /// 为 true 时写入返回 Ok(()) 但不更新可读值，模拟钥匙串静音截断/权限拒绝回读或被外部立即覆写。
    drop_readback_update: bool,
}

impl SlottedAntigravityTransport {
    fn new(legacy: Option<String>, unified: Option<String>) -> Arc<Self> {
        Arc::new(Self {
            legacy_blob: Mutex::new(legacy),
            unified_blob: Mutex::new(unified),
            legacy_writes: Mutex::new(Vec::new()),
            unified_writes: Mutex::new(Vec::new()),
            legacy_write_error: None,
            unified_write_error: None,
            drop_readback_update: false,
        })
    }
}

impl QuotaTransport for SlottedAntigravityTransport {
    fn http(&self, _request: &HttpRequest) -> Result<HttpResponse, String> {
        Err("unexpected network call in slotted antigravity test".to_string())
    }

    fn antigravity_keychain_blob_for(
        &self,
        slot: crate::official_quota::antigravity::KeyringSlot,
    ) -> Option<String> {
        match slot {
            crate::official_quota::antigravity::KeyringSlot::Legacy => {
                self.legacy_blob.lock().unwrap().clone()
            }
            crate::official_quota::antigravity::KeyringSlot::Unified => {
                self.unified_blob.lock().unwrap().clone()
            }
        }
    }

    fn write_antigravity_keychain_blob_for(
        &self,
        slot: crate::official_quota::antigravity::KeyringSlot,
        blob: &str,
    ) -> Result<(), String> {
        match slot {
            crate::official_quota::antigravity::KeyringSlot::Legacy => {
                if let Some(error) = &self.legacy_write_error {
                    return Err(error.clone());
                }
                self.legacy_writes.lock().unwrap().push(blob.to_string());
                if !self.drop_readback_update {
                    *self.legacy_blob.lock().unwrap() = Some(blob.to_string());
                }
                Ok(())
            }
            crate::official_quota::antigravity::KeyringSlot::Unified => {
                if let Some(error) = &self.unified_write_error {
                    return Err(error.clone());
                }
                self.unified_writes.lock().unwrap().push(blob.to_string());
                if !self.drop_readback_update {
                    *self.unified_blob.lock().unwrap() = Some(blob.to_string());
                }
                Ok(())
            }
        }
    }
}

#[test]
fn antigravity_switch_rejects_readback_mismatch_and_blocks_downgrade_when_keychain_exists() {
    use crate::official_quota::antigravity;

    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 17, 9, 0, 0).unwrap();

    let jetski = home.path().join(".gemini/jetski-standalone-oauth-token");
    std::fs::create_dir_all(jetski.parent().unwrap()).unwrap();
    let initial_file = json!({
        "access_token": "ya29.old-file",
        "refresh_token": "1//old-file-rt",
        "email": "old@gmail.com"
    })
    .to_string();
    std::fs::write(&jetski, &initial_file).unwrap();

    let old_blob = antigravity::encode_keyring_blob(
        None,
        "ya29.old-kc",
        Some("1//old-kc-rt"),
        Some("old@gmail.com"),
        None,
        now,
    )
    .unwrap();

    // 1. 写入返回 Ok，但回读仍返回旧账号（模拟 ACL 错配/同名条目遮蔽/外部覆写）→ 必须报错，不得改回退文件。
    let stale_readback = Arc::new(SlottedAntigravityTransport {
        legacy_blob: Mutex::new(Some(old_blob.clone())),
        unified_blob: Mutex::new(None),
        legacy_writes: Mutex::new(Vec::new()),
        unified_writes: Mutex::new(Vec::new()),
        legacy_write_error: None,
        unified_write_error: None,
        drop_readback_update: true,
    });
    let env_stale = isolated_env(home.path(), data.path(), now, stale_readback);
    let saved = import_pasted_at(
        &env_stale.paths.accounts,
        OfficialQuotaProvider::Antigravity,
        r#"{"access_token":"ya29.new-target","refresh_token":"1//new-target-rt","email":"new@gmail.com"}"#,
        Some("AGY 新号"),
        &env_stale.paths.backoff,
        now,
    )
    .unwrap();

    let err_stale = switch_account_in(&env_stale, data.path(), &saved.saved.saved_id).unwrap_err();
    assert!(err_stale.contains("回读校验不一致"), "err={err_stale}");
    assert_eq!(std::fs::read_to_string(&jetski).unwrap(), initial_file);

    // 2. 写入返回 Ok，但回读返回 None（模拟读钥匙串被拒或超时）→ 必须报错，不得降级为回退文件假成功。
    let empty_readback = Arc::new(SlottedAntigravityTransport {
        legacy_blob: Mutex::new(None),
        unified_blob: Mutex::new(None),
        legacy_writes: Mutex::new(Vec::new()),
        unified_writes: Mutex::new(Vec::new()),
        legacy_write_error: None,
        unified_write_error: None,
        drop_readback_update: true,
    });
    let env_empty = isolated_env(home.path(), data.path(), now, empty_readback);
    let err_empty = switch_account_in(&env_empty, data.path(), &saved.saved.saved_id).unwrap_err();
    assert!(err_empty.contains("无法回读校验"), "err={err_empty}");
    assert_eq!(std::fs::read_to_string(&jetski).unwrap(), initial_file);

    // 3. 钥匙串已有活跃登录态且写入失败 → 即使存在本地回退文件也不得降级假成功（否则读回仍会优先命中旧钥匙串）。
    let locked_existing = Arc::new(SlottedAntigravityTransport {
        legacy_blob: Mutex::new(Some(old_blob)),
        unified_blob: Mutex::new(None),
        legacy_writes: Mutex::new(Vec::new()),
        unified_writes: Mutex::new(Vec::new()),
        legacy_write_error: Some("登录钥匙串已锁定".to_string()),
        unified_write_error: None,
        drop_readback_update: false,
    });
    let env_locked = isolated_env(home.path(), data.path(), now, locked_existing);
    let err_locked =
        switch_account_in(&env_locked, data.path(), &saved.saved.saved_id).unwrap_err();
    assert!(err_locked.contains("登录钥匙串已锁定"), "err={err_locked}");
    assert_eq!(std::fs::read_to_string(&jetski).unwrap(), initial_file);
}

#[test]
fn antigravity_unified_slot_discovery_switch_syncs_keychain_and_fallback_files() {
    use crate::official_quota::antigravity::{self, KeyringSlot};

    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 17, 9, 30, 0).unwrap();

    // 白名单允许精确的 antigravity-oauth-token-unified，拒绝越权路径。
    let unified_cli = home
        .path()
        .join(".gemini/antigravity-cli/antigravity-oauth-token-unified");
    assert!(user_files::is_allowed_quota_auth_path(&unified_cli));
    assert!(!user_files::is_allowed_quota_auth_path(
        &home.path().join(".gemini/antigravity-oauth-token-unified")
    ));

    let legacy_blob = antigravity::encode_keyring_blob_for_slot(
        KeyringSlot::Legacy,
        None,
        "ya29.legacy-old",
        Some("1//legacy-old-rt"),
        Some("legacy@gmail.com"),
        None,
        now,
    )
    .unwrap();
    let unified_blob = antigravity::encode_keyring_blob_for_slot(
        KeyringSlot::Unified,
        None,
        "ya29.unified-old",
        Some("1//unified-old-rt"),
        Some("unified-old@gmail.com"),
        None,
        now,
    )
    .unwrap();

    let transport = SlottedAntigravityTransport::new(Some(legacy_blob.clone()), Some(unified_blob));
    let env = isolated_env(home.path(), data.path(), now, transport.clone());

    // 未开启 unified 标记文件时，即使 unified 钥匙串有旧条目也只读 legacy 槽位。
    assert_eq!(env.antigravity_active_keyring_slot(), KeyringSlot::Legacy);
    let legacy_tokens = antigravity::load_local_tokens_in(&env).unwrap();
    assert_eq!(legacy_tokens.email.as_deref(), Some("legacy@gmail.com"));

    // 写入 ~/.gemini/antigravity-unified-session 后切到 unified 槽位；AGY_UNIFIED_LOGIN=0 可显式关闭。
    let unified_flag = home.path().join(".gemini/antigravity-unified-session");
    std::fs::create_dir_all(unified_flag.parent().unwrap()).unwrap();
    std::fs::write(&unified_flag, b"").unwrap();
    assert_eq!(env.antigravity_active_keyring_slot(), KeyringSlot::Unified);
    let unified_tokens = antigravity::load_local_tokens_in(&env).unwrap();
    assert_eq!(
        unified_tokens.email.as_deref(),
        Some("unified-old@gmail.com")
    );
    let env_disabled = env.clone().with_antigravity_unified_login_enabled(false);
    assert_eq!(
        env_disabled.antigravity_active_keyring_slot(),
        KeyringSlot::Legacy
    );
    assert_eq!(
        antigravity::load_local_tokens_in(&env_disabled)
            .unwrap()
            .email
            .as_deref(),
        Some("legacy@gmail.com")
    );

    // 准备三处已存在的回退文件与只读 state.vscdb 哨兵，在 unified 模式下执行切号。
    let jetski = home.path().join(".gemini/jetski-standalone-oauth-token");
    let legacy_cli = home
        .path()
        .join(".gemini/antigravity-cli/antigravity-oauth-token");
    std::fs::create_dir_all(legacy_cli.parent().unwrap()).unwrap();
    std::fs::write(
        &unified_cli,
        json!({"access_token":"ya29.old-ufile","refresh_token":"1//old-ufile"}).to_string(),
    )
    .unwrap();
    std::fs::write(
        &jetski,
        json!({"access_token":"ya29.old-j","refresh_token":"1//old-j"}).to_string(),
    )
    .unwrap();
    std::fs::write(
        &legacy_cli,
        json!({"token":{"access_token":"ya29.old-c","refresh_token":"1//old-c"}}).to_string(),
    )
    .unwrap();
    let vscdb_dir = env.antigravity_storage_dirs().into_iter().next().unwrap();
    std::fs::create_dir_all(&vscdb_dir).unwrap();
    let vscdb_path = vscdb_dir.join("state.vscdb");
    std::fs::write(&vscdb_path, b"keep-vscdb-unified").unwrap();

    let saved = import_pasted_at(
        &env.paths.accounts,
        OfficialQuotaProvider::Antigravity,
        r#"{"access_token":"ya29.unified-new","refresh_token":"1//unified-new-rt","email":"unified-new@gmail.com"}"#,
        Some("AGY Unified 新号"),
        &env.paths.backoff,
        now,
    )
    .unwrap();

    let switched = switch_account_in(&env, data.path(), &saved.saved.saved_id).unwrap();
    assert_eq!(
        switched.target_path,
        "keychain://gemini/antigravity-unified"
    );
    assert!(switched.auto_saved_previous);
    assert!(
        switched.note.contains("unified 槽位"),
        "note={}",
        switched.note
    );
    assert!(
        switched.note.contains("已同步更新 legacy 钥匙串槽位"),
        "note={}",
        switched.note
    );
    assert!(
        switched.note.contains("已同步更新 3 个本地回退凭据文件"),
        "note={}",
        switched.note
    );
    assert!(switched.note.contains("未改动桌面端 state.vscdb"));
    assert_eq!(std::fs::read(&vscdb_path).unwrap(), b"keep-vscdb-unified");

    // 校验 unified 与 legacy 两个钥匙串槽位均已更新且 unified 标记正确区分。
    let written_unified = transport.unified_blob.lock().unwrap().clone().unwrap();
    let unified_b64 = written_unified.strip_prefix("go-keyring-base64:").unwrap();
    let unified_json: Value = serde_json::from_slice(
        &base64::engine::general_purpose::STANDARD
            .decode(unified_b64)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        unified_json.get("unified").and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        unified_json
            .pointer("/token/access_token")
            .and_then(Value::as_str),
        Some("ya29.unified-new")
    );
    assert_eq!(
        unified_json.get("id_token_email").and_then(Value::as_str),
        Some("unified-new@gmail.com")
    );

    let written_legacy = transport.legacy_blob.lock().unwrap().clone().unwrap();
    let legacy_b64 = written_legacy.strip_prefix("go-keyring-base64:").unwrap();
    let legacy_json: Value = serde_json::from_slice(
        &base64::engine::general_purpose::STANDARD
            .decode(legacy_b64)
            .unwrap(),
    )
    .unwrap();
    assert!(legacy_json.get("unified").is_none());
    assert_eq!(
        legacy_json
            .pointer("/token/access_token")
            .and_then(Value::as_str),
        Some("ya29.unified-new")
    );

    // antigravity-oauth-token-unified 必须写成嵌套 StoredToken + unified: true 格式。
    let unified_file_json: Value =
        serde_json::from_str(&std::fs::read_to_string(&unified_cli).unwrap()).unwrap();
    assert_eq!(
        unified_file_json.get("unified").and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        unified_file_json
            .pointer("/token/access_token")
            .and_then(Value::as_str),
        Some("ya29.unified-new")
    );
    assert_eq!(
        antigravity::load_local_tokens_in(&env)
            .unwrap()
            .email
            .as_deref(),
        Some("unified-new@gmail.com")
    );

    // 纯文件宿主（antigravity-oauth-token-unified-session + 无 unified 钥匙串，即使有旧 legacy 钥匙串）：
    // 读取与降级切号优先命中 antigravity-oauth-token-unified，不被旧 legacy 钥匙串遮蔽。
    std::fs::remove_file(&unified_flag).unwrap();
    let file_host_flag = home
        .path()
        .join(".gemini/antigravity-cli/antigravity-oauth-token-unified-session");
    std::fs::write(&file_host_flag, b"").unwrap();
    let file_host_transport = Arc::new(SlottedAntigravityTransport {
        legacy_blob: Mutex::new(Some(legacy_blob)),
        unified_blob: Mutex::new(None),
        legacy_writes: Mutex::new(Vec::new()),
        unified_writes: Mutex::new(Vec::new()),
        legacy_write_error: Some("secret-tool 不可用".to_string()),
        unified_write_error: Some("secret-tool 不可用".to_string()),
        drop_readback_update: false,
    });
    let env_file_host = isolated_env(home.path(), data.path(), now, file_host_transport);
    assert_eq!(
        antigravity::load_local_tokens_in(&env_file_host)
            .unwrap()
            .email
            .as_deref(),
        Some("unified-new@gmail.com")
    );
    let saved_file_next = import_pasted_at(
        &env_file_host.paths.accounts,
        OfficialQuotaProvider::Antigravity,
        r#"{"access_token":"ya29.file-host-next","refresh_token":"1//file-host-next-rt","email":"file-next@gmail.com"}"#,
        Some("AGY 文件宿主号"),
        &env_file_host.paths.backoff,
        now,
    )
    .unwrap();
    let file_switched =
        switch_account_in(&env_file_host, data.path(), &saved_file_next.saved.saved_id).unwrap();
    assert!(file_switched.note.contains("本地回退凭据文件"));
    assert_eq!(
        antigravity::load_local_tokens_in(&env_file_host)
            .unwrap()
            .email
            .as_deref(),
        Some("file-next@gmail.com")
    );
}
