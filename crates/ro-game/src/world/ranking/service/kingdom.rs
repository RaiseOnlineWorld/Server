//! The kingdoms in the ranking service (WP-2.2; K412 (5) to (7); official F 18550, F 19669): the treasury and the tax
//! of each reign, the king's deeds of the kingdom window, the taxes the instances report and the board they read.
//!
//! **What decides is the database** ([`crate::world::ranking::ledger::RankingLedger`]): a deed is judged on memory
//! ([`Kingdom`]), written, and memory takes the treasury the database answered.
//!
//! **Taxes** come from the instances after their purchase committed ([`RankingReport::KingdomTax`]) and are written
//! once a minute ([`TAX_WRITE_INTERVAL`]) and before the service ends, as the castle owner's share (K171: no write per
//! purchase). Gold may go missing, never appear: an amount whose write fails is given up. The reigns are read again
//! with every write and after each count of an election, which opens the new reign's treasury.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};
use ro_content::{KingTitleId, Nation};
use ro_db::{DbError, StoredKingEvent};
use ro_util::{CharacterId, Gold};

use super::{
    EventInput, InstanceHandle, InstanceId, InstanceInput, RankingInput, RankingService, nation_of,
    send, wall,
};
use crate::world::ranking::kingdom::{
    KING_EVENT_OFFERS, KingEvent, KingEventKind, KingEventOffer, Kingdom, KingdomBoard,
    KingdomRefusal, KingdomView, RunningKingEvent, SEND_GOLD_LIMIT, TAX_PERCENT_MAX, offer_of,
};

use super::king::{KingAnswer, refused};

/// How often the collected taxes are written (as the castle owner's share, `castle_war::tax::WRITE_INTERVAL`).
pub(super) const TAX_WRITE_INTERVAL: Duration = Duration::from_secs(60);

/// The treasury of the own nation, for the window (`options`: `gold`, `tax`, `min_tax`, `max_tax`, RE 7-29;
/// `send_gold_limit`, A9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreasuryView {
    /// The gold of the treasury.
    pub gold: i64,
    /// The tax in force, percent.
    pub tax: u8,
    /// The lowest tax the king sets.
    pub minimum_tax: u8,
    /// The highest.
    pub maximum_tax: u8,
    /// The most gold the king sends at once ([`SEND_GOLD_LIMIT`], guessed).
    pub send_gold_limit: i64,
}

/// An offer of the window's `buffs` page, with the running event of its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KingEventView {
    /// The offer.
    pub offer: KingEventOffer,
    /// The running event of the kind: its rate and its end.
    pub running: Option<(i32, Timestamp)>,
}

/// The reigns as the service knows them.
#[derive(Debug, Default)]
pub(super) struct Kingdoms {
    /// By the number of the nation: the election that began the reign, and the kingdom.
    reigns: BTreeMap<u8, (i64, Kingdom)>,
    /// The taxes not written yet, by nation: one total (K415 (4); no split by kind).
    pending: BTreeMap<u8, Gold>,
    /// When the taxes are written next.
    write_at: Option<Instant>,
    /// What the instances are told.
    board: Arc<KingdomBoard>,
    told: BTreeMap<InstanceId, Arc<KingdomBoard>>,
}

impl Kingdoms {
    /// The tax of a committed purchase of a character of `nation`. A sum that cannot grow any more stays as it is.
    pub(super) fn collect(&mut self, nation: Nation, tax: Gold) {
        if tax.0 <= 0 {
            return;
        }
        let held = self.pending.entry(u8::from(nation)).or_insert(Gold(0));
        if let Some(sum) = held.checked_add(tax) {
            *held = sum;
        }
    }
}

fn event_of(stored: &StoredKingEvent) -> Option<KingEvent> {
    Some(KingEvent {
        kind: KingEventKind::from_code(stored.kind)?,
        value: stored.value,
        starts_at: stored.starts_at,
        ends_at: stored.ends_at,
    })
}

impl RankingService {
    /// Reads the kingdoms and their running events; at the boot, with every write of the taxes and after each count.
    /// The events are those of every reign of the nation: one still running when a new reign begins runs to its end,
    /// and the new king cannot start a second one of its kind meanwhile (K424 (2), review r2-lifecycle-4).
    pub(super) async fn load_kingdoms(&mut self) -> Result<(), DbError> {
        let now = wall(&*self.deps.clock);
        let mut reigns = BTreeMap::new();
        for stored in self.deps.ledger.kingdoms().await? {
            let Some(nation) = nation_of(stored.nation) else {
                continue;
            };
            let events = self
                .deps
                .ledger
                .king_events(stored.nation, now)
                .await?
                .iter()
                .filter_map(event_of)
                .collect();
            let kingdom = Kingdom::stored(nation, stored.tax_percent, Gold(stored.gold), events);
            reigns.insert(u8::from(nation), (stored.election, kingdom));
        }
        self.kingdoms.reigns = reigns;
        self.rebuild_board();
        Ok(())
    }

    /// The board of the instances from memory.
    fn rebuild_board(&mut self) {
        let (now, at) = (wall(&*self.deps.clock), self.deps.clock.now());
        let view = |nation: Nation| {
            let Some((_, kingdom)) = self.kingdoms.reigns.get(&u8::from(nation)) else {
                return KingdomView::default();
            };
            let events = kingdom
                .running(now)
                .filter_map(|event| {
                    let left = event.ends_at.duration_since(now);
                    let left = Duration::try_from(left.max(SignedDuration::ZERO)).ok()?;
                    Some(RunningKingEvent {
                        kind: event.kind.bonus(),
                        percent: u16::try_from(event.value).ok()?,
                        ends: at.checked_add(left)?,
                    })
                })
                .collect();
            KingdomView {
                tax: kingdom.tax(),
                events,
            }
        };
        let board = KingdomBoard {
            lunaskar: view(Nation::Karus),
            protean: view(Nation::Elmorad),
        };
        if *self.kingdoms.board != board {
            self.kingdoms.board = Arc::new(board);
        }
    }

    /// Once a second: writes the taxes when they are due (`is_last`: the service ends) and tells the instances the
    /// board they do not know.
    pub(super) async fn keep_kingdoms(&mut self, instances: &[InstanceHandle], is_last: bool) {
        let at = self.deps.clock.now();
        let is_due = self.kingdoms.write_at.is_none_or(|due| at >= due);
        if is_due || is_last {
            self.kingdoms.write_at = at.checked_add(TAX_WRITE_INTERVAL);
            self.write_taxes().await;
            if let Err(error) = self.load_kingdoms().await {
                tracing::warn!(%error, "the kingdoms were not read again");
            }
        }
        self.kingdoms
            .told
            .retain(|id, _| instances.iter().any(|instance| instance.id == *id));
        for instance in instances {
            let is_known = match self.kingdoms.told.get(&instance.id) {
                Some(known) => known == &self.kingdoms.board,
                None => *self.kingdoms.board == KingdomBoard::default(),
            };
            if is_known {
                continue;
            }
            let input = RankingInput::Kingdoms(Arc::clone(&self.kingdoms.board));
            if send(instance, InstanceInput::Event(EventInput::Ranking(input))).await {
                self.kingdoms
                    .told
                    .insert(instance.id, Arc::clone(&self.kingdoms.board));
            }
        }
    }

    /// Writes the collected taxes into the treasuries of the reigns they belong to.
    pub(super) async fn write_taxes(&mut self) {
        let now = wall(&*self.deps.clock);
        for (nation, tax) in std::mem::take(&mut self.kingdoms.pending) {
            let Some((election, _)) = self.kingdoms.reigns.get(&nation) else {
                tracing::debug!(nation, tax = tax.0, "a tax without a reign is not kept");
                continue;
            };
            let election = *election;
            match self
                .deps
                .ledger
                .add_kingdom_gold(election, tax.0, now)
                .await
            {
                Ok(Some(after)) => {
                    if let Some((_, kingdom)) = self.kingdoms.reigns.get_mut(&nation) {
                        kingdom.set_treasury(Gold(after));
                    }
                }
                Ok(None) => tracing::warn!(nation, tax = tax.0, "a tax found no treasury"),
                Err(error) => {
                    tracing::warn!(nation, tax = tax.0, %error, "a tax was not written and is given up");
                }
            }
        }
    }

    /// The reign of `nation` if `by` is its king: the election and the kingdom.
    fn reign_of_king(&self, by: CharacterId, nation: Nation) -> Option<(i64, &Kingdom)> {
        if self.kings.holder(nation, KingTitleId::KING) != Some(by) {
            return None;
        }
        self.kingdoms
            .reigns
            .get(&u8::from(nation))
            .map(|(election, kingdom)| (*election, kingdom))
    }

    /// The treasury of `nation` for the window; a nation without a reign shows an empty one.
    pub(super) fn treasury_view(&self, nation: Nation) -> KingAnswer {
        let (gold, tax) = self
            .kingdoms
            .reigns
            .get(&u8::from(nation))
            .map_or((0, 0), |(_, kingdom)| {
                (kingdom.treasury().0, kingdom.tax().percent())
            });
        KingAnswer::Treasury(TreasuryView {
            gold,
            tax,
            minimum_tax: 0,
            maximum_tax: TAX_PERCENT_MAX,
            send_gold_limit: SEND_GOLD_LIMIT.0,
        })
    }

    /// The offers of the `buffs` page with the running events of `nation`.
    pub(super) fn king_event_views(&self, nation: Nation) -> KingAnswer {
        let now = wall(&*self.deps.clock);
        let kingdom = self.kingdoms.reigns.get(&u8::from(nation)).map(|(_, k)| k);
        let views = KING_EVENT_OFFERS
            .iter()
            .map(|offer| KingEventView {
                offer: *offer,
                running: kingdom.and_then(|kingdom| {
                    kingdom
                        .running(now)
                        .find(|event| event.kind == offer.kind)
                        .map(|event| (event.value, event.ends_at))
                }),
            })
            .collect();
        KingAnswer::KingEvents(views)
    }

    /// The king of `nation` sets the tax.
    pub(super) async fn set_kingdom_tax(
        &mut self,
        by: CharacterId,
        nation: Nation,
        percent: u8,
    ) -> Result<KingAnswer, DbError> {
        let Some((election, kingdom)) = self.reign_of_king(by, nation) else {
            return Ok(refused(NOT_THE_KING));
        };
        let mut judged = kingdom.clone();
        if let Err(why) = judged.set_tax(percent) {
            return Ok(refused(refusal_text(why)));
        }
        let now = wall(&*self.deps.clock);
        let stored = i16::from(percent);
        if !self
            .deps
            .ledger
            .set_kingdom_tax(election, stored, now)
            .await?
        {
            return Ok(refused(NO_TREASURY));
        }
        if let Some((_, kingdom)) = self.kingdoms.reigns.get_mut(&u8::from(nation)) {
            *kingdom = judged;
        }
        self.rebuild_board();
        Ok(KingAnswer::Done("The tax is set."))
    }

    /// The king of `nation` sends `gold` of the treasury to the character called `name` of the same nation (guessed:
    /// the window names a player of the kingdom); it waits in the character's My Orders box.
    pub(super) async fn send_kingdom_gold(
        &mut self,
        by: CharacterId,
        nation: Nation,
        name: &str,
        gold: i64,
    ) -> Result<KingAnswer, DbError> {
        let Some((election, kingdom)) = self.reign_of_king(by, nation) else {
            return Ok(refused(NOT_THE_KING));
        };
        let mut judged = kingdom.clone();
        if let Err(why) = judged.send(Gold(gold)) {
            return Ok(refused(refusal_text(why)));
        }
        let Some(to) = self.deps.ledger.character_called(name).await? else {
            return Ok(refused(NO_PLAYER));
        };
        let of_nation = self
            .deps
            .ledger
            .character(to)
            .await?
            .and_then(|row| nation_of(row.nation))
            == Some(nation);
        if !of_nation {
            return Ok(refused(NO_PLAYER));
        }
        let now = wall(&*self.deps.clock);
        let Some(after) = self
            .deps
            .ledger
            .send_kingdom_gold(election, to, gold, now)
            .await?
        else {
            return Ok(refused(refusal_text(KingdomRefusal::Treasury)));
        };
        if let Some((_, kingdom)) = self.kingdoms.reigns.get_mut(&u8::from(nation)) {
            kingdom.set_treasury(Gold(after));
        }
        tracing::info!(by = by.0, to = to.0, gold, "gold of the treasury sent");
        // The market holds the boxes in memory and reads them only at its start: it reads this one again now, also
        // for a player who does not play (review r2-persistence-3).
        match &self.deps.boxes {
            Some(boxes) => boxes.read_again(to),
            None => self.gift_waits(to).await,
        }
        Ok(KingAnswer::Done("The gold is sent."))
    }

    /// Tells the instance of `to`, if it plays, that its box holds a gift: the market reads it again.
    async fn gift_waits(&mut self, to: CharacterId) {
        let Some(instance) = self.online.get(&to).copied() else {
            return;
        };
        let Some(instances) = self.deps.halls.instances().await else {
            return;
        };
        if let Some(handle) = instances.iter().find(|handle| handle.id == instance) {
            let input = RankingInput::GiftWaits(to);
            send(handle, InstanceInput::Event(EventInput::Ranking(input))).await;
        }
    }

    /// The king of `nation` starts the event of offer `id` at `value` percent, for the offer's length, paid from the
    /// treasury.
    pub(super) async fn start_king_event(
        &mut self,
        by: CharacterId,
        nation: Nation,
        id: i16,
        value: i32,
    ) -> Result<KingAnswer, DbError> {
        let Some((election, kingdom)) = self.reign_of_king(by, nation) else {
            return Ok(refused(NOT_THE_KING));
        };
        let Some(offer) = offer_of(id) else {
            return Ok(refused(NO_SUCH_EVENT));
        };
        if !(offer.minimum..=offer.maximum).contains(&value) {
            return Ok(refused(OUT_OF_RANGE));
        }
        let now = wall(&*self.deps.clock);
        let mut judged = kingdom.clone();
        let event = match judged.start_event(offer.kind, value, offer.lasts, offer.cost, now) {
            Ok(event) => event,
            Err(why) => return Ok(refused(refusal_text(why))),
        };
        let stored = StoredKingEvent {
            kind: offer.kind.code(),
            value,
            price: offer.cost.0,
            starts_at: event.starts_at,
            ends_at: event.ends_at,
        };
        let Some(after) = self
            .deps
            .ledger
            .start_king_event(election, &stored, now)
            .await?
        else {
            return Ok(refused(refusal_text(KingdomRefusal::Treasury)));
        };
        if let Some((_, kingdom)) = self.kingdoms.reigns.get_mut(&u8::from(nation)) {
            kingdom.record_event(event, Gold(after), now);
        }
        self.rebuild_board();
        tracing::info!(
            by = by.0,
            kind = offer.kind.code(),
            value,
            "king's event started"
        );
        Ok(KingAnswer::Done("The event has started."))
    }
}

// Our own texts (`guessed`): the client shows whatever the message says.
const NOT_THE_KING: &str = "Only the king of the nation does this.";
const NO_TREASURY: &str = "The kingdom has no treasury yet.";
const NO_PLAYER: &str = "There is no such player in the kingdom.";
const NO_SUCH_EVENT: &str = "There is no such event.";
const OUT_OF_RANGE: &str = "The value is out of range.";

const fn refusal_text(why: KingdomRefusal) -> &'static str {
    match why {
        KingdomRefusal::Tax => "The tax is 0 to 3 percent.",
        KingdomRefusal::Treasury => "The treasury does not hold that much.",
        KingdomRefusal::Amount => "The amount is not valid.",
        KingdomRefusal::Length => "An event lasts up to 3 hours.",
        KingdomRefusal::Running => "An event of this kind is running.",
        KingdomRefusal::SendLimit => "That is more gold than may be sent at once.",
    }
}
