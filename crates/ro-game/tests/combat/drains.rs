//! The drains of a hit on the instance (Phase 4 Task 12, review I-2 and I-3): a swing with a drain
//! weapon whose amounts come from the recalc, and the s2c 0x08/0x01 of every MP the leech and the burns
//! move (`MSpChange` `0x14577C690` sends it whenever the stored value changed).

use ro_content::MagicId;
use ro_game::combat::damage::{Leech, SideEffects};
use ro_game::combat::elemental::Drains;
use ro_game::combat::{DamageOutcome, HitBand};
use ro_game::effect::Effect;
use ro_game::random_stream::FRandomStream;
use ro_game::unit::UnitRef;
use ro_protocol::TcpMessage;
use ro_protocol::enums::ReplicationType;

use super::wire::viewer_and_monster;
use super::world::{attack_request, content_at};
use crate::remote::{Harness, VIEWER};

/// The MP of every s2c 0x08/0x01 among `msgs`, in order.
fn mana_records(msgs: &[TcpMessage]) -> Vec<u32> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::PartyMemberMpUpdate(update) => Some(update.mp),
            _ => None,
        })
        .collect()
}

/// A hit of 10 damage with the side effects `side`.
fn outcome(side: SideEffects) -> DamageOutcome {
    DamageOutcome {
        damage: 10,
        band: Some(HitBand::Normal),
        refusal: None,
        drains: Drains::default(),
        side,
        mage_magic: false,
    }
}

async fn land(h: &mut Harness, attacker: UnitRef, target: UnitRef, side: SideEffects) -> Vec<u32> {
    h.instance.apply(&mut vec![Effect::SkillHit {
        attacker,
        target,
        magic: MagicId(1),
        outcome: outcome(side),
        arrow: false,
    }]);
    h.ack();
    mana_records(&h.tcp.drain().await)
}

/// A club with HP drain 4 and MP drain 20: the swing gives its wielder 4 % of the damage as HP and 10 %
/// as MP (the limit 51 of the right hand), and the client hears both.
#[tokio::test]
async fn a_swing_with_a_drain_weapon_refills_its_wielder() {
    let (mut h, npc, _jobs) = viewer_and_monster(15_000).await;
    let mut club = super::seam::club();
    club.elemental.poison_damage = 0;
    club.elemental.health_drain = 4;
    club.elemental.mana_drain = 20;
    let content = content_at(20, VIEWER).item_def(club).build().unwrap();
    {
        let viewer = h.instance.player_mut(h.viewer).unwrap();
        viewer
            .inventory
            .place(
                crate::item_rows::equip_at(6),
                crate::item_rows::instance(7_000_001, &super::seam::club(), 12_000),
                false,
            )
            .unwrap();
        viewer.refresh_stats(&content, 0).unwrap();
        viewer.derived.total_hit = 511;
        viewer.unit.max_health = 5000;
        viewer.unit.health = 1000;
        viewer.unit.max_mana = 5000;
        viewer.unit.mana = 100;
        // Seed 0 rolls a success (`fad` §4).
        viewer.unit.streams.a = FRandomStream::with_seed(0);
    }
    let actor = h.instance.npc(npc).unwrap().actor_id.get();
    h.send_tcp(attack_request(ReplicationType::AiRep, actor));
    let msgs = h.tcp.drain().await;
    let dealt = 15_000 - h.instance.npc(npc).unwrap().unit.health;
    assert!(dealt > 100, "vacuum guard: the swing landed, {dealt}");
    let own_health: Vec<u32> = msgs
        .iter()
        .filter_map(|m| match m {
            TcpMessage::PartyMemberHpUpdate(update) => Some(update.hp),
            _ => None,
        })
        .collect();
    let healed = u32::try_from(1000 + dealt * 4 / 100).unwrap();
    let refilled = u32::try_from(100 + dealt * 10 / 100).unwrap();
    assert_eq!(own_health.first(), Some(&healed), "{own_health:?}");
    assert_eq!(mana_records(&msgs).first(), Some(&refilled));
}

/// The one-shot mana burn and the weapon's burn each tell the target its MP; a burn that moves nothing
/// tells nothing.
#[tokio::test]
async fn a_mana_burn_tells_its_target() {
    let (mut h, npc, _jobs) = viewer_and_monster(1500).await;
    let me = UnitRef::Player(h.viewer);
    {
        let viewer = h.instance.player_mut(h.viewer).unwrap();
        viewer.unit.max_health = 5000;
        viewer.unit.health = 5000;
        viewer.unit.mana = 15;
    }
    let side = SideEffects {
        mana_burn: Some(5),
        leech: Leech {
            target_mana: -7,
            ..Leech::default()
        },
        ..SideEffects::default()
    };
    assert_eq!(land(&mut h, UnitRef::Npc(npc), me, side).await, [10, 3]);
    assert_eq!(land(&mut h, UnitRef::Npc(npc), me, side).await, [0]);
    assert_eq!(h.instance.player(h.viewer).unwrap().player.unit.mana, 0);
}

/// The MP leech tells the attacker, up to its maximum only once.
#[tokio::test]
async fn a_mana_leech_tells_its_attacker() {
    let (mut h, npc, _jobs) = viewer_and_monster(1500).await;
    let me = UnitRef::Player(h.viewer);
    let full = {
        let viewer = h.instance.player_mut(h.viewer).unwrap();
        viewer.unit.mana = viewer.unit.max_mana - 4;
        u32::try_from(viewer.unit.max_mana).unwrap()
    };
    let side = SideEffects {
        leech: Leech {
            attacker_mana: 9,
            ..Leech::default()
        },
        ..SideEffects::default()
    };
    assert_eq!(land(&mut h, me, UnitRef::Npc(npc), side).await, [full]);
    let none: [u32; 0] = [];
    assert_eq!(land(&mut h, me, UnitRef::Npc(npc), side).await, none);
}
