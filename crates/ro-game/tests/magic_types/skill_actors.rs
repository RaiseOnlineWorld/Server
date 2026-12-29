//! Placed skill actors (type 18 action 1, SK-1; `docs/phase-4/re-sk1-skill-actors.md`): one test per
//! actor kind, each with a unit inside and one outside its area and the end of the lifetime. The area is
//! the collision of the actor's blueprint (SK-1b, `docs/phase-4/re-sk1b-skill-actor-defaults.md`): a
//! sphere or a box line; an actor without a blueprint (`Shocking Footsteps`) keeps K290 (2)'s circle and
//! trail. A field lands its effect skill's rows on the units that step into it (a trap, a trap line, an
//! area slow, a trail, a friendly aura, an area dispel); a gate moves its owner from the entrance to the
//! exit; a placed skill whose numbers no row holds (a shield, `HealShield`, the whirlwind's spin,
//! `Healing Circle`) is refused before any charge.
//!
//! The skills carry the columns of build 2026-12-04 (`dump_ram_MAGIC*.jsonl`, the same in 2026-12-17);
//! the pages of the refused ones are the caster's free page, so that only gate 0 can refuse them.

use std::time::Duration;

use glam::Vec3;
use ro_content::{
    ActorShape, MagicBase, MagicEffect, MagicId, MagicType3, MagicType4, MagicType5, MagicType18,
    Nation, RawActorLifetime, RawActorRadius, SkillActorDef, blueprint_shape,
};
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::effect::Effect;
use ro_game::magic::type18::{
    ActorKind, Placement, PlannedActor, SKILL_ACTOR_RADIUS_UNIT_CM, placement, shape_of,
};
use ro_game::unit::{Faction, PlayerId, UnitRef};
use ro_protocol::enums::SkillMoral;

use crate::harness::{CASTING, Types, at_point, capture_logs, on_self, result_of};
use crate::rows::{self, Skill};

/// `Poisonous Mushroom` of page 1085 (plain 108572): placed at a point, 30 s.
const MUSHROOM: i32 = 30_326_371;
/// `Poisonous Mushroom` 300505: its effect skill (no named row; a poison of direct type 26, built as
/// `Havoc`'s damage over time since P9-153, and a slow of 50 % for 5 s).
const MUSHROOM_EFFECT: i32 = 29_951_238;
/// `Havoc` (direct type 1): the same type-3 numbers as the mushroom's poison (build 2026-12-23).
const HAVOC: i32 = 30_159_079;
/// `Arrow Shower`: one of the six arrow-area skills, whose type-3 row of direct type 26 deals through the
/// arrow leg only.
const ARROW_SHOWER: i32 = 30_160_085;
/// `Icy Trail` of page 1106 (plain 210674): `MageIceTrap`'s box line at the caster, 5 s.
const ICY_TRAIL: i32 = 30_320_173;
/// `Icy Trail` 300511: its effect skill (a slow of 50 % for 5 s).
const ICY_EFFECT: i32 = 29_951_232;
/// `Shocking Footsteps` of page 1107 (plain 340761, no blueprint): a trail, 5 s, `radius` 2.0.
const FOOTSTEPS: i32 = 30_154_870;
/// `Actor Shocking Footsteps` of page 1107: its effect skill (a pin: speed 1 % for 7 s).
const FOOTSTEPS_EFFECT: i32 = 29_926_342;
/// `HealShield` (plain 300503): a 640 cm sphere healing every 1 s, but no row holds the heal.
const HEAL_SHIELD: i32 = 29_951_240;
/// `Freezing Aura` of page 1106 (plain 110678): around the caster, 5 s.
const FREEZING_AURA: i32 = 30_154_889;
/// `Freezing Aura` 210679: its effect skill (a slow of 50 % for 4 s).
const FREEZING_EFFECT: i32 = 30_320_168;
/// `Vital Touch` of page 1126 (plain 112675): a circle at a point, 10 s.
const VITAL_TOUCH: i32 = 30_157_052;
/// `Vital Touch` 300508: its effect skill (`BuffType` 1, maximum HP +750 for 10 s).
const VITAL_EFFECT: i32 = 29_951_235;
/// `Dispelling Aura` of page 1125 (plain 112573): at the caster, 10 s.
const DISPELLING_AURA: i32 = 30_156_642;
/// `Dispelling Aura` 300512: its effect skill (type 5 kind 7, a cure).
const DISPEL_EFFECT: i32 = 29_951_295;
/// `Teleporting Portal` of page 1107 (plain 110773): a gate, 6 s.
const PORTAL: i32 = 30_154_858;
/// `Shield` (plain 300501): no row holds its numbers.
const SHIELD: i32 = 29_951_242;
/// `Whirlwind` of page 1065 (plain 106573): a spin, `ActorType` 1, no damage row.
const WHIRLWIND: i32 = 30_158_994;
/// `Healing Circle` of page 1125 (plain 112572): no row holds its heal.
const HEALING_CIRCLE: i32 = 30_156_643;

/// A blueprint's class path under `YeniSkiller` (`DT_SkillActorInfo.SkillActor`).
fn yeni(name: &str) -> String {
    format!("/Game/Blueprints/PuzzleActors/YeniSkiller/{name}.{name}_C")
}

/// `MageIceTrap`'s class path.
const MAGE_ICE_TRAP: &str = "/Game/MMO/Blueprints/SkillActor/MageIceTrap.MageIceTrap_C";

fn named(mut base: MagicBase, name: &str) -> MagicBase {
    name.clone_into(&mut base.english_name);
    base
}

/// A placed skill: its type-18 row of action 1.
#[allow(clippy::too_many_arguments)]
fn placed(
    id: i32,
    name: &str,
    page: i32,
    cast_time: f32,
    range: f32,
    moral: SkillMoral,
    action_id: i32,
    lifetime: f32,
) -> Skill {
    placed_with(
        id, name, page, cast_time, range, moral, action_id, lifetime, 1.0,
    )
}

/// [`placed`] with the row's `radius`.
#[allow(clippy::too_many_arguments)]
fn placed_with(
    id: i32,
    name: &str,
    page: i32,
    cast_time: f32,
    range: f32,
    moral: SkillMoral,
    action_id: i32,
    lifetime: f32,
    radius: f32,
) -> Skill {
    let base = rows::base(
        id,
        page,
        0,
        300,
        0,
        cast_time,
        60.0,
        range,
        moral,
        (18, 0),
        100,
    );
    let row = MagicType18 {
        magic_id: MagicId(id),
        action_id,
        action_type: MagicType18::ACTION_PLACED_ACTOR,
        lifetime: RawActorLifetime(lifetime),
        radius: RawActorRadius(radius),
    };
    (named(base, name), vec![MagicEffect::Actor(row)])
}

/// An effect skill of page 0 with `types` and `effects`.
fn effect_skill(
    id: i32,
    name: &str,
    moral: SkillMoral,
    types: (u8, u8),
    effects: Vec<MagicEffect>,
) -> Skill {
    effect_skill_on(id, name, 0, moral, types, effects)
}

/// [`effect_skill`] on the skill page `page`.
fn effect_skill_on(
    id: i32,
    name: &str,
    page: i32,
    moral: SkillMoral,
    types: (u8, u8),
    effects: Vec<MagicEffect>,
) -> Skill {
    let base = rows::base(id, page, 0, 0, 0, 15.0, 15.0, 30.0, moral, types, 100);
    (named(base, name), effects)
}

/// A type-4 row of `kind` with `speed` percent and the maximum HP `max_health` for `seconds`.
fn buff_row(id: i32, kind: i32, speed: i32, max_health: i32, seconds: u32) -> MagicType4 {
    let MagicEffect::Buff(mut row) = crate::cure::type4(id, kind, speed) else {
        unreachable!("a type-4 row")
    };
    row.duration_seconds = seconds;
    row.maximum_health = max_health;
    row
}

/// The mushroom's poison: `MAGIC_TYPE3` of 29951238 in build 2026-12-23 (`TimeDamage` -500, `Duration`
/// 20, `Attribute` 4).
fn mushroom_poison() -> MagicType3 {
    MagicType3 {
        magic_id: MagicId(MUSHROOM_EFFECT),
        direct_type: 26,
        first_damage: 0,
        damage_over_time: -500,
        radius_cm: 0,
        duration_seconds: 20,
        element: 4,
        end_damage: 0,
        setting: ro_content::DamagePercentSetting::default(),
    }
}

fn mushroom() -> Vec<Skill> {
    let poison = mushroom_poison();
    vec![
        placed(
            MUSHROOM,
            "Poisonous Mushroom",
            1085,
            13.0,
            20.0,
            SkillMoral::MoralAreaEnemy,
            108_572,
            30.0,
        ),
        effect_skill(
            MUSHROOM_EFFECT,
            "Poisonous Mushroom",
            SkillMoral::MoralAreaEnemy,
            (0, 0),
            vec![
                MagicEffect::Vital(poison),
                MagicEffect::Buff(buff_row(MUSHROOM_EFFECT, 40, 50, 0, 5)),
            ],
        ),
    ]
}

/// The world of `skills` with the `content.skill_actor` rows `actors` (`action_id`, `actor_type`, the
/// blueprint's class path).
fn world(skills: Vec<Skill>, actors: &[(i32, i32, &str)]) -> Types {
    let actors: Vec<SkillActorDef> = actors
        .iter()
        .map(|&(action_id, actor_type, class)| SkillActorDef {
            action_id,
            actor_type,
            shape: blueprint_shape(class),
        })
        .collect();
    Types::with_content(skills, None, move |mut builder| {
        for actor in actors {
            builder = builder.skill_actor(actor);
        }
        builder
    })
}

/// What the placed skill `skill` places, read from the content (the vacuum guard of each test).
fn placement_of(t: &Types, skill: i32) -> Result<Placement, ro_game::magic::unbuilt::Unbuilt> {
    let content = t.w.instance.view().content();
    let def = content.magic.get(MagicId(skill)).expect("the placed skill");
    let Some(MagicEffect::Actor(row)) = &def.first else {
        panic!("a type-18 skill");
    };
    placement(def, row, &content.magic)
}

/// Where the actor of the placed skill `skill` reaches, read from the content.
fn area_of(t: &Types, skill: i32) -> Option<ActorShape> {
    let content = t.w.instance.view().content();
    let def = content.magic.get(MagicId(skill)).expect("the placed skill");
    let Some(MagicEffect::Actor(row)) = &def.first else {
        panic!("a type-18 skill");
    };
    shape_of(row, &content.magic)
}

/// Places the actor of `skill` of the caster at `position` as `kind` for `lifetime`, with the area the
/// content gives it, facing +X.
fn place(t: &mut Types, skill: i32, position: Vec3, kind: ActorKind, lifetime: Duration) {
    let me = UnitRef::Player(t.p);
    let actor = PlannedActor {
        magic: MagicId(skill),
        action_id: 0,
        position,
        despawn_at: t.now() + lifetime,
        faction: Faction(Nation::Karus),
        kind,
        shape: area_of(t, skill).expect("an area"),
        yaw_deg: 0.0,
    };
    t.w.apply(vec![Effect::PlaceSkillActor { owner: me, actor }]);
    assert_eq!(t.w.instance.view().skill_actors().live_of(me), 1, "placed");
}

fn live(t: &Types) -> usize {
    t.w.instance.view().skill_actors().iter().count()
}

fn slowed(t: &Types, id: PlayerId) -> bool {
    t.player(id).unit.buffs.get(BuffType::SLOW).is_some()
}

fn move_to(t: &mut Types, id: PlayerId, at: Vec3) {
    t.player_mut(id).unit.position = at;
}

/// A defence debuff of the monster on `id` (negative by its caster: a cure removes it).
fn debuff(t: &mut Types, id: PlayerId) {
    let buff = Buff {
        magic: MagicId(1),
        kind: BuffType::DEFENCE,
        ends_at: t.now() + Duration::from_secs(60),
        caster: t.monster(),
        applied: AppliedAmounts::default(),
        debuff: true,
        speed_percent: 100,
    };
    t.w.apply(vec![Effect::ApplyBuff {
        to: UnitRef::Player(id),
        buff,
    }]);
    assert!(
        t.player(id).unit.buffs.get(BuffType::DEFENCE).is_some(),
        "set-up"
    );
}

/// `Vital Touch`: a party aura whose effect skill raises the maximum HP (SK-1).
fn vital_touch() -> Vec<Skill> {
    vec![
        placed(
            VITAL_TOUCH,
            "Vital Touch",
            1126,
            15.0,
            10.0,
            SkillMoral::MoralPartyAll,
            112_675,
            10.0,
        ),
        effect_skill(
            VITAL_EFFECT,
            "Vital Touch",
            SkillMoral::MoralSelf,
            (4, 0),
            vec![MagicEffect::Buff(buff_row(VITAL_EFFECT, 1, 100, 750, 10))],
        ),
    ]
}

/// `Dispelling Aura`: an aura whose effect skill cures (SK-1).
fn dispelling_aura() -> Vec<Skill> {
    vec![
        placed(
            DISPELLING_AURA,
            "Dispelling Aura",
            1125,
            10.0,
            15.0,
            SkillMoral::MoralSelf,
            112_573,
            10.0,
        ),
        effect_skill(
            DISPEL_EFFECT,
            "Dispelling Aura",
            SkillMoral::MoralFriendWithme,
            (0, 0),
            vec![MagicEffect::Cure(MagicType5 {
                magic_id: MagicId(DISPEL_EFFECT),
                recover_type: 7,
                experience_recovery_percent: 0,
                required_stone_count: 0,
            })],
        ),
    ]
}

/// `Teleporting Portal`: a gate (SK-1).
fn portal() -> Vec<Skill> {
    vec![placed(
        PORTAL,
        "Teleporting Portal",
        1107,
        15.0,
        30.0,
        SkillMoral::MoralAreaEnemy,
        110_773,
        6.0,
    )]
}

#[test]
fn a_trap_slows_the_enemy_that_steps_in_until_its_lifetime_ends() {
    let mut t = world(mushroom(), &[(108_572, 0, yeni("Mantar").as_str())]);
    assert_eq!(
        placement_of(&t, MUSHROOM),
        Ok(Placement::Field {
            effect: MagicId(MUSHROOM_EFFECT)
        }),
        "the mushroom casts its effect skill"
    );
    // `Mantar`'s outer sphere (SK-1b).
    let radius = 228.9;
    assert_eq!(
        area_of(&t, MUSHROOM),
        Some(ActorShape::Sphere { radius_cm: radius })
    );
    let center = t.w.monster().unit.position + Vec3::X * 1_000.0;
    let inside = t.enemy(9, 1_000.0 + radius - 10.0);
    let outside = t.enemy(10, 1_000.0 + radius + 30.0);
    let kind = ActorKind::Field {
        effect: MagicId(MUSHROOM_EFFECT),
        trail: false,
    };
    place(&mut t, MUSHROOM, center, kind, Duration::from_secs(30));
    t.w.step();
    assert!(slowed(&t, inside), "the enemy on the mushroom is slowed");
    assert!(!slowed(&t, outside), "the enemy beside it is not");
    t.w.run(Duration::from_secs(30));
    assert_eq!(live(&t), 0, "the mushroom is gone at its lifetime's end");
    move_to(&mut t, outside, center);
    t.w.step();
    assert!(!slowed(&t, outside), "nothing stands there any more");
}

/// P9-153 (guessed): the mushroom's poison, direct type 26 outside the six arrow-area skills, is built as
/// the over-time part of direct type 1. Its row is `Havoc`'s but for the direct type, and both plan the
/// same change: the row's whole 500 (element 4, without F9) in F11's steps over the data's 20 s, which
/// count against the text's "10 seconds" (K241 (2)). An arrow-area row of direct type 26 stays outside.
#[test]
fn the_mushrooms_poison_is_planned_as_havocs_damage_over_time() {
    use ro_game::combat::CombatFields;
    use ro_game::magic::type3::{VitalChange, builds, plan};
    use ro_game::magic::{MagicSettings, OverTimeKind};
    use ro_game::random_stream::FRandomStream;
    let settings = MagicSettings::from_mechanics(&crate::common::content().mechanics);
    let fields = CombatFields {
        hp: 4154,
        max_hp: 4154,
        total_hit: 5000,
        ..CombatFields::default()
    };
    let planned = |row: &MagicType3| {
        let mut stream = FRandomStream::with_seed(1);
        plan(&fields, &fields, row, &mut stream, &settings)
    };
    let poison = mushroom_poison();
    let havoc = MagicType3 {
        magic_id: MagicId(HAVOC),
        direct_type: 1,
        ..poison
    };
    assert!(builds(&poison), "built since P9-153");
    let changes = planned(&poison).expect("the poison is planned");
    assert_eq!(
        Ok(changes.clone()),
        planned(&havoc),
        "the same as Havoc's row"
    );
    let &[
        VitalChange::OverTime {
            kind,
            per_tick,
            ticks,
            ..
        },
    ] = changes.as_slice()
    else {
        panic!("one over-time slot and nothing at once: {changes:?}");
    };
    assert_eq!(kind, OverTimeKind::Damage);
    assert!(ticks > 0, "vacuum guard: the poison steps");
    assert_eq!(
        per_tick,
        500 / i32::try_from(ticks).unwrap(),
        "the row's 500 split over the steps"
    );
    let shower = MagicType3 {
        magic_id: MagicId(ARROW_SHOWER),
        first_damage: -1000,
        damage_over_time: 0,
        duration_seconds: 0,
        element: 1,
        radius_cm: 300,
        ..poison
    };
    assert!(
        !builds(&shower),
        "an arrow-area row deals through the arrow leg only"
    );
}

#[test]
fn a_trap_line_slows_along_its_length_and_not_before_it() {
    let icy = vec![
        placed(
            ICY_TRAIL,
            "Icy Trail",
            1106,
            15.0,
            0.0,
            SkillMoral::MoralFriendWithme,
            210_674,
            5.0,
        ),
        effect_skill(
            ICY_EFFECT,
            "Icy Trail",
            SkillMoral::MoralAreaEnemy,
            (0, 0),
            vec![MagicEffect::Buff(buff_row(ICY_EFFECT, 40, 50, 0, 5))],
        ),
    ];
    let mut t = world(icy, &[(210_674, 0, MAGE_ICE_TRAP)]);
    assert_eq!(
        placement_of(&t, ICY_TRAIL),
        Ok(Placement::Field {
            effect: MagicId(ICY_EFFECT)
        })
    );
    assert_eq!(
        area_of(&t, ICY_TRAIL),
        Some(ActorShape::Box {
            forward_cm: 44.3,
            right_cm: 688.4
        }),
        "`MageIceTrap`'s box (SK-1b)"
    );
    let at = t.me().position;
    let along = t.enemy(9, 3_000.0);
    let ahead = t.enemy(10, 3_000.0);
    let late = t.enemy(11, 3_000.0);
    // The line faces +X and runs 688 cm to each side.
    move_to(&mut t, along, at + Vec3::Y * 650.0);
    move_to(&mut t, ahead, at + Vec3::X * 100.0);
    let kind = ActorKind::Field {
        effect: MagicId(ICY_EFFECT),
        trail: false,
    };
    place(&mut t, ICY_TRAIL, at, kind, Duration::from_secs(5));
    t.w.step();
    assert!(slowed(&t, along), "6.5 m along the line: inside");
    assert!(!slowed(&t, ahead), "1 m in front of it: outside");
    t.w.run(Duration::from_secs(5));
    assert_eq!(live(&t), 0, "the line is gone after 5 s");
    move_to(&mut t, late, at + Vec3::Y * 300.0);
    t.w.step();
    assert!(!slowed(&t, late), "nothing stands there any more");
}

#[test]
fn a_freezing_aura_slows_the_enemies_in_its_sphere_and_stays_where_it_was_cast() {
    let freezing = vec![
        placed(
            FREEZING_AURA,
            "Freezing Aura",
            1106,
            15.0,
            0.0,
            SkillMoral::MoralFriendWithme,
            110_678,
            5.0,
        ),
        effect_skill(
            FREEZING_EFFECT,
            "Freezing Aura",
            SkillMoral::MoralAreaEnemy,
            (0, 0),
            vec![MagicEffect::Buff(buff_row(FREEZING_EFFECT, 40, 50, 0, 4))],
        ),
    ];
    let mut t = world(freezing, &[(110_678, 0, yeni("AlanICE").as_str())]);
    assert_eq!(
        placement_of(&t, FREEZING_AURA),
        Ok(Placement::Field {
            effect: MagicId(FREEZING_EFFECT)
        })
    );
    assert_eq!(
        area_of(&t, FREEZING_AURA),
        Some(ActorShape::Sphere { radius_cm: 850.0 }),
        "`AlanICE`'s sphere (SK-1b)"
    );
    let p = t.p;
    let home = t.w.monster().unit.position;
    // The caster stands 300 cm east of the monster.
    let near = t.enemy(9, 300.0 + 800.0);
    let far = t.enemy(10, 300.0 + 900.0);
    let late = t.enemy(11, 5_000.0);
    let kind = ActorKind::Field {
        effect: MagicId(FREEZING_EFFECT),
        trail: false,
    };
    let at = t.me().position;
    place(&mut t, FREEZING_AURA, at, kind, Duration::from_secs(5));
    t.w.step();
    assert!(slowed(&t, near), "800 cm from the caster: inside");
    assert!(!slowed(&t, far), "900 cm from the caster: outside");
    // A blueprint's actor lays no trail: the caster walks to the far enemy, the sphere stays.
    move_to(&mut t, p, home + Vec3::X * 1_200.0);
    t.w.step();
    assert!(!slowed(&t, far), "the sphere did not follow");
    t.w.run(Duration::from_secs(5));
    assert_eq!(live(&t), 0, "the aura is gone after 5 s");
    move_to(&mut t, late, at);
    t.w.step();
    assert!(!slowed(&t, late), "the old sphere does nothing");
}

#[test]
fn footsteps_without_a_blueprint_trail_their_caster_with_the_rows_radius() {
    let footsteps = vec![
        placed_with(
            FOOTSTEPS,
            "Shocking Footsteps",
            1107,
            15.0,
            0.0,
            SkillMoral::MoralSelf,
            340_761,
            5.0,
            2.0,
        ),
        effect_skill_on(
            FOOTSTEPS_EFFECT,
            "Actor Shocking Footsteps",
            1107,
            SkillMoral::MoralEnemy,
            (4, 0),
            vec![MagicEffect::Buff(buff_row(FOOTSTEPS_EFFECT, 40, 1, 0, 7))],
        ),
    ];
    // `340761` is no `DT_SkillActorInfo` row.
    let mut t = world(footsteps, &[]);
    assert_eq!(
        placement_of(&t, FOOTSTEPS),
        Ok(Placement::Field {
            effect: MagicId(FOOTSTEPS_EFFECT)
        })
    );
    let radius = 2.0 * SKILL_ACTOR_RADIUS_UNIT_CM;
    assert_eq!(
        area_of(&t, FOOTSTEPS),
        Some(ActorShape::Sphere { radius_cm: radius }),
        "K290 (2): `radius` 2.0 of 300 cm"
    );
    let p = t.p;
    let home = t.w.monster().unit.position;
    let near = t.enemy(9, 300.0 + radius - 100.0);
    let far = t.enemy(10, 300.0 + radius + 400.0);
    let late = t.enemy(11, 5_000.0);
    let kind = ActorKind::Field {
        effect: MagicId(FOOTSTEPS_EFFECT),
        trail: true,
    };
    let at = t.me().position;
    place(&mut t, FOOTSTEPS, at, kind, Duration::from_secs(5));
    t.w.step();
    assert!(slowed(&t, near), "inside the first circle");
    assert!(!slowed(&t, far), "outside it");
    // The caster walks on: the trail takes a new point where it left the circle.
    move_to(&mut t, p, at + Vec3::X * (radius + 100.0));
    t.w.step();
    assert!(slowed(&t, far), "the trail reached the enemy");
    t.w.run(Duration::from_secs(5));
    assert_eq!(live(&t), 0, "the trail is gone after 5 s");
    move_to(&mut t, late, home + Vec3::X * 300.0);
    t.w.step();
    assert!(!slowed(&t, late), "the old trail does nothing");
}

#[test]
fn a_friendly_aura_raises_its_owners_maximum_hp_when_it_steps_in() {
    let vital = vital_touch();
    let mut t = world(vital, &[(112_675, 0, yeni("AuraHP").as_str())]);
    assert_eq!(
        placement_of(&t, VITAL_TOUCH),
        Ok(Placement::Field {
            effect: MagicId(VITAL_EFFECT)
        })
    );
    assert_eq!(
        area_of(&t, VITAL_TOUCH),
        Some(ActorShape::Sphere { radius_cm: 320.0 }),
        "`AuraHP`'s sphere (SK-1b)"
    );
    let p = t.p;
    let raised = |t: &Types, id: PlayerId| t.player(id).unit.buffs.get(BuffType(1)).is_some();
    let circle = t.me().position + Vec3::Y * 1_000.0;
    let friend = t.friend(8, 300.0);
    move_to(&mut t, friend, circle);
    let kind = ActorKind::Field {
        effect: MagicId(VITAL_EFFECT),
        trail: false,
    };
    place(&mut t, VITAL_TOUCH, circle, kind, Duration::from_secs(10));
    t.w.step();
    assert!(!raised(&t, p), "the owner stands outside the circle");
    assert!(
        !raised(&t, friend),
        "a friend in it is no party member (Phase 6 Task 7b)"
    );
    let outside = t.me().position;
    move_to(&mut t, p, circle);
    t.w.step();
    assert!(raised(&t, p), "the owner stepped in");
    t.w.run(Duration::from_secs(11));
    assert_eq!(live(&t), 0, "the circle is gone after 10 s");
    assert!(!raised(&t, p), "its buff ran out (10 s)");
    move_to(&mut t, p, outside);
    t.w.step();
    move_to(&mut t, p, circle);
    t.w.step();
    assert!(!raised(&t, p), "the circle is gone");
}

#[test]
fn a_dispelling_aura_cast_cures_its_owner_whenever_it_steps_in() {
    let dispel = dispelling_aura();
    let mut t = world(dispel, &[(112_573, 0, yeni("AlanDispel").as_str())]);
    let radius = 600.0;
    assert_eq!(
        placement_of(&t, DISPELLING_AURA),
        Ok(Placement::Field {
            effect: MagicId(DISPEL_EFFECT)
        })
    );
    let p = t.p;
    let enemy = t.enemy(9, 400.0);
    debuff(&mut t, p);
    debuff(&mut t, enemy);
    let cured = |t: &Types, id: PlayerId| t.player(id).unit.buffs.get(BuffType::DEFENCE).is_none();
    // Through the cast: the landing places the aura at the caster.
    let mana = t.me().mana;
    t.cast_bar(
        on_self(CASTING, DISPELLING_AURA),
        Duration::from_millis(1500),
    );
    t.w.step();
    assert_eq!(live(&t), 1, "the aura stands");
    assert!(t.me().mana < mana, "its MP is charged");
    let aura =
        t.w.instance
            .view()
            .skill_actors()
            .iter()
            .next()
            .unwrap()
            .clone();
    assert_eq!(
        aura.actor.kind,
        ActorKind::Field {
            effect: MagicId(DISPEL_EFFECT),
            trail: false
        },
        "`Range` 15: it stays where it was cast"
    );
    assert_eq!(
        aura.actor.shape,
        ActorShape::Sphere { radius_cm: radius },
        "`AlanDispel`'s sphere (SK-1b)"
    );
    assert!(cured(&t, p), "the owner in the aura is cured");
    assert!(!cured(&t, enemy), "an enemy in it is not");
    // Out of the aura a new debuff stays; back in, it is cured again.
    let center = aura.actor.position;
    move_to(&mut t, p, center + Vec3::Y * (radius + 200.0));
    t.w.step();
    debuff(&mut t, p);
    t.w.step();
    assert!(!cured(&t, p), "outside the aura");
    move_to(&mut t, p, center);
    t.w.step();
    assert!(cured(&t, p), "stepped back in");
    t.w.run(Duration::from_secs(10));
    assert_eq!(live(&t), 0, "the aura is gone after 10 s");
    move_to(&mut t, p, center + Vec3::Y * (radius + 200.0));
    t.w.step();
    debuff(&mut t, p);
    move_to(&mut t, p, center);
    t.w.step();
    assert!(!cured(&t, p), "the aura is gone");
}

#[test]
fn a_portal_moves_its_owner_from_the_entrance_to_the_exit() {
    let portal = portal();
    let mut t = world(
        portal,
        &[(
            110_773,
            SkillActorDef::ACTOR_TYPE_GATE,
            yeni("GateSkill").as_str(),
        )],
    );
    assert_eq!(placement_of(&t, PORTAL), Ok(Placement::Gate));
    assert_eq!(
        area_of(&t, PORTAL),
        Some(ActorShape::Box {
            forward_cm: 115.4,
            right_cm: 100.0
        }),
        "`GateSkill`'s box (SK-1b)"
    );
    let p = t.p;
    let entrance = t.me().position;
    let exit = entrance + Vec3::Y * 2_000.0;
    let friend = t.friend(8, 350.0);
    let friend_at = t.player(friend).unit.position;
    place(
        &mut t,
        PORTAL,
        exit,
        ActorKind::Gate { entrance },
        Duration::from_secs(6),
    );
    t.w.step();
    assert_eq!(t.me().position, entrance, "the caster stands on it already");
    let away = entrance + Vec3::X * 700.0;
    move_to(&mut t, p, away);
    t.w.step();
    assert_eq!(t.me().position, away, "outside the entrance nothing moves");
    move_to(&mut t, p, entrance);
    t.w.step();
    assert!(
        (t.me().position - exit).length() < 1e-2,
        "stepped onto the entrance: at the exit, {:?}",
        t.me().position
    );
    assert_eq!(
        t.player(friend).unit.position,
        friend_at,
        "a friend on the entrance is no party member (Phase 6 Task 7b)"
    );
    t.w.run(Duration::from_secs(6));
    assert_eq!(live(&t), 0, "the portal is gone after 6 s");
    move_to(&mut t, p, entrance);
    t.w.step();
    assert_eq!(t.me().position, entrance, "the portal is gone");
}

#[test]
fn placed_skills_without_their_numbers_are_refused_before_any_charge() {
    // A shield (a visual effect, no collision), `HealShield` (a 640 cm sphere healing every 1 s: no row
    // holds the heal), the whirlwind's spin (`DonerekVurma`'s 160 cm sphere, `ActorType` 1 without a
    // point: no row holds its damage) and the healing circle (`Aura`, not read; no row holds its heal):
    // their actors' blueprints give no number the effect needs (G-P3-135, SK-1b).
    let skills = vec![
        placed(
            SHIELD,
            "Shield",
            rows::PALADIN_PAGE,
            15.0,
            30.0,
            SkillMoral::MoralAreaEnemy,
            300_501,
            10.0,
        ),
        placed(
            WHIRLWIND,
            "Whirlwind",
            rows::PALADIN_PAGE,
            15.0,
            0.0,
            SkillMoral::MoralSelf,
            106_573,
            2.0,
        ),
        placed(
            HEAL_SHIELD,
            "HealShield",
            rows::PALADIN_PAGE,
            15.0,
            30.0,
            SkillMoral::MoralAreaEnemy,
            300_503,
            10.0,
        ),
        placed(
            HEALING_CIRCLE,
            "Healing Circle",
            rows::PALADIN_PAGE,
            10.0,
            15.0,
            SkillMoral::MoralAreaEnemy,
            112_572,
            10.0,
        ),
    ];
    let mut t = world(
        skills,
        &[
            (
                300_501,
                0,
                "/Game/Blueprints/Priest_Shield_FX/Shield_FX_BP.Shield_FX_BP_C",
            ),
            (300_503, 0, yeni("HealShield").as_str()),
            (
                106_573,
                SkillActorDef::ACTOR_TYPE_GATE,
                yeni("DonerekVurma").as_str(),
            ),
            (112_572, 0, yeni("Aura").as_str()),
        ],
    );
    let point = t.w.monster().unit.position + Vec3::Y * 200.0;
    let casts = [
        at_point(CASTING, SHIELD, point),
        at_point(CASTING, HEAL_SHIELD, point),
        on_self(CASTING, WHIRLWIND),
        at_point(CASTING, HEALING_CIRCLE, point),
    ];
    for skill in [SHIELD, HEAL_SHIELD, WHIRLWIND, HEALING_CIRCLE] {
        assert!(placement_of(&t, skill).is_err(), "{skill}: no numbers");
    }
    for cast in &casts {
        assert!(
            matches!(result_of(&t.judge(cast)), Some(Some(_))),
            "{} refused",
            cast.skill_id
        );
    }
    let mana = t.me().mana;
    let (logs, guard) = capture_logs();
    for cast in casts {
        t.cast_bar(cast, Duration::from_millis(1500));
    }
    drop(guard);
    assert!(
        logs.text()
            .matches("placed_actor_without_its_numbers")
            .count()
            >= 4,
        "each refused by gate 0"
    );
    assert_eq!(t.me().mana, mana, "no MP");
    assert!(t.me().combat.cooldowns.is_empty(), "no cooldown");
    assert_eq!(live(&t), 0, "nothing placed");
}

/// K290 (3), Phase 6 Task 7b: a friendly aura works on the members of its owner's party that step in, never
/// on a player of the same nation outside the party.
#[test]
fn a_friendly_aura_raises_the_maximum_hp_of_a_party_member_and_not_of_a_stranger() {
    let mut t = world(vital_touch(), &[(112_675, 0, yeni("AuraHP").as_str())]);
    assert_eq!(
        placement_of(&t, VITAL_TOUCH),
        Ok(Placement::Field {
            effect: MagicId(VITAL_EFFECT)
        })
    );
    let p = t.p;
    let raised = |t: &Types, id: PlayerId| t.player(id).unit.buffs.get(BuffType(1)).is_some();
    let circle = t.me().position + Vec3::Y * 1_000.0;
    let member = t.friend(8, 300.0);
    let stranger = t.friend(9, 320.0);
    t.party(&[p, member]);
    move_to(&mut t, member, circle);
    move_to(&mut t, stranger, circle + Vec3::X * 50.0);
    let kind = ActorKind::Field {
        effect: MagicId(VITAL_EFFECT),
        trail: false,
    };
    place(&mut t, VITAL_TOUCH, circle, kind, Duration::from_secs(10));
    t.w.step();
    assert!(raised(&t, member), "the party member in the circle");
    assert!(!raised(&t, stranger), "a friend outside the party");
    assert!(!raised(&t, p), "the owner stands outside the circle");
}

/// K290 (3): a dispelling aura cures the party member that steps in; a stranger in it keeps its debuff.
#[test]
fn a_dispelling_aura_cures_a_party_member_and_not_a_stranger() {
    let mut t = world(
        dispelling_aura(),
        &[(112_573, 0, yeni("AlanDispel").as_str())],
    );
    assert_eq!(
        placement_of(&t, DISPELLING_AURA),
        Ok(Placement::Field {
            effect: MagicId(DISPEL_EFFECT)
        })
    );
    let p = t.p;
    let center = t.me().position + Vec3::Y * 2_000.0;
    let member = t.friend(8, 300.0);
    let stranger = t.friend(9, 320.0);
    t.party(&[p, member]);
    debuff(&mut t, member);
    debuff(&mut t, stranger);
    move_to(&mut t, member, center);
    move_to(&mut t, stranger, center + Vec3::X * 100.0);
    let kind = ActorKind::Field {
        effect: MagicId(DISPEL_EFFECT),
        trail: false,
    };
    place(
        &mut t,
        DISPELLING_AURA,
        center,
        kind,
        Duration::from_secs(10),
    );
    t.w.step();
    let cured = |t: &Types, id: PlayerId| t.player(id).unit.buffs.get(BuffType::DEFENCE).is_none();
    assert!(cured(&t, member), "the party member in the aura");
    assert!(!cured(&t, stranger), "a friend outside the party");
}

/// K290 (3): a portal takes the party member that steps onto its entrance to the exit; a stranger on it stays.
#[test]
fn a_portal_moves_a_party_member_and_not_a_stranger() {
    let mut t = world(
        portal(),
        &[(
            110_773,
            SkillActorDef::ACTOR_TYPE_GATE,
            yeni("GateSkill").as_str(),
        )],
    );
    assert_eq!(placement_of(&t, PORTAL), Ok(Placement::Gate));
    let p = t.p;
    let entrance = t.me().position;
    let exit = entrance + Vec3::Y * 2_000.0;
    let member = t.friend(8, 700.0);
    let stranger = t.friend(9, 720.0);
    t.party(&[p, member]);
    move_to(&mut t, p, entrance + Vec3::X * 700.0);
    place(
        &mut t,
        PORTAL,
        exit,
        ActorKind::Gate { entrance },
        Duration::from_secs(6),
    );
    t.w.step();
    move_to(&mut t, member, entrance);
    move_to(&mut t, stranger, entrance);
    t.w.step();
    assert!(
        (t.player(member).unit.position - exit).length() < 1e-2,
        "the party member at the exit, {:?}",
        t.player(member).unit.position
    );
    assert_eq!(
        t.player(stranger).unit.position,
        entrance,
        "a friend outside the party"
    );
}
