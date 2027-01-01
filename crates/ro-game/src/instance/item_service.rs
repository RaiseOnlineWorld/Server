//! The item services in the instance (plan Phase 4 Task 11c, [`crate::item::service`]; apply phase): the
//! requests are planned read-only there; here they get their time limit, their roll, the password check
//! off the tick and their Exchange.
//!
//! **The password check** takes tens of milliseconds, so the tick only hands it to the desk
//! ([`crate::item::service::desk`]) with `try_send` and polls the answer at the start of a later apply
//! ([`Instance::settle_seal_checks`]). A player has one check at a time; until its answer the item is not
//! held, so the answer's Exchange is planned from what the player holds then. A player that leaves drops
//! the answer: nothing was changed, and a wrong password was counted all the same.

use std::sync::Arc;

use tokio::sync::oneshot;

use super::Instance;
use crate::effect::Effect;
use crate::gm::is_full_gm;
use crate::item::service::cross_exchange::CrossExchangeNotice;
use crate::item::service::protect::{ProtectRefusal, ProtectRequest, SealRequest, refusal_text};
use crate::item::service::{
    SealCheck, SealVerdict, ServiceRpc, combine, costume_rune, cross_exchange, recovery,
};
use crate::item::{ItemCall, TxnNotice};
use crate::random_stream::FRandomStream;
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_protocol::TcpMessage;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::ItemId;

/// A protection whose password the desk is checking, and where its answer comes.
#[derive(Debug)]
pub(super) struct AwaitedSeal {
    request: SealRequest,
    answer: oneshot::Receiver<SealVerdict>,
}

impl Instance {
    /// An item service request of the player `id` between ticks, as if its client sent it. Test support
    /// only (a player without a connection): production takes requests from the UDP session.
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub fn service_request(&mut self, id: PlayerId, rpc: ServiceRpc) {
        self.on_service_rpc(id, rpc);
    }

    /// Apply phase: one item service request of the player `id` (the inbound seam).
    pub(super) fn on_service_rpc(&mut self, id: PlayerId, rpc: ServiceRpc) {
        if let Some(detail) = rpc.slot_outside() {
            self.record_slot_outside(id, detail);
        }
        // Phase 8 Task 19: a punishment of the crafting exchange, the dismantling, fishing or gathering (kinds
        // 13, 22, 11, 10, or 24) stops the request before anything is planned; the player reads the client's
        // line of the punishment (no answer of the system follows, guessed).
        if let Some(action) = rpc.punished_action()
            && self.forbids_action(id, action)
        {
            self.tell_punished(id, action);
            return;
        }
        match rpc {
            ServiceRpc::Protect(request) => self.on_protect(id, &request),
            ServiceRpc::CrossExchange(params) => self.on_cross_exchange(id, &params),
            ServiceRpc::Combine(params) => self.on_combine(id, &params),
            ServiceRpc::CostumeRune(params) => self.on_costume_rune(id, &params),
            ServiceRpc::Recover(params) => self.on_recover(id, &params),
            ServiceRpc::AwakeWindow => self.on_awake_window(id),
            ServiceRpc::AwakeUpgrade => self.on_awake_upgrade(id),
            ServiceRpc::OpenSkill(params) => self.on_open_skill(id, &params),
            ServiceRpc::Character(request) => self.on_character_request(id, request),
            ServiceRpc::CraftingStart => self.on_crafting(id, true),
            ServiceRpc::CraftingCancel => self.on_crafting(id, false),
            ServiceRpc::CraftExchange(params) => {
                self.on_craft_exchange(id, params.crafting_exchange_info.as_ref());
            }
            ServiceRpc::CraftExperience(params) => self.on_craft_experience(id, &params),
            ServiceRpc::Dismantle(params) => self.on_dismantle(id, &params),
            ServiceRpc::FishSlot(params) => {
                self.on_fish_slot(id, params.posses_object.as_ref());
            }
            ServiceRpc::GatherObject(params) => {
                self.on_gather_object(id, params.posses_object.as_ref());
            }
        }
    }

    /// Records that a request of `id` named a slot outside its container.
    pub(super) fn record_slot_outside(&mut self, id: PlayerId, detail: &'static str) {
        if let Some(placed) = self.players.get(id) {
            let violation = Violation::slot_outside(placed.player.character, detail);
            self.record_violation(&violation);
        }
    }

    /// Notes that a service of `id` started ([`crate::item::service::INTERVAL`]).
    pub(super) fn service_started(&mut self, id: PlayerId) {
        let now = self.tick_at;
        if let Some(placed) = self.players.get_mut(id) {
            placed.last_item_service_at = Some(now);
        }
    }

    pub(super) fn service_line(&mut self, id: PlayerId, text: &str, done: bool) {
        if let Some(placed) = self.players.get(id) {
            let line = placed.player.service_line(text, done);
            self.queue_tcp(id, TcpMessage::WriteLogFromServer(line));
        }
    }

    /// `Server_ProtectItem`: the checks, then the password goes to the desk.
    fn on_protect(&mut self, id: PlayerId, request: &ProtectRequest) {
        let now = self.tick_at;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let checked = if placed.seal_check.is_some() {
            Err(ProtectRefusal::Busy)
        } else {
            request.check(placed, now)
        };
        let started = checked.and_then(|(seal, password, purpose)| {
            let desk = self
                .item_deps
                .seal_desk
                .as_ref()
                .ok_or(ProtectRefusal::Unavailable)?;
            let (reply, answer) = oneshot::channel();
            let check = SealCheck {
                account: placed.player.account,
                password,
                stored: placed.player.seal_password.clone(),
                purpose,
                reply,
            };
            desk.try_send(check).map_err(|error| {
                tracing::warn!(
                    character_id = placed.player.character.0,
                    %error,
                    "protection password check not queued"
                );
                ProtectRefusal::Unavailable
            })?;
            Ok(AwaitedSeal {
                request: seal,
                answer,
            })
        });
        match started {
            Ok(awaited) => {
                self.service_started(id);
                if let Some(placed) = self.players.get_mut(id) {
                    placed.seal_check = Some(awaited);
                }
            }
            Err(refusal) => self.refuse_protect(id, request.slot, request.item, refusal),
        }
    }

    /// Start of the apply phase: the answers of the desk that came in, without waiting.
    pub(super) fn settle_seal_checks(&mut self) {
        let mut answered = Vec::new();
        for (id, placed) in &mut self.players {
            let Some(awaited) = placed.seal_check.as_mut() else {
                continue;
            };
            let verdict = match awaited.answer.try_recv() {
                Ok(verdict) => verdict,
                Err(oneshot::error::TryRecvError::Empty) => continue,
                Err(oneshot::error::TryRecvError::Closed) => SealVerdict::Unavailable,
            };
            answered.push((id, awaited.request, verdict));
            placed.seal_check = None;
        }
        for (id, request, verdict) in answered {
            self.seal_checked(id, &request, verdict);
        }
    }

    /// The desk answered `request` of the player `id`.
    fn seal_checked(&mut self, id: PlayerId, request: &SealRequest, verdict: SealVerdict) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        match request.judged(placed, &content, verdict, self.tick_at) {
            Ok((txn, notice)) => {
                self.start_noticed_txn(id, txn, TxnNotice::Protected(notice));
            }
            Err(refusal) => self.refuse_protect(id, request.slot, request.item, refusal),
        }
    }

    /// Tells the window and the player why nothing was locked or unlocked.
    fn refuse_protect(&mut self, id: PlayerId, slot: i32, item: ItemId, refusal: ProtectRefusal) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        tracing::debug!(
            character_id = placed.player.character.0,
            item_id = item.0,
            ?refusal,
            "item protection refused"
        );
        let answer = placed.player.protection_refused(slot, item);
        self.queue_item_call(id, ItemCall::Protection(answer));
        self.service_line(id, &refusal_text(refusal), false);
    }

    /// `Server_CrossExchange`.
    fn on_cross_exchange(&mut self, id: PlayerId, params: &social::ServerCrossExchangeParams) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        match cross_exchange::plan(placed, params, &content, self.tick_at) {
            Ok((txn, swap)) => {
                self.service_started(id);
                let cap = self.item_deps.gold_carry_cap;
                self.start_noticed_txn(id, txn, TxnNotice::CrossExchanged { swap, cap });
            }
            Err(code) => {
                tracing::debug!(
                    character_id = placed.player.character.0,
                    ?code,
                    "cross exchange refused"
                );
                let answer = CrossExchangeNotice::of(params).answer(code);
                self.queue_item_call(id, ItemCall::CrossExchange(answer));
            }
        }
    }

    /// `ServerChangeItem_v2`: both outcomes are planned, then the roll picks one.
    fn on_combine(&mut self, id: PlayerId, params: &pawn::ServerChangeItemV2Params) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character_id = placed.player.character.0;
        match combine::plan(placed, params, &content, self.tick_at) {
            Ok(combination) => {
                self.service_started(id);
                let mut stream = FRandomStream::with_seed(self.rng.next_u32());
                let succeeded = combination.succeeds(&mut stream);
                tracing::debug!(
                    character_id,
                    recipe = combination.recipe,
                    rate = combination.rate,
                    "item combination started"
                );
                let txn = if succeeded {
                    combination.success
                } else {
                    combination.failure
                };
                self.start_noticed_txn(id, txn, TxnNotice::Combined { succeeded });
            }
            Err(refusal) => {
                tracing::debug!(character_id, ?refusal, "item combination refused");
                self.service_line(id, combine::refusal_text(refusal), false);
            }
        }
    }

    /// `ServerKostumRuneItem`: a refusal ends the window's request too ([`costume_rune`]).
    fn on_costume_rune(&mut self, id: PlayerId, params: &pc::ServerKostumRuneItemParams) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        match costume_rune::plan(placed, params, &content, self.tick_at) {
            Ok(planned) => {
                self.service_started(id);
                if planned.is_nft {
                    let now = self.tick_at;
                    if let Some(placed) = self.players.get_mut(id) {
                        placed.last_nft_feature_at = Some(now);
                    }
                }
                let cap = self.item_deps.gold_carry_cap;
                let notice = TxnNotice::CostumeRune {
                    cost: planned.cost,
                    cap,
                };
                self.start_noticed_txn(id, planned.txn, notice);
            }
            Err(refusal) => {
                tracing::debug!(
                    character_id = placed.player.character.0,
                    ?refusal,
                    "costume bonus refused"
                );
                self.queue_item_call(id, ItemCall::CostumeRuneEnd);
                self.service_line(id, costume_rune::refusal_text(refusal), false);
            }
        }
    }

    /// `Server_RecoverItem`: a full GM only ([`recovery`]).
    fn on_recover(&mut self, id: PlayerId, params: &pc::ServerRecoverItemParams) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character = placed.player.character;
        if !is_full_gm(placed.player.authority) {
            self.apply_effect(Effect::Violation(Violation {
                kind: ViolationKind::UnauthorizedGm,
                severity: Severity::Medium,
                context: ViolationContext {
                    character: Some(character),
                    opcode: None,
                    detail: "item recovery request of an account that is no full GM",
                },
            }));
            return;
        }
        match recovery::plan(placed, params, &content, self.tick_at) {
            Ok((txn, cost)) => {
                self.service_started(id);
                let cap = self.item_deps.gold_carry_cap;
                self.start_noticed_txn(id, txn, TxnNotice::Recovered { cost, cap });
            }
            Err(refusal) => {
                tracing::debug!(
                    character_id = character.0,
                    ?refusal,
                    "item recovery refused"
                );
                self.service_line(id, recovery::refusal_text(refusal), false);
            }
        }
    }
}
