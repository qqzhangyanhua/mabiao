//! #485 集成测试共用的会话与用量推送。

use super::common::*;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use push_protocol::{
    usage_fingerprint, ContextItemPayload, ContextKind, ContextLayer, ContextManifestPayload,
    DeviceInfo, EventActor, EventKind, EventPayload, PricingSource, PushSessionRequest,
    PushUsageRequest, SessionPayload, UsageRecordPayload, UsageTokens, PROTOCOL_VERSION,
};
use serde_json::{json, Value};
use tower::ServiceExt;

pub fn device() -> DeviceInfo {
    DeviceInfo {
        device_id: "d1".into(),
        device_name: "办公室".into(),
    }
}

pub fn event(id: &str, kind: EventKind, name: Option<&str>, text: Option<&str>) -> EventPayload {
    EventPayload {
        event_id: id.into(),
        sequence: 0,
        source_file: "/s/a.jsonl".into(),
        source_sequence: 0,
        kind,
        occurred_at: None,
        actor: Some(EventActor::Assistant),
        name: name.map(str::to_owned),
        text: text.map(str::to_owned),
        details: json!({}),
    }
}

pub fn item(layer: ContextLayer, kind: ContextKind, id: &str, unused: bool) -> ContextItemPayload {
    ContextItemPayload {
        layer,
        kind,
        id: id.into(),
        label: id.into(),
        path: Some("/Users/alice/secret".into()),
        load_mode: None,
        injection_status: None,
        char_count: Some(4),
        is_noise: false,
        is_unused_install: unused,
        content: None,
    }
}

pub fn session(
    id: &str,
    title: &str,
    source: &str,
    model: &str,
    events: Vec<EventPayload>,
) -> SessionPayload {
    SessionPayload {
        source: source.into(),
        session_id: id.into(),
        title: title.into(),
        project: "/Users/alice/secret".into(),
        git_remote_url: None,
        model: model.into(),
        started_at: "2026-03-02T09:00:00Z".into(),
        ended_at: "2026-03-02T10:00:00Z".into(),
        source_files: vec!["/s/a.jsonl".into()],
        generated_by_work_notes: false,
        redaction_count: 0,
        events,
        context_manifest: Some(ContextManifestPayload {
            items: vec![
                item(
                    ContextLayer::Injected,
                    ContextKind::McpServer,
                    "unused-mcp",
                    false,
                ),
                item(
                    ContextLayer::Injected,
                    ContextKind::Skill,
                    "used-skill",
                    false,
                ),
                item(
                    ContextLayer::OnDiskPossible,
                    ContextKind::Skill,
                    "white-skill",
                    true,
                ),
            ],
            has_injected_snapshot: true,
            from_cache: false,
            volume_is_estimate: false,
        }),
    }
}

pub async fn push_session(app: &Router, token: &str, session: SessionPayload) -> Value {
    let (status, body) = call(
        app,
        Method::POST,
        "/api/v1/push/session",
        Some(token),
        Some(
            serde_json::to_value(PushSessionRequest {
                protocol_version: PROTOCOL_VERSION,
                device: device(),
                session,
            })
            .unwrap(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

/// 只被 `alert_grain` 调用。另一个集成测试 crate 编进同一模块时用不到它。
#[allow(dead_code)]
pub async fn push_usage(app: &Router, token: &str) {
    let parts = UsageTokens {
        input: 10,
        output: 2,
        cache_read: 0,
        cache_creation: 0,
        reasoning: 0,
        total: 12,
    };
    let slow = UsageRecordPayload {
        fingerprint: usage_fingerprint("codex", "/f.jsonl", "2026-03-02T10:00:00Z", "slow", &parts),
        occurred_at: "2026-03-02T10:00:00Z".into(),
        source: "codex".into(),
        model: "slow".into(),
        provider: "openai".into(),
        project: "/Users/alice/secret".into(),
        session_id: "s-1".into(),
        source_file: "/f.jsonl".into(),
        tokens: parts,
        native_cost: None,
        cost_snapshot: Some(1.0),
        pricing_source: PricingSource::Exact,
        cache_creation_1h_tokens: None,
        ttft_ms: Some(100),
        tokens_per_second: Some(10.0),
        decode_ms: Some(40),
        git_remote_url: None,
        service_tier: None,
    };
    let mut fast = slow.clone();
    fast.fingerprint =
        usage_fingerprint("codex", "/f.jsonl", "2026-03-02T11:00:00Z", "fast", &parts);
    fast.occurred_at = "2026-03-02T11:00:00Z".into();
    fast.model = "fast".into();
    fast.ttft_ms = Some(300);
    fast.decode_ms = Some(80);
    let (status, body) = call(
        app,
        Method::POST,
        "/api/v1/push/usage",
        Some(token),
        Some(
            serde_json::to_value(PushUsageRequest {
                protocol_version: PROTOCOL_VERSION,
                device: device(),
                records: vec![slow, fast],
            })
            .unwrap(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// 只被 `search_alerts` 调用。另一个集成测试 crate 编进同一模块时用不到它。
#[allow(dead_code)]
pub async fn raw(app: &Router, token: &str, uri: &str) -> (StatusCode, String) {
    let request = Request::builder()
        .method(Method::GET)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}
