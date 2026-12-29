//! One think pass of a monster (plan Phase 3 Task 21), in HDKO's order (`Monster.cpp:128-900`,
//! `npcst` §1.2), with Rise's rows deciding every reaction and distance:
//!
//! 1. (the caller) stop if dead or asleep without consuming the think clock; stop if the think is
//!    not due (one clock, `AiScanIntervalMs`; HDKO's second scan clock is not taken);
//! 2. the activity gate (D-6), which gates only the acquire scan;
//! 3. keep the current target: still a target ([`is_target`]); apply the give-up rule;
//! 4. resolve a strike recorded since the last pass: the reaction of the Idle configuration's
//!    `Damage` trigger when the monster has no target, keep or switch when another unit struck it;
//! 5. acquire by sight, if there is no target (not while fleeing or returning): only a `Player`
//!    trigger scans; a `PawnAtack` trigger answers attacks in step 4 (K205);
//! 6. group assist, if a strike asked for one (Family rows only);
//! 7. no target: flee on, return to the spawn placement after a lost target or a flee leg, else
//!    idle and wander;
//! 8. a target: a scripted cast ([`super::turns`]), else a swing (or the skill in its place) if within
//!    reach, else a step toward it.
//!
//! **Our rules where neither Rise nor HDKO decides (registered):** a returning monster acquires
//! nothing by sight until it is home, so a player cannot drag it past its leash by staying in its
//! aggro radius; after a give-up (the target beyond the give-up distance, or a leash break, Rise's
//! `EChaseGiveUpReason::LeashBreak`) a strike is recorded in the ledger and nothing else until the
//! body is home, where it heals to full (our guesses, not HDKO's; confirmed by `#a4`: the Beast's
//! HP after it gave up); a return after a lost target or a flee leg still reacts to a strike and
//! does not heal; a monster that lost its target (dead, gone, invisible) takes again the nearest
//! attacker of its ledger inside its `targets_consideration_radius` (HDKO's re-take,
//! `Monster.cpp:406-452`, with Rise's radius). The think clock keeps the body's random phase
//! ([`super::AiClocks`]), and a wander more than one pause and one think interval overdue (the pass
//! was skipped while the instance had no players) draws a new phase instead of starting with every
//! other body.

use std::time::{Duration, Instant};

use rand::RngExt;
use ro_content::placement::random_point_within;
use ro_content::{AiProfile, DamageReaction, EnumIdleType, MagicId, TagTrigerGroup};

use super::AiSettings;
use super::chase::{
    arrived, chase_speed, delay_of, first_swing_at, next_action_at, reach_cm, speed_cm_s,
};
use super::decide::{
    Limits, SWITCH_ROLL_MAX, TargetChoice, TargetFacts, fights_back, is_target, keep_or_switch,
    strike_reaction,
};
use super::flee::flee_goal;
use super::forced::Forcing;
use super::scan::{
    AiView, NpcCombat, UnitFacts, horizontal_cm, hostile_to_players, takes_on_sight,
};
use super::state::{AiMemory, AiState};
use super::turns::{self, TurnMemory, TurnStep};
use crate::npc::Npc;
use crate::unit::UnitRef;

/// What a monster does with its action clock in this pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiAction {
    /// A basic swing ([`crate::effect::Effect::NpcAttack`], resolved by Task 24).
    Swing {
        /// The target.
        target: UnitRef,
    },
    /// The skill in the place of a swing's hit ([`crate::effect::Effect::NpcCast`], Phase 4 Task 38c).
    Cast {
        /// The target.
        target: UnitRef,
        /// The skill.
        magic: MagicId,
    },
}

/// The outcome of one think pass.
#[derive(Debug, Clone, PartialEq)]
pub struct AiDecision {
    /// The state after the pass.
    pub state: AiState,
    /// The memory after the pass (its decision stream is the caller's to set).
    pub memory: AiMemory,
    /// The swing or cast of this pass.
    pub action: Option<AiAction>,
    /// The scripted cast that starts or lands in this pass (Phase 4 Task 38c).
    pub turn: TurnStep,
    /// The target the monster's group is asked to take (a struck Family monster).
    pub assist: Option<UnitRef>,
    /// Whether the pass ran the acquire scan (the activity gate was open).
    pub scanned: bool,
}

/// The target side of a pass after steps 3 and 4.
struct Engagement {
    target: Option<UnitFacts>,
    /// The target was lost (dead, gone, no longer a target) or given up in this pass.
    dropped: bool,
    /// The chase was given up in this pass.
    gave_up: bool,
    /// The attacker to flee from (a `Damage` → Flee reaction).
    flee_from: Option<UnitFacts>,
    /// A strike asked the group for help.
    shout: bool,
}

/// One think pass of `npc` at `now` (see the module documentation). Pure: it reads `npc`, its
/// profile, the view and the settings, draws from `rng`, and returns the decision; the caller turns
/// it into effects.
pub fn think(
    npc: &Npc,
    profile: &AiProfile,
    view: &AiView<'_>,
    settings: &AiSettings,
    rng: &mut impl rand::Rng,
    now: Instant,
) -> AiDecision {
    let limits = Limits::of(profile, settings);
    let position = npc.unit.position;
    let mut memory = npc.memory.clone();
    memory.next_think_at = Some(super::next_think_after(npc, settings.scan_interval, now));
    let strike = memory.strike.take();
    let hostile = hostile_to_players(view.family(npc.template));

    // 2. The activity gate: is any player near enough to matter?
    let gate_open = view.any_player_within(position, limits.activity_radius_cm);

    // 3. and 4. Keep the target, then the strike.
    let mut engagement = keep(npc, view, &limits, &mut memory);
    if let Some(strike) = strike {
        resolve_strike(
            npc,
            profile,
            view,
            settings,
            &limits,
            &mut memory,
            &mut engagement,
            hostile,
            strike.by,
            strike.amount,
            rng,
        );
    }

    // 4b. A taunt (Task 31, [`super::forced`]): a strike cannot take the taunter's place.
    match super::forced::forcing(&memory, view, &limits, position, now) {
        Forcing::Absent => {}
        Forcing::Lost => memory.forced = None,
        Forcing::Holds { facts, ranged } => {
            memory.ranged = ranged;
            memory.gave_up = false;
            engagement.target = Some(facts);
            engagement.dropped = false;
            engagement.gave_up = false;
            engagement.flee_from = None;
        }
    }

    // 5. Acquire.
    let returning = matches!(npc.ai, AiState::Return { .. }) || engagement.gave_up;
    let fleeing = matches!(npc.ai, AiState::Flee { .. }) || engagement.flee_from.is_some();
    let mut scanned = false;
    if engagement.target.is_none() && !returning && !fleeing && gate_open {
        if let Some(aggro) = profile
            .aggro
            .as_ref()
            .filter(|a| hostile && takes_on_sight(a))
        {
            scanned = true;
            // A trigger that asks for line of sight takes only a player the monster sees (Phase 8
            // Task 18, [`AiView::sees`]).
            let eyes = aggro.line_of_sight.then(|| view.npc_feet(npc));
            engagement.target = view.nearest_seen_target(position, aggro.distance_cm, eyes);
        }
        if engagement.target.is_none() && engagement.dropped && fights_back(profile, hostile) {
            engagement.target =
                view.nearest_attacker(&npc.ledger, position, profile.consideration_radius_cm);
        }
        if let Some(target) = engagement.target {
            memory.ranged = limits.ranged_at(horizontal_cm(position, target.position));
        }
    }

    // 6. Group assist: only Family rows, and only for a target the monster holds.
    let assist = engagement
        .target
        .filter(|_| engagement.shout && profile.group.kind == TagTrigerGroup::Family)
        .map(|t| t.unit);

    // 7. and 8.
    let mut action = None;
    let mut turn = TurnStep::default();
    let state = match engagement.target {
        Some(target) => {
            let combat = view.combat(npc.template);
            turn = turns::step(
                npc,
                profile,
                view,
                settings,
                &mut memory.turns,
                &target,
                rng,
                now,
            );
            // The landing of a shown cast is a think of its own.
            if let Some(casting) = memory.turns.casting {
                memory.next_think_at = Some(
                    memory
                        .next_think_at
                        .map_or(casting.lands_at, |next| next.min(casting.lands_at)),
                );
            }
            engage(
                npc,
                profile,
                view,
                settings,
                &combat,
                &mut memory,
                target,
                turn.holds,
                &mut action,
                rng,
                now,
            )
        }
        None => rest(
            npc,
            profile,
            view,
            &mut memory,
            &engagement,
            settings.scan_interval,
            rng,
            now,
        ),
    };
    memory.active = gate_open
        || matches!(
            state,
            AiState::Chase { .. }
                | AiState::Attack { .. }
                | AiState::Flee { .. }
                | AiState::Return { .. }
        );
    AiDecision {
        state,
        memory,
        action,
        turn,
        assist,
        scanned,
    }
}

/// Step 3: keeps the current target if it is still a target and the chase is not given up.
fn keep(npc: &Npc, view: &AiView<'_>, limits: &Limits, memory: &mut AiMemory) -> Engagement {
    let mut engagement = Engagement {
        target: None,
        dropped: false,
        gave_up: false,
        flee_from: None,
        shout: false,
    };
    let Some(current) = npc.ai.target() else {
        return engagement;
    };
    let position = npc.unit.position;
    match view.unit(current).filter(is_target) {
        Some(facts) => {
            let target_cm = horizontal_cm(position, facts.position);
            let ranged = limits.ranged_at(target_cm);
            let from_anchor_cm = horizontal_cm(position, memory.anchor);
            if limits.give_up(ranged, target_cm, from_anchor_cm).is_some() {
                engagement.dropped = true;
                engagement.gave_up = true;
                memory.gave_up = true;
            } else {
                memory.ranged = ranged;
                engagement.target = Some(facts);
            }
        }
        None => engagement.dropped = true,
    }
    engagement
}

/// Step 4: the reaction to the strike `by` (`amount` damage) recorded since the last pass; `hostile`:
/// the monster is hostile to players.
#[expect(
    clippy::too_many_arguments,
    reason = "one step of the pass reading the pass's own locals; a struct would only rename them"
)]
fn resolve_strike(
    npc: &Npc,
    profile: &AiProfile,
    view: &AiView<'_>,
    settings: &AiSettings,
    limits: &Limits,
    memory: &mut AiMemory,
    engagement: &mut Engagement,
    hostile: bool,
    by: UnitRef,
    amount: i32,
    rng: &mut impl rand::Rng,
) {
    let Some(striker) = view.unit(by).filter(is_target) else {
        return;
    };
    let position = npc.unit.position;
    let striker_cm = horizontal_cm(position, striker.position);
    match engagement.target {
        // A fleeing monster does not fight back, and one walking home after a give-up does not
        // turn round: the strike is in the ledger, nothing else.
        None if matches!(npc.ai, AiState::Flee { .. }) || memory.gave_up => {}
        None => match strike_reaction(profile, hostile, striker_cm) {
            DamageReaction::Attack => {
                engagement.target = Some(striker);
                engagement.shout = true;
                memory.ranged = limits.ranged_at(striker_cm);
            }
            // A body without a flee speed could never end its leg: it stands.
            DamageReaction::Flee if speed_cm_s(profile.speeds.flee).is_some() => {
                engagement.flee_from = Some(striker);
            }
            DamageReaction::Flee => {}
            DamageReaction::None => {}
        },
        Some(current) if current.unit == striker.unit => engagement.shout = true,
        Some(current) => {
            // Only a striker inside Rise's consideration radius can take the monster's attention.
            if striker_cm > profile.consideration_radius_cm {
                return;
            }
            let current_facts = TargetFacts {
                last_hit: npc
                    .ledger
                    .last_hit_of(current.unit)
                    .map_or(0, |hit| hit.amount),
                distance_cm: horizontal_cm(position, current.position),
                defence: current.defence,
            };
            let striker_facts = TargetFacts {
                last_hit: amount,
                distance_cm: striker_cm,
                defence: striker.defence,
            };
            let roll = rng.random_range(0..=SWITCH_ROLL_MAX);
            if keep_or_switch(&current_facts, &striker_facts, roll, &settings.arms)
                == TargetChoice::Switch
            {
                engagement.target = Some(striker);
                engagement.shout = true;
                memory.ranged = limits.ranged_at(striker_cm);
            }
        }
    }
}

/// Step 8: a swing within reach (or the skill in its place), else a step toward the target; a monster whose
/// cast is shown (`holds`) stands. A profile that asks for sight of the target (`attack_require_line_of_sight`)
/// swings only at a target it sees ([`AiView::sees`]).
#[expect(
    clippy::too_many_arguments,
    reason = "one step of the pass reading the pass's own locals; a struct would only rename them"
)]
fn engage(
    npc: &Npc,
    profile: &AiProfile,
    view: &AiView<'_>,
    settings: &AiSettings,
    combat: &NpcCombat<'_>,
    memory: &mut AiMemory,
    target: UnitFacts,
    holds: bool,
    action: &mut Option<AiAction>,
    rng: &mut impl rand::Rng,
    now: Instant,
) -> AiState {
    let distance_cm = horizontal_cm(npc.unit.position, target.position);
    let reach = reach_cm(profile, memory.ranged);
    // While a cast is shown the monster stands and does not swing.
    if holds {
        return AiState::Attack {
            target: target.unit,
            next_swing_at: memory.next_action_at.unwrap_or(now),
        };
    }
    // An attack row that asks for line of sight swings only at a target the monster sees (Phase 8
    // Task 18); else it walks on toward it.
    let unseen = profile.attack_requires_line_of_sight
        && !view.sees(view.npc_feet(npc), view.feet(target.unit, target.position));
    if distance_cm > reach || unseen {
        let since = match npc.ai {
            AiState::Chase { target: t, since } if t == target.unit => since,
            _ => now,
        };
        return AiState::Chase {
            target: target.unit,
            since,
        };
    }
    let mut due = memory
        .next_action_at
        .unwrap_or_else(|| first_swing_at(now, settings.scan_interval, rng));
    // A blinded monster neither swings nor lands a swing's skill until the blind ends (K282); the swing stays
    // due.
    if now >= due
        && !npc.unit.is_blinded(now)
        && let Some(interval_ms) = combat.attack_interval_ms
    {
        let skill = turns::swing_skill(npc, combat, view, distance_cm, reach, rng, now);
        *action = Some(match skill {
            Some(magic) => AiAction::Cast {
                target: target.unit,
                magic,
            },
            None => AiAction::Swing {
                target: target.unit,
            },
        });
        due = next_action_at(due, now, Duration::from_millis(u64::from(interval_ms)));
    }
    memory.next_action_at = Some(due);
    AiState::Attack {
        target: target.unit,
        next_swing_at: due,
    }
}

/// Step 7: no target. `scan_interval` is the think interval: a wander is noticed at most one
/// think late in normal running. A wander point is drawn around the home and put on the level's
/// navmesh when the pass draws it (P9-467, K372 (4), [`AiView::onto_mesh`]).
#[expect(
    clippy::too_many_arguments,
    reason = "one step of the pass reading the pass's own locals; a struct would only rename them"
)]
fn rest(
    npc: &Npc,
    profile: &AiProfile,
    view: &AiView<'_>,
    memory: &mut AiMemory,
    engagement: &Engagement,
    scan_interval: Duration,
    rng: &mut impl rand::Rng,
    now: Instant,
) -> AiState {
    let position = npc.unit.position;
    // Without a target a shown cast ends.
    memory.turns.casting = None;
    if let Some(attacker) = engagement.flee_from {
        return AiState::Flee {
            from: attacker.unit,
            to: flee_goal(position, attacker.position, profile.flee_distance_cm, rng),
        };
    }
    let pause = delay_of(profile.wander.delay);
    let home = memory.home;
    // A body without a chase speed could never walk home: it rests where it stands.
    let can_return = chase_speed(profile, false).is_some();
    let at_rest = |memory: &mut AiMemory| {
        // The fight is over: every scripted cast starts anew.
        memory.turns = TurnMemory::default();
        memory.next_wander_at = pause.and_then(|pause| now.checked_add(pause));
        AiState::Idle { since: now }
    };
    match npc.ai {
        AiState::Flee { from, to } => {
            if arrived(position, to) {
                if can_return {
                    AiState::Return { to: home }
                } else {
                    at_rest(memory)
                }
            } else {
                AiState::Flee { from, to }
            }
        }
        AiState::Return { to } => {
            if arrived(position, to) || !can_return {
                at_rest(memory)
            } else {
                AiState::Return { to }
            }
        }
        AiState::Chase { .. } | AiState::Attack { .. } | AiState::Dead => {
            if arrived(position, home) || !can_return {
                at_rest(memory)
            } else {
                AiState::Return { to: home }
            }
        }
        AiState::Wander { to } => {
            if arrived(position, to) {
                at_rest(memory)
            } else {
                AiState::Wander { to }
            }
        }
        AiState::Idle { since } => {
            let wanders = profile.wander.kind == EnumIdleType::RandomLocation
                && profile.wander.radius_cm > 0.0
                && speed_cm_s(profile.speeds.idle).is_some();
            let due = memory.next_wander_at.or_else(|| {
                pause.and_then(|pause| {
                    let phase = pause.as_secs_f32() * npc.clocks.wander_phase;
                    Duration::try_from_secs_f32(phase)
                        .ok()
                        .and_then(|delay| npc.clocks.born_at.checked_add(delay))
                })
            });
            match (wanders, due, pause) {
                (true, Some(due), Some(pause)) if now >= due => {
                    // A think notices a due wander up to one think interval late, so only a wander
                    // overdue by more than one pause and one think interval was missed by a
                    // skipped pass (an instance without players). Measured from the pause alone,
                    // a pause shorter than a think would be re-drawn at every think and the body
                    // would never wander (review n-2).
                    let missed = pause.saturating_add(scan_interval);
                    if !pause.is_zero() && now.saturating_duration_since(due) > missed {
                        // The pass was skipped while the instance had no players. A new phase
                        // from the body's stream, so the wanderers do not all start in the tick
                        // the players came back.
                        let phase = pause.as_secs_f32() * rng.random_range(0.0_f32..1.0);
                        memory.next_wander_at = Duration::try_from_secs_f32(phase)
                            .ok()
                            .and_then(|delay| now.checked_add(delay));
                        AiState::Idle { since }
                    } else {
                        let drawn = random_point_within(home, profile.wander.radius_cm, rng);
                        AiState::Wander {
                            to: view.onto_mesh(npc, drawn),
                        }
                    }
                }
                _ => AiState::Idle { since },
            }
        }
    }
}
