//! The tickets of the lucky draw in the instance (Phase 7 Task 30a,
//! [`crate::world::event::lucky_draw`]): a player asks, the event service holds a seat, and the player's
//! instance takes the price in one item transaction with the ticket. What became of it goes back to the service.

use std::sync::Arc;
use std::time::Duration;

use ro_content::Content;
use ro_content::lucky_draw::EntryChoice;
use ro_db::{LuckyTicket, RewardWrite};
use ro_protocol::enums::{EExternalBonusTypes, ItemFlag, LuckyDrawResultType};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::{CharacterId, Gold, ItemId};

use super::super::{Instance, InstancePlayer};
use crate::event::message::{EventReport, LuckyInput, LuckyPayment};
use crate::event::notice::EventCall;
use crate::item::{
    Container, Counterpart, EconomyReason, Exchange, Give, ItemInstance, ItemTxn, TxnAction, TxnId,
    TxnLimits, TxnNotice, TxnRequest, plan,
};
use crate::moderation::punishment::Forbidden;
use crate::player::Player;
use crate::unit::PlayerId;
use crate::world::event::lucky_draw::details::LuckyDetails;

/// The shortest time between two requests of one player (`guessed`).
pub(super) const REQUEST_INTERVAL: Duration = Duration::from_millis(500);

/// A payment whose transaction waits for its commit.
#[derive(Debug)]
pub(super) struct Paying {
    character: CharacterId,
    payment: LuckyPayment,
}

/// The line the player reads (our own texts, `guessed`): what the client shows for a code is not known.
const fn text_of(code: LuckyDrawResultType) -> &'static str {
    use LuckyDrawResultType as Code;
    match code {
        Code::Success => "You have a ticket for the lucky draw.",
        Code::EventNotActive | Code::EventEnded => "No lucky draw sells tickets now.",
        Code::InvalidRegisterCooldown => "Wait a moment before the next ticket.",
        Code::AlreadyMaximumTicketBuyed => "You have as many tickets as one player may have.",
        Code::EventRegisterLimitIsFull => "The lucky draw is full.",
        Code::NotEnoughCoins => "You do not have enough coins for a ticket.",
        Code::InvalidItem | Code::InvalidItemAmount => "You do not have the items a ticket costs.",
        Code::InvalidCharacterStatus => "You cannot buy a ticket now.",
        _ => "The ticket was not sold. Nothing was taken.",
    }
}

/// Whether the answer to a ticket request is the acknowledgement of a participation: the codes
/// `OnLuckyDrawInterplayResult` branches on (RE 110952233, matrix-86 row 66) go as `Client_LuckyDrawInterplayResult`,
/// every other answer (cooldown, most tickets, full, not active, coins) as `Client_LuckyDrawResult`, which has its own
/// handler. The split by the handler's cases is ours (`guessed`).
const fn is_interplay(code: LuckyDrawResultType) -> bool {
    use LuckyDrawResultType as Code;
    matches!(
        code,
        Code::Unknown
            | Code::InvalidItem
            | Code::InvalidItemAmount
            | Code::InvalidCharacterStatus
            | Code::Success
            | Code::PlayerWalletNotRegistered
            | Code::LuckyProcessError
            | Code::RegistrationError
    )
}

/// Whether the pieces may pay: a called-off draw gives new, plain ones back, so bound, timed, rented and test
/// shop pieces would come back as something better.
fn is_plain(held: &ItemInstance, item: ItemId) -> bool {
    held.item == item
        && held.flag == ItemFlag::ItemFlagNone
        && held.expires_at.is_none()
        && held.remaining_rental_time == 0
        && !held.is_test_shop_item
}

/// The slots that give `pieces` of `item`; `None` = the player has too few plain ones.
fn slots_of(player: &Player, item: ItemId, pieces: i64) -> Option<Vec<Give>> {
    let mut left = u32::try_from(pieces).ok()?;
    let mut give = Vec::new();
    for entry in player.inventory.entries(Container::Inventory) {
        if left == 0 {
            break;
        }
        if !is_plain(entry.item, item) || player.inventory.is_locked(entry.at) {
            continue;
        }
        let count = entry.item.amount.min(left);
        left = left.saturating_sub(count);
        give.push(Give {
            at: entry.at,
            count,
        });
    }
    (left == 0).then_some(give)
}

/// The price of `payment` and its tickets as one transaction, or the client's code of what is missing.
fn plan_tickets(
    player: &Player,
    payment: &LuckyPayment,
    content: &Content,
    gold_carry_cap: Gold,
) -> Result<ItemTxn, LuckyDrawResultType> {
    let hold = &payment.hold;
    // Exactly the entry option the join named (K410 (5), RE E8), checked by the service against the draw; the ticket
    // keeps what was really taken, so a refund gives back exactly that.
    let paid = hold
        .price
        .option(payment.option)
        .ok_or(LuckyDrawResultType::InvalidItem)?;
    if player.gold.0 < paid.gold {
        return Err(LuckyDrawResultType::NotEnoughCoins);
    }
    let mut give = Vec::new();
    for (item, pieces) in &paid.items {
        give.extend(
            slots_of(player, *item, *pieces).ok_or(LuckyDrawResultType::InvalidItemAmount)?,
        );
    }
    let request = TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action: TxnAction::Exchange(Exchange {
            receive: Vec::new(),
            give,
            gold_delta: paid.gold.saturating_neg(),
            reason: EconomyReason::LuckyTicket,
            counterpart: Counterpart::None,
        }),
    };
    let refused = |_| LuckyDrawResultType::RegistrationError;
    let txn = plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, gold_carry_cap),
        request,
    )
    .map_err(|error| {
        tracing::info!(character_id = player.character.0, %error, "price of a lucky draw refused");
        LuckyDrawResultType::RegistrationError
    })?;
    let tickets = i16::try_from(hold.bought.get().saturating_add(hold.free)).map_err(refused)?;
    let limit = i16::try_from(payment.limit).map_err(refused)?;
    Ok(txn.with_reward(RewardWrite::LuckyTicket(LuckyTicket {
        run: payment.run,
        tickets,
        limit,
        gold: paid.gold,
        items: paid.items,
    })))
}

/// Whether the payment for the round still waits for its commit.
fn is_under_way(placed: &InstancePlayer, payment: &LuckyPayment) -> bool {
    placed.player.pending_txns().iter().any(|pending| {
        matches!(pending.txn.reward(), Some(RewardWrite::LuckyTicket(ticket)) if ticket.run == payment.run)
    })
}

impl Instance {
    /// Apply phase: a player asks for a ticket, naming the entry option it pays with (the clan socket's join, RE E8)
    /// or none (the zone's `Server_RegisterLuckyDrawEvent`).
    pub(super) fn lucky_request(&mut self, id: PlayerId, choice: Option<EntryChoice>) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let by = placed.character();
        // Every request costs the event service a look at the player, so each player has a pace.
        let now = self.tick_at;
        let asked = &mut self.events.lucky_asked;
        asked.retain(|_, at| now.saturating_duration_since(*at) < REQUEST_INTERVAL);
        if asked.contains_key(&by) {
            self.tell_lucky(by, Some(LuckyDrawResultType::InvalidRegisterCooldown), None);
            return;
        }
        asked.insert(by, now);
        if self.is_refused(id, Forbidden::EventGift) {
            return;
        }
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let has_free_ticket = placed
            .player
            .king_title_used
            .as_ref()
            .is_some_and(|title| title.grants(EExternalBonusTypes::LuckyTicketBonus));
        match &self.events.service {
            Some(service) => service.send(EventReport::LuckyJoin {
                by,
                has_free_ticket,
                choice,
            }),
            None => self.tell_lucky(by, Some(LuckyDrawResultType::EventNotActive), None),
        }
    }

    /// Apply phase: a player's window asks for the details of the running round. Each request costs the event
    /// service a look, so it has the pace of the tickets, counted apart; one within it is not answered (`guessed`).
    pub(super) fn lucky_details_request(&mut self, id: PlayerId, is_refresh: bool) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let by = placed.character();
        let now = self.tick_at;
        let asked = &mut self.events.lucky_details_asked;
        asked.retain(|_, at| now.saturating_duration_since(*at) < REQUEST_INTERVAL);
        if asked.contains_key(&by) {
            return;
        }
        asked.insert(by, now);
        match &self.events.service {
            Some(service) => service.send(EventReport::LuckyDetails { by, is_refresh }),
            None => self.tell_lucky_details(by, None, is_refresh),
        }
    }

    fn tell_lucky_details(
        &mut self,
        character: CharacterId,
        details: Option<&LuckyDetails>,
        is_refresh: bool,
    ) {
        let params = LuckyDetails::write(details, is_refresh);
        self.tell(character, EventCall::LuckyDetails(Box::new(params)));
    }

    /// Apply phase: a player asks for a ticket over the clan socket.
    fn lucky_asked(&mut self, character: CharacterId, choice: Option<EntryChoice>) {
        if let Some(id) = self.player_id(character) {
            self.lucky_request(id, choice);
        }
    }

    /// Apply phase: the event service speaks.
    pub(super) fn lucky_input(&mut self, input: LuckyInput) {
        match input {
            LuckyInput::Ask { character, choice } => self.lucky_asked(character, choice),
            LuckyInput::Pay(payment) => self.pay_lucky(*payment),
            LuckyInput::Result {
                character,
                code,
                tickets,
            } => self.tell_lucky(character, code, tickets),
            LuckyInput::Rolled(character) => self.tell(character, rolled()),
            LuckyInput::Details {
                character,
                details,
                is_refresh,
            } => self.tell_lucky_details(character, details.as_deref(), is_refresh),
        }
    }

    fn tell_lucky(
        &mut self,
        character: CharacterId,
        code: Option<LuckyDrawResultType>,
        tickets: Option<u32>,
    ) {
        if let Some(code) = code {
            let call = if is_interplay(code) {
                EventCall::LuckyInterplay(social::ClientLuckyDrawInterplayResultParams {
                    interplay_result: Some(code),
                })
            } else {
                EventCall::Lucky(social::ClientLuckyDrawResultParams {
                    result_type: Some(code),
                })
            };
            self.tell(character, call);
        }
        if let (Some(code), Some(id)) = (code, self.player_id(character)) {
            self.service_line(id, text_of(code), code == LuckyDrawResultType::Success);
        }
        if let Some(tickets) = tickets {
            let count = social::ClientUpdateClientTicketCountParams {
                new_ticket_count: Some(i32::try_from(tickets).unwrap_or(i32::MAX)),
            };
            self.tell(character, EventCall::Tickets(count));
        }
    }

    fn pay_lucky(&mut self, payment: LuckyPayment) {
        let content = Arc::clone(&self.session.content);
        let cap = self.item_deps.gold_carry_cap;
        let character = payment.hold.character;
        let planned = self
            .player_id(character)
            .and_then(|id| self.players.get(id).map(|placed| (id, placed)))
            .ok_or(LuckyDrawResultType::InvalidCharacterStatus)
            .and_then(|(id, placed)| {
                let is_ready = !placed.player.is_dead()
                    && !placed.player.is_busy()
                    && !placed.is_leaving()
                    && placed.transfer.is_none();
                if !is_ready {
                    return Err(LuckyDrawResultType::InvalidCharacterStatus);
                }
                plan_tickets(&placed.player, &payment, &content, cap).map(|txn| (id, txn))
            });
        let refused = match planned {
            Ok((id, txn)) => (!self.start_noticed_txn(id, txn, TxnNotice::Changed))
                .then_some(LuckyDrawResultType::RegistrationError),
            Err(code) => Some(code),
        };
        match refused {
            None => self.events.lucky.push(Paying { character, payment }),
            Some(code) => self.report_lucky(character, &payment, Some(code)),
        }
    }

    fn report_lucky(
        &self,
        character: CharacterId,
        payment: &LuckyPayment,
        refused: Option<LuckyDrawResultType>,
    ) {
        if let Some(service) = &self.events.service {
            service.send(EventReport::LuckyPaid {
                run: payment.run,
                hold: payment.hold.id,
                character,
                refused,
            });
        }
    }

    /// Apply phase, at the end of a tick: what became of the payments. For a player that is gone nothing is
    /// said: the service asks the database once the seat is overdue.
    pub(super) fn settle_lucky_payments(&mut self) {
        if self.events.lucky.is_empty() {
            return;
        }
        for paying in std::mem::take(&mut self.events.lucky) {
            let Some(id) = self.player_id(paying.character) else {
                continue;
            };
            let Some(placed) = self.players.get_mut(id) else {
                continue;
            };
            if is_under_way(placed, &paying.payment) {
                self.events.lucky.push(paying);
                continue;
            }
            let is_paid = placed.player.rewards.take_ticket(paying.payment.run);
            let refused = (!is_paid).then_some(LuckyDrawResultType::RegistrationError);
            self.report_lucky(paying.character, &paying.payment, refused);
        }
    }
}

/// `Client_LuckyDrawRollingResult` of a drawn round (K403 (1), matrix-86 #67). The client stores the struct and reads
/// none of it (RE: no read of `rollingResult` in the ubergraph), so: `Status` is `LuckyDrawResultType::Success`
/// (`guessed`; the RE finds no code set), the winner list is empty, because other players' identities do not leave
/// the server (Phase 7 Task 30a), and the reward list is empty (`guessed`).
fn rolled() -> EventCall {
    EventCall::LuckyRolled(Box::new(social::ClientLuckyDrawRollingResultParams {
        rolling_result: Some(ro_protocol::structs::LuckyDrawRollResult {
            status: i32::from(u8::from(LuckyDrawResultType::Success)),
            winner_list: Vec::new(),
            reward_list: Vec::new(),
        }),
    }))
}
