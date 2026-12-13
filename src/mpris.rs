//! Watches shairport-sync's MPRIS `PlaybackStatus` on the session bus.
//!
//! shairport-sync keeps its PipeWire stream running while AirPlay is paused,
//! so the stream alone does not show a resume (S5.3). For AirPlay the core
//! therefore also asks MPRIS: a source whose status is `Paused` does not
//! count as playing, even with a running stream. Any other status (`Playing`,
//! `Stopped`, none at all) leaves the decision to PipeWire.
//!
//! Like `pw-dump --monitor` for PipeWire, a child process does the watching:
//! `busctl --user monitor --json=short`, one JSON message per line. It is
//! restarted when it ends. The same signals carry `Metadata`, the track with
//! its cover (`nowplaying`).

use std::process::Stdio;
use std::time::Duration;

use log::{debug, warn};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

use crate::nowplaying::{self, Track};

pub const SHAIRPORT: &str = "org.mpris.MediaPlayer2.ShairportSync";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

/// What the watcher reports.
#[derive(Debug, Clone, PartialEq)]
pub enum Mpris {
    /// `true` when shairport-sync reports `Paused`, `false` on any other
    /// status.
    Paused(bool),
    /// The track from `Metadata`.
    Track(Option<Track>),
}

/// Watches shairport-sync. Runs until the receiver is gone.
pub fn spawn_watch(tx: mpsc::Sender<Mpris>) {
    tokio::spawn(async move {
        let mut warned = false;
        loop {
            // The state before the first change: shairport-sync may already
            // be paused when the core starts.
            if let Some(status) = get_property("PlaybackStatus").await
                && tx
                    .send(Mpris::Paused(status["data"] == "Paused"))
                    .await
                    .is_err()
            {
                return;
            }
            if let Some(metadata) = get_property("Metadata").await
                && tx
                    .send(Mpris::Track(nowplaying::from_mpris(&metadata["data"])))
                    .await
                    .is_err()
            {
                return;
            }
            match watch(&tx).await {
                Ok(true) => return,
                Ok(false) => {}
                Err(e) if !warned => {
                    warn!("MPRIS watch: {e}");
                    warned = true;
                }
                Err(e) => debug!("MPRIS watch: {e}"),
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    });
}

/// Runs one `busctl monitor`. `Ok(true)`: the receiver is gone.
async fn watch(tx: &mpsc::Sender<Mpris>) -> Result<bool, String> {
    let mut child = Command::new("busctl")
        .args(["--user", "monitor", "--json=short", SHAIRPORT])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("cannot run busctl: {e}"))?;
    let out = child.stdout.take().expect("piped stdout");
    let mut lines = BufReader::new(out).lines();
    while let Some(line) = lines.next_line().await.map_err(|e| e.to_string())? {
        if let Some(status) = playback_status(&line) {
            debug!("AirPlay MPRIS status {status}");
            if tx.send(Mpris::Paused(status == "Paused")).await.is_err() {
                return Ok(true);
            }
        }
        if let Some(metadata) = changed(&line, "Metadata") {
            let track = nowplaying::from_mpris(&metadata["data"]);
            debug!("AirPlay track {track:?}");
            if tx.send(Mpris::Track(track)).await.is_err() {
                return Ok(true);
            }
        }
    }
    let status = child.wait().await.map_err(|e| e.to_string())?;
    Err(format!("busctl monitor ended: {status}"))
}

/// A property of the player right now (`{"type": …, "data": …}`), if
/// shairport-sync is on the bus.
async fn get_property(name: &str) -> Option<Value> {
    let out = Command::new("busctl")
        .args([
            "--user",
            "--json=short",
            "get-property",
            SHAIRPORT,
            PATH,
            PLAYER,
            name,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

/// The new `PlaybackStatus` from one line of `busctl monitor --json=short`,
/// if the line is a `PropertiesChanged` signal of the MPRIS player that
/// carries it.
pub fn playback_status(line: &str) -> Option<String> {
    changed(line, "PlaybackStatus")?["data"]
        .as_str()
        .map(str::to_string)
}

/// A property from one line of `busctl monitor --json=short`, if the line is
/// a `PropertiesChanged` signal of the MPRIS player that carries it.
fn changed(line: &str, property: &str) -> Option<Value> {
    let m: Value = serde_json::from_str(line).ok()?;
    if m["type"] != "signal" || m["member"] != "PropertiesChanged" || m["path"] != PATH {
        return None;
    }
    let data = &m["payload"]["data"];
    if data[0] != PLAYER {
        return None;
    }
    let value = &data[1][property];
    (!value.is_null()).then(|| value.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signal(path: &str, iface: &str, props: &str) -> String {
        format!(
            r#"{{"type":"signal","endian":"l","flags":1,"version":1,"cookie":42,"timestamp-realtime":1,"sender":":1.681","path":"{path}","interface":"org.freedesktop.DBus.Properties","member":"PropertiesChanged","payload":{{"type":"sa{{sv}}as","data":["{iface}",{props},[]]}}}}"#
        )
    }

    #[test]
    fn reads_playback_status() {
        let paused = signal(
            PATH,
            PLAYER,
            r#"{"PlaybackStatus":{"type":"s","data":"Paused"}}"#,
        );
        assert_eq!(playback_status(&paused).as_deref(), Some("Paused"));
        let playing = signal(
            PATH,
            PLAYER,
            r#"{"PlaybackStatus":{"type":"s","data":"Playing"}}"#,
        );
        assert_eq!(playback_status(&playing).as_deref(), Some("Playing"));
    }

    #[test]
    fn ignores_everything_else() {
        // shairport-sync's own interface carries the same news as PlayerState.
        let own = signal(
            "/org/gnome/ShairportSync",
            "org.gnome.ShairportSync.RemoteControl",
            r#"{"PlayerState":{"type":"s","data":"Paused"}}"#,
        );
        assert_eq!(playback_status(&own), None);
        let metadata = signal(PATH, PLAYER, r#"{"Metadata":{"type":"a{sv}","data":{}}}"#);
        assert_eq!(playback_status(&metadata), None);
        assert!(changed(&metadata, "Metadata").is_some());
        let call = r#"{"type":"method_call","path":"/org/mpris/MediaPlayer2","member":"Pause"}"#;
        assert_eq!(playback_status(call), None);
        assert_eq!(playback_status("not json"), None);
    }
}
