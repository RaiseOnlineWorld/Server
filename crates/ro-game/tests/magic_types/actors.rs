//! Type 18 (`magst` §3.10): a placed actor lives until its deadline, inherits its owner's side,
//! takes no id of the spawned NPCs' range while no record carries it (fix round 1 I-1, G-P3-135) and
//! respects the caster's live cap; an emote lands without an effect; a mount or pet skill without its
//! registered entry is refused (the rest is `tests/animals`, Phase 4 Task 13), the monster summon is not
//! built; action 255, `Mark the Weakling`, marks the weakest enemy for the caster alone (K344).

use std::time::Duration;

use glam::Vec3;
use ro_content::{ActorShape, MagicId, Nation};
use ro_game::effect::Effect;
use ro_game::magic::type18::{
    ActorKind, PLACED_ACTOR_MAX_LIVE_PER_CASTER, PlannedActor, SKILL_ACTOR_RADIUS_UNIT_CM,
};
use ro_game::player::AbnormalType;
use ro_game::unit::{Faction, UnitRef};

use crate::harness::{CASTING, Types, at_point, capture_logs, flatten, lands, on_self, result_of};
use crate::rows;

/// The number of ids of the spawned NPCs' range of the tests' instance (K148: 1024..=4095).
const SPAWNED_ID_COUNT: usize = 3072;

#[test]
fn placed_actor_skills_without_their_numbers_are_refused() {
    // Fix round 2 (review m-3, controller ruling), SK-1: no row holds what `Aura`'s actor does (no
    // effect skill, no gate; G-P3-135), so its cast is refused before any charge
    // (`skill_actors.rs` has the built kinds).
    let mut t = Types::new(vec![rows::aura()], None);
    let point = t.w.monster().unit.position + Vec3::Y * 200.0;
    let cast = at_point(CASTING, rows::AURA, point);
    let effects = t.judge(&cast);
    assert!(matches!(result_of(&effects), Some(Some(_))), "refused");
    assert!(
        !effects.iter().any(|e| matches!(e, Effect::OpenCast { .. })),
        "no cast opens"
    );
    let mana = t.me().mana;
    let (logs, guard) = capture_logs();
    t.cast_bar(cast, Duration::from_millis(1500));
    drop(guard);
    assert!(logs.text().contains("placed_actor_without_its_numbers"));
    assert_eq!(t.me().mana, mana, "no MP");
    assert!(t.me().combat.cooldowns.is_empty(), "no cooldown");
    assert_eq!(t.w.instance.view().skill_actors().iter().count(), 0);
}

#[test]
fn placed_actor_despawns_at_its_deadline_and_respects_the_live_cap() {
    // The placement behind the gate: its deadline, its owner's side and the live cap.
    let mut t = Types::new(vec![rows::aura()], None);
    let me = UnitRef::Player(t.p);
    let point = t.w.monster().unit.position + Vec3::Y * 200.0;
    let planned = PlannedActor {
        magic: MagicId(rows::AURA),
        action_id: 300_506,
        position: point,
        despawn_at: t.now() + Duration::from_secs(10),
        faction: Faction(Nation::Karus),
        kind: ActorKind::Field {
            effect: MagicId(rows::AURA),
            trail: false,
        },
        shape: ActorShape::Sphere {
            radius_cm: SKILL_ACTOR_RADIUS_UNIT_CM,
        },
        yaw_deg: 0.0,
    };
    t.w.apply(vec![Effect::PlaceSkillActor {
        owner: me,
        actor: planned,
    }]);
    let live: Vec<_> = t.w.instance.view().skill_actors().iter().cloned().collect();
    assert_eq!(live.len(), 1, "the aura stands");
    assert_eq!(live[0].owner, me);
    assert_eq!(live[0].actor, planned);
    // Its deadline removes it, not a tick before.
    t.w.run(Duration::from_millis(9_900));
    assert_eq!(t.w.instance.view().skill_actors().live_of(me), 1);
    t.w.run(Duration::from_millis(200));
    assert_eq!(
        t.w.instance.view().skill_actors().live_of(me),
        0,
        "despawned"
    );
    // The live cap: the caster holds at most five; a sixth is not placed.
    let planned = PlannedActor {
        despawn_at: t.now() + Duration::from_secs(60),
        ..planned
    };
    for _ in 0..=PLACED_ACTOR_MAX_LIVE_PER_CASTER {
        t.w.apply(vec![Effect::PlaceSkillActor {
            owner: me,
            actor: planned,
        }]);
    }
    assert_eq!(
        t.w.instance.view().skill_actors().live_of(me),
        PLACED_ACTOR_MAX_LIVE_PER_CASTER
    );
}

#[test]
fn placed_actors_take_no_id_of_the_spawned_range() {
    // Review I-1: placing and removing more actors than the spawned NPCs' range holds leaves its
    // allocator untouched, so a later spawned body (a boss's delayed first spawn) still gets an id.
    let mut t = Types::new(vec![rows::aura()], None);
    let me = UnitRef::Player(t.p);
    let next = t.w.instance.spawns().next_actor_id();
    assert!(next.is_some(), "the set-up leaves ids");
    let planned = PlannedActor {
        magic: MagicId(rows::AURA),
        action_id: 300_506,
        position: t.me().position,
        despawn_at: t.now() + Duration::from_secs(60),
        faction: Faction(Nation::Karus),
        kind: ActorKind::Field {
            effect: MagicId(rows::AURA),
            trail: false,
        },
        shape: ActorShape::Sphere {
            radius_cm: SKILL_ACTOR_RADIUS_UNIT_CM,
        },
        yaw_deg: 0.0,
    };
    for _ in 0..=SPAWNED_ID_COUNT {
        t.w.apply(vec![Effect::PlaceSkillActor {
            owner: me,
            actor: planned,
        }]);
        let id =
            t.w.instance
                .view()
                .skill_actors()
                .iter()
                .next()
                .map(|a| a.id);
        let id = id.expect("the actor stands");
        t.w.apply(vec![Effect::RemoveSkillActor { id }]);
        assert_eq!(t.w.instance.view().skill_actors().live_of(me), 0);
    }
    assert_eq!(
        t.w.instance.spawns().next_actor_id(),
        next,
        "the spawned NPCs' allocator is untouched"
    );
}

// covers-skill: emote
#[test]
fn mount_and_pet_skills_without_their_entry_and_the_summon_are_refused() {
    // Phase 4 Task 13: a mount or pet skill lands only for a caster that registered its item
    // (`tests/animals`); without it the landing refuses. The monster summon stays unbuilt.
    let mut t = Types::new(
        vec![
            rows::dino_mount(),
            rows::rae_pet(),
            rows::monster_summon(),
            rows::anim_83(),
        ],
        None,
    );
    for skill in [
        rows::DINO_MOUNT,
        rows::RAE_PET,
        rows::ANIM_83,
        rows::MONSTER_SUMMON,
    ] {
        let effects = t.judge(&on_self(CASTING, skill));
        assert!(
            matches!(result_of(&effects), Some(Some(_))),
            "{skill} refused"
        );
    }
    assert!(
        !lands(&t.judge(&on_self(CASTING, rows::MONSTER_SUMMON))),
        "the summon lands nothing"
    );
    let (logs, _guard) = capture_logs();
    for skill in [
        rows::DINO_MOUNT,
        rows::RAE_PET,
        rows::ANIM_83,
        rows::MONSTER_SUMMON,
    ] {
        t.send(on_self(CASTING, skill));
    }
    let text = logs.text();
    assert_eq!(text.matches("no_entry").count(), 3);
    assert_eq!(text.matches("monster_summon_not_built").count(), 1);
    assert!(t.me().combat.cooldowns.is_empty(), "nothing charged");
    assert_eq!(t.player(t.p).activity.mount_item, 0);
    // An emote whose item is registered lands: `ro-game::animals`.
}

/// K344 (guessed): `Mark the Weakling` (type 18 action 255) picks the enemy player with the lowest physical defence
/// within 20 m of the caster and shows the mark (its target effect) to the caster alone; without an enemy there it
/// is refused before any charge.
// covers-skill: action-255
#[test]
fn mark_the_weakling_marks_the_weakest_enemy_near_the_caster_for_it_alone() {
    let mut t = Types::new(vec![rows::mark_the_weakling()], None);
    // The skill of the Rogue master (class 108), level 75 and 15 master points: the caster is of its class.
    t.as_class_of(rows::MARK_WEAKLING_PAGE);
    let effects = t.judge(&on_self(CASTING, rows::MARK_WEAKLING));
    assert!(
        matches!(result_of(&effects), Some(Some(_))),
        "no enemy within 20 m: refused"
    );
    let strong = t.enemy(41, 300.0);
    let weak = t.enemy(42, 600.0);
    let far = t.enemy(43, 5_000.0);
    let friend = t.friend(44, 400.0);
    // Out of their spawn protection: a blinking player is no one's target.
    for (id, defense) in [(strong, 500), (weak, 100), (far, 10), (friend, 1)] {
        t.player_mut(id).combat.defense = defense;
        t.player_mut(id).abnormal_type = AbnormalType::Normal;
    }
    let effects = flatten(&t.judge(&on_self(CASTING, rows::MARK_WEAKLING)));
    // With an enemy near the cast is taken: the refusal, if any, names what stops it.
    assert_eq!(result_of(&effects), Some(None), "{effects:?}");
    let marked: Vec<_> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::MarkTarget { caster, target, .. } => Some((*caster, *target)),
            _ => None,
        })
        .collect();
    assert_eq!(marked, [(t.p, UnitRef::Player(weak))]);
}
