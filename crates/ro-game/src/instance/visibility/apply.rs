//! Apply phase of visibility: the appear, disappear and view effects change the visible sets
//! (R-ARCH-2), and the appear sinks are dispatched after them.

use super::{Change, DisappearReason, LogSubject, PlayerInterest};
use crate::effect::Effect;
use crate::instance::Instance;
use crate::instance::budget::OpenBudget;
use crate::unit::{PlayerId, UnitRef};
use crate::zone::dynamic_actors::DynamicKind;
use std::time::Instant;

impl Instance {
    /// Apply phase: `viewer`'s client is ready to see others. Checked again here: a UDP attach or
    /// detach of the same tick, applied before, may have replaced or ended the session compute saw
    /// joined. A player without a connection (test support, [`Instance::add_player`]) has no client
    /// to wait for.
    pub(crate) fn apply_view_ready(&mut self, viewer: PlayerId) {
        if let Some(placed) = self.players.get_mut(viewer)
            && (placed.conn.is_none() || Self::client_ready(placed))
        {
            placed.interest.ready = true;
        }
    }

    /// Makes `viewer` a fresh viewer between ticks, as a new UDP session does. Test support only:
    /// production resets a viewer in the apply of its UDP attach or detach.
    #[doc(hidden)]
    pub fn reset_view(&mut self, viewer: PlayerId) {
        self.reset_viewer(viewer);
        self.dispatch_visibility();
    }

    /// Apply phase: `viewer` is a fresh viewer again (its UDP session began anew or ended): it
    /// sees nothing, waits for nothing and is not ready. The sinks get a reset, no disappears: the
    /// channels went with the old session.
    pub(crate) fn reset_viewer(&mut self, viewer: PlayerId) {
        let (Some(interest), Some(placed)) =
            (self.interest.as_deref_mut(), self.players.get_mut(viewer))
        else {
            return;
        };
        for seen in placed.interest.visible.iter() {
            interest.observers.remove(seen, viewer);
        }
        interest.changes.retain(|c| c.viewer() != viewer);
        interest.changes.push(Change::Reset { viewer });
        let filed_at = placed.interest.filed_at;
        placed.interest = PlayerInterest {
            filed_at,
            ..PlayerInterest::default()
        };
    }

    /// Apply phase: `subject` appears to `viewer` (ignored for the viewer itself, a viewer not
    /// ready, a subject that no longer exists, or one already visible).
    pub(crate) fn apply_appear(&mut self, viewer: PlayerId, subject: UnitRef) {
        if subject == UnitRef::Player(viewer) || self.interest.is_none() {
            return;
        }
        let appears = self
            .players
            .get(viewer)
            .is_some_and(|p| p.interest.ready && !p.interest.visible.contains(subject));
        if !appears {
            return;
        }
        let target = self.log_subject(subject);
        if target.position.is_none() {
            // It no longer exists.
            return;
        }
        let (Some(interest), Some(placed)) =
            (self.interest.as_deref_mut(), self.players.get_mut(viewer))
        else {
            return;
        };
        placed.interest.visible.insert(subject);
        interest.observers.add(subject, viewer);
        interest.changes.push(Change::Appear { viewer, subject });
        target.log_appear(&placed.player);
    }

    /// What the appear and disappear lines name of `subject` (Task 26 diagnostics): its kind and id
    /// from the reference itself (a level actor's index), a player's character id while it is in
    /// the instance (never a name), and where it is, if it still exists.
    pub(super) fn log_subject(&self, subject: UnitRef) -> LogSubject {
        match subject {
            UnitRef::Player(id) => {
                let player = self.players.get(id).map(|p| &p.player);
                LogSubject {
                    kind: "player",
                    id: player.map(|p| p.character.0),
                    position: player.map(|p| p.unit.position),
                }
            }
            UnitRef::Level(index) => LogSubject {
                kind: "npc",
                id: Some(i64::try_from(index.get()).unwrap_or(i64::MAX)),
                position: self
                    .zone
                    .as_deref()
                    .and_then(|zone| zone.level_actor_placement(index))
                    .map(|(_, position)| position),
            },
            dynamic => LogSubject {
                kind: DynamicKind::of(dynamic).map_or("dynamic", DynamicKind::log_name),
                id: self.dynamic_log_id(dynamic),
                position: self
                    .dynamic_placement(dynamic)
                    .map(|(_, position)| position),
            },
        }
    }

    /// Apply phase: `subject` disappears from `viewer`, if visible.
    pub(crate) fn apply_disappear(
        &mut self,
        viewer: PlayerId,
        subject: UnitRef,
        reason: DisappearReason,
    ) {
        let visible = self
            .players
            .get(viewer)
            .is_some_and(|p| p.interest.visible.contains(subject));
        if !visible {
            return;
        }
        let target = self.log_subject(subject);
        let (Some(interest), Some(placed)) =
            (self.interest.as_deref_mut(), self.players.get_mut(viewer))
        else {
            return;
        };
        placed.interest.visible.remove(subject);
        placed.interest.outside.retain(|(s, _)| *s != subject);
        interest.observers.remove(subject, viewer);
        interest.record_disappear(viewer, subject, reason);
        target.log_disappear(&placed.player, reason);
    }

    /// Apply phase: the subjects waiting to appear to `viewer`, nearest first. Ignored for a
    /// viewer that is not ready (reset earlier in this apply: the list belongs to its old view).
    pub(crate) fn apply_defer_appears(&mut self, viewer: PlayerId, subjects: Vec<UnitRef>) {
        if let Some(placed) = self.players.get_mut(viewer)
            && placed.interest.ready
        {
            let newly = subjects
                .iter()
                .filter(|s| !placed.interest.pending.contains(s))
                .count();
            self.metrics.record_deferred(newly);
            placed.interest.pending = subjects;
        }
    }

    /// Apply phase: `viewer`'s visible subjects beyond their exit radius and since when. Ignored
    /// for a viewer that is not ready (reset earlier in this apply).
    pub(crate) fn apply_outside_since(
        &mut self,
        viewer: PlayerId,
        subjects: Vec<(UnitRef, Instant)>,
    ) {
        if let Some(placed) = self.players.get_mut(viewer)
            && placed.interest.ready
        {
            placed.interest.outside = subjects;
        }
    }

    /// Apply phase, end: hands this tick's changes to the sinks, resets first, then disappears,
    /// then appears. Changes a sink makes meanwhile wait for the next tick's dispatch.
    pub(crate) fn dispatch_visibility(&mut self) {
        let Some(interest) = self.interest.as_deref_mut() else {
            return;
        };
        if interest.changes.is_empty() {
            return;
        }
        let mut changes = std::mem::take(&mut interest.changes);
        let mut sinks = std::mem::take(&mut self.appear_sinks);
        for change in &changes {
            if let Change::Reset { viewer } = *change {
                for sink in &mut sinks {
                    sink.reset(viewer, self);
                }
            }
        }
        for disappears in [true, false] {
            for change in &changes {
                match *change {
                    Change::Disappear {
                        viewer,
                        subject,
                        reason,
                    } if disappears => {
                        self.metrics.record_disappear(reason);
                        for sink in &mut sinks {
                            sink.disappear(viewer, subject, reason, self);
                        }
                    }
                    Change::Appear { viewer, subject } if !disappears => {
                        self.metrics.record_appear();
                        for sink in &mut sinks {
                            sink.appear(viewer, subject, self);
                        }
                    }
                    Change::Disappear { .. } | Change::Appear { .. } | Change::Reset { .. } => {}
                }
            }
        }
        // A sink added during dispatch (none does today) is kept after the existing ones.
        sinks.append(&mut self.appear_sinks);
        self.appear_sinks = sinks;
        changes.clear();
        if let Some(interest) = self.interest.as_deref_mut() {
            // Keep the allocation for the next tick (R-RUST-7), and anything a sink changed.
            changes.append(&mut interest.changes);
            interest.changes = changes;
        }
    }

    /// After apply, on an update tick: records every ready viewer's visible count.
    pub(crate) fn record_visible_counts(&self) {
        if !self.is_interest_update_tick() {
            return;
        }
        for placed in self.players.values() {
            if placed.interest.ready {
                self.metrics.record_visible(placed.interest.visible.len());
            }
        }
    }
}

/// Proposes the appears of `viewer` from a nearest-first list within `budget`, and the new pending
/// list when something waits or a pending list has to be cleared.
pub(super) fn push_appears(
    viewer: PlayerId,
    nearest_first: &[UnitRef],
    budget: OpenBudget,
    had_pending: bool,
    out: &mut Vec<Effect>,
) {
    let (now, later) = budget.split(nearest_first);
    for subject in now {
        out.push(Effect::Appear {
            viewer,
            subject: *subject,
        });
    }
    if had_pending || !later.is_empty() {
        out.push(Effect::DeferAppears {
            viewer,
            subjects: later.to_vec(),
        });
    }
}
