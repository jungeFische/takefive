//! The local interface of the core: `GET /api/state` and the same state as
//! server-sent events on `/api/events`. Later the web UI hangs off it.
//!
//! `now` in the state is the active source's track; its cover comes from
//! `GET /api/cover/{id}`, fetched by the core only when asked for, so that
//! browsers never connect elsewhere (`nowplaying`).
//!
//! Webradio: `GET /api/stations` lists the stations, `POST
//! /api/webradio/play/{id}` starts one. Starting a station is a user action
//! passed on to mpv; the state machine decides about the DAC once the stream
//! shows up (`webradio`).
//!
//! `POST /api/stop` stops whatever plays, from any source: the main loop
//! hands it to the state machine, which pauses the active source and parks
//! its stream.
//!
//! The device trusts the home network, so there is no login. What protects it
//! from web pages in some browser on the LAN is the check of `Host` and
//! `Origin` on every request (see also SECURITY.md):
//!
//! - `Host` must be an IP address, `localhost`, the host name, a `.local`
//!   name or one of the names listed under `[http] hosts` (a name in the
//!   home network's own DNS). A DNS-rebinding page arrives with its own domain and is rejected.
//!   `.local` names only resolve through mDNS inside the LAN, and avahi may
//!   rename the device (`takefive-2.local`), so any of them is accepted.
//! - `Origin`, if present, must be `http://` (or `https://` over HTTPS) plus
//!   that same `Host`: only the core's own pages may call it from a browser.
//!   Tools such as `curl` send no `Origin`.
//!
//! Requests that change something will only be accepted as POST.
//!
//! With a certificate (`tls`) the same interface also answers over HTTPS,
//! and a request over HTTP for a name the certificate covers is redirected
//! there (308). `localhost` (the kiosk), `.local` names and IP addresses
//! stay with HTTP: no public certificate can cover them. No HSTS, so that
//! those ways keep working.
//!
//! The web UI is three files built into the program (`src/ui`), served
//! with a Content-Security-Policy that allows nothing but the device
//! itself. `POST /api/power/off` and `/reboot` shut down or restart the
//! device through logind; a polkit rule allows that for `takefive`.

use std::collections::HashSet;
use std::convert::Infallible;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, Request, State as Shared};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use futures_util::stream::{self, Stream};
use log::{debug, error, info, warn};
use serde::Serialize;
use tokio::net::TcpListener;
use tokio::sync::watch;

use crate::nowplaying::{self, Now};
use crate::state::{Route, Source};
use crate::tls::Tls;
use crate::webradio::{self, Radio, Station};

/// What the interface shows. The main loop publishes a new one whenever it
/// changes.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct State {
    pub version: &'static str,
    /// The device's name: the host name, which the apps show.
    pub name: String,
    /// Where phones find the web UI (`[http] hosts`, else `<name>.local`).
    pub url: String,
    /// The source the core chose, if any.
    pub active: Option<Source>,
    /// The stream on the DAC and its rate, if any.
    pub route: Option<Route>,
    /// Node name of the DAC sink, if it is there.
    pub dac: Option<String>,
    /// Sources whose stream is running.
    pub playing: Vec<Source>,
    /// What mpv plays, if anything.
    pub webradio: Option<Radio>,
    /// The active source's track, if it reports one.
    pub now: Option<Now>,
    /// The display is dark (`display`); the kiosk then catches the first
    /// touch and sends `POST /api/wake`.
    pub asleep: bool,
}

/// What the web UI asks of the main loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiRequest {
    /// A touch on the kiosk: wake the display, count as activity.
    Wake,
    /// Stop playback, whatever the source.
    Stop,
}

/// What the interface needs to start webradio.
#[derive(Debug, Clone)]
pub struct WebradioCtl {
    pub socket: String,
    pub stations: Arc<Vec<Station>>,
}

#[derive(Clone)]
struct Ctx {
    state: watch::Receiver<State>,
    /// The host name and the extra names from the configuration, lower
    /// case.
    names: Vec<String>,
    reported: Arc<Reported>,
    webradio: Option<WebradioCtl>,
    /// Requests to the main loop (wake, stop).
    requests: Option<tokio::sync::mpsc::Sender<UiRequest>>,
    cover: Arc<tokio::sync::Mutex<Option<Cover>>>,
    /// The certificate, if HTTPS is on, and the port it is served on.
    tls: Option<Arc<Tls>>,
    https_port: u16,
}

/// Marks a request that came over HTTPS.
#[derive(Debug, Clone, Copy)]
struct Https;

/// Time a client has for the TLS handshake.
const HANDSHAKE: Duration = Duration::from_secs(10);

/// The last cover served: id, bytes, content type.
type Cover = (String, Vec<u8>, &'static str);

impl Ctx {
    fn new(
        state: watch::Receiver<State>,
        names: Vec<String>,
        webradio: Option<WebradioCtl>,
    ) -> Self {
        Ctx {
            state,
            names: names
                .iter()
                .map(|n| n.trim_end_matches('.').to_ascii_lowercase())
                .collect(),
            reported: Arc::default(),
            webradio,
            requests: None,
            cover: Arc::default(),
            tls: None,
            https_port: 443,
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

/// Serves the interface on `listen` until the program ends, and over HTTPS
/// on the address that comes with `tls`. A failed bind is logged; the core
/// keeps playing without the interface. `names` are the host name and the
/// extra names a request may use as `Host`. `webradio` is `None` when
/// webradio is off.
pub async fn serve(
    listen: String,
    names: Vec<String>,
    state: watch::Receiver<State>,
    webradio: Option<WebradioCtl>,
    requests: tokio::sync::mpsc::Sender<UiRequest>,
    tls: Option<(String, Arc<Tls>)>,
) {
    let listener = match TcpListener::bind(&listen).await {
        Ok(l) => l,
        Err(e) => {
            error!("local interface: cannot listen on {listen}: {e}");
            return;
        }
    };
    info!("local interface on {listen}");
    let mut ctx = Ctx::new(state, names, webradio);
    ctx.requests = Some(requests);
    if let Some((listen_tls, tls)) = tls {
        match TcpListener::bind(&listen_tls).await {
            Ok(l) => {
                info!("local interface over HTTPS on {listen_tls}");
                ctx.https_port = l.local_addr().map_or(443, |a| a.port());
                ctx.tls = Some(tls.clone());
                let app = router(ctx.clone()).layer(Extension(Https));
                tokio::spawn(serve_tls(l, tls, app));
            }
            Err(e) => error!("local interface: cannot listen on {listen_tls}: {e}; HTTP only"),
        }
    }
    if let Err(e) = axum::serve(listener, router(ctx)).await {
        error!("local interface: {e}");
    }
}

/// Accepts HTTPS connections and hands each to `app` through hyper, as
/// `axum::serve` does for HTTP. A failed handshake ends only that
/// connection.
async fn serve_tls(listener: TcpListener, tls: Arc<Tls>, app: Router) {
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(tls.server_config()));
    loop {
        let (tcp, peer) = match listener.accept().await {
            Ok(connection) => connection,
            Err(e) => {
                warn!("https: {e}");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let (acceptor, app) = (acceptor.clone(), app.clone());
        tokio::spawn(async move {
            let stream = match tokio::time::timeout(HANDSHAKE, acceptor.accept(tcp)).await {
                Ok(Ok(stream)) => stream,
                Ok(Err(e)) => {
                    debug!("https: handshake with {peer}: {e}");
                    return;
                }
                Err(_) => {
                    debug!("https: handshake with {peer} timed out");
                    return;
                }
            };
            let service = hyper_util::service::TowerToHyperService::new(app);
            let io = hyper_util::rt::TokioIo::new(stream);
            if let Err(e) = hyper::server::conn::http1::Builder::new()
                .serve_connection(io, service)
                .await
            {
                debug!("https: {peer}: {e}");
            }
        });
    }
}

fn router(ctx: Ctx) -> Router {
    Router::new()
        .route("/api/state", get(get_state))
        .route("/api/events", get(events))
        .route("/", get(page))
        .route("/app.js", get(script))
        .route("/style.css", get(style))
        .route("/favicon.svg", get(favicon))
        .route("/api/qr.svg", get(qr))
        .route("/api/power/{action}", post(power))
        .route("/api/wake", post(wake))
        .route("/api/stop", post(stop))
        .route("/api/cover/{id}", get(cover))
        .route("/api/stations", get(stations))
        .route("/api/webradio/play/{id}", post(play))
        .layer(middleware::from_fn_with_state(ctx.clone(), guard))
        .with_state(ctx)
}

async fn get_state(Shared(ctx): Shared<Ctx>) -> Json<State> {
    Json(ctx.state.borrow().clone())
}

/// Only the device itself: no outside scripts, styles, images or
/// connections, no framing.
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; \
connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

fn asset(kind: &'static str, body: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, kind),
            (header::CONTENT_SECURITY_POLICY, CSP),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
        .into_response()
}

async fn page() -> Response {
    asset("text/html; charset=utf-8", include_str!("ui/index.html"))
}

async fn script() -> Response {
    asset("text/javascript; charset=utf-8", include_str!("ui/app.js"))
}

/// The web UI's address as a QR code, made here so that nothing leaves the
/// device. The kiosk shows it while nothing plays.
async fn qr(Shared(ctx): Shared<Ctx>) -> Response {
    let url = ctx.state.borrow().url.clone();
    match qr_svg(&url) {
        Some(svg) => (
            [
                (header::CONTENT_TYPE, "image/svg+xml"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            svg,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "no address\n").into_response(),
    }
}

/// `url` as an SVG QR code, black on white with the usual quiet zone.
pub fn qr_svg(url: &str) -> Option<String> {
    if url.is_empty() {
        return None;
    }
    let code = qrcode::QrCode::new(url.as_bytes()).ok()?;
    Some(
        code.render::<qrcode::render::svg::Color>()
            .min_dimensions(240, 240)
            .dark_color(qrcode::render::svg::Color("#000000"))
            .light_color(qrcode::render::svg::Color("#ffffff"))
            .build(),
    )
}

async fn style() -> Response {
    asset("text/css; charset=utf-8", include_str!("ui/style.css"))
}

/// The logo, the same file as in the README.
async fn favicon() -> Response {
    asset("image/svg+xml", include_str!("../docs/logo.svg"))
}

/// A touch on the kiosk: wakes the display and counts as activity.
async fn wake(Shared(ctx): Shared<Ctx>) -> StatusCode {
    if let Some(tx) = &ctx.requests {
        // Full means requests are on their way; one wake more or less
        // makes no difference.
        let _ = tx.try_send(UiRequest::Wake);
    }
    StatusCode::NO_CONTENT
}

/// Stops playback, whatever the source. Accepted once the main loop has the
/// request; it pauses the source and parks the stream.
async fn stop(Shared(ctx): Shared<Ctx>) -> StatusCode {
    info!("stop requested");
    match &ctx.requests {
        Some(tx) if tx.send(UiRequest::Stop).await.is_ok() => StatusCode::ACCEPTED,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    }
}

/// Shuts down or restarts the device. Answers first, then asks logind a
/// moment later, so that the answer still gets out.
async fn power(Path(action): Path<String>) -> Response {
    let verb = match action.as_str() {
        "off" => "poweroff",
        "reboot" => "reboot",
        _ => return (StatusCode::NOT_FOUND, "off or reboot\n").into_response(),
    };
    info!("power: {verb} requested");
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        if let Err(e) = crate::sources::run("systemctl", &["--no-ask-password", verb]).await {
            warn!("power: {verb}: {e}");
        }
    });
    StatusCode::ACCEPTED.into_response()
}

/// The current cover, if `id` names it. Only the latest is kept.
async fn cover(Shared(ctx): Shared<Ctx>, Path(id): Path<String>) -> Response {
    let src = ctx
        .state
        .borrow()
        .now
        .as_ref()
        .and_then(|n| n.cover_src.clone());
    let Some(src) = src.filter(|s| nowplaying::cover_id(s) == id) else {
        return (StatusCode::NOT_FOUND, "no such cover\n").into_response();
    };
    let mut cached = ctx.cover.lock().await;
    if cached.as_ref().is_none_or(|(have, _, _)| *have != id) {
        match nowplaying::load_cover(&src).await {
            Ok((bytes, kind)) => *cached = Some((id.clone(), bytes, kind)),
            Err(e) => {
                warn!("cover: {e}");
                return (StatusCode::BAD_GATEWAY, "cover not available\n").into_response();
            }
        }
    }
    let (_, bytes, kind) = cached.as_ref().expect("filled above");
    (
        [
            (header::CONTENT_TYPE, *kind),
            // The id changes with the cover.
            (header::CACHE_CONTROL, "max-age=86400"),
        ],
        bytes.clone(),
    )
        .into_response()
}

#[derive(Serialize)]
struct StationEntry<'a> {
    id: usize,
    name: &'a str,
}

/// The stations by position; empty when webradio is off.
async fn stations(Shared(ctx): Shared<Ctx>) -> Response {
    let list = ctx
        .webradio
        .as_ref()
        .map(|w| w.stations.as_slice())
        .unwrap_or_default();
    let entries: Vec<StationEntry> = (list.iter().enumerate())
        .map(|(id, s)| StationEntry { id, name: &s.name })
        .collect();
    Json(entries).into_response()
}

async fn play(Shared(ctx): Shared<Ctx>, Path(id): Path<usize>) -> Response {
    let Some(w) = &ctx.webradio else {
        return (StatusCode::NOT_FOUND, "webradio is off\n").into_response();
    };
    let Some(station) = w.stations.get(id) else {
        return (StatusCode::NOT_FOUND, "no such station\n").into_response();
    };
    info!("webradio: play {}", station.name);
    let args = serde_json::json!(["loadfile", station.url, "replace"]);
    mpv_answer(webradio::command(&w.socket, args).await)
}

fn mpv_answer(result: Result<(), String>) -> Response {
    match result {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => {
            warn!("webradio: {e}");
            (StatusCode::BAD_GATEWAY, "mpv did not take the command\n").into_response()
        }
    }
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

/// Rejects requests with a foreign `Host` or `Origin`, and sends requests
/// over HTTP for a name with a certificate to HTTPS (see module docs).
async fn guard(Shared(ctx): Shared<Ctx>, request: Request, next: Next) -> Response {
    let https = request.extensions().get::<Https>().is_some();
    let headers = request.headers();
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    let origin = headers
        .get(header::ORIGIN)
        .map(|v| v.to_str().unwrap_or("?"));
    if allowed(host, origin, &ctx.names, https) {
        if !https
            && let Some(host) = host
            && ctx.tls.as_ref().is_some_and(|tls| tls.covers(host))
        {
            let path = request.uri().path_and_query().map_or("/", |p| p.as_str());
            let location = https_location(host, path, ctx.https_port);
            return (
                StatusCode::PERMANENT_REDIRECT,
                [(header::LOCATION, location)],
            )
                .into_response();
        }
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

/// The `Host` and `Origin` check as a pure function. `https`: the request
/// came over HTTPS, so a browser's `Origin` starts with `https://`.
pub fn allowed(host: Option<&str>, origin: Option<&str>, names: &[String], https: bool) -> bool {
    let Some(host) = host else { return false };
    if !host_allowed(host, names) {
        return false;
    }
    let scheme = if https { "https://" } else { "http://" };
    match origin {
        None => true,
        Some(o) => o
            .strip_prefix(scheme)
            .is_some_and(|rest| rest.eq_ignore_ascii_case(host)),
    }
}

/// Where a request for `host` and `path` goes on HTTPS.
fn https_location(host: &str, path: &str, port: u16) -> String {
    let name = strip_port(host);
    match port {
        443 => format!("https://{name}{path}"),
        _ => format!("https://{name}:{port}{path}"),
    }
}

fn host_allowed(host: &str, names: &[String]) -> bool {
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
        || names.iter().any(|n| *n == name)
        || name
            .strip_suffix(".local")
            .is_some_and(|label| !label.is_empty() && !label.contains('.'))
}

/// `name:80` → `name`, `[::1]:80` → `[::1]`. A bare IPv6 address has no port.
pub(crate) fn strip_port(host: &str) -> &str {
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

    fn names() -> Vec<String> {
        vec![HOST.into(), "t1000.example.org".into()]
    }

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
            assert!(allowed(Some(ok), None, &names(), false), "{ok} should pass");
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
            assert!(
                !allowed(Some(bad), None, &names(), false),
                "{bad} should fail"
            );
        }
        assert!(!allowed(None, None, &names(), false));
        // Names from the configuration, and only those.
        assert!(allowed(Some("t1000.example.org"), None, &names(), false));
        assert!(allowed(
            Some("T1000.Example.org.:80"),
            None,
            &names(),
            false
        ));
        assert!(!allowed(Some("t1000.evil.example"), None, &names(), false));
        assert!(!allowed(Some("example.org"), None, &names(), false));
    }

    #[test]
    fn origins() {
        let h = Some("takefive.local");
        assert!(allowed(h, Some("http://takefive.local"), &names(), false));
        assert!(allowed(h, Some("http://TAKEFIVE.local"), &names(), false));
        assert!(!allowed(h, Some("http://evil.example"), &names(), false));
        assert!(!allowed(h, Some("https://takefive.local"), &names(), false));
        assert!(!allowed(
            h,
            Some("http://takefive.local:8080"),
            &names(),
            false
        ));
        assert!(!allowed(h, Some("null"), &names(), false));
        let ip = Some("192.168.1.20:80");
        assert!(allowed(ip, Some("http://192.168.1.20:80"), &names(), false));
        // Another device in the LAN, even with a plain IP.
        assert!(!allowed(ip, Some("http://192.168.1.21"), &names(), false));
    }

    #[test]
    fn origins_follow_the_scheme() {
        let h = Some("t1000.example.org");
        assert!(allowed(
            h,
            Some("https://t1000.example.org"),
            &names(),
            true
        ));
        assert!(!allowed(
            h,
            Some("http://t1000.example.org"),
            &names(),
            true
        ));
        assert!(!allowed(
            h,
            Some("https://t1000.example.org"),
            &names(),
            false
        ));
        assert!(allowed(h, None, &names(), true));
        assert!(!allowed(Some("evil.example"), None, &names(), true));
    }

    #[test]
    fn redirects_keep_path_and_query() {
        assert_eq!(
            https_location("t1000.example.org", "/api/state?x=1", 443),
            "https://t1000.example.org/api/state?x=1"
        );
        assert_eq!(
            https_location("T1000.example.org:80", "/", 8443),
            "https://T1000.example.org:8443/"
        );
    }

    /// HTTP and HTTPS side by side, as `serve` sets them up, with a
    /// certificate for t1000.example.org. Returns both addresses, the
    /// certificate (PEM) and the requests to the main loop.
    async fn serve_both(
        dir: &std::path::Path,
    ) -> (
        String,
        String,
        String,
        tokio::sync::mpsc::Receiver<UiRequest>,
    ) {
        let (cert, key) = crate::tls::tests::certificate(&["t1000.example.org"], (2031, 5, 17));
        std::fs::write(dir.join("cert.pem"), &cert).unwrap();
        std::fs::write(dir.join("key.pem"), &key).unwrap();
        let tls = Tls::new(
            dir.join("cert.pem").to_str().unwrap(),
            dir.join("key.pem").to_str().unwrap(),
            &["t1000.example.org".to_string()],
        );
        tls.reload();
        let (_tx, rx) = watch::channel(State::default());
        let http = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let https = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (http_addr, https_addr) = (
            http.local_addr().unwrap().to_string(),
            https.local_addr().unwrap(),
        );
        let mut ctx = Ctx::new(rx, names(), None);
        let (req_tx, req_rx) = tokio::sync::mpsc::channel(8);
        ctx.requests = Some(req_tx);
        ctx.tls = Some(tls.clone());
        ctx.https_port = https_addr.port();
        let app = router(ctx.clone()).layer(Extension(Https));
        tokio::spawn(serve_tls(https, tls, app));
        tokio::spawn(async move { axum::serve(http, router(ctx)).await });
        (http_addr, https_addr.to_string(), cert, req_rx)
    }

    /// One HTTP/1.1 request over TLS, trusting only `cert`.
    async fn request_tls(addr: &str, cert: &str, head: &str) -> String {
        use rustls::pki_types::pem::PemObject;
        let mut roots = rustls::RootCertStore::empty();
        roots
            .add(rustls::pki_types::CertificateDer::from_pem_slice(cert.as_bytes()).unwrap())
            .unwrap();
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let connector = tokio_rustls::TlsConnector::from(Arc::new(config));
        let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
        let name = rustls::pki_types::ServerName::try_from("t1000.example.org").unwrap();
        let mut s = connector.connect(name, tcp).await.unwrap();
        s.write_all(format!("{head}Connection: close\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let mut out = Vec::new();
        // A peer that closes without close_notify still gave its answer.
        let _ = s.read_to_end(&mut out).await;
        String::from_utf8_lossy(&out).into_owned()
    }

    #[tokio::test]
    async fn https_answers_and_http_redirects_only_names_with_a_certificate() {
        let dir = crate::tls::tests::temp_dir("api");
        let (http, https, cert, mut requests) = serve_both(&dir).await;
        let port = https.rsplit(':').next().unwrap();

        let page = request_tls(
            &https,
            &cert,
            "GET / HTTP/1.1\r\nHost: t1000.example.org\r\n",
        )
        .await;
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        assert!(page.contains("<title>takefive</title>"), "{page}");

        let moved = request(
            &http,
            "GET /api/state?x=1 HTTP/1.1\r\nHost: t1000.example.org\r\n",
        )
        .await;
        assert!(moved.starts_with("HTTP/1.1 308"), "{moved}");
        assert!(
            moved.contains(&format!(
                "location: https://t1000.example.org:{port}/api/state?x=1"
            )),
            "{moved}"
        );
        // The kiosk, .local names and addresses stay with HTTP.
        for host in ["localhost", "takefive.local", "127.0.0.1"] {
            let r = request(&http, &format!("GET / HTTP/1.1\r\nHost: {host}\r\n")).await;
            assert!(r.starts_with("HTTP/1.1 200"), "{host}: {r}");
        }

        // The page's own calls carry an https Origin over HTTPS.
        let stop = "POST /api/stop HTTP/1.1\r\nHost: t1000.example.org\r\nContent-Length: 0\r\n";
        let ok = request_tls(
            &https,
            &cert,
            &format!("{stop}Origin: https://t1000.example.org\r\n"),
        )
        .await;
        assert!(ok.starts_with("HTTP/1.1 202"), "{ok}");
        assert_eq!(requests.recv().await, Some(UiRequest::Stop));
        let mixed = request_tls(
            &https,
            &cert,
            &format!("{stop}Origin: http://t1000.example.org\r\n"),
        )
        .await;
        assert!(mixed.starts_with("HTTP/1.1 403"), "{mixed}");
        std::fs::remove_dir_all(&dir).unwrap();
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
        let ctx = Ctx::new(rx, names(), None);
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

        let page = request(&addr, "GET / HTTP/1.1\r\nHost: takefive.local\r\n").await;
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        assert!(
            page.contains("content-security-policy: default-src 'none'"),
            "{page}"
        );
        assert!(page.contains("<script src=\"/app.js\""), "{page}");
        for path in ["/app.js", "/style.css", "/favicon.svg"] {
            let r = request(
                &addr,
                &format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n"),
            )
            .await;
            assert!(r.starts_with("HTTP/1.1 200"), "{path}: {r}");
        }
        let power = request(
            &addr,
            "POST /api/power/explode HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n",
        )
        .await;
        assert!(power.starts_with("HTTP/1.1 404"), "{power}");
        let wake = request(
            &addr,
            "POST /api/wake HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n",
        )
        .await;
        assert!(wake.starts_with("HTTP/1.1 204"), "{wake}");
    }

    #[tokio::test]
    async fn webradio_play_and_stop_requests() {
        use tokio::io::AsyncBufReadExt;
        let dir = std::env::temp_dir().join(format!("tf-api-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("mpv.sock");
        let _ = std::fs::remove_file(&socket);
        // A fake mpv that answers two commands and reports what it got.
        let mpv = tokio::net::UnixListener::bind(&socket).unwrap();
        let fake = tokio::spawn(async move {
            let mut got = Vec::new();
            for _ in 0..1 {
                let (stream, _) = mpv.accept().await.unwrap();
                let (read, mut write) = stream.into_split();
                let mut lines = tokio::io::BufReader::new(read).lines();
                let request: serde_json::Value =
                    serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
                let reply =
                    serde_json::json!({"request_id": request["request_id"], "error": "success"});
                write
                    .write_all(format!("{reply}\n").as_bytes())
                    .await
                    .unwrap();
                got.push(request["command"].clone());
            }
            got
        });
        let ctl = WebradioCtl {
            socket: socket.to_str().unwrap().into(),
            stations: Arc::new(vec![Station {
                name: "Deutschlandfunk".into(),
                url: "https://example.org/dlf.mp3".into(),
            }]),
        };
        let (_tx, rx) = watch::channel(State::default());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let mut ctx = Ctx::new(rx, names(), Some(ctl));
        let (req_tx, mut req_rx) = tokio::sync::mpsc::channel(8);
        ctx.requests = Some(req_tx);
        tokio::spawn(async move { axum::serve(listener, router(ctx)).await });

        let list = request(&addr, "GET /api/stations HTTP/1.1\r\nHost: localhost\r\n").await;
        assert!(
            list.contains(r#"[{"id":0,"name":"Deutschlandfunk"}]"#),
            "{list}"
        );
        let post = |path: &str| {
            format!("POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n")
        };
        let missing = request(&addr, &post("/api/webradio/play/7")).await;
        assert!(missing.starts_with("HTTP/1.1 404"), "{missing}");
        let play = request(&addr, &post("/api/webradio/play/0")).await;
        assert!(play.starts_with("HTTP/1.1 204"), "{play}");
        // Stop goes to the main loop, for every source alike.
        let stop = request(&addr, &post("/api/stop")).await;
        assert!(stop.starts_with("HTTP/1.1 202"), "{stop}");
        assert_eq!(req_rx.recv().await, Some(UiRequest::Stop));
        let got = fake.await.unwrap();
        assert_eq!(
            got[0],
            serde_json::json!(["loadfile", "https://example.org/dlf.mp3", "replace"])
        );
        // A page from elsewhere cannot stop playback either.
        let foreign_stop = request(
            &addr,
            "POST /api/stop HTTP/1.1\r\nHost: localhost\r\nOrigin: http://evil.example\r\nContent-Length: 0\r\n",
        )
        .await;
        assert!(foreign_stop.starts_with("HTTP/1.1 403"), "{foreign_stop}");
        // Only POST.
        let get = request(&addr, "GET /api/stop HTTP/1.1\r\nHost: localhost\r\n").await;
        assert!(get.starts_with("HTTP/1.1 405"), "{get}");
        assert!(req_rx.try_recv().is_err());
        // A page from elsewhere cannot start a station.
        let foreign = request(
            &addr,
            "POST /api/webradio/play/0 HTTP/1.1\r\nHost: localhost\r\nOrigin: http://evil.example\r\nContent-Length: 0\r\n",
        )
        .await;
        assert!(foreign.starts_with("HTTP/1.1 403"), "{foreign}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn qr_codes() {
        let svg = qr_svg("http://t1000.example.org/").unwrap();
        assert!(svg.contains("<svg") && svg.contains("#000000"), "{svg}");
        assert_eq!(qr_svg(""), None);
    }

    #[tokio::test]
    async fn qr_endpoint_shows_the_configured_address() {
        let state = State {
            url: "http://t1000.example.org/".into(),
            ..State::default()
        };
        let (tx, rx) = watch::channel(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let ctx = Ctx::new(rx, names(), None);
        tokio::spawn(async move { axum::serve(listener, router(ctx)).await });

        let r = request(&addr, "GET /api/qr.svg HTTP/1.1\r\nHost: localhost\r\n").await;
        assert!(r.starts_with("HTTP/1.1 200"), "{r}");
        assert!(r.contains("content-type: image/svg+xml"), "{r}");
        let body = r.split("\r\n\r\n").nth(1).unwrap_or_default();
        assert_eq!(body, qr_svg("http://t1000.example.org/").unwrap());
        // The state carries name and address for the page.
        let state = request(&addr, "GET /api/state HTTP/1.1\r\nHost: localhost\r\n").await;
        assert!(
            state.contains(r#""url":"http://t1000.example.org/""#),
            "{state}"
        );
        tx.send_modify(|s| s.url.clear());
        let none = request(&addr, "GET /api/qr.svg HTTP/1.1\r\nHost: localhost\r\n").await;
        assert!(none.starts_with("HTTP/1.1 404"), "{none}");
    }

    #[tokio::test]
    async fn events_start_with_the_current_state() {
        let (tx, rx) = watch::channel(State::default());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let ctx = Ctx::new(rx, names(), None);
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
