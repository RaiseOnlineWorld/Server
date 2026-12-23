//! What the prototype (C:/riseonlinepoc, read-only, K2) already decoded about its reference
//! session `zone-20261204-141121-multi`: which actor channels open with which class, which
//! bunches make up the PlayerController RPC sequence of `docs/pc-rpc-sequence.md` "Sequence",
//! and the NetGUID values inside RPC parameters and replicated properties that its engine-derived
//! walkers (`tests/pcap-golden/lib/rpc_walker.js`) found with the client's class tables.
//!
//! Files of the prototype's `data/` directory:
//! - `udp-channel-map.json` (`scripts/build_udp_channel_map.js`): every actor channel lifetime
//!   with class, role and NetGUID category; its `pcap` names the reference session.
//! - `pcap-rpc-sequence.jsonl` (`scripts/decode_pcap_rpc_sequence.js`): the evidence of the
//!   "Sequence" section, one row per RPC or property bunch of channels 3, 20 and 43.
//! - `pcap-actor-opens-walk.jsonl`: SerializeNewActor and the properties of every actor open,
//!   with the bit position of each value in the open's first content block payload. The
//!   identities among them (character names, character, title owner and clan ids) are
//!   replaced at exactly those positions.
//! - `replayout-cmd-tables.json`: property types, to know which replicated property of a
//!   `pcap-rpc-sequence.jsonl` tape is an object reference.

use super::guids::{BlockPlan, RpcPlan, TapePlan};
use crate::ConvertError;
use crate::guard::check_input_path;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

pub(crate) const CHANNEL_MAP: &str = "udp-channel-map.json";
pub(crate) const RPC_SEQUENCE: &str = "pcap-rpc-sequence.jsonl";
pub(crate) const OPENS_WALK: &str = "pcap-actor-opens-walk.jsonl";
pub(crate) const CMD_TABLES: &str = "replayout-cmd-tables.json";

/// Class of the game state actor; its channel open is one of the brief's fixture bunches.
const GAME_STATE_CLASS: &str = "SocialGameState_C";
/// Roles of the connection's own actors in `udp-channel-map.json` start with this.
const OWN_ACTOR_ROLE: &str = "local ";
/// NetGUID category of level actors (stably named, exported by path).
const STATIC_CATEGORY: &str = "static";
/// Property types (`replayout-cmd-tables.json`) whose value is a NetGUID on the wire.
const OBJECT_TYPES: [&str; 2] = ["ObjectProperty", "ClassProperty"];

/// One actor channel lifetime.
#[derive(Debug, Clone)]
pub(crate) struct Lifetime {
    pub(crate) channel: u32,
    pub(crate) open_frame: u64,
    pub(crate) class: String,
    /// One of the opens the fixture keeps.
    pub(crate) selected: bool,
}

/// One row of `pcap-rpc-sequence.jsonl`.
#[derive(Debug, Clone)]
pub(crate) struct RpcRow {
    pub(crate) c2s: bool,
    pub(crate) channel: u32,
    /// Frame of the first piece.
    pub(crate) first_frame: u64,
    /// Frame of the last piece.
    pub(crate) frame: u64,
    pub(crate) bunch_index: usize,
    pub(crate) ch_seq: Option<u32>,
    /// The content blocks the walker decoded, in order.
    pub(crate) blocks: Vec<BlockPlan>,
}

/// Which identity a property holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Identity {
    Name,
    Id,
}

/// A decoded property value the conversion uses.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum WalkValue {
    /// An object reference.
    Guid(u64),
    /// A character name (`FString`).
    Name(String),
    /// A character, title owner or clan id (`int32`).
    Id(i64),
}

/// One decoded property and where its value starts in the payload.
#[derive(Debug, Clone)]
pub(crate) struct WalkField {
    /// Bit position in `OpenWalk::payload` (for a name: its `FString` length field).
    pub(crate) value_bit_start: usize,
    pub(crate) value: WalkValue,
}

/// One open of `pcap-actor-opens-walk.jsonl`.
#[derive(Debug, Clone)]
pub(crate) struct OpenWalk {
    pub(crate) channel: u32,
    pub(crate) frame: u64,
    pub(crate) actor: u64,
    pub(crate) archetype: Option<u64>,
    pub(crate) level: Option<u64>,
    /// The actor's first content block payload as the walker cut it (`payloadHex`).
    pub(crate) payload: Vec<u8>,
    pub(crate) payload_bits: usize,
    pub(crate) fields: Vec<WalkField>,
}

/// Everything read from the prototype's data directory.
#[derive(Debug, Clone)]
pub(crate) struct Prototype {
    /// Capture file name of the reference session.
    pub(crate) reference: String,
    pub(crate) lifetimes: Vec<Lifetime>,
    pub(crate) rpc_rows: Vec<RpcRow>,
    pub(crate) opens: Vec<OpenWalk>,
    /// Machine identity texts the walker decoded from RPC parameters.
    pub(crate) machine_ids: Vec<String>,
}

fn bad(file: &'static str, line: usize, reason: &'static str) -> ConvertError {
    ConvertError::BadRecord { file, line, reason }
}

fn read_text(dir: &Path, name: &'static str) -> Result<String, ConvertError> {
    let path = check_input_path(&dir.join(name))?;
    let bytes = std::fs::read(path).map_err(|source| ConvertError::Io { what: name, source })?;
    String::from_utf8(bytes).map_err(|_| bad(name, 0, "not valid UTF-8"))
}

fn json_lines(text: &str, file: &'static str) -> Result<Vec<(usize, Value)>, ConvertError> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let n = i.saturating_add(1);
        out.push((
            n,
            serde_json::from_str(line).map_err(|_| bad(file, n, "not valid JSON"))?,
        ));
    }
    Ok(out)
}

fn u64_of(v: &Value, key: &str, file: &'static str, line: usize) -> Result<u64, ConvertError> {
    v.get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| bad(file, line, "missing number field"))
}

fn u32_of(v: &Value, key: &str, file: &'static str, line: usize) -> Result<u32, ConvertError> {
    u32::try_from(u64_of(v, key, file, line)?).map_err(|_| bad(file, line, "number too large"))
}

fn object_handles(text: &str) -> Result<BTreeSet<(String, u64)>, ConvertError> {
    let v: Value = serde_json::from_str(text).map_err(|_| bad(CMD_TABLES, 0, "not valid JSON"))?;
    let classes = v
        .get("classes")
        .and_then(Value::as_object)
        .ok_or_else(|| bad(CMD_TABLES, 0, "no classes"))?;
    let mut out = BTreeSet::new();
    for (class, table) in classes {
        for parent in table
            .get("parents")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let kind = parent
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let base = kind.split('<').next().unwrap_or_default();
            let first = parent.get("firstHandle").and_then(Value::as_u64);
            if OBJECT_TYPES.contains(&base)
                && let Some(handle) = first
                && first == parent.get("lastHandle").and_then(Value::as_u64)
            {
                out.insert((class.clone(), handle));
            }
        }
    }
    Ok(out)
}

fn lifetimes(map: &Value) -> Result<Vec<Lifetime>, ConvertError> {
    let mut out = Vec::new();
    let channels = map
        .get("channels")
        .and_then(Value::as_array)
        .ok_or_else(|| bad(CHANNEL_MAP, 0, "no channels"))?;
    for ch in channels {
        let channel = u32_of(ch, "chIdx", CHANNEL_MAP, 0)?;
        for lt in ch
            .get("lifetimes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let text = |k: &str| lt.get(k).and_then(Value::as_str).unwrap_or_default();
            let class = text("className").to_owned();
            if class.is_empty() {
                return Err(bad(CHANNEL_MAP, 0, "lifetime without class"));
            }
            let selected = text("role").starts_with(OWN_ACTOR_ROLE)
                || class == GAME_STATE_CLASS
                || text("netGuidCategory").starts_with(STATIC_CATEGORY);
            out.push(Lifetime {
                channel,
                open_frame: u64_of(lt, "openFrame", CHANNEL_MAP, 0)?,
                class,
                selected,
            });
        }
    }
    Ok(out)
}

/// First top-level parameter value that is an object reference (`{"netGuid": ...}`).
fn first_param_guid(params: &Value) -> Option<u64> {
    params
        .as_object()?
        .values()
        .find_map(|v| v.get("netGuid").and_then(Value::as_u64))
}

/// Text parameters that identify the client machine (`Server_SetMyMacAddressAndHardwareID`).
const MACHINE_ID_PARAMS: [&str; 2] = ["MacAddrStr", "HardwareIDStr"];

fn block_plan(
    block: &Value,
    objects: &BTreeSet<(String, u64)>,
    machine_ids: &mut Vec<String>,
) -> Option<BlockPlan> {
    let flag = |k: &str| block.get(k).and_then(Value::as_u64) == Some(1);
    let class = block
        .get("className")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mut plan = BlockPlan {
        has_rep_layout: flag("bHasRepLayout"),
        is_actor: flag("bIsActor"),
        num_payload_bits: usize::try_from(block.get("numPayloadBits")?.as_u64()?).ok()?,
        ..BlockPlan::default()
    };
    let tape = block
        .get("tape")
        .and_then(|t| t.get("fields"))
        .and_then(Value::as_array);
    for field in tape.into_iter().flatten() {
        let handle = field.get("handle")?.as_u64()?;
        let value = field.get("value").and_then(Value::as_str);
        plan.tape.push(TapePlan {
            handle: u32::try_from(handle).ok()?,
            bits: usize::try_from(field.get("bits")?.as_u64()?).ok()?,
            guid: if objects.contains(&(class.to_owned(), handle)) {
                Some(value?.parse::<u64>().ok()?)
            } else {
                None
            },
        });
    }
    for field in block
        .get("fields")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let params = field.get("params").cloned().unwrap_or(Value::Null);
        for key in MACHINE_ID_PARAMS {
            if let Some(text) = params.get(key).and_then(Value::as_str) {
                machine_ids.push(text.to_owned());
            }
        }
        plan.rpcs.push(RpcPlan {
            header_bits: usize::try_from(field.get("headerBits")?.as_u64()?).ok()?,
            num_bits: usize::try_from(field.get("numBits")?.as_u64()?).ok()?,
            first_param_guid: first_param_guid(&params),
        });
    }
    Some(plan)
}

fn rpc_rows(
    text: &str,
    objects: &BTreeSet<(String, u64)>,
    machine_ids: &mut Vec<String>,
) -> Result<Vec<RpcRow>, ConvertError> {
    const F: &str = RPC_SEQUENCE;
    let mut out = Vec::new();
    for (line, v) in json_lines(text, F)? {
        let frames: Vec<u64> = v
            .get("frames")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_u64).collect())
            .unwrap_or_default();
        let first_frame = *frames.first().ok_or_else(|| bad(F, line, "no frames"))?;
        let reliable = u64_of(&v, "reliable", F, line)? == 1;
        let mut blocks = Vec::new();
        for block in v
            .get("blocks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            blocks.push(
                block_plan(block, objects, machine_ids)
                    .ok_or_else(|| bad(F, line, "content block without its sizes"))?,
            );
        }
        out.push(RpcRow {
            c2s: v.get("dir").and_then(Value::as_str) == Some("c2s"),
            channel: u32_of(&v, "ch", F, line)?,
            first_frame,
            frame: u64_of(&v, "frame", F, line)?,
            bunch_index: usize::try_from(u64_of(&v, "bunchIndex", F, line)?)
                .map_err(|_| bad(F, line, "bunch index"))?,
            ch_seq: if reliable {
                Some(u32_of(&v, "chSeq", F, line)?)
            } else {
                None
            },
            blocks,
        });
    }
    Ok(out)
}

/// Last segment of a property path such as `KingTitleOwnerInfo.ProteanTitleData.TitleKing`.
fn last_segment(cmd: &str) -> &str {
    cmd.rsplit('.').next().unwrap_or(cmd)
}

/// Properties that name a character (text).
const NAME_PROPERTIES: [&str; 2] = ["PlayerName", "PlayerNamePrivate"];
/// Properties that are the id of a player: the character id (`MMOPlayerState_C.PlayerID`), the
/// online subsystem id (`UniqueID`), the character id of a nation king
/// (`KingSystemInfo.*.CharacterId`).
const ID_PROPERTIES: [&str; 3] = ["PlayerID", "UniqueID", "CharacterId"];
/// Properties whose name starts with this hold the character id of a title owner.
const TITLE_PREFIX: &str = "Title";
/// Properties whose name contains this hold a clan or clan alliance id.
const CLAN_MARK: &str = "OwnerClan";
/// Properties whose name starts with this and ends with [`ID_SUFFIX`] hold the player, party or
/// clan id of whoever spawned an actor (`SpawnerPlayerID`, `SpawnerPartyID`, `SpawnerClanID`).
const SPAWNER_PREFIX: &str = "Spawner";
/// See [`SPAWNER_PREFIX`].
const ID_SUFFIX: &str = "ID";

/// Parts of a property path (lower case) that mark a position that may hold an identity: a name,
/// an owner, a clan, a party, a player, a character, a user or account, a unique id, or any name
/// ending in `id`. Such a property must be a known identity or a reviewed non-identity
/// ([`NOT_IDENTITIES`]); anything else stops the conversion (fail closed, G-Q-32).
const IDENTITY_MARKS: [&str; 9] = [
    "name",
    "owner",
    "clan",
    "party",
    "player",
    "character",
    "user",
    "account",
    "unique",
];

/// Properties that carry an identity mark but hold no identity, reviewed one by one.
const NOT_IDENTITIES: [&str; 5] = [
    // The server channel the zone runs on (`CurrentChannelSpesificRules`).
    "ChannelId",
    // The NPC table id (`m_sSid`) of a spawned NPC: game data.
    "SpawnSSid",
    // The race of a player character.
    "PlayerRace",
    // Whether the character movement of a simulated proxy runs.
    "bProxyIsCharacterMovementActive",
    // The idle state of the target selection (`SlectTargetIdle`, the client's spelling).
    "SlectTargetIdle",
];

/// What a decoded property holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    /// An identity the sanitizer replaces.
    Identity(Identity),
    /// No identity.
    Plain,
    /// A position that may hold an identity the sanitizer does not know.
    Unrecognised,
}

/// Whether a property path carries an identity mark.
fn is_identity_bearing(cmd: &str) -> bool {
    let lower = cmd.to_ascii_lowercase();
    IDENTITY_MARKS.iter().any(|m| lower.contains(m)) || last_segment(&lower).ends_with("id")
}

/// The kind of identity a decoded property holds, if any.
fn classify(cmd: &str) -> Class {
    let name = last_segment(cmd);
    if NAME_PROPERTIES.contains(&name) {
        Class::Identity(Identity::Name)
    } else if ID_PROPERTIES.contains(&name)
        || name.starts_with(TITLE_PREFIX)
        || name.contains(CLAN_MARK)
        || (name.starts_with(SPAWNER_PREFIX) && name.ends_with(ID_SUFFIX))
    {
        Class::Identity(Identity::Id)
    } else if is_identity_bearing(cmd) && !NOT_IDENTITIES.contains(&name) {
        Class::Unrecognised
    } else {
        Class::Plain
    }
}

fn opens(text: &str, reference: &str) -> Result<Vec<OpenWalk>, ConvertError> {
    const F: &str = OPENS_WALK;
    let mut out = Vec::new();
    for (line, v) in json_lines(text, F)? {
        if v.get("pcap").and_then(Value::as_str) != Some(reference) {
            continue;
        }
        let Some(sna) = v.get("sna").filter(|s| !s.is_null()) else {
            continue;
        };
        let payload = v
            .get("payloadHex")
            .and_then(Value::as_str)
            .and_then(|h| hex::decode(h).ok())
            .ok_or_else(|| bad(F, line, "no payload"))?;
        let payload_bits = usize::try_from(u64_of(&v, "numPayloadBits", F, line)?)
            .map_err(|_| bad(F, line, "payload size"))?;
        if payload_bits > payload.len().saturating_mul(8) {
            return Err(bad(F, line, "payload shorter than its bit count"));
        }
        let mut fields = Vec::new();
        for field in v
            .get("fields")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let cmd = field.get("cmd").and_then(Value::as_str).unwrap_or_default();
            let kind = field
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let value_bit_start = field
                .get("valueBitStart")
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok());
            let value = field.get("value");
            // Object references are normalized as NetGUIDs, whatever their name.
            let class = if kind == "netguid" {
                Class::Plain
            } else {
                classify(cmd)
            };
            let what = match (kind, class) {
                ("netguid", _) => value.and_then(Value::as_u64).map(WalkValue::Guid),
                ("fstring", Class::Identity(Identity::Name)) => Some(WalkValue::Name(
                    value
                        .and_then(Value::as_str)
                        .ok_or_else(|| bad(F, line, "identity property without its value"))?
                        .to_owned(),
                )),
                ("int32", Class::Identity(Identity::Id)) => {
                    Some(WalkValue::Id(value.and_then(Value::as_i64).ok_or_else(
                        || bad(F, line, "identity property without its value"),
                    )?))
                }
                (_, Class::Identity(_)) => {
                    return Err(bad(F, line, "identity property of an unexpected kind"));
                }
                (_, Class::Unrecognised) => {
                    return Err(bad(
                        F,
                        line,
                        "a property that may hold an identity is not known to the sanitizer",
                    ));
                }
                (_, Class::Plain) => None,
            };
            if let Some(value) = what {
                fields.push(WalkField {
                    value_bit_start: value_bit_start
                        .ok_or_else(|| bad(F, line, "field without valueBitStart"))?,
                    value,
                });
            }
        }
        out.push(OpenWalk {
            channel: u32_of(&v, "chIdx", F, line)?,
            frame: u64_of(&v, "frame", F, line)?,
            actor: u64_of(sna, "actorGuid", F, line)?,
            archetype: sna.get("archetypeGuid").and_then(Value::as_u64),
            level: sna.get("levelGuid").and_then(Value::as_u64),
            payload,
            payload_bits,
            fields,
        });
    }
    Ok(out)
}

/// Reads the four files from the prototype's `data/` directory.
///
/// # Errors
/// A guarded path, an unreadable file or a record without the fields named above.
pub(crate) fn load(dir: &Path) -> Result<Prototype, ConvertError> {
    let map: Value = serde_json::from_str(&read_text(dir, CHANNEL_MAP)?)
        .map_err(|_| bad(CHANNEL_MAP, 0, "not valid JSON"))?;
    let reference = map
        .get("pcap")
        .and_then(Value::as_str)
        .ok_or_else(|| bad(CHANNEL_MAP, 0, "no reference capture"))?
        .to_owned();
    let objects = object_handles(&read_text(dir, CMD_TABLES)?)?;
    let mut machine_ids = Vec::new();
    Ok(Prototype {
        lifetimes: lifetimes(&map)?,
        rpc_rows: rpc_rows(&read_text(dir, RPC_SEQUENCE)?, &objects, &mut machine_ids)?,
        opens: opens(&read_text(dir, OPENS_WALK)?, &reference)?,
        reference,
        machine_ids,
    })
}

impl Prototype {
    /// Class of actor channel `channel` at `frame`: the lifetime opened last at or before it.
    pub(crate) fn class_at(&self, channel: u32, frame: u64) -> Option<&Lifetime> {
        self.lifetimes
            .iter()
            .filter(|l| l.channel == channel && l.open_frame <= frame)
            .max_by_key(|l| l.open_frame)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]

    use super::*;

    const REFERENCE: &str = "reference.pcap";

    /// One open of the reference capture whose walk decoded the given (cmd, kind, value) fields.
    /// The values are synthetic.
    fn walk_line(fields: &[(&str, &str, Value)]) -> String {
        let fields: Vec<Value> = fields
            .iter()
            .map(|(cmd, kind, value)| {
                serde_json::json!({ "cmd": cmd, "kind": kind, "value": value, "valueBitStart": 0 })
            })
            .collect();
        serde_json::json!({
            "pcap": REFERENCE,
            "sna": { "actorGuid": 7 },
            "payloadHex": "00000000",
            "numPayloadBits": 32,
            "chIdx": 3,
            "frame": 10,
            "fields": fields,
        })
        .to_string()
    }

    fn walked(fields: &[(&str, &str, Value)]) -> Result<Vec<WalkValue>, ConvertError> {
        let opens = opens(&walk_line(fields), REFERENCE)?;
        let [open] = opens.as_slice() else {
            panic!("one open expected");
        };
        Ok(open.fields.iter().map(|f| f.value.clone()).collect())
    }

    fn id(n: i64) -> Value {
        Value::from(n)
    }

    #[test]
    fn every_known_identity_property_is_walked_for_replacement() {
        let cases: [(&str, &str, Value, WalkValue); 9] = [
            (
                "PlayerName",
                "fstring",
                Value::from("name"),
                WalkValue::Name("name".into()),
            ),
            (
                "PlayerNamePrivate",
                "fstring",
                Value::from("name"),
                WalkValue::Name("name".into()),
            ),
            ("PlayerID", "int32", id(11), WalkValue::Id(11)),
            (
                "KingTitleOwnerInfo.ProteanTitleData.TitleKing",
                "int32",
                id(12),
                WalkValue::Id(12),
            ),
            ("CDWOptions.OwnerClanId", "int32", id(13), WalkValue::Id(13)),
            (
                "KingSystemInfo.LunaskarKingSystemDetails.CharacterId",
                "int32",
                id(14),
                WalkValue::Id(14),
            ),
            ("SpawnerPlayerID", "int32", id(15), WalkValue::Id(15)),
            ("SpawnerPartyID", "int32", id(16), WalkValue::Id(16)),
            ("SpawnerClanID", "int32", id(17), WalkValue::Id(17)),
        ];
        for (cmd, kind, value, want) in cases {
            let got = walked(&[(cmd, kind, value)]).unwrap();
            assert_eq!(got, [want], "{cmd}");
        }
    }

    #[test]
    fn an_object_reference_stays_a_netguid_whatever_its_name() {
        let got = walked(&[
            ("PlayerID", "netguid", id(21)),
            ("OwnerName", "netguid", id(22)),
            ("Party.LeaderCharacterId", "netguid", id(23)),
        ])
        .unwrap();
        assert_eq!(
            got,
            [
                WalkValue::Guid(21),
                WalkValue::Guid(22),
                WalkValue::Guid(23)
            ]
        );
        // Vacuum guard: the same name as an int32 is an identity, the unknown one an error.
        assert_eq!(
            walked(&[("PlayerID", "int32", id(21))]).unwrap(),
            [WalkValue::Id(21)]
        );
        assert!(walked(&[("OwnerName", "fstring", Value::from("x"))]).is_err());
    }

    #[test]
    fn an_identity_the_sanitizer_cannot_replace_stops_the_conversion() {
        // The online subsystem id of a player state has no replacement layout here.
        assert!(walked(&[("UniqueID", "unique_net_id", Value::from("x"))]).is_err());
        // A character id as a type the sanitizer does not replace.
        assert!(walked(&[("PlayerID", "int64", id(1))]).is_err());
    }

    #[test]
    fn an_unrecognised_identity_bearing_property_stops_the_conversion() {
        for (cmd, kind) in [
            ("AccountName", "fstring"),
            ("Party.LeaderCharacterId", "int32"),
            ("m_iOwnerUserId", "int32"),
            ("GuildMasterPlayerName", "fstring"),
        ] {
            assert!(walked(&[(cmd, kind, id(1))]).is_err(), "{cmd}");
        }
    }

    #[test]
    fn reviewed_non_identities_pass_and_other_properties_are_not_walked() {
        let got = walked(&[
            ("CurrentChannelSpesificRules.ChannelId", "int32", id(1)),
            ("SpawnSSid", "int32", id(2)),
            ("PlayerRace", "bits", id(3)),
            ("bProxyIsCharacterMovementActive", "bool", Value::from(true)),
            ("SlectTargetIdle", "bool", Value::from(true)),
            ("MaxHp", "int32", id(4)),
            (
                "KingSystemInfo.LunaskarKingSystemDetails.TaxValue",
                "int32",
                id(5),
            ),
        ])
        .unwrap();
        assert_eq!(got, []);
        // Vacuum guard: in the same open an identity is still walked.
        let got = walked(&[("SpawnSSid", "int32", id(2)), ("PlayerID", "int32", id(9))]).unwrap();
        assert_eq!(got, [WalkValue::Id(9)]);
    }
}
