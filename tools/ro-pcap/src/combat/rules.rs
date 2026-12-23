//! The record rules of `ro-pcap convert-combat`: which records a kill may hold, where each of
//! them names an actor, and what is replaced.
//!
//! A server record must decode with its catalog layout and encode back to its captured bytes;
//! its actor ids are then read as fields, never searched for as bytes (actor ids are small
//! numbers, a byte search would hit other fields). Each actor id must be the kill's attacker,
//! which becomes the placeholder, or the kill's target, which is kept; any other actor refuses the
//! kill. A record type without a rule here refuses the kill as well: the converter fails closed
//! (G-Q-32). Every reason is a fixed text, never a value of the capture.

use std::collections::BTreeSet;

use ro_protocol::enums::UnitType;
use ro_protocol::tcp::{
    ActorSpawnCompactRemoteList, ActorSpawnFullList, ActorSpawnSelfCompact,
    ActorStateFlagBroadcast, InventoryFullSync, LoginRequest, LoginResult, PartyMemberHpUpdate,
    PlayerAttackEvent, SkillCast,
};
use ro_protocol::text::AnsiString;
use ro_protocol::{Dir, TcpMessage, decode_tcp, facts};

use crate::sanitize::tcp::{Dir as SanitizeDir, sanitize_message};
use crate::sanitize::{Kind, Sanitizer};
use crate::tcp_walk::{Record, ZoneStream};

/// The opcodes of the client records a kill may hold (Task 15a brief): the 0x06 basic-attack
/// request, which shares its opcode with the server's attack event, the 0x18 state flags and the
/// skill cast. A client record is written byte for byte.
const CLIENT_OPCODES: [u8; 3] = [
    PlayerAttackEvent::OPCODE,
    ActorStateFlagBroadcast::OPCODE,
    SkillCast::OPCODE,
];

/// The actors of one kill.
#[derive(Debug, Clone, Copy)]
pub(super) struct Actors {
    /// The attacker's actor id in the capture.
    pub(super) attacker: u64,
    /// The killed monster's actor id (kept).
    pub(super) target: u64,
    /// The id written in place of the attacker's.
    pub(super) placeholder: u64,
}

/// Counts of what the sanitizing replaced.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Replaced {
    /// Attacker actor ids.
    pub(super) actor_ids: usize,
    /// Character ids.
    pub(super) character_ids: usize,
    /// Names.
    pub(super) names: usize,
    /// Item serials (the item records, Phase 4 Task 22).
    pub(super) serials: usize,
    /// Item answers whose alignment holes held leftover memory, set to zero (Phase 4 Task 22).
    pub(super) holes: usize,
}

/// The actor id fields of a server record a kill may hold; `None` for a record type without a
/// rule.
fn actor_ids(message: &mut TcpMessage) -> Option<Vec<&mut u64>> {
    Some(match message {
        TcpMessage::PlayerAttackEvent(m) => {
            vec![&mut m.attacker_actor_id, &mut m.target_actor_id]
        }
        TcpMessage::SkillCastPhaseBroadcast(m) => {
            let mut ids = vec![&mut m.caster_actor_id];
            ids.extend(m.secondary_target_actor_id.as_mut());
            ids
        }
        TcpMessage::ActorStateFlagBroadcast(m) => vec![&mut m.actor_id],
        TcpMessage::ActorSkillEffect(m) => vec![&mut m.actor_id],
        TcpMessage::MagicType4Damage(m) => vec![&mut m.actor_id],
        TcpMessage::NameMessageHp1(m) => vec![&mut m.actor_id],
        TcpMessage::NameMessageHp2(m) => vec![&mut m.actor_id],
        TcpMessage::NameMessageMp(m) => vec![&mut m.actor_id],
        TcpMessage::ItemDurabilityUpdateActor(m) => vec![&mut m.actor_id],
        TcpMessage::CharacterHelperSetTarget(m) => vec![&mut m.actor_id],
        // A movement state of the monster (Phase 3 Task 20); `server_record` refuses any other
        // actor's.
        TcpMessage::PositionSmoothsyncBroadcast(m) => vec![&mut m.actor_id],
        TcpMessage::ItemDurabilityUpdateSelf(_)
        | TcpMessage::MagicAttackResult(_)
        | TcpMessage::BpU8U32U8Update(_)
        | TcpMessage::PartyMemberHpUpdate(_)
        | TcpMessage::PartyMemberMpUpdate(_)
        | TcpMessage::PartyMemberStatusUpdate(_)
        | TcpMessage::PartyMemberRemoveSkill(_)
        | TcpMessage::PartyMemberEquipDuration(_)
        | TcpMessage::PartyMemberWeaponDurations(_) => Vec::new(),
        _ => return None,
    })
}

/// The name of a name message and the actor the message is about.
fn name_field(message: &mut TcpMessage) -> Option<(&mut AnsiString, u64)> {
    match message {
        TcpMessage::NameMessageHp1(m) => Some((&mut m.name, m.actor_id)),
        TcpMessage::NameMessageHp2(m) => Some((&mut m.name, m.actor_id)),
        TcpMessage::NameMessageMp(m) => Some((&mut m.name, m.actor_id)),
        _ => None,
    }
}

/// The attacker and the target the hit records of a kill name (the server's attack event and
/// skill hit); each must be exactly one actor.
pub(super) fn hit_actors<'a>(
    records: impl Iterator<Item = &'a Record>,
) -> Result<(u64, u64), &'static str> {
    let mut attackers = BTreeSet::new();
    let mut targets = BTreeSet::new();
    for record in records.filter(|r| r.dir == Dir::S2C) {
        match decode_tcp(Dir::S2C, &record.payload) {
            Ok(TcpMessage::PlayerAttackEvent(m)) => {
                attackers.insert(m.attacker_actor_id);
                targets.insert(m.target_actor_id);
            }
            Ok(TcpMessage::SkillCastPhaseBroadcast(m)) => {
                attackers.insert(m.caster_actor_id);
                targets.extend(m.secondary_target_actor_id);
            }
            _ => {}
        }
    }
    match (attackers.first(), targets.first()) {
        (Some(attacker), Some(target)) if attackers.len() == 1 && targets.len() == 1 => {
            Ok((*attacker, *target))
        }
        (None, _) => Err("the kill holds no hit record (an attack event or a skill hit)"),
        (_, None) => Err("the hit records of the kill name no target"),
        _ => Err("the hit records of the kill name more than one attacker or target"),
    }
}

/// The sitter of a sit (Phase 3 Task 29): the actor the sit's s2c 0x18 echoes name, exactly one.
pub(super) fn sit_actor<'a>(
    records: impl Iterator<Item = &'a Record>,
) -> Result<u64, &'static str> {
    let mut actors = BTreeSet::new();
    for record in records.filter(|r| r.dir == Dir::S2C) {
        if let Ok(TcpMessage::ActorStateFlagBroadcast(m)) = decode_tcp(Dir::S2C, &record.payload) {
            actors.insert(m.actor_id);
        }
    }
    match actors.first() {
        Some(actor) if actors.len() == 1 => Ok(*actor),
        None => Err("the sit holds no s2c 0x18 echo"),
        _ => Err("the s2c 0x18 echoes of the sit name more than one actor"),
    }
}

/// Whether the little-endian u64 `value` occurs in `bytes`, at any offset.
pub(super) fn holds_u64(bytes: &[u8], value: u64) -> bool {
    let needle = value.to_le_bytes();
    bytes.windows(needle.len()).any(|window| window == needle)
}

/// A client record as it is written: unchanged, when the converter has a rule for its opcode. A
/// client record may have no catalog layout, so its actor ids cannot be read as fields: one that
/// holds the actor id of a unit of the stream that is not a monster (`others`: a player, a pet,
/// an NPC) is refused, unless the value is the kill's own target.
pub(super) fn client_record(
    payload: &[u8],
    actors: &Actors,
    others: &BTreeSet<u64>,
) -> Result<Vec<u8>, &'static str> {
    match payload.first() {
        Some(opcode) if CLIENT_OPCODES.contains(opcode) => {}
        _ => return Err("the converter has no rule for a client record of this opcode"),
    }
    if others
        .iter()
        .any(|id| *id != actors.target && holds_u64(payload, *id))
    {
        return Err("a client record holds the actor id of a unit that is not a monster");
    }
    Ok(payload.to_vec())
}

/// A server record as it is written: the attacker's actor id replaced by the placeholder, the
/// name of a name message about the attacker and the character id of a party member update
/// replaced by synthetic values of the same length; every other byte as captured.
pub(super) fn server_record(
    payload: &[u8],
    actors: &Actors,
    monster_name: &[u8],
    sanitizer: &mut Sanitizer,
    replaced: &mut Replaced,
) -> Result<Vec<u8>, &'static str> {
    let mut message = decode_tcp(Dir::S2C, payload)
        .map_err(|_| "a server record does not match a catalog layout")?;
    let mut captured = Vec::with_capacity(payload.len());
    if message.encode(&mut captured).is_err() || captured != payload {
        return Err("a server record does not encode back to its captured bytes");
    }
    if let Some((name, about)) = name_field(&mut message) {
        if about == actors.target {
            if name.as_bytes() != monster_name {
                return Err("a name message about the target does not carry the monster's name");
            }
        } else if about == actors.attacker {
            // The name of a message about the attacker is the attacker's own name.
            let synthetic = sanitizer.replace(name.as_bytes(), Kind::PlayerName);
            if synthetic.len() != name.as_bytes().len() {
                return Err("a replaced name changed its length");
            }
            // The sanitizer hands a value back unchanged when it finds nothing to vary; such a
            // name would be written as it is and the leak scan would not know it.
            if !name.as_bytes().is_empty() {
                if synthetic == name.as_bytes() {
                    return Err("the name of a message about the attacker could not be replaced");
                }
                replaced.names = replaced.names.saturating_add(1);
            }
            *name = AnsiString::from_bytes(synthetic);
        }
    }
    // A movement state is kept only as the monster's own, by its id and a kind that is not a
    // player's (K148: one id may name an actor of each kind); a player's state (the attacker's or
    // anyone's) is never written.
    if let TcpMessage::PositionSmoothsyncBroadcast(m) = &message
        && (m.actor_id != actors.target
            || i64::from(m.actor_kind) == facts::TCP_POSITION_BROADCAST_ACTOR_KIND_PLAYER)
    {
        return Err("a movement state names another actor than the monster");
    }
    let party = matches!(payload.first(), Some(&PartyMemberHpUpdate::OPCODE));
    let ids = actor_ids(&mut message).ok_or("the converter has no rule for this server record")?;
    for id in ids {
        if *id == actors.attacker {
            *id = actors.placeholder;
            replaced.actor_ids = replaced.actor_ids.saturating_add(1);
        } else if *id != actors.target {
            return Err("a record names an actor that is neither the attacker nor the target");
        }
    }
    let mut out = Vec::with_capacity(payload.len());
    if message.encode(&mut out).is_err() || out.len() != payload.len() {
        return Err("a sanitized record does not encode to the captured length");
    }
    if party {
        let before = out.clone();
        let outcome = sanitize_message(sanitizer, SanitizeDir::S2c, &mut out)
            .map_err(|_| "a party member update does not match its layout")?;
        if !outcome.parsed || !outcome.net.is_empty() {
            return Err("a party member update has no layout or holds a token pattern");
        }
        let changed = outcome
            .identity
            .iter()
            .filter(|(start, end)| before.get(*start..*end) != out.get(*start..*end))
            .count();
        replaced.character_ids = replaced.character_ids.saturating_add(changed);
    }
    Ok(out)
}

/// The record that holds only the monster `target` of a spawn list, and the monster's name. The
/// entry's bytes are the captured ones: the single-entry record must hold them unchanged.
pub(super) fn spawn_entry(payload: &[u8], target: u64) -> Result<(Vec<u8>, Vec<u8>), &'static str> {
    let Ok(TcpMessage::ActorSpawnFullList(list)) = decode_tcp(Dir::S2C, payload) else {
        return Err("the spawn record is not a spawn list of the catalog");
    };
    let entry = list
        .entries
        .into_iter()
        .find(|e| e.actor_id == target && e.character.unit_type == UnitType::UnitMonster)
        .ok_or("the spawn record does not hold the target as a monster")?;
    let name = entry
        .character
        .short_body
        .as_ref()
        .map(|body| body.player_name.as_bytes().to_vec())
        .ok_or("the monster's entry has no name")?;
    // The name tail of an entry is empty in the captures; one that is neither empty nor the
    // monster's own name is not kept.
    if entry
        .actor_name
        .as_ref()
        .is_some_and(|tail| !tail.is_empty() && *tail != name)
    {
        return Err("the monster's entry carries a second name that is not its own");
    }
    let mut header = Vec::new();
    let empty = TcpMessage::ActorSpawnFullList(ActorSpawnFullList {
        entries: Vec::new(),
    });
    let single = TcpMessage::ActorSpawnFullList(ActorSpawnFullList {
        entries: vec![entry],
    });
    let mut bytes = Vec::new();
    if empty.encode(&mut header).is_err() || single.encode(&mut bytes).is_err() {
        return Err("the monster's entry does not encode");
    }
    // The entry follows the list header (opcode, sub-opcode, entry count).
    let body = bytes
        .get(header.len()..)
        .filter(|body| !body.is_empty())
        .ok_or("the monster's entry does not encode")?;
    if !payload.windows(body.len()).any(|window| window == body) {
        return Err("the monster's entry does not encode back to its captured bytes");
    }
    if decode_tcp(Dir::S2C, &bytes).ok().as_ref() != Some(&single) {
        return Err("the monster's entry does not round trip");
    }
    Ok((bytes, name))
}

/// Whether `record` is a spawn list of the server.
pub(super) fn is_spawn_list(record: &Record) -> bool {
    record.dir == Dir::S2C
        && record.payload.first() == Some(&ActorSpawnFullList::OPCODE)
        && record.payload.get(1) == Some(&ActorSpawnFullList::SUB_OPCODE)
}

/// Learns the identities a stream holds, in memory: the records whose layouts name an identity
/// (the login request and result, the own character record, the remote player lists, the
/// inventory sync, the party member updates) are run through the TCP sanitizer, which remembers
/// every original, and the names of the spawn lists that are not a monster's are added. The leak
/// scan then looks for all of them in what is written.
///
/// Returns the actor ids of the stream's units that are not monsters (the entries of its spawn
/// lists and of its remote player lists), or `None` when the stream does not hold the own
/// character's identity (its compact own record or its inventory sync, read with their layouts):
/// without it the leak scan would not know what to look for, and nothing of the stream may be
/// written.
pub(super) fn learn(sanitizer: &mut Sanitizer, stream: &ZoneStream) -> Option<BTreeSet<u64>> {
    let mut own_identity = false;
    let mut others = BTreeSet::new();
    for record in &stream.records {
        let opcode = record.payload.first().copied();
        let sub = record.payload.get(1).copied();
        if is_spawn_list(record) {
            learn_spawn_list(sanitizer, &record.payload, &mut others);
            continue;
        }
        if record.dir == Dir::S2C
            && let Ok(TcpMessage::ActorSpawnCompactRemoteList(list)) =
                decode_tcp(Dir::S2C, &record.payload)
        {
            others.extend(list.entries.iter().map(|entry| entry.actor_id));
        }
        // The records that name the own character.
        let own = record.dir == Dir::S2C
            && ((opcode == Some(ActorSpawnSelfCompact::OPCODE)
                && sub == Some(ActorSpawnSelfCompact::SUB_OPCODE))
                || (opcode == Some(InventoryFullSync::OPCODE)
                    && sub == Some(InventoryFullSync::SUB_OPCODE)));
        let (dir, named) = match record.dir {
            Dir::C2S => (SanitizeDir::C2s, opcode == Some(LoginRequest::OPCODE)),
            Dir::S2C => (
                SanitizeDir::S2c,
                own || opcode == Some(LoginResult::OPCODE)
                    || opcode == Some(PartyMemberHpUpdate::OPCODE)
                    || (opcode == Some(ActorSpawnCompactRemoteList::OPCODE)
                        && sub == Some(ActorSpawnCompactRemoteList::SUB_OPCODE)),
            ),
        };
        if named {
            let mut copy = record.payload.clone();
            // A record that does not match its layout teaches nothing; the leak scan still runs
            // over everything that is written.
            if let Ok(outcome) = sanitize_message(sanitizer, dir, &mut copy)
                && own
                && outcome.parsed
                && !outcome.identity.is_empty()
            {
                own_identity = true;
            }
        }
    }
    own_identity.then_some(others)
}

/// The entries of a spawn list that are not a monster's: their actor ids, their display names
/// and their name tails.
fn learn_spawn_list(sanitizer: &mut Sanitizer, payload: &[u8], others: &mut BTreeSet<u64>) {
    let Ok(TcpMessage::ActorSpawnFullList(list)) = decode_tcp(Dir::S2C, payload) else {
        return;
    };
    for entry in list.entries {
        if entry.character.unit_type == UnitType::UnitMonster {
            continue;
        }
        others.insert(entry.actor_id);
        if let Some(body) = &entry.character.short_body {
            sanitizer.replace(body.player_name.as_bytes(), Kind::PlayerName);
        }
        if let Some(name) = &entry.actor_name {
            sanitizer.replace(name, Kind::PlayerName);
        }
    }
}
