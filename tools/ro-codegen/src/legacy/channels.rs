//! The prototype's channel map of the Dorion login capture (`udp-channel-map.json`): which actor
//! channel was opened with which class in which frame, and the objects its open bunches exported.
//!
//! Only frame numbers, channel indices, class names, export paths of classes and archetypes and
//! their checksums are read. NetGUIDs, actor names and values are not.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::LegacyError;

/// The name the map is cited with.
pub(crate) const CHANNEL_MAP: &str = "udp-channel-map.json";

#[derive(Deserialize)]
struct Raw {
    pcap: String,
    channels: Vec<RawChannel>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawChannel {
    ch_idx: u32,
    lifetimes: Vec<RawLifetime>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLifetime {
    open_frame: u64,
    class_name: String,
    #[serde(default)]
    exports: Vec<RawExport>,
}

#[derive(Deserialize)]
struct RawExport {
    path: String,
    checksum: u64,
}

/// One opened actor channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelOpen {
    /// Channel index.
    pub channel: u32,
    /// Frame of the open.
    pub frame: u64,
    /// Class of the actor.
    pub class: String,
}

/// What the converters need from the channel map.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelMap {
    /// The capture file.
    pub pcap: String,
    /// Every open, in map order.
    pub opens: Vec<ChannelOpen>,
    /// Network checksums of exported archetypes (`<package>.Default__<Class>`) by class name.
    pub archetype_checksums: BTreeMap<String, BTreeSet<u32>>,
}

impl ChannelMap {
    /// Parses the map.
    pub fn parse(text: &str) -> Result<Self, LegacyError> {
        let raw: Raw = serde_json::from_str(text).map_err(|e| LegacyError::Source {
            file: CHANNEL_MAP.into(),
            line: e.line(),
            message: e.to_string(),
        })?;
        let mut map = Self {
            pcap: raw.pcap,
            ..Self::default()
        };
        for ch in raw.channels {
            for lt in ch.lifetimes {
                for e in &lt.exports {
                    let Some(object) = e.path.rsplit_once('.').map(|(_, o)| o) else {
                        continue;
                    };
                    let Some(class) = object.strip_prefix("Default__") else {
                        continue;
                    };
                    let checksum = u32::try_from(e.checksum).map_err(|_| LegacyError::Source {
                        file: CHANNEL_MAP.into(),
                        line: 0,
                        message: format!("checksum of the archetype of {class} is not 32 bits"),
                    })?;
                    map.archetype_checksums
                        .entry(class.to_owned())
                        .or_default()
                        .insert(checksum);
                }
                map.opens.push(ChannelOpen {
                    channel: ch.ch_idx,
                    frame: lt.open_frame,
                    class: lt.class_name,
                });
            }
        }
        Ok(map)
    }

    /// Whether the map is of the capture whose name starts with `capture`.
    pub(crate) fn is_capture(&self, capture: &str) -> bool {
        self.pcap.starts_with(capture)
    }

    /// The classes of the channels opened up to and including `boundary`.
    pub(crate) fn classes_until(&self, boundary: u64) -> BTreeSet<&str> {
        self.opens
            .iter()
            .filter(|o| o.frame <= boundary)
            .map(|o| o.class.as_str())
            .collect()
    }

    /// The class of the first actor opened on `channel`.
    pub(crate) fn class_of_channel(&self, channel: u32) -> Option<&str> {
        self.opens
            .iter()
            .filter(|o| o.channel == channel)
            .min_by_key(|o| o.frame)
            .map(|o| o.class.as_str())
    }
}
