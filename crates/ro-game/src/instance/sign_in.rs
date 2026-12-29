//! The daily sign-in in the instance (Phase 7 Task 27, [`crate::daily::sign_in`]; apply phase): the
//! client's two requests, the answer once the gift's commit arrived, and the list a fresh entry gets
//! when its client does not ask for it.

use std::sync::Arc;
use std::time::Instant;

use jiff::Timestamp;

use super::Instance;
use crate::daily::sign_in::{ClaimPace, SignInCall, SignInRefusal, SignInRpc, details, plan_claim};
use crate::effect::Effect;
use crate::item::{ItemCall, TxnNotice};
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use crate::zone::udp_join::UdpSession;
use ro_protocol::enums::ESequentialRetCodeFromNodeServer as Code;

impl Instance {
    /// Apply phase: one sign-in request of the player `id` (the inbound seam).
    pub(super) fn on_sign_in_rpc(&mut self, id: PlayerId, rpc: SignInRpc) {
        let now = self.tick_at;
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        match rpc {
            SignInRpc::Details => {
                if placed.sign_in_pace.may_show(now) {
                    self.send_sign_in_details(id);
                }
            }
            SignInRpc::Claim { reward } => match placed.sign_in_pace.claim(now) {
                ClaimPace::Judge => self.claim_sign_in(id, reward),
                ClaimPace::TellTooOften => self.refuse_sign_in(id, SignInRefusal::TooOften),
                ClaimPace::Drop => {}
            },
        }
    }

    /// The claim of the gift `reward`: planned and started as one Exchange, answered when its commit
    /// arrived ([`Self::sign_in_given`]).
    fn claim_sign_in(&mut self, id: PlayerId, reward: i32) {
        let content = Arc::clone(&self.session.content);
        let cap = self.item_deps.gold_carry_cap;
        let Some(now) = self.sign_in_time() else {
            self.refuse_sign_in(id, SignInRefusal::Failed);
            return;
        };
        let Some(placed) = self.players.get(id) else {
            return;
        };
        match plan_claim(placed, reward, &content, cap, now, self.tick_at) {
            Ok(txn) => {
                // A refusal at the start is told by the notice, like one of the commit.
                self.start_noticed_txn(id, txn, TxnNotice::SignIn);
            }
            Err(refusal) => {
                let character = placed.player.character;
                tracing::debug!(character_id = character.0, %refusal, "sign-in claim refused");
                if let SignInRefusal::WrongIndex(_) = refusal {
                    self.apply_effect(Effect::Violation(Violation {
                        kind: ViolationKind::UnexpectedMessage,
                        severity: Severity::Low,
                        context: ViolationContext {
                            character: Some(character),
                            opcode: None,
                            detail: "sign-in claim of a gift the window does not offer",
                        },
                    }));
                }
                self.refuse_sign_in(id, refusal);
            }
        }
    }

    /// Apply phase: the gift of player `id` is committed and in its bag ([`TxnNotice::SignIn`]): the
    /// result, then the list with the gift taken, because the result alone changes nothing in the window.
    pub(super) fn sign_in_given(&mut self, id: PlayerId) {
        self.queue_sign_in_call(id, SignInCall::result(Code::SeqTransactionAllSuccess));
        self.send_sign_in_details(id);
    }

    /// Apply phase: the player `id` is told that it gets no gift; nothing changed.
    pub(super) fn refuse_sign_in(&mut self, id: PlayerId, refusal: SignInRefusal) {
        self.queue_sign_in_call(id, SignInCall::result(refusal.code()));
    }

    /// End of the apply phase: the list for every fresh entry whose client did not ask for it.
    pub(super) fn show_sign_ins(&mut self, now: Instant) {
        let mut due = Vec::new();
        for (id, placed) in &mut self.players {
            let in_world = placed
                .conn
                .as_ref()
                .and_then(|conn| conn.udp.as_deref())
                .is_some_and(UdpSession::reaches_social_component);
            if placed.sign_in_pace.is_due(now, in_world) {
                due.push(id);
            }
        }
        for id in due {
            self.send_sign_in_details(id);
        }
    }

    /// Queues the list of the event that runs, as the player `id` stands in it; nothing without an event:
    /// the client then opens no window (RE 7-30).
    fn send_sign_in_details(&mut self, id: PlayerId) {
        let Some(now) = self.sign_in_time() else {
            return;
        };
        let list = self
            .content()
            .sign_ins
            .running(now.as_second())
            .zip(self.players.get(id))
            .map(|(event, placed)| {
                let player = &placed.player;
                details(event, player.sign_ins.of(event.id), now, player.server_zone)
            });
        if let Some(list) = list {
            self.queue_sign_in_call(id, SignInCall::Details(list));
        }
    }

    fn sign_in_time(&self) -> Option<Timestamp> {
        Timestamp::from_millisecond(self.clock.unix_millis()).ok()
    }

    fn queue_sign_in_call(&mut self, id: PlayerId, call: SignInCall) {
        self.queue_item_call(id, ItemCall::SignIn(Box::new(call)));
    }
}
