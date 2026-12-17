use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use url::Url;

use crate::official_quota::accounts::{
    load_resolved, open_antigravity_authorize, poll_antigravity_oauth_login,
    start_antigravity_oauth_login, submit_antigravity_oauth_callback, AntigravityOauthEndpoints,
    AntigravityOauthPoll, QuotaAccountPaths, QuotaAccountSource,
};

const ACCESS: &str = "ya29.antigravity-oauth-access-token";
const REFRESH: &str = "1//antigravity-oauth-refresh-token";
const EMAIL: &str = "ag-oauth@example.com";
const AUTH_CODE: &str = "4/0A-antigravity-auth-code";

fn sample_id_token() -> String {
    let header = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256"}"#);
    let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(format!(r#"{{"email":"{EMAIL}","sub":"google-sub-123"}}"#));
    format!("{header}.{payload}.sig")
}

struct StubGoogle {
    base: String,
    token_requests: Arc<Mutex<Vec<String>>>,
}

impl StubGoogle {
    fn start(good_secret: &'static str, include_id_token: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let token_requests = Arc::new(Mutex::new(Vec::new()));
        let reqs_bg = Arc::clone(&token_requests);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                handle_stub(stream, &reqs_bg, good_secret, include_id_token);
            }
        });
        Self {
            base: format!("http://{addr}"),
            token_requests,
        }
    }
}

fn handle_stub(
    mut stream: std::net::TcpStream,
    token_requests: &Mutex<Vec<String>>,
    good_secret: &str,
    include_id_token: bool,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    let mut expected_total: Option<usize> = None;
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if expected_total.is_none() {
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&raw[..pos]);
                        let content_len = head
                            .lines()
                            .find_map(|line| {
                                let (name, val) = line.split_once(':')?;
                                name.eq_ignore_ascii_case("content-length")
                                    .then(|| val.trim().parse::<usize>().ok())
                                    .flatten()
                            })
                            .unwrap_or(0);
                        expected_total = Some(pos + 4 + content_len);
                    }
                }
                if let Some(total) = expected_total {
                    if raw.len() >= total {
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let first_line = text.lines().next().unwrap_or("");
    let body = text.split_once("\r\n\r\n").map_or("", |(_, b)| b);
    let (status, response_body) = if first_line.starts_with("POST /token") {
        token_requests.lock().unwrap().push(body.to_string());
        if !body.contains(&format!("client_secret={good_secret}")) {
            (401, r#"{"error":"invalid_client"}"#.to_string())
        } else if include_id_token {
            (
                200,
                serde_json::json!({
                    "access_token": ACCESS,
                    "refresh_token": REFRESH,
                    "expires_in": 3599,
                    "id_token": sample_id_token(),
                })
                .to_string(),
            )
        } else {
            (
                200,
                serde_json::json!({
                    "access_token": ACCESS,
                    "refresh_token": REFRESH,
                    "expires_in": 3599,
                })
                .to_string(),
            )
        }
    } else if first_line.starts_with("GET /oauth2/v2/userinfo") {
        (200, serde_json::json!({ "email": EMAIL }).to_string())
    } else {
        (404, "{}".to_string())
    };
    let reason = if status == 200 { "OK" } else { "Unauthorized" };
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response_body}",
        response_body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

#[test]
fn antigravity_oauth_callback_tries_candidate_secrets_and_stores_private_oauth_account() {
    let bad_secret = "stub-bad-secret-value";
    let good_secret = "stub-good-secret-value";
    let client_id = "111111111111-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.apps.googleusercontent.com";
    let stub = StubGoogle::start(good_secret, true);
    let dir = tempfile::tempdir().unwrap();
    let paths = QuotaAccountPaths::in_dir(dir.path());
    let backoff = dir.path().join("backoff.json");
    let agent = crate::net::configured_client(
        &crate::net::NetworkConfig::default(),
        Duration::from_secs(5),
        false,
        |_| None,
    )
    .unwrap();

    let login = start_antigravity_oauth_login(
        &AntigravityOauthEndpoints::from_base(&stub.base),
        &[
            (client_id.to_string(), bad_secret.to_string()),
            (client_id.to_string(), good_secret.to_string()),
        ],
    )
    .unwrap();
    assert!(login.listening());
    let auth_url = Url::parse(login.authorize_url()).unwrap();
    assert!(login.authorize_url().contains("access_type=offline"));
    assert!(login.authorize_url().contains("prompt=consent"));
    assert!(login.authorize_url().contains("code_challenge_method=S256"));
    assert_eq!(
        auth_url
            .query_pairs()
            .find(|(k, _)| k == "client_id")
            .map(|(_, v)| v.into_owned())
            .as_deref(),
        Some(client_id)
    );

    // 未收到回调前返回 Pending。
    assert_eq!(
        poll_antigravity_oauth_login(&login, &agent, &paths, &backoff).unwrap(),
        AntigravityOauthPoll::Pending
    );

    // 模拟浏览器重定向回本地监听端口。
    let callback = format!(
        "{}?code={}&state={}",
        login.redirect_uri(),
        AUTH_CODE,
        login.state()
    );
    let callback_resp = agent.get(&callback).send().unwrap();
    assert_eq!(callback_resp.status().as_u16(), 200);

    let polled = poll_antigravity_oauth_login(&login, &agent, &paths, &backoff).unwrap();
    let AntigravityOauthPoll::Authorized { saved } = polled else {
        panic!("expected Authorized, got {polled:?}");
    };
    assert_eq!(saved.panel.accounts.len(), 1);
    assert_eq!(saved.panel.accounts[0].provider, "antigravity");
    assert_eq!(saved.panel.accounts[0].hint, EMAIL);
    assert_eq!(saved.panel.accounts[0].source, QuotaAccountSource::Oauth);

    // 先试第一个错误 secret 收到 invalid_client，再换第二个成功。
    assert_eq!(stub.token_requests.lock().unwrap().len(), 2);

    // 密钥文件不落盘 id_token 也不落盘 Google client_secret。
    let secrets_raw = std::fs::read_to_string(&paths.secrets).unwrap();
    assert!(secrets_raw.contains(ACCESS));
    assert!(secrets_raw.contains(REFRESH));
    assert!(!secrets_raw.contains(&sample_id_token()));
    assert!(!secrets_raw.contains(good_secret));

    let resolved = load_resolved(&paths);
    assert_eq!(resolved[0].config.fingerprint, EMAIL);
}

#[test]
fn antigravity_oauth_paste_callback_falls_back_to_userinfo_and_rejects_bad_state() {
    let good_secret = "stub-good-secret-value";
    let client_id = "111111111111-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.apps.googleusercontent.com";
    let stub = StubGoogle::start(good_secret, false);
    let dir = tempfile::tempdir().unwrap();
    let paths = QuotaAccountPaths::in_dir(dir.path());
    let backoff = dir.path().join("backoff.json");
    let agent = crate::net::configured_client(
        &crate::net::NetworkConfig::default(),
        Duration::from_secs(5),
        false,
        |_| None,
    )
    .unwrap();

    let login = start_antigravity_oauth_login(
        &AntigravityOauthEndpoints::from_base(&stub.base),
        &[(client_id.to_string(), good_secret.to_string())],
    )
    .unwrap();

    // state 不匹配必须拒绝。
    let bad_url = format!(
        "{}?code={AUTH_CODE}&state=wrong-state",
        login.redirect_uri()
    );
    let err =
        submit_antigravity_oauth_callback(&login, &agent, &bad_url, &paths, &backoff).unwrap_err();
    assert!(err.contains("状态对不上"), "err={err}");

    // 正确回调链接走粘贴提交，且无 id_token 时回落 userinfo 取 email。
    let good_url = format!(
        "{}?code={AUTH_CODE}&state={}",
        login.redirect_uri(),
        login.state()
    );
    let saved =
        submit_antigravity_oauth_callback(&login, &agent, &good_url, &paths, &backoff).unwrap();
    assert_eq!(saved.panel.accounts[0].hint, EMAIL);

    // 只允许打开 accounts.google.com 的 https 地址。
    assert!(open_antigravity_authorize("https://evil.example.com/auth").is_err());
    assert!(open_antigravity_authorize("http://accounts.google.com/o/oauth2/v2/auth").is_err());
}
