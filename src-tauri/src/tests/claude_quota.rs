use crate::official_quota;

#[test]
fn claude_statusline_parses_rate_limits_and_rejects_leaked_epoch() {
    let raw = r#"{
        "rate_limits": {
            "five_hour": { "used_percentage": 23.5, "resets_at": 1738425600 },
            "seven_day": { "used_percentage": 41.2, "resets_at": 1738857600 }
        }
    }"#;
    let (windows, _) = official_quota::claude::parse_statusline(raw).unwrap();
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].kind, "session_5h");
    assert_eq!(windows[0].used_percent, Some(23.5));
    assert_eq!(windows[1].kind, "weekly");

    let leaked = r#"{
        "rate_limits": {
            "five_hour": { "used_percentage": 1776950400, "resets_at": 1776950400 }
        }
    }"#;
    assert!(official_quota::claude::parse_statusline(leaked).is_err());
}

#[test]
fn claude_hook_refuses_to_overwrite_existing_status_line() {
    let dir = tempfile::tempdir().unwrap();
    let env = crate::scan_paths::ScanEnv::new(dir.path());
    let path = env.claude_hook_settings_path();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        r#"{"statusLine":{"type":"command","command":"echo old"}}"#,
    )
    .unwrap();
    let preview = official_quota::hook::apply(
        &env,
        dir.path(),
        &path,
        "\"/app\" statusline",
        crate::user_files::observe_mtime(&path).unwrap().as_deref(),
    )
    .unwrap();
    assert!(preview.conflict);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("echo old"));
}

#[test]
fn claude_hook_writes_when_status_line_missing() {
    let dir = tempfile::tempdir().unwrap();
    let env = crate::scan_paths::ScanEnv::new(dir.path());
    let path = env.claude_hook_settings_path();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{}").unwrap();
    let preview = official_quota::hook::apply(
        &env,
        dir.path(),
        &path,
        "\"/app\" statusline",
        crate::user_files::observe_mtime(&path).unwrap().as_deref(),
    )
    .unwrap();
    assert!(!preview.conflict);
    assert!(preview.already_configured);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("statusline"));
    let backups = dir
        .path()
        .join("claude-hook-backups/.claude__settings.json");
    let backup = std::fs::read_dir(backups)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), "{}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(backup).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    assert!(!crate::user_files::is_allowed(dir.path(), &path));
    assert!(
        official_quota::hook::apply(&env, dir.path(), &path, "new", None)
            .unwrap_err()
            .contains("外部被修改")
    );
}

#[test]
fn claude_separated_quota_account_refreshes_expired_token_into_secret_store_without_touching_client_file(
) {
    use crate::domain::OfficialQuotaProvider;
    use crate::official_quota::accounts::{self, QuotaAccountPaths};
    use crate::official_quota::{FetchTarget, QuotaEnv, QuotaPaths, QuotaTarget};
    use crate::scan_paths::ScanEnv;
    use crate::test_support::http_stub::{self, Reply};

    let now = chrono::DateTime::parse_from_rfc3339("2026-09-10T12:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let app = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    let cred_path = source.path().join(".credentials.json");
    let initial_cred = r#"{"claudeAiOauth":{"accessToken":"sk-ant-oat01-EXPIRED-1234","refreshToken":"sk-ant-ort01-REFRESH-OLD","scopes":["user:profile"],"expiresAt":1000}}"#;
    std::fs::write(&cred_path, initial_cred).unwrap();
    let before_bytes = std::fs::read(&cred_path).unwrap();

    let acct_paths = QuotaAccountPaths::in_dir(app.path());
    let backoff_path = app.path().join("official_quota_backoff.json");
    let saved = accounts::import_local_login_at(
        &acct_paths,
        OfficialQuotaProvider::Claude,
        source.path(),
        &backoff_path,
        now,
    )
    .expect("含 refreshToken 的已过期 Claude 登录态也应能导入为额度账号");

    let stub = http_stub::serve(vec![
        Reply {
            status: 200,
            body: r#"{"access_token":"sk-ant-oat01-FRESH-9999","refresh_token":"sk-ant-ort01-REFRESH-NEW","expires_in":28800}"#.to_string(),
            location: None,
        },
        Reply {
            status: 200,
            body: r#"{"five_hour":{"utilization":34.0,"resets_at":"2026-09-10T17:00:00Z"}}"#
                .to_string(),
            location: None,
        },
    ]);

    let resolved = accounts::load_resolved(&acct_paths);
    let targets = official_quota::targets_for_fetch(&[], &resolved, &[]);
    let FetchTarget::Account(target) = targets
        .into_iter()
        .find(|target| target.quota_id() == saved.saved_id)
        .expect("已分离的 Claude 额度账号应进入后台自动取数目标")
    else {
        panic!("expected Account target");
    };
    assert!(
        target.refresh.is_some(),
        "带 refresh_token 的 Claude 账号应支持后台自动续期"
    );

    let home = tempfile::tempdir().unwrap();
    let env = QuotaEnv::isolated(
        ScanEnv::new(home.path()),
        QuotaPaths::in_dir(app.path()),
        now,
    )
    .with_quota_base(Some(stub.base_url.clone()));

    let snap = accounts::fetch_managed_account_in(&env, &target).unwrap();
    assert_eq!(snap.windows.len(), 1);
    assert_eq!(snap.windows[0].used_percent, Some(34.0));

    let captured = stub.captured.lock().unwrap();
    assert_eq!(captured.len(), 2);
    assert!(captured[0].request_line.contains("POST /v1/oauth/token"));
    assert!(captured[0]
        .headers
        .to_ascii_lowercase()
        .contains("content-type: application/json"));
    let token_req: serde_json::Value = serde_json::from_str(&captured[0].body).unwrap();
    assert_eq!(token_req["grant_type"], "refresh_token");
    assert_eq!(token_req["refresh_token"], "sk-ant-ort01-REFRESH-OLD");
    assert_eq!(
        token_req["client_id"],
        "9d1c250a-e61b-44d9-88ed-5944d1962f5e"
    );
    assert!(captured[1].request_line.contains("GET /api/oauth/usage"));
    assert!(captured[1]
        .headers
        .contains("Bearer sk-ant-oat01-FRESH-9999"));

    // 续期后的令牌只写回应用自有 0600 凭证存储，绝不碰客户端 .credentials.json
    assert_eq!(std::fs::read(&cred_path).unwrap(), before_bytes);
    let reloaded = accounts::load_resolved(&acct_paths);
    let secret = reloaded[0].secret.as_ref().unwrap();
    assert_eq!(secret.access_token, "sk-ant-oat01-FRESH-9999");
    assert_eq!(
        secret.refresh_token.as_deref(),
        Some("sk-ant-ort01-REFRESH-NEW")
    );
    assert_eq!(
        secret.access_expires_at.as_deref(),
        Some("2026-09-10T20:00:00+00:00")
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&acct_paths.secrets)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}

#[test]
fn claude_separated_quota_account_maps_rejected_refresh_to_login_expired() {
    use crate::domain::OfficialQuotaProvider;
    use crate::official_quota::accounts::{self, QuotaAccountPaths};
    use crate::official_quota::{FetchTarget, QuotaEnv, QuotaPaths, QuotaTarget};
    use crate::scan_paths::ScanEnv;
    use crate::test_support::http_stub::{self, Reply};

    let now = chrono::DateTime::parse_from_rfc3339("2026-09-10T12:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let app = tempfile::tempdir().unwrap();
    let acct_paths = QuotaAccountPaths::in_dir(app.path());
    let backoff_path = app.path().join("official_quota_backoff.json");
    let pasted = accounts::import_pasted_at(
        &acct_paths,
        OfficialQuotaProvider::Claude,
        r#"{"claudeAiOauth":{"accessToken":"sk-ant-oat01-EXPIRED-1234","refreshToken":"sk-ant-ort01-REVOKED","scopes":["user:profile"],"expiresAt":1000}}"#,
        Some("工作号"),
        &backoff_path,
        now,
    )
    .unwrap();

    let stub = http_stub::serve(vec![Reply {
        status: 400,
        body: r#"{"error":"invalid_grant"}"#.to_string(),
        location: None,
    }]);

    let resolved = accounts::load_resolved(&acct_paths);
    let targets = official_quota::targets_for_fetch(&[], &resolved, &[]);
    let FetchTarget::Account(target) = targets
        .into_iter()
        .find(|target| target.quota_id() == pasted.saved.saved_id)
        .unwrap()
    else {
        panic!("expected Account target");
    };
    let home = tempfile::tempdir().unwrap();
    let env = QuotaEnv::isolated(
        ScanEnv::new(home.path()),
        QuotaPaths::in_dir(app.path()),
        now,
    )
    .with_quota_base(Some(stub.base_url.clone()));

    let err = accounts::fetch_managed_account_in(&env, &target).unwrap_err();
    assert_eq!(err, accounts::LOGIN_EXPIRED);
}
