//! The local interface of the core: `GET /api/state` and the same state as
//! server-sent events on `/api/events`. Later the web UI hangs off it.
//!
//! The device trusts the home network, so there is no login. What protects it
//! from web pages in some browser on the LAN is the check of `Host` and
//! `Origin` on every request (README, "Sicherheit"):
//!
//! - `Host` must be an IP address, `localhost`, the host name or a `.local`
//!   name. A DNS-rebinding page arrives with its own domain and is rejected.
//!   `.local` names only resolve through mDNS inside the LAN, and avahi may
//!   rename the device (`takefive-2.local`), so any of them is accepted.
//! - `Origin`, if present, must be `http://` plus that same `Host`: only the
//!   core's own pages may call it from a browser. Tools such as `curl` send
//!   no `Origin`.
//!
//! Requests that change something will only be accepted as POST.

use std::collections::HashSet;
use std::convert::Infallible;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Request, State as Shared};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::get;
use futures_util::stream::{self, Stream};
use log::{debug, error, info, warn};
use serde::Serialize;
use tokio::net::TcpListener;
use tokio::sync::watch;

use crate::state::{Route, Source};

/// What the interface shows. The main loop publishes a new one whenever it
/// changes.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct State {
    pub version: &'static str,
    /// The source the core chose, if any.
    pub active: Option<Source>,
    /// The stream on the DAC and its rate, if any.
    pub route: Option<Route>,
    /// Node name of the DAC sink, if it is there.
    pub dac: Option<String>,
    /// Sources whose stream is running.
    pub playing: Vec<Source>,
}

#[derive(Clone)]
struct Ctx {
    state: watch::Receiver<State>,
    hostname: String,
    reported: Arc<Reported>,
}

impl Ctx {
    fn new(state: watch::Receiver<State>, hostname: String) -> Self {
        Ctx {
            state,
            hostname,
            reported: Arc::default(),
        }
    }
}

/// At most this many rejected Host/Origin pairs are remembered; beyond that
/// every rejection is logged at debug level only.
const REPORTED_MAX: usize = 32;

/// Rejections already reported as a warning, by Host and Origin. A page in
/// some browser that keeps polling (an old Volumio tab asking for
/// `/socket.io/`) would otherwise fill the journal.
#[derive(Default)]
struct Reported(Mutex<HashSet<(Option<String>, Option<String>)>>);

impl Reported {
    /// True the first time a pair is seen, while there is room.
    fn first(&self, host: Option<&str>, origin: Option<&str>) -> bool {
        let mut seen = self.0.lock().unwrap_or_else(|e| e.into_inner());
        seen.len() < REPORTED_MAX && seen.insert((host.map(Into::into), origin.map(Into::into)))
    }
}

/// Serves the interface on `listen` until the program ends. A failed bind is
/// logged; the core keeps playing without the interface.
pub async fn serve(listen: String, hostname: String, state: watch::Receiver<State>) {
    let listener = match TcpListener::bind(&listen).await {
        Ok(l) => l,
        Err(e) => {
            error!("local interface: cannot listen on {listen}: {e}");
            return;
        }
    };
    info!("local interface on {listen}");
    if let Err(e) = axum::serve(listener, router(Ctx::new(state, hostname))).await {
        error!("local interface: {e}");
    }
}

fn router(ctx: Ctx) -> Router {
    Router::new()
        .route("/api/state", get(get_state))
        .route("/api/events", get(events))
        .layer(middleware::from_fn_with_state(ctx.clone(), guard))
        .with_state(ctx)
}

async fn get_state(Shared(ctx): Shared<Ctx>) -> Json<State> {
    Json(ctx.state.borrow().clone())
}

/// The current state at once, then every change. Keep-alive comments every
/// 15 s let clients notice a dead connection.
async fn events(Shared(ctx): Shared<Ctx>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let changes = stream::unfold((ctx.state, true), |(mut rx, first)| async move {
        if !first && rx.changed().await.is_err() {
            return None;
        }
        let json = serde_json::to_string(&*rx.borrow_and_update()).unwrap_or_default();
        Some((Ok(Event::default().event("state").data(json)), (rx, false)))
    });
    Sse::new(changes).keep_alive(KeepAlive::default())
}

/// Rejects requests with a foreign `Host` or `Origin` (see module docs).
async fn guard(Shared(ctx): Shared<Ctx>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    let origin = headers
        .get(header::ORIGIN)
        .map(|v| v.to_str().unwrap_or("?"));
    if allowed(host, origin, &ctx.hostname) {
        return next.run(request).await;
    }
    let what = format!(
        "rejected {} {} (Host {host:?}, Origin {origin:?})",
        request.method(),
        request.uri().path()
    );
    if ctx.reported.first(host, origin) {
        warn!("local interface: {what}; more from this Host and Origin at debug level");
    } else {
        debug!("local interface: {what}");
    }
    (StatusCode::FORBIDDEN, "forbidden\n").into_response()
}

/// The `Host` and `Origin` check as a pure function.
pub fn allowed(host: Option<&str>, origin: Option<&str>, hostname: &str) -> bool {
    let Some(host) = host else { return false };
    if !host_allowed(host, hostname) {
        return false;
    }
    match origin {
        None => true,
        Some(o) => o
            .strip_prefix("http://")
            .is_some_and(|rest| rest.eq_ignore_ascii_case(host)),
    }
}

fn host_allowed(host: &str, hostname: &str) -> bool {
    let name = strip_port(host);
    if name.is_empty() {
        return false;
    }
    if let Some(v6) = name.strip_prefix('[').and_then(|n| n.strip_suffix(']')) {
        return v6.parse::<IpAddr>().is_ok();
    }
    if name.parse::<IpAddr>().is_ok() {
        return true;
    }
    let name = name.to_ascii_lowercase();
    let name = name.strip_suffix('.').unwrap_or(&name);
    name == "localhost"
        || name.eq_ignore_ascii_case(hostname)
        || name
            .strip_suffix(".local")
            .is_some_and(|label| !label.is_empty() && !label.contains('.'))
}

/// `name:80` → `name`, `[::1]:80` → `[::1]`. A bare IPv6 address has no port.
fn strip_port(host: &str) -> &str {
    if host.starts_with('[') {
        return match host.find(']') {
            Some(end) => &host[..=end],
            None => host,
        };
    }
    match host.rsplit_once(':') {
        Some((name, port)) if !name.contains(':') && port.bytes().all(|b| b.is_ascii_digit()) => {
            name
        }
        _ => host,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const HOST: &str = "takefive";

    #[test]
    fn hosts() {
        for ok in [
            "takefive",
            "TakeFive:80",
            "takefive.local",
            "takefive-2.local:80",
            "takefive.local.",
            "localhost:8080",
            "127.0.0.1",
            "192.168.1.20:80",
            "[::1]",
            "[fe80::1]:80",
        ] {
            assert!(allowed(Some(ok), None, HOST), "{ok} should pass");
        }
        for bad in [
            "evil.example",
            "takefive.evil.example",
            "a.b.local",
            ".local",
            "192.168.1.20.nip.io",
            "[evil]",
            "",
            ":80",
        ] {
            assert!(!allowed(Some(bad), None, HOST), "{bad} should fail");
        }
        assert!(!allowed(None, None, HOST));
    }

    #[test]
    fn origins() {
        let h = Some("takefive.local");
        assert!(allowed(h, Some("http://takefive.local"), HOST));
        assert!(allowed(h, Some("http://TAKEFIVE.local"), HOST));
        assert!(!allowed(h, Some("http://evil.example"), HOST));
        assert!(!allowed(h, Some("https://takefive.local"), HOST));
        assert!(!allowed(h, Some("http://takefive.local:8080"), HOST));
        assert!(!allowed(h, Some("null"), HOST));
        let ip = Some("192.168.1.20:80");
        assert!(allowed(ip, Some("http://192.168.1.20:80"), HOST));
        // Another device in the LAN, even with a plain IP.
        assert!(!allowed(ip, Some("http://192.168.1.21"), HOST));
    }

    #[test]
    fn rejections_are_reported_once_per_pair() {
        let r = Reported::default();
        let evil = Some("http://evil.example");
        assert!(r.first(Some("10.0.0.1"), evil));
        assert!(!r.first(Some("10.0.0.1"), evil));
        assert!(r.first(Some("10.0.0.1"), None));
        assert!(r.first(Some("evil.example"), None));
        // A flood of different names stays bounded.
        for i in 0..100 {
            r.first(Some(&format!("n{i}.example")), None);
        }
        assert_eq!(r.0.lock().unwrap().len(), REPORTED_MAX);
        assert!(!r.first(Some("one-more.example"), None));
    }

    /// One raw HTTP/1.1 request against a running server.
    async fn request(addr: &str, head: &str) -> String {
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        s.write_all(format!("{head}Connection: close\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).await.unwrap();
        out
    }

    #[tokio::test]
    async fn server_checks_and_answers() {
        let state = State {
            version: "test",
            active: Some(Source::Pibuz),
            playing: vec![Source::Pibuz],
            ..State::default()
        };
        let (_tx, rx) = watch::channel(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let ctx = Ctx::new(rx, HOST.into());
        tokio::spawn(async move { axum::serve(listener, router(ctx)).await });

        let ok = request(&addr, "GET /api/state HTTP/1.1\r\nHost: takefive.local\r\n").await;
        assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
        assert!(ok.contains(r#""active":"pibuz""#), "{ok}");
        assert!(ok.contains(r#""playing":["pibuz"]"#), "{ok}");

        let foreign = request(
            &addr,
            "GET /api/state HTTP/1.1\r\nHost: takefive.local\r\nOrigin: http://evil.example\r\n",
        )
        .await;
        assert!(foreign.starts_with("HTTP/1.1 403"), "{foreign}");

        let rebound = request(&addr, "GET /api/state HTTP/1.1\r\nHost: evil.example\r\n").await;
        assert!(rebound.starts_with("HTTP/1.1 403"), "{rebound}");

        let post = request(
            &addr,
            "POST /api/state HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n",
        )
        .await;
        assert!(post.starts_with("HTTP/1.1 405"), "{post}");
    }

    #[tokio::test]
    async fn events_start_with_the_current_state() {
        let (tx, rx) = watch::channel(State::default());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let ctx = Ctx::new(rx, HOST.into());
        tokio::spawn(async move { axum::serve(listener, router(ctx)).await });

        let mut s = tokio::net::TcpStream::connect(&addr).await.unwrap();
        s.write_all(b"GET /api/events HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .await
            .unwrap();
        let mut seen = String::new();
        let mut buf = [0; 1024];
        let mut sent = false;
        while seen.matches("event: state").count() < 2 {
            let n = s.read(&mut buf).await.unwrap();
            assert!(n > 0, "connection closed: {seen}");
            seen.push_str(&String::from_utf8_lossy(&buf[..n]));
            if !sent && seen.contains("event: state") {
                tx.send_modify(|st| st.active = Some(Source::Soloist));
                sent = true;
            }
        }
        assert!(seen.contains("text/event-stream"), "{seen}");
        assert!(seen.contains(r#""active":null"#), "{seen}");
        assert!(seen.contains(r#""active":"soloist""#), "{seen}");
    }
}
