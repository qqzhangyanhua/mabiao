//! 由分项环境变量拼 PostgreSQL 连接串。
//!
//! 用户名和密码按 RFC 3986 userinfo 做百分号编码，避免密码里的 `@ : / # %`
//! 把连接串拆开。调用方已经给了完整的 `DATABASE_URL` 时原样使用。

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectParts {
    pub user: String,
    pub password: String,
    pub host: String,
    pub port: String,
    pub name: String,
}

pub fn resolve(explicit: Option<&str>, parts: Option<ConnectParts>) -> Result<String, String> {
    if let Some(url) = explicit.map(str::trim).filter(|url| !url.is_empty()) {
        return Ok(url.to_string());
    }
    let parts = parts.ok_or_else(missing)?;
    if parts.password.is_empty() {
        return Err(missing());
    }
    Ok(from_parts(&parts))
}

pub fn parts_from_env() -> Result<ConnectParts, String> {
    let password = std::env::var("POSTGRES_PASSWORD").unwrap_or_default();
    if password.is_empty() {
        return Err(missing());
    }
    Ok(ConnectParts {
        user: env_or("POSTGRES_USER", "mabiao"),
        password,
        host: env_or("POSTGRES_HOST", "postgres"),
        port: env_or("POSTGRES_PORT", "5432"),
        name: env_or("POSTGRES_DB", "mabiao"),
    })
}

pub fn from_parts(parts: &ConnectParts) -> String {
    format!(
        "postgres://{}:{}@{}:{}/{}",
        encode_userinfo(&parts.user),
        encode_userinfo(&parts.password),
        parts.host,
        parts.port,
        parts.name
    )
}

fn missing() -> String {
    "缺少数据库连接串：设置 DATABASE_URL，或设置 POSTGRES_PASSWORD".to_string()
}

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn encode_userinfo(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ConnectParts {
        ConnectParts {
            user: "mabiao".to_string(),
            password: "p@ss/w:rd#1%".to_string(),
            host: "postgres".to_string(),
            port: "5432".to_string(),
            name: "mabiao".to_string(),
        }
    }

    #[test]
    fn special_characters_stay_inside_the_password() {
        let url = from_parts(&sample());
        assert_eq!(url.matches('@').count(), 1);
        assert_eq!(
            url,
            "postgres://mabiao:p%40ss%2Fw%3Ard%231%25@postgres:5432/mabiao"
        );
    }

    #[test]
    fn explicit_url_wins_and_missing_parts_fail() {
        assert_eq!(
            resolve(Some("postgres://explicit/db"), None).unwrap(),
            "postgres://explicit/db"
        );
        assert!(resolve(None, None)
            .unwrap_err()
            .contains("POSTGRES_PASSWORD"));
        assert!(resolve(Some("  "), Some(sample()))
            .unwrap()
            .contains("p%40ss"));
    }
}
