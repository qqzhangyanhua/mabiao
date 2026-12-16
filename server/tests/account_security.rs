mod common;

use axum::http::{Method, StatusCode};
use common::{app, call, login, seed_admin, seed_member, token_of, PASSWORD};
use serde_json::json;
use sqlx::PgPool;

#[sqlx::test(migrations = "./migrations")]
async fn service_keys_only_read_aggregates_and_expire_or_revoke(pool: PgPool) {
    seed_admin(&pool, "root").await;
    let app = app(&pool);
    let root = token_of(&app, "root").await;
    let path = "/api/v1/admin/service-keys";
    let (status, created) = call(
        &app,
        Method::POST,
        path,
        Some(&root),
        Some(json!({"name": "Dashboard"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let secret = created["secret"]
        .as_str()
        .filter(|key| key.starts_with("mbsk_"))
        .unwrap();
    let id = created["key"]["id"].as_i64().unwrap();
    let (status, listed) = call(&app, Method::GET, path, Some(&root), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed[0]["name"], "Dashboard");
    assert!(!listed.to_string().contains(secret));

    for uri in [
        "/api/v1/usage/summary",
        "/api/v1/usage/composition",
        "/api/v1/sessions/behavior",
    ] {
        assert_eq!(
            call(&app, Method::GET, uri, Some(secret), None).await.0,
            StatusCode::OK,
            "{uri}"
        );
    }
    for (method, path) in [
        (Method::POST, "/api/v1/push/session"),
        (Method::POST, "/api/v1/push/usage"),
        (Method::GET, "/api/v1/admin/accounts"),
        (Method::POST, "/api/v1/admin/accounts"),
        (Method::GET, "/api/v1/sessions/1"),
        (Method::GET, "/api/v1/sessions"),
        (Method::DELETE, "/api/v1/sessions/1"),
        (Method::GET, "/api/v1/usage"),
    ] {
        assert_eq!(
            call(&app, method, path, Some(secret), None).await.0,
            StatusCode::FORBIDDEN,
            "{path}"
        );
    }
    let expires_at = (chrono::Utc::now() + chrono::TimeDelta::hours(1)).to_rfc3339();
    let (_, expiring) = call(
        &app,
        Method::POST,
        path,
        Some(&root),
        Some(json!({"name": "Temporary", "expires_at": expires_at})),
    )
    .await;
    let expiring_id = expiring["key"]["id"].as_i64().unwrap();
    sqlx::query("UPDATE service_keys SET expires_at = now() WHERE id = $1")
        .bind(expiring_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        call(
            &app,
            Method::GET,
            "/api/v1/usage/summary",
            expiring["secret"].as_str(),
            None
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(
            &app,
            Method::DELETE,
            &format!("{path}/{id}"),
            Some(&root),
            None
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(
            &app,
            Method::GET,
            "/api/v1/usage/summary",
            Some(secret),
            None
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let (_, logs) = call(
        &app,
        Method::GET,
        "/api/v1/admin/audit-logs",
        Some(&root),
        None,
    )
    .await;
    assert_eq!(logs[0]["action"], "service_key_revoked");
    assert_eq!(logs[1]["action"], "service_key_created");
}

#[sqlx::test(migrations = "./migrations")]
async fn failures_limit_login_by_normalized_account_and_are_audited(pool: PgPool) {
    seed_admin(&pool, "root").await;
    seed_member(&pool, "alice").await;
    let app = app(&pool);
    let root = token_of(&app, "root").await;
    for _ in 0..5 {
        assert_eq!(
            login(&app, "ALICE", "wrong").await.0,
            StatusCode::UNAUTHORIZED
        );
    }
    let (status, blocked) = login(&app, "alice", PASSWORD).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{blocked}");
    assert_eq!(blocked["code"], "login_rate_limited");
    assert!(blocked["message"].as_str().unwrap().contains("秒后重试"));
    let (_, logs) = call(
        &app,
        Method::GET,
        "/api/v1/admin/audit-logs",
        Some(&root),
        None,
    )
    .await;
    assert_eq!(logs[0]["action"], "login_rate_limited");
    assert_eq!(logs[1]["action"], "login_failed");
    assert_eq!(logs[1]["target"], "alice");
}

#[sqlx::test(migrations = "./migrations")]
async fn login_limit_is_shared_across_accounts_at_the_same_peer_address(pool: PgPool) {
    use axum::body::Body;
    use axum::extract::ConnectInfo;
    use axum::http::Request;
    use std::net::SocketAddr;
    use tower::ServiceExt;

    let app = app(&pool);
    for attempt in 0..27 {
        let address: SocketAddr = if attempt == 26 {
            "192.0.2.2:81"
        } else {
            "192.0.2.1:80"
        }
        .parse()
        .unwrap();
        let body = json!({"protocol_version": 1, "account": format!("guest{attempt}"), "password": "wrong"});
        let request = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/login")
            .header("content-type", "application/json")
            .header("x-forwarded-for", format!("198.51.100.{attempt}"))
            .extension(ConnectInfo(address))
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        if attempt == 25 {
            assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
            assert!(response.headers().get("retry-after").is_some());
        } else {
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn device_revocation_preserves_existing_registration_and_refuses_v1_push(pool: PgPool) {
    let member = seed_member(&pool, "alice").await;
    let app = app(&pool);
    let token = token_of(&app, "alice").await;
    let device_path = format!("/api/v1/accounts/{member}/devices");
    let body = json!({
        "protocol_version": 1,
        "device": {"device_id": "desktop-1", "device_name": "Desktop"},
        "session": {
            "source": "codex", "session_id": "session-1", "title": "test",
            "project": "/project", "model": "gpt-5", "started_at": "2026-11-01T00:00:00Z",
            "ended_at": "2026-11-01T00:01:00Z", "source_files": ["log.jsonl"],
            "generated_by_work_notes": false, "redaction_count": 0, "events": [],
        },
    });
    let (status, pushed) = call(
        &app,
        Method::POST,
        "/api/v1/push/session",
        Some(&token),
        Some(body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{pushed}");
    assert_eq!(
        call(
            &app,
            Method::DELETE,
            &format!("{device_path}/desktop-1"),
            Some(&token),
            None
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    let (status, devices) = call(&app, Method::GET, &device_path, Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(devices[0]["revoked_at"].is_string());
    assert_eq!(
        call(
            &app,
            Method::POST,
            "/api/v1/push/session",
            Some(&token),
            Some(body)
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn trusted_proxy_keeps_client_rate_limits_separate(pool: PgPool) {
    use axum::body::Body;
    use axum::extract::ConnectInfo;
    use axum::http::Request;
    use mabiao_server::TrustedLoginProxy;
    use std::net::SocketAddr;
    use tower::ServiceExt;

    let peer: SocketAddr = "192.0.2.1:80".parse().unwrap();
    let app = app(&pool).layer(axum::Extension(TrustedLoginProxy(peer.ip())));
    for attempt in 0..27 {
        let address = if attempt == 26 {
            "198.51.100.14"
        } else {
            "198.51.100.12"
        };
        let body = json!({"protocol_version": 1, "account": format!("guest{attempt}"), "password": "wrong"});
        let request = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/login")
            .header("content-type", "application/json")
            .header("x-forwarded-for", format!("203.0.113.{attempt}, {address}"))
            .extension(ConnectInfo(peer))
            .body(Body::from(body.to_string()))
            .unwrap();
        let status = app.clone().oneshot(request).await.unwrap().status();
        assert_eq!(
            status,
            if attempt == 25 {
                StatusCode::TOO_MANY_REQUESTS
            } else {
                StatusCode::UNAUTHORIZED
            }
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn concurrent_logins_do_not_exhaust_pool_and_enforce_rate_limit(pool: PgPool) {
    seed_member(&pool, "alice").await;
    let app = app(&pool);

    // 10 个并发错误登录同一账号：前 5 次 401，其余 5 次被限流 429，且并发期间 /healthz 始终可达。
    let mut login_set = tokio::task::JoinSet::new();
    for _ in 0..10 {
        let app = app.clone();
        login_set.spawn(async move { login(&app, "alice", "wrong").await.0 });
    }
    let mut health_set = tokio::task::JoinSet::new();
    for _ in 0..5 {
        let app = app.clone();
        health_set.spawn(async move { call(&app, Method::GET, "/healthz", None, None).await.0 });
    }
    let mut login_statuses = Vec::with_capacity(10);
    while let Some(res) = login_set.join_next().await {
        login_statuses.push(res.unwrap());
    }
    let mut health_statuses = Vec::with_capacity(5);
    while let Some(res) = health_set.join_next().await {
        health_statuses.push(res.unwrap());
    }
    assert!(health_statuses.iter().all(|s| *s == StatusCode::OK));
    let unauthorized = login_statuses
        .iter()
        .filter(|s| **s == StatusCode::UNAUTHORIZED)
        .count();
    let rate_limited = login_statuses
        .iter()
        .filter(|s| **s == StatusCode::TOO_MANY_REQUESTS)
        .count();
    assert_eq!(unauthorized, 5, "statuses={login_statuses:?}");
    assert_eq!(rate_limited, 5, "statuses={login_statuses:?}");
}
