//! What plays: title, artist, album and cover, from each source's own
//! interface.
//!
//! - pibuz: `GET /api/now-playing` once, then `TrackStarted` from its event
//!   stream (`/api/events`). Both carry the same track fields.
//! - Soloist: `playback_state` on its WebSocket API. It describes the
//!   Spotify account, which may be playing on a phone; the core shows it
//!   only while Soloist is the active source.
//! - AirPlay: MPRIS `Metadata` (see `mpris`), the cover as a local file.
//! - Webradio: the ICY title from mpv (see `webradio`), no cover.
//!
//! Covers are fetched only when a browser asks for one (`load_cover`), the
//! HTTPS ones through `curl` like the other command-line tools of the core.
//! The sources already hand out a fitting size (Qobuz 600 px, Spotify
//! 640 px), so nothing is resized.

use std::process::Stdio;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use log::{debug, warn};
use serde::Serialize;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

use crate::state::Source;

/// Where shairport-sync keeps its covers; the only files the core serves.
pub const AIRPLAY_COVERS: &str = "/tmp/shairport-sync/.cache/coverart/";

/// The largest cover the core keeps.
const COVER_MAX: usize = 4 * 1024 * 1024;

/// One track as a source reports it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Track {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// Where the cover comes from: an `https://` URL or a local file. Never
    /// shown to browsers; they get `/api/cover/<id>` instead.
    #[serde(skip)]
    pub cover: Option<String>,
}

fn text(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// A track from pibuz (`now-playing`'s `track`, or `TrackStarted`'s).
pub fn from_pibuz(track: &Value) -> Option<Track> {
    if !track.is_object() {
        return None;
    }
    Some(Track {
        title: text(&track["title"]),
        artist: text(&track["artist"]),
        album: text(&track["album"]),
        cover: text(&track["artwork_url"]),
    })
}

/// A track from Soloist's `playback_state` event; `None` without an item.
pub fn from_soloist(event: &Value) -> Option<Track> {
    let item = &event["item"];
    if !item.is_object() {
        return None;
    }
    let decorations = &item["decorations"];
    let names: Vec<String> = (decorations["creators"].as_array().into_iter().flatten())
        .filter_map(|c| text(&c["entity"]["decorations"]["identity"]["name"]))
        .collect();
    let covers = decorations["visual_identity"]["cover"].as_array();
    let cover = covers.and_then(|list| {
        ["large", "default", "xlarge", "small"]
            .iter()
            .find_map(|size| {
                list.iter()
                    .find(|c| c["size"] == *size)
                    .and_then(|c| text(&c["url"]))
            })
    });
    Some(Track {
        title: text(&decorations["identity"]["name"]),
        artist: (!names.is_empty()).then(|| names.join(", ")),
        album: text(&decorations["parent"]["entity"]["decorations"]["identity"]["name"]),
        cover,
    })
}

/// A track from MPRIS `Metadata` as `busctl --json=short` prints it
/// (`{"xesam:title": {"type": "s", "data": …}, …}`).
pub fn from_mpris(metadata: &Value) -> Option<Track> {
    if !metadata.is_object() {
        return None;
    }
    let artists: Vec<String> = (metadata["xesam:artist"]["data"].as_array().into_iter())
        .flatten()
        .filter_map(text)
        .collect();
    let cover = text(&metadata["mpris:artUrl"]["data"])
        .and_then(|u| u.strip_prefix("file://").map(str::to_string));
    Some(Track {
        title: text(&metadata["xesam:title"]["data"]),
        artist: (!artists.is_empty()).then(|| artists.join(", ")),
        album: text(&metadata["xesam:album"]["data"]),
        cover,
    })
}

/// What the local interface shows about the active source's track.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Now {
    pub source: Source,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// `/api/cover/<id>`; the id changes with the cover.
    pub cover: Option<String>,
    #[serde(skip)]
    pub cover_src: Option<String>,
}

impl Now {
    pub fn from(source: Source, track: &Track) -> Now {
        Now {
            source,
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            cover: track
                .cover
                .as_deref()
                .map(|c| format!("/api/cover/{}", cover_id(c))),
            cover_src: track.cover.clone(),
        }
    }
}

/// A short id for a cover source, stable while the program runs.
pub fn cover_id(src: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    src.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Loads a cover: HTTPS through `curl`, shairport-sync's files from disk.
/// Returns the bytes and their content type.
pub async fn load_cover(src: &str) -> Result<(Vec<u8>, &'static str), String> {
    let bytes = if src.starts_with("https://") {
        let max = COVER_MAX.to_string();
        let out = Command::new("curl")
            .args(["-sS", "--fail", "--proto", "=https", "--max-time", "10"])
            .args(["--max-filesize", &max, "--", src])
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .output()
            .await
            .map_err(|e| format!("cannot run curl: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!("{src}: {}", err.trim()));
        }
        out.stdout
    } else if let Some(name) = src.strip_prefix(AIRPLAY_COVERS)
        && !name.contains('/')
        && !name.starts_with('.')
    {
        let bytes = std::fs::read(src).map_err(|e| format!("{src}: {e}"))?;
        if bytes.len() > COVER_MAX {
            return Err(format!("{src}: larger than {COVER_MAX} bytes"));
        }
        bytes
    } else {
        return Err(format!("{src}: not a cover the core serves"));
    };
    let kind = content_type(&bytes);
    Ok((bytes, kind))
}

/// The image type by its first bytes; covers are JPEG or PNG.
fn content_type(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

/// Runs a watcher again and again: logs the first failure as a warning,
/// later ones at debug level, and waits 5 s in between. Before each new
/// attempt it reports "no track". Ends when the receiver is gone.
fn keep_watching<F, Fut>(
    name: &'static str,
    source: Source,
    tx: mpsc::Sender<(Source, Option<Track>)>,
    f: F,
) where
    F: Fn(mpsc::Sender<(Source, Option<Track>)>) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<bool, String>> + Send,
{
    tokio::spawn(async move {
        let mut warned = false;
        loop {
            match f(tx.clone()).await {
                Ok(true) => return,
                Ok(false) => {}
                Err(e) if !warned => {
                    warn!("{name}: {e}");
                    warned = true;
                }
                Err(e) => debug!("{name}: {e}"),
            }
            if tx.send((source, None)).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    });
}

/// Watches pibuz's track. `api` is its base URL (`http://127.0.0.1:8182`).
pub fn spawn_pibuz(api: String, tx: mpsc::Sender<(Source, Option<Track>)>) {
    keep_watching("pibuz track watch", Source::Pibuz, tx, move |tx| {
        let api = api.clone();
        async move { watch_pibuz(&api, &tx).await }
    });
}

/// HTTP/1.0, so that pibuz answers without chunked encoding: the body is
/// the rest of the connection.
async fn http10_get(host: &str, path: &str) -> Result<BufReader<TcpStream>, String> {
    let mut stream = TcpStream::connect(host)
        .await
        .map_err(|e| format!("{host}: {e}"))?;
    let request = format!("GET {path} HTTP/1.0\r\nHost: {host}\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream);
    let mut status = String::new();
    reader
        .read_line(&mut status)
        .await
        .map_err(|e| e.to_string())?;
    if status.split_whitespace().nth(1) != Some("200") {
        return Err(format!("GET {path}: {}", status.trim()));
    }
    // Skip the headers.
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .await
            .map_err(|e| e.to_string())?;
        if n == 0 || line.trim().is_empty() {
            return Ok(reader);
        }
    }
}

async fn watch_pibuz(
    api: &str,
    tx: &mpsc::Sender<(Source, Option<Track>)>,
) -> Result<bool, String> {
    let host = api
        .strip_prefix("http://")
        .map(|r| r.split('/').next().unwrap_or(r))
        .ok_or_else(|| format!("{api}: only http:// is supported"))?;
    let mut body = String::new();
    timeout(Duration::from_secs(3), async {
        http10_get(host, "/api/now-playing")
            .await?
            .read_to_string(&mut body)
            .await
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|_| format!("{host}: no answer within 3 s"))??;
    let now: Value = serde_json::from_str(&body).map_err(|e| format!("now-playing: {e}"))?;
    if tx
        .send((Source::Pibuz, from_pibuz(&now["track"])))
        .await
        .is_err()
    {
        return Ok(true);
    }
    let mut lines = http10_get(host, "/api/events").await?.lines();
    while let Some(line) = lines.next_line().await.map_err(|e| e.to_string())? {
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let Ok(event) = serde_json::from_str::<Value>(data.trim()) else {
            continue;
        };
        if event["type"] != "TrackStarted" {
            continue;
        }
        let track = from_pibuz(&event["data"]["track"]);
        debug!("pibuz track: {track:?}");
        if tx.send((Source::Pibuz, track)).await.is_err() {
            return Ok(true);
        }
    }
    Err("pibuz closed its event stream".into())
}

/// Watches Soloist's track over its WebSocket API.
pub fn spawn_soloist(ws: String, tx: mpsc::Sender<(Source, Option<Track>)>) {
    keep_watching("Soloist track watch", Source::Soloist, tx, move |tx| {
        let ws = ws.clone();
        async move { watch_soloist(&ws, &tx).await }
    });
}

async fn watch_soloist(
    url: &str,
    tx: &mpsc::Sender<(Source, Option<Track>)>,
) -> Result<bool, String> {
    let (mut ws, _) = tokio_tungstenite::connect_async(url)
        .await
        .map_err(|e| format!("{url}: {e}"))?;
    let mut last: Option<Track> = None;
    while let Some(message) = ws.next().await {
        let text = match message.map_err(|e| e.to_string())? {
            Message::Text(t) => t,
            Message::Ping(p) => {
                let _ = ws.send(Message::Pong(p)).await;
                continue;
            }
            _ => continue,
        };
        let Ok(event) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if event["type"] != "playback_state" {
            continue;
        }
        let track = from_soloist(&event);
        // playback_state comes with every position and status change.
        if track == last {
            continue;
        }
        debug!("Soloist track: {track:?}");
        last = track.clone();
        if tx.send((Source::Soloist, track)).await.is_err() {
            return Ok(true);
        }
    }
    Err("Soloist closed the connection".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pibuz_tracks() {
        let t = from_pibuz(&json!({
            "title": "Algorithm", "artist": "Muse", "album": "Simulation Theory",
            "artwork_url": "https://static.qobuz.com/images/covers/da/c4/y98v7djadc4da_600.jpg",
            "id": 53060980
        }))
        .unwrap();
        assert_eq!(t.title.as_deref(), Some("Algorithm"));
        assert_eq!(t.artist.as_deref(), Some("Muse"));
        assert!(t.cover.unwrap().ends_with("_600.jpg"));
        assert_eq!(from_pibuz(&Value::Null), None);
    }

    #[test]
    fn soloist_tracks() {
        let event = json!({"type": "playback_state", "status": "playing", "item": {
            "uri": "spotify:track:x", "decorations": {
                "identity": {"name": "Been Undone - Bright-Side Mix"},
                "visual_identity": {"cover": [
                    {"url": "https://i.scdn.co/image/small", "size": "small"},
                    {"url": "https://i.scdn.co/image/default", "size": "default"},
                    {"url": "https://i.scdn.co/image/large", "size": "large"}]},
                "parent": {"entity": {"decorations": {"identity": {"name": "o\\i"}}}},
                "creators": [
                    {"entity": {"decorations": {"identity": {"name": "Peter Gabriel"}}}},
                    {"entity": {"decorations": {"identity": {"name": "Tchad Blake"}}}}]}}});
        let t = from_soloist(&event).unwrap();
        assert_eq!(t.title.as_deref(), Some("Been Undone - Bright-Side Mix"));
        assert_eq!(t.artist.as_deref(), Some("Peter Gabriel, Tchad Blake"));
        assert_eq!(t.album.as_deref(), Some("o\\i"));
        assert_eq!(t.cover.as_deref(), Some("https://i.scdn.co/image/large"));
        assert_eq!(
            from_soloist(&json!({"type": "playback_state", "item": null})),
            None
        );
    }

    #[test]
    fn mpris_tracks() {
        let m = json!({
            "mpris:artUrl": {"type": "s", "data": "file:///tmp/shairport-sync/.cache/coverart/cover-f6.jpg"},
            "xesam:title": {"type": "s", "data": "Sometimes"},
            "xesam:album": {"type": "s", "data": "Gravity At Last"},
            "xesam:artist": {"type": "as", "data": ["Ayo"]}});
        let t = from_mpris(&m).unwrap();
        assert_eq!(t.artist.as_deref(), Some("Ayo"));
        assert_eq!(
            t.cover.as_deref(),
            Some("/tmp/shairport-sync/.cache/coverart/cover-f6.jpg")
        );
        assert_eq!(from_mpris(&json!({})).unwrap(), Track::default());
    }

    #[test]
    fn now_hides_the_cover_source() {
        let t = Track {
            title: Some("A".into()),
            cover: Some("https://i.scdn.co/image/large".into()),
            ..Track::default()
        };
        let now = Now::from(Source::Soloist, &t);
        let json = serde_json::to_string(&now).unwrap();
        assert!(!json.contains("scdn"), "{json}");
        assert!(json.contains("/api/cover/"), "{json}");
        assert_eq!(
            now.cover.unwrap(),
            format!("/api/cover/{}", cover_id("https://i.scdn.co/image/large"))
        );
    }

    #[tokio::test]
    async fn only_known_covers_are_served() {
        for bad in [
            "http://example.org/x.jpg",
            "/etc/passwd",
            "/tmp/shairport-sync/.cache/coverart/../../../etc/passwd",
            "/tmp/shairport-sync/.cache/coverart/.hidden",
            "file:///etc/passwd",
        ] {
            assert!(load_cover(bad).await.is_err(), "{bad}");
        }
    }

    #[test]
    fn content_types() {
        assert_eq!(content_type(b"\x89PNG\r\n"), "image/png");
        assert_eq!(content_type(b"\xff\xd8\xff"), "image/jpeg");
        assert_eq!(content_type(b"RIFF\0\0\0\0WEBPVP8"), "image/webp");
    }
}
