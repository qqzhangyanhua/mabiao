//! ADR 0033：纯余额窗口与剩余四档自定义提供商预设（OpenRouter、DeepSeek、硅基流动、Moonshot）。

use super::today;
use crate::domain::{
    OfficialQuotaDto, OfficialQuotaFreshness, OfficialQuotaRow, OfficialQuotaWindow,
};
use crate::official_quota::custom::{self, panel, CustomQuotaPreset};
use crate::official_quota::{self as quota};
use crate::store as db;
use crate::test_support::http_stub::{self, Reply};

fn serve_once(status: u16, expected_path: &'static str, body: &'static str) -> http_stub::Stub {
    let _ = expected_path;
    http_stub::serve(vec![Reply {
        status,
        body: body.to_string(),
        location: None,
    }])
}

#[test]
fn all_twelve_presets_are_implemented_and_supported_in_panel() {
    assert_eq!(CustomQuotaPreset::ALL.len(), 12);
    for preset in CustomQuotaPreset::ALL {
        assert!(
            preset.implemented(),
            "{preset:?} ({}) should be implemented",
            preset.display_name()
        );
    }
    let presets = panel::presets();
    assert_eq!(presets.len(), 12);
    assert!(presets.iter().all(|item| item.supported));
}

#[test]
fn openrouter_deepseek_siliconflow_and_moonshot_preview_and_loopback_fetch() {
    // 1. OpenRouter（常规已用/上限型）
    for raw in [
        "https://openrouter.ai",
        "https://openrouter.ai/",
        "https://openrouter.ai/api",
        "https://openrouter.ai/api/v1",
    ] {
        let preview = panel::preview_requests(CustomQuotaPreset::OpenRouter, raw, today());
        assert_eq!(preview.error, None, "{raw}");
        assert_eq!(preview.requests.len(), 1);
        assert_eq!(
            preview.requests[0].url,
            "https://openrouter.ai/api/v1/credits"
        );
    }
    let or_stub = serve_once(
        200,
        "/api/v1/credits",
        r#"{"data":{"total_credits":50.0,"total_usage":12.5}}"#,
    );
    let or_snap = custom::fetch_quota(
        CustomQuotaPreset::OpenRouter,
        &format!("{}/api/v1", or_stub.base_url),
        Some("sk-or-v1-test"),
        None,
    )
    .unwrap();
    assert!(or_stub.captured.lock().unwrap()[0]
        .request_line
        .contains("/api/v1/credits"));
    assert_eq!(or_snap.windows.len(), 1);
    assert_eq!(or_snap.windows[0].used_amount, Some(12.5));
    assert_eq!(or_snap.windows[0].limit_amount, Some(50.0));
    assert_eq!(or_snap.windows[0].used_percent, Some(25.0));
    assert_eq!(or_snap.windows[0].remaining_amount, None);
    assert_eq!(or_snap.windows[0].currency.as_deref(), Some("USD"));

    // 2. DeepSeek（纯余额型）
    for raw in ["https://api.deepseek.com", "https://api.deepseek.com/v1/"] {
        let preview = panel::preview_requests(CustomQuotaPreset::DeepSeek, raw, today());
        assert_eq!(preview.error, None, "{raw}");
        assert_eq!(
            preview.requests[0].url,
            "https://api.deepseek.com/user/balance"
        );
    }
    let ds_stub = serve_once(
        200,
        "/user/balance",
        r#"{"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"110.50","granted_balance":"10.00","topped_up_balance":"100.50"}]}"#,
    );
    let ds_snap = custom::fetch_quota(
        CustomQuotaPreset::DeepSeek,
        ds_stub.base_url.as_str(),
        Some("sk-ds-test"),
        None,
    )
    .unwrap();
    assert!(ds_stub.captured.lock().unwrap()[0]
        .request_line
        .contains("/user/balance"));
    assert_eq!(ds_snap.windows.len(), 1);
    assert_eq!(ds_snap.windows[0].remaining_amount, Some(110.5));
    assert_eq!(ds_snap.windows[0].currency.as_deref(), Some("CNY"));
    assert_eq!(ds_snap.windows[0].used_percent, None);
    assert_eq!(ds_snap.windows[0].used_amount, None);
    assert_eq!(ds_snap.windows[0].limit_amount, None);
    assert_eq!(ds_snap.windows[0].resets_at, None);

    // 3. 硅基流动 SiliconFlow（纯余额型）
    for raw in [
        "https://api.siliconflow.cn",
        "https://api.siliconflow.cn/v1",
    ] {
        let preview = panel::preview_requests(CustomQuotaPreset::SiliconFlow, raw, today());
        assert_eq!(preview.error, None, "{raw}");
        assert_eq!(
            preview.requests[0].url,
            "https://api.siliconflow.cn/v1/user/info"
        );
    }
    let sf_stub = serve_once(
        200,
        "/v1/user/info",
        r#"{"code":20000,"message":"OK","status":true,"data":{"balance":"0.88","chargeBalance":"88.00","totalBalance":"88.88"}}"#,
    );
    let sf_snap = custom::fetch_quota(
        CustomQuotaPreset::SiliconFlow,
        sf_stub.base_url.as_str(),
        Some("sk-sf-test"),
        None,
    )
    .unwrap();
    assert!(sf_stub.captured.lock().unwrap()[0]
        .request_line
        .contains("/v1/user/info"));
    assert_eq!(sf_snap.windows.len(), 1);
    assert_eq!(sf_snap.windows[0].remaining_amount, Some(88.88));
    assert_eq!(sf_snap.windows[0].currency.as_deref(), Some("CNY"));
    assert_eq!(sf_snap.windows[0].used_percent, None);

    // 4. Moonshot（纯余额型）
    for raw in ["https://api.moonshot.cn", "https://api.moonshot.cn/v1"] {
        let preview = panel::preview_requests(CustomQuotaPreset::Moonshot, raw, today());
        assert_eq!(preview.error, None, "{raw}");
        assert_eq!(
            preview.requests[0].url,
            "https://api.moonshot.cn/v1/users/me/balance"
        );
    }
    let ms_stub = serve_once(
        200,
        "/v1/users/me/balance",
        r#"{"code":0,"data":{"available_balance":42.25,"voucher_balance":2.25,"cash_balance":40.0},"status":true}"#,
    );
    let ms_snap = custom::fetch_quota(
        CustomQuotaPreset::Moonshot,
        ms_stub.base_url.as_str(),
        Some("sk-ms-test"),
        None,
    )
    .unwrap();
    assert!(ms_stub.captured.lock().unwrap()[0]
        .request_line
        .contains("/v1/users/me/balance"));
    assert_eq!(ms_snap.windows.len(), 1);
    assert_eq!(ms_snap.windows[0].remaining_amount, Some(42.25));
    assert_eq!(ms_snap.windows[0].currency.as_deref(), Some("CNY"));
    assert_eq!(ms_snap.windows[0].used_percent, None);
}

#[test]
fn pure_balance_windows_round_trip_sqlite_and_never_enter_tray_tightest_window() {
    let conn = db::open_memory().unwrap();
    let now = chrono::Utc::now();
    let pure_window = OfficialQuotaWindow {
        kind: "balance".into(),
        label: "余额".into(),
        remaining_amount: Some(12.34),
        currency: Some("CNY".into()),
        ..Default::default()
    };
    db::upsert_official_quota(
        &conn,
        "custom:ds1",
        std::slice::from_ref(&pure_window),
        &now.to_rfc3339(),
        None,
        None,
    )
    .unwrap();
    let stored = db::load_official_quota_row(&conn, "custom:ds1")
        .unwrap()
        .unwrap();
    assert_eq!(stored.windows[0].remaining_amount, Some(12.34));
    assert_eq!(stored.windows[0].currency.as_deref(), Some("CNY"));
    assert_eq!(stored.windows[0].used_percent, None);

    let dto = OfficialQuotaDto {
        rows: vec![OfficialQuotaRow {
            provider: "custom:ds1".into(),
            application: "DeepSeek".into(),
            windows: stored.windows,
            freshness: OfficialQuotaFreshness::Official,
            captured_at: Some(now.to_rfc3339()),
            error: None,
            todo: None,
            plan: None,
            base_provider: None,
            account_label: None,
            is_active_local: false,
            low_balance_threshold: None,
        }],
        alerts_enabled: true,
        stale_after_minutes: 10,
        undetected: Vec::new(),
        hidden_providers: Vec::new(),
    };
    assert_eq!(
        quota::tightest_window(&dto),
        None,
        "纯余额窗口绝不参与托盘最紧百分比标题竞选"
    );
}
