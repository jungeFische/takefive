//! The state machine of the core: which source is active and where its stream
//! goes. Pure logic without I/O: events in, commands out, time passed in.
//!
//! The rules:
//!
//! - **Last one wins.** A source that starts playing becomes active. The
//!   previous active source is paused if it was still playing.
//! - **Only real playback counts.** Modules report "playing" only for actual
//!   playback (Soloist: `is_active`). The first report after a module
//!   (re)connects is a snapshot, not a start: it never takes the DAC from
//!   another source.
//! - **Own pauses are not user actions.** A paused source changes nothing. A
//!   source that the core paused and that starts again within
//!   [`DEBOUNCE`] is paused again instead of taking over, so two sources
//!   cannot push each other off the DAC.
//! - **One stream at the DAC.** The route always follows the active source's
//!   stream. While the active source has no stream yet, everything is parked.
//! - **Stop from the user.** [`Event::Stop`] (web UI) pauses the active
//!   source and parks everything; no source is active until one starts
//!   again. The pause counts as one of the core's own: Soloist's stream
//!   reports "playing" again for a moment while it is parked, before the
//!   pause takes effect (t1000, S7.5). Nobody presses play within
//!   [`DEBOUNCE`].
//! - **Core or PipeWire restart.** [`Event::Restored`] adopts the route
//!   PipeWire already has, without pausing anything or changing the route.
//!   Everything known about the old graph is dropped: after a PipeWire
//!   restart node ids are handed out anew.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::Serialize;

/// How long a source the core paused cannot take over again by itself.
pub const DEBOUNCE: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Qobuz Connect
    Pibuz,
    /// Spotify Connect
    Soloist,
    /// AirPlay 2
    Airplay,
    /// Webradio through mpv
    Webradio,
}

/// A source's output stream in PipeWire, as the PipeWire module found it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Stream {
    /// PipeWire node id.
    pub node: u32,
    /// Sample rate of the stream's format.
    pub rate: u32,
}

/// What the PipeWire module should do: park every stream except this one,
/// set `clock.force-rate` to its rate and move it to the DAC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Route {
    pub source: Source,
    pub stream: Stream,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A module reports its source's playback state. `initial` marks the
    /// first report after the module (re)connected to its source.
    Playback {
        source: Source,
        playing: bool,
        initial: bool,
    },
    /// The source's output stream appeared or changed (node, rate).
    StreamFound { source: Source, stream: Stream },
    /// The source's output stream is gone.
    StreamGone { source: Source },
    /// The graph was read anew (core start, PipeWire restart): the route
    /// PipeWire has now, if any. Streams and playback known before are void.
    Restored { route: Option<Route> },
    /// The user stopped playback (web UI).
    Stop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Pause this source through its own interface.
    Pause(Source),
    /// Route this stream to the DAC and park all others; `None` parks all.
    Route(Option<Route>),
}

#[derive(Debug, Default)]
pub struct Core {
    active: Option<Source>,
    playing: HashMap<Source, bool>,
    streams: HashMap<Source, Stream>,
    /// What the PipeWire module was last told (or found at startup).
    routed: Option<Route>,
    /// When the core last paused a source.
    paused_by_core: HashMap<Source, Instant>,
}

impl Core {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active(&self) -> Option<Source> {
        self.active
    }

    pub fn routed(&self) -> Option<Route> {
        self.routed
    }

    /// The sources whose stream is running, in a fixed order.
    pub fn playing(&self) -> Vec<Source> {
        let mut out: Vec<Source> = (self.playing.iter())
            .filter_map(|(&s, &on)| on.then_some(s))
            .collect();
        out.sort();
        out
    }

    pub fn handle(&mut self, now: Instant, event: Event) -> Vec<Command> {
        let mut out = Vec::new();
        match event {
            Event::Playback {
                source,
                playing,
                initial,
            } => {
                let was_playing = self.playing.insert(source, playing).unwrap_or(false);
                if playing && !was_playing {
                    self.on_start(now, source, initial, &mut out);
                }
            }
            Event::StreamFound { source, stream } => {
                self.streams.insert(source, stream);
            }
            Event::StreamGone { source } => {
                self.streams.remove(&source);
            }
            Event::Restored { route } => {
                // A new graph: old node ids may now name other streams, and
                // a stream that did not come back no longer plays. Only the
                // core's own pauses stay; the sources did not restart.
                *self = Core {
                    paused_by_core: std::mem::take(&mut self.paused_by_core),
                    ..Core::default()
                };
                // Adopt what is there; the following route check then finds
                // nothing to change.
                self.routed = route;
                if let Some(r) = route {
                    self.active = Some(r.source);
                    self.streams.insert(r.source, r.stream);
                }
            }
            Event::Stop => {
                // Paused even if it does not seem to play (a station still
                // buffering would start after all); a pause does no harm.
                // Parked anyway, in case a source ignores the pause.
                if let Some(source) = self.active.take() {
                    self.pause(now, source, &mut out);
                }
            }
        }
        self.update_route(&mut out);
        out
    }

    fn on_start(&mut self, now: Instant, source: Source, initial: bool, out: &mut Vec<Command>) {
        if self.active == Some(source) {
            return;
        }
        if initial && self.active.is_some() {
            // A snapshot after reconnecting does not take the DAC away.
            return;
        }
        if let Some(at) = self.paused_by_core.get(&source)
            && now.duration_since(*at) < DEBOUNCE
        {
            self.pause(now, source, out);
            return;
        }
        if let Some(old) = self.active.replace(source)
            && self.playing.get(&old).copied().unwrap_or(false)
        {
            self.pause(now, old, out);
        }
    }

    fn pause(&mut self, now: Instant, source: Source, out: &mut Vec<Command>) {
        self.paused_by_core.insert(source, now);
        out.push(Command::Pause(source));
    }

    /// The route follows the active source's stream. Emits a command only
    /// when that differs from what PipeWire was last told.
    fn update_route(&mut self, out: &mut Vec<Command>) {
        let wanted = self.active.and_then(|source| {
            self.streams
                .get(&source)
                .map(|&stream| Route { source, stream })
        });
        if wanted != self.routed {
            self.routed = wanted;
            out.push(Command::Route(wanted));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Source::*;

    const PIBUZ_96: Stream = Stream {
        node: 70,
        rate: 96000,
    };
    const SOLOIST_44: Stream = Stream {
        node: 64,
        rate: 44100,
    };
    const AIRPLAY_44: Stream = Stream {
        node: 58,
        rate: 44100,
    };

    struct T {
        core: Core,
        start: Instant,
    }

    impl T {
        fn new() -> Self {
            T {
                core: Core::new(),
                start: Instant::now(),
            }
        }
        fn at(&mut self, ms: u64, event: Event) -> Vec<Command> {
            self.core
                .handle(self.start + Duration::from_millis(ms), event)
        }
    }

    fn play(source: Source) -> Event {
        Event::Playback {
            source,
            playing: true,
            initial: false,
        }
    }
    fn stop(source: Source) -> Event {
        Event::Playback {
            source,
            playing: false,
            initial: false,
        }
    }
    fn snapshot(source: Source, playing: bool) -> Event {
        Event::Playback {
            source,
            playing,
            initial: true,
        }
    }
    fn found(source: Source, stream: Stream) -> Event {
        Event::StreamFound { source, stream }
    }
    fn route(source: Source, stream: Stream) -> Command {
        Command::Route(Some(Route { source, stream }))
    }

    #[test]
    fn first_source_is_routed_once_its_stream_is_known() {
        let mut t = T::new();
        assert_eq!(t.at(0, play(Pibuz)), vec![]);
        assert_eq!(t.core.active(), Some(Pibuz));
        assert_eq!(
            t.at(10, found(Pibuz, PIBUZ_96)),
            vec![route(Pibuz, PIBUZ_96)]
        );
    }

    #[test]
    fn stream_before_playback_is_routed_when_playback_starts() {
        let mut t = T::new();
        assert_eq!(t.at(0, found(Soloist, SOLOIST_44)), vec![]);
        assert_eq!(t.at(5, play(Soloist)), vec![route(Soloist, SOLOIST_44)]);
    }

    #[test]
    fn last_one_wins_and_the_old_source_is_paused() {
        let mut t = T::new();
        t.at(0, play(Pibuz));
        t.at(0, found(Pibuz, PIBUZ_96));
        t.at(5000, found(Soloist, SOLOIST_44));
        assert_eq!(
            t.at(5010, play(Soloist)),
            vec![Command::Pause(Pibuz), route(Soloist, SOLOIST_44)]
        );
        assert_eq!(t.core.active(), Some(Soloist));
    }

    #[test]
    fn switching_parks_everything_until_the_new_stream_exists() {
        let mut t = T::new();
        t.at(0, play(Soloist));
        t.at(0, found(Soloist, SOLOIST_44));
        // AirPlay reports playing before its stream is known.
        assert_eq!(
            t.at(3000, play(Airplay)),
            vec![Command::Pause(Soloist), Command::Route(None)]
        );
        assert_eq!(
            t.at(3050, found(Airplay, AIRPLAY_44)),
            vec![route(Airplay, AIRPLAY_44)]
        );
    }

    #[test]
    fn a_paused_old_source_is_not_paused_again() {
        let mut t = T::new();
        t.at(0, play(Pibuz));
        t.at(0, found(Pibuz, PIBUZ_96));
        t.at(1000, stop(Pibuz));
        t.at(2000, found(Soloist, SOLOIST_44));
        assert_eq!(t.at(2000, play(Soloist)), vec![route(Soloist, SOLOIST_44)]);
    }

    #[test]
    fn pausing_the_active_source_keeps_its_route() {
        let mut t = T::new();
        t.at(0, play(Pibuz));
        t.at(0, found(Pibuz, PIBUZ_96));
        assert_eq!(t.at(1000, stop(Pibuz)), vec![]);
        assert_eq!(t.core.active(), Some(Pibuz));
        assert_eq!(t.at(2000, play(Pibuz)), vec![]);
    }

    #[test]
    fn own_pause_echo_does_not_switch_back() {
        let mut t = T::new();
        t.at(0, play(Pibuz));
        t.at(0, found(Pibuz, PIBUZ_96));
        t.at(5000, found(Soloist, SOLOIST_44));
        t.at(5000, play(Soloist));
        // pibuz confirms the pause the core sent.
        assert_eq!(t.at(5100, stop(Pibuz)), vec![]);
        assert_eq!(t.core.active(), Some(Soloist));
    }

    #[test]
    fn a_source_paused_by_the_core_cannot_take_over_right_away() {
        let mut t = T::new();
        t.at(0, play(Pibuz));
        t.at(0, found(Pibuz, PIBUZ_96));
        t.at(5000, found(Soloist, SOLOIST_44));
        t.at(5000, play(Soloist));
        t.at(5100, stop(Pibuz));
        // pibuz starts again by itself 300 ms after the core paused it.
        assert_eq!(t.at(5300, play(Pibuz)), vec![Command::Pause(Pibuz)]);
        assert_eq!(t.core.active(), Some(Soloist));
    }

    #[test]
    fn after_the_debounce_the_user_can_switch_back() {
        let mut t = T::new();
        t.at(0, play(Pibuz));
        t.at(0, found(Pibuz, PIBUZ_96));
        t.at(5000, found(Soloist, SOLOIST_44));
        t.at(5000, play(Soloist));
        t.at(5100, stop(Pibuz));
        assert_eq!(
            t.at(9000, play(Pibuz)),
            vec![Command::Pause(Soloist), route(Pibuz, PIBUZ_96)]
        );
    }

    #[test]
    fn a_reconnect_snapshot_does_not_take_the_dac() {
        let mut t = T::new();
        t.at(0, play(Soloist));
        t.at(0, found(Soloist, SOLOIST_44));
        t.at(1000, found(Pibuz, PIBUZ_96));
        assert_eq!(t.at(2000, snapshot(Pibuz, true)), vec![]);
        assert_eq!(t.core.active(), Some(Soloist));
    }

    #[test]
    fn a_snapshot_is_adopted_when_nothing_is_active() {
        let mut t = T::new();
        t.at(0, found(Pibuz, PIBUZ_96));
        assert_eq!(
            t.at(10, snapshot(Pibuz, true)),
            vec![route(Pibuz, PIBUZ_96)]
        );
    }

    #[test]
    fn restart_adopts_the_existing_route_without_commands() {
        let mut t = T::new();
        let existing = Route {
            source: Airplay,
            stream: AIRPLAY_44,
        };
        assert_eq!(
            t.at(
                0,
                Event::Restored {
                    route: Some(existing)
                }
            ),
            vec![]
        );
        assert_eq!(t.core.active(), Some(Airplay));
        // Modules connect and report what they see; nothing changes.
        assert_eq!(t.at(10, found(Airplay, AIRPLAY_44)), vec![]);
        assert_eq!(t.at(20, snapshot(Airplay, true)), vec![]);
        assert_eq!(t.at(30, snapshot(Pibuz, true)), vec![]);
        assert_eq!(t.at(40, found(Pibuz, PIBUZ_96)), vec![]);
        assert_eq!(t.core.routed(), Some(existing));
    }

    #[test]
    fn restart_without_route_routes_the_first_real_start() {
        let mut t = T::new();
        assert_eq!(t.at(0, Event::Restored { route: None }), vec![]);
        t.at(10, found(Soloist, SOLOIST_44));
        assert_eq!(t.at(20, play(Soloist)), vec![route(Soloist, SOLOIST_44)]);
    }

    #[test]
    fn a_pipewire_restart_forgets_the_old_graph() {
        let mut t = T::new();
        t.at(0, play(Pibuz));
        t.at(0, found(Pibuz, PIBUZ_96));
        // PipeWire restarts; nothing of ours is at the DAC afterwards.
        assert_eq!(t.at(1000, Event::Restored { route: None }), vec![]);
        assert_eq!(t.core.active(), None);
        assert!(t.core.playing().is_empty());
        // Soloist's new stream gets pibuz's old node id: not routed.
        let soloist = Stream {
            node: PIBUZ_96.node,
            rate: 44100,
        };
        assert_eq!(t.at(1100, found(Soloist, soloist)), vec![]);
        // A stream that runs after the restart is adopted as at a core start.
        assert_eq!(
            t.at(1200, snapshot(Soloist, true)),
            vec![route(Soloist, soloist)]
        );
    }

    #[test]
    fn the_debounce_survives_a_pipewire_restart() {
        let mut t = T::new();
        t.at(0, play(Pibuz));
        t.at(0, found(Pibuz, PIBUZ_96));
        t.at(5000, found(Soloist, SOLOIST_44));
        t.at(5000, play(Soloist));
        t.at(5100, Event::Restored { route: None });
        t.at(5200, found(Soloist, SOLOIST_44));
        t.at(5200, snapshot(Soloist, true));
        // pibuz, paused by the core 300 ms ago, does not take over.
        t.at(5300, found(Pibuz, PIBUZ_96));
        assert_eq!(t.at(5300, play(Pibuz)), vec![Command::Pause(Pibuz)]);
        assert_eq!(t.core.active(), Some(Soloist));
    }

    #[test]
    fn a_new_rate_reroutes_the_active_stream() {
        let mut t = T::new();
        t.at(0, play(Pibuz));
        t.at(0, found(Pibuz, PIBUZ_96));
        let cd = Stream {
            node: 70,
            rate: 44100,
        };
        assert_eq!(t.at(1000, found(Pibuz, cd)), vec![route(Pibuz, cd)]);
    }

    #[test]
    fn a_vanished_stream_parks_and_its_return_reroutes() {
        let mut t = T::new();
        t.at(0, play(Pibuz));
        t.at(0, found(Pibuz, PIBUZ_96));
        assert_eq!(
            t.at(1000, Event::StreamGone { source: Pibuz }),
            vec![Command::Route(None)]
        );
        let again = Stream {
            node: 71,
            rate: 96000,
        };
        assert_eq!(t.at(2000, found(Pibuz, again)), vec![route(Pibuz, again)]);
    }

    #[test]
    fn streams_of_inactive_sources_never_reach_the_dac() {
        let mut t = T::new();
        t.at(0, play(Pibuz));
        t.at(0, found(Pibuz, PIBUZ_96));
        assert_eq!(t.at(100, found(Soloist, SOLOIST_44)), vec![]);
        assert_eq!(t.at(200, found(Airplay, AIRPLAY_44)), vec![]);
        assert_eq!(t.core.routed().map(|r| r.source), Some(Pibuz));
    }

    #[test]
    fn the_r5_sequence() {
        // Qobuz 96k -> Spotify 44.1k -> AirPlay 44.1k -> Qobuz 96k, as tested
        // by hand in risk test R5.
        let mut t = T::new();
        t.at(0, found(Pibuz, PIBUZ_96));
        assert_eq!(t.at(0, play(Pibuz)), vec![route(Pibuz, PIBUZ_96)]);
        t.at(60_000, found(Soloist, SOLOIST_44));
        assert_eq!(
            t.at(60_000, play(Soloist)),
            vec![Command::Pause(Pibuz), route(Soloist, SOLOIST_44)]
        );
        t.at(60_100, stop(Pibuz));
        t.at(60_200, Event::StreamGone { source: Pibuz });
        t.at(120_000, found(Airplay, AIRPLAY_44));
        assert_eq!(
            t.at(120_000, play(Airplay)),
            vec![Command::Pause(Soloist), route(Airplay, AIRPLAY_44)]
        );
        t.at(120_100, stop(Soloist));
        // The user switches the Qobuz app from AirPlay to Connect: AirPlay
        // stops by itself, pibuz starts.
        t.at(180_000, stop(Airplay));
        let pibuz_again = Stream {
            node: 75,
            rate: 96000,
        };
        t.at(180_100, found(Pibuz, pibuz_again));
        assert_eq!(t.at(180_200, play(Pibuz)), vec![route(Pibuz, pibuz_again)]);
    }

    #[test]
    fn stop_pauses_the_active_source_and_parks() {
        let mut t = T::new();
        t.at(0, play(Pibuz));
        assert_eq!(
            t.at(10, found(Pibuz, PIBUZ_96)),
            vec![route(Pibuz, PIBUZ_96)]
        );
        assert_eq!(
            t.at(5000, Event::Stop),
            vec![Command::Pause(Pibuz), Command::Route(None)]
        );
        assert_eq!(t.core.active(), None);
        // The paused source going quiet changes nothing.
        assert_eq!(t.at(5100, stop(Pibuz)), vec![]);
    }

    #[test]
    fn stop_without_an_active_source_does_nothing() {
        let mut t = T::new();
        assert_eq!(t.at(0, Event::Stop), vec![]);
    }

    #[test]
    fn stop_pauses_an_active_source_that_does_not_play() {
        // A station that still buffers: active, stream there, not playing.
        let mut t = T::new();
        t.at(0, play(Webradio));
        t.at(10, found(Webradio, AIRPLAY_44));
        t.at(20, stop(Webradio));
        assert_eq!(
            t.at(5000, Event::Stop),
            vec![Command::Pause(Webradio), Command::Route(None)]
        );
    }

    #[test]
    fn a_source_that_ignores_the_stop_stays_parked() {
        let mut t = T::new();
        t.at(0, play(Airplay));
        t.at(10, found(Airplay, AIRPLAY_44));
        t.at(5000, Event::Stop);
        // Still playing, and its stream changes: nothing reaches the DAC.
        let other = Stream {
            node: 59,
            rate: 48000,
        };
        assert_eq!(t.at(5100, found(Airplay, other)), vec![]);
        assert_eq!(t.core.routed(), None);
        // Stopped and started again in the app: it plays again.
        t.at(8000, stop(Airplay));
        assert_eq!(t.at(9000, play(Airplay)), vec![route(Airplay, other)]);
    }

    #[test]
    fn the_echo_of_a_stop_does_not_take_the_dac() {
        // On t1000 (S7.5): Soloist's parked stream reported "playing" again
        // 60 ms after the stop, before the pause took effect.
        let mut t = T::new();
        t.at(0, play(Soloist));
        t.at(10, found(Soloist, SOLOIST_44));
        t.at(5000, Event::Stop);
        t.at(5040, stop(Soloist));
        assert_eq!(t.at(5100, play(Soloist)), vec![Command::Pause(Soloist)]);
        assert_eq!(t.core.active(), None);
        assert_eq!(t.core.routed(), None);
    }

    #[test]
    fn playing_again_after_a_stop_is_a_start() {
        let mut t = T::new();
        t.at(0, play(Soloist));
        t.at(10, found(Soloist, SOLOIST_44));
        t.at(5000, Event::Stop);
        t.at(5100, stop(Soloist));
        // From the app, after DEBOUNCE.
        assert_eq!(t.at(7000, play(Soloist)), vec![route(Soloist, SOLOIST_44)]);
        assert_eq!(t.core.active(), Some(Soloist));
    }
}
