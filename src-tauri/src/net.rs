//! 所有对外请求的出口：统一在这里决定走不走代理。
//!
//! 之前每处都是裸的 `ureq::get/post`，而 ureq 不会自己读 `HTTPS_PROXY` 之类的环境变量，
//! 结果是必须走代理才能出网的用户，每一家 provider 都连不上。
//!
//! 解析顺序：应用数据目录下的 `network.json` > 环境变量。之所以两者都要——
//! 桌面应用是从图形界面启动的，拿不到用户在 shell profile 里 export 的变量，
//! 光靠环境变量对 GUI 场景等于没有。

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const CONFIG_NAME: &str = "network.json";
const ENV_KEYS: [&str; 6] = [
    "HTTPS_PROXY",
    "https_proxy",
    "ALL_PROXY",
    "all_proxy",
    "HTTP_PROXY",
    "http_proxy",
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NetworkConfig {
    /// `http://host:port` / `socks5://host:port`，可带 `user:pass@`。
    /// 空串表示「显式不走代理」，用来盖掉环境变量。
    pub proxy: Option<String>,
    #[serde(default)]
    pub no_proxy: Option<String>,
    #[serde(default)]
    pub root_certificate: Option<PathBuf>,
}

pub fn config_path() -> PathBuf {
    crate::paths::app_data_dir().join(CONFIG_NAME)
}

pub fn load_config(path: &Path) -> Result<NetworkConfig, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|error| format!("解析网络设置失败：{error}"))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(NetworkConfig::default()),
        Err(error) => Err(format!("读取网络设置失败：{error}")),
    }
}

pub fn save_config(path: &Path, config: &NetworkConfig) -> Result<(), String> {
    if let Some(proxy) = config
        .proxy
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        parse_proxy(proxy)?;
    }
    if config.root_certificate.is_some() {
        configured_client(config, Duration::from_secs(5), false, |_| None)?;
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let parent = path.parent().ok_or("网络配置路径无父目录")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(&mut temp, config).map_err(|e| e.to_string())?;
    temp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

/// 配置文件里写了就以它为准（空串 = 明确不用代理）；没写才回落到环境变量。
pub fn resolve_proxy(
    config: &NetworkConfig,
    env: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    if let Some(configured) = config.proxy.as_deref() {
        let trimmed = configured.trim();
        return if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    ENV_KEYS.into_iter().find_map(|key| {
        env(key)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    })
}

fn current_proxy() -> Option<String> {
    let config = load_config(&config_path()).unwrap_or_else(|error| {
        eprintln!("{error}");
        NetworkConfig::default()
    });
    resolve_proxy(&config, |key| std::env::var(key).ok())
}

/// 建一个带代理的 agent。代理串解析不了就退回直连——宁可直连成功，
/// 也不要因为配置写错让所有 provider 一起挂掉；错误在刷新时自然会暴露。
pub fn agent_with_timeout(timeout: Duration) -> ureq::Agent {
    build_agent(ureq::AgentBuilder::new().timeout(timeout))
}

pub fn http_client(
    timeout: Duration,
    redirects: bool,
) -> Result<reqwest::blocking::Client, String> {
    let config = load_config(&config_path())?;
    configured_client(&config, timeout, redirects, |key| std::env::var(key).ok())
}

pub(crate) fn configured_client(
    config: &NetworkConfig,
    timeout: Duration,
    redirects: bool,
    env: impl Fn(&str) -> Option<String>,
) -> Result<reqwest::blocking::Client, String> {
    let mut builder = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(timeout)
        .tls_certs_merge(root_certificates(config)?);
    if !redirects {
        builder = builder.redirect(reqwest::redirect::Policy::none());
    }
    if let Some(raw) = resolve_proxy(config, &env) {
        let bypass = config
            .no_proxy
            .clone()
            .or_else(|| env("NO_PROXY"))
            .or_else(|| env("no_proxy"));
        let bypass = format!(
            "localhost,127.0.0.0/8,::1,{}",
            bypass.as_deref().unwrap_or("")
        );
        match parse_proxy(&raw) {
            Ok(proxy) => {
                builder = builder.proxy(proxy.no_proxy(reqwest::NoProxy::from_string(&bypass)))
            }
            Err(error) if config.proxy.is_none() => eprintln!("环境变量代理配置无法使用：{error}"),
            Err(error) => return Err(error),
        }
    }
    builder.build().map_err(|error| {
        if config.root_certificate.is_some() {
            format!("无法载入自定义根证书：{error}")
        } else {
            format!("初始化网络连接失败：{error}")
        }
    })
}

fn parse_proxy(raw: &str) -> Result<reqwest::Proxy, String> {
    let url = if raw.contains("://") {
        raw.to_string()
    } else {
        format!("http://{raw}")
    };
    let error = || "代理地址无效，请填写 HTTP、HTTPS 或 SOCKS5 代理地址".to_string();
    let parsed = url::Url::parse(&url).map_err(|_| error())?;
    if !matches!(
        parsed.scheme(),
        "http" | "https" | "socks5" | "socks5h" | "socks4" | "socks4a"
    ) || !parsed.has_host()
    {
        return Err(error());
    }
    reqwest::Proxy::all(parsed).map_err(|_| error())
}

fn root_certificates(config: &NetworkConfig) -> Result<Vec<reqwest::Certificate>, String> {
    let Some(path) = &config.root_certificate else {
        return Ok(Vec::new());
    };
    if !path.is_absolute() || !path.is_file() {
        return Err("自定义根证书路径无效，请填写 PEM 文件的绝对路径".into());
    }
    let pem = std::fs::read(path).map_err(|error| format!("无法读取自定义根证书：{error}"))?;
    let certs = reqwest::Certificate::from_pem_bundle(&pem)
        .map_err(|_| "自定义根证书不是有效的 PEM 证书".to_string())?;
    if certs.is_empty() {
        return Err("PEM 文件中没有可用的自定义根证书".into());
    }
    Ok(certs)
}

fn build_agent(builder: ureq::AgentBuilder) -> ureq::Agent {
    match current_proxy().and_then(|raw| ureq::Proxy::new(raw).ok()) {
        Some(proxy) => builder.proxy(proxy).build(),
        None => builder.build(),
    }
}
