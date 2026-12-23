//! A monster's death: the one death funnel of every damage path, the per-death latch, the reward
//! funnel once per body life with the loot owner of the damage list (D-4 as rewritten by F15), the
//! ledger kept until the respawn, and the wire (no `Destroyed` close; `NPC_C.DeathNotify`, 35 calls
//! in the official session 2026-12-12).

use std::time::Duration;

use ro_content::{MagicId, Nation};
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::npc::NpcKey;
use ro_game::unit::{Life, UnitRef};
use ro_protocol::rpcs::npc_c;

use super::{apply, content, harness, hit, later, npc_calls_since, other_player};
use crate::remote::{Harness, VIEWER};

/// The NPC's channel on the viewer's connection.
fn npc_channel(h: &Harness, npc: NpcKey) -> u32 {
    h.channel_of(h.instance.npc(npc).unwrap().net.net_guid)
}

/// Runs acknowledged ticks one second apart for `seconds`.
fn seconds(h: &mut Harness, seconds: u64) {
    for _ in 0..seconds {
        later(h, Duration::from_secs(1));
    }
}

// covers: rpc:NPC_C.DeathNotify
#[tokio::test]
async fn monster_death_sends_no_destroyed_close() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let viewer_id = h.viewer;
    let channel = npc_channel(&h, npc);
    let from = h.client.delivered.len();
    apply(
        &mut h,
        vec![hit(UnitRef::Player(viewer_id), UnitRef::Npc(npc), 1500)],
    );
    h.ack();
    assert!(!h.instance.npc(npc).unwrap().is_alive());
    // The death's multicast on the monster's channel, once, `NewHp` 0 (not sent).
    let notify: Vec<npc_c::DeathNotifyParams> = npc_calls_since(&h, from, channel);
    assert_eq!(notify, vec![npc_c::DeathNotifyParams { new_hp: None }]);
    // Through the corpse end and the respawn the channel stays open.
    seconds(&mut h, 26);
    assert!(h.instance.npc(npc).unwrap().is_alive(), "respawned");
    assert!(h.closes_since(channel, from).is_empty());
    assert_eq!(npc_channel(&h, npc), channel);
    assert_eq!(
        npc_calls_since::<npc_c::DeathNotifyParams>(&h, from, channel).len(),
        1
    );
}

#[tokio::test]
async fn monster_death_credits_the_loot_owner_once() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let viewer_id = h.viewer;
    let other = other_player(&mut h, VIEWER + glam::Vec3::Y * 200.0, Nation::Karus);
    // The other player deals more, the viewer the last hit: the loot owner is the top damager.
    apply(
        &mut h,
        vec![
            hit(UnitRef::Player(other), UnitRef::Npc(npc), 1000),
            hit(UnitRef::Player(viewer_id), UnitRef::Npc(npc), 500),
        ],
    );
    let credited = h.instance.npc(npc).unwrap().credited.expect("credited");
    assert_eq!(credited.owner, Some(other));
    // A second credit of the body life changes nothing.
    later(&mut h, Duration::from_secs(1));
    let template = h.instance.npc(npc).unwrap().template;
    apply(
        &mut h,
        vec![Effect::KillCredit {
            npc,
            template,
            owner: Some(viewer_id),
        }],
    );
    assert_eq!(h.instance.npc(npc).unwrap().credited, Some(credited));
}

#[tokio::test]
async fn second_kill_of_one_body_does_nothing() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let viewer_id = h.viewer;
    let channel = npc_channel(&h, npc);
    let from = h.client.delivered.len();
    apply(
        &mut h,
        vec![
            hit(UnitRef::Player(viewer_id), UnitRef::Npc(npc), 1500),
            hit(UnitRef::Player(viewer_id), UnitRef::Npc(npc), 1500),
            Effect::Kill {
                unit: UnitRef::Npc(npc),
                killer: None,
            },
        ],
    );
    let first = h.instance.npc(npc).unwrap().clone();
    later(&mut h, Duration::from_secs(1));
    apply(
        &mut h,
        vec![Effect::Kill {
            unit: UnitRef::Npc(npc),
            killer: Some(UnitRef::Player(viewer_id)),
        }],
    );
    h.ack();
    let after = h.instance.npc(npc).unwrap();
    assert_eq!(after.life, first.life, "the corpse time is stamped once");
    assert_eq!(after.credited, first.credited);
    assert_eq!(after.unit.life, first.unit.life);
    assert_eq!(
        npc_calls_since::<npc_c::DeathNotifyParams>(&h, from, channel).len(),
        1
    );
}

/// A basic swing, a skill, an over-time tick and a monster's hit all die through the one kill
/// apply: the body is a corpse (a player is dead), the funnel ran once, the multicast went once.
#[tokio::test]
async fn every_damage_path_ends_in_the_one_kill_apply() {
    for (kind, magic) in [
        (DamageKind::Basic, None),
        (
            DamageKind::Skill,
            Some(MagicId(crate::common::MAGIC_IDS[0])),
        ),
        (DamageKind::OverTime, None),
    ] {
        let (mut h, npc, _jobs) = harness(content(1500)).await;
        let viewer_id = h.viewer;
        let channel = npc_channel(&h, npc);
        let from = h.client.delivered.len();
        apply(
            &mut h,
            vec![Effect::Damage {
                from: UnitRef::Player(viewer_id),
                to: UnitRef::Npc(npc),
                amount: 1500,
                kind,
                magic,
            }],
        );
        h.ack();
        let body = h.instance.npc(npc).unwrap();
        assert!(!body.is_alive(), "{kind:?}");
        assert!(matches!(body.unit.life, Life::Dead { .. }), "{kind:?}");
        assert_eq!(
            body.credited.map(|c| c.owner),
            Some(Some(h.viewer)),
            "{kind:?}"
        );
        assert_eq!(
            npc_calls_since::<npc_c::DeathNotifyParams>(&h, from, channel).len(),
            1,
            "{kind:?}"
        );
    }
    // The monster's hit on a player.
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    super::kill_viewer(&mut h, npc);
    let viewer = h.instance.player(h.viewer).unwrap();
    assert!(matches!(viewer.player.unit.life, Life::Dead { .. }));
    assert_eq!(viewer.death().unwrap().killer, Some(UnitRef::Npc(npc)));
}

/// An over-time kill credits through the damage list: the slot owner's ticks are its damage.
#[tokio::test]
async fn over_time_kill_credits_the_slot_owner() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let viewer_id = h.viewer;
    let other = other_player(&mut h, VIEWER + glam::Vec3::Y * 200.0, Nation::Karus);
    let tick = |from| Effect::Damage {
        from,
        to: UnitRef::Npc(npc),
        amount: 600,
        kind: DamageKind::OverTime,
        magic: None,
    };
    apply(
        &mut h,
        vec![
            hit(UnitRef::Player(other), UnitRef::Npc(npc), 400),
            tick(UnitRef::Player(viewer_id)),
            tick(UnitRef::Player(viewer_id)),
        ],
    );
    assert!(!h.instance.npc(npc).unwrap().is_alive());
    let ledger = &h.instance.npc(npc).unwrap().ledger;
    assert_eq!(
        ledger.entry(UnitRef::Player(viewer_id)).map(|e| e.sum),
        Some(1100),
        "the ticks are the owner's damage (the second one up to the HP left)"
    );
    assert_eq!(
        h.instance.npc(npc).unwrap().credited.unwrap().owner,
        Some(h.viewer)
    );
}

#[tokio::test]
async fn ledger_survives_the_death_until_the_respawn() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let viewer_id = h.viewer;
    apply(
        &mut h,
        vec![hit(UnitRef::Player(viewer_id), UnitRef::Npc(npc), 1500)],
    );
    h.ack();
    let sum = |h: &Harness| {
        h.instance
            .npc(npc)
            .unwrap()
            .ledger
            .entry(UnitRef::Player(viewer_id))
            .map(|e| e.sum)
    };
    assert_eq!(sum(&h), Some(1500));
    // The corpse time (5 s) ends: the ledger stays.
    seconds(&mut h, 6);
    assert!(!h.instance.npc(npc).unwrap().is_alive());
    assert_eq!(sum(&h), Some(1500));
    // The respawn clears it, and the credit latch with it.
    seconds(&mut h, 20);
    let body = h.instance.npc(npc).unwrap();
    assert!(body.is_alive());
    assert!(body.ledger.is_empty());
    assert!(body.credited.is_none());
}
