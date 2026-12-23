//! The records of a hit on the wire (Task 24): the viewer of a zone TCP login, joined over UDP
//! (harness `common/remote.rs`), with one 20-HP monster 3 m away (a Chicken's HP, the captured kills
//! of `observation-offline.md` §1.3).

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use ro_content::AiProfile;
use ro_game::effect::Effect;
use ro_game::instance::ActorIdRange;
use ro_game::npc::{NpcAnimationKind, NpcConfig, NpcKey};
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::player::AbnormalType;
use ro_game::random_stream::FRandomStream;
use ro_game::unit::{ActorId, UnitRef};
use ro_game::zone::world_actors::ZoneSetup;
use ro_protocol::TcpMessage;
use ro_protocol::enums::ReplicationType;
use ro_protocol::tcp::{
    ActorStateFlag00, ActorStateFlag01, ActorStateFlagBroadcast, AiPlayMontage, NameMessageHp2,
    SitDownRequest, StandUpRequest,
};
use ro_util::ZoneId;
use tokio::sync::mpsc;

use super::world::{MONSTER, MONSTER_NAME, attack_request, content_at, standing};
use crate::remote::{Harness, VIEWER, tuning};

/// The viewer with the monster 3 m east, spawned and in view; the viewer does not blink. The
/// persistence queue takes the item transactions (a wear is carried out once its job is queued).
/// The monster has no AI profile.
pub async fn viewer_and_monster(max_health: i32) -> (Harness, NpcKey, mpsc::Receiver<PersistJob>) {
    viewer_and_profiled_monster(max_health, None).await
}

/// [`viewer_and_monster`] whose monster has the AI `profile` (none: no profile).
async fn viewer_and_profiled_monster(
    max_health: i32,
    profile: Option<AiProfile>,
) -> (Harness, NpcKey, mpsc::Receiver<PersistJob>) {
    let mut builder =
        content_at(max_health, VIEWER + Vec3::X * 300.0).item_def(super::seam::club());
    if let Some(profile) = profile {
        builder = builder.ai_profile(MONSTER, profile);
    }
    let content = builder.build().unwrap();
    let setup = ZoneSetup::from_content(
        &content,
        ZoneId(crate::common::DORION),
        1,
        None,
        ActorIdRange {
            first: 257,
            last: 1023,
        },
        ActorIdRange {
            first: 1024,
            last: 4095,
        },
    )
    .unwrap();
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let content = Arc::new(content);
    let mut h = Harness::new_using(setup, &tuning(128, 0), None, move |deps| {
        deps.session.content = content;
        deps.persist = persist;
    })
    .await;
    h.instance.populate_zone_npcs(NpcConfig {
        max_per_instance: NonZeroU32::new(100).unwrap(),
    });
    h.clock.advance(super::world::FIRST_DELAY);
    h.update();
    h.instance.player_mut(h.viewer).unwrap().abnormal_type = AbnormalType::Normal;
    let near: Vec<NpcKey> = h
        .instance
        .npcs()
        .iter()
        .filter(|(_, n)| n.unit.position.distance(VIEWER) < 1000.0)
        .map(|(k, _)| k)
        .collect();
    assert_eq!(near.len(), 1);
    let _ = h.tcp.drain().await;
    (h, near[0], jobs)
}

/// The combat records among `msgs`, in order.
fn combat(msgs: &[TcpMessage]) -> Vec<&TcpMessage> {
    msgs.iter()
        .filter(|m| {
            matches!(
                m,
                TcpMessage::NameMessageHp2(_)
                    | TcpMessage::PlayerAttackEvent(_)
                    | TcpMessage::ItemDurabilityUpdateSelf(_)
                    | TcpMessage::PartyMemberHpUpdate(_)
                    | TcpMessage::ActorStateFlagBroadcast(_)
            )
        })
        .collect()
}

// covers: tcp:0x15:name_message_hp_2 tcp:0x06:player_attack_event tcp:0x34:item_durability_update_self
#[tokio::test]
async fn landed_hit_writes_durability_then_hp_and_attack_event() {
    let (mut h, npc, _jobs) = viewer_and_monster(20).await;
    // P57's attack (511, the recalc's `m_sTotalHit`): every landed hit kills the 20-HP monster; the
    // viewer wears the club in slot 6 with 12000 durability left.
    {
        let viewer = h.instance.player_mut(h.viewer).unwrap();
        viewer.derived.total_hit = 511;
        viewer
            .inventory
            .place(
                ro_game::item::SlotRef::new(ro_game::item::Container::Equipment, 6).unwrap(),
                ro_game::item::ItemInstance::plain(
                    ro_util::ItemSerial(7_000_001),
                    ro_util::ItemId(super::seam::CLUB),
                    1,
                    12_000,
                ),
                false,
            )
            .unwrap();
    }
    let actor = h.instance.npc(npc).unwrap().actor_id.get();
    let viewer_actor = h.instance.player(h.viewer).unwrap().player.actor_id.get();
    // Seed 0 rolls n 2113 (`fad` §4): a success at the viewer's rate 1.0 (the 0.8 row), so the
    // first swing lands (a miss would now land the club's poison add-on, review I-1).
    h.instance.player_mut(h.viewer).unwrap().unit.streams.a = FRandomStream::with_seed(0);
    let mut records = Vec::new();
    for _ in 0..6 {
        h.send_tcp(attack_request(ReplicationType::AiRep, actor));
        let msgs = h.tcp.drain().await;
        let found: Vec<TcpMessage> = combat(&msgs).into_iter().cloned().collect();
        if !found.is_empty() {
            records = found;
            break;
        }
        h.clock.advance(Duration::from_millis(2100));
        h.ack();
    }
    // A lethal hit on 20 HP: the weapon's wear by the 20 HP that were left (trunc(sqrt(1.0)) = 1) as
    // s2c 0x34/0x00 (slot 6, equipment), then s2c 0x15/0x02 about the monster (scope 1, −20, HP 0,
    // its name, text type 0, registry 0), then s2c 0x06 (melee, the viewer, AIRep, the monster,
    // unlock 1).
    assert_eq!(records.len(), 3, "{records:?}");
    let TcpMessage::ItemDurabilityUpdateSelf(wear) = &records[0] else {
        panic!("{records:?}");
    };
    assert_eq!(
        (wear.slot_index, wear.durability, wear.slot_type),
        (6, 11_999, 2)
    );
    let TcpMessage::NameMessageHp2(hp) = &records[1] else {
        panic!("{records:?}");
    };
    assert_eq!(
        hp,
        &NameMessageHp2 {
            scope: 1,
            attached_value: -20,
            name: ro_protocol::text::AnsiString::from_ascii(MONSTER_NAME).unwrap(),
            event_flag: 0,
            actor_registry: 0,
            actor_id: actor,
            hp: 0,
        }
    );
    let TcpMessage::PlayerAttackEvent(event) = &records[2] else {
        panic!("{records:?}");
    };
    assert_eq!(
        (
            event.attack_kind,
            event.attacker_actor_id,
            event.target_registry,
            event.target_actor_id,
            event.is_unlock_value
        ),
        (1, viewer_actor, ReplicationType::AiRep, actor, 1)
    );
    assert!(!h.instance.npc(npc).unwrap().is_alive());
}

/// Review I-1 (`fad` §2.6, `fsd` §7.1): a missed swing still passes 0 through `GetMagicDamage`, and
/// the caller writes what the body returns, so the club's poison add-on lands on a miss: the
/// monster loses 83 (`fsd` §4.7 example 1, level 57, `PoisonDamage` 42), the club wears by it and
/// the viewer receives the HP record; no s2c 0x06 names the missed roll (registered guess).
#[tokio::test]
async fn a_miss_lands_the_weapons_elemental_add_on() {
    let (mut h, npc, _jobs) = viewer_and_monster(1500).await;
    {
        let viewer = h.instance.player_mut(h.viewer).unwrap();
        viewer.level = 57;
        viewer.unit.streams.a = FRandomStream::with_seed(0x1234_5678);
        viewer
            .inventory
            .place(
                ro_game::item::SlotRef::new(ro_game::item::Container::Equipment, 6).unwrap(),
                ro_game::item::ItemInstance::plain(
                    ro_util::ItemSerial(7_000_001),
                    ro_util::ItemId(super::seam::CLUB),
                    1,
                    12_000,
                ),
                false,
            )
            .unwrap();
        // The recalc of the equip writes the club's poison amount into its slot.
        let content = content_at(20, VIEWER)
            .item_def(super::seam::club())
            .build()
            .unwrap();
        viewer.refresh_stats(&content, 0).unwrap();
        // A NaN rate falls to the last row, where n 5836 of seed 0x12345678 fails (`fad` §4).
        viewer.derived.hit_rate = f32::NAN;
    }
    let actor = h.instance.npc(npc).unwrap().actor_id.get();
    h.send_tcp(attack_request(ReplicationType::AiRep, actor));
    let msgs = h.tcp.drain().await;
    // The level set above makes the stat recalc after the wear send the viewer's own HP (s2c
    // 0x08/0x00, Task 22); it is not part of this check.
    let records: Vec<&TcpMessage> = combat(&msgs)
        .into_iter()
        .filter(|m| !matches!(m, TcpMessage::PartyMemberHpUpdate(_)))
        .collect();
    assert_eq!(h.instance.npc(npc).unwrap().unit.health, 1500 - 83);
    // trunc(sqrt(83 × 0.05)) = 2 on the club; then the HP record; no attack event.
    assert_eq!(records.len(), 2, "{records:?}");
    let TcpMessage::ItemDurabilityUpdateSelf(wear) = records[0] else {
        panic!("{records:?}");
    };
    assert_eq!((wear.slot_index, wear.durability), (6, 12_000 - 2));
    let TcpMessage::NameMessageHp2(hp) = records[1] else {
        panic!("{records:?}");
    };
    assert_eq!(
        (hp.scope, hp.attached_value, hp.actor_id, hp.hp),
        (1, -83, actor, 1500 - 83)
    );
}

#[tokio::test]
async fn request_that_lands_no_hit_is_answered_with_nothing() {
    let (mut h, npc, _jobs) = viewer_and_monster(1500).await;
    let actor = h.instance.npc(npc).unwrap().actor_id.get();
    // Out of reach (30 m): the slot is used, nothing is sent.
    let far = VIEWER + Vec3::X * 3000.0;
    let yaw = h.instance.npc(npc).unwrap().unit.yaw_deg;
    h.instance.set_npc_motion(npc, far, yaw, None);
    h.send_tcp(attack_request(ReplicationType::AiRep, actor));
    assert!(combat(&h.tcp.drain().await).is_empty());
    // An unknown target, and a registry the world actors do not use.
    h.clock.advance(Duration::from_millis(2100));
    h.send_tcp(attack_request(ReplicationType::AiRep, 77_777));
    h.clock.advance(Duration::from_millis(2100));
    h.send_tcp(attack_request(ReplicationType::OtherRep, actor));
    assert!(combat(&h.tcp.drain().await).is_empty());
    assert_eq!(h.instance.npc(npc).unwrap().unit.health, 1500);
}

// covers: tcp:0x18:actor_state_flag_00 tcp:0x18:actor_state_flag_01 tcp:0x18:stand_up_request
// covers: tcp:0x18:actor_state_flag_broadcast
#[tokio::test]
async fn flag_record_is_echoed_with_the_same_flag_and_lands_no_hit() {
    let (mut h, npc, _jobs) = viewer_and_monster(1500).await;
    let viewer_actor = h.instance.player(h.viewer).unwrap().player.actor_id.get();
    for (msg, flag) in [
        (TcpMessage::ActorStateFlag01(ActorStateFlag01 {}), 1),
        (TcpMessage::ActorStateFlag00(ActorStateFlag00 {}), 0),
        (TcpMessage::StandUpRequest(StandUpRequest {}), 3),
        (TcpMessage::SitDownRequest(SitDownRequest {}), 2),
    ] {
        h.send_tcp(msg);
        let msgs = h.tcp.drain().await;
        let records = combat(&msgs);
        assert_eq!(
            records,
            [&TcpMessage::ActorStateFlagBroadcast(
                ActorStateFlagBroadcast {
                    state_flag: flag,
                    actor_id: viewer_actor,
                }
            )]
        );
    }
    assert_eq!(h.instance.npc(npc).unwrap().unit.health, 1500);
    let player = &h.instance.player(h.viewer).unwrap().player;
    assert_eq!(player.unit.combat.last_basic_hit_at, None);
}

// covers: tcp:0x08:party_member_hp_update
#[tokio::test]
async fn own_hp_and_mp_go_out_as_0x08() {
    let (mut h, npc, _jobs) = viewer_and_monster(1500).await;
    let viewer = UnitRef::Player(h.viewer);
    let viewer_actor = h.instance.player(h.viewer).unwrap().player.actor_id.get();
    let before = h.instance.player(h.viewer).unwrap().player.unit.health;
    // The monster swings until one lands (F7, guessed (HDKO)).
    let mut msgs = Vec::new();
    for _ in 0..6 {
        h.instance.apply(&mut vec![Effect::NpcAttack {
            npc,
            target: viewer,
        }]);
        h.ack();
        msgs = h.tcp.drain().await;
        if !combat(&msgs).is_empty() {
            break;
        }
    }
    let after = h.instance.player(h.viewer).unwrap().player.unit.health;
    assert!(after < before);
    let records = combat(&msgs);
    // About the own character: scope 0, the attacker's name, the change and the HP after; then the
    // own HP as 0x08/0x00.
    let TcpMessage::NameMessageHp2(own) = records[0] else {
        panic!("{records:?}");
    };
    assert_eq!(
        (
            own.scope,
            own.attached_value,
            own.hp,
            own.actor_id,
            own.event_flag
        ),
        (
            0,
            after - before,
            u32::try_from(after).unwrap(),
            viewer_actor,
            0
        )
    );
    assert_eq!(own.name.to_ascii(), Some(MONSTER_NAME));
    let TcpMessage::PartyMemberHpUpdate(update) = records[1] else {
        panic!("{records:?}");
    };
    assert_eq!(i64::from(update.hp), i64::from(after));
}

/// The montage records among `msgs` with their positions, in order.
fn montages(msgs: &[TcpMessage]) -> Vec<(usize, &AiPlayMontage)> {
    msgs.iter()
        .enumerate()
        .filter_map(|(i, m)| match m {
            TcpMessage::AiPlayMontage(montage) => Some((i, montage)),
            _ => None,
        })
        .collect()
}

/// The swings of the montage tests.
const SWINGS: usize = 30;

/// One swing of the monster `npc` on the viewer, applied as the AI's effect, and the records the
/// viewer read; the viewer is healed first, so it outlives every swing (a hit takes about 41 HP).
async fn swing(h: &mut Harness, npc: NpcKey) -> Vec<TcpMessage> {
    {
        let player = &mut h.instance.player_mut(h.viewer).unwrap().unit;
        player.max_health = 100_000;
        player.health = player.max_health;
    }
    let target = UnitRef::Player(h.viewer);
    h.instance
        .apply(&mut vec![Effect::NpcAttack { npc, target }]);
    h.ack();
    h.tcp.drain().await
}

// covers: tcp:0x26:ai_play_montage
#[tokio::test]
async fn every_monster_swing_plays_one_basic_attack_montage_before_its_hit() {
    // G-P3-70 (`docs/phase-3/task-g-p3-70-montage.md`, 352 official frames): each swing of a monster
    // sends one 16-byte s2c 0x26 to its observers (the viewer sees it): no skill location, the
    // monster's actor id, realm 1, montage type 5, an index drawn for the swing below the length of
    // its AttackMelee montage list (`npc-attack-montage-count.md`; three here, as Harpy and Manki);
    // it is cosmetic, before the hit's own records.
    let (mut h, npc, _jobs) = viewer_and_profiled_monster(1500, Some(standing(3))).await;
    let actor = h.instance.npc(npc).unwrap().actor_id.get();
    // The indices the body's montage stream gives, uniform over 0 ..= 2 (`RandRange(0, 2)`).
    let mut stream = h.instance.npc(npc).unwrap().montage_stream;
    let drawn: Vec<i32> = (0..SWINGS).map(|_| stream.rand_range(0, 2)).collect();
    let mut indices = Vec::new();
    let mut hits_after_their_montage = 0;
    for _ in 0..SWINGS {
        let msgs = swing(&mut h, npc).await;
        let found = montages(&msgs);
        assert_eq!(found.len(), 1, "one montage per swing: {msgs:?}");
        let (at, montage) = found[0];
        assert_eq!(
            (
                montage.has_skill_location,
                montage.actor_id,
                montage.actor_realm,
                montage.montage_type,
                montage.skill_id,
                montage.location_x,
            ),
            (false, actor, 1, 5, None, None)
        );
        assert!((0..=2).contains(&montage.montage_index), "{montage:?}");
        indices.push(montage.montage_index);
        if let Some(hit) = msgs
            .iter()
            .position(|m| matches!(m, TcpMessage::NameMessageHp2(_)))
        {
            assert!(at < hit, "the montage comes before the hit: {msgs:?}");
            hits_after_their_montage += 1;
        }
    }
    // Vacuum guards: every swing was seen, some of them landed, and the index is drawn (all three
    // values appear, and not as the cycle 0, 1, 2, 0, …).
    assert_eq!(indices.len(), SWINGS);
    assert!(hits_after_their_montage > 0);
    for index in 0..=2 {
        assert!(indices.contains(&index), "{indices:?}");
    }
    let cycle: Vec<i32> = (0..=2).cycle().take(SWINGS).collect();
    assert_ne!(indices, cycle);
    // The draws are the body's montage stream, one per swing, in order.
    assert_eq!(indices, drawn);
}

// covers: tcp:0x26:ai_play_montage
#[tokio::test]
async fn a_monster_of_one_montage_always_plays_index_zero() {
    // G-P3-70: a type whose AttackMelee list holds one montage (94 types: Chupabat, Wraith, the
    // Stalker) can only send index 0; the capture's 12 types seen only at index 0 are such types.
    let (mut h, npc, _jobs) = viewer_and_profiled_monster(1500, Some(standing(1))).await;
    let mut indices = Vec::new();
    for _ in 0..SWINGS {
        let msgs = swing(&mut h, npc).await;
        let found = montages(&msgs);
        assert_eq!(found.len(), 1, "one montage per swing: {msgs:?}");
        assert_eq!(found[0].1.montage_type, 5);
        indices.push(found[0].1.montage_index);
    }
    // Vacuum guard: every swing was seen.
    assert_eq!(indices, vec![0; SWINGS]);
}

// covers: tcp:0x26:ai_play_montage
#[tokio::test]
async fn a_monster_without_a_melee_montage_plays_none() {
    // G-P3-70: a type without a melee montage (230 types: the town NPCs and a few ranged-only
    // monsters; and a body without an AI profile) sends no s2c 0x26 for its swing, never an index
    // past its list; the swing itself still lands, and its montage stream is not drawn from.
    for profile in [Some(standing(0)), None] {
        let (mut h, npc, _jobs) = viewer_and_profiled_monster(1500, profile.clone()).await;
        let stream = h.instance.npc(npc).unwrap().montage_stream;
        let mut hits = 0;
        for _ in 0..SWINGS {
            let msgs = swing(&mut h, npc).await;
            assert!(montages(&msgs).is_empty(), "{profile:?}: {msgs:?}");
            hits += msgs
                .iter()
                .filter(|m| matches!(m, TcpMessage::NameMessageHp2(_)))
                .count();
        }
        // Vacuum guard: the swings happened and some landed.
        assert!(hits > 0, "{profile:?}");
        assert_eq!(h.instance.npc(npc).unwrap().montage_stream, stream);
    }
}

/// Two s2c 0x26 frames of the official session 2026-12-12 as the RE peer quotes them
/// (`docs/phase-3/task-g-p3-70-montage.md`): actor 0x175 index 2, and actor 0x3a7 index 0.
const MONTAGE_FRAMES: [(u64, i32, &str); 2] = [
    (0x175, 2, "26007501000000000000010502000000"),
    (0x3a7, 0, "2600a703000000000000010500000000"),
];

/// Lower-case hex of `bytes`.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// covers: tcp:0x26:ai_play_montage
#[tokio::test]
async fn a_monster_writes_its_swing_montage_as_the_official_frames() {
    // R-PROTO-8 golden: the monster's own writer (R-PROTO-6) gives the captured bytes, opcode first,
    // 16 bytes each.
    let (mut h, npc, _jobs) = viewer_and_monster(1500).await;
    let mut compared = 0;
    for (actor, variant, frame) in MONTAGE_FRAMES {
        let body = h.instance.npc_mut(npc).unwrap();
        body.actor_id = ActorId::new(actor).unwrap();
        let record = body.animation_record(NpcAnimationKind::BasicAttack { variant });
        let mut bytes = Vec::new();
        record.encode(&mut bytes).unwrap();
        assert_eq!(hex(&bytes), frame);
        assert_eq!(bytes.len(), 16);
        compared += 1;
    }
    // Vacuum guard: both quoted frames were compared.
    assert_eq!(compared, MONTAGE_FRAMES.len());
}
