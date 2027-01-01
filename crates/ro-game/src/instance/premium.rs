//! The premiums in the instance (plan Phase 4 Task 14, [`crate::premium`]): the end of an active
//! premium, the client's switch and a GM's orders, written in the apply phase (R-ARCH-2). Every
//! change of the active premium runs the stat recalc (the maximum weight, s2c 0x12 when it moved) and
//! tells the client with `Client_PremiumStateChange`.
//!
//! The state is written with the next save (K171); what a GM gives or takes is worth money, so its
//! snapshot is queued at once.

use std::sync::Arc;
use std::time::Duration;

use super::{Instance, LeaveReason};
use crate::effect::Effect;
use crate::gm::{GmRefusal, GmReply, PremiumOrder};
use crate::premium::{PremiumCall, SwitchCheck, check_switch};
use crate::unit::PlayerId;
use crate::violation::{Severity, ViolationKind};
use ro_content::MsKey;
use ro_protocol::enums::ESwitchPremiumResultCode as Code;

impl Instance {
    /// Compute: the players whose active premium has ended. Its effect is the tick's first, so
    /// everything apply computes in the tick that reaches the end meets the state after it. What
    /// compute itself reads still sees the premium: the cost of a gate asked for in that tick.
    pub(super) fn compute_premiums(&self, out: &mut Vec<Effect>) {
        let now_s = self.unix_s();
        for (id, placed) in &self.players {
            if placed
                .player
                .premiums
                .active()
                .is_some_and(|active| active.has_ended(now_s))
            {
                out.push(Effect::PremiumEnded { player: id });
            }
        }
    }

    /// Apply of [`Effect::PremiumEnded`]: the next premium of the player, or none
    /// ([`crate::premium::Premiums::refresh`]).
    pub(super) fn end_premium(&mut self, id: PlayerId) {
        let now_s = self.unix_s();
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        let ended = player.premiums.active();
        if !player.premiums.refresh(now_s) {
            return;
        }
        tracing::info!(
            character_id = player.character.0,
            ended = ended.map(|e| e.kind.0),
            active = player.premiums.active().map(|e| e.kind.0),
            "premium ended"
        );
        self.premium_changed(id);
    }

    /// Apply of [`Effect::SwitchPremium`]: the checks ([`check_switch`]), then the new active premium;
    /// every request is answered with `Client_SwitchPremiumResult`. A position outside the list is
    /// also a client violation (R-SEC-3).
    pub(super) fn switch_premium(&mut self, id: PlayerId, index: u8) {
        let (now, now_s) = (self.tick_at, self.unix_s());
        let cooldown = Duration::from_millis(u64::from(
            self.session
                .content
                .mechanics
                .ms(MsKey::PremiumSwitchCooldownMs),
        ));
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let outcome = check_switch(
            &player.premiums,
            index,
            SwitchCheck {
                now_s,
                now,
                last_switch_at: placed.last_premium_switch_at,
                cooldown,
                busy: player.is_dead()
                    || player.is_busy()
                    || placed.transfer_pending()
                    || placed.is_leaving(),
            },
        );
        let character = player.character;
        let code = match outcome {
            Ok(entry) => {
                if let Some(placed) = self.players.get_mut(id) {
                    placed.player.premiums.activate(entry);
                    placed.last_premium_switch_at = Some(now);
                    if let Some(conn) = placed.conn.as_mut() {
                        conn.leave.premium_switched(now);
                    }
                }
                tracing::info!(
                    character_id = character.0,
                    premium_type = entry.kind.0,
                    "premium switched"
                );
                Code::Success
            }
            Err(code) => {
                tracing::debug!(
                    character_id = character.0,
                    index,
                    ?code,
                    "premium switch refused"
                );
                code
            }
        };
        if code == Code::InvalidPremiumType {
            self.record_client_violation(
                id,
                ViolationKind::UnexpectedMessage,
                Severity::Low,
                "premium switch to a position outside the list",
            );
        }
        // The answer first: the client takes the kind and the list from it, but not the new end
        // (`0x145678AA0`), which the state change carries.
        if let Some(placed) = self.players.get(id) {
            let result = placed
                .player
                .premiums
                .switch_result(code, placed.player.server_zone);
            self.queue_premium_call(id, PremiumCall::SwitchResult(result));
        }
        if code == Code::Success {
            self.premium_changed(id);
        }
    }

    /// A GM's order on the premiums of player `id` ([`crate::gm::premium`]): whole or not at all.
    /// A GM's switch waits for no cooldown and no busy player.
    pub(super) fn gm_premium(&mut self, id: PlayerId, order: PremiumOrder) -> GmReply {
        let now_s = self.unix_s();
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get_mut(id) else {
            return GmReply::NotHere;
        };
        let mut premiums = placed.player.premiums.clone();
        premiums.refresh(now_s);
        if let Err(refusal) = order.carry_out(&mut premiums, now_s, &content.premiums) {
            return GmReply::Refused(refusal);
        }
        placed.player.premiums = premiums;
        self.premium_changed(id);
        self.save_progression(id);
        GmReply::Done
    }

    /// After the commit of a coupon (Phase 4 Task 34): `seconds` more of the premium `kind`, counted as
    /// the stored rows were (a new kind ends the running one: [`crate::premium::Premiums::use_coupon`]),
    /// then a save of the state as it is now.
    pub(super) fn premium_bought(
        &mut self,
        id: PlayerId,
        kind: ro_content::PremiumKind,
        seconds: i64,
        now_s: i64,
    ) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        let mut premiums = player.premiums.clone();
        premiums.refresh(now_s);
        if let Err(error) = premiums.use_coupon(kind, seconds, now_s, &content.premiums) {
            // Planned with the same values: a bug. The database holds the time and memory cannot, so
            // the player loads the stored premiums next (K145), and its final save writes none.
            tracing::error!(
                character_id = player.character.0,
                %error,
                "a committed coupon was not given in memory; the player is disconnected"
            );
            self.remove_player(id, LeaveReason::Kicked);
            return;
        }
        player.premiums = premiums;
        player.trust_premiums();
        tracing::info!(
            character_id = player.character.0,
            premium_type = kind.0,
            seconds,
            "premium coupon used"
        );
        self.premium_changed(id);
        self.save_progression(id);
    }

    /// Player `id`'s client gets its premiums again and shows them ([`PremiumCall::ShowAgain`]).
    pub(super) fn show_premiums(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let state = Box::new(
            placed
                .player
                .premiums
                .state_change(placed.player.server_zone),
        );
        self.queue_premium_call(id, PremiumCall::StateChange(state));
        self.queue_premium_call(id, PremiumCall::ShowAgain);
    }

    /// The premiums of player `id` changed: the recalc, 0x12 when the maximum weight moved, and
    /// `Client_PremiumStateChange`.
    pub(super) fn premium_changed(&mut self, id: PlayerId) {
        let stats = self.refresh_player_stats(id);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let weight_moved =
            stats.is_some_and(|s| s.previous_max_weight != placed.player.weight.maximum);
        let change = Box::new(
            placed
                .player
                .premiums
                .state_change(placed.player.server_zone),
        );
        if weight_moved {
            self.push_weight(id);
        }
        self.queue_premium_call(id, PremiumCall::StateChange(change));
    }

    /// Queues a premium RPC on player `id`'s UDP session (dropped without one: the login record
    /// carries the state).
    fn queue_premium_call(&mut self, id: PlayerId, call: PremiumCall) {
        let character = self.players.get(id).map(|p| p.player.character.0);
        match self.udp_session_mut(id) {
            Some(session) => session.queue_premium_call(call),
            None => tracing::debug!(
                character_id = character,
                rpc = call.name(),
                "premium rpc of a player without a udp session dropped"
            ),
        }
    }
}

impl From<Code> for GmRefusal {
    /// The refusal a GM reads for the switch code `code`.
    fn from(code: Code) -> Self {
        Self::PremiumSwitch(code)
    }
}
