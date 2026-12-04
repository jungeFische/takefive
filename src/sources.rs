//! Commands to the sources. Whether a source plays, the core sees at its
//! PipeWire stream (README, "Wer spielt, zeigt PipeWire"); the modules here
//! only act on their source.
//!
//! - pibuz: `POST /api/playback/pause` on its control API (loopback only).
//! - Soloist and AirPlay follow with S5.1 and S5.3.

use std::time::Duration;

use log::{info, warn};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

use crate::config::Config;
use crate::state::Source;

/// How long a command may take before the core gives up on it.
const TIMEOUT: Duration = Duration::from_secs(3);

/// Pauses a source. Failures are logged; the core carries on, the stream of
/// the source stays parked anyway.
pub async fn pause(cfg: &Config, source: Source) {
    let result = match source {
        Source::Pibuz => http_post(&cfg.sources.pibuz.api, "/api/playback/pause").await,
        other => Err(format!("no module for {other:?} yet")),
    };
    match result {
        Ok(()) => info!("paused {source:?}"),
        Err(e) => warn!("pause {source:?}: {e}"),
    }
}

/// A POST without body over plain HTTP/1.1. Enough for the loopback control
/// APIs of the sources; no TLS, no redirects.
pub async fn http_post(base: &str, path: &str) -> Result<(), String> {
    let rest = base
        .strip_prefix("http://")
        .ok_or_else(|| format!("{base}: only http:// is supported"))?;
    let (host, prefix) = match rest.split_once('/') {
        Some((host, prefix)) => (host, format!("/{}", prefix.trim_end_matches('/'))),
        None => (rest, String::new()),
    };
    let prefix = if prefix == "/" { String::new() } else { prefix };
    let request = format!(
        "POST {prefix}{path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    let exchange = async {
        let mut stream = TcpStream::connect(host).await?;
        stream.write_all(request.as_bytes()).await?;
        let mut response = Vec::new();
        stream.take(64 * 1024).read_to_end(&mut response).await?;
        Ok::<_, std::io::Error>(response)
    };
    let response = timeout(TIMEOUT, exchange)
        .await
        .map_err(|_| format!("{host}: no answer within {TIMEOUT:?}"))?
        .map_err(|e| format!("{host}: {e}"))?;
    let status_line = response
        .split(|&b| b == b'\n')
        .next()
        .map(|l| String::from_utf8_lossy(l).trim().to_string())
        .unwrap_or_default();
    match status_line.split_whitespace().nth(1) {
        Some(code) if code.starts_with('2') => Ok(()),
        _ => Err(format!("POST {path}: {status_line}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    /// A server that answers one request with `reply` and returns the request.
    async fn serve_once(reply: &'static str) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let handle = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = vec![0; 4096];
            let n = s.read(&mut buf).await.unwrap();
            s.write_all(reply.as_bytes()).await.unwrap();
            String::from_utf8_lossy(&buf[..n]).to_string()
        });
        (addr, handle)
    }

    #[tokio::test]
    async fn posts_and_accepts_2xx() {
        let (addr, server) = serve_once("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}").await;
        http_post(&format!("http://{addr}"), "/api/playback/pause")
            .await
            .unwrap();
        let request = server.await.unwrap();
        assert!(
            request.starts_with("POST /api/playback/pause HTTP/1.1\r\n"),
            "{request}"
        );
        assert!(request.contains(&format!("Host: {addr}\r\n")));
        // pibuz rejects requests with an Origin header.
        assert!(!request.to_lowercase().contains("origin:"));
    }

    #[tokio::test]
    async fn base_path_is_kept() {
        let (addr, server) = serve_once("HTTP/1.1 204 No Content\r\n\r\n").await;
        http_post(&format!("http://{addr}/pibuz/"), "/api/playback/pause")
            .await
            .unwrap();
        assert!(
            server
                .await
                .unwrap()
                .starts_with("POST /pibuz/api/playback/pause ")
        );
    }

    #[tokio::test]
    async fn errors_are_reported() {
        let (addr, _server) = serve_once("HTTP/1.1 500 Internal Server Error\r\n\r\n").await;
        let e = http_post(&format!("http://{addr}"), "/x")
            .await
            .unwrap_err();
        assert!(e.contains("500"), "{e}");
        assert!(http_post("https://127.0.0.1:1", "/x").await.is_err());
        // Nothing listens on port 1.
        assert!(http_post("http://127.0.0.1:1", "/x").await.is_err());
    }
}
