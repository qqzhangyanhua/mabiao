//! 容器健康检查。连本机 `/healthz`，不打开数据库。
//!
//! 运行中的服务自己对 PostgreSQL 执行 `SELECT 1`。这个进程只看 HTTP 结果，
//! 所以镜像里不需要 curl，也没有 `DATABASE_URL` 也能启动。

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

pub fn probe(bind: &str) -> Result<(), String> {
    let port = port_of(bind)?;
    let addr: SocketAddr = format!("127.0.0.1:{port}")
        .parse()
        .map_err(|error| format!("健康检查地址无效：{error}"))?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|error| format!("健康检查连不上 {addr}：{error}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .map_err(|error| error.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .map_err(|error| error.to_string())?;
    stream
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .map_err(|error| format!("健康检查写请求失败：{error}"))?;
    let mut body = Vec::new();
    stream
        .read_to_end(&mut body)
        .map_err(|error| format!("健康检查读响应失败：{error}"))?;
    let text = String::from_utf8_lossy(&body);
    if response_is_ok(&text) {
        Ok(())
    } else {
        let status = text.lines().next().unwrap_or("empty");
        Err(format!("健康检查未通过：{status}"))
    }
}

pub fn port_of(bind: &str) -> Result<u16, String> {
    let bind = bind.trim();
    let port = bind.rsplit_once(':').map(|(_, port)| port).unwrap_or(bind);
    port.parse::<u16>()
        .map_err(|_| format!("无法从绑定地址解析端口：{bind}"))
}

pub fn response_is_ok(raw: &str) -> bool {
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or(("", raw));
    let status = head.lines().next().unwrap_or("");
    status.split_whitespace().nth(1) == Some("200") && body.trim() == "ok"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn port_comes_from_the_bind_address() {
        assert_eq!(port_of("0.0.0.0:8080").unwrap(), 8080);
        assert_eq!(port_of("[::]:8080").unwrap(), 8080);
        assert!(port_of("nope").is_err());
    }

    #[test]
    fn ok_body_passes_and_other_status_fails() {
        assert!(response_is_ok(
            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok"
        ));
        assert!(!response_is_ok("HTTP/1.1 500 Internal\r\n\r\nok"));
        assert!(!response_is_ok("HTTP/1.1 200 OK\r\n\r\nno"));
    }

    #[test]
    fn probe_talks_to_a_local_listener() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut buf = [0_u8; 512];
            let _ = sock.read(&mut buf);
            sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .unwrap();
        });
        probe(&format!("127.0.0.1:{port}")).unwrap();
        server.join().unwrap();
    }
}
