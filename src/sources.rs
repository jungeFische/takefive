//! Commands to the sources. Whether a source plays, the core sees at its
//! PipeWire stream (README, "Wer spielt, zeigt PipeWire"); the modules here
//! only act on their source.
//!
//! - pibuz: `POST /api/playback/pause` on its control API (loopback only).
//! - Soloist: `{"type":"command","command":"pause"}` on its WebSocket API
//!   (loopback only). `pause` keeps the device selected in the app;
//!   `deactivate` would leave a stuck track on the phone (R4).
//! - AirPlay: `Pause` over MPRIS on the session bus, through `busctl` like
//!   PipeWire through `pw-metadata`. shairport-sync passes it on to the
//!   sender. `RemoteControl.Available` is not checked: it says `false` even
//!   when the control works (R3).
//! - Webradio: `stop` on mpv's socket; a radio stream does not resume
//!   (`webradio`).

use std::process::Stdio;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use log::{debug, info, warn};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::process::Command;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

use crate::config::Config;
use crate::state::Source;

/// How long a command may take before the core gives up on it.
const TIMEOUT: Duration = Duration::from_secs(3);

/// Pauses a source. Failures are logged; the core carries on, the stream of
/// the source stays parked anyway.
pub async fn pause(cfg: &Config, source: Source) {
    let result = match source {
        Source::Pibuz => http_post(&cfg.sources.pibuz.api, "/api/playback/pause").await,
        Source::Soloist => ws_command(&cfg.sources.soloist.ws, "pause").await,
        Source::Airplay => {
            run(
                "busctl",
                &[
                    "--user",
                    "call",
                    crate::mpris::SHAIRPORT,
                    "/org/mpris/MediaPlayer2",
                    "org.mpris.MediaPlayer2.Player",
                    "Pause",
                ],
            )
            .await
        }
        Source::Webradio => {
            crate::webradio::command(
                &cfg.sources.webradio.socket_path(),
                serde_json::json!(["stop"]),
            )
            .await
        }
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

/// Sends one command over a fresh WebSocket connection and waits for
/// Soloist's `command_result` (or `error`). Other events that arrive in
/// between are skipped.
pub async fn ws_command(url: &str, command: &str) -> Result<(), String> {
    let exchange = async {
        let (mut ws, _) = tokio_tungstenite::connect_async(url)
            .await
            .map_err(|e| e.to_string())?;
        let request = serde_json::json!({"type": "command", "command": command});
        ws.send(Message::text(request.to_string()))
            .await
            .map_err(|e| e.to_string())?;
        while let Some(message) = ws.next().await {
            let Message::Text(text) = message.map_err(|e| e.to_string())? else {
                continue;
            };
            let Ok(event) = serde_json::from_str::<serde_json::Value>(&text) else {
                continue;
            };
            debug!("{url}: {} event", event["type"]);
            match event["type"].as_str() {
                Some("command_result") => {
                    let _ = ws.close(None).await;
                    return Ok(());
                }
                Some("error") => {
                    return Err(format!("{command}: {}", event["message"]));
                }
                _ => {}
            }
        }
        Err(format!("{command}: connection closed without an answer"))
    };
    timeout(TIMEOUT, exchange)
        .await
        .map_err(|_| format!("{url}: no answer within {TIMEOUT:?}"))?
}

/// Runs a command with the usual time limit. Errors carry its stderr.
pub async fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = timeout(TIMEOUT, output)
        .await
        .map_err(|_| format!("{program}: no answer within {TIMEOUT:?}"))?
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(format!("{program}: {} {}", output.status, stderr.trim()))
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

    /// A WebSocket server that reads one command, sends `replies` and
    /// returns the command.
    async fn ws_serve_once(
        replies: &'static [&'static str],
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let handle = tokio::spawn(async move {
            let (s, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(s).await.unwrap();
            let command = loop {
                if let Message::Text(t) = ws.next().await.unwrap().unwrap() {
                    break t.to_string();
                }
            };
            for r in replies {
                ws.send(Message::text(*r)).await.unwrap();
            }
            // Keep the connection open until the client closes it.
            while let Some(Ok(_)) = ws.next().await {}
            command
        });
        (url, handle)
    }

    #[tokio::test]
    async fn ws_command_waits_for_the_result() {
        let (url, server) = ws_serve_once(&[
            r#"{"type":"state","is_playing":true}"#,
            r#"{"type":"command_result","command":"pause"}"#,
        ])
        .await;
        ws_command(&url, "pause").await.unwrap();
        let sent: serde_json::Value = serde_json::from_str(&server.await.unwrap()).unwrap();
        assert_eq!(
            sent,
            serde_json::json!({"type": "command", "command": "pause"})
        );
    }

    #[tokio::test]
    async fn ws_command_reports_errors() {
        let (url, _server) =
            ws_serve_once(&[r#"{"type":"error","message":"not logged in"}"#]).await;
        let e = ws_command(&url, "pause").await.unwrap_err();
        assert!(e.contains("not logged in"), "{e}");
        // Nothing listens on port 1.
        assert!(ws_command("ws://127.0.0.1:1", "pause").await.is_err());
    }

    #[tokio::test]
    async fn run_reports_status_and_stderr() {
        run("true", &[]).await.unwrap();
        let e = run("sh", &["-c", "echo no such service >&2; exit 1"])
            .await
            .unwrap_err();
        assert!(e.contains("no such service"), "{e}");
        assert!(run("/nonexistent/busctl", &[]).await.is_err());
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
