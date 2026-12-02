use aes_gcm::aead::consts::U16;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::aes::Aes256;
use aes_gcm::{AesGcm, Key, Nonce};
use base64::Engine;
use chrono::{DateTime, Utc};

use crate::official_quota::droid;

type Gcm16 = AesGcm<Aes256, U16>;

fn at(raw: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw)
        .unwrap()
        .with_timezone(&Utc)
}

/// 真机响应的形状：两个额度池，各三档。
const LIVE_SHAPE: &str = r#"{
    "usesTokenRateLimitsBilling": true,
    "limits": {
        "standard": {
            "fiveHour": { "usedPercent": 1, "windowEnd": "2026-08-21T19:39:28.232Z", "secondsRemaining": 17329 },
            "weekly":   { "usedPercent": 3, "windowEnd": "2026-08-28T04:34:07.665Z", "secondsRemaining": 567809 },
            "monthly":  { "usedPercent": 6, "windowEnd": "2026-09-19T04:38:58.577Z", "secondsRemaining": 2468900 }
        },
        "core": {
            "fiveHour": { "usedPercent": 80, "windowEnd": "2026-08-20T17:05:57.869Z", "secondsRemaining": null },
            "weekly":   { "usedPercent": 40, "windowEnd": "2026-08-27T12:05:57.869Z", "secondsRemaining": 508519 },
            "monthly":  { "usedPercent": 15, "windowEnd": "2026-09-19T12:05:57.869Z", "secondsRemaining": 2495719 }
        }
    },
    "extraUsageBalanceCents": 0
}"#;

#[test]
fn droid_quota_shows_the_standard_pool_and_skips_core() {
    let windows = droid::parse_limits(LIVE_SHAPE, at("2026-08-21T14:00:00Z")).unwrap();
    let kinds: Vec<&str> = windows.iter().map(|w| w.kind.as_str()).collect();
    assert_eq!(kinds, ["five_hour", "weekly", "monthly"]);
    assert_eq!(windows[0].label, "标准 5 小时");
    assert_eq!(windows[0].used_percent, Some(1.0));
    assert_eq!(
        windows[0].resets_at.as_deref(),
        Some("2026-08-21T19:39:28.232+00:00")
    );
    assert!(windows
        .iter()
        .all(|window| !window.label.starts_with("Core")));

    let core_only = r#"{"limits":{"core":{"fiveHour":{"usedPercent":80,"windowEnd":"2026-08-21T19:39:28.232Z"},"weekly":{"usedPercent":40,"windowEnd":"2026-08-27T12:05:57.869Z"},"monthly":{"usedPercent":15,"windowEnd":"2026-09-19T12:05:57.869Z"}}}}"#;
    assert!(droid::parse_limits(core_only, at("2026-08-21T14:00:00Z")).is_err());
}

#[test]
fn droid_quota_keeps_bucket_without_window_end() {
    let raw = r#"{"limits":{"standard":{"weekly":{"usedPercent":12}}}}"#;
    let windows = droid::parse_limits(raw, at("2026-08-21T14:00:00Z")).unwrap();
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].kind, "weekly");
    assert_eq!(windows[0].resets_at, None);
}

#[test]
fn droid_quota_reports_structure_change_instead_of_empty() {
    assert!(droid::parse_limits("not json", at("2026-08-21T14:00:00Z")).is_err());
    assert!(droid::parse_limits(r#"{"ok":true}"#, at("2026-08-21T14:00:00Z")).is_err());
    // 有池但全部过期：说明账号当下没有计费窗，不是「0%」。
    let stale = droid::parse_limits(LIVE_SHAPE, at("2027-01-01T00:00:00Z"));
    assert!(stale.is_err());
}

#[test]
fn droid_credentials_decrypt_from_keyfile_triplet() {
    let engine = base64::engine::general_purpose::STANDARD;
    let key = [7u8; 32];
    let iv = [3u8; 16];
    let plain = r#"{"access_token":"tok-abc","refresh_token":"r","active_organization_id":"org"}"#;

    let sealed = Gcm16::new(&Key::<Gcm16>::try_from(key.as_slice()).unwrap())
        .encrypt(
            &Nonce::<U16>::try_from(iv.as_slice()).unwrap(),
            Payload {
                msg: plain.as_bytes(),
                aad: &[],
            },
        )
        .unwrap();
    // droid 把 tag 单独存一段，不是拼在密文尾部。
    let (ciphertext, tag) = sealed.split_at(sealed.len() - 16);
    let payload = format!(
        "{}:{}:{}",
        engine.encode(iv),
        engine.encode(tag),
        engine.encode(ciphertext)
    );

    let decrypted = droid::decrypt_credentials(&payload, &engine.encode(key)).unwrap();
    assert_eq!(decrypted, plain);
}

#[test]
fn droid_default_plaintext_prefers_loginkeychain_over_auth_json() {
    let engine = base64::engine::general_purpose::STANDARD;
    let key = [9u8; 32];
    let iv = [4u8; 16];
    let keychain_plain = r#"{"access_token":"keychain-ACCESS","refresh_token":"keychain-REFRESH","active_organization_id":"org_keychain"}"#;
    let sealed = Gcm16::new(&Key::<Gcm16>::try_from(key.as_slice()).unwrap())
        .encrypt(
            &Nonce::<U16>::try_from(iv.as_slice()).unwrap(),
            Payload {
                msg: keychain_plain.as_bytes(),
                aad: &[],
            },
        )
        .unwrap();
    let (ciphertext, tag) = sealed.split_at(sealed.len() - 16);
    let payload = format!(
        "{}:{}:{}",
        engine.encode(iv),
        engine.encode(tag),
        engine.encode(ciphertext)
    );
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("auth.v2.loginkeychain"), payload).unwrap();
    std::fs::write(
        dir.path().join("auth.json"),
        r#"{"access_token":"file-ACCESS","refresh_token":"file-REFRESH","active_organization_id":"org_file"}"#,
    )
    .unwrap();

    let with_key = droid::load_auth_plaintext_with(dir.path(), Some(&engine.encode(key)))
        .unwrap()
        .unwrap();
    assert!(with_key.contains("keychain-ACCESS"));
    assert!(with_key.contains("org_keychain"));
    assert!(!with_key.contains("file-ACCESS"));

    let explicit = droid::read_auth_plaintext_at(dir.path()).unwrap().unwrap();
    assert!(explicit.contains("file-ACCESS"));
    assert!(!explicit.contains("keychain-ACCESS"));

    let no_key = droid::load_auth_plaintext_with(dir.path(), None)
        .unwrap()
        .unwrap();
    assert!(no_key.contains("file-ACCESS"));
    assert!(!no_key.contains("keychain-ACCESS"));

    let wrong = droid::load_auth_plaintext_with(dir.path(), Some(&engine.encode([1u8; 32])))
        .unwrap()
        .unwrap();
    assert!(wrong.contains("file-ACCESS"));
}

/// `security find-generic-password -w` 找不到条目时退出码非 0（比如 44 = item not
/// found）；这种情况和「密钥为空」都要当成「这条存储不可用」，落回 keyfile-v2，
/// 不能直接报错断掉后面的兜底路径。
#[cfg(target_os = "macos")]
#[test]
fn droid_security_output_ignored_when_command_failed_or_empty() {
    assert_eq!(droid::parse_security_output(false, b"irrelevant"), None);
    assert_eq!(droid::parse_security_output(true, b""), None);
    assert_eq!(droid::parse_security_output(true, b"   \n"), None);
}

#[cfg(target_os = "macos")]
#[test]
fn droid_security_output_trims_trailing_newline() {
    assert_eq!(
        droid::parse_security_output(true, b"9k3F2m1z==\n"),
        Some("9k3F2m1z==".to_string())
    );
}

/// 真机抓包：`schedule[]` 三段——未来续订、当前生效、已结束，三段套餐名都一样，
/// 用来验证「挑 start_date 不晚于当前时间里最靠后那一段」选中的是中间那段。
/// 字段做了脱敏（客户 id/邮箱/余额换成占位值），结构原样保留。
const LIVE_SUBSCRIPTION_SCHEDULE: &str = r#"{
    "customer": { "email": "redacted@example.com", "balance": "0" },
    "schedule": [
        {
            "created_at": "2026-05-14T02:13:49+00:00",
            "start_date": "2027-01-24T08:00:00+00:00",
            "end_date": null,
            "plan": { "external_plan_id": null, "id": "plan_test", "name": "Factory Pro Annual Plan" }
        },
        {
            "created_at": "2026-07-13T21:25:32+00:00",
            "start_date": "2026-07-13T21:13:28+00:00",
            "end_date": "2027-01-24T08:00:00+00:00",
            "plan": { "external_plan_id": null, "id": "plan_test", "name": "Factory Pro Annual Plan" }
        },
        {
            "created_at": "2026-01-24T09:53:51+00:00",
            "start_date": "2026-01-24T09:53:51+00:00",
            "end_date": "2026-07-13T21:13:28+00:00",
            "plan": { "external_plan_id": null, "id": "plan_test", "name": "Factory Pro Annual Plan" }
        }
    ],
    "upcomingTierChanges": {
        "start_date": "2027-01-24T08:00:00+00:00",
        "plan": { "id": "plan_test", "name": "Factory Pro Annual Plan" }
    }
}"#;

#[test]
fn droid_subscription_plan_picks_the_schedule_entry_covering_now() {
    // 当前时间落在第二段（2026-07-13 ~ 2027-01-24）里，不是数组第一个也不是最后一个。
    assert_eq!(
        droid::parse_subscription_plan(LIVE_SUBSCRIPTION_SCHEDULE, at("2026-08-27T00:00:00Z"))
            .as_deref(),
        Some("Pro")
    );
    // 早于所有 start_date：还没到第一段，取不到当前套餐。
    assert!(
        droid::parse_subscription_plan(LIVE_SUBSCRIPTION_SCHEDULE, at("2025-01-01T00:00:00Z"))
            .is_none()
    );
}

#[test]
fn droid_subscription_plan_reads_tier_word_out_of_the_full_plan_name() {
    let now = at("2026-08-27T00:00:00Z");
    // `plan.name` 是「Factory Pro Annual Plan」这种整句，档次词夹在中间。
    assert_eq!(
        droid::parse_subscription_plan(
            r#"{"schedule":[{"start_date":"2026-01-01T00:00:00Z","plan":{"name":"Factory Business Plan"}}]}"#,
            now
        )
        .as_deref(),
        Some("Business")
    );
    assert_eq!(
        droid::parse_subscription_plan(
            r#"{"schedule":[{"start_date":"2026-01-01T00:00:00Z","plan":{"name":"Factory Max Monthly Plan"}}]}"#,
            now
        )
        .as_deref(),
        Some("Max")
    );
    // 认不出档次词、没有 schedule、或不是 JSON 都返回 None，不瞎猜。
    assert!(droid::parse_subscription_plan(
        r#"{"schedule":[{"start_date":"2026-01-01T00:00:00Z","plan":{"name":"Factory Custom Plan"}}]}"#,
        now
    )
    .is_none());
    assert!(droid::parse_subscription_plan(r#"{"ok":true}"#, now).is_none());
    assert!(droid::parse_subscription_plan("not json", now).is_none());
}

#[test]
fn droid_jwt_external_org_id_matches_the_x_factory_org_id_header() {
    use base64::Engine;
    let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let payload = engine.encode(r#"{"external_org_id":"org_test_abc123"}"#);
    let token = format!("header.{payload}.signature");
    assert_eq!(
        droid::parse_jwt_external_org_id(&token).as_deref(),
        Some("org_test_abc123")
    );
    assert_eq!(droid::parse_jwt_external_org_id("not-a-jwt"), None);
    assert_eq!(
        droid::parse_jwt_external_org_id(&format!(
            "header.{}.signature",
            engine.encode(r#"{"no_org_here":true}"#)
        )),
        None
    );
}

#[test]
fn droid_credentials_reject_bad_shape_and_key() {
    let engine = base64::engine::general_purpose::STANDARD;
    let good_key = engine.encode([7u8; 32]);
    assert!(droid::decrypt_credentials("only:two", &good_key).is_err());
    assert!(droid::decrypt_credentials("a:b:c", &engine.encode([7u8; 16])).is_err());
    let bogus = format!(
        "{}:{}:{}",
        engine.encode([3u8; 16]),
        engine.encode([0u8; 16]),
        engine.encode([9u8; 32])
    );
    assert!(droid::decrypt_credentials(&bogus, &good_key).is_err());
}
