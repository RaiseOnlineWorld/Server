//! Golden test of the remote pawn open (Phase 2 Task 19, R-PROTO-8, R-TEST-3/4) against the
//! reference session of `tests/golden/2026-12-04/udp-bunches.jsonl` (capture
//! `zone-20261204-141121-multi`, frame 1458, channel 19: the one remote `ModularPlayerCharacter_C`
//! open whose pieces are all in the fixture; the prototype decoded 49 such opens of the capture,
//! `data/pcap-actor-opens-walk.jsonl`, every one with the same fields but `m_bResHpType` and
//! `SlectTargetIdle`, which the server does not model yet).
//!
//! The viewer is a joined player (`common/remote.rs`); the subject is a test player built from the
//! captured open's values (its `IRep`, `hp`, `MaxHp`, gear score, where it stands and its facing),
//! so the values are constructed, never copied into the server (R-PROTO-9). The server's open is
//! taken from the simulated client and compared with the captured one:
//! - the same fields, in the same order (a simulated proxy of a connection that does not own the
//!   pawn: no `mana`, no `MaxMana`, G-P2-18), but `m_bResHpType`: the captured open sends it with
//!   `Player_USER_STANDING` (0), as 9 of the 49 captured remote opens do while 40 leave it out. A
//!   field enters the open once it changed in the pawn's life, even back to its default (the
//!   engine's lifetime changelist, the rule of `player::replicated`): that player had sat, died or
//!   gathered before. The server does not model that state yet, so its pawns never changed it; the
//!   field is taken out of the captured open (written again without it) before the comparison;
//! - bit for bit after NetGUID normalization (fact `udp.netguid.values_session_dependent`): our open
//!   is written again with the captured NetGUIDs in the places of ours, by role (the pawn, its
//!   controller as `Owner` and `Controller`, its PlayerState, the pawn archetype, the level), and
//!   must equal the captured content bits.
//!
//! The export piece is not compared: the official server opened this pawn before the viewer's own
//! pawn exported the archetype, ours after it.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::cast_possible_truncation
)]

mod common;
#[path = "common/remote.rs"]
mod remote;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use glam::Vec3;
use remote::{Harness, empty_setup, pawn_open, tuning};
use ro_bitstream::{BitReader, BitWriter};
use ro_game::unit::ActorId;
use ro_net_ue::replication::{
    ContentObject, NewActor, SpawnInfo, SpawnRotation, SpawnVector, read_content_block_header,
    read_new_actor, write_content_block, write_new_actor,
};
use ro_net_ue::{Bits, NetGuid, WireBunch};
use ro_pcap::{Fixture, assert_non_vacuous, load_fixture};
use ro_protocol::enums::{ENetRole, PlayerResHpType};
use ro_protocol::rep::{FieldUpdates, ReplicatedClass};
use ro_protocol::udp::ModularPlayerCharacterCRep;
use ro_protocol::ue::ObjectRef;
use serde_json::Value;
use ue_client::{AnyRefs, take};

/// The captured remote pawn open: (frame, channel).
const CAPTURED: (u64, u64) = (1458, 19);
/// The fields of the captured open the server models: the roles, `Owner`, `Instigator`,
/// `PlayerState`, `Controller`, the two movement fields, `IRep`, `hp`, `MaxHp`, the gear score.
const CAPTURED_FIELDS: usize = 12;

/// The content of the captured open (its pieces without the export piece).
fn captured_open() -> (Bits, usize) {
    let fx = load_fixture("2026-12-04", "udp-bunches");
    let mut data = Bits::new();
    let mut pieces = 0;
    for v in &fx.records {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
        let frame: u64 = s("source_ref").rsplit('#').next().unwrap().parse().unwrap();
        if v.get("session").and_then(Value::as_u64) != Some(0)
            || s("dir") != "s2c"
            || s("class") != "ModularPlayerCharacter_C"
            || (frame, v.get("channel").and_then(Value::as_u64).unwrap()) != CAPTURED
        {
            continue;
        }
        let bytes = hex::decode(s("hex")).unwrap();
        let bits = usize::try_from(v.get("bits").and_then(Value::as_u64).unwrap()).unwrap();
        let mut r = BitReader::new(&bytes, bits);
        let bunch = WireBunch::read(&mut r).unwrap();
        let h = bunch.header();
        assert!(h.partial, "the captured open is split");
        assert_eq!(
            pieces == 0,
            h.open && h.partial_initial,
            "the first piece opens"
        );
        if !h.has_package_map_exports {
            data.append(bunch.data());
        }
        pieces += 1;
    }
    assert_eq!(pieces, 2, "the export piece and the content piece");
    (data, fx.min_samples)
}

fn decode(content: &Bits) -> (NewActor, FieldUpdates<ModularPlayerCharacterCRep>) {
    let mut r = content.reader();
    let actor = read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    assert_eq!(header.object, ContentObject::Actor);
    let payload = take(&mut r, header.payload_bits);
    let tape = ModularPlayerCharacterCRep::read_props(&mut payload.reader(), &mut AnyRefs).unwrap();
    assert_eq!(r.remaining(), 0);
    (actor, tape)
}

/// Writes an open: its new actor and its property block of `tape`'s fields.
fn write(actor: &NewActor, tape: &FieldUpdates<ModularPlayerCharacterCRep>) -> Bits {
    let mut w = BitWriter::new();
    write_new_actor(actor, &mut AnyRefs, &mut w).unwrap();
    write_content_block(
        &tape.values,
        &ContentObject::Actor,
        &tape.received,
        &mut AnyRefs,
        &mut w,
    )
    .unwrap();
    Bits::from_writer(w)
}

fn guid(object: Option<&ObjectRef>) -> NetGuid {
    NetGuid(object.unwrap().net_guid)
}

#[tokio::test]
async fn remote_pawn_open_matches_capture_layout() {
    let (captured, min_samples) = captured_open();
    let (their_actor, theirs) = decode(&captured);
    // The captured content writes again unchanged: the codecs read it whole.
    assert_eq!(write(&their_actor, &theirs), captured);
    let v = &theirs.values;
    assert_eq!(
        v.remote_role.value(),
        Some(&ENetRole::RoleSimulatedProxy),
        "a remote pawn"
    );

    // The subject, built from the captured values.
    let spawn = their_actor.spawn.unwrap();
    let Some(SpawnVector::Quantized(location)) = spawn.location else {
        panic!("captured location");
    };
    let Some(SpawnRotation::Quantized(rotation)) = spawn.rotation else {
        panic!("captured rotation");
    };
    let [x, y, z] = location.to_vector();
    let mut h = Harness::new(empty_setup(), &tuning(128, 0)).await;
    let at = Vec3::new(x as f32, y as f32, z as f32);
    // The viewer stands next to it.
    let viewer = h.viewer;
    h.move_to(viewer, at + Vec3::X * 1000.0);
    let (b, ids) = h.subject(at);
    {
        let player = h.instance.player_mut(b).unwrap();
        player.unit.yaw_deg = rotation.to_degrees().1 as f32;
        player.unit.health = *v.hp.value().unwrap();
        player.unit.max_health = *v.max_hp.value().unwrap();
        player.combat.gear_score = *v.m_total_gear_score.value().unwrap();
        player.actor_id = ActorId::new(v.i_rep.value().unwrap().unsigned_abs()).unwrap();
    }
    h.update();
    let opens = h.opens_of(ids.pawn);
    assert_eq!(opens.len(), 1);
    let (our_actor, ours) = pawn_open(&h.client.delivered[opens[0]]);

    // The same fields, in handle order, but the unmodeled `m_bResHpType` (STANDING, see above).
    let res_hp = ModularPlayerCharacterCRep::M_B_RES_HP_TYPE_INDEX;
    assert_eq!(
        theirs.values.m_b_res_hp_type.value(),
        Some(&PlayerResHpType::PlayerUserStanding)
    );
    let mut expected = theirs.received;
    expected.remove(res_hp);
    assert_eq!(ours.received, expected);
    assert_eq!(ours.received.len(), CAPTURED_FIELDS);
    let theirs_modeled = FieldUpdates {
        received: expected,
        values: theirs.values.clone(),
    };
    let captured = write(&their_actor, &theirs_modeled);

    // NetGUID normalization by role, then bit for bit.
    let our_spawn = our_actor.spawn.unwrap();
    assert_eq!(our_actor.actor, ids.pawn);
    assert_eq!(guid(ours.values.owner.value()), ids.controller);
    assert_eq!(guid(ours.values.player_state.value()), ids.state);
    let normalized_actor = NewActor {
        actor: their_actor.actor,
        spawn: Some(SpawnInfo {
            archetype: spawn.archetype,
            level: spawn.level,
            ..our_spawn
        }),
    };
    let mut normalized = ours;
    let values = &mut normalized.values;
    let controller = ObjectRef::new(guid(v.owner.value()).0);
    values.owner.set(controller.clone());
    values.controller.set(controller);
    values.instigator.set(ObjectRef::new(their_actor.actor.0));
    values
        .player_state
        .set(ObjectRef::new(guid(v.player_state.value()).0));
    let ours_bits = write(&normalized_actor, &normalized);
    assert_eq!(
        ours_bits.len(),
        captured.len(),
        "the same length after normalization"
    );
    assert_eq!(ours_bits, captured, "bit for bit after normalization");
    assert_non_vacuous(
        normalized.received.len(),
        &Fixture {
            records: Vec::new(),
            min_samples: min_samples.min(CAPTURED_FIELDS),
        },
    );
}
