//! Effect type 18: placed actors, emotes, dashes, mounts and pets (plan Phase 3 Task 31, Phase 4 Task
//! 13; `magst` §3.10; K113 Q9, K138, K148, K155).
//!
//! **No HDKO counterpart and no client body** (`tables/magic.md` §4; peer pass 509d264f): there is no
//! `MagicType18` event. Rise's `action_type` decides the arm (`tables/magic_type_18.md` §4.2):
//!
//! - **1, a placed actor** (33 rows: traps, trails, auras, shields, portals; SK-1,
//!   `docs/phase-4/re-sk1-skill-actors.md`): what its actor does is [`placement`]. A **field** lands the
//!   rows of its effect skill ([`ro_content::MagicTable::actor_effect_of`]) on each unit that steps into
//!   it ([`super::skill_actor`]); a **gate** (`DT_SkillActorInfo.ActorType` 1 on a skill aimed at a
//!   point: `Teleporting Portal`) moves its owner from the entrance at the caster to the exit at the
//!   point, on the ground there (K306; an exit without ground is refused before any charge, gate
//!   14b). Every other placed skill (`Healing Circle`, `Whirlwind`, `Shield`, `HealShield`, `Aura`,
//!   `GateSkill`, `Curse X`, `TestSkill`: no row holds their numbers) is **refused at gate 0**
//!   ([`Unbuilt::PlacedActor`], G-P3-135). The actor lives the row's `lifetime` read as seconds (7 of
//!   19 texts, guessed), its area is the collision of its blueprint (`DT_SkillActorInfo` names it;
//!   [`ro_content::ActorShape`], the class defaults of build 17, SK-1b, verified:
//!   `docs/phase-4/re-sk1b-skill-actor-defaults.md`), placed at the actor turned with its caster; an
//!   actor without a blueprint (the four `Shocking Footsteps`) takes `radius` ×
//!   [`SKILL_ACTOR_RADIUS_UNIT_CM`] and lays a trail (K290 (2), guessed). It inherits its owner's
//!   faction, and a caster holds at most
//!   [`PLACED_ACTOR_MAX_LIVE_PER_CASTER`] live ones (the general pattern of HDKO's summons, `ME:2971`,
//!   `Core.h:1601`; K155: a named constant, `guessed (HDKO)`), judged before any charge (gate 9b,
//!   review m-2). It takes **no wire id** (fix round 1 I-1): the client is taken to spawn the blueprint
//!   of `DT_SkillActorInfo` itself from the cast it is told (s2c 0x19 of the placed skill; the client
//!   table maps the skill to its blueprint; guessed, not observed, G-P3-135), no record of the catalog carries a
//!   skill actor, so none is sent (R-PROTO-1); what it does reaches the client through the records of
//!   its effects (s2c 0x23 buffs, the over-time slots, the HP and the teleport records).
//! - **4, an emote** (100 rows, `Anim1` … `Anim100`): the cast's own records announce it; the social
//!   emote itself is the client's `Command_Emote` path, not a combat effect. A caster without the
//!   registered entry is refused, as with a mount (Phase 8 Task 27, guessed).
//! - **5, a dash** (`Slide`, `Fast as Lightning`): the server places the caster at the end of the dash
//!   (guessed: the client plays it through its blink and move state): the skill's `Range` in metres along
//!   the facing, or toward an enemy target but no farther than [`DASH_STAND_OFF_CM`] before it ("Rushes
//!   forward"; the official guide 18366 uses `Slide` to flee and to catch up, Phase 4 Task 38c). A
//!   player's end lies on the ground (K306: the layer nearest its feet there, within the dash's length of
//!   them, as a forward warp's); a dash without ground at its end is refused before anything is
//!   charged (the cast's gate 14b).
//! - **2 and 3, a mount and a pet** (Phase 4 Task 13, [`crate::animal::ride`]): the caster's living
//!   registered entry of the skill is ridden or summoned, or ended when it is out; a caster without
//!   such an entry is refused ([`EffectRefusal::NoAnimal`]).
//! - **255, `Mark the Weakling`** (K344, guessed): the enemy player with the lowest physical defence within 20 m is
//!   marked for the caster alone (s2c 0x19 of the effecting phase with it as the target; the party record is not
//!   known).
//! - Refused: **10**, the monster summon (which monsters is in no table).

use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::{
    ActorShape, CastRange, MagicDef, MagicEffect, MagicId, MagicTable, MagicType18, SkillActorDef,
};

use super::cast::{CastPlan, Caster, Resolved};
use super::landing::{EffectRefusal, LandingInputs};
use super::type8::{forward_point, grounded_step, place};
use super::unbuilt::Unbuilt;
use crate::animal::AnimalKind;
use crate::effect::Effect;
use crate::unit::{Faction, Life, UnitRef};

/// `action_type` 1: a placed actor.
pub const ACTION_PLACED_ACTOR: i32 = MagicType18::ACTION_PLACED_ACTOR;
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
/// `action_type` 255: `Mark the Weakling` (K344).
pub const ACTION_MARK: i32 = 255;
/// How far `Mark the Weakling` looks, cm: its text, "in 20m radius" (MAGIC 30161359; the row's `radious` is 0).
pub const MARK_RADIUS_CM: f32 = 2_000.0;

/// The most placed actors one caster keeps alive at once. Source: HDKO's live cap of a caster's
/// summons (`kMonsterSummonMaxLivePerCasterDefault` = 5, `hdko/game/common/constants/Core.h:1601`,
/// used at `game/magic/MagicEngine.cpp:2971`). Status: `guessed (HDKO)`; a named constant by K155,
/// registered in `docs/phase-3/guessed-values.md`; an official caster placing six actors at once
/// confirms or replaces it.
pub const PLACED_ACTOR_MAX_LIVE_PER_CASTER: usize = 5;

/// The radius of a placed actor **without a blueprint** (the four `Shocking Footsteps`: their
/// `action_id` is no `DT_SkillActorInfo` row) per unit of its row's `radius` (2.0; unit open,
/// `magic_type_18.md` §2), cm. `guessed`, ours, approved by the user (K290 (2),
/// `docs/phase-3/guessed-values.md`); an actor with a blueprint takes its collision (SK-1b).
pub const SKILL_ACTOR_RADIUS_UNIT_CM: f32 = 300.0;

/// The most points of one actor's trail (an actor without a blueprint, K290 (2)): a bound of memory, far
/// above what a 10 s trail laid one radius apart takes at a mount's speed.
pub const SKILL_ACTOR_TRAIL_POINTS_MAX: usize = 64;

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
    /// 255: `Mark the Weakling` (K344).
    Mark,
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
            ACTION_MARK => Ok(Self::Mark),
            _ => Err(Unbuilt::OpenAction),
        }
    }
}

/// What a placed skill's actor does (module documentation), before its place is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// It lands the rows of the skill `effect` on the units that step into it.
    Field {
        /// The effect skill ([`ro_content::MagicTable::actor_effect_of`]).
        effect: MagicId,
    },
    /// A gate: its owner stepping on the entrance goes to the exit.
    Gate,
}

/// Where the actor of the type-18 row `row` reaches: its blueprint's collision (SK-1b); for an actor
/// without a `DT_SkillActorInfo` row, a sphere of [`radius_cm`] (K290 (2)). `None` when its blueprint has
/// no collision or was not read, or its `radius` is no positive number.
pub fn shape_of(row: &MagicType18, magic: &MagicTable) -> Option<ActorShape> {
    match magic.skill_actor(row.action_id) {
        Some(actor) => actor.shape,
        None => radius_cm(row).map(|radius_cm| ActorShape::Sphere { radius_cm }),
    }
}

/// What the placed skill `def` of the type-18 row `row` places (module documentation).
///
/// # Errors
/// [`Unbuilt::PlacedActor`]: no row holds what its actor does, or where it reaches.
pub fn placement(
    def: &MagicDef,
    row: &MagicType18,
    magic: &MagicTable,
) -> Result<Placement, Unbuilt> {
    if shape_of(row, magic).is_none() {
        return Err(Unbuilt::PlacedActor);
    }
    if let Some(effect) = magic.actor_effect_of(def.base.magic_id)
        && !magic.effect_rows_of(effect).is_empty()
    {
        return Ok(Placement::Field { effect });
    }
    let gate = magic
        .skill_actor(row.action_id)
        .is_some_and(|actor| actor.actor_type == SkillActorDef::ACTOR_TYPE_GATE);
    let aimed = matches!(def.base.cast_range, CastRange::Metres(m) if m > 0.0);
    if gate && aimed {
        Ok(Placement::Gate)
    } else {
        Err(Unbuilt::PlacedActor)
    }
}

/// What a placed actor is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ActorKind {
    /// It lands the rows of the skill `effect` on each unit that steps into it; a `trail` (a
    /// self-centred `Range` 0 skill without a blueprint: `Shocking Footsteps`, "leaves … behind") is
    /// laid along its owner's path, a point each radius it walks (K290 (2), guessed).
    Field {
        /// The effect skill.
        effect: MagicId,
        /// Laid along the owner's path.
        trail: bool,
    },
    /// A gate: the exit is the actor's position, the entrance is at `entrance`.
    Gate {
        /// The entrance: the caster's place at the cast.
        entrance: Vec3,
    },
}

/// A placed actor a landing plans (module documentation).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlannedActor {
    /// The skill.
    pub magic: MagicId,
    /// `action_id`: the actor number (a `content.skill_actor` row) or the plain number of the skill
    /// it casts.
    pub action_id: i32,
    /// Where it stands, cm (a gate's exit).
    pub position: Vec3,
    /// When it goes.
    pub despawn_at: Instant,
    /// Its side: its owner's.
    pub faction: Faction,
    /// What it does.
    pub kind: ActorKind,
    /// Where it reaches around each of its points.
    pub shape: ActorShape,
    /// Its turn (its caster's facing at the cast), degrees: a box's axes.
    pub yaw_deg: f32,
}

impl PlannedActor {
    /// The first point of its area: a gate's entrance, else its position.
    pub fn first_point(&self) -> Vec3 {
        match self.kind {
            ActorKind::Gate { entrance } => entrance,
            ActorKind::Field { .. } => self.position,
        }
    }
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
#[derive(Debug, Clone, PartialEq)]
pub struct SkillActor {
    /// Its key (no wire id, fix round 1 I-1).
    pub id: SkillActorKey,
    /// Its caster.
    pub owner: UnitRef,
    /// What it is.
    pub actor: PlannedActor,
    /// The centres of its area: its first point, and a trail's later ones.
    pub points: Vec<Vec3>,
    /// The units that stood inside it at its last pulse: only a unit that steps in is affected.
    pub inside: Vec<UnitRef>,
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

    /// Adds `actor` of `owner` under a new key and returns it. A gate's owner stands on its entrance
    /// at the cast: it counts as inside, so that only a step back onto it moves it.
    pub(crate) fn place(&mut self, owner: UnitRef, actor: PlannedActor) -> SkillActorKey {
        let id = SkillActorKey(self.next);
        self.next = self.next.wrapping_add(1);
        let inside = match actor.kind {
            ActorKind::Gate { .. } => vec![owner],
            ActorKind::Field { .. } => Vec::new(),
        };
        self.live.push(SkillActor {
            id,
            owner,
            points: vec![actor.first_point()],
            actor,
            inside,
        });
        id
    }

    /// The pulse of the actor `id`: a new point of its trail (up to
    /// [`SKILL_ACTOR_TRAIL_POINTS_MAX`]) and the units inside it now.
    pub(crate) fn pulse(&mut self, id: SkillActorKey, point: Option<Vec3>, inside: Vec<UnitRef>) {
        let Some(actor) = self.live.iter_mut().find(|a| a.id == id) else {
            return;
        };
        if let Some(point) = point
            && actor.points.len() < SKILL_ACTOR_TRAIL_POINTS_MAX
        {
            actor.points.push(point);
        }
        actor.inside = inside;
    }

    /// Removes the actor `id`.
    pub(crate) fn remove(&mut self, id: SkillActorKey) -> Option<SkillActor> {
        let index = self.live.iter().position(|a| a.id == id)?;
        Some(self.live.remove(index))
    }
}

/// The radius of a placed actor of `row` without a blueprint: `radius` × [`SKILL_ACTOR_RADIUS_UNIT_CM`]
/// (K290 (2), guessed); `None`
/// when it is not a positive finite number.
pub fn radius_cm(row: &MagicType18) -> Option<f32> {
    let cm = row.radius.0 * SKILL_ACTOR_RADIUS_UNIT_CM;
    (cm.is_finite() && cm > 0.0).then_some(cm)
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
            let placement =
                placement(def, row, &view.content().magic).map_err(EffectRefusal::NotBuilt)?;
            if !view.skill_actors().has_room(caster.who) {
                return Err(EffectRefusal::LiveCap);
            }
            // A lifetime beyond the clock's range refuses, never panics (review m-7).
            let until = despawn_at(inputs.now, row).ok_or(EffectRefusal::NoDestination)?;
            let magic = &view.content().magic;
            let shape = shape_of(row, magic).ok_or(EffectRefusal::NoDestination)?;
            let blueprint = magic.skill_actor(row.action_id).is_some();
            let (position, kind) = match placement {
                Placement::Field { effect } => {
                    let position = match plan.target {
                        Resolved::Area(point) => point,
                        Resolved::Single(unit) => {
                            view.unit(unit).map_or(caster.unit.position, |u| u.position)
                        }
                        Resolved::Party | Resolved::Aimless => caster.unit.position,
                    };
                    let trail = !blueprint && def.base.cast_range == CastRange::SelfOrWeapon;
                    (position, ActorKind::Field { effect, trail })
                }
                Placement::Gate => {
                    let Resolved::Area(exit) = plan.target else {
                        return Err(EffectRefusal::NoDestination);
                    };
                    let entrance = caster.unit.position;
                    (
                        portal_exit(view, caster, def, exit)?,
                        ActorKind::Gate { entrance },
                    )
                }
            };
            Ok(vec![Effect::PlaceSkillActor {
                owner: caster.who,
                actor: PlannedActor {
                    magic: def.base.magic_id,
                    action_id: row.action_id,
                    position,
                    despawn_at: until,
                    faction: caster.unit.faction,
                    kind,
                    shape,
                    yaw_deg: caster.unit.yaw_deg,
                },
            }])
        }
        Action::Mark => {
            // K344 (guessed): the enemy player with the lowest physical defence within the skill's 20 m, the
            // lower arena order first among equals; the mark is shown to the caster alone.
            let UnitRef::Player(id) = caster.who else {
                return Err(EffectRefusal::TargetGone);
            };
            let weakest = super::area::enemy_players_within(caster, MARK_RADIUS_CM, view)
                .into_iter()
                .filter_map(|unit| match unit {
                    UnitRef::Player(p) => view
                        .player(p)
                        .map(|placed| (placed.player.combat.defense, unit)),
                    _ => None,
                })
                .min()
                .map(|(_, unit)| unit)
                .ok_or(EffectRefusal::TargetGone)?;
            Ok(vec![Effect::MarkTarget {
                caster: id,
                magic: def.base.magic_id,
                target: weakest,
            }])
        }
        Action::Dash => Ok(
            match dash_end(view, caster, def, plan.target, plan.point)? {
                Some(to) => place(view, caster.who, to, caster.who),
                None => Vec::new(),
            },
        ),
    }
}

/// The exit of the portal of `def` that `caster` aims at the client's ground point `aimed` (module
/// documentation): the point's X and Y (bounded by gate 14) on the layer nearest to the caster's
/// feet within the skill's `Range` of them (K306, [`super::type8::grounded_step`]; the client's
/// height is not trusted, R-PROTO-7). Status `guessed`, ours (registered in
/// `docs/phase-3/guessed-values.md`): no official portal was recorded (P9-173). A caster that is no
/// player keeps its own height there. The cast's gate 14b asks it before anything is charged; the
/// landing again.
///
/// # Errors
/// [`EffectRefusal::NoDestination`]: a skill without a range, or no ground at the exit.
pub(super) fn portal_exit(
    view: &crate::instance::InstanceView<'_>,
    caster: &Caster<'_>,
    def: &MagicDef,
    aimed: Vec3,
) -> Result<Vec3, EffectRefusal> {
    let CastRange::Metres(metres) = def.base.cast_range else {
        return Err(EffectRefusal::NoDestination);
    };
    let entrance = caster.unit.position;
    let exit = Vec3::new(aimed.x, aimed.y, entrance.z);
    grounded_step(view, caster.who, entrance, exit, metres * CM_PER_M)
}

/// Where the dash of `def` cast by `caster` at `target` (toward `point` without an enemy) ends
/// (module documentation): `None` when it does not move (an enemy within [`DASH_STAND_OFF_CM`]). A
/// player's end lies on the layer nearest its feet there, within the dash's own length of them (K306,
/// [`super::type8::grounded_step`]; guessed, as a forward warp's). The cast's gate 14b asks it before
/// anything is charged; the landing again.
///
/// # Errors
/// [`EffectRefusal`]: a skill without a range, a gone or dead target, no ground at the end.
pub(super) fn dash_end(
    view: &crate::instance::InstanceView<'_>,
    caster: &Caster<'_>,
    def: &MagicDef,
    target: Resolved,
    point: Option<Vec3>,
) -> Result<Option<Vec3>, EffectRefusal> {
    let CastRange::Metres(metres) = def.base.cast_range else {
        return Err(EffectRefusal::NoDestination);
    };
    let from = caster.unit.position;
    let range_cm = metres * CM_PER_M;
    let (toward, way_cm) = match target {
        Resolved::Single(unit) if unit != caster.who => {
            let other = view.unit(unit).ok_or(EffectRefusal::TargetGone)?;
            if matches!(other.life, Life::Dead { .. }) || other.health <= 0 {
                return Err(EffectRefusal::TargetDead);
            }
            let apart = from.truncate().distance(other.position.truncate());
            let free = (apart - DASH_STAND_OFF_CM).max(0.0);
            (Some(other.position), range_cm.min(free))
        }
        _ => (point, range_cm),
    };
    if way_cm <= 0.0 {
        return Ok(None);
    }
    let to = forward_point(from, caster.unit.yaw_deg, toward, way_cm);
    grounded_step(view, caster.who, from, to, way_cm).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_content::{MagicId, RawActorLifetime, RawActorRadius};

    fn row(lifetime: f32) -> MagicType18 {
        MagicType18 {
            magic_id: MagicId(1),
            action_id: 300_506,
            action_type: ACTION_PLACED_ACTOR,
            lifetime: RawActorLifetime(lifetime),
            radius: RawActorRadius(1.0),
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
