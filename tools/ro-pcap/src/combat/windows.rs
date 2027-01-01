//! The byte windows of `ro-pcap convert-combat` (P11-102, G-P3-33, R-PROTO-8): records of the official session
//! 2026-12-12 that are no kill, cut by frame or frame range so that a golden holds their captured bytes. The record
//! types and their rules:
//!
//! - c2s 0x18 (the client's idle type, `[0x18][u8]`) and c2s 0x22 (the buff cancel, `[0x22][u32 skill]`): decoded
//!   with their catalog layout, they must encode back to their bytes; they hold no actor id and are written as
//!   captured (one that holds the actor id of a unit of the stream that is not a monster is refused).
//! - s2c 0x21 `magic_attack_arrow_apply`: the caster (a player) gets a placeholder actor id, one per caster as the
//!   attackers of the kills do; the target is kept when it is a monster (not a unit the stream names as a player, a
//!   pet or an NPC) and refuses the window otherwise.
//! - s2c 0x25/0x01 `magic_type3_time_damage_self`: a skill number only, written as captured.
//! - s2c 0x26 `ai_play_montage`: the monster's own montage, kept when its actor is a monster (realm
//!   `tcp.ai_play_montage.actor_realm_monster` and no unit the stream names) and refused otherwise.
//!
//! Any other record type refuses the window: the converter fails closed (G-Q-32). Every reason is a fixed text.

use std::collections::{BTreeMap, BTreeSet};

use ro_protocol::{Dir, TcpMessage, decode_tcp, facts};

use super::manifest::{Spec, WindowSpec};
use super::rules::{Replaced, holds_u64};
use super::{CombatConvertSummary, Kill, Row, layout, others_of, placeholder_of};
use crate::convert::ConvertError;
use crate::sanitize::Sanitizer;
use crate::tcp_walk::{Record, ZoneStream, dir_name};

/// The realm of a monster in s2c 0x26 (`tcp.ai_play_montage.actor_realm_monster`).
const MONTAGE_REALM_MONSTER: i64 = facts::TCP_AI_PLAY_MONTAGE_ACTOR_REALM_MONSTER;

/// The stream and the indices of the records a window names, in capture order: each specification takes at most
/// `first` of the records it names, and names at least one; all of one stream, none twice.
fn cut_window(
    streams: &[ZoneStream],
    spec: &WindowSpec,
) -> Result<(usize, Vec<usize>), ConvertError> {
    let id = spec.id.as_str();
    let mut found: Option<usize> = None;
    let mut indices = BTreeSet::new();
    for text in &spec.records {
        let named = Spec::parse(text)?;
        let (stream, mut hits) = streams
            .iter()
            .enumerate()
            .find_map(|(i, stream)| {
                let hits: Vec<usize> = stream
                    .records
                    .iter()
                    .enumerate()
                    .filter(|(_, record)| named.matches(record))
                    .map(|(at, _)| at)
                    .collect();
                (!hits.is_empty()).then_some((i, hits))
            })
            .ok_or_else(|| layout(id, "a manifest record is not in the capture"))?;
        if let Some(first) = spec.first {
            hits.truncate(first);
        }
        if *found.get_or_insert(stream) != stream {
            return Err(layout(id, "the records of a window are in two streams"));
        }
        for at in hits {
            if !indices.insert(at) {
                return Err(layout(id, "the manifest names a record twice"));
            }
        }
    }
    let stream = found.ok_or_else(|| layout(id, "a window names no record"))?;
    Ok((stream, indices.into_iter().collect()))
}

/// A client record of a window as it is written: unchanged, when it is a c2s 0x18 or 0x22 of the catalog that encodes
/// back to its bytes and holds no actor id of a unit of the stream (`others`).
pub(super) fn window_request(
    payload: &[u8],
    others: &BTreeSet<u64>,
) -> Result<Vec<u8>, &'static str> {
    let message = decode_tcp(Dir::C2S, payload)
        .map_err(|_| "a client record does not match a catalog layout")?;
    if !matches!(
        message,
        TcpMessage::ActorStateFlag00(_)
            | TcpMessage::ActorStateFlag01(_)
            | TcpMessage::SitDownRequest(_)
            | TcpMessage::StandUpRequest(_)
            | TcpMessage::BuffCancelRequest(_)
    ) {
        return Err("the converter has no rule for a client record of this type in a window");
    }
    let mut captured = Vec::with_capacity(payload.len());
    if message.encode(&mut captured).is_err() || captured != payload {
        return Err("a client record does not encode back to its captured bytes");
    }
    if others.iter().any(|id| holds_u64(payload, *id)) {
        return Err("a client record holds the actor id of a unit that is not a monster");
    }
    Ok(payload.to_vec())
}

/// A server record of a window as it is written (module documentation): `placeholder` names the placeholder of a
/// caster of s2c 0x21 (its captured id in, the placeholder out).
pub(super) fn window_answer(
    payload: &[u8],
    others: &BTreeSet<u64>,
    placeholder: &mut dyn FnMut(u64) -> Result<u64, &'static str>,
    replaced: &mut Replaced,
) -> Result<Vec<u8>, &'static str> {
    let mut message = decode_tcp(Dir::S2C, payload)
        .map_err(|_| "a server record does not match a catalog layout")?;
    let mut captured = Vec::with_capacity(payload.len());
    if message.encode(&mut captured).is_err() || captured != payload {
        return Err("a server record does not encode back to its captured bytes");
    }
    match &mut message {
        TcpMessage::MagicAttackArrowApply(m) => {
            if m.target_actor_id
                .is_some_and(|target| others.contains(&target))
            {
                return Err("an arrow names a target that is not a monster");
            }
            m.caster_actor_id = placeholder(m.caster_actor_id)?;
            replaced.actor_ids = replaced.actor_ids.saturating_add(1);
        }
        TcpMessage::AiPlayMontage(m) => {
            if i64::from(m.actor_realm) != MONTAGE_REALM_MONSTER || others.contains(&m.actor_id) {
                return Err("a montage names an actor that is not a monster");
            }
        }
        TcpMessage::MagicType3TimeDamageSelf(_) => {}
        _ => return Err("the converter has no rule for this server record in a window"),
    }
    let mut out = Vec::with_capacity(payload.len());
    if message.encode(&mut out).is_err() || out.len() != payload.len() {
        return Err("a sanitized record does not encode to the captured length");
    }
    Ok(out)
}

/// Cuts and sanitizes one window.
pub(super) fn convert_window(
    spec: &WindowSpec,
    file: &str,
    streams: &[ZoneStream],
    sanitizer: &mut Sanitizer,
    learned: &mut BTreeMap<usize, BTreeSet<u64>>,
    attackers: &mut Vec<(usize, u64)>,
) -> Result<Kill, ConvertError> {
    let refuse = |reason: &'static str| layout(&spec.id, reason);
    let (index, cuts) = cut_window(streams, spec)?;
    let stream = streams
        .get(index)
        .ok_or_else(|| refuse("a stream is gone"))?;
    let others = others_of(learned, sanitizer, stream, index, &spec.id)?.clone();
    let records: Vec<&Record> = cuts
        .iter()
        .filter_map(|at| stream.records.get(*at))
        .collect();
    let mut replaced = Replaced::default();
    let mut rows = Vec::with_capacity(records.len());
    for record in records {
        let payload = match record.dir {
            Dir::C2S => window_request(&record.payload, &others),
            Dir::S2C => {
                let mut placeholder = |caster: u64| -> Result<u64, &'static str> {
                    placeholder_of(attackers, index, caster, &spec.id)
                        .map_err(|_| "too many casters")
                };
                window_answer(&record.payload, &others, &mut placeholder, &mut replaced)
            }
        }
        .map_err(refuse)?;
        let row = Row {
            kill: spec.id.clone(),
            dir: dir_name(record.dir),
            opcode: payload.first().copied().unwrap_or_default(),
            role: "record",
            enveloped: record.enveloped,
            payload_hex: hex::encode(&payload),
            source_ref: format!("{file}#{}", record.frame),
        };
        rows.push((payload, row));
    }
    Ok(Kill {
        id: spec.id.clone(),
        stream: index,
        rows,
        replaced,
    })
}

const DESCRIPTION: &str = "The zone TCP records a frame manifest names as byte windows of an official capture (the manifest is manifest-<tag>.toml next to this file), in capture order per window: records that are no kill and need their captured bytes in a golden (P11-102, G-P3-33, R-PROTO-8): c2s 0x18 (the idle type), c2s 0x22 (the buff cancel), s2c 0x21 (an arrow released), s2c 0x25/0x01 (an over-time effect on the own character) and s2c 0x26 (a monster's montage). A window names its records by frame or by frame range with the most records each specification takes. The zone TCP was decrypted in memory with the session cipher the capture's own nonce frame names (K125: nothing outside the capture was read, the nonce is not written).";

const FIELDS: &str = "kill: the manifest's window id. dir: c2s or s2c. opcode: the first payload byte. role: record. enveloped: whether the record came in a compression envelope (the inflated inner record is written). payload_hex: the decrypted record, opcode first, sanitized. source_ref: <capture file>#<Wireshark frame number of the TCP segment that completes the record>.";

const METHOD: &str = "Every record was decoded with its catalog layout and had to encode back to its captured bytes. The caster's actor id of an s2c 0x21 was replaced by a placeholder id (0x50000000 and up, one per caster of a stream); its target had to be a monster (no unit the stream names as a player, a pet or an NPC) and was kept. The actor of an s2c 0x26 had to be a monster (realm 1 and no unit the stream names) and was kept. An s2c 0x25/0x01 and the client records carry no actor and are unchanged; a client record that held the actor id of a unit of the stream that is not a monster was refused. No address, key or nonce is written. Before anything was written every record was scanned for the identities its stream holds (the login records, the own character record 0x03/0x01, the remote player lists 0x03/0x06, the inventory sync 0x31/0x01, the 0x08 party records and the names of the spawn lists that are not a monster's, learned in memory), for the casters' actor ids as 8-byte values and for the token patterns (e-mail addresses, JWTs, public IPv4 addresses, hexadecimal ids, long tokens); a conversion whose output still held one was refused.";

/// The `fixtures.toml` tables of a window fixture.
pub(super) fn tables(
    table: &str,
    summary: &CombatConvertSummary,
    file: &str,
    min_samples: usize,
) -> String {
    let mut t = format!("[{table}]\n");
    t.push_str(&format!("min_samples = {min_samples}\n"));
    t.push_str(&format!("records = {}\n", summary.records));
    t.push_str(&format!("windows = {}\n", summary.kills.len()));
    t.push_str(&format!("source = \"{file}\"\n"));
    t.push_str(&format!("description = \"{DESCRIPTION}\"\n"));
    t.push_str(&format!("fields = \"{FIELDS}\"\n"));
    t.push_str(&format!("\n[{table}.records_per_window]\n"));
    for (id, count) in &summary.kills {
        t.push_str(&format!("{id} = {count}\n"));
    }
    t.push_str(&format!(
        "\n[{table}.sanitization]\nmethod = \"{METHOD}\"\ncaster_actor_ids = {}\n",
        summary.actor_ids
    ));
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_protocol::enums::ReplicationType;
    use ro_protocol::tcp::{
        AiPlayMontage, BuffCancelRequest, MagicAttackArrowApply, MagicType3TimeDamageSelf,
    };

    fn bytes(message: &TcpMessage) -> Vec<u8> {
        let mut out = Vec::new();
        message.encode(&mut out).unwrap();
        out
    }

    const PLAYER: u64 = 97;
    const MONSTER: u64 = 4_242;
    const PLACEHOLDER: u64 = 0x5000_0000;

    fn arrow(target: u64) -> Vec<u8> {
        bytes(&TcpMessage::MagicAttackArrowApply(MagicAttackArrowApply {
            caster_realm: ReplicationType::PlayerRep,
            caster_actor_id: PLAYER,
            skill_id: 210_515,
            has_target: true,
            target_realm: Some(ReplicationType::PlayerRep),
            target_actor_id: Some(target),
        }))
    }

    fn montage(actor_id: u64, actor_realm: u8) -> Vec<u8> {
        bytes(&TcpMessage::AiPlayMontage(AiPlayMontage {
            has_skill_location: false,
            actor_id,
            actor_realm,
            montage_type: 5,
            montage_index: 1,
            skill_id: None,
            location_x: None,
            location_y: None,
            location_z: None,
        }))
    }

    /// P11-102: the caster of an arrow gets its placeholder, the monster target and every other byte stay; an arrow
    /// at a player is refused.
    #[test]
    fn an_arrow_keeps_its_monster_and_hides_its_caster() {
        let others = BTreeSet::from([PLAYER]);
        let mut asked = Vec::new();
        let mut placeholder = |caster: u64| -> Result<u64, &'static str> {
            asked.push(caster);
            Ok(PLACEHOLDER)
        };
        let mut replaced = Replaced::default();
        let out = match window_answer(&arrow(MONSTER), &others, &mut placeholder, &mut replaced) {
            Ok(out) => out,
            Err(reason) => panic!("an arrow at a monster is kept: {reason}"),
        };
        let Ok(TcpMessage::MagicAttackArrowApply(written)) = decode_tcp(Dir::S2C, &out) else {
            panic!("the written arrow decodes");
        };
        assert_eq!(written.caster_actor_id, PLACEHOLDER);
        assert_eq!(written.target_actor_id, Some(MONSTER));
        assert_eq!(written.skill_id, 210_515);
        assert_eq!(asked, [PLAYER]);
        assert_eq!(replaced.actor_ids, 1);
        assert!(!holds_u64(&out, PLAYER), "the caster's id is gone");
        assert!(
            window_answer(
                &arrow(PLAYER),
                &others,
                &mut |_: u64| -> Result<u64, &'static str> { Ok(PLACEHOLDER) },
                &mut replaced
            )
            .is_err(),
            "an arrow at a player"
        );
    }

    /// P11-102: a monster's montage and an over-time skill number are written as captured; a montage of another realm
    /// or of a unit the stream names, and a record without a window rule, are refused.
    #[test]
    fn a_montage_and_an_over_time_effect_stay_as_captured() {
        let others = BTreeSet::from([PLAYER]);
        let mut replaced = Replaced::default();
        let mut none = |_: u64| -> Result<u64, &'static str> { Err("no caster expected") };
        let kept = montage(MONSTER, 1);
        assert_eq!(
            window_answer(&kept, &others, &mut none, &mut replaced),
            Ok(kept)
        );
        assert!(window_answer(&montage(MONSTER, 2), &others, &mut none, &mut replaced).is_err());
        assert!(window_answer(&montage(PLAYER, 1), &others, &mut none, &mut replaced).is_err());
        let over_time = bytes(&TcpMessage::MagicType3TimeDamageSelf(
            MagicType3TimeDamageSelf {
                skill_id: 29_979_225,
            },
        ));
        assert_eq!(
            window_answer(&over_time, &others, &mut none, &mut replaced),
            Ok(over_time)
        );
        assert_eq!(replaced.actor_ids, 0);
        assert!(
            window_answer(
                &[0x18, 0x02, 0, 0, 0, 0, 0, 0, 0, 0],
                &others,
                &mut none,
                &mut replaced
            )
            .is_err()
        );
    }

    /// P11-102: the idle types and the buff cancel are written as captured; a long record, another type and one
    /// holding a player's actor id are refused.
    #[test]
    fn the_client_records_of_a_window_stay_as_captured() {
        let others = BTreeSet::from([PLAYER]);
        for request in [vec![0x18, 0x00], vec![0x18, 0x03]] {
            assert_eq!(window_request(&request, &others), Ok(request.clone()));
        }
        let cancel = bytes(&TcpMessage::BuffCancelRequest(BuffCancelRequest {
            skill_id: 210_640,
        }));
        assert_eq!(window_request(&cancel, &others), Ok(cancel.clone()));
        let mut long = cancel.clone();
        long.push(0);
        assert!(window_request(&long, &others).is_err());
        assert!(window_request(&[0x06, 0x01], &others).is_err());
        let near = BTreeSet::from([u64::from_le_bytes([0x18, 0x00, 0, 0, 0, 0, 0, 0])]);
        assert!(
            window_request(&[0x18, 0x00], &near).is_ok(),
            "two bytes hold no 8-byte id"
        );
    }
}
