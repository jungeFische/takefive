//! The PipeWire side of the core: watch the graph, turn changes into events
//! for the state machine, and carry out its routes.
//!
//! - Watching: `pw-dump --monitor` in a thread; each JSON batch is sent to the
//!   main loop, which applies it to its [`Graph`].
//! - Events: [`Tracker`] compares the graph with what it saw before and
//!   reports streams that appeared, changed or went away, and whether they
//!   play (node state "running"). At start it reports the route PipeWire
//!   already has.
//! - Routes: [`apply_route`] parks every stream but the routed one, sets
//!   `clock.force-rate` to its rate and moves it to the DAC, all with
//!   `pw-metadata` (README, "Eine aktive Quelle"; risk test R5).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::BufReader;
use std::process::{Command as StdCommand, Stdio};
use std::thread;
use std::time::Duration;

use log::{Level, debug, info, log, warn};
use serde_json::Value;
use tokio::process::Command;
use tokio::sync::mpsc;

use crate::graph::{Graph, StreamNode};
use crate::state::{Event, Route, Source, Stream};

/// Which program plays which source.
pub fn source_of(binary: &str) -> Option<Source> {
    match binary {
        "pibuz" => Some(Source::Pibuz),
        "soloist" => Some(Source::Soloist),
        "shairport-sync" => Some(Source::Airplay),
        "mpv" => Some(Source::Webradio),
        _ => None,
    }
}

#[derive(Debug)]
pub enum Message {
    /// A new `pw-dump` started; the graph has to be built anew.
    Reset,
    Batch(Vec<Value>),
}

/// Runs `pw-dump --monitor` in a thread and restarts it when it ends (for
/// example when PipeWire restarts).
pub fn spawn_monitor(tx: mpsc::Sender<Message>) {
    thread::spawn(move || {
        let mut failures = Failures::default();
        loop {
            if tx.blocking_send(Message::Reset).is_err() {
                return;
            }
            match StdCommand::new("pw-dump")
                .args(["--monitor", "--no-colors"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(mut child) => {
                    let out = BufReader::new(child.stdout.take().expect("piped stdout"));
                    for batch in
                        serde_json::Deserializer::from_reader(out).into_iter::<Vec<Value>>()
                    {
                        match batch {
                            Ok(b) => {
                                if failures.recovered() {
                                    info!("pw-dump runs again");
                                }
                                if tx.blocking_send(Message::Batch(b)).is_err() {
                                    let _ = child.kill();
                                    return;
                                }
                            }
                            Err(e) => {
                                warn!("pw-dump output: {e}");
                                break;
                            }
                        }
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    log!(failures.level(), "pw-dump ended, restarting");
                }
                Err(e) => log!(failures.level(), "cannot start pw-dump: {e}"),
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
}

/// How failures of `pw-dump` are logged. Without PipeWire it fails every
/// second, so only the first failure in a row is a warning, the rest go to
/// debug level until a graph arrives again.
#[derive(Debug, Default)]
struct Failures {
    warned: bool,
}

impl Failures {
    /// The level for one more failure.
    fn level(&mut self) -> Level {
        if std::mem::replace(&mut self.warned, true) {
            Level::Debug
        } else {
            Level::Warn
        }
    }

    /// A graph arrived. True if that ends a run of failures.
    fn recovered(&mut self) -> bool {
        std::mem::take(&mut self.warned)
    }
}

/// What the main loop has to do after a graph update.
#[derive(Debug, Default, PartialEq)]
pub struct Update {
    pub events: Vec<Event>,
    /// The DAC came back (amplifier switched on): re-apply the route.
    pub dac_returned: bool,
    /// New problems: volumes not at 1.0, more than one stream at the DAC.
    pub warnings: Vec<String>,
}

/// Turns graph changes into events for the state machine.
#[derive(Debug, Default)]
pub struct Tracker {
    started: bool,
    /// Per source: its stream and whether it plays.
    seen: HashMap<Source, (Stream, bool)>,
    /// Last known rate per node. While a stream renegotiates its format, the
    /// format is briefly empty; the stream is still there.
    rates: HashMap<u32, u32>,
    dac: Option<String>,
    problems: BTreeSet<String>,
    /// Sources whose own interface says they are paused although their
    /// stream may run (AirPlay, see `mpris`). Cleared when the stream goes.
    paused: HashSet<Source>,
}

impl Tracker {
    /// Forgets the graph (PipeWire restarted). What the sources reported
    /// themselves stays.
    pub fn reset(&mut self) {
        let paused = std::mem::take(&mut self.paused);
        *self = Tracker {
            paused,
            ..Tracker::default()
        };
    }

    /// True once the first graph has been evaluated.
    pub fn started(&self) -> bool {
        self.started
    }

    /// Records whether a source reports itself paused. Call [`update`] next.
    ///
    /// [`update`]: Tracker::update
    pub fn set_paused(&mut self, source: Source, paused: bool) {
        if paused {
            self.paused.insert(source);
        } else {
            self.paused.remove(&source);
        }
    }

    /// `dac` is the configured DAC name ("auto" or a node name), `enabled`
    /// the sources the core looks after.
    pub fn update(&mut self, g: &Graph, dac: &str, enabled: &[Source]) -> Update {
        let mut up = Update::default();
        let mut streams = g.streams();
        self.rates
            .retain(|node, _| streams.iter().any(|s| s.id == *node));
        for s in &mut streams {
            match s.rate {
                Some(rate) => {
                    self.rates.insert(s.id, rate);
                }
                None => s.rate = self.rates.get(&s.id).copied(),
            }
        }
        let mut now = best_streams(&streams, enabled);
        self.paused.retain(|source| now.contains_key(source));
        for (source, (_, running)) in &mut now {
            if self.paused.contains(source) {
                *running = false;
            }
        }
        let dac_sink = g.dac(dac);
        let dac_name = dac_sink.as_ref().map(|s| s.name.clone());

        if !self.started {
            self.started = true;
            // The route PipeWire already has: a stream of ours whose target
            // is the DAC.
            let route = dac_name.as_ref().and_then(|d| {
                now.iter().find_map(|(&source, &(stream, _))| {
                    (g.target(stream.node).as_deref() == Some(d.as_str()))
                        .then_some(Route { source, stream })
                })
            });
            up.events.push(Event::Restored { route });
            for (&source, &(stream, running)) in &now {
                up.events.push(Event::StreamFound { source, stream });
                if running {
                    up.events.push(Event::Playback {
                        source,
                        playing: true,
                        initial: true,
                    });
                }
            }
        } else {
            for &source in enabled {
                let old = self.seen.get(&source).copied();
                let new = now.get(&source).copied();
                match (old, new) {
                    (old, Some((stream, _))) if old.map(|o| o.0) != Some(stream) => {
                        up.events.push(Event::StreamFound { source, stream });
                    }
                    (Some(_), None) => up.events.push(Event::StreamGone { source }),
                    _ => {}
                }
                let was = old.is_some_and(|o| o.1);
                let is = new.is_some_and(|n| n.1);
                if was != is {
                    up.events.push(Event::Playback {
                        source,
                        playing: is,
                        initial: false,
                    });
                }
            }
            up.dac_returned = self.dac.is_none() && dac_name.is_some();
        }
        self.seen = now;
        self.dac = dac_name;

        // Problems that defeat bit-perfect playback.
        let mut problems = BTreeSet::new();
        for s in g.streams() {
            if s.binary.as_deref().and_then(source_of).is_some() && !s.volumes.unity() {
                problems.insert(format!(
                    "stream {} ({}) volumes not 1.0: {:?}",
                    s.id, s.name, s.volumes
                ));
            }
        }
        if let Some(d) = &dac_sink {
            if !d.volumes.unity() {
                problems.insert(format!(
                    "DAC sink {} volumes not 1.0: {:?}",
                    d.name, d.volumes
                ));
            }
            let linked = g.linked_into(d.id);
            if linked.len() > 1 {
                problems.insert(format!("{} streams at the DAC: {linked:?}", linked.len()));
            }
        }
        up.warnings = problems.difference(&self.problems).cloned().collect();
        self.problems = problems;
        up
    }
}

/// Per source the stream to route: one with a format, preferring a running
/// one, then the newest. A program can own several stream nodes
/// (shairport-sync has a second one without format).
fn best_streams(streams: &[StreamNode], enabled: &[Source]) -> HashMap<Source, (Stream, bool)> {
    let mut best: HashMap<Source, &StreamNode> = HashMap::new();
    for s in streams {
        let Some(source) = s.binary.as_deref().and_then(source_of) else {
            continue;
        };
        if !enabled.contains(&source) || s.rate.is_none() {
            continue;
        }
        let better = match best.get(&source) {
            None => true,
            Some(b) => (s.running, s.id) > (b.running, b.id),
        };
        if better {
            best.insert(source, s);
        }
    }
    best.into_iter()
        .map(|(source, s)| {
            let stream = Stream {
                node: s.id,
                rate: s.rate.expect("filtered"),
            };
            (source, (stream, s.running))
        })
        .collect()
}

async fn pw_metadata(args: &[&str]) {
    debug!("pw-metadata {}", args.join(" "));
    match Command::new("pw-metadata")
        .args(args)
        .stdout(Stdio::null())
        .status()
        .await
    {
        Ok(s) if s.success() => {}
        Ok(s) => warn!("pw-metadata {} failed: {s}", args.join(" ")),
        Err(e) => warn!("cannot run pw-metadata: {e}"),
    }
}

/// Carries out a route: park every other stream first, so the DAC never
/// carries two streams, then set the rate, then move the routed stream to the
/// DAC. `None` parks everything and releases the rate. Skips what the graph
/// already shows.
pub async fn apply_route(g: &Graph, route: Option<Route>, dac: Option<&str>, park: &str) {
    let routed = route.map(|r| r.stream.node);
    for s in g.streams() {
        if Some(s.id) != routed && g.target(s.id).as_deref() != Some(park) {
            pw_metadata(&[&s.id.to_string(), "target.object", park]).await;
        }
    }
    let rate = route.map_or(0, |r| r.stream.rate);
    if g.force_rate() != rate {
        pw_metadata(&["-n", "settings", "0", "clock.force-rate", &rate.to_string()]).await;
    }
    match (route, dac) {
        (Some(r), Some(dac)) => {
            if g.target(r.stream.node).as_deref() != Some(dac) {
                pw_metadata(&[&r.stream.node.to_string(), "target.object", dac]).await;
            }
            info!(
                "route: {:?} (node {}) at {} Hz to {dac}",
                r.source, r.stream.node, r.stream.rate
            );
        }
        (Some(r), None) => warn!("route {:?}: no DAC present, stays parked", r.source),
        (None, _) => info!("route: all streams parked"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::tests::{client, sink, stream, targets};
    use serde_json::json;

    const ALL: [Source; 4] = [
        Source::Pibuz,
        Source::Soloist,
        Source::Airplay,
        Source::Webradio,
    ];
    const DAC: &str = "alsa_output.usb-MISSION.pro-output-0";

    fn graph(batch: Vec<Value>) -> Graph {
        let mut g = Graph::default();
        g.apply(&batch);
        g
    }

    fn base() -> Vec<Value> {
        vec![
            sink(32, "takefive-park"),
            sink(52, DAC),
            client(43, "soloist"),
            client(57, "shairport-sync"),
            client(66, "pibuz"),
        ]
    }

    #[test]
    fn only_the_first_failure_in_a_row_warns() {
        let mut f = Failures::default();
        // A normal start ends no run of failures.
        assert!(!f.recovered());
        // PipeWire restarts: one warning, then quiet while it is gone.
        assert_eq!(f.level(), Level::Warn);
        assert_eq!(f.level(), Level::Debug);
        assert_eq!(f.level(), Level::Debug);
        // It is back: reported once, and the next outage warns again.
        assert!(f.recovered());
        assert!(!f.recovered());
        assert_eq!(f.level(), Level::Warn);
    }

    #[test]
    fn start_reports_existing_route_streams_and_snapshots() {
        let mut b = base();
        b.push(stream(64, 43, "spotify", Some(44100), "running"));
        b.push(stream(
            70,
            66,
            "alsa_playback.pibuz",
            Some(96000),
            "running",
        ));
        b.push(targets(&[(64, DAC), (70, "takefive-park")]));
        let g = graph(b);
        let mut t = Tracker::default();
        let up = t.update(&g, "auto", &ALL);
        let spotify = Stream {
            node: 64,
            rate: 44100,
        };
        assert_eq!(
            up.events[0],
            Event::Restored {
                route: Some(Route {
                    source: Source::Soloist,
                    stream: spotify
                })
            }
        );
        assert!(up.events.contains(&Event::Playback {
            source: Source::Pibuz,
            playing: true,
            initial: true
        }));
        assert!(up.warnings.is_empty());
    }

    #[test]
    fn changes_become_events() {
        let mut g = graph(base());
        let mut t = Tracker::default();
        t.update(&g, "auto", &ALL);
        // pibuz opens its stream in the park sink and starts playing.
        g.apply(&[stream(
            70,
            66,
            "alsa_playback.pibuz",
            Some(96000),
            "suspended",
        )]);
        let up = t.update(&g, "auto", &ALL);
        assert_eq!(
            up.events,
            vec![Event::StreamFound {
                source: Source::Pibuz,
                stream: Stream {
                    node: 70,
                    rate: 96000
                }
            }]
        );
        g.apply(&[
            json!({"id": 70, "type": "PipeWire:Interface:Node", "info": {"state": "running"}}),
        ]);
        assert_eq!(
            t.update(&g, "auto", &ALL).events,
            vec![Event::Playback {
                source: Source::Pibuz,
                playing: true,
                initial: false
            }]
        );
        g.apply(&[json!({"id": 70, "info": null})]);
        assert_eq!(
            t.update(&g, "auto", &ALL).events,
            vec![
                Event::StreamGone {
                    source: Source::Pibuz
                },
                Event::Playback {
                    source: Source::Pibuz,
                    playing: false,
                    initial: false
                }
            ]
        );
    }

    #[test]
    fn a_briefly_empty_format_does_not_lose_the_stream() {
        let mut b = base();
        b.push(stream(59, 43, "spotify", Some(44100), "running"));
        let mut g = graph(b);
        let mut t = Tracker::default();
        t.update(&g, "auto", &ALL);
        g.apply(&[stream(59, 43, "spotify", None, "running")]);
        assert_eq!(t.update(&g, "auto", &ALL).events, vec![]);
        g.apply(&[stream(59, 43, "spotify", Some(44100), "running")]);
        assert_eq!(t.update(&g, "auto", &ALL).events, vec![]);
    }

    #[test]
    fn a_paused_source_does_not_play_while_its_stream_runs() {
        let airplay = |playing| Event::Playback {
            source: Source::Airplay,
            playing,
            initial: false,
        };
        let mut b = base();
        b.push(stream(59, 57, "Shairport Sync", Some(48000), "running"));
        let mut g = graph(b);
        let mut t = Tracker::default();
        t.update(&g, "auto", &ALL);
        // MPRIS says Paused; shairport-sync keeps the stream running.
        t.set_paused(Source::Airplay, true);
        assert_eq!(t.update(&g, "auto", &ALL).events, vec![airplay(false)]);
        // Resumed in the app: a start again, though the stream never stopped.
        t.set_paused(Source::Airplay, false);
        assert_eq!(t.update(&g, "auto", &ALL).events, vec![airplay(true)]);
        // The flag goes with the stream, so a stale one cannot block the next
        // session.
        t.set_paused(Source::Airplay, true);
        t.update(&g, "auto", &ALL);
        g.apply(&[json!({"id": 59, "info": null})]);
        t.update(&g, "auto", &ALL);
        g.apply(&[stream(61, 57, "Shairport Sync", Some(44100), "running")]);
        let up = t.update(&g, "auto", &ALL);
        assert!(up.events.contains(&airplay(true)), "{:?}", up.events);
    }

    #[test]
    fn the_paused_flag_survives_a_pipewire_restart() {
        let mut t = Tracker::default();
        t.set_paused(Source::Airplay, true);
        t.reset();
        let mut b = base();
        b.push(stream(59, 57, "Shairport Sync", Some(48000), "running"));
        let up = t.update(&graph(b), "auto", &ALL);
        assert!(
            !up.events
                .iter()
                .any(|e| matches!(e, Event::Playback { playing: true, .. })),
            "{:?}",
            up.events
        );
    }

    #[test]
    fn the_stream_with_a_format_is_chosen() {
        let mut b = base();
        b.push(stream(56, 57, "Shairport Sync", None, "idle"));
        b.push(stream(58, 57, "Shairport Sync", Some(44100), "running"));
        let best = best_streams(&graph(b).streams(), &ALL);
        assert_eq!(
            best[&Source::Airplay],
            (
                Stream {
                    node: 58,
                    rate: 44100
                },
                true
            )
        );
    }

    #[test]
    fn disabled_and_unknown_programs_are_ignored() {
        let mut b = base();
        b.push(client(90, "aplay"));
        b.push(stream(
            91,
            90,
            "alsa_playback.aplay",
            Some(48000),
            "running",
        ));
        b.push(stream(
            70,
            66,
            "alsa_playback.pibuz",
            Some(96000),
            "running",
        ));
        let best = best_streams(&graph(b).streams(), &[Source::Soloist]);
        assert!(best.is_empty());
    }

    #[test]
    fn dac_return_is_reported() {
        let mut g = graph(vec![sink(32, "takefive-park")]);
        let mut t = Tracker::default();
        t.update(&g, "auto", &ALL);
        g.apply(&[sink(52, DAC)]);
        assert!(t.update(&g, "auto", &ALL).dac_returned);
        assert!(!t.update(&g, "auto", &ALL).dac_returned);
    }

    #[test]
    fn volume_and_double_stream_warnings_once() {
        let mut b = base();
        let mut s = stream(64, 43, "spotify", Some(44100), "running");
        s["info"]["params"]["Props"][0]["channelVolumes"] = json!([0.125, 0.125]);
        b.push(s);
        b.push(json!({"id": 80, "type": "PipeWire:Interface:Link",
                      "info": {"output-node-id": 64, "input-node-id": 52, "state": "active"}}));
        b.push(json!({"id": 81, "type": "PipeWire:Interface:Link",
                      "info": {"output-node-id": 70, "input-node-id": 52, "state": "active"}}));
        let g = graph(b);
        let mut t = Tracker::default();
        let up = t.update(&g, "auto", &ALL);
        assert_eq!(up.warnings.len(), 2, "{:?}", up.warnings);
        assert!(t.update(&g, "auto", &ALL).warnings.is_empty());
    }
}
