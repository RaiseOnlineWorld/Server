//! The lucky draws (Phase 7 Task 30a): what a ticket costs, the limits and the prizes
//! (`content.lucky_draw`, `content.lucky_draw_cost`, `content.lucky_draw_reward`). Each hour of the day
//! has a draw of its own, found by the number of its schedule (official: they differ in price, prizes and
//! limits).
//!
//! **One prize, one winner:** every reward group is one prize and is won by one player, so the number of
//! winners is the number of groups; no second number can contradict it. The groups are drawn in their
//! order, the first group first.
//!
//! **The price** is a list of entry options: its gold, or any one of its items; a ticket is paid by exactly one of them
//! (K410 (5), the user from official play: a draw offers several entry options and the player joins with one; F17418,
//! the official forum guide of 6 Apr 2023: "you may pick whichever of the asked items you hold"). The join names the
//! chosen option (RE E8, [`EntryChoice`]); [`TicketPrice::lists`], [`TicketPrice::option`].
//!
//! The rows are operator data and are checked here ([`LuckyDrawProblem`]).

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use ro_util::ItemId;

/// The Coin item: in a cost or a prize it is an amount of gold, never a stored item.
pub const COIN_ITEM: ItemId = ItemId(900_000_000);

/// The most prizes of one draw (a bound of our own; the captured draw has 70).
pub const MAXIMUM_PRIZES: usize = 1_000;

/// Number of a lucky draw (`lucky_draw_id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LuckyDrawId(pub i32);

/// `content.lucky_draw` as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuckyDrawRow {
    /// The draw.
    pub draw: LuckyDrawId,
    /// The name the window shows.
    pub title: String,
    /// The schedule of the lucky draw event that opens it; `None` = an operator opens it.
    pub schedule_number: Option<i16>,
    /// Between two tickets of a player, seconds.
    pub ticket_cooldown_seconds: i16,
    /// Below this number of players the draw is called off and every ticket is paid back.
    pub minimum_participants: i32,
    /// The most players.
    pub maximum_participants: i32,
    /// The most tickets of one player.
    pub maximum_tickets_per_player: i16,
    /// How long tickets are sold, minutes.
    pub duration_minutes: i16,
    /// `false` = never opened.
    pub is_enabled: bool,
}

/// `content.lucky_draw_cost` as stored: one part of the price of a ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LuckyDrawCostRow {
    /// The draw.
    pub draw: LuckyDrawId,
    /// The number of the line.
    pub line_number: i16,
    /// The item; [`COIN_ITEM`] = gold.
    pub item: ItemId,
    /// Pieces, or the gold.
    pub item_count: i64,
}

/// `content.lucky_draw_reward` as stored: one line of a prize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LuckyDrawRewardRow {
    /// The draw.
    pub draw: LuckyDrawId,
    /// The prize, 1 = drawn first.
    pub group_number: i16,
    /// The number of the line within the prize.
    pub line_number: i16,
    /// The item; [`COIN_ITEM`] = gold.
    pub item: ItemId,
    /// Pieces, or the gold.
    pub item_count: i32,
}

/// What is wrong with a row of the lucky draw tables.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LuckyDrawProblem {
    /// A number stands twice.
    #[error("lucky draw {draw}: {column} {number} stands twice")]
    Duplicate {
        /// The draw.
        draw: i32,
        /// The column.
        column: &'static str,
        /// The number that repeats.
        number: i64,
    },
    /// A number outside its range.
    #[error("lucky draw {draw}: {column} {value} is out of range")]
    OutOfRange {
        /// The draw.
        draw: i32,
        /// The column.
        column: &'static str,
        /// The stored number.
        value: i64,
    },
    /// A cost or a prize of a draw that does not exist.
    #[error("{table} names the unknown lucky draw {draw}")]
    UnknownDraw {
        /// The table of the row.
        table: &'static str,
        /// The draw it names.
        draw: i32,
    },
    /// The item is no `content.item` row, or none a player can hold.
    #[error("lucky draw {draw}: item {item} is not an item a player can hold")]
    UnknownItem {
        /// The draw.
        draw: i32,
        /// The item.
        item: i32,
    },
    /// The prizes are not numbered 1, 2, 3 without a gap.
    #[error("lucky draw {draw}: prize {missing} is missing")]
    PrizeGap {
        /// The draw.
        draw: i32,
        /// The first number without a line.
        missing: i64,
    },
    /// Tickets cost nothing.
    #[error("lucky draw {0} has no price")]
    NoPrice(i32),
    /// Nothing can be won.
    #[error("lucky draw {0} has no prize")]
    NoPrize(i32),
}

/// What a ticket costs, or what was paid for several. An asked price (a draw's own, a seat's) is a list of entry
/// options: the gold, or any one of the items; exactly the one the player chose pays ([`Self::option`]). A paid price
/// holds what was taken.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TicketPrice {
    /// Gold.
    pub gold: i64,
    /// Pieces by item, each above 0.
    pub items: BTreeMap<ItemId, i64>,
}

impl TicketPrice {
    /// The price of `tickets` tickets; `None` when an amount leaves its range.
    pub fn times(&self, tickets: NonZeroU32) -> Option<Self> {
        let tickets = i64::from(tickets.get());
        let items = self
            .items
            .iter()
            .map(|(item, count)| Some((*item, count.checked_mul(tickets)?)))
            .collect::<Option<_>>()?;
        Some(Self {
            gold: self.gold.checked_mul(tickets)?,
            items,
        })
    }

    /// Whether `choice` is one of the entry options of this asked price for one ticket: its gold, or one of its items,
    /// with the same pieces (RE E8: the join names the chosen option as the details listed it).
    pub fn lists(&self, choice: EntryChoice) -> bool {
        if choice.item == COIN_ITEM {
            self.gold > 0 && self.gold == choice.quantity
        } else {
            self.items.get(&choice.item) == Some(&choice.quantity)
        }
    }

    /// The entry option `item` of this asked price ([`COIN_ITEM`] = its gold) as the price that is paid, exactly that
    /// option (K410 (5)); `None` = the price lists no such option.
    pub fn option(&self, item: ItemId) -> Option<Self> {
        if item == COIN_ITEM {
            return (self.gold > 0).then(|| Self {
                gold: self.gold,
                items: BTreeMap::new(),
            });
        }
        let pieces = *self.items.get(&item)?;
        Some(Self {
            gold: 0,
            items: BTreeMap::from([(item, pieces)]),
        })
    }

    /// The option of a price with a single entry option: the one a request that names none may pay with (the zone's
    /// `Server_RegisterLuckyDrawEvent` names none). `None` = no option or several, of which the player has to choose.
    pub fn only_option(&self) -> Option<ItemId> {
        let gold = (self.gold > 0).then_some(COIN_ITEM);
        let mut options = gold.into_iter().chain(self.items.keys().copied());
        let first = options.next()?;
        options.next().is_none().then_some(first)
    }

    /// Nothing at all.
    pub fn is_empty(&self) -> bool {
        self.gold == 0 && self.items.is_empty()
    }
}

/// The entry option a join names (RE E8, `docs/phase-11/re-p11-e8-luckydraw-join-items-chosen-only.md`): the one
/// element of the client's `items`, `{type, item_id, quantity}`, read as the item ([`COIN_ITEM`] = gold) and the
/// pieces or gold of one ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryChoice {
    /// The item; [`COIN_ITEM`] = gold.
    pub item: ItemId,
    /// Pieces, or the gold, of one ticket.
    pub quantity: i64,
}

/// A line of a prize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrizeLine {
    /// The item; [`COIN_ITEM`] = gold.
    pub item: ItemId,
    /// Pieces, or the gold.
    pub count: NonZeroU32,
}

/// One lucky draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuckyDraw {
    /// Its number.
    pub id: LuckyDrawId,
    /// The name the window shows.
    pub title: String,
    /// The schedule that opens it.
    pub schedule_number: Option<i16>,
    /// Between two tickets of a player, seconds.
    pub ticket_cooldown_seconds: u16,
    /// Below this number of players the draw is called off; at least 1.
    pub minimum_participants: u32,
    /// The most players.
    pub maximum_participants: u32,
    /// The most tickets of one player.
    pub maximum_tickets_per_player: u32,
    /// How long tickets are sold, minutes.
    pub duration_minutes: u16,
    /// `false` = never opened.
    pub is_enabled: bool,
    /// The price of one ticket: its entry options, the gold or any one of its items.
    pub price: TicketPrice,
    /// The prizes; the first is drawn first.
    pub prizes: Vec<Vec<PrizeLine>>,
}

/// Every lucky draw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LuckyDrawTable {
    draws: BTreeMap<LuckyDrawId, LuckyDraw>,
}

fn above_zero(draw: i32, column: &'static str, value: i64) -> Result<u32, LuckyDrawProblem> {
    u32::try_from(value)
        .ok()
        .filter(|v| *v > 0)
        .ok_or(LuckyDrawProblem::OutOfRange {
            draw,
            column,
            value,
        })
}

fn draw_of(row: LuckyDrawRow) -> Result<LuckyDraw, LuckyDrawProblem> {
    let draw = row.draw.0;
    let small = |column, value: i16| {
        u16::try_from(value).map_err(|_| LuckyDrawProblem::OutOfRange {
            draw,
            column,
            value: i64::from(value),
        })
    };
    let minimum_participants = above_zero(
        draw,
        "minimum_participants",
        i64::from(row.minimum_participants),
    )?;
    let maximum_participants = above_zero(
        draw,
        "maximum_participants",
        i64::from(row.maximum_participants),
    )?;
    if maximum_participants < minimum_participants {
        // Such a draw could sell tickets but never take place.
        return Err(LuckyDrawProblem::OutOfRange {
            draw,
            column: "maximum_participants",
            value: i64::from(maximum_participants),
        });
    }
    let duration_minutes = small("duration_minutes", row.duration_minutes)?;
    above_zero(draw, "duration_minutes", i64::from(duration_minutes))?;
    Ok(LuckyDraw {
        id: row.draw,
        schedule_number: row.schedule_number,
        ticket_cooldown_seconds: small("ticket_cooldown_seconds", row.ticket_cooldown_seconds)?,
        minimum_participants,
        maximum_participants,
        maximum_tickets_per_player: above_zero(
            draw,
            "maximum_tickets_per_player",
            i64::from(row.maximum_tickets_per_player),
        )?,
        duration_minutes,
        is_enabled: row.is_enabled,
        title: row.title,
        price: TicketPrice::default(),
        prizes: Vec::new(),
    })
}

fn price_of(
    draw: i32,
    rows: &[&LuckyDrawCostRow],
    is_item: &impl Fn(ItemId) -> bool,
) -> Result<TicketPrice, LuckyDrawProblem> {
    let mut price = TicketPrice::default();
    for row in rows {
        if !is_item(row.item) {
            return Err(LuckyDrawProblem::UnknownItem {
                draw,
                item: row.item.0,
            });
        }
        if row.item_count <= 0 {
            return Err(LuckyDrawProblem::OutOfRange {
                draw,
                column: "item_count",
                value: row.item_count,
            });
        }
        // An item that stands in two lines would be asked for twice; refused, not added up.
        let repeated = if row.item == COIN_ITEM {
            std::mem::replace(&mut price.gold, row.item_count) != 0
        } else {
            price.items.insert(row.item, row.item_count).is_some()
        };
        if repeated {
            return Err(LuckyDrawProblem::Duplicate {
                draw,
                column: "item_id",
                number: i64::from(row.item.0),
            });
        }
    }
    if price.is_empty() {
        return Err(LuckyDrawProblem::NoPrice(draw));
    }
    Ok(price)
}

fn prizes_of(
    draw: i32,
    rows: &[&LuckyDrawRewardRow],
    is_item: &impl Fn(ItemId) -> bool,
) -> Result<Vec<Vec<PrizeLine>>, LuckyDrawProblem> {
    let mut groups: BTreeMap<i16, BTreeMap<i16, PrizeLine>> = BTreeMap::new();
    for row in rows {
        if !is_item(row.item) {
            return Err(LuckyDrawProblem::UnknownItem {
                draw,
                item: row.item.0,
            });
        }
        let count = NonZeroU32::new(above_zero(draw, "item_count", i64::from(row.item_count))?)
            .ok_or(LuckyDrawProblem::OutOfRange {
                draw,
                column: "item_count",
                value: 0,
            })?;
        let line = PrizeLine {
            item: row.item,
            count,
        };
        if groups
            .entry(row.group_number)
            .or_default()
            .insert(row.line_number, line)
            .is_some()
        {
            return Err(LuckyDrawProblem::Duplicate {
                draw,
                column: "line_number",
                number: i64::from(row.line_number),
            });
        }
    }
    if groups.is_empty() {
        return Err(LuckyDrawProblem::NoPrize(draw));
    }
    if groups.len() > MAXIMUM_PRIZES {
        return Err(LuckyDrawProblem::OutOfRange {
            draw,
            column: "group_number",
            value: i64::try_from(groups.len()).unwrap_or(i64::MAX),
        });
    }
    for (expected, group) in (1_i64..).zip(groups.keys()) {
        if i64::from(*group) != expected {
            return Err(LuckyDrawProblem::PrizeGap {
                draw,
                missing: expected,
            });
        }
    }
    Ok(groups
        .into_values()
        .map(|lines| lines.into_values().collect())
        .collect())
}

impl LuckyDrawTable {
    /// Checks the stored rows. `is_item` tells whether a player can be given the item ([`COIN_ITEM`] = gold).
    ///
    /// # Errors
    /// The first row that is wrong.
    pub fn new(
        draws: Vec<LuckyDrawRow>,
        costs: &[LuckyDrawCostRow],
        rewards: &[LuckyDrawRewardRow],
        is_item: impl Fn(ItemId) -> bool,
    ) -> Result<Self, LuckyDrawProblem> {
        let mut table: BTreeMap<LuckyDrawId, LuckyDraw> = BTreeMap::new();
        for row in draws {
            let draw = draw_of(row)?;
            let id = draw.id;
            if let Some(schedule) = draw.schedule_number
                && table.values().any(|d| d.schedule_number == Some(schedule))
            {
                return Err(LuckyDrawProblem::Duplicate {
                    draw: id.0,
                    column: "schedule_number",
                    number: i64::from(schedule),
                });
            }
            if table.insert(id, draw).is_some() {
                return Err(LuckyDrawProblem::Duplicate {
                    draw: id.0,
                    column: "lucky_draw_id",
                    number: i64::from(id.0),
                });
            }
        }
        for (name, draw) in costs
            .iter()
            .map(|c| ("lucky_draw_cost", c.draw))
            .chain(rewards.iter().map(|r| ("lucky_draw_reward", r.draw)))
        {
            if !table.contains_key(&draw) {
                return Err(LuckyDrawProblem::UnknownDraw {
                    table: name,
                    draw: draw.0,
                });
            }
        }
        for (id, draw) in &mut table {
            let of_draw: Vec<_> = costs.iter().filter(|c| c.draw == *id).collect();
            draw.price = price_of(id.0, &of_draw, &is_item)?;
            let of_draw: Vec<_> = rewards.iter().filter(|r| r.draw == *id).collect();
            draw.prizes = prizes_of(id.0, &of_draw, &is_item)?;
        }
        Ok(Self { draws: table })
    }

    /// The draw `id`.
    pub fn get(&self, id: LuckyDrawId) -> Option<&LuckyDraw> {
        self.draws.get(&id)
    }

    /// The draw the schedule `number` opens; `None` = the schedule opens no round.
    pub fn of_schedule(&self, number: i16) -> Option<&LuckyDraw> {
        self.draws
            .values()
            .find(|draw| draw.is_enabled && draw.schedule_number == Some(number))
    }

    /// The draw an operator opens: the first one without a schedule.
    pub fn for_operator(&self) -> Option<&LuckyDraw> {
        self.draws
            .values()
            .find(|draw| draw.is_enabled && draw.schedule_number.is_none())
    }
}

#[cfg(test)]
mod tests;
