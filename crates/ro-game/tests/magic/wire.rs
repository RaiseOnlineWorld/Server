//! The records of a cast on the wire, in the captured orders (`magst` §2.4): the viewer of a zone TCP
//! login, joined over UDP (harness `common/remote.rs`), a Paladin of level 82 with a monster 3 m
//! away. The records are compared by kind and order; their fields by value where the capture fixes
//! them (K12; `Sprint` 10 of 10, offline §1.3).

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;

use glam::Vec3;
use ro_content::{MagicBase, MagicEffect, Nation, PlayerClass};
use ro_game::effect::Effect;
use ro_game::instance::ActorIdRange;
use ro_game::item::{Container, Inventory, ItemInstance, SlotRef};
use ro_game::npc::{NpcConfig, NpcKey};
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::player::{AbnormalType, SkillShortcut};
use ro_game::unit::Faction;
use ro_game::zone::world_actors::ZoneSetup;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{MagicOpcodeBluePrint, ReplicationType, SkillFailedType};
use ro_protocol::tcp::{
    ActorSkillEffect, SendRemoveSkillLock, ServerPlayerMagicAttackArrowNoTarget,
    ServerPlayerMagicAttackArrowTargeted, SkillLockRemovedBroadcast,
};
use ro_protocol::{Dir, decode_tcp};
use ro_util::{Clock, ItemId, ItemSerial, ZoneId};
use tokio::sync::mpsc;

use crate::harness::{CASTING, every_skill, on_self, targeted};
use crate::remote::{Harness, VIEWER, tuning};
use crate::rows::{
    ARROW_ITEM, GREAT_HEALTH_POTION, HEALTH_POTION_ITEM, SPRINT_112, SUPERIOR_IMPACT,
};

/// The viewer as P82 with `skills` on its bar and a monster of `max_health` 3 m east.
pub(crate) async fn caster_and_monster(
    max_health: i32,
    skills: Vec<(MagicBase, Vec<MagicEffect>)>,
) -> (Harness, NpcKey, mpsc::Receiver<PersistJob>) {
    let mut builder = crate::world::content_at(max_health, VIEWER + Vec3::X * 300.0)
        .item_def(crate::harness::stackable(HEALTH_POTION_ITEM))
        .item_def(crate::harness::stackable(ARROW_ITEM));
    let ids: Vec<i32> = skills.iter().map(|s| s.0.magic_id.0).collect();
    for (base, rows) in skills {
        builder = builder.magic_def(base, rows);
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
    h.clock.advance(crate::world::FIRST_DELAY);
    h.update();
    {
        let p = h.instance.player_mut(h.viewer).unwrap();
        p.abnormal_type = AbnormalType::Normal;
        p.class = PlayerClass::Paladin;
        p.nation = Nation::Karus;
        p.unit.faction = Faction(Nation::Karus);
        p.level = 82;
        p.skill_points[5] = 50;
        p.skill_points[6] = 82;
        p.skill_points[8] = 10;
        p.unit.max_mana = 3336;
        p.unit.mana = 3336;
        p.derived.total_hit = 1332;
        p.skill_bar = ids
            .iter()
            .zip(0_u8..)
            .map(|(&skill, slot)| SkillShortcut {
                column: 0,
                slot,
                fill: [0, 0],
                skill,
            })
            .collect();
    }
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

/// The cast records among `msgs`, by kind, in order.
pub(crate) fn kinds(msgs: &[TcpMessage]) -> Vec<&'static str> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::SkillCastPhaseBroadcast(_) => Some("0x19"),
            TcpMessage::MagicAttackArrowApply(_) => Some("0x21"),
            TcpMessage::ActorSkillEffect(_) => Some("0x14"),
            TcpMessage::ItemDurabilityUpdateSelf(_) => Some("0x34"),
            TcpMessage::NameMessageHp2(_) => Some("0x15/0x02"),
            TcpMessage::MagicAttackResult(_) => Some("0x20"),
            TcpMessage::PartyMemberMpUpdate(_) => Some("0x08/0x01"),
            TcpMessage::PartyMemberHpUpdate(_) => Some("0x08/0x00"),
            TcpMessage::PlayerAttackEvent(_) => Some("0x06"),
            _ => None,
        })
        .collect()
}

/// An instant weapon skill that kills (K12: s2c 0x19 with a secondary target, 0x14, 0x34,
/// 0x15/0x02, 0x20, 0x08/0x01 in one frame): our records in that order, without 0x34 (the caster
/// wears no weapon here). The 0x14 names the monster and the skill, its `effect_flag` drawn from 0 to
/// 100 (G-P3-80, Task 25b).
// covers: tcp:0x19:skill_cast tcp:0x19:skill_cast_phase_broadcast tcp:0x20:magic_attack_result tcp:0x14:actor_skill_effect
#[tokio::test]
async fn weapon_skill_kill_frame_follows_the_captured_order() {
    let (mut h, npc, _jobs) = caster_and_monster(20, every_skill()).await;
    let actor = h.instance.npc(npc).unwrap().actor_id.get();
    h.send_tcp(TcpMessage::SkillCast(targeted(
        CASTING,
        SUPERIOR_IMPACT,
        actor,
    )));
    let msgs = h.tcp.drain().await;
    assert_eq!(
        kinds(&msgs),
        ["0x19", "0x14", "0x15/0x02", "0x20", "0x08/0x01"],
        "{msgs:?}"
    );
    let effect = skill_effects(&msgs);
    assert_eq!(effect.len(), 1);
    assert_eq!(effect[0].actor_id, actor);
    assert_eq!(effect[0].actor_type, ReplicationType::AiRep);
    assert_eq!(effect[0].skill_or_item_instance_id, SUPERIOR_IMPACT as u32);
    assert!(effect[0].effect_flag <= 100);
    let TcpMessage::SkillCastPhaseBroadcast(phase) = msgs
        .iter()
        .find(|m| matches!(m, TcpMessage::SkillCastPhaseBroadcast(_)))
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(phase.phase, MagicOpcodeBluePrint::MagicCasting);
    assert_eq!(phase.has_secondary_target, 1);
    assert_eq!(phase.secondary_target_actor_id, Some(actor));
    assert_eq!(
        (phase.location_x, phase.location_y, phase.location_z),
        (0.0, 0.0, 0.0)
    );
    let TcpMessage::MagicAttackResult(result) = msgs
        .iter()
        .find(|m| matches!(m, TcpMessage::MagicAttackResult(_)))
        .unwrap()
    else {
        panic!()
    };
    assert!(result.is_success);
    assert_eq!(result.skill_no, SUPERIOR_IMPACT);
    let TcpMessage::PartyMemberMpUpdate(mp) = msgs.last().unwrap() else {
        panic!()
    };
    assert_eq!(mp.mp, 3336 - 280, "Msp, after the result");
    assert!(!h.instance.npc(npc).unwrap().is_alive());
}

/// An instant self buff (`Sprint`, 10 of 10: s2c 0x19 phase 1 → 0x08/0x01 → 0x13/0x02 → 0x23 →
/// 0x20): the cast's own records (the buff's 0x13/0x02 and 0x23 are Task 28's, checked in their
/// place by `ro-game::buffs` `a_buff_landing_follows_the_captured_order`).
#[tokio::test]
async fn buff_cast_records_follow_the_captured_order() {
    let (mut h, _npc, _jobs) = caster_and_monster(20_000, every_skill()).await;
    h.send_tcp(TcpMessage::SkillCast(on_self(CASTING, SPRINT_112)));
    let msgs = h.tcp.drain().await;
    assert_eq!(kinds(&msgs), ["0x19", "0x08/0x01", "0x20"], "{msgs:?}");
    let TcpMessage::SkillCastPhaseBroadcast(phase) = &msgs
        .iter()
        .find(|m| matches!(m, TcpMessage::SkillCastPhaseBroadcast(_)))
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(phase.has_secondary_target, 2, "a self cast");
    let TcpMessage::PartyMemberMpUpdate(mp) = msgs
        .iter()
        .find(|m| matches!(m, TcpMessage::PartyMemberMpUpdate(_)))
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(mp.mp, 3336 - 2, "Sprint's Msp 2, as captured");
}

/// A landing the apply-time judge refuses (its last piece went in the same tick, as by a sale or a
/// destroy) is answered by one s2c 0x20 `is_success` 0, `failed_type` 0, with no s2c 0x19 and no MP
/// record; the potion's MP cost is not charged (re-review n-5).
#[tokio::test]
async fn an_apply_time_refusal_is_one_s2c_0x20() {
    let (mut base, effects) = crate::rows::great_health_potion();
    base.mana_cost = 30;
    let mut skills = every_skill();
    skills.retain(|(b, _)| b.magic_id.0 != GREAT_HEALTH_POTION);
    skills.push((base, effects));
    let (mut h, _npc, _jobs) = caster_and_monster(20_000, skills).await;
    {
        let p = h.instance.player_mut(h.viewer).unwrap();
        p.unit.max_health = 4154;
        p.unit.health = 1000;
        p.inventory
            .place(
                SlotRef::new(Container::Inventory, 0).unwrap(),
                ItemInstance::plain(ItemSerial(9_000_001), ItemId(HEALTH_POTION_ITEM), 1, 0),
                true,
            )
            .unwrap();
    }
    let mut effects = {
        let view = h.instance.view();
        let placed = h.instance.player(h.viewer).unwrap();
        ro_game::magic::on_cast(
            &view,
            h.viewer,
            placed,
            &on_self(CASTING, GREAT_HEALTH_POTION),
            h.clock.now(),
        )
    };
    assert!(
        effects.iter().any(|e| matches!(e, Effect::CastLanding(_))),
        "vacuum guard: compute lands"
    );
    // The piece goes before the landing applies.
    h.instance.player_mut(h.viewer).unwrap().inventory = Inventory::new();
    h.instance.apply(&mut effects);
    h.tick();
    let msgs = h.tcp.drain().await;
    assert_eq!(kinds(&msgs), ["0x20"], "{msgs:?}");
    let Some(TcpMessage::MagicAttackResult(result)) = msgs
        .iter()
        .find(|m| matches!(m, TcpMessage::MagicAttackResult(_)))
    else {
        panic!()
    };
    assert!(!result.is_success);
    assert_eq!(result.failed_type, SkillFailedType::UnknowFailed);
    assert_eq!(result.skill_no, GREAT_HEALTH_POTION);
    let p = &h.instance.player(h.viewer).unwrap().player;
    assert_eq!(p.unit.mana, 3336, "no MP");
    assert_eq!(p.unit.health, 1000, "no heal");
}

/// The s2c 0x14 records among `msgs`.
fn skill_effects(msgs: &[TcpMessage]) -> Vec<ActorSkillEffect> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::ActorSkillEffect(e) => Some(e.clone()),
            _ => None,
        })
        .collect()
}

/// Places `amount` pieces of `item` in the viewer's inventory slot `index`.
pub(crate) fn give(h: &mut Harness, index: u16, item: i32, amount: u32, serial: i64) {
    h.instance
        .player_mut(h.viewer)
        .unwrap()
        .inventory
        .place(
            SlotRef::new(Container::Inventory, index).unwrap(),
            ItemInstance::plain(ItemSerial(serial), ItemId(item), amount, 0),
            true,
        )
        .unwrap();
}

/// The arrow skill of the wire tests: three arrows that never miss, 35 MP, a 5 s cooldown.
const VOLLEY: i32 = 30_900_031;

/// An arrow skill on the wire (R3-06; `official-session-mining.md` §13: one s2c 0x21 per cast, then
/// one s2c 0x14 per landed arrow): the open answers s2c 0x19 phase 1; the release (c2s 0x21/0x01)
/// answers s2c 0x21 with the caster, the skill and the target, the MP record and s2c 0x20; the next
/// tick lands the three arrows, each an s2c 0x14 on the monster before its HP record.
// covers: tcp:0x21:server_player_magic_attack_arrow_targeted tcp:0x21:magic_attack_arrow_apply tcp:0x14:actor_skill_effect
#[tokio::test]
async fn an_arrow_release_follows_the_captured_order() {
    let skills = vec![crate::rows::paladin_arrow(VOLLEY, 3, 100, 35, 5.0)];
    let (mut h, npc, _jobs) = caster_and_monster(1_000_000, skills).await;
    give(&mut h, 0, ARROW_ITEM, 10, 9_000_002);
    let actor = h.instance.npc(npc).unwrap().actor_id.get();
    let own = h.instance.player(h.viewer).unwrap().player.actor_id.get();
    h.send_tcp(TcpMessage::SkillCast(targeted(CASTING, VOLLEY, actor)));
    assert_eq!(kinds(&h.tcp.drain().await), ["0x19"], "the open");
    h.clock.advance(std::time::Duration::from_millis(1300));
    h.send_tcp(TcpMessage::ServerPlayerMagicAttackArrowTargeted(
        ServerPlayerMagicAttackArrowTargeted {
            skill_id: VOLLEY,
            target_actor_id: actor,
            target_realm: ReplicationType::AiRep,
        },
    ));
    let msgs = h.tcp.drain().await;
    assert_eq!(kinds(&msgs), ["0x21", "0x08/0x01", "0x20"], "{msgs:?}");
    let Some(TcpMessage::MagicAttackArrowApply(apply)) = msgs
        .iter()
        .find(|m| matches!(m, TcpMessage::MagicAttackArrowApply(_)))
    else {
        panic!()
    };
    assert_eq!(apply.caster_realm, ReplicationType::PlayerRep);
    assert_eq!(apply.caster_actor_id, own);
    assert_eq!(apply.skill_id, VOLLEY);
    assert!(apply.has_target);
    assert_eq!(apply.target_realm, Some(ReplicationType::AiRep));
    assert_eq!(apply.target_actor_id, Some(actor));
    h.tick();
    let msgs = h.tcp.drain().await;
    assert_eq!(
        kinds(&msgs),
        [
            "0x14",
            "0x15/0x02",
            "0x14",
            "0x15/0x02",
            "0x14",
            "0x15/0x02"
        ],
        "one 0x14 per landed arrow: {msgs:?}"
    );
    for effect in skill_effects(&msgs) {
        assert_eq!(effect.actor_id, actor);
        assert_eq!(effect.skill_or_item_instance_id, VOLLEY as u32);
    }
    h.tick();
    assert!(
        kinds(&h.tcp.drain().await).is_empty(),
        "a volley lands once"
    );
}

/// A release without a target (c2s 0x21/0x02) answers s2c 0x21 without a target, the MP record and
/// s2c 0x20; nothing lands.
// covers: tcp:0x21:server_player_magic_attack_arrow_no_target tcp:0x21:magic_attack_arrow_apply
#[tokio::test]
async fn an_arrow_release_without_a_target_lands_nothing() {
    let skills = vec![crate::rows::paladin_arrow(VOLLEY, 3, 100, 35, 5.0)];
    let (mut h, npc, _jobs) = caster_and_monster(1_000_000, skills).await;
    give(&mut h, 0, ARROW_ITEM, 10, 9_000_002);
    let actor = h.instance.npc(npc).unwrap().actor_id.get();
    h.send_tcp(TcpMessage::SkillCast(targeted(CASTING, VOLLEY, actor)));
    let _ = h.tcp.drain().await;
    h.clock.advance(std::time::Duration::from_millis(1300));
    h.send_tcp(TcpMessage::ServerPlayerMagicAttackArrowNoTarget(
        ServerPlayerMagicAttackArrowNoTarget { skill_id: VOLLEY },
    ));
    let msgs = h.tcp.drain().await;
    assert_eq!(kinds(&msgs), ["0x21", "0x08/0x01", "0x20"], "{msgs:?}");
    let Some(TcpMessage::MagicAttackArrowApply(apply)) = msgs
        .iter()
        .find(|m| matches!(m, TcpMessage::MagicAttackArrowApply(_)))
    else {
        panic!()
    };
    assert!(!apply.has_target);
    assert_eq!(apply.target_actor_id, None);
    h.tick();
    assert!(kinds(&h.tcp.drain().await).is_empty(), "nothing lands");
    assert_eq!(h.instance.npc(npc).unwrap().unit.health, 1_000_000);
}

/// A potion heals with its s2c 0x14 before its HP records (the official session's potions: 0x19,
/// 0x14, 0x15/0x02, 0x08/0x00, then the result).
// covers: tcp:0x14:actor_skill_effect
#[tokio::test]
async fn a_potion_heal_sends_its_effect_before_its_hp_records() {
    let (mut h, _npc, _jobs) = caster_and_monster(20_000, every_skill()).await;
    {
        let p = h.instance.player_mut(h.viewer).unwrap();
        p.unit.max_health = 4154;
        p.unit.health = 1000;
    }
    give(&mut h, 0, HEALTH_POTION_ITEM, 1, 9_000_001);
    let own = h.instance.player(h.viewer).unwrap().player.actor_id.get();
    h.send_tcp(TcpMessage::SkillCast(on_self(CASTING, GREAT_HEALTH_POTION)));
    let msgs = h.tcp.drain().await;
    assert_eq!(
        kinds(&msgs),
        ["0x19", "0x14", "0x15/0x02", "0x08/0x00", "0x20"],
        "{msgs:?}"
    );
    let effect = skill_effects(&msgs);
    assert_eq!(effect[0].actor_id, own);
    assert_eq!(effect[0].actor_type, ReplicationType::PlayerRep);
    assert_eq!(
        effect[0].skill_or_item_instance_id,
        GREAT_HEALTH_POTION as u32
    );
}

/// The `effect_flag` of s2c 0x14 is drawn per record over 0 to 100 (the 488 records of the official
/// session spread uniformly, both ends seen, for each of its 19 skills; G-P3-80): 60 heals carry
/// values in that range, many of them different.
#[tokio::test]
async fn effect_flags_are_drawn_over_0_to_100() {
    let id = 30_900_032;
    let heal = (
        crate::rows::base(
            id,
            1125,
            1,
            0,
            0,
            0.0,
            0.0,
            25.0,
            ro_protocol::enums::SkillMoral::MoralSelf,
            (3, 0),
            100,
            9,
        ),
        vec![crate::rows::vital(id, 1, 1, 0, 0, 0, 0)],
    );
    let (mut h, _npc, _jobs) = caster_and_monster(20_000, vec![heal]).await;
    {
        let p = h.instance.player_mut(h.viewer).unwrap();
        p.unit.max_health = 100_000;
        p.unit.health = 1000;
    }
    let mut flags = Vec::new();
    for _ in 0..60 {
        h.send_tcp(TcpMessage::SkillCast(on_self(CASTING, id)));
        flags.extend(
            skill_effects(&h.tcp.drain().await)
                .into_iter()
                .map(|e| e.effect_flag),
        );
    }
    assert_eq!(flags.len(), 60, "one 0x14 per heal");
    assert!(flags.iter().all(|&f| f <= 100), "{flags:?}");
    let mut distinct = flags.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert!(distinct.len() >= 20, "drawn, not one value: {distinct:?}");
}

/// A missed arrow sends nothing (R3-06: a miss has no record; §13: one s2c 0x14 per **landed**
/// arrow): three arrows of `Hitrate` 0 (the fixed roll misses unless it draws 0) land as many s2c 0x14
/// as HP records, and the monster keeps the HP they did not take.
#[tokio::test]
async fn a_missed_arrow_sends_nothing() {
    let skills = vec![crate::rows::paladin_arrow(VOLLEY, 3, 0, 35, 5.0)];
    let (mut h, npc, _jobs) = caster_and_monster(1_000_000, skills).await;
    give(&mut h, 0, ARROW_ITEM, 10, 9_000_002);
    let actor = h.instance.npc(npc).unwrap().actor_id.get();
    h.send_tcp(TcpMessage::SkillCast(targeted(CASTING, VOLLEY, actor)));
    h.clock.advance(std::time::Duration::from_millis(1300));
    h.send_tcp(TcpMessage::ServerPlayerMagicAttackArrowTargeted(
        ServerPlayerMagicAttackArrowTargeted {
            skill_id: VOLLEY,
            target_actor_id: actor,
            target_realm: ReplicationType::AiRep,
        },
    ));
    let paid = kinds(&h.tcp.drain().await);
    assert!(paid.contains(&"0x21"), "vacuum guard: released: {paid:?}");
    h.tick();
    let landed = kinds(&h.tcp.drain().await);
    let effects = landed.iter().filter(|k| **k == "0x14").count();
    let hits = landed.iter().filter(|k| **k == "0x15/0x02").count();
    assert_eq!(effects, hits, "one 0x14 per landed arrow: {landed:?}");
    assert!(hits < 3, "vacuum guard: an arrow missed: {landed:?}");
    assert!(
        h.instance
            .player(h.viewer)
            .unwrap()
            .player
            .unit
            .combat
            .arrows
            .is_empty(),
        "the misses consumed their records"
    );
}

/// The s2c 0x16 records among `msgs`.
fn lock_removals(msgs: &[TcpMessage]) -> Vec<&SkillLockRemovedBroadcast> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::SkillLockRemovedBroadcast(r) => Some(r),
            _ => None,
        })
        .collect()
}

/// A released skill lock (c2s 0x16) is told to the player and everyone that sees it, as the official
/// server did for all ten of the session 2026-12-12 (e.g. frames 105554 -> 105561): without it an
/// observer's copy of the caster stays in the cast animation. A release that names no skill (0) is
/// told too (96 captured records carry 0); one of a skill that is not open any more is not (frame
/// 7790 of full-proxy-20261206-190608: the skill landed).
// covers: tcp:0x16:send_remove_skill_lock tcp:0x16:skill_lock_removed_broadcast
#[tokio::test]
async fn a_released_skill_lock_is_told_to_the_caster_and_its_observers() {
    let (mut h, _, _jobs) = caster_and_monster(20_000, vec![crate::rows::healing_spring()]).await;
    let mut other = h.zone_login("observer", VIEWER + Vec3::Y * 200.0).await;
    let id = h.instance.player_id(other.character).unwrap();
    h.instance.set_view_ready(id);
    h.update();
    let _ = (h.tcp.drain().await, other.tcp.drain().await);
    let skill = u32::try_from(crate::rows::HEALING_SPRING).unwrap();
    let release = |skill_id| TcpMessage::SendRemoveSkillLock(SendRemoveSkillLock { skill_id });
    h.send_tcp(TcpMessage::SkillCast(on_self(
        CASTING,
        crate::rows::HEALING_SPRING,
    )));
    let open = |h: &Harness| {
        let placed = h.instance.player(h.viewer).unwrap();
        placed.player.unit.combat.open_cast.is_some()
    };
    assert!(open(&h), "vacuum guard: the cast bar runs");
    h.send_tcp(release(skill));
    assert!(open(&h), "its landing may be on the way (tests `rest`)");
    let actor_id = h.instance.player(h.viewer).unwrap().player.actor_id.get();
    let told = |skill_id| SkillLockRemovedBroadcast {
        actor_id,
        actor_type: ReplicationType::PlayerRep,
        skill_id,
    };
    assert_eq!(lock_removals(&h.tcp.drain().await), [&told(skill)]);
    assert_eq!(lock_removals(&other.tcp.drain().await), [&told(skill)]);
    // Released before: not told again. No skill named: told.
    h.send_tcp(release(skill));
    h.send_tcp(release(0));
    assert_eq!(lock_removals(&h.tcp.drain().await), [&told(0)]);
    assert_eq!(lock_removals(&other.tcp.drain().await), [&told(0)]);
    // R-PROTO-8: the record's bytes ([0x16][u64 actor][u8 registry][u32 skill]).
    let msg = TcpMessage::SkillLockRemovedBroadcast(told(skill));
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    let mut expected = vec![0x16];
    expected.extend(actor_id.to_le_bytes());
    expected.push(0);
    expected.extend(skill.to_le_bytes());
    assert_eq!(bytes, expected);
    assert_eq!(decode_tcp(Dir::S2C, &bytes).unwrap(), msg);
    assert!(decode_tcp(Dir::S2C, &bytes[..13]).is_err(), "short");
    bytes.push(0);
    assert!(decode_tcp(Dir::S2C, &bytes).is_err(), "long");
}
