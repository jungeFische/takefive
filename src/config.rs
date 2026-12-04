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
    /// Name shown in the apps. Empty means the host name.
    pub device_name: String,
    pub audio: Audio,
    pub http: Http,
    pub sources: Sources,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Audio {
    /// PipeWire node name of the DAC sink. "auto" takes the first USB sink.
    pub dac: String,
    /// The silent sink every new stream starts in (see README, "Eine aktive
    /// Quelle").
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
    /// Address of the local interface (state, events, later the web UI).
    pub listen: String,
}

impl Default for Http {
    fn default() -> Self {
        Http {
            listen: "[::]:80".into(),
        }
    }
}

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Sources {
    pub pibuz: Pibuz,
    pub soloist: Soloist,
    pub airplay: Airplay,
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

impl Config {
    /// The name shown in the apps: the configured one or the host name.
    pub fn device_name(&self) -> String {
        if !self.device_name.is_empty() {
            return self.device_name.clone();
        }
        std::fs::read_to_string("/proc/sys/kernel/hostname")
            .map(|h| h.trim().to_string())
            .ok()
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| "takefive".into())
    }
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
    fn unknown_keys_are_rejected() {
        assert!(parse("devce_name = \"x\"\n").is_err());
        assert!(parse("[audio]\ndca = \"x\"\n").is_err());
    }

    #[test]
    fn configured_name_wins() {
        let c = parse("device_name = \"Wohnzimmer\"\n").unwrap();
        assert_eq!(c.device_name(), "Wohnzimmer");
    }

    #[test]
    fn missing_explicit_file_is_an_error() {
        assert!(load(Some(Path::new("/nonexistent/takefive.toml"))).is_err());
    }
}
