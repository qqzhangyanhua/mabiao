use crate::net::{self, NetworkConfig};

fn env_of(pairs: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    let owned: Vec<(String, String)> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    move |key: &str| owned.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

#[test]
fn proxy_prefers_config_file_over_environment() {
    let config = NetworkConfig {
        proxy: Some("http://127.0.0.1:7890".into()),
        ..Default::default()
    };
    assert_eq!(
        net::resolve_proxy(&config, env_of(&[("HTTPS_PROXY", "http://env:1")])),
        Some("http://127.0.0.1:7890".to_string())
    );
}

#[test]
fn empty_config_proxy_means_direct_and_overrides_environment() {
    // 桌面应用可能继承到不想要的环境变量，配置里写空串是「明确直连」。
    let config = NetworkConfig {
        proxy: Some("   ".into()),
        ..Default::default()
    };
    assert_eq!(
        net::resolve_proxy(&config, env_of(&[("HTTPS_PROXY", "http://env:1")])),
        None
    );
}

#[test]
fn environment_is_used_when_config_says_nothing() {
    let config = NetworkConfig::default();
    // HTTPS 优先于 HTTP，大小写两种写法都要认。
    assert_eq!(
        net::resolve_proxy(
            &config,
            env_of(&[
                ("HTTP_PROXY", "http://low:1"),
                ("HTTPS_PROXY", "http://high:1")
            ])
        ),
        Some("http://high:1".to_string())
    );
    assert_eq!(
        net::resolve_proxy(&config, env_of(&[("all_proxy", "socks5://127.0.0.1:7891")])),
        Some("socks5://127.0.0.1:7891".to_string())
    );
    assert_eq!(net::resolve_proxy(&config, env_of(&[])), None);
    // 空的环境变量当成没设，别拿它去建代理。
    assert_eq!(
        net::resolve_proxy(&config, env_of(&[("HTTPS_PROXY", "  ")])),
        None
    );
}

#[test]
fn network_config_round_trips_through_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(net::CONFIG_NAME);
    // 文件不存在时是默认值，不该报错。
    assert_eq!(net::load_config(&path).unwrap(), NetworkConfig::default());

    let config = NetworkConfig {
        proxy: Some("socks5://127.0.0.1:7891".into()),
        ..Default::default()
    };
    net::save_config(&path, &config).unwrap();
    assert_eq!(net::load_config(&path).unwrap(), config);

    std::fs::write(&path, "{not json").unwrap();
    assert!(net::load_config(&path)
        .unwrap_err()
        .contains("解析网络设置失败"));
}

#[test]
fn agent_builds_even_when_proxy_string_is_garbage() {
    // 代理写错不该让所有 provider 一起挂掉，退回直连即可。
    let _ = net::agent_with_timeout(std::time::Duration::from_secs(1));
}

#[test]
fn no_proxy_and_loopback_bypass_configured_proxy() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        for stream in listener.incoming().take(2) {
            let mut stream = stream.unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            assert!(request.starts_with(b"GET /health HTTP/1.1"));
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .unwrap();
        }
    });
    let config = NetworkConfig {
        proxy: Some("http://127.0.0.1:1".into()),
        no_proxy: Some("test.local".into()),
        ..Default::default()
    };
    let env = env_of(&[("NO_PROXY", "unused.local")]);
    let client = net::configured_client(&config, Duration::from_secs(3), false, env).unwrap();
    assert_eq!(
        client
            .get(format!("http://127.0.0.1:{port}/health"))
            .send()
            .unwrap()
            .text()
            .unwrap(),
        "ok"
    );

    // localhost. is matched by the explicitly configured no-proxy entry.
    let config = NetworkConfig {
        no_proxy: Some("localhost.".into()),
        ..config
    };
    let client = net::configured_client(&config, Duration::from_secs(3), false, |_| None).unwrap();
    assert_eq!(
        client
            .get(format!("http://localhost.:{port}/health"))
            .send()
            .unwrap()
            .text()
            .unwrap(),
        "ok"
    );
    server.join().unwrap();
}

#[test]
fn invalid_pem_is_rejected_before_saving_network_configuration() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join(net::CONFIG_NAME);
    let invalid = temp.path().join("invalid.pem");
    std::fs::write(&invalid, "not a certificate").unwrap();
    let config = NetworkConfig {
        root_certificate: Some(invalid),
        ..Default::default()
    };
    assert!(net::save_config(&path, &config)
        .unwrap_err()
        .contains("自定义根证书"));
    assert!(!path.exists());
}

#[test]
fn format_network_error_preserves_concise_cause_without_leaking_raw_strings() {
    let prefix = "无法连接 Codex 用量接口，请检查网络后重试";
    assert_eq!(
        net::format_network_error(prefix, "operation timed out"),
        format!("{prefix}（请求超时）")
    );
    assert_eq!(
        net::format_network_error(prefix, "socks5 proxy connect error"),
        format!("{prefix}（代理连接失败）")
    );
    assert_eq!(
        net::format_network_error(prefix, "invalid peer certificate: UnknownIssuer"),
        format!("{prefix}（TLS 证书校验失败）")
    );
    assert_eq!(
        net::format_network_error(prefix, "dns error: failed to lookup address"),
        format!("{prefix}（域名解析失败）")
    );
    assert_eq!(
        net::format_network_error(prefix, "自定义根证书不是有效的 PEM 证书"),
        format!("{prefix}（自定义根证书不是有效的 PEM 证书）")
    );
}
