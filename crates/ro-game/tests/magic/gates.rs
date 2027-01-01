//! The validation chain of a cast (study S19, `magst` §2.2): the area skill rule (K140 U-3, G-P3-34),
//! the class and points, the cooldown (G-P3-20), the range in metres, the ground point, the decoding
//! of a request (G-P3-32), and the chain's read-only nature.

use std::time::Duration;

use glam::Vec3;
use ro_content::{
    CharacterClass, MagicId, PlayerClass, RawSuccessRate, Rotation, SkillArea, SkillAreaRegion,
    SkillRuleList,
};
use ro_game::effect::Effect;
use ro_game::magic::{CastRefusal, CastStage, CastTarget, Caster, validate};
use ro_game::unit::UnitRef;
use ro_protocol::enums::{SkillFailedType, SkillMoral};

use crate::harness::{
    CASTING, Cast, every_skill, flatten, has_violation, on_self, result_of, targeted,
};
use crate::rows::{self, CHOSEN, HEALING_SPRING, HOLY_SHOCK_II, SPRINT_112, SUPERIOR_IMPACT};

const MS: fn(u64) -> Duration = Duration::from_millis;

/// A skill of another class is refused with s2c 0x20 and recorded; so is one the caster has not
/// learned (the points of its category).
#[test]
fn unlearned_or_other_class_skill_is_refused_and_recorded() {
    let mut c = Cast::new(every_skill(), 20_000);
    let monster = c.w.monster_actor();
    c.player_mut().class = PlayerClass::Warlord;
    let effects = c.judge(&targeted(CASTING, SUPERIOR_IMPACT, monster));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    assert!(has_violation(&effects), "another class's skill");
    c.player_mut().class = PlayerClass::Paladin;
    c.player_mut().skill_points[8] = 9;
    let effects = c.judge(&targeted(CASTING, SUPERIOR_IMPACT, monster));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    assert!(has_violation(&effects), "not learned");
    // Vacuum guard: with its 10 master points it lands.
    c.player_mut().skill_points[8] = 10;
    let effects = c.judge(&targeted(CASTING, SUPERIOR_IMPACT, monster));
    assert_eq!(result_of(&effects), Some(None));
    assert!(!has_violation(&effects));
}

/// A cast inside its cooldown is refused with s2c 0x20 (`failed_type` 0, as the 10 captured
/// `Superior Impact` refusals); the stamp is `ReCastTime` 0.5 s less the 10 % grace.
#[test]
fn cast_inside_its_cooldown_is_refused_with_the_client_code() {
    let mut c = Cast::new(every_skill(), 50_000);
    let monster = c.w.monster_actor();
    c.send(targeted(CASTING, SUPERIOR_IMPACT, monster));
    let mana = c.unit().mana;
    assert_eq!(mana, 3336 - 280);
    c.wait(MS(350));
    let effects = c.judge(&targeted(CASTING, SUPERIOR_IMPACT, monster));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    assert!(
        !has_violation(&effects),
        "a cooldown refusal is no violation"
    );
    // 0.4 s after the landing: refused, nothing charged.
    c.send(targeted(CASTING, SUPERIOR_IMPACT, monster));
    assert_eq!(c.unit().mana, mana, "refused: nothing charged");
    // 0.45 s after the landing the skill is ready again.
    c.wait(MS(50));
    let effects = c.judge(&targeted(CASTING, SUPERIOR_IMPACT, monster));
    assert_eq!(result_of(&effects), Some(None));
}

/// G-P3-20 (closed by Task 28): a recast inside the cooldown or while the buff runs is refused, so it
/// never extends the speed buff; the buff ends with the first landed cast's.
#[test]
fn recast_spam_does_not_extend_the_speed_buff() {
    let mut c = Cast::new(every_skill(), 20_000);
    // The caster's MP regeneration (Task 29) is stopped: only the casts change its MP here.
    c.player_mut().unit.next_regen_at = None;
    c.send(on_self(CASTING, SPRINT_112));
    let start = c.w.clock_now();
    let sprint = ro_game::buff::BuffType::SPEED;
    let end = c.unit().buffs.get(sprint).expect("Sprint runs").ends_at;
    assert_eq!(end - start, Duration::from_secs(10));
    assert_eq!(
        c.unit().speed.slot,
        ro_game::movement::SpeedSlot::Percent(150)
    );
    // Every 300 ms (a 250 ms wait and the cast's tick) for 9 s.
    for _ in 0..30 {
        c.wait(MS(250));
        c.send(on_self(CASTING, SPRINT_112));
    }
    // Refused every time (the cooldown, then the active buff, gate 8).
    assert_eq!(c.unit().mana, 3336 - 2, "charged once");
    assert_eq!(
        c.unit().buffs.get(sprint).unwrap().ends_at,
        end,
        "never extended"
    );
    c.wait(Duration::from_secs(1));
    assert!(
        c.unit().buffs.get(sprint).is_none(),
        "the buff ends at 10 s"
    );
    assert_eq!(c.unit().speed.slot, ro_game::movement::SpeedSlot::Neutral);
}

/// The validation reads and never writes: the instance is the same after any number of calls, at
/// both stages, refused or passed.
#[test]
fn validation_never_mutates() {
    let c = Cast::new(every_skill(), 20_000);
    let before_player = c.w.instance.player(c.p).unwrap().player.clone();
    let before_monster = c.w.monster().unit.clone();
    let view = c.w.instance.view();
    let player = &c.w.instance.player(c.p).unwrap().player;
    let fields = ro_game::combat::stats::player_fields(player, &view.content().items);
    let caster = Caster {
        who: UnitRef::Player(c.p),
        unit: &player.unit,
        owner: Some(player),
        fields: &fields,
    };
    let now = c.w.clock_now();
    for id in [SUPERIOR_IMPACT, HEALING_SPRING, HOLY_SHOCK_II, CHOSEN] {
        let def = view.content().magic.get(MagicId(id)).unwrap();
        for stage in [CastStage::Open, CastStage::Land] {
            for target in [CastTarget::Caster, CastTarget::Unit(UnitRef::Npc(c.w.npc))] {
                let _ = validate(&caster, def, target, stage, &view, now);
            }
        }
    }
    assert_eq!(c.w.instance.player(c.p).unwrap().player, before_player);
    assert_eq!(c.w.monster().unit, before_monster);
}

/// The range is judged in metres on the server's positions (`Holy Shock II` 35 m); `Range` 300000
/// (`Chosen`) passes any distance; a refusal carries `RangeFailed`.
#[test]
fn range_is_judged_in_metres_and_special_ranges_disable_the_check() {
    let mut c = Cast::new(every_skill(), 20_000);
    let monster = c.w.monster_actor();
    let home = c.w.monster().unit.position;
    c.player_mut().unit.position = home + glam::Vec3::X * 3600.0;
    let effects = c.judge(&targeted(CASTING, HOLY_SHOCK_II, monster));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::RangeFailed))
    );
    c.player_mut().unit.position = home + glam::Vec3::X * 3500.0;
    let effects = c.judge(&targeted(CASTING, HOLY_SHOCK_II, monster));
    assert!(effects.iter().any(|e| matches!(e, Effect::OpenCast { .. })));
    // Chosen (a party buff, Range 300000): the caster itself at any place.
    c.player_mut().unit.position = home + glam::Vec3::X * 900_000.0;
    let effects = c.judge(&on_self(CASTING, CHOSEN));
    assert!(effects.iter().any(|e| matches!(e, Effect::OpenCast { .. })));
}

/// The ground point of an area cast beyond `Range` + `CastGroundSlackCm` (30 m + 24 m) is refused
/// with `RangeFailed`.
#[test]
fn ground_point_beyond_the_bound_is_refused() {
    // Arrow Shower on the Paladin's page (class 112, category 5) without its bow requirement, so
    // that the chain reaches the ground gate.
    let (mut base, effects) = rows::arrow_shower();
    base.skill_page_id = 1125;
    base.class = Some(PlayerClass::Paladin);
    base.category = Some(ro_content::SkillPointCategory::SkillPointCat1);
    base.item_group = ro_content::RawItemGroup(9);
    let mut c = Cast::new(vec![(base, effects)], 20_000);
    // Its arrow (gate 11 judges the arrow-area skills, review I-2).
    c.give(0, rows::ARROW_ITEM, 1, 9_000_002);
    let caster = c.unit().position;
    let far =
        crate::harness::at_point(CASTING, rows::ARROW_SHOWER, caster + glam::Vec3::X * 5401.0);
    let effects = c.judge(&far);
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::RangeFailed))
    );
    // Vacuum guard: 54 m opens the cast.
    let near =
        crate::harness::at_point(CASTING, rows::ARROW_SHOWER, caster + glam::Vec3::X * 5399.0);
    assert!(
        c.judge(&near)
            .iter()
            .any(|e| matches!(e, Effect::OpenCast { .. }))
    );
}

/// `SuccessRate` is never rolled as a cast chance: a skill of `SuccessRate` 0 lands every time.
#[test]
fn success_rate_is_never_rolled_as_a_cast_chance() {
    let (mut base, effects) = rows::superior_impact();
    base.success_rate = RawSuccessRate(0);
    base.cooldown = Duration::ZERO;
    let mut c = Cast::new(vec![(base, effects)], 1_000_000);
    let monster = c.w.monster_actor();
    for _ in 0..30 {
        let effects = c.judge(&targeted(CASTING, SUPERIOR_IMPACT, monster));
        assert_eq!(result_of(&effects), Some(None));
        c.send(targeted(CASTING, SUPERIOR_IMPACT, monster));
        c.player_mut().unit.mana = 3336;
    }
    assert!(c.monster_hp() < 1_000_000 - 30 * 1000);
}

/// G-P3-32: a phase other than 1 and 3, the cast modes 3 and 4 and a location that is not finite
/// are malformed (a violation, no reply); a targeted and a ground cast decode and resolve.
#[test]
fn targeted_and_ground_casts_decode_and_resolve() {
    let c = Cast::new(every_skill(), 20_000);
    let monster = c.w.monster_actor();
    let mut cast = targeted(CASTING, SUPERIOR_IMPACT, monster);
    cast.phase = ro_protocol::enums::MagicOpcodeBluePrint::MagicFlying;
    let effects = c.judge(&cast);
    assert!(has_violation(&effects) && result_of(&effects).is_none());
    let mut cast = targeted(CASTING, SUPERIOR_IMPACT, monster);
    cast.cast_mode = ro_protocol::enums::MagicSendType::BosYolla;
    assert!(has_violation(&c.judge(&cast)));
    let mut cast = on_self(CASTING, SPRINT_112);
    cast.target_pos_x = Some(f64::NAN);
    let effects = c.judge(&cast);
    assert!(has_violation(&effects) && result_of(&effects).is_none());
    // A targeted cast resolves the monster: the hit names it.
    let effects = flatten(&c.judge(&targeted(CASTING, SUPERIOR_IMPACT, monster)));
    assert!(
        effects.iter().any(
            |e| matches!(e, Effect::SkillHit { target: UnitRef::Npc(k), .. } if *k == c.w.npc)
        )
    );
    // Naming the caster's own actor is a self cast.
    let own = c.w.instance.player(c.p).unwrap().player.actor_id.get();
    let mut cast = targeted(CASTING, SPRINT_112, own);
    cast.target_registry = Some(ro_protocol::enums::ReplicationType::PlayerRep);
    assert_eq!(result_of(&c.judge(&cast)), Some(None));
}

/// P9-145 (`docs/phase-9/re-p9-145-0x19-modes-3-4.md`): the client's encoder
/// (`ServerPlayerMagicAttack` @0x1455639A0) only ever puts cast mode 1 or 2 on the wire (3928
/// official casts, modes 1 and 2 only); `BosYolla` (3) and `PartyId` (4) are folded into mode 2 (self,
/// zero point) and mode 1 (the party member as the target) before sending. A request of mode 3 or 4
/// is therefore one the client never sends: whatever its other fields and phase, it is exactly one
/// malformed-packet violation and nothing else, no s2c 0x20 reply and no landing.
#[test]
fn cast_modes_three_and_four_are_one_malformed_violation_and_never_answered() {
    use ro_game::violation::ViolationKind;
    use ro_protocol::enums::MagicSendType;

    use crate::harness::EFFECTING;

    let c = Cast::new(every_skill(), 20_000);
    let monster = c.w.monster_actor();
    let mut judged = 0_usize;
    for mode in [MagicSendType::BosYolla, MagicSendType::PartyId] {
        for phase in [CASTING, EFFECTING] {
            // Both captured shapes carrying the uncaptured mode: the mode-1 target block and the
            // mode-2 zero point.
            let mut with_target = targeted(phase, SUPERIOR_IMPACT, monster);
            with_target.cast_mode = mode;
            let mut with_point = on_self(phase, SPRINT_112);
            with_point.cast_mode = mode;
            for cast in [with_target, with_point] {
                let effects = c.judge(&cast);
                assert_eq!(
                    effects.len(),
                    1,
                    "mode {mode:?} phase {phase:?}: one effect only, got {effects:?}"
                );
                assert!(
                    matches!(
                        &effects[0],
                        Effect::Violation(v) if v.kind == ViolationKind::MalformedPacket
                    ),
                    "mode {mode:?} phase {phase:?}: a malformed-packet violation, got {effects:?}"
                );
                assert_eq!(
                    result_of(&effects),
                    None,
                    "mode {mode:?} phase {phase:?}: no s2c 0x20"
                );
                judged += 1;
            }
        }
    }
    // Vacuum guard (R-TEST-3): 2 modes x 2 phases x 2 shapes.
    assert_eq!(judged, 8);
}

/// E2E-A m-2: the 24 bytes after a mode 1 target are the Location vector (the aimed point of a
/// skill the client sends with a location, the zero vector of one it sends empty). Which skill
/// sends which is not imported (G-P3-146), so any finite vector is taken and the cast resolves its
/// target actor as before; a vector that is not finite is malformed (a violation, no reply).
#[test]
fn a_targeted_cast_takes_any_finite_location_and_refuses_one_that_is_not() {
    let c = Cast::new(every_skill(), 20_000);
    let monster = c.w.monster_actor();
    let mut cast = targeted(CASTING, SUPERIOR_IMPACT, monster);
    cast.target_location_x = Some(162_681.92);
    cast.target_location_y = Some(17_082.70);
    cast.target_location_z = Some(1_206.76);
    let effects = c.judge(&cast);
    assert!(
        !has_violation(&effects),
        "a finite aimed point is no violation"
    );
    assert!(
        flatten(&effects).iter().any(
            |e| matches!(e, Effect::SkillHit { target: UnitRef::Npc(k), .. } if *k == c.w.npc)
        ),
        "the target actor is hit"
    );
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for axis in 0..3 {
            let mut cast = targeted(CASTING, SUPERIOR_IMPACT, monster);
            match axis {
                0 => cast.target_location_x = Some(bad),
                1 => cast.target_location_y = Some(bad),
                _ => cast.target_location_z = Some(bad),
            }
            let effects = c.judge(&cast);
            assert!(
                has_violation(&effects) && result_of(&effects).is_none(),
                "axis {axis} = {bad}"
            );
        }
    }
}

/// The special skill area of `L_CastleDefenceWar` (G-P3-34's static export) placed in the test
/// level, with its 8 blocked skills: the mage list of the rows.
fn castle_defence_area(level_path: &str) -> SkillArea {
    let mut rules = std::collections::BTreeMap::new();
    rules.insert(
        (SkillRuleList::Blocked, u8::from(CharacterClass::Rogue)),
        [30_326_358, 30_325_374, 30_160_094, 30_160_694]
            .map(MagicId)
            .to_vec(),
    );
    rules.insert(
        (SkillRuleList::Blocked, u8::from(CharacterClass::Mage)),
        [30_320_522, 30_154_858, 30_320_529, 30_154_865]
            .map(MagicId)
            .to_vec(),
    );
    let region = SkillAreaRegion {
        location_cm: Vec3::new(-21_170.0, 17_530.0, 2120.0),
        rotation: Rotation {
            pitch_deg: 0.0,
            yaw_deg: 0.0,
            roll_deg: 0.0,
        },
        scale: Vec3::new(500.0, 517.427_06, 100.0),
        outline_cm: Vec::new(),
    };
    SkillArea::new(
        level_path.to_owned(),
        "BP_SpecialSkillArea_C_1".to_owned(),
        region,
        rules,
    )
    .unwrap()
}

/// K140 U-3: a skill on the blocked list of the caster's class inside the special skill area is
/// refused (s2c 0x20, `failed_type` 0, guessed); outside it, or another class's list, passes.
#[test]
fn area_skill_rule_refuses_a_blocked_skill_inside_the_area() {
    // A mage's blocked skill (30320522) as an instant self buff of the Archmage's page.
    let id = 30_320_522;
    let base = rows::base(
        id,
        1100,
        1,
        0,
        0,
        0.0,
        0.0,
        0.0,
        SkillMoral::MoralSelf,
        (4, 0),
        100,
        9,
    );
    let mut builder =
        crate::world::content(20_000).skill_area(castle_defence_area(crate::common::DORION_LEVEL));
    builder = builder.magic_def(base, vec![rows::buff(id, 6, 100, 10)]);
    let (sprint, sprint_rows) = rows::sprint();
    builder = builder.magic_def(sprint, sprint_rows);
    let mut w = crate::world::World::new(builder, 1);
    let p = w.add_player(7, 300.0);
    {
        let player = w.instance.player_mut(p).unwrap();
        player.class = PlayerClass::Archmage;
        player.nation = ro_content::Nation::Karus;
        player.unit.faction = ro_game::unit::Faction(ro_content::Nation::Karus);
        player.level = 82;
        player.skill_points[5] = 50;
        player.unit.max_mana = 1000;
        player.unit.mana = 1000;
        player.skill_bar = vec![ro_game::player::SkillShortcut {
            column: 0,
            slot: 0,
            fill: [0, 0],
            skill: id,
        }];
    }
    let judge = |w: &crate::world::World| {
        let placed = w.instance.player(p).unwrap();
        ro_game::magic::on_cast(
            &w.instance.view(),
            p,
            placed,
            &on_self(CASTING, id),
            w.clock_now(),
        )
    };
    // Outside the area (the monster's slot): it lands.
    assert_eq!(result_of(&judge(&w)), Some(None));
    // Inside it: refused.
    w.instance.player_mut(p).unwrap().unit.position = Vec3::new(0.0, 17_530.0, 2120.0);
    assert_eq!(
        result_of(&judge(&w)),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    // Its west face belongs to it; one centimetre further the skill lands again.
    for (x, expected) in [
        (-21_170.0, Some(Some(SkillFailedType::UnknowFailed))),
        (-21_171.0, Some(None)),
    ] {
        w.instance.player_mut(p).unwrap().unit.position = Vec3::new(x, 17_530.0, 2120.0);
        assert_eq!(result_of(&judge(&w)), expected, "x = {x}");
    }
    w.instance.player_mut(p).unwrap().unit.position = Vec3::new(0.0, 17_530.0, 2120.0);
    // The rule is per class: a Paladin inside the area casts its own skill (no priest list).
    w.instance.player_mut(p).unwrap().class = PlayerClass::Paladin;
    let placed = w.instance.player(p).unwrap();
    let mut placed_bar = placed.player.skill_bar.clone();
    placed_bar.push(ro_game::player::SkillShortcut {
        column: 0,
        slot: 1,
        fill: [0, 0],
        skill: rows::SPRINT_112,
    });
    w.instance.player_mut(p).unwrap().skill_bar = placed_bar;
    let placed = w.instance.player(p).unwrap();
    let effects = ro_game::magic::on_cast(
        &w.instance.view(),
        p,
        placed,
        &on_self(CASTING, rows::SPRINT_112),
        w.clock_now(),
    );
    assert_eq!(result_of(&effects), Some(None));
}

/// The validation's verdict on skill `id` cast by the caster at `target` (the open stage).
fn verdict(c: &Cast, id: i32, target: CastTarget) -> Result<(), CastRefusal> {
    let view = c.w.instance.view();
    let player = &c.w.instance.player(c.p).unwrap().player;
    let fields = ro_game::combat::stats::player_fields(player, &view.content().items);
    let caster = Caster {
        who: UnitRef::Player(c.p),
        unit: &player.unit,
        owner: Some(player),
        fields: &fields,
    };
    let def = view.content().magic.get(MagicId(id)).unwrap();
    validate(
        &caster,
        def,
        target,
        CastStage::Open,
        &view,
        c.w.clock_now(),
    )
    .map(|_| ())
}

/// Whether `verdict` is one of the tree gate's refusals (`gates::learned`).
fn tree_refusal(verdict: Result<(), CastRefusal>) -> Option<CastRefusal> {
    match verdict {
        Err(
            refusal
            @ (CastRefusal::NotLearned | CastRefusal::LevelTooLow | CastRefusal::OtherClass),
        ) => Some(refusal),
        _ => None,
    }
}

/// K184 (`docs/phase-4/skill-points.md` §7 item 9): the tree gate is the category points check. A
/// class skill whose category holds fewer than its `required_skill_points` is refused
/// `NotLearned`, with enough it passes; a master skill below level `required + 60` is refused
/// `LevelTooLow`; a category-0 skill needs no point; after a skill reset a castable tree skill is
/// refused again.
#[test]
fn the_tree_gate_is_the_category_points_check() {
    let mut c = Cast::new(every_skill(), 20_000);
    let me = CastTarget::Caster;
    let monster = CastTarget::Unit(UnitRef::Npc(c.w.npc));
    // `Healing Spring`: page 1125, category 5, 35 points.
    c.player_mut().skill_points[5] = 34;
    assert_eq!(
        tree_refusal(verdict(&c, HEALING_SPRING, me)),
        Some(CastRefusal::NotLearned)
    );
    c.player_mut().skill_points[5] = 35;
    assert_eq!(tree_refusal(verdict(&c, HEALING_SPRING, me)), None);
    // `Superior Impact`: page 1128, the master tree, 10 points: level 70 at least.
    c.player_mut().level = 69;
    assert_eq!(
        tree_refusal(verdict(&c, SUPERIOR_IMPACT, monster)),
        Some(CastRefusal::LevelTooLow)
    );
    c.player_mut().level = 70;
    assert_eq!(tree_refusal(verdict(&c, SUPERIOR_IMPACT, monster)), None);
    c.player_mut().skill_points[8] = 9;
    assert_eq!(
        tree_refusal(verdict(&c, SUPERIOR_IMPACT, monster)),
        Some(CastRefusal::NotLearned)
    );
    // `Sprint`: page 1120, category 0: no point needed.
    c.player_mut().skill_points = [0; 11];
    assert_eq!(tree_refusal(verdict(&c, SPRINT_112, me)), None);
    assert_eq!(
        verdict(&c, SPRINT_112, me),
        Ok(()),
        "vacuum guard: it passes"
    );

    // A reset takes a castable skill away again.
    c.player_mut().level = 82;
    c.player_mut().skill_points = [6, 0, 0, 0, 0, 60, 68, 2, 10, 0, 0];
    c.player_mut().gold = ro_util::Gold(100_000_000);
    assert_eq!(tree_refusal(verdict(&c, HEALING_SPRING, me)), None);
    let p = c.p;
    c.w.apply(vec![Effect::Progression {
        player: p,
        request: ro_game::progression::ProgressionRpc::ResetPoints {
            stats: false,
            free: true,
        },
    }]);
    assert_eq!(
        c.w.instance.player(c.p).unwrap().player.skill_points,
        [146, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        "the reset ran"
    );
    assert_eq!(
        tree_refusal(verdict(&c, HEALING_SPRING, me)),
        Some(CastRefusal::NotLearned)
    );
    assert_eq!(tree_refusal(verdict(&c, SPRINT_112, me)), None);
}

/// PN 3.2.2 and PN 5.0.3: a rider of the mount race whose room put it out of the fight (at the gate before it opens,
/// through the finish) casts nothing, not even a self buff; on its way it casts again.
#[test]
fn a_rider_out_of_the_race_casts_nothing() {
    use ro_game::event::side::EventSide;
    let mut c = Cast::new(every_skill(), 20_000);
    let me = CastTarget::Caster;
    assert_eq!(
        verdict(&c, SPRINT_112, me),
        Ok(()),
        "vacuum guard: it passes"
    );
    c.player_mut().unit.combat.event_side = Some(EventSide::Out);
    assert_eq!(verdict(&c, SPRINT_112, me), Err(CastRefusal::OutOfTheRace));
    c.player_mut().unit.combat.event_side = Some(EventSide::Free);
    assert_eq!(verdict(&c, SPRINT_112, me), Ok(()), "on the way");
}
