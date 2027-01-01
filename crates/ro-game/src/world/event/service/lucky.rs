//! The lucky draw in the event service (Phase 7 Task 30a; the round itself: [`super::super::lucky_draw`]).
//!
//! **A round is an occurrence of the event.** Its draw, with price, prizes, limits and length, is found by the
//! number of the schedule; an operator opens the one without a schedule. A schedule without a draw is not given to
//! the director at all ([`schedules`]).
//!
//! **A ticket** is asked for in an instance, gets a seat here, is paid in the instance and confirmed here with the
//! number the database holds. Whoever is told that it has a ticket has a row.
//!
//! **The end**: the sale is closed in the database, then the tickets are read, then the result is written with all
//! that is paid, into the players' My Orders boxes (K409 (9)): the market is told to read them again. When one of
//! these fails for good, the row of the occurrence stays open and the next boot goes on from there: a draw whose time
//! is over, a refund when the sale had been stopped early.

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::sync::Arc;

use jiff::Timestamp;
use rand::RngExt;
use ro_content::event::definition::EventModuleKind;
use ro_content::event::schedule::EventSchedule;
use ro_content::lucky_draw::{EntryChoice, LuckyDraw, LuckyDrawId, TicketPrice};
use ro_content::{Content, ItemTable};
use ro_db::{
    BoxLine, EventRunId, FinishRound, LuckyResult, RewardContent, RewardLineRow, TicketRow,
};
use ro_protocol::enums::{ItemFlag, LuckyDrawResultType};
use ro_util::{CharacterId, EventId, ItemId, ItemSerial};

use super::super::director::{DirectorAction, EndCause, RunOrigin, RunTicket};
use super::super::keeper::retried;
use super::super::lucky_draw::details::LuckyDetails;
use super::super::lucky_draw::{
    CancelReason, HoldId, LUCKY_DRAW_METHOD, LuckyRound, Payout, RoundResult, StoredTicket, decide,
    payouts_by_player,
};
use super::EventService;
use super::instances::{event, send};
use crate::event::message::{EventInput, LuckyInput, LuckyPayment};
use crate::fair_draw::DrawSeed;
use crate::reward::delivery::new_item;
use crate::reward::lines::{Promise, numbered};
use crate::reward::tell_parked;

/// The rounds that sell tickets.
#[derive(Default)]
pub(super) struct Lucky {
    rounds: BTreeMap<RunTicket, (EventRunId, LuckyRound)>,
}

impl Lucky {
    pub(super) fn has(&self, ticket: RunTicket) -> bool {
        self.rounds.contains_key(&ticket)
    }

    pub(super) fn set_end(&mut self, ticket: RunTicket, ends_at: Timestamp) {
        if let Some((_, round)) = self.rounds.get_mut(&ticket) {
            round.set_end(ends_at);
        }
    }

    /// The details of the round that sells tickets, for a player's window (K363); `None` = none does.
    pub(super) fn details(&self, items: &ItemTable) -> Option<LuckyDetails> {
        let (run, round) = self.rounds.values().next()?;
        Some(LuckyDetails::of_round(*run, round, items))
    }

    fn round_of(&mut self, run: EventRunId) -> Option<&mut LuckyRound> {
        self.rounds
            .values_mut()
            .find(|(of, _)| *of == run)
            .map(|(_, round)| round)
    }
}

/// The schedules for the director: those of the lucky draw last as long as their draw, and one without a draw is
/// left out and named.
pub(super) fn schedules(content: &Content) -> Vec<EventSchedule> {
    let is_lucky = |event: EventId| {
        content
            .events
            .definition(event)
            .is_some_and(|definition| definition.module == EventModuleKind::LuckyDraw)
    };
    let mut schedules = Vec::new();
    for schedule in content.events.schedules() {
        let mut schedule = schedule.clone();
        if is_lucky(schedule.event) {
            let Some(draw) = content.lucky_draws.of_schedule(schedule.number) else {
                if schedule.is_enabled {
                    tracing::warn!(
                        event_id = schedule.event.0,
                        schedule = schedule.number,
                        "a schedule of the lucky draw has no draw: it opens no round"
                    );
                }
                continue;
            };
            schedule.duration_minutes = Some(u32::from(draw.duration_minutes));
        }
        schedules.push(schedule);
    }
    schedules
}

/// The entry option a request pays with: the one its join names, when the draw lists it for one ticket; without a
/// named one, the draw's only option. `None` = refused.
fn entry_option(price: &TicketPrice, choice: Option<EntryChoice>) -> Option<ItemId> {
    match choice {
        Some(choice) => price.lists(choice).then_some(choice.item),
        None => price.only_option(),
    }
}

/// The tickets of a row, as the draw counts them. The table holds no row without a ticket.
fn stored_ticket(row: TicketRow) -> Option<StoredTicket> {
    Some(StoredTicket {
        character: row.character,
        tickets: u32::try_from(row.tickets).ok().and_then(NonZeroU32::new)?,
        paid: TicketPrice {
            gold: row.gold,
            items: row.items,
        },
    })
}

/// The lines of a payout: the gold in one, the items one slot each, so that no amount is too large for a line.
fn lines_of(payout: &Payout, items: &ItemTable) -> Vec<RewardLineRow> {
    let mut promises = Vec::new();
    for (item, pieces) in &payout.items {
        promises.extend(slots_of(*item, *pieces, items));
    }
    let gold = (payout.gold > 0).then_some(RewardContent::Gold(payout.gold));
    let contents = gold.into_iter().chain(
        numbered(&promises, items)
            .into_iter()
            .map(|line| line.content),
    );
    (1_i16..)
        .zip(contents)
        .map(|(number, content)| RewardLineRow { number, content })
        .collect()
}

fn slots_of(item: ItemId, pieces: i64, items: &ItemTable) -> Vec<Promise> {
    let per_slot = items
        .get(item)
        .and_then(ro_content::ItemDef::stack_limit)
        .unwrap_or(1)
        .max(1);
    let mut left = u64::try_from(pieces).unwrap_or(0);
    let mut promises = Vec::new();
    while left > 0 {
        let amount = u32::try_from(left).unwrap_or(u32::MAX).min(per_slot);
        left = left.saturating_sub(u64::from(amount));
        promises.push(Promise {
            item,
            amount,
            duration: 0,
            remaining_rental_time: 0,
            expiration_time: 0,
            flag: ItemFlag::ItemFlagNone,
        });
    }
    promises
}

/// The entries of the My Orders box of `lines` (K409 (9)): gold as gold, an item made now under a serial of
/// `serial`, as a pending reward makes it at its delivery. A lucky draw pays gold and items only.
fn box_lines(
    lines: Vec<RewardLineRow>,
    serial: &mut impl FnMut() -> ItemSerial,
    at: Timestamp,
) -> Vec<BoxLine> {
    let mut boxed = Vec::with_capacity(lines.len());
    for line in lines {
        let made = match line.content {
            RewardContent::Gold(gold) => Some(BoxLine::Gold(gold)),
            RewardContent::Item(item) => new_item(&item, at)
                .and_then(|made| made.with_serial(serial()).to_row().ok())
                .map(|row| BoxLine::Item(Box::new(row))),
            RewardContent::Experience(_)
            | RewardContent::Loyalty(_)
            | RewardContent::ActionPoints(_) => None,
        };
        match made {
            Some(entry) => boxed.push(entry),
            None => tracing::error!(
                line = line.number,
                "a line of a lucky draw is no gold and no item it can make: not paid"
            ),
        }
    }
    boxed
}

/// What is written at the end of a round. `serial` draws the serials of the items that go into the boxes.
fn finish_of(
    run: EventRunId,
    result: RoundResult,
    items: &ItemTable,
    serial: &mut impl FnMut() -> ItemSerial,
    at: Timestamp,
) -> FinishRound {
    let (result, payouts) = match result {
        RoundResult::Drawn { seed, winners } => {
            // A player that won several prizes is paid once, with all of them.
            let payouts = payouts_by_player(&winners)
                .iter()
                .map(|(character, payout)| {
                    (*character, box_lines(lines_of(payout, items), serial, at))
                })
                .collect();
            let winners = winners
                .iter()
                .map(|winner| (winner.character, winner.group_number))
                .collect();
            let result = LuckyResult::Drawn {
                method: LUCKY_DRAW_METHOD,
                seed: *seed.bytes(),
                winners,
            };
            (result, payouts)
        }
        RoundResult::Cancelled { reason, refunds } => {
            let result = match reason {
                CancelReason::TooFewPlayers => LuckyResult::TooFewPlayers,
                CancelReason::Stopped => LuckyResult::Stopped,
            };
            let payouts = refunds
                .iter()
                .map(|(character, payout)| {
                    (*character, box_lines(lines_of(payout, items), serial, at))
                })
                .collect();
            (result, payouts)
        }
    };
    FinishRound {
        run,
        result,
        payouts,
        at,
    }
}

impl EventService {
    pub(super) fn is_lucky(&self, event: EventId) -> bool {
        self.deps
            .content
            .events
            .definition(event)
            .is_some_and(|definition| definition.module == EventModuleKind::LuckyDraw)
    }

    /// The draw a start opens.
    pub(super) fn draw_for(&self, origin: &RunOrigin) -> Option<LuckyDraw> {
        let draws = &self.deps.content.lucky_draws;
        match origin {
            RunOrigin::Schedule { number, .. } => draws.of_schedule(*number),
            RunOrigin::Operator { .. } | RunOrigin::Script => draws.for_operator(),
        }
        .cloned()
    }

    /// The round of an occurrence that has its row. Without the round the occurrence is cancelled.
    pub(super) async fn open_round(
        &mut self,
        run: EventRunId,
        ticket: RunTicket,
        draw: LuckyDraw,
        ends_at: Option<Timestamp>,
    ) {
        let Some(ends_at) = ends_at else {
            return;
        };
        let id = draw.id.0;
        let opened = retried("round of a lucky draw", || {
            self.deps.lucky.open_round(run, id)
        })
        .await;
        if opened.is_some() {
            let round = LuckyRound::open(Arc::new(draw), ends_at, &[]);
            self.lucky.rounds.insert(ticket, (run, round));
        }
    }

    /// The draw of a stored round; `None` = no round, or it is finished.
    async fn unfinished_round(
        &mut self,
        run: EventRunId,
    ) -> Result<Option<(LuckyDraw, bool, bool)>, ()> {
        let round = retried("round of a lucky draw", || self.deps.lucky.round(run))
            .await
            .ok_or(())?;
        let Some(round) = round.filter(|round| !round.is_finished) else {
            return Ok(None);
        };
        let draw = self.deps.content.lucky_draws.get(LuckyDrawId(round.draw));
        match draw {
            Some(draw) => Ok(Some((draw.clone(), round.is_closed, round.is_stopped))),
            None => {
                // The foreign key holds the row of the draw; it was added after the content was read.
                tracing::error!(
                    run_id = run.0,
                    "a round of an unknown lucky draw stays open"
                );
                Err(())
            }
        }
    }

    /// The boot: a round whose time is not over sells on, with the tickets it has.
    pub(super) async fn resume_round(
        &mut self,
        run: EventRunId,
        ticket: RunTicket,
    ) -> Vec<DirectorAction> {
        let ends_at = self.end_of(ticket);
        let (draw, is_closed) = match self.unfinished_round(run).await {
            Ok(Some((draw, is_closed, _))) => (draw, is_closed),
            // Never opened, or drawn and paid already.
            Ok(None) => return self.director.stop(ticket, EndCause::Cancelled),
            // No tickets are sold; the end of the occurrence looks at the round again.
            Err(()) => return Vec::new(),
        };
        let tickets = retried("tickets of a lucky draw", || self.deps.lucky.tickets(run)).await;
        let (Some(ends_at), Some(tickets)) = (ends_at, tickets) else {
            return Vec::new();
        };
        let stored: Vec<StoredTicket> = tickets.into_iter().filter_map(stored_ticket).collect();
        let round = LuckyRound::open(Arc::new(draw), ends_at, &stored);
        self.lucky.rounds.insert(ticket, (run, round));
        if is_closed {
            // An operator had stopped it, and the server ended before the tickets were paid back.
            return self.director.stop(ticket, EndCause::Stopped);
        }
        Vec::new()
    }

    /// When the occurrence ends, on the clock of the wall.
    pub(super) fn end_of(&self, ticket: RunTicket) -> Option<Timestamp> {
        let ends = self.live.get(&ticket)?.ends?;
        let left = ends.saturating_duration_since(self.deps.clock.now());
        self.wall().checked_add(left).ok()
    }

    /// The boot: a round that does not go on is drawn before its row closes, or paid back when it was stopped or
    /// `pays_back`. `false` = that failed. A run without a round needs nothing.
    pub(super) async fn settle_left_round(&mut self, run: EventRunId, pays_back: bool) -> bool {
        match self.unfinished_round(run).await {
            Ok(Some((draw, _, is_stopped))) => {
                self.settle_round(run, &draw, is_stopped || pays_back).await
            }
            Ok(None) => true,
            Err(()) => false,
        }
    }

    /// The occurrence ends: its round is drawn, or paid back when it was stopped. `false` = that failed, and the
    /// row of the occurrence has to stay open for the next boot.
    pub(super) async fn end_round(
        &mut self,
        ticket: RunTicket,
        run: EventRunId,
        cause: EndCause,
    ) -> bool {
        let is_stopped = cause != EndCause::Completed;
        if let Some((_, mut round)) = self.lucky.rounds.remove(&ticket) {
            round.close(self.wall(), true);
            return self.settle_round(run, round.draw(), is_stopped).await;
        }
        // The boot could not read it.
        match self.unfinished_round(run).await {
            Ok(Some((draw, _, was_stopped))) => {
                self.settle_round(run, &draw, is_stopped || was_stopped)
                    .await
            }
            Ok(None) => true,
            Err(()) => false,
        }
    }

    async fn settle_round(&mut self, run: EventRunId, draw: &LuckyDraw, is_stopped: bool) -> bool {
        let at = self.wall();
        let is_closed = retried("end of a ticket sale", || {
            self.deps.lucky.close_sales(run, at)
        })
        .await
        .is_some();
        if !is_closed {
            return false;
        }
        // From here on the database takes no ticket: what it holds now is what is drawn.
        let Some(rows) = retried("tickets of a lucky draw", || self.deps.lucky.tickets(run)).await
        else {
            return false;
        };
        let stored: Vec<StoredTicket> = rows.into_iter().filter_map(stored_ticket).collect();
        let seed = DrawSeed::draw(&mut *self.deps.seeds);
        let result = decide(draw, &stored, seed, is_stopped);
        // The serials of the box items: from the CSPRNG of the seeds, as the instances draw theirs (K58).
        let seeds = &mut self.deps.seeds;
        let mut serial = || ItemSerial(seeds.random_range(1..=i64::MAX));
        let finish = finish_of(run, result, &self.deps.content.items, &mut serial, at);
        let Some(is_new) =
            retried("result of a lucky draw", || self.deps.lucky.finish(&finish)).await
        else {
            return false;
        };
        tracing::info!(
            run_id = run.0,
            players = stored.len(),
            paid = finish.payouts.len(),
            // `false`: an answer was lost and the first write stands.
            is_new,
            is_stopped,
            "lucky draw settled"
        );
        let paid: Vec<CharacterId> = finish.payouts.iter().map(|(who, _)| *who).collect();
        self.spread_lucky(run);
        // The market holds the boxes in memory: it reads the new entries (K409 (9)).
        if let Some(boxes) = &self.deps.boxes {
            for character in &paid {
                boxes.read_again(*character);
            }
        }
        // An item that found no slot in a full box waits for the bag.
        tell_parked(&self.deps.world, &paid).await;
        let is_drawn = matches!(finish.result, LuckyResult::Drawn { .. });
        for ticket in &stored {
            self.tell_lucky(ticket.character, None, Some(0)).await;
            // K403 (1): every player of a drawn round hears of the roll.
            if is_drawn {
                self.tell_rolled(ticket.character).await;
            }
        }
        true
    }

    // ------------------------------------------------------------------ tickets

    /// A player asks for a ticket with the entry option its join names (RE E8). An option the draw does not list, or
    /// none where the draw has several, is refused before a seat is held (`InvalidItem`, ours).
    pub(super) async fn lucky_asked(
        &mut self,
        by: CharacterId,
        has_free_ticket: bool,
        choice: Option<EntryChoice>,
    ) {
        let now = self.wall();
        let held = match self.lucky.rounds.values_mut().next() {
            Some((run, round)) => match entry_option(&round.draw().price, choice) {
                Some(option) => round
                    .hold(by, NonZeroU32::MIN, has_free_ticket, now)
                    .map(|hold| LuckyPayment {
                        run: *run,
                        hold,
                        limit: round.draw().maximum_tickets_per_player,
                        option,
                    })
                    .map_err(super::super::lucky_draw::JoinRefusal::code),
                None => Err(LuckyDrawResultType::InvalidItem),
            },
            None => Err(LuckyDrawResultType::EventNotActive),
        };
        let payment = match held {
            Ok(payment) => payment,
            Err(code) => {
                self.tell_lucky(by, Some(code), None).await;
                return;
            }
        };
        let (run, hold) = (payment.run, payment.hold.id);
        let input = event(EventInput::Lucky(LuckyInput::Pay(Box::new(payment))));
        let is_sent = match self.deps.world.instance_of(by).await {
            Ok(Some(instance)) => send(&instance, input).await,
            _ => false,
        };
        if !is_sent && let Some(round) = self.lucky.round_of(run) {
            round.release(hold);
        }
    }

    /// The instance says what became of a payment.
    pub(super) async fn lucky_paid(
        &mut self,
        run: EventRunId,
        hold: HoldId,
        character: CharacterId,
        refused: Option<LuckyDrawResultType>,
    ) {
        if let Some(code) = refused {
            if let Some(round) = self.lucky.round_of(run) {
                round.release(hold);
            }
            self.tell_lucky(character, Some(code), None).await;
            return;
        }
        if self.lucky.round_of(run).is_none() {
            // Paid in the last moment: the ticket was read with the others at the end.
            return;
        }
        let total = retried("tickets of a player", || {
            self.deps.lucky.tickets_of(run, character)
        })
        .await
        .flatten()
        .and_then(|tickets| u32::try_from(tickets).ok())
        .and_then(NonZeroU32::new);
        let (Some(total), Some(round)) = (total, self.lucky.round_of(run)) else {
            // The seat is looked after once it is overdue.
            return;
        };
        round.confirm(hold, character, total);
        self.spread_lucky(run);
        self.tell_lucky(
            character,
            Some(LuckyDrawResultType::Success),
            Some(total.get()),
        )
        .await;
    }

    /// Once a second: seats whose payment did not answer. The database says whether there is a ticket.
    pub(super) async fn look_after_overdue_seats(&mut self) {
        let now = self.wall();
        let overdue: Vec<(EventRunId, HoldId, CharacterId, u32)> = self
            .lucky
            .rounds
            .values()
            .flat_map(|(run, round)| {
                round
                    .overdue(now)
                    .into_iter()
                    .map(move |(hold, who)| (*run, hold, who, round.tickets_of(who)))
            })
            .collect();
        for (run, hold, character, known) in overdue {
            // Not tried again here: the next pass comes in a second.
            let stored = match self.deps.lucky.tickets_of(run, character).await {
                Ok(stored) => stored,
                Err(error) => {
                    tracing::warn!(%error, "tickets of an overdue seat not read");
                    continue;
                }
            };
            let total = stored
                .and_then(|tickets| u32::try_from(tickets).ok())
                .and_then(NonZeroU32::new);
            if let Some(round) = self.lucky.round_of(run) {
                round.settle(hold, total);
            }
            if let Some(total) = total.filter(|total| total.get() > known) {
                self.tell_lucky(
                    character,
                    Some(LuckyDrawResultType::Success),
                    Some(total.get()),
                )
                .await;
            }
        }
    }

    fn spread_lucky(&self, run: EventRunId) {
        if let Some(news) = &self.deps.lucky_news {
            // The listener ends with the server.
            let _ = news.send(run);
        }
    }

    /// Tells a player of a drawn round that it was drawn; one that is not in the game hears nothing.
    async fn tell_rolled(&mut self, character: CharacterId) {
        if let Ok(Some(instance)) = self.deps.world.instance_of(character).await {
            send(
                &instance,
                event(EventInput::Lucky(LuckyInput::Rolled(character))),
            )
            .await;
        }
    }

    /// Tells a player; one that is not in the game reads its tickets when it asks again.
    async fn tell_lucky(
        &mut self,
        character: CharacterId,
        code: Option<LuckyDrawResultType>,
        tickets: Option<u32>,
    ) {
        if let Ok(Some(instance)) = self.deps.world.instance_of(character).await {
            let result = LuckyInput::Result {
                character,
                code,
                tickets,
            };
            send(&instance, event(EventInput::Lucky(result))).await;
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]

    use ro_db::RewardItem;

    use super::*;

    /// K409 (9): gold stays gold, an item is made now under the next drawn serial with its pieces, duration and flag,
    /// and a line a lucky draw never pays is left out.
    #[test]
    fn box_lines_make_gold_entries_and_new_items_with_drawn_serials() {
        let chest = RewardItem {
            item: ItemId(385_166_000),
            count: 2,
            duration: 7,
            remaining_rental_time: 0,
            expiration_time: 0,
            flag: 0,
        };
        let lines = vec![
            RewardLineRow {
                number: 1,
                content: RewardContent::Gold(9_000),
            },
            RewardLineRow {
                number: 2,
                content: RewardContent::Item(chest),
            },
            RewardLineRow {
                number: 3,
                content: RewardContent::Experience(5),
            },
        ];
        let mut next = 40_i64;
        let mut serial = || {
            next += 1;
            ItemSerial(next)
        };
        let boxed = box_lines(lines, &mut serial, Timestamp::UNIX_EPOCH);
        let [BoxLine::Gold(gold), BoxLine::Item(item)] = &boxed[..] else {
            panic!("{boxed:?}")
        };
        assert_eq!(*gold, 9_000);
        assert_eq!(
            (
                item.serial,
                item.item_id,
                item.amount,
                item.duration,
                item.expires_at
            ),
            (41, 385_166_000, 2, 7, None)
        );
    }

    /// RE E8: the named option pays when the draw lists it for one ticket; without a name only a draw of one option
    /// is paid; anything else is refused.
    #[test]
    fn the_entry_option_is_the_named_one_if_listed() {
        let price = TicketPrice {
            gold: 500_000,
            items: std::collections::BTreeMap::from([(ItemId(508_210_007), 50)]),
        };
        let named = |item, quantity| Some(EntryChoice { item, quantity });
        assert_eq!(
            entry_option(&price, named(ItemId(508_210_007), 50)),
            Some(ItemId(508_210_007))
        );
        assert_eq!(
            entry_option(&price, named(ro_content::lucky_draw::COIN_ITEM, 500_000)),
            Some(ro_content::lucky_draw::COIN_ITEM)
        );
        assert_eq!(entry_option(&price, named(ItemId(508_210_007), 49)), None);
        assert_eq!(
            entry_option(&price, None),
            None,
            "two options: one must be named"
        );
        let gold_only = TicketPrice {
            gold: 10_000,
            ..TicketPrice::default()
        };
        assert_eq!(
            entry_option(&gold_only, None),
            Some(ro_content::lucky_draw::COIN_ITEM)
        );
    }
}
