//! Compute phase of visibility: judges who sees whom and only collects [`Effect`]s (R-ARCH-2).

use super::{DisappearReason, InterestState, push_appears};
use crate::effect::Effect;
use crate::instance::Instance;
use crate::interest::{Subject, update_visible};
use crate::unit::UnitRef;
use std::time::Instant;

impl Instance {
    /// Whether this tick recomputes the visible sets.
    pub(super) fn is_interest_update_tick(&self) -> bool {
        self.interest.as_deref().is_some_and(|interest| {
            self.ticks
                .is_multiple_of(u64::from(interest.setup.config.update_every_ticks))
        })
    }

    /// The subject `unit` as viewers see it; `None` when it no longer exists or is not
    /// interest-managed.
    pub(super) fn subject(&self, interest: &InterestState, unit: UnitRef) -> Option<Subject> {
        let (pos, radius) = match unit {
            UnitRef::Player(id) => (
                self.players.get(id)?.player.unit.position,
                interest.setup.radii.player_pawn,
            ),
            UnitRef::Level(index) => {
                let (class, pos) = self.zone.as_deref()?.level_actor_placement(index)?;
                (pos, interest.level_radius(class)?)
            }
            // A dynamic actor (Task 20): its kind tells the class; a spawned NPC's own class may be another (a portal
            // gate, BATCH21-L, seen from farther than a monster).
            dynamic => {
                let (kind, pos) = self.dynamic_placement(dynamic)?;
                (
                    pos,
                    interest.dynamic_radius(self.dynamic_class(dynamic, kind).name)?,
                )
            }
        };
        Some(Subject {
            unit,
            pos,
            radius,
            always_relevant: false,
        })
    }

    /// Whether the client of `placed` is ready to see others: its UDP join is written.
    pub(super) fn client_ready(placed: &crate::instance::InstancePlayer) -> bool {
        placed
            .conn
            .as_ref()
            .and_then(|c| c.udp.as_deref())
            .is_some_and(crate::zone::udp_join::UdpSession::is_joined)
    }

    /// Compute phase at `now`: the visibility effects of this tick (see the module documentation).
    pub(crate) fn compute_visibility(&self, now: Instant, out: &mut Vec<Effect>) {
        let Some(interest) = self.interest.as_deref() else {
            return;
        };
        let update = self.is_interest_update_tick();
        let budget = interest.setup.budget;
        let hysteresis = interest.setup.config.hysteresis_pct;
        let mut subjects: Vec<Subject> = Vec::new();
        for (viewer, placed) in &self.players {
            let state = &placed.interest;
            if !state.ready {
                if Self::client_ready(placed) {
                    out.push(Effect::ViewReady { viewer });
                }
                continue;
            }
            if !update {
                if !state.pending.is_empty() {
                    push_appears(viewer, &state.pending, budget, true, out);
                }
                continue;
            }
            let position = placed.player.unit.position;
            subjects.clear();
            for candidate in interest.grid.candidates(position, interest.max_exit_cm) {
                if candidate == UnitRef::Player(viewer) {
                    continue;
                }
                if let Some(subject) = self.subject(interest, candidate) {
                    subjects.push(subject);
                }
            }
            let diff = update_visible(&state.visible, position, &subjects, &interest.setup.config);
            let mut outside: Vec<(UnitRef, Instant)> = Vec::new();
            for unit in diff.leave {
                let Some(subject) = self.subject(interest, unit) else {
                    out.push(Effect::Disappear {
                        viewer,
                        subject: unit,
                        reason: DisappearReason::Removed,
                    });
                    continue;
                };
                let exit = subject.radius.exit_cm(hysteresis).unwrap_or(u32::MAX);
                let exit_sq = f64::from(exit) * f64::from(exit);
                let distance_sq = (subject.pos - position).as_dvec3().length_squared();
                // Still inside its exit radius: the cap pushed it out, at once. Beyond it: only
                // after the relevant timeout.
                let since = state.outside_since(unit).unwrap_or(now);
                if distance_sq <= exit_sq
                    || now.saturating_duration_since(since) >= interest.relevant_timeout
                {
                    out.push(Effect::Disappear {
                        viewer,
                        subject: unit,
                        reason: DisappearReason::OutOfRange,
                    });
                } else {
                    outside.push((unit, since));
                }
            }
            // `diff.leave` is in UnitRef order, so `outside` is too.
            if outside != state.outside {
                out.push(Effect::OutsideSince {
                    viewer,
                    subjects: outside,
                });
            }
            push_appears(viewer, &diff.enter, budget, !state.pending.is_empty(), out);
        }
    }
}
