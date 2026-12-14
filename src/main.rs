//! The takefive core as a program: arguments, logging, the main loop.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use std::time::Instant;

use log::{debug, error, info, warn};
use takefive::api;
use takefive::config::{self, Config};
use takefive::display::{Backlight, Sleep};
use takefive::graph::Graph;
use takefive::mpris::Mpris;
use takefive::nowplaying::{self, Now, Track};
use takefive::pipewire::{self, Message, Tracker};
use takefive::state::{Command, Core, Event, Source};
use takefive::tls::Tls;
use takefive::webradio;
use tokio::sync::{mpsc, watch};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "\
usage: takefive [--config PATH] [--check]

  --config PATH  configuration file (default: /etc/takefive/takefive.toml)
  --check        read the configuration, report and exit
  --version      print the version
  --help         print this help
";

struct Args {
    config: Option<PathBuf>,
    check: bool,
}

enum Parsed {
    Run(Args),
    Exit(ExitCode),
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Parsed {
    let mut parsed = Args {
        config: None,
        check: false,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => match args.next() {
                Some(p) => parsed.config = Some(PathBuf::from(p)),
                None => {
                    eprint!("--config needs a path\n{USAGE}");
                    return Parsed::Exit(ExitCode::from(2));
                }
            },
            "--check" => parsed.check = true,
            "--version" => {
                println!("takefive {VERSION}");
                return Parsed::Exit(ExitCode::SUCCESS);
            }
            "--help" | "-h" => {
                print!("{USAGE}");
                return Parsed::Exit(ExitCode::SUCCESS);
            }
            other => {
                eprint!("unknown argument {other}\n{USAGE}");
                return Parsed::Exit(ExitCode::from(2));
            }
        }
    }
    Parsed::Run(parsed)
}

/// Log to stderr without timestamps: the journal adds them. RUST_LOG works as
/// usual; the default level is info.
fn init_logging() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format_timestamp(None)
        .format_target(false)
        .init();
}

/// Resolves on SIGTERM (systemd stop) or SIGINT (Ctrl-C).
async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate()).expect("SIGTERM handler");
    tokio::select! {
        _ = term.recv() => info!("SIGTERM received"),
        _ = tokio::signal::ctrl_c() => info!("SIGINT received"),
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Parsed::Run(a) => a,
        Parsed::Exit(code) => return code,
    };
    init_logging();

    let (cfg, source) = match config::load(args.config.as_deref()) {
        Ok(loaded) => loaded,
        Err(e) => {
            error!("{e}");
            return ExitCode::FAILURE;
        }
    };
    info!(
        "takefive {VERSION}, configuration: {source}, host name \"{}\"",
        config::hostname()
    );
    if args.check {
        info!("{cfg:?}");
        return ExitCode::SUCCESS;
    }

    let code = run(&cfg).await;
    info!("stopped");
    code
}

/// The sources the core looks after, from the configuration.
fn enabled_sources(cfg: &Config) -> Vec<Source> {
    let s = &cfg.sources;
    [
        (s.pibuz.enabled, Source::Pibuz),
        (s.soloist.enabled, Source::Soloist),
        (s.airplay.enabled, Source::Airplay),
        (s.webradio.enabled, Source::Webradio),
    ]
    .into_iter()
    .filter_map(|(on, source)| on.then_some(source))
    .collect()
}

/// HTTPS, if the configuration names a certificate: loaded now, checked for
/// changes every minute from here on.
fn https(cfg: &Config) -> Option<Arc<Tls>> {
    let http = &cfg.http;
    if http.tls_cert.is_empty() {
        return None;
    }
    if http.tls_key.is_empty() {
        error!("https: tls_cert is set but tls_key is not; HTTP only");
        return None;
    }
    let tls = Tls::new(&http.tls_cert, &http.tls_key, &http.hosts);
    tls.reload();
    tokio::spawn(tls.clone().watch());
    Some(tls)
}

/// The main loop: PipeWire graph changes in, state machine, commands out.
async fn run(cfg: &Config) -> ExitCode {
    let enabled = enabled_sources(cfg);
    let (tx, mut rx) = mpsc::channel(64);
    pipewire::spawn_monitor(tx);
    let mut graph = Graph::default();
    let mut tracker = Tracker::default();
    let mut core = Core::new();
    let name = config::hostname();
    let tls = https(cfg);
    let ui_url = || {
        cfg.http
            .ui_url(&name, |host| tls.as_ref().is_some_and(|t| t.covers(host)))
    };
    let url = ui_url();
    let (state_tx, state_rx) = watch::channel(api::State {
        version: VERSION,
        name: name.clone(),
        url: url.clone(),
        ..api::State::default()
    });
    let stations = Arc::new(if enabled.contains(&Source::Webradio) {
        webradio::load_stations(Path::new(&cfg.sources.webradio.stations))
    } else {
        Vec::new()
    });
    let webradio_ctl = enabled
        .contains(&Source::Webradio)
        .then(|| api::WebradioCtl {
            socket: cfg.sources.webradio.socket_path(),
            stations: stations.clone(),
        });
    let mut names = vec![name.clone()];
    names.extend(cfg.http.hosts.iter().cloned());
    let (requests_tx, mut requests_rx) = mpsc::channel(8);
    tokio::spawn(api::serve(
        cfg.http.listen.clone(),
        names,
        state_rx,
        webradio_ctl,
        requests_tx,
        (tls.clone()).map(|t| (cfg.http.listen_tls.clone(), t)),
    ));
    let backlight = Backlight::find(&cfg.display.backlight);
    let mut sleep = Sleep::new(
        Instant::now(),
        std::time::Duration::from_secs(cfg.display.sleep_after),
    );
    let mut playing = false;
    let (mpris_tx, mut mpris_rx) = mpsc::channel(8);
    if enabled.contains(&Source::Airplay) {
        takefive::mpris::spawn_watch(mpris_tx);
    }
    let (radio_tx, mut radio_rx) = mpsc::channel(8);
    if enabled.contains(&Source::Webradio) {
        webradio::spawn_watch(cfg.sources.webradio.socket_path(), radio_tx);
    }
    let mut radio: Option<webradio::Radio> = None;
    let (track_tx, mut track_rx) = mpsc::channel(8);
    if enabled.contains(&Source::Pibuz) {
        nowplaying::spawn_pibuz(cfg.sources.pibuz.api.clone(), track_tx.clone());
    }
    if enabled.contains(&Source::Soloist) {
        nowplaying::spawn_soloist(cfg.sources.soloist.ws.clone(), track_tx.clone());
    }
    drop(track_tx);
    let mut tracks: HashMap<Source, Track> = HashMap::new();
    let shutdown = shutdown_signal();
    tokio::pin!(shutdown);
    loop {
        // Only with a graph: before it (PipeWire not there yet or
        // restarting) the display is not switched below, so a deadline that
        // has passed would wake this loop again and again.
        let deadline = (backlight.is_some() && tracker.started())
            .then(|| sleep.deadline(playing))
            .flatten();
        // A stop from the web UI, handled after the graph's own events.
        let mut stop = false;
        tokio::select! {
            _ = &mut shutdown => return ExitCode::SUCCESS,
            // The display's time is up; the check below turns it off.
            _ = async {
                match deadline {
                    Some(d) => tokio::time::sleep_until(d.into()).await,
                    None => std::future::pending().await,
                }
            } => {}
            Some(request) = requests_rx.recv() => {
                match request {
                    api::UiRequest::Wake => {
                        if let (Some(b), Some(asleep)) = (&backlight, sleep.wake(Instant::now())) {
                            b.set(asleep);
                        }
                    }
                    api::UiRequest::Stop => stop = true,
                }
                if !tracker.started() {
                    continue;
                }
            }
            msg = rx.recv() => match msg {
                None => {
                    error!("PipeWire monitor ended");
                    return ExitCode::FAILURE;
                }
                Some(Message::Reset) => {
                    graph.clear();
                    tracker.reset();
                    continue;
                }
                Some(Message::Batch(batch)) => graph.apply(&batch),
            },
            Some(event) = mpris_rx.recv() => {
                match event {
                    Mpris::Paused(paused) => tracker.set_paused(Source::Airplay, paused),
                    Mpris::Track(track) => set_track(&mut tracks, Source::Airplay, track),
                }
                if !tracker.started() {
                    continue;
                }
            }
            Some((source, track)) = track_rx.recv() => {
                set_track(&mut tracks, source, track);
                if !tracker.started() {
                    continue;
                }
            }
            Some(playing) = radio_rx.recv() => {
                // Only what the interface shows; the state machine goes by
                // mpv's stream in PipeWire like for every source.
                radio = webradio::Radio::from(&playing, &stations);
                if !tracker.started() {
                    continue;
                }
            }
        }
        let update = tracker.update(&graph, &cfg.audio.dac, &enabled);
        for w in &update.warnings {
            warn!("{w}");
        }
        let now = Instant::now();
        let mut commands = Vec::new();
        for event in update.events {
            debug!("event: {event:?}");
            commands.extend(core.handle(now, event));
        }
        if stop {
            commands.extend(core.handle(now, Event::Stop));
        }
        if update.dac_returned {
            info!("DAC is back");
            commands.push(Command::Route(core.routed()));
        }
        for command in commands {
            execute(cfg, &graph, command).await;
        }
        playing = !core.playing().is_empty();
        if let (Some(b), Some(asleep)) = (&backlight, sleep.update(Instant::now(), playing)) {
            b.set(asleep);
        }
        let state = api::State {
            version: VERSION,
            name: name.clone(),
            // HTTPS once a certificate covers the name; it may arrive later.
            url: ui_url(),
            active: core.active(),
            route: core.routed(),
            dac: graph.dac(&cfg.audio.dac).map(|s| s.name),
            playing: core.playing(),
            webradio: radio.clone(),
            now: now_playing(core.active(), &tracks, radio.as_ref()),
            asleep: sleep.asleep(),
        };
        state_tx.send_if_modified(|old| {
            let changed = *old != state;
            if changed {
                *old = state;
            }
            changed
        });
    }
}

fn set_track(tracks: &mut HashMap<Source, Track>, source: Source, track: Option<Track>) {
    match track {
        Some(t) => tracks.insert(source, t),
        None => tracks.remove(&source),
    };
}

/// The active source's track. Webradio has only the ICY title; the
/// station is in `webradio`.
fn now_playing(
    active: Option<Source>,
    tracks: &HashMap<Source, Track>,
    radio: Option<&webradio::Radio>,
) -> Option<Now> {
    let source = active?;
    let track = match source {
        Source::Webradio => Track {
            title: radio?.title.clone(),
            ..Track::default()
        },
        _ => tracks.get(&source)?.clone(),
    };
    Some(Now::from(source, &track))
}

async fn execute(cfg: &Config, graph: &Graph, command: Command) {
    match command {
        Command::Route(route) => {
            let dac = graph.dac(&cfg.audio.dac).map(|s| s.name);
            pipewire::apply_route(graph, route, dac.as_deref(), &cfg.audio.park).await;
        }
        Command::Pause(source) => takefive::sources::pause(cfg, source).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Parsed {
        parse_args(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn no_arguments_run_with_defaults() {
        match args(&[]) {
            Parsed::Run(a) => assert!(a.config.is_none() && !a.check),
            Parsed::Exit(_) => panic!("should run"),
        }
    }

    #[test]
    fn config_and_check() {
        match args(&["--config", "/tmp/x.toml", "--check"]) {
            Parsed::Run(a) => {
                assert_eq!(a.config, Some(PathBuf::from("/tmp/x.toml")));
                assert!(a.check);
            }
            Parsed::Exit(_) => panic!("should run"),
        }
    }

    #[test]
    fn bad_arguments_exit() {
        assert!(matches!(args(&["--config"]), Parsed::Exit(_)));
        assert!(matches!(args(&["--frobnicate"]), Parsed::Exit(_)));
    }
}
