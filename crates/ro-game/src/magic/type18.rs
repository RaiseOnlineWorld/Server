//! Effect type 18: placed actors, emotes, dashes, mounts and pets (plan Phase 3 Task 31, Phase 4 Task
//! 13; `magst` §3.10; K113 Q9, K138, K148, K155).
//!
//! **No HDKO counterpart and no client body** (`tables/magic.md` §4; peer pass 509d264f): there is no
//! `MagicType18` event. Rise's `action_type` decides the arm (`tables/magic_type_18.md` §4.2):
//!
//! - **1, a placed actor** (33 rows: traps, shields, auras, portals): **refused at gate 0** until its
//!   record exists (fix round 2, review m-3: `Unbuilt::PlacedActor`, G-P3-135); the placement below
//!   is built and kept behind that gate. Once placed, the server keeps it until its
//!   deadline (the row's `lifetime`, seconds by 7 of 19 texts, guessed), it inherits its owner's
//!   faction, and a caster holds at most [`PLACED_ACTOR_MAX_LIVE_PER_CASTER`] live ones (the general
//!   pattern of HDKO's summons, `ME:2971`, `Core.h:1601`; K155: a named constant, `guessed (HDKO)`),
//!   judged before any charge (gate 9b, review m-2). It takes **no wire id** while no record carries
//!   it (fix round 1 I-1): the spawned NPCs' allocator (K148) never reuses an id, so it is keyed
//!   internally ([`SkillActorKey`]); once its spawn record exists (G-P3-135) it takes an id of that
//!   range at its placement and gives it back at its despawn. The client sees such an actor
//!   through s2c 0x03 `ActorSpawn` (peer pass), but no record of the catalog carries a skill actor
//!   (its class, `DT_SkillActorInfo`, and its actor kind are not in the evidence): nothing is sent
//!   (R-PROTO-1), and what the actor does (a heal, a stun, a portal) is not built (G-P3-135).
//! - **4, an emote** (100 rows, `Anim1` … `Anim100`): the cast's own records announce it; the social
//!   emote itself is the client's `Command_Emote` path, not a combat effect. A caster without the
//!   registered entry is refused, as with a mount (Phase 8 Task 27, guessed).
//! - **5, a dash** (`Slide`, `Fast as Lightning`): the server places the caster at the end of the dash
//!   (guessed: the client plays it through its blink and move state): the skill's `Range` in metres along
//!   the facing, or toward an enemy target but no farther than [`DASH_STAND_OFF_CM`] before it ("Rushes
//!   forward"; the official guide 18366 uses `Slide` to flee and to catch up, Phase 4 Task 38c).
//! - **2 and 3, a mount and a pet** (Phase 4 Task 13, [`crate::animal::ride`]): the caster's living
//!   registered entry of the skill is ridden or summoned, or ended when it is out; a caster without
//!   such an entry is refused ([`EffectRefusal::NoAnimal`]).
//! - Refused: **10**, the monster summon (which monsters is in no table); **255** (open).

use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::{CastRange, MagicDef, MagicEffect, MagicId, MagicType18};

use super::cast::{CastPlan, Resolved};
use super::landing::{EffectRefusal, LandingInputs};
use super::type8::{forward_point, place};
use super::unbuilt::Unbuilt;
use crate::animal::AnimalKind;
use crate::effect::Effect;
use crate::unit::{Faction, Life, UnitRef};

/// `action_type` 1: a placed actor.
pub const ACTION_PLACED_ACTOR: i32 = 1;
/// `action_type` 2: a mount (Phase 4 Task 13).
pub const ACTION_MOUNT: i32 = 2;
/// `action_type` 3: a pet (Phase 4 Task 13).
pub const ACTION_PET: i32 = 3;
/// `action_type` 4: an emote.
pub const ACTION_EMOTE: i32 = 4;
/// `action_type` 5: a dash.
pub const ACTION_DASH: i32 = 5;
/// `action_type` 10: a monster summon.
pub const ACTION_MONSTER_SUMMON: i32 = 10;

/// The most placed actors one caster keeps alive at once. Source: HDKO's live cap of a caster's
/// summons (`kMonsterSummonMaxLivePerCasterDefault` = 5, `hdko/game/common/constants/Core.h:1601`,
/// used at `game/magic/MagicEngine.cpp:2971`). Status: `guessed (HDKO)`; a named constant by K155,
/// registered in `docs/phase-3/guessed-values.md`; an official caster placing six actors at once
/// confirms or replaces it.
pub const PLACED_ACTOR_MAX_LIVE_PER_CASTER: usize = 5;

/// How far before its target a dash ends, cm: about a dagger's reach. `guessed`, ours
/// (`docs/phase-3/guessed-values.md`); an official `Slide` at an enemy confirms or replaces it.
pub const DASH_STAND_OFF_CM: f32 = 100.0;

/// Whether the first effect of `def` is a dash.
pub fn is_dash(def: &MagicDef) -> bool {
    matches!(&def.first, Some(MagicEffect::Actor(row)) if row.action_type == ACTION_DASH)
}

/// Centimetres per metre.
const CM_PER_M: f32 = 100.0;

/// A type-18 action this server executes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// 1: a placed actor.
    PlacedActor,
    /// 4: an emote.
    Emote,
    /// 5: a dash.
    Dash,
    /// 2: a mount.
    Mount,
    /// 3: a pet.
    Pet,
}

impl Action {
    /// The action of `row` (module documentation).
    ///
    /// # Errors
    /// Why the row is not executed.
    pub fn of(row: &MagicType18) -> Result<Self, Unbuilt> {
        match row.action_type {
            ACTION_PLACED_ACTOR => Ok(Self::PlacedActor),
            ACTION_EMOTE => Ok(Self::Emote),
            ACTION_DASH => Ok(Self::Dash),
            ACTION_MOUNT => Ok(Self::Mount),
            ACTION_PET => Ok(Self::Pet),
            ACTION_MONSTER_SUMMON => Err(Unbuilt::Summon),
            _ => Err(Unbuilt::OpenAction),
        }
    }
}

/// A placed actor a landing plans (module documentation).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlannedActor {
    /// The skill.
    pub magic: MagicId,
    /// `action_id`: the actor number (a `content.skill_actor` row) or the plain number of the skill
    /// it casts.
    pub action_id: i32,
    /// Where it stands, cm.
    pub position: Vec3,
    /// When it goes.
    pub despawn_at: Instant,
    /// Its side: its owner's.
    pub faction: Faction,
}

/// The instance's own key of a placed actor (fix round 1 I-1): no actor id of the wire, which no
/// record names yet (G-P3-135); handed out in increasing order, never reused while the instance runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SkillActorKey(u64);

impl SkillActorKey {
    /// The key's number, for logs.
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// A live placed actor of the instance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkillActor {
    /// Its key (no wire id, fix round 1 I-1).
    pub id: SkillActorKey,
    /// Its caster.
    pub owner: UnitRef,
    /// What it is.
    pub actor: PlannedActor,
}

/// The live placed actors of an instance, in placement order; changed in apply only.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SkillActors {
    live: Vec<SkillActor>,
    /// The key of the next placement.
    next: u64,
}

impl SkillActors {
    /// The live actors.
    pub fn iter(&self) -> impl Iterator<Item = &SkillActor> {
        self.live.iter()
    }

    /// How many live actors `owner` holds.
    pub fn live_of(&self, owner: UnitRef) -> usize {
        self.live.iter().filter(|a| a.owner == owner).count()
    }

    /// Whether `owner` may place another one.
    pub fn has_room(&self, owner: UnitRef) -> bool {
        self.live_of(owner) < PLACED_ACTOR_MAX_LIVE_PER_CASTER
    }

    /// The actors whose deadline passed at `now`.
    pub fn due(&self, now: Instant) -> impl Iterator<Item = &SkillActor> + '_ {
        self.live.iter().filter(move |a| a.actor.despawn_at <= now)
    }

    /// Adds `actor` of `owner` under a new key and returns it.
    pub(crate) fn place(&mut self, owner: UnitRef, actor: PlannedActor) -> SkillActorKey {
        let id = SkillActorKey(self.next);
        self.next = self.next.wrapping_add(1);
        self.live.push(SkillActor { id, owner, actor });
        id
    }

    /// Removes the actor `id`.
    pub(crate) fn remove(&mut self, id: SkillActorKey) -> Option<SkillActor> {
        let index = self.live.iter().position(|a| a.id == id)?;
        Some(self.live.remove(index))
    }
}

/// The lifetime of a placed actor: the row's `lifetime` read as seconds (guessed); `None` when it is
/// not a positive finite number.
fn lifetime(row: &MagicType18) -> Option<Duration> {
    let seconds = row.lifetime.0;
    (seconds.is_finite() && seconds > 0.0)
        .then(|| Duration::try_from_secs_f32(seconds).ok())
        .flatten()
}

/// When a placed actor of `row` placed at `now` goes; `None` for a lifetime that is no positive
/// finite number or lies beyond the clock's range (review m-7: never a panic).
pub fn despawn_at(now: Instant, row: &MagicType18) -> Option<Instant> {
    lifetime(row).and_then(|ttl| now.checked_add(ttl))
}

/// The effects of the type-18 row `row` of `def` cast as `plan` (module documentation).
///
/// # Errors
/// [`EffectRefusal`]: a caster at its live cap, no destination of a dash, a dead dash target, a mount
/// or pet skill of a caster without its entry, or a row this server does not execute.
pub fn effects(
    inputs: &LandingInputs<'_, '_>,
    def: &MagicDef,
    row: &MagicType18,
    plan: &CastPlan,
) -> Result<Vec<Effect>, EffectRefusal> {
    let action = Action::of(row).map_err(EffectRefusal::NotBuilt)?;
    let caster = inputs.caster;
    let view = inputs.view;
    match action {
        Action::Emote => {
            let has_entry = caster.owner.is_some_and(|owner| {
                let skill = def.base.magic_id;
                crate::animal::ride::plays(owner, skill, view.content(), view.unix_s())
            });
            if has_entry {
                Ok(Vec::new())
            } else {
                Err(EffectRefusal::NoAnimal)
            }
        }
        Action::Mount | Action::Pet => {
            let kind = if action == Action::Mount {
                AnimalKind::Mount
            } else {
                AnimalKind::Pet
            };
            let (UnitRef::Player(id), Some(owner)) = (caster.who, caster.owner) else {
                return Err(EffectRefusal::NoAnimal);
            };
            crate::animal::ride::summon(
                owner,
                id,
                kind,
                def.base.magic_id,
                view.content(),
                view.unix_s(),
            )
            .map(|effect| vec![effect])
            .ok_or(EffectRefusal::NoAnimal)
        }
        Action::PlacedActor => {
            if !view.skill_actors().has_room(caster.who) {
                return Err(EffectRefusal::LiveCap);
            }
            // A lifetime beyond the clock's range refuses, never panics (review m-7).
            let until = despawn_at(inputs.now, row).ok_or(EffectRefusal::NoDestination)?;
            let position = match plan.target {
                Resolved::Area(point) => point,
                Resolved::Single(unit) => {
                    view.unit(unit).map_or(caster.unit.position, |u| u.position)
                }
                Resolved::Aimless => caster.unit.position,
            };
            Ok(vec![Effect::PlaceSkillActor {
                owner: caster.who,
                actor: PlannedActor {
                    magic: def.base.magic_id,
                    action_id: row.action_id,
                    position,
                    despawn_at: until,
                    faction: caster.unit.faction,
                },
            }])
        }
        Action::Dash => {
            let CastRange::Metres(metres) = def.base.cast_range else {
                return Err(EffectRefusal::NoDestination);
            };
            let from = caster.unit.position;
            let range_cm = metres * CM_PER_M;
            let (toward, way_cm) = match plan.target {
                Resolved::Single(unit) if unit != caster.who => {
                    let other = view.unit(unit).ok_or(EffectRefusal::TargetGone)?;
                    if matches!(other.life, Life::Dead { .. }) || other.health <= 0 {
                        return Err(EffectRefusal::TargetDead);
                    }
                    let apart = from.truncate().distance(other.position.truncate());
                    let free = (apart - DASH_STAND_OFF_CM).max(0.0);
                    (Some(other.position), range_cm.min(free))
                }
                _ => (plan.point, range_cm),
            };
            if way_cm <= 0.0 {
                return Ok(Vec::new());
            }
            let to = forward_point(from, caster.unit.yaw_deg, toward, way_cm);
            Ok(place(view, caster.who, to, caster.who))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_content::{MagicId, RawActorLifetime};

    fn row(lifetime: f32) -> MagicType18 {
        MagicType18 {
            magic_id: MagicId(1),
            action_id: 300_506,
            action_type: ACTION_PLACED_ACTOR,
            lifetime: RawActorLifetime(lifetime),
        }
    }

    #[test]
    fn an_absurd_lifetime_gives_no_deadline_and_no_panic() {
        let base = Instant::now();
        assert_eq!(
            despawn_at(base, &row(10.0)),
            Some(base + Duration::from_secs(10))
        );
        assert_eq!(despawn_at(base, &row(0.0)), None);
        assert_eq!(despawn_at(base, &row(f32::NAN)), None);
        // An instant far ahead (each platform's clock holds 2^63 s, or this stays `base`), then a
        // lifetime of 10^19 s: beyond every clock's range.
        let far = base
            .checked_add(Duration::from_secs(1 << 63))
            .unwrap_or(base);
        assert_eq!(despawn_at(far, &row(1.0e19)), None);
    }
}
