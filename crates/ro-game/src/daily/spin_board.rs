//! The rules of the spin board (Phase 7 Task 28), and what a request brings to the instance ([`SpinInput`]). The item
//! transaction is `instance/spin.rs`, the socket `ro-social`'s.
//!
//! **The order.** [`check`] refuses a spin before anything is taken: the wheel, the level, the premium,
//! the daily limit, the price, the room. Then the seed is drawn, [`results`] calculates what the spins
//! give, and one item transaction takes the price, gives the results and raises the day's count, on the
//! condition that the stored count is still the one that was checked (`game.character_spin_count`). The
//! client sees the results only after the commit.
//!
//! **A refusal must not depend on the result.** A transaction that is refused throws the draw away, so a
//! spin that failed only for *some* results would let a player filter them: with full gold every
//! gold prize would be drawn again for nothing. So the room is checked for the largest results a wheel can give:
//! one free slot a spin, the heaviest field a spin, and the largest gold field a spin.
//!
//! **Chances.** A field comes with weight / sum of its wheel; each spin of several is drawn on its own.

use std::num::NonZeroU16;

use ro_content::spin_board::{SpinCurrency, SpinGroup, SpinItem};
use ro_util::{CharacterId, ItemId};
use tokio::sync::oneshot;

use crate::daily::count::DayCount;
use crate::fair_draw::{DrawSeed, DrawStream};
use crate::game_day::GameDay;
use crate::loot::GOLD_ITEM;

/// The most spins of one request (official: purchases of 1 and of 10).
pub const MAXIMUM_SPINS: u16 = 10;

/// The spins of a character on one wheel on a game day (`game.character_spin_count`): the one day counter of the
/// server ([`DayCount`], P9-283), so the rule that days only move forward holds here too.
pub type DaySpins = DayCount<u16>;

impl DayCount<u16> {
    /// The count after `spins` more on `today`; `None` beyond `limit`. A later day begins at 0; a clock
    /// that steps back does not, it goes on counting on the stored day.
    pub fn plus(self, today: GameDay, spins: NonZeroU16, limit: Option<u16>) -> Option<Self> {
        let count = self.on(today).checked_add(spins.get())?;
        limit
            .is_none_or(|limit| count <= limit)
            .then_some(self.written(today, count))
    }
}

/// What the rules ask about the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spinner {
    /// The level.
    pub level: u16,
    /// Whether a premium is active.
    pub has_premium: bool,
    /// What the player holds of the wheel's currency. For experience that is the experience within the
    /// current level, so a price never lowers the level.
    pub balance: i64,
    /// Free inventory slots.
    pub free_slots: u32,
    /// Free carrying capacity.
    pub free_weight: u64,
    /// How much more gold the player can hold, before the price is paid.
    pub gold_room: i64,
    /// The stored count of this wheel.
    pub spun: DaySpins,
}

/// Why a spin is refused; nothing was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpinRefusal {
    /// The wheel is not offered.
    NotOffered,
    /// More spins than [`MAXIMUM_SPINS`] at once.
    TooManyAtOnce,
    /// The level is too low.
    Level,
    /// The wheel asks for a premium.
    Premium,
    /// The daily limit would be exceeded.
    DailyLimit,
    /// The price cannot be paid.
    Price,
    /// Not every result would fit.
    Room,
}

/// An accepted spin: what the transaction takes and writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpinOrder {
    /// How many spins.
    pub spins: NonZeroU16,
    /// How they are paid.
    pub currency: SpinCurrency,
    /// The whole price.
    pub price: i64,
    /// The stored count the transaction must still find.
    pub count_before: DaySpins,
    /// The count it writes.
    pub count_after: DaySpins,
}

/// Judges `spins` spins of `group` on the game day `today`. `weight_of` is the weight of one piece of an
/// item that goes into the bag, `None` for a pseudo item (gold, experience, points), which takes no room.
///
/// # Errors
/// The first rule that refuses.
pub fn check(
    group: &SpinGroup,
    spinner: &Spinner,
    spins: NonZeroU16,
    today: GameDay,
    weight_of: impl Fn(ItemId) -> Option<u32>,
) -> Result<SpinOrder, SpinRefusal> {
    if !group.is_enabled {
        return Err(SpinRefusal::NotOffered);
    }
    if spins.get() > MAXIMUM_SPINS {
        return Err(SpinRefusal::TooManyAtOnce);
    }
    if spinner.level < group.required_level {
        return Err(SpinRefusal::Level);
    }
    if group.requires_premium && !spinner.has_premium {
        return Err(SpinRefusal::Premium);
    }
    let count_after = spinner
        .spun
        .plus(today, spins, group.daily_spin_limit)
        .ok_or(SpinRefusal::DailyLimit)?;
    let price = group
        .price
        .checked_mul(i64::from(spins.get()))
        .filter(|price| *price <= spinner.balance)
        .ok_or(SpinRefusal::Price)?;
    if !has_room(group, spinner, spins, weight_of) {
        return Err(SpinRefusal::Room);
    }
    Ok(SpinOrder {
        spins,
        currency: group.currency,
        price,
        count_before: spinner.spun,
        count_after,
    })
}

/// Whether the largest results of `spins` spins fit (module documentation).
fn has_room(
    group: &SpinGroup,
    spinner: &Spinner,
    spins: NonZeroU16,
    weight_of: impl Fn(ItemId) -> Option<u32>,
) -> bool {
    let weights: Vec<u64> = group
        .items
        .iter()
        .filter_map(|field| {
            let piece = weight_of(field.item)?;
            Some(u64::from(piece).saturating_mul(u64::from(field.count.get())))
        })
        .collect();
    let slots = if weights.is_empty() {
        0
    } else {
        u32::from(spins.get())
    };
    let weight = weights
        .into_iter()
        .max()
        .unwrap_or(0)
        .saturating_mul(u64::from(spins.get()))
        .max(u64::from(group.required_empty_weight));
    let gold = group
        .items
        .iter()
        .filter(|field| field.item == GOLD_ITEM)
        .map(|field| i64::from(field.count.get()))
        .max()
        .unwrap_or(0)
        .saturating_mul(i64::from(spins.get()));
    spinner.free_slots >= slots && spinner.free_weight >= weight && spinner.gold_room >= gold
}

/// What `spins` spins of `group` give under `seed`, in their order. The table refuses a wheel without a
/// field and a field without a weight, so there is one result a spin.
pub fn results(group: &SpinGroup, spins: NonZeroU16, seed: DrawSeed) -> Vec<SpinItem> {
    let weights: Vec<u64> = group
        .items
        .iter()
        .map(|field| u64::from(field.weight.get()))
        .collect();
    let mut stream = DrawStream::new(seed);
    (0..spins.get())
        .filter_map(|_| group.items.get(stream.weighted(&weights)?).copied())
        .collect()
}

/// What was won: it is in the bag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpinResult {
    /// The item.
    pub item: ItemId,
    /// Its pieces.
    pub count: u32,
    /// Its `duration`.
    pub duration: i32,
}

/// Why nobody got a prize; nothing was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpinFailure {
    /// A rule.
    Refused(SpinRefusal),
    /// The player fights a trade, is dead, in a room or on its way.
    Busy,
    /// A punishment forbids it.
    Forbidden,
    /// The transaction was not carried out.
    NotDone,
}

impl SpinFailure {
    /// The line the player reads (our own texts, `guessed`).
    pub const fn text(self) -> &'static str {
        match self {
            Self::Refused(SpinRefusal::NotOffered) => "This wheel is closed.",
            Self::Refused(SpinRefusal::TooManyAtOnce) => "That is too many spins at once.",
            Self::Refused(SpinRefusal::Level) => "Your level is too low for this wheel.",
            Self::Refused(SpinRefusal::Premium) => "This wheel needs an active premium.",
            Self::Refused(SpinRefusal::DailyLimit) => "You have used all your spins of today.",
            Self::Refused(SpinRefusal::Price) => "You do not have enough coins.",
            Self::Refused(SpinRefusal::Room) => "Your inventory has no room for the prize.",
            Self::Busy => "You cannot spin now.",
            Self::Forbidden => "You may not spin: you are punished.",
            Self::NotDone => "The spin was not carried out. Nothing was taken.",
        }
    }
}

/// What the clan socket asks the instance of a player.
#[derive(Debug)]
pub enum SpinInput {
    /// The coins of the player.
    Balance {
        /// Who asks.
        character: CharacterId,
        /// The answer; dropped when the player is not here.
        reply: oneshot::Sender<i64>,
    },
    /// One spin.
    Play(SpinPlay),
}

impl SpinInput {
    /// The player it is for.
    pub fn character(&self) -> CharacterId {
        match self {
            Self::Balance { character, .. } => *character,
            Self::Play(play) => play.character,
        }
    }
}

/// One spin, as the server's desk hands it over.
#[derive(Debug)]
pub struct SpinPlay {
    /// Who spins.
    pub character: CharacterId,
    /// The wheel.
    pub wheel: i16,
    /// What the player spun on it so far.
    pub spun: DaySpins,
    /// The random source; shown to nobody.
    pub seed: DrawSeed,
    /// The answer, after the commit; dropped when the player is gone.
    pub reply: oneshot::Sender<Result<SpinResult, SpinFailure>>,
}

pub mod groups;

#[cfg(test)]
mod tests;
