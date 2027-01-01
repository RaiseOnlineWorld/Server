//! BATCH19 (controller decision 2026-12-31): a debug line per landing skill hit and per landing basic hit, with the
//! skill, the target's template, the band and the damage, so a report of low hits comes with numbers. The lines carry
//! unit references only, never an account or a character name.

use ro_content::MagicId;
use ro_game::combat::{DamageOutcome, HitBand, SwingHit};
use ro_game::effect::Effect;
use ro_game::unit::UnitRef;
use ro_util::Clock;

use super::log_lines::LogLines;
use super::wire::viewer_and_monster;
use super::world::{MAX_HEALTH, UNARMED, World, content};

fn outcome(damage: i32, band: HitBand) -> DamageOutcome {
    DamageOutcome {
        damage,
        band: Some(band),
        refusal: None,
        drains: ro_game::combat::elemental::Drains::default(),
        side: ro_game::combat::damage::SideEffects::default(),
        mage_magic: false,
    }
}

#[tokio::test]
async fn a_skill_hit_on_a_monster_is_logged_with_its_numbers() {
    let (mut h, npc, _jobs) = viewer_and_monster(15_000).await;
    let template = h.instance.npc(npc).unwrap().template.0;
    let logs = LogLines::default();
    let guard = logs.install();
    h.instance.apply(&mut vec![Effect::SkillHit {
        attacker: UnitRef::Player(h.viewer),
        target: UnitRef::Npc(npc),
        magic: MagicId(1),
        outcome: outcome(10, HitBand::Normal),
        arrow: false,
    }]);
    drop(guard);
    let npc_field = format!("target_npc=Some({template})");
    assert_eq!(
        logs.count(&[
            "skill hit",
            "magic_id=1",
            &npc_field,
            "band=Some(Normal)",
            "damage=10"
        ]),
        1
    );
}

#[test]
fn a_basic_hit_is_logged_with_its_numbers() {
    let mut w = World::new(content(MAX_HEALTH), 7);
    let p = w.add_player(1, 300.0);
    let q = w.add_player(2, 400.0);
    let streams = w.unit(UnitRef::Player(p)).streams;
    let swing = Effect::BasicSwing {
        attacker: p,
        target: Some(UnitRef::Player(q)),
        at: w.clock.now(),
        interval: UNARMED,
        hit: Some(SwingHit {
            outcome: outcome(7, HitBand::Success),
            streams,
            before: streams,
        }),
    };
    let logs = LogLines::default();
    let guard = logs.install();
    w.apply(vec![swing]);
    drop(guard);
    assert_eq!(
        logs.count(&[
            "basic hit",
            "target_npc=None",
            "band=Some(Success)",
            "damage=7"
        ]),
        1
    );
}
