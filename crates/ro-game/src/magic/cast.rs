//! The cast validation (plan Phase 3 Task 25; study S19, `magst` §2.2): **one read-only function
//! with a stage argument**, run at every phase of a cast ([`validate`]). It charges nothing and
//! changes nothing, so a refused cast costs nothing at either phase; the clock is read once per
//! request. A monster's cast is the same call without an owning player.
//!
//! The chain, in HDKO's order without the rows the study rules out:
//!
//! 0. a skill whose leg is not built (review I-6): a first effect of a type-3 direct type that is
//!    not built (G-P3-84; re-review n-2) is refused at both phases with `failed_type` 0 (registered
//!    guess), so that no cast reports success, or charges, for nothing ([`leg_not_built`]). Since
//!    Task 25b the `Type1` 2 arrows (the 0x21 leg, [`super::release`]), the type-1 area and the
//!    sacrifices 113 and 115 are built. A first effect of types 5 to 9 or 18 this server does not
//!    execute is refused the same way (Task 31, [`super::unbuilt`]: the type-5 kinds outside 3, 4
//!    and 7 and kind 4's self revive without a carrier, type 6, the type-7 kinds outside 1 and 2,
//!    the event jump, the type-9 states without a Rise row, the placed actors
//!    until their record exists, the monster summon and action 254, Provoke (255 is built, K344);
//!    mounts and pets are built since Phase 4 Task 13);
//! 1. the area skill rule (K140 U-3): a skill on the blocked list of the caster's class inside a
//!    special skill area is refused, an enabled list restricts to its skills; (1b) where the castle war runs, its
//!    refused skills, and those it refuses on its gates and monument (PN 10.0.6, [`gates::castle_war_rule`]); (1c) a
//!    player's skill that teleports it inside a teleport-closed area of the level (RE A5/E5,
//!    [`super::teleport_area`]); (1d) where Titan's Arena's fight runs, its refused skills (P11-101,
//!    [`gates::titan_arena_rule`]);
//! 2. the cast-bar interrupt, only at the landing of a cast-bar skill or the release of an arrow
//!    skill (Task 25b review I-2): no open cast, or another skill
//!    open (a typed violation), a caster that did not come to rest after the open or stands farther than
//!    `CastAnchorToleranceCm` from its place ([`super::rest`]; judged again at apply; whether being hit
//!    breaks a cast is Rise's own open rule, `animation_break_success_rate`: not built);
//!    a caster that was stunned or frozen since the open, even if the lock is over by now (official
//!    patch 17.0.0, row 15: "If your character becomes locked during a skill animation, the skill
//!    will fail."; judged again at apply);
//! 3. the caster's state: cannot act (its freeze slot holds: a stun or a freeze, Task 28; that a
//!    stun also blocks casting is official since patch 17.0.0, row 15; a blind, `BuffType` 20, blocks every
//!    skill but the use of an item until it ends, K281/K282, with the stun's refusal: no official reply is
//!    known, guessed), dead (a
//!    self revive of type-5 kind 4 wants its caster dead instead, Task 31), riding (K323, K329: no skill
//!    but the mount's, the pet's, a harmless item's and the mount race's Blink,
//!    [`super::gates::mounted`]), class, level, learned
//!    points (Rise: class = `skill_page_id / 10`, category =
//!    `skill_page_id % 10`, `required_skill_points`; silence has no Rise row built);
//! 4. the cast time: measured on the server's clock, never a refusal while its unit is unresolved
//!    (D-11, study S20; [`CastTiming`]);
//! 5. the skill's nation (`skill_page_id / 1000`);
//! 6. the caster of an offensive skill or the single enemy target blinks (K111);
//! 7. the weapon the skill needs (`item_group` 1 dagger, 7 bow, 11 staff; 0 and 9 are open and pass);
//! 8. a buff of the skill's `BuffType` already active on the single target (or a speed-up while a
//!    slow runs): refused before any charge, the old one keeps running (Task 28, `guessed (HDKO)`
//!    `ME:3560-3569`); a debuff refreshes and passes; an area cast skips such a victim at the
//!    landing;
//! 9. the cooldown; an arrow release within `ARCHERY_RELEASE_FLOOR` of the caster's last one (Task
//!    25b, `guessed (HDKO)`); a placed actor of a caster at its live cap (Task 31); a warp to the
//!    resurrection point the town return's rules refuse (Phase 4 Task 38c);
//! 10. the target relationship: one router maps `SkillMoral` to a test; an area cast skips it and
//!     filters each candidate at the landing ([`super::area`]); a swap's target under `TP Block`
//!     (P9-308);
//! 11. the required item is present, as many pieces as the release takes (`FlySkillConsume`: a
//!     `Type1` 2 skill's `NeedArrow`, judged at its open and at its release, Task 25b; the six
//!     arrow-area skills of `Type1` 3 land on c2s 0x19 and are judged here, review I-2); the landing's
//!     apply judges the item again and consumes it ([`super::landing`]);
//! 12. enough MP; a sacrifice of HP (direct type 115) needs more HP than it gives up (Task 25b,
//!     registered guess: the sacrifice never kills);
//! 13. the range to the single target: the client's gate ([`super::reach`]) on the server's
//!     positions, widened by `CastLandingRangeFactor` at a cast-bar landing; an arrow also within
//!     `ArrowReachCm`; a moral the gate does not measure (the corpse of a friend) within the
//!     server's own reach (Task 31, `guessed (HDKO)`);
//! 14. the ground point of an area cast within the range plus `CastGroundSlackCm` of the caster
//!     (R-PROTO-7: a client point is never trusted); and (14b) no place the skill puts its caster
//!     (a forward or backward warp, a dash, a portal's exit) without ground under it (K306,
//!     `gates::destination`).
//!
//! **Not taken** (`magst` §7): `use_standing`, the stamina and HP costs (constant 0), KO's potion gates
//! on `ItemGroup` 9, the per-type throttle, event targets, transform prerequisites, and `SuccessRate`
//! as a cast roll: it is never rolled as a cast chance (`magst` finding 7).

use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::{CastRange, MagicDef, MagicEffect, MagicTable, MagicType4};
use ro_protocol::enums::SkillMoral;

pub use super::refusal::CastRefusal;

use super::costs::{ReleaseInputs, release_costs};
use super::gates;
use super::reach::{
    arrow_reach_cm, client_measures, in_arrow_reach, in_attack_range, in_server_reach,
};
use super::settings::MagicSettings;
use crate::combat::CombatFields;
use crate::combat::target::TargetRefusal;
use crate::combat::validate::distance_m;
use crate::instance::InstanceView;
use crate::item::Container;
use crate::player::Player;
use crate::unit::{Life, Unit, UnitRef};

/// Which request of a cast is judged (D-11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastStage {
    /// Phase 1 of a cast-bar skill: the cast opens, nothing is charged.
    Open,
    /// Phase 3 of a cast-bar skill, or the only request of an instant skill: the cast lands.
    Land,
}

/// The target of a cast after normalisation (pre-flight M2): the caster's own id, no target or a
/// self skill mean the caster; an area skill is always a ground cast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CastTarget {
    /// The caster itself.
    Caster,
    /// One unit of the instance.
    Unit(UnitRef),
    /// A unit the instance does not know (refused at the relationship gate).
    Unknown,
    /// An area centred on a point, cm.
    Ground(Vec3),
    /// No target: an arrow released without an aimed target (c2s 0x21/0x02, Task 25b).
    Aimless,
}

/// The caster as the chain reads it.
#[derive(Debug, Clone, Copy)]
pub struct Caster<'a> {
    /// Which unit casts.
    pub who: UnitRef,
    /// Its unit core.
    pub unit: &'a Unit,
    /// The owning player; `None` for a monster.
    pub owner: Option<&'a Player>,
    /// The fields the damage bodies read.
    pub fields: &'a CombatFields,
}

/// The cast time measured at a cast-bar landing (study S20).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CastTiming {
    /// The time between the open and the landing on the server's clock.
    pub elapsed: Duration,
    /// The nominal time: the raw `CastTime` read as tenths of a second (a registered guess), or the
    /// bow's draw for an arrow skill.
    pub nominal: Duration,
    /// Sooner than `CastTimeLenientPercent` of the nominal time: logged as a violation, still lands.
    pub early: bool,
}

/// What the chain resolved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Resolved {
    /// A single target (the caster itself for a self cast).
    Single(UnitRef),
    /// An area centred on a point, cm.
    Area(Vec3),
    /// The caster's party (`Moral` 6, Phase 6 Task 7b): the members are taken at the landing
    /// ([`super::party::targets`]).
    Party,
    /// An arrow released without a target (c2s 0x21/0x02): it pays and lands nothing.
    Aimless,
}

/// A cast that passed the chain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CastPlan {
    /// Whom or where it lands.
    pub target: Resolved,
    /// The skill has a cast bar.
    pub cast_bar: bool,
    /// The cast time of a cast-bar landing.
    pub timing: Option<CastTiming>,
    /// The open cast a landing takes (its `opened_at`), judged and consumed at apply with the costs,
    /// so that one open cast lands once (Task 25b review I-1); `None` for a landing without one.
    pub opened_at: Option<Instant>,
    /// The point the request named (mode 2, not the zero point), also for a skill that resolved to
    /// a single target: a type-8 forward warp takes only its direction (Task 31, R-PROTO-7).
    pub point: Option<Vec3>,
}

/// The page divisor of the class (`skill_page_id / 10`) and of the nation (`/ 1000`; `magic.md` 4.2,
/// client code 0x1456B54F5).
const NATION_DIVISOR: i32 = 1000;
/// `Type1` of a weapon skill.
pub(super) const TYPE_MELEE: u8 = 1;
/// `Type1` of an arrow.
pub(crate) const TYPE_ARROW: u8 = 2;
/// Tenths of a second per raw `CastTime` unit (KO's unit; the registered guess of D-11).
const CAST_TIME_UNIT_MS: f32 = 100.0;
/// How long a shot takes: an arrow leaves with the notify of the bow's animation, which has nothing to
/// do with the skill's `CastTime`. Observed in 117 official shots of five skills (`CastTime` 13 and 15):
/// s2c 0x21 0.306 to 0.526 s after s2c 0x19, median 0.40 s (`docs/phase-4/re-combat.md`).
const BOW_DRAW: Duration = Duration::from_millis(400);
/// Centimetres per metre.
const CM_PER_M: f32 = 100.0;

/// Whether `magic` is a ground (area) cast: the area morals of the catalog enum (`MORAL_AREA_*`,
/// `MORAL_SELF_AREA`).
pub fn is_area(moral: SkillMoral) -> bool {
    matches!(
        moral,
        SkillMoral::MoralAreaEnemy
            | SkillMoral::MoralAreaFriend
            | SkillMoral::MoralAreaAll
            | SkillMoral::MoralSelfArea
            | SkillMoral::MoralAreaFriendOnlyking
            | SkillMoral::MoralAreaFriendTargetBased
            | SkillMoral::MoralAreaEnemyTargetBased
            | SkillMoral::MoralAreaEnemyOnlyMonster
            | SkillMoral::MoralAreaEnemyOnlyPlayer
    )
}

/// Whether a skill of `moral` attacks: the enemy morals, single (`Empathy`'s 19 included) and area.
pub fn is_offensive(moral: SkillMoral) -> bool {
    matches!(
        moral,
        SkillMoral::MoralEnemy
            | SkillMoral::MoralAnimal1
            | SkillMoral::MoralAreaEnemy
            | SkillMoral::MoralAreaEnemyTargetBased
            | SkillMoral::MoralAreaEnemyOnlyMonster
            | SkillMoral::MoralAreaEnemyOnlyPlayer
    )
}

/// Whether `def` has a cast bar: a raw `CastTime` of at least `CastBarFromCastTime` (registered
/// guess: 0 and 5 land on their only request, 15 opens and lands; D-11).
pub fn has_cast_bar(def: &MagicDef, settings: &MagicSettings) -> bool {
    def.base.cast_time.0 >= settings.cast_bar_from
}

/// The nominal cast time: the raw `CastTime` read as tenths of a second.
pub fn nominal_cast_time(def: &MagicDef) -> Duration {
    Duration::try_from_secs_f32(def.base.cast_time.0 * CAST_TIME_UNIT_MS / 1000.0)
        .unwrap_or(Duration::ZERO)
}

/// When the open cast of `def` opened at `now` times out: its nominal cast time and the settings'
/// open-timeout extra after `now`; `None` when that leaves the clock's range (final review A I-3).
pub fn open_expiry(def: &MagicDef, settings: &MagicSettings, now: Instant) -> Option<Instant> {
    let window = nominal_cast_time(def).checked_add(settings.open_timeout_extra)?;
    crate::deadline::deadline(now, window)
}

/// Whether `def` is an arrow skill: `Type1` 2, or one of the arrow-area skills with a type-2 row the
/// damage core forces into the arrow leg.
pub fn is_arrow_skill(def: &MagicDef, has_type2_row: bool) -> bool {
    def.base.first_effect_type == TYPE_ARROW
        || (has_type2_row && crate::combat::skill_damage::is_arrow_area_skill(def.base.magic_id.0))
}

/// The chain (module documentation) for `magic` cast by `caster` at `target` at `stage`.
///
/// # Errors
/// The first gate that refuses.
pub fn validate(
    caster: &Caster<'_>,
    magic: &MagicDef,
    target: CastTarget,
    stage: CastStage,
    view: &InstanceView<'_>,
    now: Instant,
) -> Result<CastPlan, CastRefusal> {
    let content = view.content();
    let settings = MagicSettings::from_mechanics(&content.mechanics);
    // 0. A skill this server never casts, whoever asks.
    if let Some(refusal) = never_cast(magic, &content.magic) {
        return Err(refusal);
    }
    let base = &magic.base;
    let cast_bar = has_cast_bar(magic, &settings);
    // An arrow skill opens on its phase 1 whatever its cast time and lands on its release, which
    // always needs that open cast (Task 25b review I-2).
    let needs_open = cast_bar || base.first_effect_type == TYPE_ARROW;
    // 1. The area skill rule.
    if let Some(owner) = caster.owner {
        gates::area_rule(view, owner, magic, caster.unit.position)?;
        // 1b. The castle war's own limits (PN 10.0.6).
        gates::castle_war_rule(view, magic, target)?;
        // 1c. A teleport-closed area of the level (RE A5/E5).
        super::teleport_area::caster_area(view, magic, caster.unit.position)?;
        // 1d. Titan's Arena's own limits (P11-101).
        gates::titan_arena_rule(view, magic)?;
    }
    // 2. The cast-bar interrupt. A cast time the clock cannot measure (a content value far beyond
    // any real one: its lenient floor, or the open's timeout, leaves the clock's range) refuses the
    // open and the landing alike, so nothing is charged (final review A I-3).
    let nominal = nominal_cast_time(magic);
    let floor = crate::deadline::scaled(nominal, settings.lenient_percent);
    let unmeasurable = floor.is_none()
        || (stage == CastStage::Open && open_expiry(magic, &settings, now).is_none());
    if needs_open && unmeasurable {
        return Err(CastRefusal::CastTimeOutOfRange);
    }
    let mut timing = None;
    let mut opened_at = None;
    if needs_open && stage == CastStage::Land {
        let open = caster
            .unit
            .combat
            .open_cast
            .ok_or(CastRefusal::NoOpenCast)?;
        if open.magic != base.magic_id {
            return Err(CastRefusal::OtherSkillOpen);
        }
        if open.locked {
            return Err(CastRefusal::LockedDuringCast);
        }
        // A landing after the release of the lock comes only on its way (Phase 4 Task 23 fix round,
        // review M-1; the bound is guessed): the observers were told that the cast ended.
        if open
            .released_at
            .is_some_and(|at| now > crate::deadline::lock_until(at, super::rest::STATE_INTERVAL))
        {
            return Err(CastRefusal::GivenUp);
        }
        // The caster's place, judged here when no state of this tick can change it, and again at the
        // landing's apply ([`super::rest`]).
        if open.rest.is_final(now)
            && open
                .rest
                .left(caster.unit.position, settings.anchor_tolerance_cm)
        {
            return Err(CastRefusal::Interrupted);
        }
        opened_at = Some(open.opened_at);
        // 4. The cast time, measured (step 4 needs the open cast of step 2).
        let elapsed = now.saturating_duration_since(open.opened_at);
        let (nominal, floor) = if base.first_effect_type == TYPE_ARROW {
            let floor = crate::deadline::scaled(BOW_DRAW, settings.lenient_percent);
            (BOW_DRAW, floor)
        } else {
            (nominal, floor)
        };
        let floor = floor.ok_or(CastRefusal::CastTimeOutOfRange)?;
        timing = Some(CastTiming {
            elapsed,
            nominal,
            early: elapsed < floor,
        });
    }
    // 3. The caster's state.
    if caster.unit.is_frozen(now) {
        return Err(CastRefusal::CannotAct);
    }
    gates::debuffed(caster.unit, magic, &content.magic, now)?;
    // A self revive (Task 31, type-5 kind 4) wants its caster dead; every other skill a living one.
    let dead = matches!(caster.unit.life, Life::Dead { .. }) || caster.unit.health <= 0;
    if dead != super::types::revives_caster(magic) {
        return Err(if dead {
            CastRefusal::Dead
        } else {
            CastRefusal::NotDead
        });
    }
    if let Some(owner) = caster.owner {
        // A rider of the mount race casts nothing at the gate before it opens (PN 3.2.2) nor through the finish
        // (PN 5.0.3): its room put it out of the fight ([`crate::event::side::EventSide::Out`]).
        if caster.unit.combat.event_side == Some(crate::event::side::EventSide::Out) {
            return Err(CastRefusal::OutOfTheRace);
        }
        // K323: a rider casts no skill but its mount's and pet's and a harmless item's.
        gates::mounted(owner, magic)?;
        // Phase 8 Task 19: the punishments of kinds 5 and 9.
        gates::punished(caster.who, magic, &content.magic, view)?;
        super::active::active(owner, magic)?;
        if !crate::buff::gains::level_admits(magic, owner.level, content) {
            return Err(CastRefusal::ItemLevel);
        }
        // 5. The nation.
        let nation = base.skill_page_id / NATION_DIVISOR;
        if base.class.is_some() && nation != i32::from(u8::from(owner.nation)) {
            return Err(CastRefusal::OtherNation);
        }
        // 6. The caster blinks (K111: it cannot attack): an offensive cast is refused; a self buff
        // or a heal is not an attack (registered guess).
        if !owner.can_attack() && is_offensive(base.target) {
            return Err(CastRefusal::Blinking);
        }
        // 7. The weapon.
        gates::weapon(caster.fields, base.item_group.0)?;
        gates::stealth_weapon(owner, magic, content)?;
    }
    // 9. The cooldown: the skill's own, and for a potion its potion lock (K164).
    if super::potion::on_cooldown(&caster.unit.combat.cooldowns, magic, &content.magic, now) {
        return Err(CastRefusal::Cooldown);
    }
    // 9. The archery release floor (Task 25b review I-1): a release within it of the last one.
    if stage == CastStage::Land
        && base.first_effect_type == TYPE_ARROW
        && caster.unit.combat.arrows.within_floor(now)
    {
        return Err(CastRefusal::ReleaseFloor);
    }
    // 9b. The live cap of placed actors (Task 31, review m-2): before any charge.
    gates::live_cap(caster, magic, view)?;
    // 9c. The town return's rules for a warp to the resurrection point, before any charge.
    gates::town_warp(caster, magic, view, now)?;
    let has_type2_row = content.magic.type2_row_of(base.magic_id).is_some();
    let arrow = is_arrow_skill(magic, has_type2_row);
    // 10. The target relationship (a ground cast skips it).
    let resolved = gates::relationship(caster, magic, target, view)?;
    // 10b. A boss is spared by a percent drain.
    gates::boss(magic, resolved, view)?;
    // 10c. A swap's target that cannot teleport (P9-308).
    gates::target_teleport(magic, resolved, view, now)?;
    // 10d. A swap's target in a teleport-closed area (RE A5/E5).
    super::teleport_area::target_area(view, magic, resolved)?;
    // 8. A buff of the skill's kind already active on the single target (it needs the target).
    gates::active_buff(caster, magic, resolved, view)?;
    // 8b. One consumable heal over time on the target (K168).
    gates::heal_over_time(caster, magic, resolved, view)?;
    if let Some(owner) = caster.owner {
        // 11. The item, as many uses as the release takes (a `Type1` 2 skill's `NeedArrow`): pieces, or
        // the uses a piece holds.
        let row = content.magic.type2_row_of(base.magic_id);
        let costs = release_costs(base, row, ReleaseInputs::default());
        if let Some((item, count)) = costs.item {
            let def = content.items.get(item);
            let ended = |end: jiff::Timestamp| end.as_second() <= view.unix_s();
            let held: u64 = owner
                .inventory
                .entries(Container::Inventory)
                .filter(|e| e.item.item == item && !owner.inventory.is_locked(e.at))
                .filter(|e| !e.item.expires_at.is_some_and(ended))
                .map(|e| u64::from(def.map_or(e.item.amount, |def| e.item.uses(def))))
                .sum();
            if held < u64::from(count) {
                return Err(CastRefusal::ItemMissing);
            }
        }
        // 12. The MP, and the HP of a sacrifice.
        if caster.unit.mana < base.mana_cost {
            return Err(CastRefusal::NotEnoughMana);
        }
        gates::sacrifice(caster, magic)?;
    }
    // An arrow's reach is flat at its release, a thrown weapon's its own (`ArrowReachCm`, HDKO's archer reach replaces the
    // cast-bar widening, `MagicEngine.cpp:4176`; Task 25b review I-3), whatever target it names.
    let factor = if cast_bar && stage == CastStage::Land && !arrow {
        settings.landing_range_factor
    } else {
        1.0
    };
    match resolved {
        // 13. The range to a single target.
        Resolved::Single(unit) if unit != caster.who => {
            let Some(other) = view.unit(unit) else {
                return Err(CastRefusal::WrongTarget(TargetRefusal::Gone));
            };
            let dist = distance_m(caster.unit.position, other.position);
            let row = content.magic.type2_row_of(base.magic_id);
            if !in_attack_range(caster.fields, base, row, dist, factor) {
                return Err(CastRefusal::OutOfRange);
            }
            // A moral the client's gate does not measure (the corpse of a friend): the server's own
            // reach (Task 31 fix round 4, `guessed (HDKO)`).
            if caster.owner.is_some()
                && !client_measures(base.target)
                && !in_server_reach(base, dist, factor)
            {
                return Err(CastRefusal::OutOfRange);
            }
            if arrow
                && !in_arrow_reach(
                    caster.unit.position.distance(other.position),
                    arrow_reach_cm(base, row, settings.arrow_reach_cm),
                    factor,
                )
            {
                return Err(CastRefusal::OutOfRange);
            }
        }
        Resolved::Single(_) | Resolved::Party | Resolved::Aimless => {}
        // 14. The ground point.
        Resolved::Area(point) => {
            let bound = match base.cast_range {
                CastRange::Any => None,
                CastRange::SelfOrWeapon => Some(settings.ground_slack_cm),
                CastRange::Metres(m) => Some(m * CM_PER_M + settings.ground_slack_cm),
            };
            if bound.is_some_and(|b| caster.unit.position.distance(point) > b) {
                return Err(CastRefusal::GroundTooFar);
            }
        }
    }
    let point = match target {
        CastTarget::Ground(point) => Some(point),
        _ => None,
    };
    // 14b. A destination of the caster without ground (K306).
    gates::destination(caster, magic, resolved, point, view)?;
    Ok(CastPlan {
        target: resolved,
        cast_bar,
        timing,
        opened_at,
        point,
    })
}

/// Why no cast of `def` ever passes, whatever the caster and the target (gate 0): no first effect,
/// a leg that is not built, or a first row of types 5 to 9 or 18 this server does not execute (Task 31).
/// [`validate`] asks it first, and the skill matrix reads it ([`crate::audit`], K224).
pub fn never_cast(def: &MagicDef, magic: &MagicTable) -> Option<CastRefusal> {
    if def.base.first_effect_type == 0 || def.lacks_first_row() {
        return Some(CastRefusal::NoEffect);
    }
    if leg_not_built(def, magic.type2_row_of(def.base.magic_id).is_some()) {
        return Some(CastRefusal::LegNotBuilt);
    }
    super::unbuilt::first(def, magic).map(CastRefusal::NotBuilt)
}

/// Whether the leg of `def` is not built (gate 0, review I-6): a first effect that is a type-3 row
/// [`super::type3::plan`] does not build ([`super::type3::builds`]: the direct types without a model,
/// the MP-over-time foods; re-review n-2), except the six arrow-area skills with their type-2 row
/// (`has_type2_row`), which deal through the arrow leg. It is refused before anything is charged, so
/// that it never lands with s2c 0x20 success, or refuses with its MP spent. Task 25b built the
/// `Type1` 2 arrows (G-P3-81), the type-1 area and the sacrifices 113 and 115 (G-P3-84). An item whose
/// buff has no built effect is refused here too (K222).
pub fn leg_not_built(def: &MagicDef, has_type2_row: bool) -> bool {
    let base = &def.base;
    let arrow_area =
        has_type2_row && crate::combat::skill_damage::is_arrow_area_skill(base.magic_id.0);
    let vital = matches!(&def.first, Some(MagicEffect::Vital(row)) if !arrow_area && !super::type3::builds(row));
    vital || uses_an_item_for_nothing(def)
}

/// Whether `def` is an item's own magic (a scroll, a food) whose every effect is a buff that changes
/// nothing here ([`crate::buff::has_effect`]), or a profession's buff that adds 0 %
/// ([`crate::buff::profession::adds_nothing`]): refused, so that no use is taken for nothing (K222).
pub fn uses_an_item_for_nothing(def: &MagicDef) -> bool {
    let for_nothing = |row: &MagicType4| {
        !crate::buff::has_effect(crate::buff::BuffType(row.buff_type))
            || crate::buff::profession::adds_nothing(row)
    };
    crate::buff::saved::item_buff(&def.base)
        && [&def.first, &def.second]
            .into_iter()
            .flatten()
            .all(|row| matches!(row, MagicEffect::Buff(row) if for_nothing(row)))
}

/// Whether `def` deals magic damage at once or over time (a type-3 row with a negative amount): the
/// landing of such a cast-bar skill announces phase 3 (the captured `Sun Blast`, `Hellfire`,
/// `Fire Blow`, `Last Rage`; buffs and heals announce only phase 1, `magst` finding 1).
pub fn deals_magic_damage(def: &MagicDef) -> bool {
    [&def.first, &def.second].into_iter().any(|row| {
        matches!(row, Some(MagicEffect::Vital(r)) if r.first_damage < 0 || r.damage_over_time < 0)
    })
}
