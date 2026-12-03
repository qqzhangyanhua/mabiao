//! 汇总粒度、耗时分位数与群机器人告警（#485）。

mod common;

#[path = "search_support/mod.rs"]
mod support;

use axum::http::{Method, StatusCode};
use common::*;
use push_protocol::EventKind;
use serde_json::json;
use sqlx::PgPool;
use support::{event, push_session, push_usage, session};

#[sqlx::test]
async fn summary_grain_timing_and_alert_stub_stay_aggregate_only(pool: PgPool) {
    seed_admin(&pool, "root").await;
    seed_member(&pool, "alice").await;
    let app = app(&pool);
    let admin = token_of(&app, "root").await;
    let alice = token_of(&app, "alice").await;
    push_session(
        &app,
        &alice,
        session(
            "s-1",
            "秘密标题",
            "codex",
            "slow",
            vec![event(
                "m",
                EventKind::Message,
                None,
                Some("对话正文不要出现"),
            )],
        ),
    )
    .await;
    push_usage(&app, &alice).await;

    let (status, month) = call(
        &app,
        Method::GET,
        "/api/v1/usage/summary?grain=month&from=2026-03-01T00:00:00Z&to=2026-04-01T00:00:00Z",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{month}");
    assert_eq!(month["by_day"][0]["key"], "2026-03");
    assert!(month["by_provider"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["key"] == "openai"));
    let timing = month["timing"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["group_name"] == "model" && row["key"] == "slow")
        .unwrap();
    assert_eq!(timing["ttft_mean"], 100.0);
    assert_eq!(timing["ttft_p50"], 100.0);
    assert_eq!(timing["decode_p95"], 40.0);

    let (status, hour) = call(
        &app,
        Method::GET,
        "/api/v1/usage/summary?grain=hour&from=2026-03-02T00:00:00Z&to=2026-03-03T00:00:00Z",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{hour}");
    assert!(hour["by_day"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["key"] == "2026-03-02 10:00"));
    let (status, week) = call(
        &app,
        Method::GET,
        "/api/v1/usage/summary?grain=week&from=2026-03-01T00:00:00Z&to=2026-04-01T00:00:00Z",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{week}");
    assert_eq!(week["by_day"][0]["key"], "2026-W10");

    sqlx::query("UPDATE usage_records SET occurred_at = now(), unified_cost = 20")
        .execute(&pool)
        .await
        .unwrap();

    for url in [
        "http://127.0.0.1/hook",
        "http://10.1.2.3/hook",
        "http://172.16.0.4/hook",
        "http://192.168.1.9/hook",
        "http://169.254.1.1/hook",
        "http://localhost/hook",
        "http://[::1]/hook",
    ] {
        let (status, body) = call(
            &app,
            Method::POST,
            "/api/v1/admin/alerts/webhooks",
            Some(&admin),
            Some(json!({"provider": "slack", "url": url})),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{url} {body}");
    }
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/v1/admin/alerts/webhooks",
        Some(&alice),
        Some(json!({"provider": "slack", "url": "https://hooks.example.com/a"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, saved) = call(
        &app,
        Method::POST,
        "/api/v1/admin/alerts/webhooks",
        Some(&admin),
        Some(json!({"provider": "slack", "url": "https://hooks.example.com/a"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (status, budget) = call(
        &app,
        Method::PUT,
        "/api/v1/admin/budgets",
        Some(&admin),
        Some(json!({"project_id": null, "monthly_usd": 1.0})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{budget}");

    for provider in ["feishu", "wecom", "dingtalk", "slack"] {
        let (status, body) = call(
            &app,
            Method::POST,
            "/api/v1/admin/alerts/test",
            Some(&admin),
            Some(json!({
                "provider": provider,
                "url": "http://127.0.0.1:9/mabiao-alert-stub",
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{provider} {body}");
        let encoded = body.to_string();
        assert!(encoded.contains("40.00"), "{encoded}");
        assert!(encoded.contains("#/overview"), "{encoded}");
        assert!(!encoded.contains("秘密标题"), "{encoded}");
        assert!(!encoded.contains("对话正文不要出现"), "{encoded}");
        assert!(!encoded.contains("/Users/alice/secret"), "{encoded}");
        match provider {
            "feishu" => assert!(body["budget"]["msg_type"] == "text"),
            "slack" => assert!(body["weekly"]["text"].is_string()),
            "wecom" | "dingtalk" => assert!(body["budget"]["msgtype"] == "text"),
            _ => unreachable!(),
        }
    }

    let (status, missing_project) = call(
        &app,
        Method::PUT,
        "/api/v1/admin/budgets",
        Some(&admin),
        Some(json!({"project_id": 999_999, "monthly_usd": 1.0})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{missing_project}");
    let project_id: i64 = sqlx::query_scalar(
        "INSERT INTO projects (key, name) VALUES ('p-485', '演示') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (status, project_budget) = call(
        &app,
        Method::PUT,
        "/api/v1/admin/budgets",
        Some(&admin),
        Some(json!({"project_id": project_id, "monthly_usd": 2.0})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{project_budget}");
    assert_eq!(project_budget["project_id"], project_id);
    let (status, project_alert) = call(
        &app,
        Method::POST,
        "/api/v1/admin/alerts/test",
        Some(&admin),
        Some(json!({
            "provider": "slack",
            "url": "http://127.0.0.1:9/mabiao-alert-stub",
            "project_id": project_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{project_alert}");
    let project_body = project_alert.to_string();
    assert!(project_body.contains(&format!("#/project/{project_id}")));
    assert!(!project_body.contains("秘密标题"));
    assert!(!project_body.contains("/Users/alice/secret"));
}
