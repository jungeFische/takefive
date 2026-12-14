//! Configuration of the takefive core, read from a TOML file.
//!
//! Every field has a default, so an empty file (or none at the default path)
//! gives a working setup. Unknown keys are errors, so typos do not go
//! unnoticed.

use std::fmt;
use std::path::Path;

use serde::Deserialize;

/// Where the core looks for its configuration unless told otherwise.
pub const DEFAULT_PATH: &str = "/etc/takefive/takefive.toml";

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    pub audio: Audio,
    pub http: Http,
    pub display: Display,
    pub sources: Sources,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Display {
    /// Name under /sys/class/backlight; "auto" takes the first. Without
    /// one (no display) nothing sleeps.
    pub backlight: String,
    /// Seconds without playback before the display goes dark; 0: never.
    pub sleep_after: u64,
}

impl Default for Display {
    fn default() -> Self {
        Display {
            backlight: "auto".into(),
            sleep_after: 300,
        }
    }
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Audio {
    /// PipeWire node name of the DAC sink. "auto" takes the first USB sink.
    pub dac: String,
    /// The silent sink every new stream starts in; only the core moves the
    /// stream of the active source to the DAC.
    pub park: String,
}

impl Default for Audio {
    fn default() -> Self {
        Audio {
            dac: "auto".into(),
            park: "takefive-park".into(),
        }
    }
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Http {
    /// Address of the local interface (state, events, the web UI).
    pub listen: String,
    /// Further names the device may be called by, besides its host name and
    /// `.local` names: names in the home network's own DNS.
    pub hosts: Vec<String>,
    /// Certificate chain and key (PEM) for HTTPS. Empty: HTTP only.
    pub tls_cert: String,
    pub tls_key: String,
    /// Address for HTTPS, used once `tls_cert` is set.
    pub listen_tls: String,
}

impl Default for Http {
    fn default() -> Self {
        Http {
            listen: "[::]:80".into(),
            hosts: Vec::new(),
            tls_cert: String::new(),
            tls_key: String::new(),
            listen_tls: "[::]:443".into(),
        }
    }
}

impl Http {
    /// Where phones find the web UI: the first of `hosts`, else
    /// `<hostname>.local`; HTTPS if `secure` says a certificate covers the
    /// name. The kiosk shows it as a QR code.
    pub fn ui_url(&self, hostname: &str, secure: impl Fn(&str) -> bool) -> String {
        let host = (self.hosts.first())
            .map(|h| h.trim_end_matches('.').to_string())
            .unwrap_or_else(|| format!("{hostname}.local"));
        let scheme = if secure(&host) { "https" } else { "http" };
        format!("{scheme}://{host}/")
    }
}

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Sources {
    pub pibuz: Pibuz,
    pub soloist: Soloist,
    pub airplay: Airplay,
    pub webradio: Webradio,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Pibuz {
    pub enabled: bool,
    /// Base URL of pibuz's control API.
    pub api: String,
}

impl Default for Pibuz {
    fn default() -> Self {
        Pibuz {
            enabled: true,
            api: "http://127.0.0.1:8182".into(),
        }
    }
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Soloist {
    pub enabled: bool,
    /// Soloist's WebSocket API.
    pub ws: String,
}

impl Default for Soloist {
    fn default() -> Self {
        Soloist {
            enabled: true,
            ws: "ws://127.0.0.1:9876".into(),
        }
    }
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Airplay {
    pub enabled: bool,
}

impl Default for Airplay {
    fn default() -> Self {
        Airplay { enabled: true }
    }
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Webradio {
    pub enabled: bool,
    /// mpv's command socket. Empty: `mpv.sock` in `$XDG_RUNTIME_DIR`, where
    /// the mpv user service puts it.
    pub socket: String,
    /// The station list.
    pub stations: String,
}

impl Default for Webradio {
    fn default() -> Self {
        Webradio {
            enabled: true,
            socket: String::new(),
            stations: "/etc/takefive/stations.toml".into(),
        }
    }
}

impl Webradio {
    /// The socket path, with the default filled in.
    pub fn socket_path(&self) -> String {
        if !self.socket.is_empty() {
            return self.socket.clone();
        }
        let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| {
            use std::os::unix::fs::MetadataExt;
            let uid = std::fs::metadata("/proc/self").map_or(0, |m| m.uid());
            format!("/run/user/{uid}")
        });
        format!("{dir}/mpv.sock")
    }
}

/// The host name. It is also the name the apps show: shairport-sync, Soloist
/// and pibuz all take it, so renaming the host renames the device.
pub fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|h| h.trim().to_string())
        .ok()
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "takefive".into())
}

#[derive(Debug)]
pub enum Error {
    Read(String, std::io::Error),
    Parse(String, toml::de::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Read(path, e) => write!(f, "cannot read {path}: {e}"),
            Error::Parse(path, e) => write!(f, "invalid configuration in {path}: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Reads the configuration. A missing file at the default path means
/// defaults; a missing file that was asked for explicitly is an error.
pub fn load(path: Option<&Path>) -> Result<(Config, String), Error> {
    let (path, explicit) = match path {
        Some(p) => (p, true),
        None => (Path::new(DEFAULT_PATH), false),
    };
    let shown = path.display().to_string();
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text)
            .map(|c| (c, shown.clone()))
            .map_err(|e| Error::Parse(shown, e)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !explicit => {
            Ok((Config::default(), format!("defaults ({shown} not found)")))
        }
        Err(e) => Err(Error::Read(shown, e)),
    }
}

pub fn parse(text: &str) -> Result<Config, toml::de::Error> {
    toml::from_str(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_gives_defaults() {
        let c = parse("").unwrap();
        assert_eq!(c, Config::default());
        assert_eq!(c.audio.dac, "auto");
        assert_eq!(c.audio.park, "takefive-park");
        assert!(c.sources.pibuz.enabled && c.sources.soloist.enabled && c.sources.airplay.enabled);
        assert!(c.sources.webradio.enabled);
        assert_eq!(
            (c.display.backlight.as_str(), c.display.sleep_after),
            ("auto", 300)
        );
        assert_eq!(c.sources.webradio.stations, "/etc/takefive/stations.toml");
    }

    #[test]
    fn shipped_example_parses() {
        let text = include_str!("../setup/etc/takefive/takefive.toml");
        parse(text).unwrap();
    }

    #[test]
    fn partial_tables_keep_other_defaults() {
        let c = parse("[sources.airplay]\nenabled = false\n").unwrap();
        assert!(!c.sources.airplay.enabled);
        assert_eq!(c.sources.pibuz, Pibuz::default());
    }

    #[test]
    fn ui_url_from_hosts_or_hostname() {
        let c = parse("[http]\nhosts = [\"t1000.example.org\", \"other.example.org\"]\n").unwrap();
        assert_eq!(
            c.http.ui_url("t1000", |_| false),
            "http://t1000.example.org/"
        );
        assert_eq!(
            c.http.ui_url("t1000", |h| h == "t1000.example.org"),
            "https://t1000.example.org/"
        );
        assert_eq!(
            Http::default().ui_url("t1000", |_| false),
            "http://t1000.local/"
        );
        assert!(Http::default().tls_cert.is_empty());
        assert_eq!(Http::default().listen_tls, "[::]:443");
    }

    #[test]
    fn the_socket_can_be_set() {
        let c = parse("[sources.webradio]\nsocket = \"/tmp/mpv.sock\"\n").unwrap();
        assert_eq!(c.sources.webradio.socket_path(), "/tmp/mpv.sock");
        assert!(Webradio::default().socket_path().ends_with("/mpv.sock"));
    }

    #[test]
    fn unknown_keys_are_rejected() {
        assert!(parse("devce_name = \"x\"\n").is_err());
        assert!(parse("[audio]\ndca = \"x\"\n").is_err());
    }

    #[test]
    fn missing_explicit_file_is_an_error() {
        assert!(load(Some(Path::new("/nonexistent/takefive.toml"))).is_err());
    }
}
