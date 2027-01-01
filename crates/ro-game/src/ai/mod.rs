//! Monster AI (plan Phase 3 Task 21; study S9–S14, `docs/phase-3/hdko-npc-ai.md`).
//!
//! Rise's monsters run a data-driven behaviour machine (`BT_GenericAI`) whose state is never on the
//! wire. Rise's rows decide which reaction and which distance apply (Task 14's
//! [`ro_content::AiProfile`]): aggression is the Idle configuration's within-distance trigger (735
//! of 1104 rows: a `Player` trigger by sight, a `PawnAtack` trigger only an attacker of the monster
//! or its group, K205; the `npc_agree_mode` rows are scripted boss turns, inert in Phase 3, K140
//! U-1), the reaction to a hit its `Damage` message trigger (attack, flee, nothing), the give-up the
//! AttackMelee configuration's beyond-distance trigger and the slot distance, the speeds the
//! behaviour configurations'. HDKO (K138) supplied only the execution skeleton and the bookkeeping
//! Rise's data does not carry: the order of one think pass ([`think`]), the candidate filter, the
//! damage ledger with sums, the struck interrupt ([`on_struck`]), keep-or-switch as a pure seeded
//! function ([`keep_or_switch`]), the random clock phase, the first-swing stagger and the activity
//! gate that never gates a chase, a flee or a return. Every value HDKO gave is `guessed (HDKO)` and
//! registered (`docs/phase-3/guessed-values.md`).
//!
//! **The compute pass** ([`tick`]) is read-only (R-ARCH-2): for every living spawned NPC with a
//! profile, a think when its clock is due, then the step of a moving state. It emits
//! [`Effect::NpcSetState`] (the state and the memory of a think), [`Effect::NpcMove`] (the goal and
//! the speed of this tick's step), [`Effect::NpcAttack`] (Task 24 resolves it), [`Effect::NpcCast`]
//! (Task 25) and [`Effect::NpcAssist`] (a Family hand-over, or a `PawnAtack` group's answer to an
//! attack on a member, `group.rs`, K205); the instance applies them
//! (`instance/ai.rs`). An instance without players skips the pass. Every random choice draws from
//! the NPC's own stream, seeded from the instance's RNG at its spawn ([`AiRng`]).
//!
//! **The skills** (Phase 4 Task 38c): `turns.rs` runs the turns that cast a skill and the skill a field
//! monster lands instead of a hit. **Not built here:** the turns that summon, flee or change a boss's
//! health stage (Phase 7), patrols, pets and the guard and healer brains of HDKO; the guard towers of the
//! levels have their own brain ([`tower`], Phase 11 BATCH21-M). Task 31 adds the sleep (a lock entry read at the top of the pass) and the
//! taunt (a forced target, [`AiMemory::forced`]).

mod chase;
mod decide;
mod flee;
mod forced;
mod group;
mod scan;
mod state;
mod think;
pub mod tower;
mod turns;

pub use chase::{
    ARRIVAL_SLACK_CM, advance, arrived, heading_deg, skill_range_cm, speed_cm_s, stand_off,
    step_speed,
};
pub use decide::{
    GiveUpReason, Limits, SWITCH_ROLL_MAX, SwitchArms, TargetChoice, TargetFacts, fights_back,
    is_target, keep_or_switch, strike_reaction,
};
pub use flee::flee_goal;
pub use group::in_group;
pub use scan::{
    ATTACKING_PAWN_TAG, AiView, NpcCombat, PLAYER_TAG, UnitFacts, ZONE_GATED_FAMILY,
    answers_attacks, horizontal_cm, hostile_to_players, skills_of, takes_on_sight,
};
pub use state::{AiMemory, AiRng, AiState, Forced, Strike};
pub use think::{AiAction, AiDecision, think};
pub use turns::{Casting, ShownSkill, TurnClock, TurnMemory, TurnStep};

use std::time::{Duration, Instant};

use glam::Vec3;
use rand::RngExt;
use ro_content::{AiProfile, CmKey, MechanicSettings, MsKey, PercentKey};

use crate::effect::Effect;
use crate::instance::InstanceView;
use crate::npc::Npc;
use crate::unit::UnitRef;

/// The phase of an NPC's think and wander clocks inside one interval, each a fraction in
/// `0.0..1.0`, the seed of its decision stream and the time of its birth, drawn with the instance's
/// seeded RNG when a body is spawned or revived (Task 18, taken from HDKO's boot spike,
/// `docs/phase-3/hdko-npc-ai.md` §2 "Traps"): the first think after boot does not move every
/// monster in one tick. The first think is due `think_phase` × `AiScanIntervalMs` after the birth,
/// the first wander `wander_phase` × the profile's pause.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiClocks {
    /// Phase of the think clock.
    pub think_phase: f32,
    /// Phase of the wander clock.
    pub wander_phase: f32,
    /// Seed of the decision stream ([`AiRng`]).
    pub stream_seed: u64,
    /// When the body was spawned or revived (the tick's time).
    pub born_at: Instant,
}

impl AiClocks {
    /// Clocks born at `now` with a random phase each and a stream seed, drawn from `rng` (think,
    /// wander, then the seed).
    pub fn random(rng: &mut impl rand::Rng, now: Instant) -> Self {
        Self {
            think_phase: rng.random_range(0.0_f32..1.0),
            wander_phase: rng.random_range(0.0_f32..1.0),
            stream_seed: rng.next_u64(),
            born_at: now,
        }
    }

    /// When the first think is due with the think interval `interval`.
    pub fn first_think_at(&self, interval: Duration) -> Instant {
        Duration::try_from_secs_f32(interval.as_secs_f32() * self.think_phase)
            .ok()
            .and_then(|delay| self.born_at.checked_add(delay))
            .unwrap_or(self.born_at)
    }
}

/// The mechanic keys of the AI (K146, all guessed), read once per pass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiSettings {
    /// `AiScanIntervalMs`: the think interval.
    pub scan_interval: Duration,
    /// `AiLeashCm`: the leash of a profile with neither a give-up distance nor a slot distance.
    pub leash_fallback_cm: f32,
    /// `AiActivityMarginCm`: the margin of the activity gate.
    pub activity_margin_cm: f32,
    /// The keep-or-switch thresholds.
    pub arms: SwitchArms,
    /// `MonsterAreaHitDelayMs`: how long after its start an area lands.
    pub area_delay: Duration,
    /// `MonsterAreaWarningMs`: the same for an area with a mark on the ground.
    pub marked_area_delay: Duration,
    /// `MonsterThrowDelayMs`: how long after its start a throw hits.
    pub throw_delay: Duration,
    /// `MonsterTurnWaitPercent`: the wait columns are read as this percent of seconds.
    pub turn_wait_percent: u32,
    /// `MonsterRandomAreaIntervalMs`: the time between two areas thrown around a monster.
    pub random_area_interval: Duration,
}

impl AiSettings {
    /// The settings of `mechanics`.
    pub fn from_mechanics(mechanics: &MechanicSettings) -> Self {
        // The load's range check keeps every percent key inside 0 ..= 100.
        let percent = |key| u8::try_from(mechanics.percent(key)).unwrap_or(u8::MAX);
        let ms = |key| Duration::from_millis(u64::from(mechanics.ms(key)));
        Self {
            scan_interval: Duration::from_millis(u64::from(mechanics.ms(MsKey::AiScanIntervalMs))),
            leash_fallback_cm: decide::cm_of(mechanics.cm(CmKey::AiLeashCm)),
            activity_margin_cm: decide::cm_of(mechanics.cm(CmKey::AiActivityMarginCm)),
            arms: SwitchArms {
                harder_hit: percent(PercentKey::AiKeepHarderHitPercent),
                farther_striker: percent(PercentKey::AiKeepFartherStrikerPercent),
                lower_defence: percent(PercentKey::AiKeepLowerDefencePercent),
            },
            area_delay: ms(MsKey::MonsterAreaHitDelayMs),
            marked_area_delay: ms(MsKey::MonsterAreaWarningMs),
            throw_delay: ms(MsKey::MonsterThrowDelayMs),
            turn_wait_percent: mechanics.percent(PercentKey::MonsterTurnWaitPercent),
            random_area_interval: ms(MsKey::MonsterRandomAreaIntervalMs),
        }
    }
}

/// What one compute pass did, for the metrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AiTickStats {
    /// Think passes run.
    pub thinks: u32,
    /// Acquire scans run (the activity gate was open).
    pub scans: u32,
    /// NPCs active after their last think: a player inside the activity radius, or engaged
    /// (`ro_ai_active_npcs`).
    pub active: u32,
}

/// The first time `base + k × interval` (`k` ≥ 0) that is at or after `now` (`strictly`: after
/// `now`); `now + interval` if the arithmetic overflows.
fn phase_point(base: Instant, now: Instant, interval: Duration, strictly: bool) -> Instant {
    if base > now {
        return base;
    }
    let interval_ns = interval.as_nanos();
    if interval_ns == 0 {
        return now;
    }
    let elapsed_ns = now.duration_since(base).as_nanos();
    let mut steps = elapsed_ns / interval_ns;
    if strictly || !elapsed_ns.is_multiple_of(interval_ns) {
        steps = steps.saturating_add(1);
    }
    steps
        .checked_mul(interval_ns)
        .and_then(|ns| u64::try_from(ns).ok())
        .and_then(|ns| base.checked_add(Duration::from_nanos(ns)))
        .or_else(|| now.checked_add(interval))
        .unwrap_or(now)
}

/// When `npc`'s think is scheduled: its next think, or its first, one random phase of the interval
/// after its birth.
fn scheduled_think(npc: &Npc, interval: Duration) -> Instant {
    npc.memory
        .next_think_at
        .unwrap_or_else(|| npc.clocks.first_think_at(interval))
}

/// When `npc` thinks, seen at `now`: its scheduled think, or, when that lies a whole interval or
/// more in the past (the pass was skipped while the instance had no players), the body's own phase
/// point at or after `now`. So a body keeps the random phase it was born with, and the thinks stay
/// spread over the ticks of one interval when players come back (HDKO's boot trap, `npcst` §2).
fn think_due_at(npc: &Npc, interval: Duration, now: Instant) -> Instant {
    let scheduled = scheduled_think(npc, interval);
    if now.saturating_duration_since(scheduled) < interval {
        scheduled
    } else {
        phase_point(scheduled, now, interval, false)
    }
}

/// When the think after one at `now` is due: the first phase point of `npc`'s schedule after
/// `now` (a struck interrupt starts a new phase at the strike, as HDKO's does).
fn next_think_after(npc: &Npc, interval: Duration, now: Instant) -> Instant {
    phase_point(scheduled_think(npc, interval), now, interval, true)
}

/// The goal and the speed of this tick's step in `state`, if the state moves the body. A chase goes
/// to the stand-off point; to the target itself while the level's navmesh blocks the straight walk to
/// that point, or the profile asks for sight of its target and the monster does not see it (Phase 8
/// Task 18): the way around the obstacle ([`crate::nav::steer`]) leads toward the target, and the
/// next think stops the chase as soon as the target is in reach and in sight.
fn movement(
    state: &AiState,
    npc: &Npc,
    profile: &AiProfile,
    ranged: bool,
    view: &AiView<'_>,
) -> Option<(Vec3, u32)> {
    match *state {
        AiState::Wander { to } => speed_cm_s(profile.speeds.idle).map(|speed| (to, speed)),
        AiState::Chase { target, .. } => {
            let target = view.unit(target)?;
            let speed = chase::chase_speed(profile, ranged)?;
            let reach = chase::reach_cm(profile, ranged);
            let goal = stand_off(npc.unit.position, target.position, reach);
            let eyes = view.npc_feet(npc);
            let target_feet = view.feet(target.unit, target.position);
            let goal_feet = goal.with_z(target_feet.z);
            let blocked = !view.sees(eyes, goal_feet)
                || (profile.attack_requires_line_of_sight && !view.sees(eyes, target_feet));
            Some((if blocked { target.position } else { goal }, speed))
        }
        AiState::Flee { to, .. } => speed_cm_s(profile.speeds.flee).map(|speed| (to, speed)),
        // The return walks at the chase speed (`idle_maximum_slot_speed`'s unit is open, M-7).
        AiState::Return { to } => chase::chase_speed(profile, false).map(|speed| (to, speed)),
        AiState::Idle { .. } | AiState::Attack { .. } | AiState::Dead => None,
    }
}

/// The compute pass of the AI at `now` (see the module documentation): its effects go to `out`.
/// Allocation-free while `out` has room (R-RUST-7).
pub fn tick(view: &InstanceView<'_>, now: Instant, out: &mut Vec<Effect>) -> AiTickStats {
    let mut stats = AiTickStats::default();
    // An instance without players skips every brain (HDKO `Map.cpp:455-490`, D-6).
    if view.players().next().is_none() {
        return stats;
    }
    let content = view.content();
    let settings = AiSettings::from_mechanics(&content.mechanics);
    let ai_view = AiView::new(*view);
    // Whether a `PawnAtack` profile can answer for its group: asked once, at the first strike.
    let mut group_answerers: Option<bool> = None;
    for (key, npc) in view.npcs().iter() {
        // Dead or asleep (Task 31's lock entry): decisions stop, effects tick, the think clock is not
        // consumed.
        if !npc.is_alive() || is_asleep(npc, now) {
            continue;
        }
        // A guard tower has a brain of its own (Phase 11 BATCH21-M, [`tower`]): it never moves.
        if let Some(guard) = npc.guard {
            guard_tower(&ai_view, key, npc, guard, &settings, now, &mut stats, out);
            continue;
        }
        let Some(profile) = content.ai.get(npc.template) else {
            continue;
        };
        let due = think_due_at(npc, settings.scan_interval, now);
        let (state, ranged) = if due <= now {
            // The strike this think resolves, for the `PawnAtack` groups around the body (K205).
            let strike = npc.memory.strike;
            let mut rng = npc.memory.rng.clone();
            let mut decision = think(npc, profile, &ai_view, &settings, &mut rng, now);
            decision.memory.rng = rng;
            stats.thinks = stats.thinks.saturating_add(1);
            stats.scans = stats.scans.saturating_add(u32::from(decision.scanned));
            stats.active = stats
                .active
                .saturating_add(u32::from(decision.memory.active));
            let outcome = (decision.state, decision.memory.ranged);
            out.push(Effect::NpcSetState {
                npc: key,
                state: decision.state,
                memory: decision.memory,
            });
            match decision.action {
                Some(AiAction::Swing { target }) => {
                    out.push(Effect::NpcAttack { npc: key, target })
                }
                Some(AiAction::Cast { target, magic }) => {
                    out.push(Effect::NpcCast {
                        npc: key,
                        target,
                        magic,
                    });
                }
                None => {}
            }
            if let Some(cast) = decision.turn.lands {
                out.push(Effect::NpcTurnCast { npc: key, cast });
            }
            if let Some(shown) = decision.turn.shows {
                out.push(Effect::NpcSkillShown { npc: key, shown });
            }
            if let Some(target) = decision.assist {
                group::assist(view, &ai_view, key, npc, profile, target, out);
            }
            if let Some(strike) = strike
                && *group_answerers.get_or_insert_with(|| group::any_group_answerer(content))
            {
                group::join_fight(view, &ai_view, key, npc, strike.by, out);
            }
            outcome
        } else {
            stats.active = stats.active.saturating_add(u32::from(npc.memory.active));
            if due != scheduled_think(npc, settings.scan_interval) {
                // An overdue body waits for its own phase point instead of thinking in the tick
                // the players came back with every other body.
                let mut memory = npc.memory.clone();
                memory.next_think_at = Some(due);
                out.push(Effect::NpcSetState {
                    npc: key,
                    state: npc.ai,
                    memory,
                });
            }
            (npc.ai, npc.memory.ranged)
        };
        if let Some((to, speed_cm_s)) = movement(&state, npc, profile, ranged, &ai_view) {
            out.push(Effect::NpcMove {
                npc: key,
                to,
                speed_cm_s,
            });
        }
    }
    stats
}

/// The compute pass of the guard tower `npc` (`key`) of `guard` at `now`: its think when its clock is due, as
/// [`tower::think`] decides it; an overdue body takes its own phase point as every body does ([`think_due_at`]).
#[allow(
    clippy::too_many_arguments,
    reason = "one tower's pass: view, key, body, guard, settings, time, stats and the effect list"
)]
fn guard_tower(
    ai_view: &AiView<'_>,
    key: crate::npc::NpcKey,
    npc: &Npc,
    guard: ro_content::GuardTower,
    settings: &AiSettings,
    now: Instant,
    stats: &mut AiTickStats,
    out: &mut Vec<Effect>,
) {
    let due = think_due_at(npc, settings.scan_interval, now);
    if due > now {
        stats.active = stats.active.saturating_add(u32::from(npc.memory.active));
        if due != scheduled_think(npc, settings.scan_interval) {
            let mut memory = npc.memory.clone();
            memory.next_think_at = Some(due);
            out.push(Effect::NpcSetState {
                npc: key,
                state: npc.ai,
                memory,
            });
        }
        return;
    }
    let attack_interval = ai_view
        .combat(npc.template)
        .attack_interval_ms
        .map(|ms| Duration::from_millis(u64::from(ms)));
    let decision = tower::think(
        npc,
        guard,
        ai_view,
        settings.scan_interval,
        attack_interval,
        now,
    );
    stats.thinks = stats.thinks.saturating_add(1);
    stats.scans = stats.scans.saturating_add(1);
    stats.active = stats
        .active
        .saturating_add(u32::from(decision.memory.active));
    out.push(Effect::NpcSetState {
        npc: key,
        state: decision.state,
        memory: decision.memory,
    });
    if let Some(AiAction::Swing { target }) = decision.action {
        out.push(Effect::NpcAttack { npc: key, target });
    }
}

/// Whether `npc` sleeps at `now` (Task 31: its sleep entry, [`crate::buff::BuffType::SLEEP`]).
pub fn is_asleep(npc: &Npc, now: Instant) -> bool {
    npc.unit
        .buffs
        .get(crate::buff::BuffType::SLEEP)
        .is_some_and(|sleep| sleep.ends_at > now)
}

/// The struck interrupt (taken from HDKO, `Monster.cpp:902-941`): the apply-side hook of a hit on
/// `npc` by `by` for `amount` damage at `now` (Task 24's damage apply calls it; 0 for a miss). It
/// records the damage in the ledger (damage only, never healing) and the strike, and sets the
/// NPC's next think to `now`, so the reaction comes on the next pass. A corpse and a negative amount
/// change nothing.
pub fn on_struck(npc: &mut Npc, by: UnitRef, amount: i32, now: Instant) {
    if !npc.is_alive() || amount < 0 {
        return;
    }
    npc.ledger.record(by, amount, now);
    npc.memory.strikes = npc.memory.strikes.wrapping_add(1);
    npc.memory.strike = Some(Strike {
        by,
        amount,
        at: now,
    });
    npc.memory.next_think_at = Some(now);
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTERVAL: Duration = Duration::from_millis(300);

    #[test]
    fn a_phase_point_lies_on_the_grid_of_its_base() {
        let base = Instant::now();
        let ms = Duration::from_millis;
        // The base itself when it lies ahead.
        assert_eq!(
            phase_point(base + ms(40), base, INTERVAL, false),
            base + ms(40)
        );
        assert_eq!(
            phase_point(base + ms(40), base, INTERVAL, true),
            base + ms(40)
        );
        // On a grid point: at or after keeps it, strictly after takes the next.
        let on = base + 3 * INTERVAL;
        assert_eq!(phase_point(base, on, INTERVAL, false), on);
        assert_eq!(phase_point(base, on, INTERVAL, true), on + INTERVAL);
        // Between two points (a late or skipped tick): the next point, never `now + interval`.
        let late = base + 3 * INTERVAL + ms(120);
        assert_eq!(
            phase_point(base, late, INTERVAL, false),
            base + 4 * INTERVAL
        );
        assert_eq!(phase_point(base, late, INTERVAL, true), base + 4 * INTERVAL);
        // Many intervals overdue: still on the grid.
        let overdue = base + ms(60_000) + ms(7);
        let point = phase_point(base, overdue, INTERVAL, false);
        assert!(point >= overdue && point < overdue + INTERVAL);
        assert_eq!((point - base).as_nanos() % INTERVAL.as_nanos(), 0);
        // A zero interval (refused by the key's range) answers `now`.
        assert_eq!(phase_point(base, late, Duration::ZERO, true), late);
        // Arithmetic beyond the range falls back without a panic, never before `now`.
        let huge = Duration::from_secs(u64::MAX / 4);
        assert!(phase_point(base, late, huge, true) >= late);
    }
}
