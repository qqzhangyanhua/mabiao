mod common;

use axum::http::{Method, StatusCode};
use common::{app, call, login, seed_admin, seed_member, token_of, PASSWORD};
use serde_json::json;
use sqlx::PgPool;

#[sqlx::test(migrations = "./migrations")]
async fn logout_revokes_the_current_login_only(pool: PgPool) {
    seed_member(&pool, "alice").await;
    let app = app(&pool);
    let first = token_of(&app, "alice").await;
    let second = token_of(&app, "alice").await;
    assert_eq!(
        call(&app, Method::POST, "/api/v1/logout", Some(&first), None)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&app, Method::GET, "/api/v1/me", Some(&first), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&app, Method::GET, "/api/v1/me", Some(&second), None)
            .await
            .0,
        StatusCode::OK
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn member_cannot_manage_other_accounts_or_team_security(pool: PgPool) {
    let alice = seed_member(&pool, "alice").await;
    let bob = seed_member(&pool, "bob").await;
    let app = app(&pool);
    let token = token_of(&app, "alice").await;
    let bob_token = token_of(&app, "bob").await;
    let (_, bob_tokens) = call(
        &app,
        Method::GET,
        &format!("/api/v1/accounts/{bob}/tokens"),
        Some(&bob_token),
        None,
    )
    .await;
    let other_id = bob_tokens[0]["id"].as_i64().unwrap();
    let admin = format!("/api/v1/admin/accounts/{bob}");
    let owner = format!("/api/v1/accounts/{bob}");
    for (method, uri, body) in [
        (Method::GET, format!("{owner}/tokens"), None),
        (Method::DELETE, format!("{owner}/tokens/{other_id}"), None),
        (Method::DELETE, format!("{owner}/devices/device"), None),
        (
            Method::PUT,
            format!("{owner}/password"),
            Some(json!({"current_password": PASSWORD, "new_password": "a-new-password"})),
        ),
        (Method::POST, format!("{admin}/reactivate"), None),
        (Method::POST, format!("{admin}/deactivate"), None),
        (
            Method::PUT,
            format!("{admin}/role"),
            Some(json!({"role": "admin"})),
        ),
        (
            Method::PUT,
            format!("{admin}/password"),
            Some(json!({"password": "a-new-password"})),
        ),
        (Method::GET, "/api/v1/admin/service-keys".into(), None),
        (
            Method::POST,
            "/api/v1/admin/service-keys".into(),
            Some(json!({"name": "key"})),
        ),
        (Method::DELETE, "/api/v1/admin/service-keys/1".into(), None),
        (Method::GET, "/api/v1/admin/audit-logs".into(), None),
    ] {
        assert_eq!(
            call(&app, method, &uri, Some(&token), body).await.0,
            StatusCode::FORBIDDEN,
            "{uri}"
        );
    }
    assert_eq!(
        call(
            &app,
            Method::DELETE,
            &format!("/api/v1/accounts/{alice}/tokens/{other_id}"),
            Some(&token),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND,
    );
    assert_eq!(
        call(&app, Method::GET, "/api/v1/me", Some(&bob_token), None)
            .await
            .0,
        StatusCode::OK
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn credentials_and_roles_follow_account_lifecycle(pool: PgPool) {
    let admin = seed_admin(&pool, "root").await;
    let alice = seed_member(&pool, "alice").await;
    let app = app(&pool);
    let root = token_of(&app, "root").await;
    let first = token_of(&app, "alice").await;
    let second = token_of(&app, "alice").await;
    let admin_path = format!("/api/v1/admin/accounts/{admin}");
    let alice_admin = format!("/api/v1/admin/accounts/{alice}");
    let alice_path = format!("/api/v1/accounts/{alice}");
    assert_eq!(
        call(
            &app,
            Method::POST,
            &format!("{admin_path}/deactivate"),
            Some(&root),
            None
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        call(
            &app,
            Method::PUT,
            &format!("{admin_path}/role"),
            Some(&root),
            Some(json!({"role": "member"}))
        )
        .await
        .0,
        StatusCode::CONFLICT
    );

    let (_, tokens) = call(
        &app,
        Method::GET,
        &format!("{alice_path}/tokens"),
        Some(&first),
        None,
    )
    .await;
    assert_eq!(tokens.as_array().unwrap().len(), 2);
    let other_id = tokens
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["current"] == false)
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    assert_eq!(
        call(
            &app,
            Method::DELETE,
            &format!("{alice_path}/tokens/{other_id}"),
            Some(&first),
            None
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&app, Method::GET, "/api/v1/me", Some(&second), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );

    let third = token_of(&app, "alice").await;
    let password_path = format!("{alice_path}/password");
    let new_password = "new-password-for-alice";
    assert_eq!(
        call(
            &app,
            Method::PUT,
            &password_path,
            Some(&first),
            Some(json!({"current_password": "wrong-password", "new_password": new_password}))
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            Method::PUT,
            &password_path,
            Some(&first),
            Some(json!({"current_password": PASSWORD, "new_password": new_password}))
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    for token in [&first, &third] {
        assert_eq!(
            call(&app, Method::GET, "/api/v1/me", Some(token), None)
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
    }
    let (status, new_login) = login(&app, "alice", new_password).await;
    assert_eq!(status, StatusCode::OK);
    let new_token = new_login["token"].as_str().unwrap();
    assert_eq!(
        call(
            &app,
            Method::PUT,
            &format!("{alice_admin}/password"),
            Some(&root),
            Some(json!({"password": PASSWORD}))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(&app, Method::GET, "/api/v1/me", Some(new_token), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );

    let active_token = token_of(&app, "alice").await;
    assert_eq!(
        call(
            &app,
            Method::POST,
            &format!("{alice_admin}/deactivate"),
            Some(&root),
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(&app, Method::GET, "/api/v1/me", Some(&active_token), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        login(&app, "alice", PASSWORD).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(
            &app,
            Method::POST,
            &format!("{alice_admin}/reactivate"),
            Some(&root),
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            Method::PUT,
            &format!("{alice_admin}/role"),
            Some(&root),
            Some(json!({"role": "admin"}))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(login(&app, "alice", PASSWORD).await.1["role"], "admin");

    let (status, logs) = call(
        &app,
        Method::GET,
        "/api/v1/admin/audit-logs",
        Some(&root),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let logs = logs.as_array().unwrap();
    let actions: Vec<_> = logs
        .iter()
        .filter_map(|row| row["action"].as_str())
        .collect();
    for action in [
        "account_created",
        "account_password_changed",
        "account_password_reset",
        "account_deactivated",
        "account_reactivated",
        "account_role_changed",
    ] {
        assert!(actions.contains(&action), "{action}: {logs:?}");
    }
    assert!(logs
        .windows(2)
        .all(|rows| rows[0]["id"].as_i64() > rows[1]["id"].as_i64()));
    assert!(sqlx::query("DELETE FROM audit_logs")
        .execute(&pool)
        .await
        .is_err());
    assert!(sqlx::query("UPDATE audit_logs SET action = 'erased'")
        .execute(&pool)
        .await
        .is_err());
    assert!(sqlx::query("TRUNCATE audit_logs")
        .execute(&pool)
        .await
        .is_err());
}
