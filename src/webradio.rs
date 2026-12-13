//! Webradio through mpv: the station list, commands, and what mpv plays.
//!
//! mpv runs as its own user service, idle until told to play, and listens on
//! a Unix socket for JSON commands (one per line). The core talks to it like
//! to the other sources:
//!
//! - Starting a station is a user action, like pressing play in an app: the
//!   local interface sends `loadfile`. Whether the station then reaches the
//!   DAC, the state machine decides when mpv's stream shows up in PipeWire.
//! - Pause means `stop`: a radio stream cannot resume where it was, and a
//!   stopped mpv has no stream at all.
//! - A watcher keeps one connection open and observes `path` (the station's
//!   URL) and `metadata` (the ICY title), restarted when mpv goes away.

use std::path::Path;
use std::time::Duration;

use log::{debug, warn};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::mpsc;
use tokio::time::timeout;

/// How long a command may take before the core gives up on it.
const TIMEOUT: Duration = Duration::from_secs(3);

/// One station from the list.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Station {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    #[serde(default)]
    station: Vec<Station>,
}

/// Reads the station list. A missing or broken file gives an empty list and
/// a warning: the other sources work without it.
pub fn load_stations(path: &Path) -> Vec<Station> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            warn!("webradio: cannot read {}: {e}", path.display());
            return Vec::new();
        }
    };
    match parse_stations(&text) {
        Ok(list) => list,
        Err(e) => {
            warn!("webradio: invalid station list {}: {e}", path.display());
            Vec::new()
        }
    }
}

pub fn parse_stations(text: &str) -> Result<Vec<Station>, toml::de::Error> {
    toml::from_str::<List>(text).map(|l| l.station)
}

/// What mpv plays right now, as the watcher sees it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Playing {
    /// The URL mpv was given; `None` while idle.
    pub url: Option<String>,
    /// The stream's ICY title, if it sends one.
    pub title: Option<String>,
}

/// What the local interface shows about webradio.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Radio {
    /// Position in the station list, if the URL is on it.
    pub station: Option<usize>,
    /// The station's name from the list, else what the stream calls itself.
    pub name: Option<String>,
    pub title: Option<String>,
}

impl Radio {
    /// Joins what mpv plays with the station list. `None` while mpv is idle.
    pub fn from(playing: &Playing, stations: &[Station]) -> Option<Radio> {
        let url = playing.url.as_deref()?;
        let station = stations.iter().position(|s| s.url == url);
        Some(Radio {
            station,
            name: station.map(|i| stations[i].name.clone()),
            title: playing.title.clone(),
        })
    }
}

/// Sends one command on a fresh connection and waits for its answer. Events
/// that mpv sends in between are skipped.
pub async fn command(socket: &str, args: Value) -> Result<(), String> {
    let exchange = async {
        let stream = UnixStream::connect(socket)
            .await
            .map_err(|e| format!("{socket}: {e}"))?;
        let (read, mut write) = stream.into_split();
        let request = json!({"command": args, "request_id": 1});
        write
            .write_all(format!("{request}\n").as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        let mut lines = BufReader::new(read).lines();
        while let Some(line) = lines.next_line().await.map_err(|e| e.to_string())? {
            let Ok(reply) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if reply["request_id"] != 1 {
                continue;
            }
            return match reply["error"].as_str() {
                Some("success") => Ok(()),
                other => Err(format!("{args}: {}", other.unwrap_or("no error field"))),
            };
        }
        Err(format!("{args}: connection closed without an answer"))
    };
    timeout(TIMEOUT, exchange)
        .await
        .map_err(|_| format!("{socket}: no answer within {TIMEOUT:?}"))?
}

/// Watches mpv and sends what it plays whenever that changes. Runs until the
/// receiver is gone.
pub fn spawn_watch(socket: String, tx: mpsc::Sender<Playing>) {
    tokio::spawn(async move {
        let mut warned = false;
        loop {
            match watch(&socket, &tx).await {
                Ok(true) => return,
                Ok(false) => {}
                Err(e) if !warned => {
                    warn!("webradio watch: {e}");
                    warned = true;
                }
                Err(e) => debug!("webradio watch: {e}"),
            }
            // mpv is gone: nothing plays.
            if tx.send(Playing::default()).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    });
}

/// One connection to mpv. `Ok(true)`: the receiver is gone.
async fn watch(socket: &str, tx: &mpsc::Sender<Playing>) -> Result<bool, String> {
    let stream = UnixStream::connect(socket)
        .await
        .map_err(|e| format!("{socket}: {e}"))?;
    let (read, mut write) = stream.into_split();
    for (id, property) in [(1, "path"), (2, "metadata")] {
        let observe = json!({"command": ["observe_property", id, property]});
        write
            .write_all(format!("{observe}\n").as_bytes())
            .await
            .map_err(|e| e.to_string())?;
    }
    let mut playing = Playing::default();
    let mut lines = BufReader::new(read).lines();
    while let Some(line) = lines.next_line().await.map_err(|e| e.to_string())? {
        let Ok(event) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if !apply(&mut playing, &event) {
            continue;
        }
        debug!("webradio: {playing:?}");
        if tx.send(playing.clone()).await.is_err() {
            return Ok(true);
        }
    }
    Err("mpv closed the connection".into())
}

/// Applies one `property-change` event; true if something changed.
pub fn apply(playing: &mut Playing, event: &Value) -> bool {
    if event["event"] != "property-change" {
        return false;
    }
    let before = playing.clone();
    match event["name"].as_str() {
        Some("path") => {
            playing.url = event["data"].as_str().map(str::to_string);
            if playing.url != before.url {
                playing.title = None;
            }
        }
        Some("metadata") => {
            playing.title = event["data"]["icy-title"]
                .as_str()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_string);
        }
        _ => {}
    }
    *playing != before
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::UnixListener;

    const LIST: &str = r#"
[[station]]
name = "Deutschlandfunk"
url = "https://example.org/dlf.mp3"

[[station]]
name = "Kultur"
url = "https://example.org/kultur.mp3"
"#;

    #[test]
    fn the_shipped_list_parses() {
        let list = parse_stations(include_str!("../setup/etc/takefive/stations.toml")).unwrap();
        assert!(!list.is_empty());
    }

    #[test]
    fn stations_and_unknown_keys() {
        let list = parse_stations(LIST).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].name, "Kultur");
        assert!(parse_stations("[[station]]\nname = \"x\"\nurl = \"y\"\nlogo = \"z\"\n").is_err());
        assert_eq!(parse_stations("").unwrap(), vec![]);
    }

    fn change(name: &str, data: Value) -> Value {
        json!({"event": "property-change", "id": 1, "name": name, "data": data})
    }

    #[test]
    fn events_follow_mpv() {
        let mut p = Playing::default();
        assert!(apply(
            &mut p,
            &change("path", json!("https://example.org/dlf.mp3"))
        ));
        assert!(apply(
            &mut p,
            &change(
                "metadata",
                json!({"icy-name": "Deutschlandfunk", "icy-title": "Nachrichten "})
            )
        ));
        assert_eq!(p.title.as_deref(), Some("Nachrichten"));
        // The same again changes nothing.
        assert!(!apply(
            &mut p,
            &change("metadata", json!({"icy-title": "Nachrichten"}))
        ));
        // A new station drops the old title.
        assert!(apply(
            &mut p,
            &change("path", json!("https://example.org/kultur.mp3"))
        ));
        assert_eq!(p.title, None);
        // Stop: mpv reports no path.
        assert!(apply(&mut p, &change("path", Value::Null)));
        assert_eq!(p, Playing::default());
        assert!(!apply(&mut p, &json!({"event": "idle"})));
    }

    #[test]
    fn radio_joins_the_list() {
        let list = parse_stations(LIST).unwrap();
        let p = Playing {
            url: Some("https://example.org/kultur.mp3".into()),
            title: Some("Konzert".into()),
        };
        let r = Radio::from(&p, &list).unwrap();
        assert_eq!((r.station, r.name.as_deref()), (Some(1), Some("Kultur")));
        let other = Playing {
            url: Some("https://elsewhere.example/x.mp3".into()),
            title: None,
        };
        assert_eq!(Radio::from(&other, &list).unwrap().station, None);
        assert_eq!(Radio::from(&Playing::default(), &list), None);
    }

    /// A fake mpv: answers every command after an unrelated event.
    async fn fake_mpv(
        path: &std::path::Path,
        error: &'static str,
    ) -> tokio::task::JoinHandle<Value> {
        let listener = UnixListener::bind(path).unwrap();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (read, mut write) = stream.into_split();
            let mut lines = BufReader::new(read).lines();
            let line = lines.next_line().await.unwrap().unwrap();
            let request: Value = serde_json::from_str(&line).unwrap();
            write
                .write_all(b"{\"event\":\"audio-reconfig\"}\n")
                .await
                .unwrap();
            let reply = json!({"request_id": request["request_id"], "error": error, "data": null});
            write
                .write_all(format!("{reply}\n").as_bytes())
                .await
                .unwrap();
            request
        })
    }

    #[tokio::test]
    async fn commands_wait_for_their_answer() {
        let dir = std::env::temp_dir().join(format!("tf-mpv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ok = dir.join("ok.sock");
        let _ = std::fs::remove_file(&ok);
        let server = fake_mpv(&ok, "success").await;
        command(
            ok.to_str().unwrap(),
            json!(["loadfile", "https://example.org/dlf.mp3"]),
        )
        .await
        .unwrap();
        let request = server.await.unwrap();
        assert_eq!(request["command"][0], "loadfile");

        let bad = dir.join("bad.sock");
        let _ = std::fs::remove_file(&bad);
        let server = fake_mpv(&bad, "loading failed").await;
        let e = command(bad.to_str().unwrap(), json!(["loadfile", "x"]))
            .await
            .unwrap_err();
        assert!(e.contains("loading failed"), "{e}");
        server.await.unwrap();

        let e = command(dir.join("none.sock").to_str().unwrap(), json!(["stop"]))
            .await
            .unwrap_err();
        assert!(e.contains("none.sock"), "{e}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
