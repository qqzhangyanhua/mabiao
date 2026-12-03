//! 会话检索、行为预聚合与导出（#485）。

mod common;

#[path = "search_support/mod.rs"]
mod support;

use axum::http::{Method, StatusCode};
use common::*;
use push_protocol::EventKind;
use sqlx::PgPool;
use support::{event, push_session, raw, session};

#[sqlx::test]
async fn search_export_noise_and_behavior_follow_the_session(pool: PgPool) {
    seed_admin(&pool, "root").await;
    seed_member(&pool, "alice").await;
    seed_member(&pool, "bob").await;
    let app = app(&pool);
    let admin = token_of(&app, "root").await;
    let alice = token_of(&app, "alice").await;
    let bob = token_of(&app, "bob").await;

    let alice_body = push_session(
        &app,
        &alice,
        session(
            "s-1",
            "秘密标题",
            "codex",
            "slow",
            vec![
                event("m1", EventKind::Message, None, Some("对话正文不要出现")),
                event(
                    "t1",
                    EventKind::ToolCall,
                    Some("used-skill"),
                    Some("wire the adapter"),
                ),
                event("t2", EventKind::ToolCall, Some("Bash"), None),
            ],
        ),
    )
    .await;
    let _ = alice_body;
    push_session(
        &app,
        &bob,
        session(
            "s-bob",
            "别人的会话",
            "claude",
            "other",
            vec![event(
                "b1",
                EventKind::ToolCall,
                Some("used-skill"),
                Some("bob only"),
            )],
        ),
    )
    .await;

    let (status, found) = call(
        &app,
        Method::GET,
        "/api/v1/sessions?q=%E9%80%82%E9%85%8D%E5%99%A8",
        Some(&alice),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(found["total"], 0);
    let (status, zh) = call(
        &app,
        Method::GET,
        "/api/v1/sessions?q=%E7%A7%98%E5%AF%86%E6%A0%87%E9%A2%98",
        Some(&alice),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{zh}");
    assert_eq!(zh["total"], 1);
    assert_eq!(zh["sessions"][0]["title"], "秘密标题");
    let (status, en) = call(
        &app,
        Method::GET,
        "/api/v1/sessions?q=adapter&source=codex&model=slow",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{en}");
    assert_eq!(en["total"], 1);

    let (status, hidden) = call(
        &app,
        Method::GET,
        "/api/v1/sessions?q=bob",
        Some(&alice),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    assert_eq!(hidden["total"], 0);
    let (status, only_alice) = call(
        &app,
        Method::GET,
        "/api/v1/sessions/export?q=%E7%A7%98%E5%AF%86%E6%A0%87%E9%A2%98",
        Some(&alice),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{only_alice}");
    assert_eq!(only_alice["total"], 1);
    assert_eq!(only_alice["sessions"][0]["account"], "alice");

    let bob_id: i64 = sqlx::query_scalar("SELECT id FROM remote_accounts WHERE account = 'bob'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/api/v1/sessions/export?account_id={bob_id}"),
        Some(&alice),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let session_id = zh["sessions"][0]["id"].as_i64().unwrap();
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/api/v1/sessions/{session_id}/export?format=json"),
        Some(&bob),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, missing) = call(
        &app,
        Method::GET,
        "/api/v1/sessions/999999/export?format=json",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{missing}");
    let (status, markdown) = raw(
        &app,
        &alice,
        &format!("/api/v1/sessions/{session_id}/export?format=md"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(markdown.contains("秘密标题"));
    assert!(markdown.contains("wire the adapter"));
    assert!(!markdown.contains("<script>"));

    let (status, noise) = call(
        &app,
        Method::GET,
        "/api/v1/sessions/noise",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{noise}");
    let labels: Vec<&str> = noise
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["label"].as_str().unwrap())
        .collect();
    assert!(labels.contains(&"unused-mcp"));
    assert!(labels.contains(&"white-skill"));
    assert!(!labels.contains(&"used-skill"));

    let (status, behavior) = call(
        &app,
        Method::GET,
        "/api/v1/sessions/behavior",
        Some(&alice),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{behavior}");
    assert_eq!(behavior["tool_calls"], 2);

    push_session(
        &app,
        &alice,
        session(
            "s-1",
            "秘密标题",
            "codex",
            "slow",
            vec![event(
                "only",
                EventKind::Message,
                None,
                Some("覆盖后没有工具"),
            )],
        ),
    )
    .await;
    let (status, replaced) = call(
        &app,
        Method::GET,
        "/api/v1/sessions/behavior",
        Some(&alice),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{replaced}");
    assert_eq!(replaced["tool_calls"], 0);

    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!("/api/v1/sessions/{session_id}"),
        Some(&alice),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM session_tool_stats")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(remaining, 1);
    let (status, after_delete) = call(
        &app,
        Method::GET,
        "/api/v1/sessions/behavior",
        Some(&alice),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{after_delete}");
    assert_eq!(after_delete["tool_calls"], 0);
}
