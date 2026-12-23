//! What `ro-pcap walk-tcp` shows of one record. The rule is deny by default (K125, R-SEC-1):
//!
//! - **A text is never shown as text.** The fields of a decoded record go through
//!   [`mask_debug`], which replaces every text and every list of integers by a count, whatever the
//!   record and whether or not the catalog marks it. The only texts printed as text are those of
//!   [`GAME_TEXTS`].
//! - **A record the catalog marks** as naming a player or as secret (`matrix` `others` /
//!   `redacted`) shows no field at all, but for the three kinds the combat work reads, which have
//!   a printer of their own: spawn lists, name messages and party member updates (the character
//!   id as the order of its first appearance), and the movement broadcast s2c 0x02/0x02 of an
//!   actor that is no player (its actor kind is not `tcp.position_broadcast.actor_kind_player`:
//!   a monster's or an NPC's state, numbers only; Phase 3 Task 20).
//! - **A record no catalog layout decodes** shows its position and length. Its raw bytes are
//!   shown only for the opcodes of [`OPEN_BYTES`], none of whose catalog records can hold a text,
//!   and only up to the length of the longest of those records. No field of it is named and no
//!   value is guessed (R-PROTO-1).
//!
//! All of this is argued from the zone catalog, so the parent module applies it to zone
//! connections only (the ones that log in after the nonce frame).

use std::fmt::Write as _;

use ro_protocol::enums::UnitType;
use ro_protocol::tcp::{
    ActorSpawnFullList, ActorSpawnFullListEntries, ActorStateFlagBroadcast, NameMessageHp1,
    NameMessageHp2, NameMessageMp, PlayerAttackEvent, SkillCast,
};
use ro_protocol::{TcpMessage, facts, matrix};

use super::Record;
use crate::mask::mask_debug;

/// A text the report prints as text.
pub(super) struct GameText {
    /// The catalog record.
    pub(super) record: &'static str,
    /// The field, and the condition under which it is game text.
    pub(super) field: &'static str,
    /// Why it cannot be a player's name or free text.
    pub(super) reason: &'static str,
}

/// The texts the report prints as text. Every other text of every record is a count.
///
/// Not in the list, on purpose: the name of a name message (0x15: a player's name when the
/// message is about a player), the log line of `write_log_from_server` (0x27/0x15: its text is the
/// other player's name for the party and clan message types), `who_is_called` and `target_name`
/// of the magic triggers (0x81), every chat, clan and squad text.
///
/// What the code checks for the one entry is the entry's unit type and that the name is ASCII,
/// nothing more: a unit the server types as a monster but names after a player or a clan (a
/// summon, a siege structure) would print. None was seen: the 208 monster entries of the
/// official captures carry five names (Chicken, Beast, Manki, Monkster, Tower).
pub(super) const GAME_TEXTS: [GameText; 1] = [GameText {
    record: "tcp:0x03:actor_spawn_full_list",
    field: "entries.character.short_body.player_name of an entry whose unit_type is UnitMonster, \
            when it is ASCII",
    reason: "the display name of a unit the server types as a monster; the unit type tells it \
             from a player's, a pet's and a merchant's entry, whose names stay counts; observed \
             in the official captures: Chicken, Beast, Manki, Monkster, Tower",
}];

/// An opcode whose records may show their raw bytes when no catalog layout decodes them.
pub(super) struct OpenBytes {
    pub(super) opcode: u8,
    /// The length in bytes of the longest catalog record of the opcode, opcode byte included.
    /// An undecodable record is none of the catalog's records; one that is longer than all of
    /// them has room for something the catalog does not know, and shows no byte.
    pub(super) longest: usize,
    /// Why a record of the opcode has no place for a name.
    pub(super) reason: &'static str,
}

/// The opcodes whose records may show their raw bytes when no catalog layout decodes them. Every
/// catalog record of such an opcode, in both directions, holds numbers, enums and flags only,
/// and `longest` is the length of the longest of them: the unit test of this module reads the
/// catalog and fails when a record gains a text, a byte array or a structure, or when a length
/// here is not the catalog's.
pub(super) const OPEN_BYTES: [OpenBytes; 3] = [
    OpenBytes {
        opcode: PlayerAttackEvent::OPCODE,
        longest: 21,
        reason: "the server's attack event is two actor ids and four bytes, the client's \
                 basic-attack request (R3-06) one actor id and two bytes",
    },
    OpenBytes {
        opcode: ActorStateFlagBroadcast::OPCODE,
        longest: 10,
        reason: "a flag byte and an actor id; the client's records are two bytes",
    },
    OpenBytes {
        opcode: SkillCast::OPCODE,
        longest: 49,
        reason: "skill ids, actor ids, positions, phases and flags; the longest form is the \
                 server's cast announcement with a secondary target (the client's cast has a \
                 target form of 40 bytes and a location form of 31)",
    },
];

/// The actor kind of a player in s2c 0x02/0x02 (`tcp.position_broadcast.actor_kind_player`): a
/// state of this kind names a player and stays withheld.
const ACTOR_KIND_PLAYER: u8 = {
    let kind = facts::TCP_POSITION_BROADCAST_ACTOR_KIND_PLAYER;
    assert!(kind >= 0 && kind <= u8::MAX as i64, "fact out of u8 range");
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "range checked by the assert above"
    )]
    let kind = kind as u8;
    kind
};

/// Whether the catalog marks the record of `message` as naming a player or as secret.
fn marked(message: &TcpMessage) -> bool {
    matrix::tcp_record(message).is_none_or(|entry| entry.others || entry.redacted)
}

/// Up to which length the raw bytes of an undecodable record of `opcode` may be shown: the
/// `longest` of its [`OPEN_BYTES`] line when the catalog marks none of its records, else `None`.
fn open_bytes(opcode: u8) -> Option<usize> {
    let mut records = matrix::tcp_keys()
        .iter()
        .filter(|(o, _, _, _)| *o == opcode)
        .map(|(_, _, _, id)| matrix::record(id))
        .peekable();
    let listed = OPEN_BYTES.iter().find(|line| line.opcode == opcode)?;
    (records.peek().is_some()
        && records.all(|entry| entry.is_some_and(|e| !e.others && !e.redacted)))
    .then_some(listed.longest)
}

/// The character id field of a party member update.
fn character_id(message: &mut TcpMessage) -> Option<&mut u32> {
    Some(match message {
        TcpMessage::PartyMemberHpUpdate(m) => &mut m.character_id,
        TcpMessage::PartyMemberMpUpdate(m) => &mut m.character_id,
        TcpMessage::PartyMemberStatusUpdate(m) => &mut m.character_id,
        TcpMessage::PartyMemberRemoveSkill(m) => &mut m.character_id,
        TcpMessage::PartyMemberEquipDuration(m) => &mut m.character_id,
        TcpMessage::PartyMemberWeaponDurations(m) => &mut m.character_id,
        TcpMessage::CharacterHelperSetTarget(m) => &mut m.character_id,
        _ => return None,
    })
}

/// The text of a decoded record's fields as the report prints it. `alias` gives the order of
/// first appearance of a character id in the stream.
pub(super) fn of(record: &Record, message: &TcpMessage, alias: impl FnOnce(u32) -> u32) -> String {
    if !marked(message) {
        return mask_debug(&format!("{message:?}"));
    }
    match message {
        TcpMessage::ActorSpawnFullList(list) => list_fields(list),
        // The state of an actor that is no player: a monster's or an NPC's actor id, numbers and
        // flags only, no text (Phase 3 Task 20: the movement points M-1 … M-4 of
        // `docs/phase-3/hdko-npc-ai.md` §3.4 are read from these). A player's stays withheld.
        TcpMessage::PositionSmoothsyncBroadcast(m) if m.actor_kind != ACTOR_KIND_PLAYER => {
            mask_debug(&format!("{m:?}"))
        }
        TcpMessage::NameMessageHp1(m) => hp1_fields(m),
        TcpMessage::NameMessageHp2(m) => hp2_fields(m),
        TcpMessage::NameMessageMp(m) => mp_fields(m),
        other => {
            let mut shown = other.clone();
            match character_id(&mut shown) {
                Some(id) => {
                    *id = alias(*id);
                    format!(
                        "{} (character_id: the order of first appearance)",
                        mask_debug(&format!("{shown:?}"))
                    )
                }
                None => format!(
                    "fields withheld: the catalog marks the record as naming a player ({} bytes)",
                    record.payload.len()
                ),
            }
        }
    }
}

/// The characters of a text field.
fn chars(bytes: &[u8]) -> usize {
    String::from_utf8_lossy(bytes).chars().count()
}

/// The name of a spawn list entry as the report shows it: a monster's ASCII name as text
/// ([`GAME_TEXTS`]), any other as its character count.
fn entry_name(bytes: &[u8], unit: UnitType) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) if unit == UnitType::UnitMonster && text.is_ascii() => format!("{text:?}"),
        _ => format!("<{} chars>", chars(bytes)),
    }
}

fn entry_fields(entry: &ActorSpawnFullListEntries) -> String {
    let character = &entry.character;
    let mut text = format!(
        "[selector {} actor_id {} unit_type {:?} nation {:?} max_hp {} hp {} max_mana {} mana {}",
        entry.selector,
        entry.actor_id,
        character.unit_type,
        character.nation,
        character.max_hp,
        character.hp,
        character.max_mana,
        character.mana,
    );
    if let Some(short) = &character.short_body {
        let _ = write!(
            text,
            " short_body: player_name {} level {} box_drop_type {} ai_hp_turn {} max_hp {} hp {} clan_id {}",
            entry_name(short.player_name.as_bytes(), character.unit_type),
            short.level,
            short.box_drop_type,
            short.ai_hp_turn,
            short.max_hp,
            short.hp,
            short.clan_id,
        );
    }
    if character.full_body.is_some() {
        text.push_str(" full_body: withheld");
    }
    let _ = write!(text, " inner_sub {}", entry.inner_sub);
    if let (Some(value), Some(byte)) = (entry.post_state_value, entry.post_state_byte) {
        let _ = write!(text, " post_state_value {value} post_state_byte {byte}");
    }
    if let Some(name) = &entry.actor_name {
        let _ = write!(text, " actor_name <{} chars>", chars(name));
    }
    text.push(']');
    text
}

fn list_fields(list: &ActorSpawnFullList) -> String {
    list.entries
        .iter()
        .map(entry_fields)
        .collect::<Vec<_>>()
        .join(" ")
}

fn hp1_fields(m: &NameMessageHp1) -> String {
    format!(
        "scope {} attached_value {} name <{} chars> event_flag {} actor_registry {} actor_id {} hp {}",
        m.scope,
        m.attached_value,
        chars(m.name.as_bytes()),
        m.event_flag,
        m.actor_registry,
        m.actor_id,
        m.hp
    )
}

fn hp2_fields(m: &NameMessageHp2) -> String {
    format!(
        "scope {} attached_value {} name <{} chars> event_flag {} actor_registry {} actor_id {} hp {}",
        m.scope,
        m.attached_value,
        chars(m.name.as_bytes()),
        m.event_flag,
        m.actor_registry,
        m.actor_id,
        m.hp
    )
}

fn mp_fields(m: &NameMessageMp) -> String {
    format!(
        "scope {} attached_value {} name <{} chars> actor_registry {} actor_id {} mp {}",
        m.scope,
        m.attached_value,
        chars(m.name.as_bytes()),
        m.actor_registry,
        m.actor_id,
        m.mp
    )
}

/// The line of a record no catalog layout decodes: its position and length and, for an opcode of
/// [`OPEN_BYTES`] and a record no longer than its catalog records, its raw bytes. No field is
/// named and no value guessed (R-PROTO-1).
pub(super) fn open_line(record: &Record) -> String {
    let length = record.payload.len();
    let shown = match record.payload.first().map(|opcode| open_bytes(*opcode)) {
        Some(Some(longest)) if length <= longest => {
            format!("raw {}", hex::encode(&record.payload))
        }
        Some(Some(longest)) => format!(
            "raw bytes withheld: longer than the longest catalog record of the opcode ({longest} bytes)"
        ),
        _ => "raw bytes withheld: a record of this opcode could hold a text".to_owned(),
    };
    format!("open: no catalog layout decodes it, bytes 0..{length} ({length} bytes), {shown}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::Path;

    /// The field types of the catalog that are a number, a flag or an enum code.
    const SCALARS: [&str; 10] = [
        "u8", "u16", "u32", "u64", "i32", "i64", "f32", "f64", "bool8", "bool",
    ];

    /// Every `type` value in a catalog table, at any depth.
    fn types(value: &toml::Value, out: &mut Vec<String>) {
        match value {
            toml::Value::Table(table) => {
                for (key, inner) in table {
                    match inner {
                        toml::Value::String(text) if key == "type" => out.push(text.clone()),
                        other => types(other, out),
                    }
                }
            }
            toml::Value::Array(items) => items.iter().for_each(|item| types(item, out)),
            _ => {}
        }
    }

    /// The wire size of a scalar field type of the catalog.
    fn wire_size(field_type: &str) -> Option<usize> {
        Some(match field_type {
            "u8" | "bool8" | "bool" => size_of::<u8>(),
            "u16" => size_of::<u16>(),
            "u32" | "i32" | "f32" => size_of::<u32>(),
            "u64" | "i64" | "f64" => size_of::<u64>(),
            _ => return None,
        })
    }

    #[test]
    fn the_opcodes_that_show_open_bytes_hold_no_text_in_the_catalog() {
        // The promise of `OPEN_BYTES`, read from the catalog itself: every field of every record
        // of such an opcode, in both directions, is a number, a flag or an enum code, and
        // `longest` is the length of its longest record. A task that gives one of these opcodes
        // a `string`, a `bytes` or a structure must take the opcode out of `OPEN_BYTES` (or show
        // here that the new field cannot hold a text); one that adds a longer record of numbers
        // corrects the length.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog/tcp/opcodes");
        let mut longest: BTreeMap<u8, usize> = BTreeMap::new();
        let mut fields_seen = 0;
        for file in std::fs::read_dir(&dir).unwrap() {
            let path = file.unwrap().path();
            let table: toml::Table = std::fs::read_to_string(&path).unwrap().parse().unwrap();
            for opcode in table["opcode"].as_array().unwrap() {
                let id = u8::try_from(opcode["id"].as_integer().unwrap()).unwrap();
                if !OPEN_BYTES.iter().any(|line| line.opcode == id) {
                    continue;
                }
                // No `type` anywhere under the opcode names a text, a byte array or a structure.
                let mut field_types = Vec::new();
                types(opcode, &mut field_types);
                for field_type in &field_types {
                    assert!(
                        SCALARS.contains(&field_type.as_str()),
                        "opcode {id:#04x} has a field of type `{field_type}`: take it out of OPEN_BYTES"
                    );
                }
                fields_seen += field_types.len();
                // The length of each record: the opcode byte, the sub-opcode byte when the
                // record has one, and its fields. Conditional fields count by their form: the
                // fields whose `cond` tests one field for one value are a form, the forms of one
                // tested field exclude each other (the longest counts), and the forms of
                // different tested fields add up (Phase 3 Task 17, Task 16 review M-9).
                for record in opcode["sub_opcodes"].as_array().unwrap() {
                    let mut length = size_of::<u8>();
                    if record.get("sub_id").is_some() {
                        length += size_of::<u8>();
                    }
                    let mut forms: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
                    let fields = record.get("fields").and_then(toml::Value::as_array);
                    for field in fields.into_iter().flatten() {
                        let size = wire_size(field["type"].as_str().unwrap()).unwrap();
                        match field.get("cond").and_then(toml::Value::as_str) {
                            None => length += size,
                            Some(cond) => {
                                let (tested, value) = cond
                                    .split_once("==")
                                    .map_or((cond, ""), |(f, v)| (f.trim(), v.trim()));
                                *forms
                                    .entry(tested.to_owned())
                                    .or_default()
                                    .entry(value.to_owned())
                                    .or_default() += size;
                            }
                        }
                    }
                    length += forms
                        .values()
                        .map(|form| form.values().copied().max().unwrap_or(0))
                        .sum::<usize>();
                    let known = longest.entry(id).or_default();
                    *known = (*known).max(length);
                }
            }
        }
        // Each listed opcode was found in the catalog (vacuum guard: with fields to check), and
        // its `longest` is the catalog's.
        let listed: BTreeMap<u8, usize> = OPEN_BYTES
            .iter()
            .map(|line| (line.opcode, line.longest))
            .collect();
        assert_eq!(longest, listed, "the longest catalog record per opcode");
        assert_eq!(listed.len(), OPEN_BYTES.len(), "an opcode is listed twice");
        assert!(fields_seen > 0);
        // And the run-time rule agrees: listed and unmarked show bytes up to that length,
        // nothing else does.
        for line in &OPEN_BYTES {
            assert_eq!(open_bytes(line.opcode), Some(line.longest));
            assert!(!line.reason.is_empty());
        }
        // 0x41 and 0x82 are unmarked in the catalog and hold texts; 0x03 is marked; 0xee has no
        // catalog record.
        for opcode in [0x41, 0x82, 0x27, 0x81, 0x03, 0xee] {
            assert_eq!(open_bytes(opcode), None, "{opcode:#04x}");
        }
    }

    #[test]
    fn an_open_record_shows_its_bytes_only_up_to_the_catalogs_longest_record() {
        let open = |payload: Vec<u8>| {
            open_line(&Record {
                dir: ro_protocol::Dir::C2S,
                frame: 1,
                payload,
                enveloped: false,
                ciphered: false,
            })
        };
        // 0x18: the longest catalog record is ten bytes.
        let longest = OPEN_BYTES[1].longest;
        let mut record = vec![ActorStateFlagBroadcast::OPCODE; longest];
        assert!(open(record.clone()).ends_with(&format!("raw {}", hex::encode(&record))));
        record.push(0x5a);
        let line = open(record);
        assert!(
            line.ends_with("raw bytes withheld: longer than the longest catalog record of the opcode (10 bytes)"),
            "{line}"
        );
        assert!(!line.contains("5a"));
    }

    #[test]
    fn a_movement_state_shows_its_fields_only_for_an_actor_that_is_no_player() {
        use ro_protocol::tcp::{
            PositionSmoothsyncBroadcast, PositionSmoothsyncBroadcastSmoothSyncState,
        };
        let state = |actor_kind: u8| PositionSmoothsyncBroadcast {
            actor_kind,
            actor_id: 4321,
            smooth_sync_state: PositionSmoothsyncBroadcastSmoothSyncState {
                sync_flags: 1,
                owner_timestamp: 12.5,
                world_time_seconds: 12.25,
                movement_mode: None,
                position_x: Some(100.0),
                position_y: Some(200.0),
                position_z: Some(300.0),
                yaw_byte: None,
                velocity_x_byte: None,
                velocity_y_byte: None,
                velocity_z_byte: None,
                angular_velocity_x: None,
                angular_velocity_y: None,
                angular_velocity_z: None,
            },
        };
        let line = |actor_kind: u8| {
            let message = TcpMessage::PositionSmoothsyncBroadcast(state(actor_kind));
            let mut payload = Vec::new();
            message.encode(&mut payload).unwrap();
            let record = Record {
                dir: ro_protocol::Dir::S2C,
                frame: 1,
                payload,
                enveloped: false,
                ciphered: false,
            };
            of(&record, &message, |id| id)
        };
        // The catalog marks the record as naming a player: a player's state shows nothing.
        assert!(marked(&TcpMessage::PositionSmoothsyncBroadcast(state(0))));
        let player = line(ACTOR_KIND_PLAYER);
        assert!(player.starts_with("fields withheld"), "{player}");
        assert!(!player.contains("4321"), "{player}");
        // A monster's (actor kind 1) shows its actor id and its state.
        let monster = line(1);
        assert!(monster.contains("actor_id: 4321"), "{monster}");
        assert!(monster.contains("position_x: Some(100.0)"), "{monster}");
    }

    #[test]
    fn only_a_monsters_name_is_game_text() {
        assert_eq!(entry_name(b"Chicken", UnitType::UnitMonster), "\"Chicken\"");
        for unit in [
            UnitType::UnitPlayer,
            UnitType::UnitNpc,
            UnitType::UnitPet,
            UnitType::UnitOflinePazar,
            UnitType::UnitNone,
        ] {
            assert_eq!(entry_name(b"Zorblaxor", unit), "<9 chars>", "{unit:?}");
        }
        // Bytes that are no text are counted, never shown; so is a name that is not ASCII.
        assert_eq!(
            entry_name(&[0xff, 0xfe], UnitType::UnitMonster),
            "<2 chars>"
        );
        assert_eq!(
            entry_name("Tavğuk".as_bytes(), UnitType::UnitMonster),
            "<6 chars>"
        );
        assert_eq!(GAME_TEXTS.len(), 1);
        assert!(
            GAME_TEXTS
                .iter()
                .all(|t| !t.record.is_empty() && !t.field.is_empty() && !t.reason.is_empty())
        );
    }
}
