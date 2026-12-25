//! The skills that put a player somewhere else (K306: "take the ground heights from the maps, so that
//! a town return, gate, revive or teleport never leaves a character floating";
//! `docs/phase-4/ground-height.md` section 9): the type-18 dash, `Teleporting Portal`, the type-8
//! forward and backward warps and `Escape`, on the real `L_Dorion` of client 17.0.0 (the committed
//! grids of `data/zones/2026-12-17`). A landing's height is compared exactly with the grid: its
//! location less the player's 95 cm is a whole-cm layer of the 200 cm cell under it. A destination
//! without ground is refused before anything is charged (P9-303, P9-307, P9-310).
//!
//! Also: `TP Block` stops every server teleport of a player (P9-308), and a landing that the town
//! return's windows or the live cap of placed actors would refuse after its charge is refused before
//! it (P9-309).
//!
//! The positions are cell centres of `L_Dorion.rozh`, read independently of the server (a Python
//! reader of the section 7b format): the layers named beside each constant.

use std::sync::OnceLock;
use std::time::Duration;

use glam::Vec3;
use ro_content::ground::PLAYER_HALF_HEIGHT_CM;
use ro_content::{
    GroundGrids, MagicEffect, MagicId, MagicType18, Nation, RawActorLifetime, RawActorRadius,
    SkillActorDef, blueprint_shape,
};
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::magic::type18::{ActorKind, PLACED_ACTOR_MAX_LIVE_PER_CASTER, PlannedActor};
use ro_game::unit::{Faction, PlayerId, UnitRef};
use ro_protocol::enums::{ReplicationType, SkillFailedType, SkillMoral};
use ro_util::ClientBuild;

use crate::common::{DORION_LEVEL, KARUS_TOWN, KARUS_TOWN_RADIUS};
use crate::harness::{CASTING, Types, at_point, lands, on_self, result_of, targeted};
use crate::rows::{self, Skill};

/// The build of client 17.0.0 and its ground folder.
const BUILD_17: &str = "2026-12-17";

/// `Slide` (the dash, type 18 action 5): `Range` 10 m, 100 MP, `ReCastTime` 60, on the caster's page.
const SLIDE: i32 = 30_160_988;

/// The terrain of a slope west of the Karus town, cell (-118700, -900): layers [-19632, -5638].
const SLOPE_TERRAIN: f32 = -5638.0;
/// A player standing on [`SLOPE_TERRAIN`].
const SLOPE_FOOT: Vec3 = Vec3::new(-118_700.0, -900.0, -5543.0);
/// The terrain 10 m east of [`SLOPE_FOOT`], cell (-117700, -900): layers [-19632, -5432].
const SLOPE_TERRAIN_10_M_EAST: f32 = -5432.0;

/// A player at the edge of the ground south-east of the Karus town, cell (-84100, -21100): layers
/// [-19632, -221]; the cell 10 m east, (-83100, -21100), holds no layer.
const EDGE: Vec3 = Vec3::new(-84_100.0, -21_100.0, -126.0);

/// `Teleporting Portal` (plain 110773; its actor `GateSkill`, `ActorType` 1: a gate).
const PORTAL: i32 = 30_154_858;
/// The portal's actor number (`DT_SkillActorInfo`).
const PORTAL_ACTOR: i32 = 110_773;
/// `GateSkill`'s class path (SK-1b: a box of 115.4 by 100 cm).
const GATE_SKILL: &str = "/Game/Blueprints/PuzzleActors/YeniSkiller/GateSkill.GateSkill_C";

/// The 17.0.0 grids, read once.
fn grids() -> &'static GroundGrids {
    static GRIDS: OnceLock<GroundGrids> = OnceLock::new();
    GRIDS.get_or_init(|| {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/zones")
            .join(BUILD_17);
        let (grids, report) =
            GroundGrids::load_dir(&dir, &ClientBuild::new(BUILD_17).unwrap()).unwrap();
        assert!(report.refused.is_empty(), "{:#?}", report.refused);
        assert!(grids.level(DORION_LEVEL).is_some());
        grids
    })
}

/// The layers of the `L_Dorion` cell under `at`, whole cm.
fn layers(at: Vec3) -> Vec<i32> {
    grids()
        .level(DORION_LEVEL)
        .unwrap()
        .grid()
        .layers_at(f64::from(at.x), f64::from(at.y))
        .unwrap()
        .iter()
        .collect()
}

/// The location of a player standing on `surface` at `at`'s X and Y.
fn standing(at: Vec3, surface: f32) -> Vec3 {
    at.with_z(surface + PLAYER_HALF_HEIGHT_CM)
}

/// The caster's world of `skills` with the portal's actor row, on the 17.0.0 ground when `ground`.
fn world(skills: Vec<Skill>, ground: bool) -> Types {
    Types::with_content(skills, None, move |builder| {
        let builder = builder.skill_actor(gate_actor());
        if ground {
            builder.ground(grids().clone())
        } else {
            builder
        }
    })
}

/// The caster's world of `skills` on the 17.0.0 ground.
fn grounded(skills: Vec<Skill>) -> Types {
    world(skills, true)
}

/// Puts the caster at `at`, facing east (+X).
fn stand(t: &mut Types, at: Vec3) {
    let p = t.p;
    let unit = &mut t.player_mut(p).unit;
    unit.position = at;
    unit.yaw_deg = 0.0;
}

/// `Slide` on the caster's page (the columns of build 2026-12-04, as `class_passives`).
fn slide() -> Skill {
    let base = rows::base(
        SLIDE,
        crate::class_buffs::PAGE,
        1,
        100,
        0,
        0.0,
        60.0,
        10.0,
        SkillMoral::MoralEnemy,
        (18, 0),
        100,
    );
    let row = MagicType18 {
        magic_id: MagicId(SLIDE),
        action_id: 108_675,
        action_type: 5,
        lifetime: RawActorLifetime(0.0),
        radius: RawActorRadius(0.0),
    };
    (base, vec![MagicEffect::Actor(row)])
}

/// P9-303: a dash up a slope lands on the terrain under its end, not at the caster's height.
// covers-skill: dash
#[test]
fn a_dash_up_a_slope_of_dorion_17_lands_on_the_ground() {
    assert_eq!(layers(SLOPE_FOOT), [-19_632, -5638], "the set-up's cell");
    assert_eq!(SLOPE_FOOT, standing(SLOPE_FOOT, SLOPE_TERRAIN));
    let mut t = grounded(vec![slide()]);
    stand(&mut t, SLOPE_FOOT);
    t.cast_self(SLIDE);
    let end = SLOPE_FOOT + Vec3::X * 1000.0;
    assert_eq!(t.me().position, standing(end, SLOPE_TERRAIN_10_M_EAST));
    assert!(
        layers(end).contains(&-5432),
        "vacuum guard: a layer of the cell"
    );
    assert_ne!(t.me().position.z, SLOPE_FOOT.z, "not the caster's height");
    assert_eq!(t.me().mana, 3336 - 100, "the dash paid");
}

/// P9-303: a dash whose end lies over a cell without a layer is refused by the validation, so nothing
/// is charged and the caster stays.
// covers-skill: dash
#[test]
fn a_dash_over_a_cell_without_ground_is_refused_before_any_charge() {
    assert_eq!(layers(EDGE), [-19_632, -221], "the caster stands on ground");
    assert!(
        layers(EDGE + Vec3::X * 1000.0).is_empty(),
        "vacuum guard: no layer 10 m east"
    );
    let mut t = grounded(vec![slide()]);
    stand(&mut t, EDGE);
    let cast = on_self(CASTING, SLIDE);
    let effects = t.judge(&cast);
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    assert!(!lands(&effects), "refused before the landing: no charge");
    t.send(cast);
    assert_eq!(t.me().position, EDGE);
    assert_eq!(t.me().mana, 3336, "no MP");
    assert!(t.me().combat.cooldowns.is_empty(), "no cooldown");
}

/// The portal's `content.skill_actor` row.
fn gate_actor() -> SkillActorDef {
    SkillActorDef {
        action_id: PORTAL_ACTOR,
        actor_type: SkillActorDef::ACTOR_TYPE_GATE,
        shape: blueprint_shape(GATE_SKILL),
    }
}

/// A `Teleporting Portal` of number `id` on the caster's free page, instant (a cast bar is not the
/// point): 300 MP, `ReCastTime` 60, `Range` 30, its row's `lifetime` 6.
fn portal(id: i32) -> Skill {
    let base = rows::base(
        id,
        rows::PALADIN_PAGE,
        0,
        300,
        0,
        0.0,
        60.0,
        30.0,
        SkillMoral::MoralAreaEnemy,
        (18, 0),
        100,
    );
    let row = MagicType18 {
        magic_id: MagicId(id),
        action_id: PORTAL_ACTOR,
        action_type: MagicType18::ACTION_PLACED_ACTOR,
        lifetime: RawActorLifetime(6.0),
        radius: RawActorRadius(1.0),
    };
    (base, vec![MagicEffect::Actor(row)])
}

/// Where the live placed actors stand (a portal's exit).
fn actors(t: &Types) -> Vec<Vec3> {
    t.w.instance
        .view()
        .skill_actors()
        .iter()
        .map(|a| a.actor.position)
        .collect()
}

/// P9-307: a portal aimed 10 m up a slope stands its exit on the terrain there (the client's point
/// gives its X and Y only), and stepping back onto its entrance puts the owner on that ground.
#[test]
fn a_portal_exit_up_a_slope_of_dorion_17_stands_on_the_ground() {
    let mut t = grounded(vec![portal(PORTAL)]);
    stand(&mut t, SLOPE_FOOT);
    let aimed = SLOPE_FOOT + Vec3::X * 1000.0;
    t.send(at_point(CASTING, PORTAL, aimed));
    let exit = standing(aimed, SLOPE_TERRAIN_10_M_EAST);
    assert_eq!(actors(&t), [exit]);
    assert_eq!(t.me().mana, 3336 - 300, "vacuum guard: the portal was cast");
    // Off the entrance (the box reaches 100 cm to the side), then back onto it: to the exit.
    stand(&mut t, SLOPE_FOOT + Vec3::Y * 700.0);
    t.w.step();
    stand(&mut t, SLOPE_FOOT);
    t.w.step();
    assert_eq!(t.me().position, exit);
}

/// P9-307: a portal whose exit lies over a cell without a layer is refused by the validation: nothing
/// is placed or charged.
#[test]
fn a_portal_exit_over_a_cell_without_ground_is_refused_before_any_charge() {
    let aimed = EDGE + Vec3::X * 1000.0;
    assert!(layers(aimed).is_empty(), "vacuum guard: no layer there");
    let mut t = grounded(vec![portal(PORTAL)]);
    stand(&mut t, EDGE);
    let cast = at_point(CASTING, PORTAL, aimed);
    let effects = t.judge(&cast);
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    assert!(!lands(&effects), "refused before the landing: no charge");
    t.send(cast);
    assert!(actors(&t).is_empty(), "nothing placed");
    assert_eq!(t.me().mana, 3336, "no MP");
    assert!(t.me().combat.cooldowns.is_empty(), "no cooldown");
}

/// How long the test's teleport block runs.
const BLOCK: Duration = Duration::from_secs(5);

/// `TP Block` (`BuffType` 218, "Blocks players in the selected area from teleporting") on `unit`.
fn block_effect(t: &Types, unit: UnitRef) -> Effect {
    let buff = Buff {
        magic: MagicId(1),
        kind: BuffType::NO_TELEPORT,
        ends_at: t.now() + BLOCK,
        caster: t.monster(),
        applied: AppliedAmounts::default(),
        debuff: true,
        speed_percent: 100,
    };
    Effect::ApplyBuff { to: unit, buff }
}

/// Puts `TP Block` on `unit` now.
fn block(t: &mut Types, unit: UnitRef) {
    let effect = block_effect(t, unit);
    t.w.apply(vec![effect]);
    assert!(
        t.unit(unit).holds_buff(BuffType::NO_TELEPORT, t.now()),
        "set-up: blocked"
    );
}

/// P9-308: under `TP Block` a dash and a portal are refused before anything is charged (gate 3, as a
/// type-8 warp); once the block ends both go.
// covers-skill: dash buff-218
#[test]
fn a_teleport_block_refuses_a_dash_and_a_portal_before_any_charge() {
    let mut t = world(vec![slide(), portal(PORTAL)], false);
    let me = UnitRef::Player(t.p);
    block(&mut t, me);
    let from = t.me().position;
    for cast in [
        on_self(CASTING, SLIDE),
        at_point(CASTING, PORTAL, from + Vec3::X * 1000.0),
    ] {
        assert!(
            matches!(result_of(&t.judge(&cast)), Some(Some(_))),
            "{} refused",
            cast.skill_id
        );
        t.send(cast);
    }
    assert_eq!(t.me().position, from, "no dash");
    assert!(actors(&t).is_empty(), "no portal");
    assert_eq!(t.me().mana, 3336, "no MP");
    assert!(t.me().combat.cooldowns.is_empty(), "no cooldown");
    // Vacuum guard: once the block ends both go.
    t.w.run(BLOCK);
    t.cast_self(SLIDE);
    assert_ne!(t.me().position, from, "the dash goes");
    let here = t.me().position;
    t.send(at_point(CASTING, PORTAL, here + Vec3::X * 1000.0));
    assert_eq!(actors(&t).len(), 1, "the portal stands");
}

/// P9-308: a portal does not move an owner under `TP Block` that steps onto its entrance; once the block
/// ends a step back onto it does.
// covers-skill: buff-218
#[test]
fn a_teleport_block_keeps_a_portal_from_moving_its_owner() {
    let mut t = world(vec![portal(PORTAL)], false);
    let me = UnitRef::Player(t.p);
    let entrance = t.me().position;
    let exit = entrance + Vec3::Y * 2000.0;
    let actor = PlannedActor {
        magic: MagicId(PORTAL),
        action_id: PORTAL_ACTOR,
        position: exit,
        despawn_at: t.now() + Duration::from_secs(60),
        faction: Faction(Nation::Karus),
        kind: ActorKind::Gate { entrance },
        shape: blueprint_shape(GATE_SKILL).unwrap(),
        yaw_deg: 0.0,
    };
    t.w.apply(vec![Effect::PlaceSkillActor { owner: me, actor }]);
    assert_eq!(actors(&t), [exit], "set-up: the portal stands");
    block(&mut t, me);
    // Off the entrance (the box reaches 115.4 cm ahead), then back onto it.
    let away = entrance + Vec3::X * 700.0;
    stand(&mut t, away);
    t.w.step();
    stand(&mut t, entrance);
    t.w.step();
    assert_eq!(t.me().position, entrance, "blocked: no move");
    // Vacuum guard: once the block ends a step back onto the entrance moves the owner.
    t.w.run(BLOCK);
    stand(&mut t, away);
    t.w.step();
    stand(&mut t, entrance);
    t.w.step();
    assert_eq!(t.me().position, exit, "unblocked: to the exit");
}

/// P9-308: a swap whose target (an El Morad player 5 m away: `TP Block` blocks players and spares
/// monsters) holds `TP Block` is refused before anything is charged: by the validation when the block
/// held at the cast, by the landing's apply when it landed earlier in the same pass. Neither moves.
// covers-skill: warp-26
#[test]
fn a_swap_with_a_target_under_a_teleport_block_is_refused_before_any_charge() {
    let swap_world = || {
        let mut t = world(vec![rows::swap_item()], false);
        t.give(0, rows::SWAP_ITEM_USE, 1);
        let enemy = t.enemy(9, 800.0);
        (t, enemy)
    };
    let swap_at = |t: &Types, enemy: PlayerId| {
        targeted(
            CASTING,
            rows::SWAP_ITEM,
            t.player(enemy).actor_id.get(),
            ReplicationType::PlayerRep,
        )
    };
    let places = |t: &Types, enemy: PlayerId| (t.me().position, t.player(enemy).unit.position);
    // Blocked before the cast.
    let (mut t, enemy) = swap_world();
    block(&mut t, UnitRef::Player(enemy));
    let before = places(&t, enemy);
    let cast = swap_at(&t, enemy);
    assert!(
        matches!(result_of(&t.judge(&cast)), Some(Some(_))),
        "refused"
    );
    t.send(cast);
    assert_eq!(places(&t, enemy), before);
    assert_eq!(t.count(rows::SWAP_ITEM_USE), 1, "nothing charged");
    // Blocked earlier in the same pass.
    let (mut t, enemy) = swap_world();
    let before = places(&t, enemy);
    let landing = t.judge(&swap_at(&t, enemy));
    assert!(lands(&landing), "compute judged it before the block");
    let mut pass = vec![block_effect(&t, UnitRef::Player(enemy))];
    pass.extend(landing);
    t.w.apply(pass);
    assert_eq!(places(&t, enemy), before);
    assert_eq!(t.count(rows::SWAP_ITEM_USE), 1, "nothing charged");
    // Vacuum guard: unblocked, the same landing swaps and takes the item.
    let (mut t, enemy) = swap_world();
    let before = places(&t, enemy);
    let landing = t.judge(&swap_at(&t, enemy));
    t.w.apply(landing);
    assert_eq!(places(&t, enemy), (before.1, before.0), "swapped");
    assert_eq!(t.count(rows::SWAP_ITEM_USE), 0);
}

/// P9-308: a server teleport of a player (`Effect::PlacePlayer`) that meets a `TP Block` of the same
/// pass does not move it.
#[test]
fn a_teleport_block_of_the_same_pass_keeps_a_player_where_it_stands() {
    let mut t = world(Vec::new(), false);
    let p = t.p;
    let from = t.me().position;
    let to = from + Vec3::Y * 1500.0;
    let blocked = block_effect(&t, UnitRef::Player(p));
    t.w.apply(vec![blocked, Effect::PlacePlayer { player: p, at: to }]);
    assert_eq!(t.me().position, from);
    // Vacuum guard: without the block it moves.
    let mut t = world(Vec::new(), false);
    let p = t.p;
    t.w.apply(vec![Effect::PlacePlayer { player: p, at: to }]);
    assert_eq!(t.me().position, to);
}

/// `Escape` (plain number of the Mage page; `warp_type` 1, to the resurrection point), as `mage_priest`.
const ESCAPE: i32 = 30_162_272;
/// A second portal (test number) of the same actor, so that two placements land in one pass without
/// sharing a cooldown.
const PORTAL_2: i32 = 30_900_302;

/// `Escape` on the caster's free page: 30 MP, no cooldown.
fn escape() -> Skill {
    (
        crate::mage_priest::free(ESCAPE, 30, SkillMoral::MoralSelf, (8, 0), 30),
        vec![rows::warp(ESCAPE, 1, 50_008)],
    )
}

/// A gate of the caster's from where it stands to `exit`, live for a minute.
fn gate_to(t: &Types, exit: Vec3) -> PlannedActor {
    PlannedActor {
        magic: MagicId(PORTAL),
        action_id: PORTAL_ACTOR,
        position: exit,
        despawn_at: t.now() + Duration::from_secs(60),
        faction: Faction(Nation::Karus),
        kind: ActorKind::Gate {
            entrance: t.me().position,
        },
        shape: blueprint_shape(GATE_SKILL).unwrap(),
        yaw_deg: 0.0,
    }
}

/// How many placed actors the caster holds.
fn live(t: &Types) -> usize {
    t.w.instance
        .view()
        .skill_actors()
        .live_of(UnitRef::Player(t.p))
}

/// P9-309: `Escape` judged before a hit that lands earlier in the same pass is refused by the landing's
/// apply before its MP is taken (the town return's reason 2: damage taken); alone, the same landing
/// pays and goes to the town.
#[test]
fn escape_after_a_hit_of_the_same_pass_is_refused_before_its_charge() {
    // Vacuum guard: the landing alone pays and goes.
    let mut t = world(vec![escape()], false);
    let from = t.me().position;
    let landing = t.judge(&on_self(CASTING, ESCAPE));
    assert!(lands(&landing));
    t.w.apply(landing);
    assert_eq!(t.me().mana, 3336 - 30);
    assert_ne!(t.me().position, from, "in town");

    let mut t = world(vec![escape()], false);
    let (me, monster) = (UnitRef::Player(t.p), t.monster());
    let from = t.me().position;
    let landing = t.judge(&on_self(CASTING, ESCAPE));
    assert!(lands(&landing), "compute judged it before the hit");
    let mut pass = vec![Effect::Damage {
        from: monster,
        to: me,
        amount: 100,
        kind: DamageKind::Skill,
        magic: None,
    }];
    pass.extend(landing);
    t.w.apply(pass);
    assert!(t.me().health < 4154, "vacuum guard: the hit landed");
    assert_eq!(t.me().mana, 3336, "no MP");
    assert_eq!(t.me().position, from, "not moved");
}

/// P9-309: two portals judged while the caster holds one fewer than its cap land in one pass: the first
/// takes the last place, the second is refused by the landing's apply before its MP and cooldown.
#[test]
fn a_placement_beyond_the_live_cap_in_the_same_pass_is_refused_before_its_charge() {
    let mut t = world(vec![portal(PORTAL), portal(PORTAL_2)], false);
    let me = UnitRef::Player(t.p);
    let here = t.me().position;
    let offsets = [1000.0_f32, 2000.0, 3000.0, 4000.0];
    assert_eq!(offsets.len() + 1, PLACED_ACTOR_MAX_LIVE_PER_CASTER);
    for offset in offsets {
        let actor = gate_to(&t, here + Vec3::Y * offset);
        t.w.apply(vec![Effect::PlaceSkillActor { owner: me, actor }]);
    }
    assert_eq!(live(&t), PLACED_ACTOR_MAX_LIVE_PER_CASTER - 1, "set-up");
    let first = t.judge(&at_point(CASTING, PORTAL, here + Vec3::X * 1000.0));
    let second = t.judge(&at_point(CASTING, PORTAL_2, here - Vec3::X * 1000.0));
    assert!(lands(&first) && lands(&second), "both judged with room");
    let mut pass = first;
    pass.extend(second);
    t.w.apply(pass);
    assert_eq!(
        live(&t),
        PLACED_ACTOR_MAX_LIVE_PER_CASTER,
        "the first placed"
    );
    assert_eq!(t.me().mana, 3336 - 300, "one charge");
    let now = t.now();
    let cooldowns = &t.me().combat.cooldowns;
    assert!(
        cooldowns.until(MagicId(PORTAL), now).is_some(),
        "vacuum guard"
    );
    assert!(
        cooldowns.until(MagicId(PORTAL_2), now).is_none(),
        "no cooldown for the refused"
    );
}

/// `Stepback` (test number): type 8 `warp_type` 30, 20 m back, self, no cost, on the caster's free page.
const STEP_BACK: i32 = 30_900_303;

/// A hill west of the Karus town: a player standing on the terrain of cell (-119100, -900), layers
/// [-19632, -5869].
const HILL_FOOT: Vec3 = Vec3::new(-119_100.0, -900.0, -5774.0);
/// [`HILL_FOOT`]'s terrain.
const HILL_TERRAIN: f32 = -5869.0;
/// The terrain 20 m east of [`HILL_FOOT`], cell (-117100, -900): layers [-19632, -5339].
const HILL_TERRAIN_20_M_EAST: f32 = -5339.0;

fn step_back() -> Skill {
    let base = rows::base(
        STEP_BACK,
        rows::PALADIN_PAGE,
        0,
        0,
        0,
        0.0,
        20.0,
        100.0,
        SkillMoral::MoralSelf,
        (8, 0),
        100,
    );
    (base, vec![rows::warp(STEP_BACK, 30, 20)])
}

/// P9-310: a forward warp (`Blink`, 20 m) up a hill lands on the terrain at its end, and a backward
/// warp (20 m) from there lands on the terrain at the hill's foot.
// covers-skill: warp-20
#[test]
fn a_forward_and_a_backward_warp_on_dorion_17_land_on_the_ground() {
    assert_eq!(layers(HILL_FOOT), [-19_632, -5869], "the set-up's cell");
    assert_eq!(HILL_FOOT, standing(HILL_FOOT, HILL_TERRAIN));
    let mut t = grounded(vec![rows::blink_mount(), step_back()]);
    stand(&mut t, HILL_FOOT);
    t.cast_self(rows::BLINK_MOUNT);
    let top = standing(HILL_FOOT + Vec3::X * 2000.0, HILL_TERRAIN_20_M_EAST);
    assert_eq!(t.me().position, top, "forward");
    assert!(layers(top).contains(&-5339), "vacuum guard: a layer there");
    // Facing east again (a teleport may turn the player), 20 m back.
    stand(&mut t, top);
    t.cast_self(STEP_BACK);
    assert_eq!(t.me().position, HILL_FOOT, "back on the hill's foot");
}

/// P9-310: a forward warp whose end holds only the deep floor 140 m below the caster's feet (beyond
/// the warp's 20 m reach) is refused by the validation: the caster stays, no cooldown.
// covers-skill: warp-20
#[test]
fn a_forward_warp_onto_the_deep_floor_alone_is_refused_before_any_charge() {
    let end = SLOPE_FOOT + Vec3::X * 2000.0;
    assert_eq!(layers(end), [-19_632], "vacuum guard: only the deep floor");
    let mut t = grounded(vec![rows::blink_mount()]);
    stand(&mut t, SLOPE_FOOT);
    let cast = on_self(CASTING, rows::BLINK_MOUNT);
    let effects = t.judge(&cast);
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    assert!(!lands(&effects), "refused before the landing: no charge");
    t.send(cast);
    assert_eq!(t.me().position, SLOPE_FOOT);
    assert!(t.me().combat.cooldowns.is_empty(), "no cooldown");
}

/// P9-310: `Escape` lands within the Karus town's radius on a layer of the 17.0.0 cell under it, never
/// at the town point's own height or on the deep floor.
#[test]
fn escape_on_dorion_17_lands_on_the_ground_of_the_town() {
    let mut t = grounded(vec![escape()]);
    t.cast_self(ESCAPE);
    let landing = t.me().position;
    let rounding = 2.0 * KARUS_TOWN.abs().max_element() * f32::EPSILON;
    assert!(
        (landing - KARUS_TOWN).truncate().length() <= KARUS_TOWN_RADIUS + rounding,
        "{landing}"
    );
    let surface = landing.z - PLAYER_HALF_HEIGHT_CM;
    assert_eq!(surface.fract(), 0.0, "{landing}: whole cm");
    let cell = layers(landing);
    assert!(cell.contains(&(surface as i32)), "{landing}: {cell:?}");
    assert_ne!(landing.z, KARUS_TOWN.z, "not the point's own height");
    assert!(surface > -19_000.0, "the terrain, never the deep floor");
    assert_eq!(t.me().mana, 3336 - 30, "vacuum guard: Escape landed");
}
