//! #480：OpenRouter 的已用/上限，以及 DeepSeek / 硅基流动 / Moonshot 的纯余额。
//!
//! 接缝是 `request_urls` 与 `parse_quota`。纯余额窗口不进托盘百分比标题。
//! 十二档都能对着回环桩创建并解析；火山方舟的控制面地址是写死的，只解析罐头响应。

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};

use super::today;
use crate::domain::{
    OfficialQuotaDto, OfficialQuotaFreshness, OfficialQuotaRow, OfficialQuotaWindow,
};
use crate::official_quota::custom::panel::{self, SaveCustomQuotaProvider};
use crate::official_quota::custom::store;
use crate::official_quota::custom::{self, CustomQuotaPreset};
use crate::official_quota::{self as quota, QuotaEnv, QuotaPaths};
use crate::scan_paths::ScanEnv;

struct Loopback {
    base_url: String,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Loopback {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        // 监听套接字是非阻塞的，接受进来的连接也会是非阻塞。
                        // 不改回阻塞的话，请求还没写完 read 就返回，连接被丢掉。
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let Some(raw) = read_http(&mut stream) else {
                            continue;
                        };
                        let path = raw
                            .lines()
                            .next()
                            .and_then(|line| line.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let body = body_for(path);
                        let response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(response.as_bytes());
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            base_url,
            stop,
            handle: Some(handle),
        }
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn read_http(stream: &mut std::net::TcpStream) -> Option<String> {
    let mut raw = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        let read = stream.read(&mut chunk).unwrap_or(0);
        if read == 0 && raw.is_empty() {
            return None;
        }
        raw.extend_from_slice(&chunk[..read]);
        if raw.windows(4).any(|window| window == b"\r\n\r\n") || read == 0 {
            return Some(String::from_utf8_lossy(&raw).into_owned());
        }
    }
}

fn body_for(path: &str) -> &'static str {
    let path = path.split('?').next().unwrap_or(path);
    match path {
        "/v1/dashboard/billing/subscription" => r#"{"hard_limit_usd":50}"#,
        "/v1/dashboard/billing/usage" => r#"{"total_usage":1900}"#,
        "/key/info" => r#"{"spend":4.5,"max_budget":10,"budget_reset_at":"2026-09-01T00:00:00Z"}"#,
        "/v1/usages" => {
            r#"{"usage":{"limit":"100","used":"12"},"limits":[{"window":{"duration":300,"timeUnit":"TIME_UNIT_MINUTE"},"detail":{"limit":"100","remaining":"88"}}]}"#
        }
        "/v1/token_plan/remains" => {
            r#"{"model_remains":[{"model_name":"general","current_interval_remaining_percent":80,"current_interval_status":1,"current_interval_total_count":0}],"base_resp":{"status_code":0}}"#
        }
        "/api/monitor/usage/quota/limit" => {
            r#"{"success":true,"data":{"limits":[{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":12}]}}"#
        }
        "/alpha/billing/credits" => {
            r#"{"windowLimits":{"fiveHour":{"used":3,"cap":10,"resetAt":1790000000000}}}"#
        }
        "/api/v1/key" => r#"{"data":{"usage":25.5,"limit":100,"limit_remaining":74.5}}"#,
        "/user/balance" => r#"{"balance_infos":[{"currency":"CNY","total_balance":"18.50"}]}"#,
        "/v1/user/info" => r#"{"data":{"balance":"12.34","totalBalance":"100"}}"#,
        "/v1/users/me/balance" => r#"{"data":{"available_balance":49.5}}"#,
        _ => r#"{"error":"unexpected"}"#,
    }
}

#[test]
fn openrouter_reads_used_limit_and_remaining_without_inventing_a_reset() {
    let urls = custom::request_urls(
        CustomQuotaPreset::OpenRouter,
        "https://openrouter.ai/api/v1",
        today(),
    )
    .unwrap();
    assert_eq!(urls.len(), 1);
    assert_eq!(urls[0].url, "https://openrouter.ai/api/v1/key");
    assert!(urls[0].required);

    let bare = custom::request_urls(
        CustomQuotaPreset::OpenRouter,
        "https://openrouter.ai",
        today(),
    )
    .unwrap();
    assert_eq!(bare[0].url, "https://openrouter.ai/api/v1/key");

    let body = r#"{"data":{"usage":25.5,"limit":100,"limit_remaining":74.5}}"#;
    let windows = custom::parse_quota(CustomQuotaPreset::OpenRouter, &[body]).unwrap();
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].used_amount, Some(25.5));
    assert_eq!(windows[0].limit_amount, Some(100.0));
    assert_eq!(windows[0].used_percent, Some(25.5));
    assert_eq!(windows[0].remaining_amount, Some(74.5));
    assert_eq!(windows[0].currency.as_deref(), Some("USD"));
    assert_eq!(windows[0].resets_at, None);
    assert_ne!(windows[0].kind, "balance");
}

#[test]
fn pure_balance_presets_report_remaining_money_and_stay_off_the_tray_title() {
    let cases = [
        (
            CustomQuotaPreset::DeepSeek,
            "https://api.deepseek.com/v1",
            "https://api.deepseek.com/user/balance",
            r#"{"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"18.50"},{"currency":"USD","total_balance":"2.00"}]}"#,
        ),
        (
            CustomQuotaPreset::SiliconFlow,
            "https://api.siliconflow.cn/v1/",
            "https://api.siliconflow.cn/v1/user/info",
            r#"{"data":{"balance":"12.34","totalBalance":"100"}}"#,
        ),
        (
            CustomQuotaPreset::Moonshot,
            "https://api.moonshot.cn",
            "https://api.moonshot.cn/v1/users/me/balance",
            r#"{"data":{"available_balance":49.5,"cash_balance":49.5}}"#,
        ),
    ];

    let mut balance_rows = Vec::new();
    for (preset, base, url, body) in cases {
        let urls = custom::request_urls(preset, base, today()).unwrap();
        assert_eq!(urls[0].url, url, "{preset:?}");
        let windows = custom::parse_quota(preset, &[body]).unwrap();
        assert!(!windows.is_empty(), "{preset:?}");
        for window in &windows {
            assert_eq!(window.kind, "balance", "{preset:?}");
            assert_eq!(window.used_percent, None, "{preset:?}");
            assert_eq!(window.used_amount, None, "{preset:?}");
            assert_eq!(window.limit_amount, None, "{preset:?}");
            assert_eq!(window.resets_at, None, "{preset:?}");
            assert!(window.remaining_amount.is_some(), "{preset:?}");
            assert!(window.currency.is_some(), "{preset:?}");
        }
        balance_rows.push(OfficialQuotaRow {
            provider: format!("custom:{}", preset.as_str()),
            application: preset.display_name().to_string(),
            windows,
            freshness: OfficialQuotaFreshness::Official,
            captured_at: Some("2026-08-24T12:00:00+00:00".into()),
            error: None,
            todo: None,
            plan: None,
            base_provider: None,
            account_label: None,
            is_active_local: false,
            has_profile_dir: false,
            last_switched_at: None,
            available_credits: None,
        });
    }

    let deepseek = &balance_rows[0].windows;
    assert_eq!(deepseek.len(), 2);
    assert_eq!(deepseek[0].remaining_amount, Some(18.5));
    assert_eq!(deepseek[0].currency.as_deref(), Some("CNY"));
    assert_eq!(deepseek[1].remaining_amount, Some(2.0));
    assert_eq!(deepseek[1].currency.as_deref(), Some("USD"));
    assert_eq!(balance_rows[1].windows[0].remaining_amount, Some(12.34));
    assert_eq!(balance_rows[1].windows[0].currency.as_deref(), Some("CNY"));
    assert_eq!(balance_rows[2].windows[0].remaining_amount, Some(49.5));
    assert_eq!(balance_rows[2].windows[0].currency.as_deref(), Some("CNY"));

    balance_rows.push(OfficialQuotaRow {
        provider: "claude".into(),
        application: "Claude".into(),
        windows: vec![OfficialQuotaWindow {
            kind: "session_5h".into(),
            label: "5 小时".into(),
            used_percent: Some(30.0),
            resets_at: Some("2026-08-24T17:00:00+00:00".into()),
            ..Default::default()
        }],
        freshness: OfficialQuotaFreshness::Official,
        captured_at: Some("2026-08-24T12:00:00+00:00".into()),
        error: None,
        todo: None,
        plan: None,
        base_provider: None,
        account_label: None,
        is_active_local: false,
        has_profile_dir: false,
        last_switched_at: None,
        available_credits: None,
    });
    let dto = OfficialQuotaDto {
        rows: balance_rows,
        alerts_enabled: true,
        stale_after_minutes: 10,
        undetected: Vec::new(),
        hidden_providers: Vec::new(),
        display_mode: crate::domain::OfficialQuotaDisplayMode::Used,
    };
    let tightest = quota::tightest_window(&dto).unwrap();
    assert_eq!(tightest.provider, "Claude");
    assert_eq!(tightest.used_percent, 30.0);
}

#[test]
fn all_twelve_presets_can_be_created_and_parsed_against_a_loopback_stub() {
    let stub = Loopback::start();
    let dir = tempfile::tempdir().unwrap();
    let paths = store::CustomQuotaPaths::in_dir(dir.path());
    let home = tempfile::tempdir().unwrap();
    let now = DateTime::parse_from_rfc3339("2026-08-23T00:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let env = QuotaEnv::isolated(
        ScanEnv::new(home.path()),
        QuotaPaths::in_dir(home.path()),
        now,
    );

    for preset in CustomQuotaPreset::ALL {
        let base_url = if preset == CustomQuotaPreset::VolcengineArk {
            "https://ark.cn-beijing.volces.com/api/coding".to_string()
        } else {
            stub.base_url.clone()
        };
        panel::save(
            &paths,
            SaveCustomQuotaProvider {
                id: None,
                name: preset.display_name().to_string(),
                preset,
                base_url,
                enabled: Some(true),
                secret: Some("sk-test".to_string()),
                access_key_id: preset.needs_access_key_id().then(|| "ak-test".to_string()),
                low_balance_threshold: None,
            },
        )
        .unwrap_or_else(|error| panic!("保存 {preset:?} 失败：{error}"));
    }
    assert_eq!(store::load_providers(&paths).len(), 12);

    for preset in CustomQuotaPreset::ALL {
        if preset == CustomQuotaPreset::VolcengineArk {
            let urls = custom::request_urls(
                preset,
                "https://ark.cn-beijing.volces.com/api/coding",
                today(),
            )
            .unwrap();
            assert!(
                urls[0].url.contains("open.volcengineapi.com"),
                "{}",
                urls[0].url
            );
            let windows = custom::parse_quota(
                preset,
                &[r#"{"Result":{"QuotaUsage":[{"Level":"session","Percent":10.5}]}}"#],
            )
            .unwrap();
            assert_eq!(windows[0].used_percent, Some(10.5));
            continue;
        }
        let fetched = custom::fetch_quota_in(&env, preset, &stub.base_url, Some("sk-test"), None)
            .unwrap_or_else(|error| panic!("{preset:?} 回环取数失败：{error}"));
        assert!(!fetched.windows.is_empty(), "{preset:?} 没有解析出窗口");
        if matches!(
            preset,
            CustomQuotaPreset::DeepSeek
                | CustomQuotaPreset::SiliconFlow
                | CustomQuotaPreset::Moonshot
        ) {
            assert!(fetched
                .windows
                .iter()
                .all(|window| window.kind == "balance"));
            assert!(fetched
                .windows
                .iter()
                .all(|window| window.used_percent.is_none()));
        }
    }
}
