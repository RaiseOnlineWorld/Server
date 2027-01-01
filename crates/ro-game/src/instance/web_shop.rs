//! Apply phase of a web shop order sent into the game (Phase 4 Task 28, K204 (4),
//! [`crate::cash_shop`]): `ServerSendWebShop(ID, HASH, SECRET)` of a player is checked against the
//! player's account and session ([`crate::cash_shop::token`]), planned and started as one Exchange
//! that also marks the order delivered; the client gets the pieces and the page its answer
//! ([`crate::cash_shop::ShopSend`], as recorded). Every refusal is a chat line (our own text, `guessed`),
//! a `debug` line without the token and, where the official page has a code for it, an answer to the page; the order stays in the orders box. An empty send (`ID` 0 or
//! absent, `HASH` and `SECRET` empty) is dropped quietly: the client's bridge turns any page event
//! with a JSON object into the call (B9), so it is no attack (review I-2, `guessed`).
//!
//! The module also carries out a purchase paid with the character's Action Points or gold
//! ([`InstanceInput::ShopPurchase`], K203): planned, started as one Exchange without items, and
//! answered once its commit arrived.

use std::sync::Arc;

use ro_protocol::enums::CashShopCurrency;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::{CharacterId, Gold};
use tokio::sync::oneshot;

use super::{InputIndex, Instance, InstanceInput, LeaveReason};
use crate::cash_shop::{
    OrderContents, PurchaseRefusal, SendResult, ShopPurchaseReply, ShopSend, ShopWrite,
    WaitingOrder, give_premiums, plan_purchase, plan_sold,
};
use crate::item::{ItemCall, ItemTxn, ItemTxnFailure, TxnId, TxnNotice};
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};

/// A web shop purchase that waits for its commit (Action Points or gold, Phase 4 Task 28).
#[derive(Debug)]
pub(super) struct WaitingPurchase {
    character: CharacterId,
    txn: TxnId,
    reply: oneshot::Sender<ShopPurchaseReply>,
}

/// The chat line of a send that was refused (our own text, `guessed`).
pub fn refusal_text(refusal: PurchaseRefusal) -> &'static str {
    match refusal {
        PurchaseRefusal::NoRoom | PurchaseRefusal::Overweight => {
            "Web shop: your inventory has no room for this order. It waits in your orders box."
        }
        PurchaseRefusal::Busy => "Web shop: the order cannot be sent now. Try again in a moment.",
        PurchaseRefusal::AnimalOwned => {
            "Web shop: this character has this mount or pet already. Send it with another character."
        }
        PurchaseRefusal::Nation
        | PurchaseRefusal::Class
        | PurchaseRefusal::Gender
        | PurchaseRefusal::Level => {
            "Web shop: this character cannot use the product. Send it with another character."
        }
        _ => "Web shop: the order could not be sent.",
    }
}

/// Whether a send carries nothing: no order, no product, no token.
fn is_empty_send(request: &pc::ServerSendWebShopParams) -> bool {
    let blank = |text: &Option<ro_protocol::FString>| {
        text.as_ref()
            .is_none_or(|t| t.to_text().is_ok_and(|t| t.is_empty()))
    };
    request.id.is_none_or(|id| id <= 0) && blank(&request.web_shop) && blank(&request.crc_web_shop)
}

/// A send whose shape fits; its token is checked by the caller.
struct SendFields {
    order: WaitingOrder,
    /// What the order gives; `None`: it has no stored lines.
    sold: Option<OrderContents>,
    /// The text the token covers: `HASH` as the page writes it, whatever spelling of its numbers came.
    hash: String,
    secret: String,
}

/// The fields of a web shop delivery. An absent parameter is the engine's default (0, an empty text), and each
/// default is invalid here: there is no order 0, an empty order text names no product and an empty token
/// proves nothing. So an absent parameter refuses the delivery.
fn parse(request: &pc::ServerSendWebShopParams) -> Option<SendFields> {
    let order = i64::from(request.id.filter(|id| *id > 0)?);
    let text = request.web_shop.as_ref()?.to_text().ok()?;
    let (product, reward, sold) = OrderContents::read(&text)?;
    let hash = sold.as_ref().map_or_else(
        || crate::cash_shop::plain_hash(product, reward),
        |sold| sold.hash(product, reward),
    );
    let secret = request.crc_web_shop.as_ref()?.to_text().ok()?;
    Some(SendFields {
        order: WaitingOrder {
            order,
            product,
            reward,
        },
        sold,
        hash,
        secret,
    })
}

impl WaitingPurchase {
    /// Answers the purchase with what its transaction came to, after the settle applied it.
    pub(super) fn answer(self, result: Result<(), ItemTxnFailure>) {
        let reply = match result {
            Ok(()) => ShopPurchaseReply::Committed,
            Err(failure) if failure.is_outcome_unknown() => ShopPurchaseReply::Unknown,
            // Memory's stock is the one loaded: only the database sees the last piece go (P9-324).
            Err(ItemTxnFailure::SoldOut) => ShopPurchaseReply::Refused(PurchaseRefusal::SoldOut),
            Err(_) => ShopPurchaseReply::Refused(PurchaseRefusal::NotCommitted),
        };
        let _ = self.reply.send(reply);
    }
}

impl Instance {
    /// A web shop send of the player `id` between ticks, as if its client sent it. Test support only (a
    /// player without a connection): production takes requests from the UDP session.
    #[doc(hidden)]
    pub fn web_shop_request(&mut self, id: PlayerId, request: &pc::ServerSendWebShopParams) {
        self.on_web_shop_send(id, request);
    }

    /// `ServerSendWebShop` of player `id`.
    pub(super) fn on_web_shop_send(&mut self, id: PlayerId, request: &pc::ServerSendWebShopParams) {
        if is_empty_send(request) {
            return;
        }
        let Ok(now) = jiff::Timestamp::from_millisecond(self.clock.unix_millis()) else {
            return;
        };
        let content = Arc::clone(&self.session.content);
        let cap = self.item_deps.gold_carry_cap;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let checked = match (&self.item_deps.shop_key, parse(request)) {
            (Some(key), Some(send))
                if key.verify_of(
                    &send.secret,
                    send.order.order,
                    &send.hash,
                    player.account,
                    player.session.session_key.as_str(),
                ) =>
            {
                // An order from before its lines were stored gives what the product gives now, the
                // order of a free piece that piece alone.
                let sold = send.sold.or_else(|| {
                    content
                        .cash_shop
                        .get(send.order.product)
                        .and_then(|product| OrderContents::of_order(product, send.order.reward))
                });
                sold.map(|sold| (send.order, sold))
                    .ok_or(PurchaseRefusal::UnknownProduct)
            }
            _ => Err(PurchaseRefusal::BadOrder),
        };
        let character = player.character;
        if checked == Err(PurchaseRefusal::BadOrder) {
            // A page of ours never sends this: a token of another session or a forged one.
            self.apply_effect(crate::effect::Effect::Violation(Violation {
                kind: ViolationKind::UnexpectedMessage,
                severity: Severity::Medium,
                context: ViolationContext {
                    character: Some(character),
                    opcode: None,
                    detail: "web shop send with a token that fits no order of the session",
                },
            }));
        }
        // A mount or pet needs an identity of its own in the P list: a serial drawn here (K58).
        let gives_animal = checked.as_ref().is_ok_and(|(_, sold)| {
            sold.items.iter().any(|given| {
                content
                    .items
                    .get(given.item)
                    .is_some_and(|def| crate::animal::summon_of(def, &content.magic).is_some())
            })
        });
        let serial = if gives_animal {
            self.item_deps.serials.as_mut().map(|source| source.draw())
        } else {
            None
        };
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let planned = checked
            .and_then(|(order, sold)| plan_sold(player, order, &sold, &content, cap, now, serial));
        match planned {
            Ok(txn) => {
                let send = ShopSend::of(request);
                let started = self.start_noticed_txn(id, txn, TxnNotice::ShopDelivered(send));
                tracing::debug!(
                    character_id = character.0,
                    started,
                    "web shop order send started"
                );
            }
            Err(refusal) => {
                tracing::debug!(character_id = character.0, %refusal, "web shop order send refused");
                self.shop_line(id, refusal_text(refusal));
                if let Some(result) = SendResult::of_refusal(refusal) {
                    let answer = ShopSend::of(request).answer(result);
                    self.queue_item_call(id, ItemCall::WebShopAnswer(answer));
                }
            }
        }
    }

    /// Apply phase: the web shop transaction `txn` of player `id` committed and its items are
    /// applied. A delivery: memory follows the premiums and the P list entry the database wrote with
    /// it (its pieces and the page's answer were told by [`TxnNotice::ShopDelivered`]). A purchase: the Action Points it paid leave memory, and the client
    /// gets its new number.
    pub(super) fn shop_txn_applied(&mut self, id: PlayerId, txn: &ItemTxn) {
        match txn.shop_order() {
            Some(ShopWrite::Deliver(delivery)) => {
                let followed =
                    self.mirror_premiums(id, &delivery.given, delivery.premiums.is_some());
                if let Some(entry) = txn.animal() {
                    self.animal_added(id, &entry);
                }
                if !followed {
                    // The database holds the premiums and memory cannot: the player loads the stored
                    // ones next (K145), and its final save writes none.
                    self.remove_player(id, LeaveReason::Kicked);
                }
            }
            Some(ShopWrite::Purchase(purchase)) => {
                if let (Some(delta), Some(placed)) =
                    (purchase.action_point_delta(), self.players.get_mut(id))
                {
                    let points = i64::from(placed.player.action_points).saturating_add(delta);
                    let points = i32::try_from(points.max(0)).unwrap_or(0);
                    placed.player.action_points = points;
                    self.queue_item_call(
                        id,
                        ItemCall::ActionPoints(pawn::SendClientActionPointsChangeParams {
                            newi_action_points: Some(points),
                        }),
                    );
                }
            }
            None => {}
        }
    }

    /// The premiums `given` in memory as the database wrote them; `false` when memory cannot follow:
    /// they do not fit, or the delivery `wrote` premiums and names none.
    fn mirror_premiums(
        &mut self,
        id: PlayerId,
        given: &[ro_content::CashShopPremium],
        wrote: bool,
    ) -> bool {
        let content = Arc::clone(&self.session.content);
        let now_s = self.unix_s();
        let gave = match self.players.get_mut(id) {
            Some(placed) if !given.is_empty() => {
                let mut premiums = placed.player.premiums.clone();
                premiums.refresh(now_s);
                match give_premiums(&mut premiums, given, &content, now_s) {
                    Ok(()) => {
                        placed.player.premiums = premiums;
                        placed.player.trust_premiums();
                        true
                    }
                    Err(refusal) => {
                        tracing::error!(
                            character_id = placed.player.character.0,
                            %refusal,
                            "web shop premiums not mirrored in memory; the player is disconnected and \
                             loads the stored ones next"
                        );
                        false
                    }
                }
            }
            _ => false,
        };
        if gave {
            self.premium_changed(id);
        }
        gave || !wrote
    }

    /// Apply of [`InstanceInput::ShopPurchase`]: plan and start the purchase; it is answered when its
    /// commit arrives ([`WaitingPurchase::answer`]), a refusal at once.
    pub(super) fn shop_purchase(&mut self, input: InputIndex) {
        let Some(slot) = self.inputs.get_mut(input.get()) else {
            return;
        };
        if !matches!(slot, Some(InstanceInput::ShopPurchase(_))) {
            return;
        }
        let Some(InstanceInput::ShopPurchase(order)) = slot.take() else {
            return;
        };
        let order = *order;
        let Some(id) = self.player_id(order.character) else {
            let _ = order.reply.send(ShopPurchaseReply::NotHere);
            return;
        };
        let content = Arc::clone(&self.session.content);
        let cap = self.item_deps.gold_carry_cap;
        let Some(placed) = self.players.get(id) else {
            let _ = order.reply.send(ShopPurchaseReply::NotHere);
            return;
        };
        let txn = match plan_purchase(&placed.player, order.product, &content) {
            Ok(txn) => txn,
            Err(refusal) => {
                tracing::debug!(character_id = order.character.0, %refusal, "web shop purchase refused");
                let _ = order.reply.send(ShopPurchaseReply::Refused(refusal));
                return;
            }
        };
        let notice = match txn.shop_order() {
            Some(ShopWrite::Purchase(p)) if p.currency == CashShopCurrency::Coin => {
                TxnNotice::Bought {
                    cost: Gold(p.price),
                    cap,
                    kingdom_tax: None,
                }
            }
            _ => TxnNotice::Changed,
        };
        // `begin_noticed_txn` stamps the next id.
        let txn_id = TxnId(self.next_txn_id.saturating_add(1));
        if self.start_noticed_txn(id, txn, notice) {
            self.shop_purchases.push(WaitingPurchase {
                character: order.character,
                txn: txn_id,
                reply: order.reply,
            });
        } else {
            let _ = order
                .reply
                .send(ShopPurchaseReply::Refused(PurchaseRefusal::NotCommitted));
        }
    }

    /// Apply phase: the purchase that waits for the transaction `txn` of `character`, taken out before
    /// the settle: an unknown outcome disconnects the player, which ends what still waits.
    pub(super) fn take_shop_purchase(
        &mut self,
        character: CharacterId,
        txn: TxnId,
    ) -> Option<WaitingPurchase> {
        let index = self
            .shop_purchases
            .iter()
            .position(|w| w.character == character && w.txn == txn)?;
        Some(self.shop_purchases.swap_remove(index))
    }

    /// The purchases of a player who left are dropped: a dropped reply tells the shop that the outcome
    /// is not known.
    pub(super) fn drop_shop_purchases(&mut self, character: CharacterId) {
        self.shop_purchases.retain(|w| w.character != character);
    }

    /// The chat line of a refused send.
    fn shop_line(&mut self, id: PlayerId, text: &str) {
        if let Some(placed) = self.players.get(id) {
            let line = placed.player.service_line(text, false);
            self.queue_tcp(id, ro_protocol::TcpMessage::WriteLogFromServer(line));
        }
    }
}
