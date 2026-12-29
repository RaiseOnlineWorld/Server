//! The skills of a monster in a think pass (Phase 4 Task 38c): the scripted casts of its turns
//! (`npc_agree_mode`, [`ro_content::TurnCast`]) and the skill a field monster lands instead of the hit
//! of a swing (`content.npc_swing_skill`). Decisions only: the cast itself is judged and landed by
//! the one magic engine ([`crate::magic::monster`]).
//!
//! **A field monster** has no cast of its own: at the moment of a swing its skill lands instead of the
//! hit, at its row's chance (observed: 50 of 262 swings of two harpies, all behind the ordinary swing
//! record and none with a cast record; `docs/phase-4/monster-skills.md` section 2). The
//! template's wait between skills (1 to 20 s) does not fit those casts and is not read.
//!
//! **A scripted cast** has one clock per row. A health row fires as soon as the health enters its share, so
//! with the first damage for a share that begins high (observed: 13 of 15 fights of the Snowman), and then
//! after each of its waits; a time row waits from the start of the fight. The wait columns are read as
//! seconds times `MonsterTurnWaitPercent` (K243, K407 (4): 100 until a boss fight is recorded); a turn with a measured
//! wait (`content.npc_turn_wait`: the Snowman's two, which cast about four times as often as their columns say)
//! waits that instead of its columns ([`ro_content::AgreeNumbers::measured_waits`]). The skill's own
//! cooldown holds no turn back (observed). When a cast starts, the monster stands and its skill
//! is shown; a throw lands after `MonsterThrowDelayMs`, an area after `MonsterAreaHitDelayMs`, or after
//! `MonsterAreaWarningMs` when its row names a mark on the ground, at the place it was shown at. The areas
//! thrown around the monster land one after the other while it fights on.
//!
//! **What ends a cast:** the death, a stun, a freeze or a sleep of the monster, and a target lost or given
//! up. A monster that comes to rest starts every clock and count anew.
//!
//! Phase 7 adds the boss's health stages: [`TurnMemory::stage`] selects the rows and stays 0 until then.

use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::Vec3;
use rand::RngExt;
use ro_content::placement::random_point_within;
use ro_content::{
    AiProfile, MAX_STAGE_CASTS, MagicDef, MagicEffect, MagicId, SwingSkill, TurnAim, TurnCast,
};
use ro_protocol::enums::SkillMoral;

use super::AiSettings;
use super::chase::skill_range_cm;
use super::scan::{AiView, NpcCombat, UnitFacts, horizontal_cm};
use crate::magic::cast::{is_area, is_offensive};
use crate::magic::monster::{MonsterAim, MonsterCast, MonsterCastOrigin, can_land};
use crate::npc::Npc;

/// The upper end of the skill roll (`1 ..= 100`).
const PERCENT: u32 = 100;

/// The clock of one turn row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TurnClock {
    /// When the row fires next; `None` before the fight, and for a health row until the health first enters
    /// its share.
    pub due_at: Option<Instant>,
    /// How often it fired.
    pub fired: u32,
}

/// A scripted cast that is shown and has not landed yet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Casting {
    /// The row.
    pub cast: TurnCast,
    /// At whom or where it lands.
    pub aim: MonsterAim,
    /// When.
    pub lands_at: Instant,
    /// The areas that still follow this one.
    pub left: u8,
    /// Until when the monster stands and does not swing.
    pub holds_until: Instant,
}

/// The turn side of a monster's memory.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TurnMemory {
    /// The health stage (`turn_index`) whose rows run.
    pub stage: i16,
    /// The clocks of the stage's rows, in row order.
    pub clocks: [TurnClock; MAX_STAGE_CASTS],
    /// The cast that is shown.
    pub casting: Option<Casting>,
}

/// A skill that starts ([`crate::effect::Effect::NpcSkillShown`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ShownSkill {
    /// The skill.
    pub magic: MagicId,
    /// The montage of its row.
    pub animation: Option<Arc<str>>,
    /// Where an area will land; `None` for a throw.
    pub area: Option<Vec3>,
    /// The mark on the ground of its row, shown with an area (P9-457 A3).
    pub mark: ro_content::GroundMark,
}

/// What the turns do in one think.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TurnStep {
    /// A cast that lands now.
    pub lands: Option<MonsterCast>,
    /// A cast that starts now.
    pub shows: Option<ShownSkill>,
    /// The monster stands and does not swing.
    pub holds: bool,
}

/// One think of the turns of `npc` that holds `target`.
#[expect(
    clippy::too_many_arguments,
    reason = "one step of the pass reading the pass's own locals; a struct would only rename them"
)]
pub(super) fn step(
    npc: &Npc,
    profile: &AiProfile,
    view: &AiView<'_>,
    settings: &AiSettings,
    memory: &mut TurnMemory,
    target: &UnitFacts,
    rng: &mut impl rand::Rng,
    now: Instant,
) -> TurnStep {
    let mut out = TurnStep::default();
    if profile.casts.is_empty() {
        return out;
    }
    // A blind stops the turns' casts as a lock does (K281); a due row stays due.
    if npc.unit.is_frozen(now) || npc.unit.is_blinded(now) {
        memory.casting = None;
        return out;
    }
    if let Some(casting) = memory.casting {
        if now < casting.lands_at {
            out.holds = now < casting.holds_until;
            return out;
        }
        memory.casting = None;
        // The think of a landing is due at the landing. A later one means that the body did not think
        // (it slept, or the instance was empty): the cast is lost.
        if now.saturating_duration_since(casting.lands_at) >= settings.scan_interval {
            return out;
        }
        out.lands = Some(MonsterCast {
            magic: casting.cast.magic,
            aim: casting.aim,
            origin: MonsterCastOrigin::Turn,
        });
        if let (Some(left), TurnAim::RandomAreas { within_cm, .. }) =
            (casting.left.checked_sub(1), casting.cast.aim)
            && let Some(lands_at) = now.checked_add(settings.random_area_interval)
        {
            let place = around(npc.unit.position, within_cm, rng);
            memory.casting = Some(Casting {
                aim: MonsterAim::Place {
                    center: place,
                    radius_cm: casting.cast.radius_cm,
                },
                lands_at,
                left,
                ..casting
            });
            out.shows = Some(ShownSkill {
                magic: casting.cast.magic,
                animation: profile.animation_of(&casting.cast),
                area: Some(place),
                mark: profile.mark_of(&casting.cast),
            });
        }
        return out;
    }
    let rows = profile.casts.iter().filter(|c| c.stage == memory.stage);
    for (cast, clock) in rows.zip(memory.clocks.iter_mut()) {
        if clock.fired >= cast.max_count {
            continue;
        }
        let in_share = cast
            .window
            .is_none_or(|w| w.holds(npc.unit.health, npc.unit.max_health));
        if !in_share {
            continue;
        }
        let due = match clock.due_at {
            Some(due) => due,
            None => {
                // A health row fires when the health enters its share, a time row after its wait.
                let due = match cast.window {
                    Some(_) => now,
                    None => after(now, cast, settings.turn_wait_percent, rng),
                };
                clock.due_at = Some(due);
                due
            }
        };
        if now < due {
            continue;
        }
        let Some(casting) = start(npc, cast, view, settings, target, rng, now) else {
            // Out of reach: the row stays due.
            continue;
        };
        clock.fired = clock.fired.saturating_add(1);
        clock.due_at = Some(after(now, cast, settings.turn_wait_percent, rng));
        memory.casting = Some(casting);
        out.shows = Some(ShownSkill {
            magic: cast.magic,
            animation: profile.animation_of(cast),
            mark: profile.mark_of(cast),
            area: match casting.aim {
                MonsterAim::Place { center, .. } => Some(center),
                MonsterAim::Unit(_) | MonsterAim::Players { .. } => None,
            },
        });
        out.holds = true;
        break;
    }
    out
}

/// The next time `cast` fires, drawn from its waits (`percent` of them) after `now`.
fn after(now: Instant, cast: &TurnCast, percent: u32, rng: &mut impl rand::Rng) -> Instant {
    let ms = |d: Duration| u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
    let (low, high) = (ms(cast.wait_min), ms(cast.wait_max));
    let wait = if low < high {
        rng.random_range(low..=high)
    } else {
        low
    };
    let wait = crate::deadline::scaled(Duration::from_millis(wait), percent);
    crate::deadline::lock_until(now, wait.unwrap_or(crate::deadline::LONGEST_WAIT))
}

/// A random place within `within_cm` of `center`.
fn around(center: Vec3, within_cm: u32, rng: &mut impl rand::Rng) -> Vec3 {
    random_point_within(center, super::decide::cm_of(within_cm), rng)
}

/// The radius of the area of `def` cast by `cast`: the skill's own, or the row's for a skill without.
fn area_radius_cm(def: &MagicDef, cast: &TurnCast) -> u32 {
    [&def.first, &def.second]
        .into_iter()
        .filter_map(|row| match row {
            Some(MagicEffect::Vital(row)) => Some(row.radius_cm),
            Some(MagicEffect::Buff(row)) => Some(row.radius_cm),
            _ => None,
        })
        .max()
        .filter(|radius| *radius > 0)
        .unwrap_or(cast.radius_cm)
}

/// The start of `cast` at `target`; `None` when it cannot start now.
fn start(
    npc: &Npc,
    cast: &TurnCast,
    view: &AiView<'_>,
    settings: &AiSettings,
    target: &UnitFacts,
    rng: &mut impl rand::Rng,
    now: Instant,
) -> Option<Casting> {
    let def = castable(view, cast.magic)?;
    let own = npc.unit.position;
    let distance_cm = horizontal_cm(own, target.position);
    if cast.reach_cm.is_some_and(|reach| distance_cm > reach) {
        return None;
    }
    let range_cm = skill_range_cm(def.base.cast_range, super::decide::cm_of(cast.radius_cm));
    let in_range = distance_cm <= range_cm;
    let place = |center: Vec3| MonsterAim::Place {
        center,
        radius_cm: cast.radius_cm,
    };
    let area_delay = if cast.marked {
        settings.marked_area_delay
    } else {
        settings.area_delay
    };
    let (aim, wait, left) = match cast.aim {
        // An area skill thrown at the target lands as every area does.
        TurnAim::Target if !is_area(def.base.target) => (
            in_range.then_some(MonsterAim::Unit(target.unit))?,
            settings.throw_delay,
            0,
        ),
        TurnAim::Target | TurnAim::TargetArea => {
            (in_range.then(|| place(target.position))?, area_delay, 0)
        }
        // An area around itself that cannot reach the target would hit nothing.
        TurnAim::OwnArea => {
            let radius = super::decide::cm_of(area_radius_cm(def, cast));
            ((distance_cm <= radius).then(|| place(own))?, area_delay, 0)
        }
        TurnAim::RandomAreas { count, within_cm } => (
            place(around(own, within_cm, rng)),
            area_delay,
            count.saturating_sub(1),
        ),
        TurnAim::Players { count, within_cm } => (
            MonsterAim::Players {
                count,
                within_cm,
                seed: rng.next_u64(),
            },
            settings.throw_delay,
            0,
        ),
    };
    let lands_at = now.checked_add(wait)?;
    Some(Casting {
        cast: *cast,
        aim,
        lands_at,
        left,
        holds_until: lands_at,
    })
}

/// The skill `magic` if a monster can cast it: the engine lands it, and it is meant for an enemy or the
/// monster itself. Its cooldown is not asked: a turn has its own waits.
fn castable<'v>(view: &AiView<'v>, magic: MagicId) -> Option<&'v MagicDef> {
    let content = view.instance().content();
    let def = content.magic.get(magic)?;
    let aimed = is_offensive(def.base.target) || def.base.target == SkillMoral::MoralSelf;
    (aimed && can_land(def, &content.magic)).then_some(def)
}

/// The skill that lands instead of the hit of a swing at a target `distance_cm` away, if one does: one
/// roll of the swing, of which each skill the monster can cast now takes its share. A monster without one,
/// and a blinded one (K281; it does not swing either, K282), draws nothing.
pub(super) fn swing_skill(
    npc: &Npc,
    combat: &NpcCombat<'_>,
    view: &AiView<'_>,
    distance_cm: f32,
    reach_cm: f32,
    rng: &mut impl rand::Rng,
    now: Instant,
) -> Option<MagicId> {
    if npc.unit.is_blinded(now) {
        return None;
    }
    let ready = |skill: &&SwingSkill| {
        let cooled = npc.unit.combat.cooldowns.until(skill.magic, now).is_none();
        cooled
            && castable(view, skill.magic)
                .is_some_and(|def| distance_cm <= skill_range_cm(def.base.cast_range, reach_cm))
    };
    let mut skills = combat.skills.iter().filter(ready).peekable();
    skills.peek()?;
    let roll = rng.random_range(1..=PERCENT);
    let mut share = 0_u32;
    skills
        .find(|skill| {
            share = share.saturating_add(skill.chance_percent);
            roll <= share
        })
        .map(|skill| skill.magic)
}
