//! A round of the lucky draw (Phase 7 Task 30a): seats, tickets, the draw and the refunds, as a state
//! machine of the event director without the database and the sockets.
//!
//! **What decides is the database.** A ticket is a row of `game.lucky_draw_ticket`, written in the item
//! transaction that takes its price. The round in memory only holds seats and shows numbers.
//!
//! **A paid ticket is in the draw or is paid back**, whatever stops in between:
//! 1. [`LuckyRound::hold`] keeps a seat while the player's instance pays. The payment writes the ticket
//!    only while the round's row says that tickets are sold, and locks that row against step 2.
//! 2. [`LuckyRound::close`] ends the sale. The director writes `sales_closed_at`; that waits for every
//!    payment under way, and every later one is refused with its price untouched.
//! 3. Only then the tickets are read **from the database**, never from memory, and [`decide`] says what
//!    happens: a draw with a new seed, or every ticket paid back.
//! 4. One transaction stores the seed, the winners and their prizes, or the refunds, on the condition that
//!    the round is not finished yet. Everything of a round is paid out as pending rewards, which wait for
//!    a player who is offline or has a full bag.
//!
//! A stop before step 4 commits leaves the tickets as they were; the boot goes on at step 2. The seed of
//! an attempt that did not commit was seen by nobody. A stop after it finds the round finished. When the
//! answer of step 4 is lost, the director reads the round again and does not decide a second time.
//!
//! **The draw** ([`winners`], [`LUCKY_DRAW_METHOD`] 2): prize 1 first; each prize goes to one player, with the
//! chance tickets / tickets still in the draw; the winning ticket leaves the draw, the player's other tickets stay,
//! so a player with several tickets may win several prizes (official, the events page `/events/lucky-draw` of
//! 10 Nov 2022: "users with more than one ticket can win more than one prize"), at most one per ticket. No prize
//! has two winners. With fewer tickets than prizes the last prizes stay. Rounds drawn before (method 1) let a winner
//! leave with all tickets ([`winners_of_method`] calculates both).

use std::collections::{BTreeMap, HashMap};
use std::num::NonZeroU32;
use std::sync::Arc;

use jiff::{SignedDuration, Timestamp};
use ro_content::lucky_draw::{COIN_ITEM, LuckyDraw, PrizeLine, TicketPrice};
use ro_protocol::enums::LuckyDrawResultType;
use ro_util::CharacterId;

use crate::fair_draw::{DrawSeed, DrawStream};

pub mod details;

/// The number of the draw stored with a round's seed: method 1 of [`crate::fair_draw`] for the numbers, and each
/// prize takes one ticket (Phase 11 WP-D). Method 1 (`fair_draw::DRAW_METHOD`) took all tickets of a winner.
pub const LUCKY_DRAW_METHOD: i16 = 2;

/// How long a payment may take before the director asks the database what became of it.
pub const HOLD_LIMIT: SignedDuration = SignedDuration::from_secs(10);

/// The tickets of a player as the database holds them (`game.lucky_draw_ticket`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredTicket {
    /// The player.
    pub character: CharacterId,
    /// Tickets in the draw, free ones included.
    pub tickets: NonZeroU32,
    /// Everything paid for them.
    pub paid: TicketPrice,
}

/// Number of a held seat within its round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HoldId(u64);

/// A seat that waits for its payment: what the player's instance has to take and to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatHold {
    /// The seat.
    pub id: HoldId,
    /// The player.
    pub character: CharacterId,
    /// The tickets that are paid.
    pub bought: NonZeroU32,
    /// The tickets that come on top without a price (the king's title).
    pub free: u32,
    /// What the bought tickets cost.
    pub price: TicketPrice,
    /// When the director asks the database.
    pub until: Timestamp,
}

/// Why no ticket is sold; nothing was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinRefusal {
    /// No tickets are sold (any more).
    NotOpen,
    /// The last ticket of the player is too recent.
    Cooldown,
    /// A payment of the player is still under way.
    Pending,
    /// The player would have more tickets than allowed.
    TicketLimit,
    /// The round has its most players.
    Full,
    /// The price of so many tickets has no number.
    Price,
}

impl JoinRefusal {
    /// The client's result code.
    pub const fn code(self) -> LuckyDrawResultType {
        match self {
            Self::NotOpen => LuckyDrawResultType::EventNotActive,
            Self::Cooldown | Self::Pending => LuckyDrawResultType::InvalidRegisterCooldown,
            Self::TicketLimit => LuckyDrawResultType::AlreadyMaximumTicketBuyed,
            Self::Full => LuckyDrawResultType::EventRegisterLimitIsFull,
            Self::Price => LuckyDrawResultType::InvalidItemAmount,
        }
    }
}

/// Where a round is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundPhase {
    /// Tickets are sold.
    Open,
    /// The sale is over; the result is not stored yet.
    Closed,
    /// Drawn or paid back.
    Finished,
}

#[derive(Debug, Clone)]
struct Hold {
    character: CharacterId,
    until: Timestamp,
}

/// A round of a lucky draw.
#[derive(Debug, Clone)]
pub struct LuckyRound {
    draw: Arc<LuckyDraw>,
    ends_at: Timestamp,
    phase: RoundPhase,
    tickets: BTreeMap<CharacterId, u32>,
    holds: BTreeMap<HoldId, Hold>,
    last_attempt: HashMap<CharacterId, Timestamp>,
    next_hold: u64,
}

impl LuckyRound {
    /// A round that sells tickets until `ends_at`, new or taken up after a restart with the tickets the
    /// database holds. One whose time has passed is closed by the first [`Self::close`].
    pub fn open(draw: Arc<LuckyDraw>, ends_at: Timestamp, stored: &[StoredTicket]) -> Self {
        Self {
            draw,
            ends_at,
            phase: RoundPhase::Open,
            tickets: stored
                .iter()
                .map(|t| (t.character, t.tickets.get()))
                .collect(),
            holds: BTreeMap::new(),
            last_attempt: HashMap::new(),
            next_hold: 0,
        }
    }

    /// The draw of the round.
    pub fn draw(&self) -> &LuckyDraw {
        &self.draw
    }

    /// Where the round is.
    pub const fn phase(&self) -> RoundPhase {
        self.phase
    }

    /// When the sale ends.
    pub const fn ends_at(&self) -> Timestamp {
        self.ends_at
    }

    /// An operator gave the sale another end.
    pub fn set_end(&mut self, ends_at: Timestamp) {
        self.ends_at = ends_at;
    }

    /// The players with a paid ticket (`current_joiner`).
    pub fn participants(&self) -> usize {
        self.tickets.len()
    }

    /// Every paid ticket (`total_ticket`).
    pub fn total_tickets(&self) -> u64 {
        self.tickets.values().map(|n| u64::from(*n)).sum()
    }

    /// The paid tickets of `character`.
    pub fn tickets_of(&self, character: CharacterId) -> u32 {
        self.tickets.get(&character).copied().unwrap_or(0)
    }

    /// The players with the most tickets, most first, then by number.
    pub fn top(&self, count: usize) -> Vec<(CharacterId, u32)> {
        let mut all: Vec<_> = self.tickets.iter().map(|(c, n)| (*c, *n)).collect();
        all.sort_by_key(|(character, tickets)| (std::cmp::Reverse(*tickets), *character));
        all.truncate(count);
        all
    }

    /// Holds a seat for `bought` tickets of `character`. With `free_ticket` (the king's title) one more
    /// comes for nothing, if the limit still allows it. Every accepted attempt starts the wait for the
    /// next one, also when its payment fails.
    ///
    /// # Errors
    /// The first rule that refuses; nothing is held then.
    pub fn hold(
        &mut self,
        character: CharacterId,
        bought: NonZeroU32,
        free_ticket: bool,
        now: Timestamp,
    ) -> Result<SeatHold, JoinRefusal> {
        if self.phase != RoundPhase::Open || now >= self.ends_at {
            return Err(JoinRefusal::NotOpen);
        }
        if self.holds.values().any(|h| h.character == character) {
            return Err(JoinRefusal::Pending);
        }
        let wait = SignedDuration::from_secs(i64::from(self.draw.ticket_cooldown_seconds));
        if self
            .last_attempt
            .get(&character)
            .is_some_and(|last| now.duration_since(*last) < wait)
        {
            return Err(JoinRefusal::Cooldown);
        }
        let limit = self.draw.maximum_tickets_per_player;
        let owned = self.tickets_of(character);
        let with_bought = owned
            .checked_add(bought.get())
            .filter(|total| *total <= limit)
            .ok_or(JoinRefusal::TicketLimit)?;
        if owned == 0 && !self.has_seat() {
            return Err(JoinRefusal::Full);
        }
        let price = self.draw.price.times(bought).ok_or(JoinRefusal::Price)?;
        let free = u32::from(free_ticket && with_bought < limit);
        let id = HoldId(self.next_hold);
        self.next_hold = self.next_hold.saturating_add(1);
        let until = now.checked_add(HOLD_LIMIT).unwrap_or(now);
        self.last_attempt.insert(character, now);
        self.holds.insert(id, Hold { character, until });
        Ok(SeatHold {
            id,
            character,
            bought,
            free,
            price,
            until,
        })
    }

    /// Whether a new player finds a seat: held seats of players without a ticket count too.
    fn has_seat(&self) -> bool {
        let waiting = self
            .holds
            .values()
            .filter(|hold| !self.tickets.contains_key(&hold.character))
            .count();
        let taken = self.tickets.len().saturating_add(waiting);
        u32::try_from(taken).is_ok_and(|taken| taken < self.draw.maximum_participants)
    }

    /// The payment is committed: `total` is the count the transaction left in the player's row. A row
    /// only grows, so the order and the repetition of the reports do not matter, nor whether the seat was
    /// given up in between.
    pub fn confirm(&mut self, hold: HoldId, character: CharacterId, total: NonZeroU32) {
        self.holds.remove(&hold);
        self.learn(character, total.get());
    }

    fn learn(&mut self, character: CharacterId, total: u32) {
        let known = self.tickets.entry(character).or_default();
        *known = (*known).max(total);
    }

    /// The payment was refused and took nothing: the seat is free again.
    pub fn release(&mut self, hold: HoldId) {
        self.holds.remove(&hold);
    }

    /// The seats whose payment has not answered in time (an instance that broke, an unknown outcome).
    /// They stay held until [`Self::settle`] says what the database holds.
    pub fn overdue(&self, now: Timestamp) -> Vec<(HoldId, CharacterId)> {
        self.holds
            .iter()
            .filter(|(_, hold)| hold.until <= now)
            .map(|(id, hold)| (*id, hold.character))
            .collect()
    }

    /// What the database holds for the player of an overdue seat; `None` = no ticket. A payment that
    /// commits even later is not lost: its report still counts, and the draw reads the database.
    pub fn settle(&mut self, hold: HoldId, stored: Option<NonZeroU32>) {
        if let Some(gone) = self.holds.remove(&hold)
            && let Some(total) = stored
        {
            self.learn(gone.character, total.get());
        }
    }

    /// Ends the sale when its time has come, or at once with `stop` (an operator); whether it ended now.
    pub fn close(&mut self, now: Timestamp, stop: bool) -> bool {
        let ends = self.phase == RoundPhase::Open && (stop || now >= self.ends_at);
        if ends {
            self.phase = RoundPhase::Closed;
            self.holds.clear();
        }
        ends
    }

    /// The result is committed, now or by an earlier life of the server.
    pub fn finish(&mut self) {
        self.phase = RoundPhase::Finished;
        self.holds.clear();
    }
}

/// The prize of a winner; a player that won several prizes has one for each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Winner {
    /// The player.
    pub character: CharacterId,
    /// The prize, 1 = drawn first (one of `winning_groups`).
    pub group_number: i16,
    /// What it is, as pending rewards.
    pub payout: Payout,
}

/// What a player gets as pending rewards.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Payout {
    /// Gold.
    pub gold: i64,
    /// Items, with their pieces, each above 0.
    pub items: Vec<(ro_util::ItemId, i64)>,
}

/// The prizes of the winners, one payout for each player in the order of its first prize: a player paid twice under
/// one round would collide in the pending store (one source, numbered lines).
pub fn payouts_by_player(winners: &[Winner]) -> Vec<(CharacterId, Payout)> {
    let mut paid: Vec<(CharacterId, Payout)> = Vec::new();
    for winner in winners {
        let at = match paid.iter().position(|(who, _)| *who == winner.character) {
            Some(at) => at,
            None => {
                paid.push((winner.character, Payout::default()));
                paid.len().saturating_sub(1)
            }
        };
        if let Some((_, payout)) = paid.get_mut(at) {
            payout.gold = payout.gold.saturating_add(winner.payout.gold);
            payout.items.extend(winner.payout.items.iter().copied());
        }
    }
    paid
}

impl Payout {
    fn of_prize(lines: &[PrizeLine]) -> Self {
        let mut payout = Self::default();
        for line in lines {
            let count = i64::from(line.count.get());
            if line.item == COIN_ITEM {
                payout.gold = payout.gold.saturating_add(count);
            } else {
                payout.items.push((line.item, count));
            }
        }
        payout
    }

    fn of_price(paid: &TicketPrice) -> Self {
        Self {
            gold: paid.gold,
            items: paid.items.iter().map(|(i, n)| (*i, *n)).collect(),
        }
    }
}

/// Why every ticket is paid back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelReason {
    /// Fewer players than the draw asks for.
    TooFewPlayers,
    /// An operator stopped the round.
    Stopped,
}

/// What becomes of a closed round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoundResult {
    /// The winners, prize 1 first. The seed is stored with them.
    Drawn {
        /// The random source of the draw.
        seed: DrawSeed,
        /// The winners.
        winners: Vec<Winner>,
    },
    /// Everybody gets back what they paid, not today's price. A free ticket has no price.
    Cancelled {
        /// Why.
        reason: CancelReason,
        /// What each player gets back.
        refunds: Vec<(CharacterId, Payout)>,
    },
}

/// The players that win the prizes 1, 2, 3 … of a round, from its seed and its tickets ([`LUCKY_DRAW_METHOD`]); the
/// order of `stored` does not matter. A player stands once for each prize it won.
pub fn winners(seed: DrawSeed, stored: &[StoredTicket], prizes: usize) -> Vec<CharacterId> {
    drawn(seed, stored, prizes, true)
}

/// The check of a past draw: its winners by the stored `method`; `None` = a method this server does not know.
pub fn winners_of_method(
    method: i16,
    seed: DrawSeed,
    stored: &[StoredTicket],
    prizes: usize,
) -> Option<Vec<CharacterId>> {
    match method {
        crate::fair_draw::DRAW_METHOD => Some(drawn(seed, stored, prizes, false)),
        LUCKY_DRAW_METHOD => Some(drawn(seed, stored, prizes, true)),
        _ => None,
    }
}

/// The draw: with `one_ticket_a_prize` a won ticket leaves the draw, else all tickets of its player.
fn drawn(
    seed: DrawSeed,
    stored: &[StoredTicket],
    prizes: usize,
    one_ticket_a_prize: bool,
) -> Vec<CharacterId> {
    let by_player: BTreeMap<CharacterId, u64> = stored
        .iter()
        .map(|t| (t.character, u64::from(t.tickets.get())))
        .collect();
    let (players, mut tickets): (Vec<CharacterId>, Vec<u64>) = by_player.into_iter().unzip();
    let mut stream = DrawStream::new(seed);
    let mut winners = Vec::new();
    while winners.len() < prizes {
        let Some(index) = stream.weighted(&tickets) else {
            break;
        };
        let (Some(player), Some(left)) = (players.get(index), tickets.get_mut(index)) else {
            break;
        };
        *left = if one_ticket_a_prize {
            left.saturating_sub(1)
        } else {
            0
        };
        winners.push(*player);
    }
    winners
}

/// Decides a closed round from the tickets the database holds. `seed` is new and was shown to nobody.
pub fn decide(
    draw: &LuckyDraw,
    stored: &[StoredTicket],
    seed: DrawSeed,
    stopped: bool,
) -> RoundResult {
    let enough = u32::try_from(stored.len()).unwrap_or(u32::MAX) >= draw.minimum_participants;
    let reason = if stopped {
        CancelReason::Stopped
    } else if !enough {
        CancelReason::TooFewPlayers
    } else {
        let winners = winners(seed, stored, draw.prizes.len())
            .into_iter()
            .zip(&draw.prizes)
            .zip(1_i16..)
            .map(|((character, prize), group_number)| Winner {
                character,
                group_number,
                payout: Payout::of_prize(prize),
            })
            .collect();
        return RoundResult::Drawn { seed, winners };
    };
    RoundResult::Cancelled {
        reason,
        refunds: stored
            .iter()
            .map(|t| (t.character, Payout::of_price(&t.paid)))
            .collect(),
    }
}

#[cfg(test)]
mod tests;
