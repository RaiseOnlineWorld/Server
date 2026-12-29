//! The scripted skills of a monster as the official recording of 2026-12-22 shows them on the Snowman (Phase
//! 4 Task 38c, `docs/phase-4/monster-skills.md` section 2b): the damage, the records and the calls.

use std::time::Duration;

use glam::Vec3;
use ro_content::MagicId;
use ro_game::effect::Effect;
use ro_game::magic::monster::{MonsterAim, MonsterCast, MonsterCastOrigin};
use ro_game::unit::UnitRef;
use ro_protocol::TcpMessage;
use ro_protocol::enums::UserStatus;
use ro_protocol::udp;

use crate::monsters::{CHARCOAL, SNOWBALL, skills, steps, turn, world};
use crate::wire::caster_and_monster;
use crate::world::HOME;

/// Observed (4 of 4 casts on the recording player): 23 or 24 of the 100 of `Snowball Explosion`, 20 of the 85 of
/// `Charcoal Throw`, then 2 every 2 s, each cast on its own. The player's resistance is not known; 80 gives
/// these and the curses' steps.
#[test]
fn the_snowmans_skills_hurt_as_observed() {
    for seed in 0..12 {
        let mut c = world();
        c.player_mut().derived.resistances.fire = 80;
        // The recorded player was a Rogue: no master passive of a priest takes 15 % of the hit.
        c.player_mut().skill_points[8] = 0;
        c.wait(Duration::from_millis(50 * seed));
        let p = c.p;
        let area = MonsterAim::Place {
            center: HOME,
            radius_cm: 3000,
        };
        let full = c.unit().health;
        turn(&mut c, SNOWBALL, area);
        let snowball = full - c.unit().health;
        assert!((23..=24).contains(&snowball), "{snowball}");
        let before = c.unit().health;
        turn(&mut c, CHARCOAL, MonsterAim::Unit(UnitRef::Player(p)));
        assert_eq!(before - c.unit().health, 20);
        assert_eq!(steps(&c), [2, 2]);
        assert!(!c.unit().is_frozen(c.w.clock_now()), "no stun");
    }
}

/// The records of a throw at the player (4 of 4 in the recording): s2c 0x14, the own HP, 0x08/0x03 `DOT`
/// inflicted, 0x25/0x01; no cast record. On the monster's channel `AIFlyAtack` with the skill, the player's
/// pawn and place, before the hit; an area calls `MultiCastAgreeAlanSkill` with its montage and one place, a
/// throw `MultiCastAgreModePlayAnim`.
// covers: rpc:NPC_C.AIFlyAtack rpc:NPC_C.MultiCastAgreeAlanSkill rpc:NPC_C.MultiCastAgreModePlayAnim
#[tokio::test]
async fn a_scripted_skill_is_shown_as_recorded() {
    use ro_protocol::rpcs::npc_c;
    let (mut h, npc, _jobs) = caster_and_monster(20_000, skills()).await;
    h.ack();
    let viewer = UnitRef::Player(h.viewer);
    let channel = h.channel_of(h.instance.npc(npc).unwrap().net.net_guid);
    let from = h.client.delivered.len();
    let place = Vec3::new(100.0, -200.0, 50.0);
    let shown = |magic, area| Effect::NpcSkillShown {
        npc,
        shown: ro_game::ai::ShownSkill {
            magic: MagicId(magic),
            animation: Some("/Game/Monster/Test/Attack.Attack".into()),
            area,
            mark: ro_content::GroundMark::default(),
        },
    };
    let mut effects = vec![
        shown(SNOWBALL, Some(place)),
        shown(CHARCOAL, None),
        Effect::NpcTurnCast {
            npc,
            cast: MonsterCast {
                magic: MagicId(CHARCOAL),
                aim: MonsterAim::Unit(viewer),
                origin: MonsterCastOrigin::Turn,
            },
        },
    ];
    h.instance.apply(&mut effects);
    h.update();
    h.ack();
    let areas: Vec<npc_c::MultiCastAgreeAlanSkillParams> = npc_calls(&h, from, channel);
    assert_eq!(areas.len(), 1);
    assert_eq!(areas[0].skill_id, Some(SNOWBALL));
    let places = areas[0].arena_location.as_ref().unwrap();
    assert_eq!(places.len(), 1);
    assert_eq!(
        (places[0].x, places[0].y, places[0].z),
        (100.0, -200.0, 50.0)
    );
    let montages: Vec<npc_c::MultiCastAgreModePlayAnimParams> = npc_calls(&h, from, channel);
    assert_eq!(montages.len(), 1);
    assert_eq!(montages[0].anim_montage, areas[0].tringer_anim, "one asset");
    assert_ne!(montages[0].anim_montage.as_ref().unwrap().net_guid, 0);
    let throws: Vec<npc_c::AiFlyAtackParams> = npc_calls(&h, from, channel);
    assert_eq!(throws.len(), 1);
    assert_eq!(throws[0].skill_id, Some(CHARCOAL));
    assert_eq!(throws[0].target_pawn, h.instance.pawn_ref(h.viewer));
    assert!(!throws[0].is_target_effect);
    let msgs = h.tcp.drain().await;
    let order: Vec<&str> = msgs
        .iter()
        .filter_map(|m| match m {
            TcpMessage::SkillCastPhaseBroadcast(_) => Some("0x19"),
            TcpMessage::AiPlayMontage(_) => Some("0x26"),
            TcpMessage::ActorSkillEffect(_) => Some("0x14"),
            TcpMessage::NameMessageHp2(_) => Some("0x15/0x02"),
            TcpMessage::PartyMemberStatusUpdate(r) => {
                assert_eq!(r.user_status_type, UserStatus::UserStatusDot);
                Some("0x08/0x03")
            }
            TcpMessage::MagicType3TimeDamageSelf(_) => Some("0x25"),
            _ => None,
        })
        .collect();
    assert_eq!(
        order,
        ["0x14", "0x15/0x02", "0x08/0x03", "0x25"],
        "{msgs:?}"
    );
}

/// P9-457 A3: an area whose row names a mark on the ground shows it after the area's call: a particle system
/// with `MultiCastAlanEmiter`, a Niagara system with `MultiCastAlanNiagra`, each with the asset and the area's
/// place. A throw shows no mark, and an area without one none (the test above: no such call).
// covers: rpc:NPC_C.MultiCastAlanEmiter rpc:NPC_C.MultiCastAlanNiagra
#[tokio::test]
async fn a_marked_area_shows_its_mark_on_the_ground() {
    use ro_protocol::rpcs::npc_c;
    let (mut h, npc, _jobs) = caster_and_monster(20_000, skills()).await;
    h.ack();
    let channel = h.channel_of(h.instance.npc(npc).unwrap().net.net_guid);
    let from = h.client.delivered.len();
    let place = Vec3::new(100.0, -200.0, 50.0);
    let marked = |area, particle: Option<&str>, niagara: Option<&str>| Effect::NpcSkillShown {
        npc,
        shown: ro_game::ai::ShownSkill {
            magic: MagicId(SNOWBALL),
            animation: None,
            area,
            mark: ro_content::GroundMark {
                particle: particle.map(Into::into),
                niagara: niagara.map(Into::into),
            },
        },
    };
    let fx = "/Game/Monster/Test/Mark.Mark";
    let glow = "/Game/Monster/Test/Glow.Glow";
    let mut effects = vec![
        marked(Some(place), Some(fx), None),
        marked(Some(place), None, Some(glow)),
        // A throw with a mark on its row: nothing on the ground.
        marked(None, Some(fx), Some(glow)),
    ];
    h.instance.apply(&mut effects);
    h.update();
    h.ack();
    let areas: Vec<npc_c::MultiCastAgreeAlanSkillParams> = npc_calls(&h, from, channel);
    assert_eq!(areas.len(), 2, "vacuum guard: both areas were shown");
    let at = |places: &Option<Vec<ro_protocol::ue::Vector>>| {
        let places = places.as_ref().unwrap();
        assert_eq!(places.len(), 1);
        (places[0].x, places[0].y, places[0].z)
    };
    let particles: Vec<npc_c::MultiCastAlanEmiterParams> = npc_calls(&h, from, channel);
    assert_eq!(particles.len(), 1);
    assert_eq!(at(&particles[0].arena_location), (100.0, -200.0, 50.0));
    let niagaras: Vec<npc_c::MultiCastAlanNiagraParams> = npc_calls(&h, from, channel);
    assert_eq!(niagaras.len(), 1);
    assert_eq!(at(&niagaras[0].arena_location), (100.0, -200.0, 50.0));
    let particle = particles[0].tringer_notityf_fx.clone().unwrap();
    let niagara = niagaras[0].tringer_notityf_fx.clone().unwrap();
    assert_ne!(particle.net_guid, 0);
    assert_ne!(niagara.net_guid, 0);
    assert_ne!(particle, niagara, "two assets");
}

/// The calls of `R` on the monster's channel since delivery `from`.
fn npc_calls<R: ro_protocol::rep::Rpc>(
    h: &crate::remote::Harness,
    from: usize,
    channel: u32,
) -> Vec<R> {
    h.client.delivered[from..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| crate::ue_client::items(d, &udp::NPC_C))
        .filter_map(|item| match item {
            crate::ue_client::Item::Rpc(name, params) if name == R::INFO.name => {
                Some(crate::ue_client::decode::<R>(&params))
            }
            _ => None,
        })
        .collect()
}

/// Two skills of one monster end each at its own next step, and their common status with the last.
#[test]
fn each_skill_of_a_dead_monster_ends_at_its_own_step() {
    let mut c = world();
    let p = c.p;
    turn(&mut c, CHARCOAL, MonsterAim::Unit(UnitRef::Player(p)));
    c.wait(Duration::from_secs(1));
    let area = MonsterAim::Place {
        center: HOME,
        radius_cm: 3000,
    };
    turn(&mut c, SNOWBALL, area);
    let npc = c.w.npc;
    c.w.apply(vec![Effect::Kill {
        unit: UnitRef::Npc(npc),
        killer: None,
    }]);
    let before = c.unit().health;
    c.wait(Duration::from_millis(1100));
    assert_eq!(steps(&c).len(), 1, "the area's step came first");
    c.wait(Duration::from_millis(1100));
    assert!(steps(&c).is_empty());
    assert_eq!(c.unit().health, before);
}
