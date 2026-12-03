//! A copy of the PipeWire graph, kept up to date from the JSON batches that
//! `pw-dump --monitor` prints, and the questions the core asks about it.
//! Pure: no I/O.
//!
//! Every batch is a JSON array of objects. A changed object comes complete
//! with its `info`; a removed one as `{"id": N, "info": null}`. Metadata
//! objects carry their entries in `metadata` instead of `info`.

use std::collections::HashMap;

use serde_json::Value;

#[derive(Debug, Default)]
pub struct Graph {
    objects: HashMap<u64, Value>,
}

/// An audio output stream of some program.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamNode {
    pub id: u32,
    /// `application.process.binary` of the client that owns the node.
    pub binary: Option<String>,
    pub name: String,
    /// Rate of the negotiated format, once there is one.
    pub rate: Option<u32>,
    pub running: bool,
    pub volumes: Volumes,
}

/// What PipeWire would change about the samples of a node.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Volumes {
    pub volume: Option<f64>,
    pub channel: Vec<f64>,
    pub soft: Vec<f64>,
    pub mute: bool,
}

impl Volumes {
    /// True when the node passes samples unchanged: every volume exactly 1.0
    /// and not muted.
    pub fn unity(&self) -> bool {
        !self.mute
            && self.volume.is_none_or(|v| v == 1.0)
            && self.channel.iter().chain(&self.soft).all(|&v| v == 1.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sink {
    pub id: u32,
    pub name: String,
    pub volumes: Volumes,
}

impl Graph {
    pub fn clear(&mut self) {
        self.objects.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// Applies one batch from `pw-dump --monitor`.
    pub fn apply(&mut self, batch: &[Value]) {
        for obj in batch {
            let Some(id) = obj.get("id").and_then(Value::as_u64) else {
                continue;
            };
            if obj.get("info").is_some_and(Value::is_null) {
                self.objects.remove(&id);
                continue;
            }
            match self.objects.get_mut(&id) {
                // Keep parts an update leaves out (e.g. params of a node
                // whose state changed).
                Some(old) => merge(old, obj),
                None => {
                    self.objects.insert(id, obj.clone());
                }
            }
        }
    }

    fn of_type<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = (u32, &'a Value)> + 'a {
        self.objects.iter().filter_map(move |(&id, o)| {
            (o.get("type").and_then(Value::as_str) == Some(kind)).then_some((id as u32, o))
        })
    }

    fn props(obj: &Value) -> Option<&serde_json::Map<String, Value>> {
        obj.get("info")?.get("props")?.as_object()
    }

    fn media_class(obj: &Value) -> Option<&str> {
        Self::props(obj)?.get("media.class")?.as_str()
    }

    /// Audio output streams with the program they belong to.
    pub fn streams(&self) -> Vec<StreamNode> {
        let binaries: HashMap<u64, String> = self
            .of_type("PipeWire:Interface:Client")
            .filter_map(|(id, o)| {
                let bin = Self::props(o)?
                    .get("application.process.binary")?
                    .as_str()?;
                Some((id as u64, bin.to_string()))
            })
            .collect();
        let mut out: Vec<StreamNode> = self
            .of_type("PipeWire:Interface:Node")
            .filter(|(_, o)| Self::media_class(o) == Some("Stream/Output/Audio"))
            .map(|(id, o)| {
                let props = Self::props(o);
                let info = &o["info"];
                StreamNode {
                    id,
                    binary: props
                        .and_then(|p| p.get("client.id"))
                        .and_then(Value::as_u64)
                        .and_then(|c| binaries.get(&c).cloned()),
                    name: props
                        .and_then(|p| p.get("node.name"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    rate: info["params"]["Format"][0]["rate"]
                        .as_u64()
                        .map(|r| r as u32),
                    running: info["state"].as_str() == Some("running"),
                    volumes: volumes(info),
                }
            })
            .collect();
        out.sort_by_key(|s| s.id);
        out
    }

    /// Audio sinks: the DAC, the park sink and whatever else there is.
    pub fn sinks(&self) -> Vec<Sink> {
        let mut out: Vec<Sink> = self
            .of_type("PipeWire:Interface:Node")
            .filter(|(_, o)| Self::media_class(o) == Some("Audio/Sink"))
            .map(|(id, o)| Sink {
                id,
                name: Self::props(o)
                    .and_then(|p| p.get("node.name"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                volumes: volumes(&o["info"]),
            })
            .collect();
        out.sort_by_key(|s| s.id);
        out
    }

    /// The DAC sink: the configured node name, or with "auto" the first USB
    /// sink, else the first ALSA sink.
    pub fn dac(&self, configured: &str) -> Option<Sink> {
        let sinks = self.sinks();
        if configured != "auto" {
            return sinks.into_iter().find(|s| s.name == configured);
        }
        let alsa = |s: &&Sink| s.name.starts_with("alsa_output.");
        sinks
            .iter()
            .filter(alsa)
            .find(|s| s.name.contains(".usb-"))
            .or_else(|| sinks.iter().find(alsa))
            .cloned()
    }

    /// Entries of a metadata object: (subject, key, value as string).
    fn metadata(&self, name: &str) -> Vec<(u64, String, String)> {
        self.of_type("PipeWire:Interface:Metadata")
            .filter(|(_, o)| o["props"]["metadata.name"].as_str() == Some(name))
            .flat_map(|(_, o)| o["metadata"].as_array().cloned().unwrap_or_default())
            .filter_map(|e| {
                let value = match &e["value"] {
                    Value::String(s) => s.clone(),
                    Value::Null => return None,
                    other => other.to_string(),
                };
                Some((
                    e["subject"].as_u64()?,
                    e["key"].as_str()?.to_string(),
                    value,
                ))
            })
            .collect()
    }

    /// `target.object` of a node in the default metadata, if set.
    pub fn target(&self, node: u32) -> Option<String> {
        self.metadata("default")
            .into_iter()
            .find(|(subject, key, _)| *subject == node as u64 && key == "target.object")
            .map(|(_, _, value)| value)
    }

    /// `clock.force-rate` in the settings metadata (0: not forced).
    pub fn force_rate(&self) -> u32 {
        self.metadata("settings")
            .into_iter()
            .find(|(subject, key, _)| *subject == 0 && key == "clock.force-rate")
            .and_then(|(_, _, v)| v.parse().ok())
            .unwrap_or(0)
    }

    /// Nodes with an active link into the given node.
    pub fn linked_into(&self, node: u32) -> Vec<u32> {
        let mut out: Vec<u32> = self
            .of_type("PipeWire:Interface:Link")
            .filter(|(_, o)| {
                o["info"]["input-node-id"].as_u64() == Some(node as u64)
                    && o["info"]["state"].as_str() == Some("active")
            })
            .filter_map(|(_, o)| o["info"]["output-node-id"].as_u64().map(|n| n as u32))
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

fn volumes(info: &Value) -> Volumes {
    let p = &info["params"]["Props"][0];
    let floats = |v: &Value| -> Vec<f64> {
        v.as_array()
            .map(|a| a.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default()
    };
    Volumes {
        volume: p["volume"].as_f64(),
        channel: floats(&p["channelVolumes"]),
        soft: floats(&p["softVolumes"]),
        mute: p["mute"].as_bool().unwrap_or(false),
    }
}

/// Merges an update into a stored object, one level into `info`.
fn merge(old: &mut Value, new: &Value) {
    let (Some(old), Some(new)) = (old.as_object_mut(), new.as_object()) else {
        return;
    };
    for (key, value) in new {
        match (key.as_str(), old.get_mut(key)) {
            ("info", Some(Value::Object(old_info))) if value.is_object() => {
                for (k, v) in value.as_object().unwrap() {
                    old_info.insert(k.clone(), v.clone());
                }
            }
            _ => {
                old.insert(key.clone(), value.clone());
            }
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use serde_json::json;

    pub fn client(id: u64, binary: &str) -> Value {
        json!({"id": id, "type": "PipeWire:Interface:Client",
               "info": {"props": {"application.process.binary": binary}}})
    }

    pub fn stream(id: u64, client: u64, name: &str, rate: Option<u32>, state: &str) -> Value {
        let format = match rate {
            Some(r) => json!([{"format": "F32LE", "rate": r, "channels": 2}]),
            None => json!([]),
        };
        json!({"id": id, "type": "PipeWire:Interface:Node",
               "info": {"state": state,
                        "props": {"media.class": "Stream/Output/Audio", "node.name": name,
                                  "client.id": client},
                        "params": {"Format": format,
                                   "Props": [{"volume": 1.0, "channelVolumes": [1.0, 1.0],
                                              "softVolumes": [1.0, 1.0], "mute": false}]}}})
    }

    pub fn sink(id: u64, name: &str) -> Value {
        json!({"id": id, "type": "PipeWire:Interface:Node",
               "info": {"state": "suspended",
                        "props": {"media.class": "Audio/Sink", "node.name": name},
                        "params": {"Props": [{"volume": 1.0, "channelVolumes": [1.0, 1.0],
                                              "softVolumes": [1.0, 1.0], "mute": false}]}}})
    }

    pub fn targets(entries: &[(u64, &str)]) -> Value {
        let md: Vec<Value> = entries
            .iter()
            .map(|(s, v)| json!({"subject": s, "key": "target.object", "type": "", "value": v}))
            .collect();
        json!({"id": 40, "type": "PipeWire:Interface:Metadata",
               "props": {"metadata.name": "default"}, "metadata": md})
    }

    fn graph(batch: Vec<Value>) -> Graph {
        let mut g = Graph::default();
        g.apply(&batch);
        g
    }

    #[test]
    fn streams_know_their_program_rate_and_state() {
        let g = graph(vec![
            client(43, "soloist"),
            stream(64, 43, "spotify", Some(44100), "running"),
            client(57, "shairport-sync"),
            stream(58, 57, "Shairport Sync", None, "idle"),
        ]);
        let s = g.streams();
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].binary.as_deref(), Some("soloist"));
        assert_eq!(s[1].rate, Some(44100));
        assert!(s[1].running && s[1].volumes.unity());
        assert_eq!(s[0].rate, None);
        assert!(!s[0].running);
    }

    #[test]
    fn removal_and_partial_updates() {
        let mut g = graph(vec![
            client(43, "soloist"),
            stream(64, 43, "spotify", Some(44100), "idle"),
        ]);
        // A state change without params keeps the known format.
        g.apply(&[json!({"id": 64, "type": "PipeWire:Interface:Node",
                         "info": {"state": "running"}})]);
        let s = g.streams();
        assert!(s[0].running);
        assert_eq!(s[0].rate, Some(44100));
        g.apply(&[json!({"id": 64, "info": null})]);
        assert!(g.streams().is_empty());
    }

    #[test]
    fn dac_prefers_usb_and_respects_configuration() {
        let g = graph(vec![
            sink(32, "takefive-park"),
            sink(50, "alsa_output.platform-fef00700.hdmi.hdmi-stereo"),
            sink(
                52,
                "alsa_output.usb-MISSION_MISSION_USB_Audio_2.0-00.pro-output-0",
            ),
        ]);
        assert_eq!(g.dac("auto").unwrap().id, 52);
        assert_eq!(
            g.dac("alsa_output.platform-fef00700.hdmi.hdmi-stereo")
                .unwrap()
                .id,
            50
        );
        assert!(g.dac("missing").is_none());
        let vm = graph(vec![
            sink(32, "takefive-park"),
            sink(52, "alsa_output.platform-snd_aloop.0.analog-stereo"),
        ]);
        assert_eq!(vm.dac("auto").unwrap().id, 52);
    }

    #[test]
    fn metadata_targets_and_force_rate() {
        let g = graph(vec![
            targets(&[(64, "takefive-park"), (70, "alsa_output.x")]),
            json!({"id": 33, "type": "PipeWire:Interface:Metadata",
                   "props": {"metadata.name": "settings"},
                   "metadata": [{"subject": 0, "key": "clock.force-rate", "type": "", "value": 96000}]}),
        ]);
        assert_eq!(g.target(70).as_deref(), Some("alsa_output.x"));
        assert_eq!(g.target(64).as_deref(), Some("takefive-park"));
        assert_eq!(g.target(1), None);
        assert_eq!(g.force_rate(), 96000);
    }

    #[test]
    fn links_into_a_node() {
        let g = graph(vec![
            json!({"id": 80, "type": "PipeWire:Interface:Link",
                   "info": {"output-node-id": 64, "input-node-id": 52, "state": "active"}}),
            json!({"id": 81, "type": "PipeWire:Interface:Link",
                   "info": {"output-node-id": 64, "input-node-id": 52, "state": "active"}}),
            json!({"id": 82, "type": "PipeWire:Interface:Link",
                   "info": {"output-node-id": 58, "input-node-id": 32, "state": "active"}}),
        ]);
        assert_eq!(g.linked_into(52), vec![64]);
    }

    #[test]
    fn volumes_off_unity() {
        let mut v = Volumes {
            volume: Some(1.0),
            channel: vec![1.0, 1.0],
            soft: vec![1.0, 1.0],
            mute: false,
        };
        assert!(v.unity());
        v.channel = vec![0.125, 0.125];
        assert!(!v.unity());
    }
}
