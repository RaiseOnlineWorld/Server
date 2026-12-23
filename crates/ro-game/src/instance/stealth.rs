//! The apply side of stealth and detection (plan Phase 3 Task 31, Phase 4 Task 23;
//! [`crate::magic::type9`]): the start, the ends and the records that tell them.
//!
//! - **Start** ([`Effect::Stealth`], [`Instance::hide`]) and **end** ([`Effect::EndStealth`],
//!   [`Instance::end_stealth`]): the s2c 0x09 of the player to itself and every player that sees it,
//!   and its own s2c 0x10 for the skill panel ([`crate::player`]'s `stealth` writers). The pawn's
//!   replicated `m_bInvisibilityType` follows the unit; a player that sees it later reads the state
//!   from the pawn's open and the s2c 0x03/0x05 entry.
//! - **Detection** ([`Effect::Detect`], [`Effect::EndDetection`]): the s2c 0x10 of the detector
//!   alone.
//! - **What ends a stealth**: the hooks the other applies call: an accepted client move
//!   ([`Instance::stealth_on_move`]), a basic swing ([`Instance::stealth_on_attack`]), a landed cast
//!   ([`Instance::stealth_on_cast`]), damage taken ([`Instance::stealth_on_damage`]), the deadline
//!   and a death ([`Instance::stealth_on_death`]). A teleport ends none: the official server's
//!   teleport body (`0x14576E7C0`) resets the stance only. A zone change leaves the instance with
//!   the pawn, so nothing is told.
//!
//! A stealthed NPC is not told: no record of one was captured (gap list, G-P3-132).

use std::sync::Arc;

use glam::Vec3;
use ro_content::MagicId;
use ro_protocol::TcpMessage;
use ro_protocol::enums::SteahSkillInitTye;

use super::Instance;
use crate::magic::type9::{Detection, Stealth, StealthEnd, StealthState};
use crate::unit::UnitRef;

#[cfg(doc)]
use crate::effect::Effect;

impl Instance {
    /// Apply of [`Effect::Stealth`]: a living unit hides (a stealth it holds is replaced).
    pub(super) fn hide(&mut self, unit: UnitRef, stealth: Stealth) {
        if !self.alive(unit) {
            return;
        }
        let Some(u) = self.unit_mut(unit) else {
            return;
        };
        let replaced = u.combat.stealth.replace(stealth);
        tracing::debug!(
            ?unit,
            magic_id = stealth.magic.0,
            state = ?stealth.state,
            replaced = replaced.is_some(),
            "stealthed"
        );
        self.tell_stealth(unit);
        if let Some(old) = replaced.filter(|old| old.magic != stealth.magic) {
            self.tell_panel(unit, SteahSkillInitTye::SteahRemove, old.magic);
        }
        self.tell_panel(unit, SteahSkillInitTye::SteahInit, stealth.magic);
    }

    /// Apply of [`Effect::EndStealth`]: an expiry only while it is still due (a stealth of the same
    /// tick replaced it otherwise); every other reason ends it.
    pub(super) fn end_stealth(&mut self, unit: UnitRef, reason: StealthEnd) {
        let now = self.tick_at;
        let Some(u) = self.unit_mut(unit) else {
            return;
        };
        let Some(stealth) = u.combat.stealth else {
            return;
        };
        if reason == StealthEnd::Expired && stealth.until > now {
            return;
        }
        u.combat.stealth = None;
        tracing::debug!(
            ?unit,
            magic_id = stealth.magic.0,
            reason = reason.as_str(),
            "stealth ended"
        );
        self.tell_stealth(unit);
        self.tell_panel(unit, SteahSkillInitTye::SteahRemove, stealth.magic);
    }

    /// Apply of [`Effect::Detect`]: a living unit detects stealthed units.
    pub(super) fn detect(&mut self, unit: UnitRef, detection: Detection) {
        if !self.alive(unit) {
            return;
        }
        let Some(u) = self.unit_mut(unit) else {
            return;
        };
        let replaced = u.combat.detection.replace(detection);
        if let Some(old) = replaced.filter(|old| old.magic != detection.magic) {
            self.tell_panel(unit, SteahSkillInitTye::SteahDisableRemove, old.magic);
        }
        self.tell_panel(unit, SteahSkillInitTye::SteahDisableInit, detection.magic);
    }

    /// Apply of [`Effect::EndDetection`]: only while it is still due (a detection of the same tick
    /// replaced it otherwise).
    pub(super) fn detection_expired(&mut self, unit: UnitRef) {
        let now = self.tick_at;
        if self
            .unit(unit)
            .and_then(|u| u.combat.detection)
            .is_some_and(|d| d.until <= now)
        {
            self.end_detection(unit);
        }
    }

    /// The detection of `unit` ends, if it holds one.
    pub(super) fn end_detection(&mut self, unit: UnitRef) {
        let ended = self.unit_mut(unit).and_then(|u| u.combat.detection.take());
        if let Some(detection) = ended {
            self.tell_panel(unit, SteahSkillInitTye::SteahDisableRemove, detection.magic);
        }
    }

    /// The player's s2c 0x09 with its stealth state now, to itself and every player that sees it.
    fn tell_stealth(&mut self, unit: UnitRef) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        let Some(delta) = self.players.get(id).map(|p| p.player.stealth_delta()) else {
            return;
        };
        self.queue_tcp(id, TcpMessage::ActorStateDelta(delta.clone()));
        for viewer in self.observers_of(unit) {
            self.queue_tcp(viewer, TcpMessage::ActorStateDelta(delta.clone()));
        }
    }

    /// The player's own s2c 0x10 about the type-9 skill `magic`.
    fn tell_panel(&mut self, unit: UnitRef, init_type: SteahSkillInitTye, magic: MagicId) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        if let Some(notice) = self
            .players
            .get(id)
            .map(|p| p.player.stealth_notice(init_type, magic))
        {
            self.queue_tcp(id, TcpMessage::StealthSkillNotice(notice));
        }
    }

    /// Ends the stealth of `unit` for `reason` when its state `breaks`.
    fn break_stealth(
        &mut self,
        unit: UnitRef,
        reason: StealthEnd,
        breaks: impl Fn(StealthState) -> bool,
    ) {
        let held = self
            .unit(unit)
            .and_then(|u| u.combat.stealth)
            .is_some_and(|s| breaks(s.state));
        if held {
            self.end_stealth(unit, reason);
        }
    }

    /// An accepted client move of `unit` to `to` (apply): a move that changes the position ends
    /// states 1 and 5 (`magst` §3.9).
    pub(super) fn stealth_on_move(&mut self, unit: UnitRef, to: Vec3) {
        let moved = self.unit(unit).is_some_and(|u| u.position != to);
        if moved {
            self.break_stealth(unit, StealthEnd::Moved, StealthState::breaks_on_move);
        }
    }

    /// A basic swing of `unit` (apply): an attack ends every stealth.
    pub(super) fn stealth_on_attack(&mut self, unit: UnitRef) {
        self.break_stealth(unit, StealthEnd::Attacked, |_| true);
    }

    /// A landed cast of `magic` by `unit` (apply, before its effects): a cast of type 1, 2, 3 or 7
    /// ends states 1 and 2, any cast ends 5.
    pub(super) fn stealth_on_cast(&mut self, unit: UnitRef, magic: MagicId) {
        let content = Arc::clone(&self.session.content);
        let Some(def) = content.magic.get(magic) else {
            return;
        };
        self.break_stealth(unit, StealthEnd::Cast, |state| state.breaks_on_cast(def));
    }

    /// Damage `unit` took from another unit (apply): every stealth ends (the client's `HpChange`
    /// drops its own).
    pub(super) fn stealth_on_damage(&mut self, unit: UnitRef) {
        self.break_stealth(unit, StealthEnd::Damaged, |_| true);
    }

    /// A death of `unit` (apply): its stealth and its detection end.
    pub(super) fn stealth_on_death(&mut self, unit: UnitRef) {
        self.end_stealth(unit, StealthEnd::Death);
        self.end_detection(unit);
    }
}
