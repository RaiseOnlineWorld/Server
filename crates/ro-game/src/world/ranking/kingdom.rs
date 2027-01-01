//! The kingdom of a king (WP-2.2): the tax on purchases from NPCs, the treasury it fills, and the events the king
//! pays from it, as pure rules without the database and the kingdom window.
//!
//! **Official** (the king guide F 18550, 2023-09-26, and F 19669 with its notes up to 2025-10-14; read 2026-12-29,
//! `docs/research/guide/forum-2026-12-29.md`, King and kingdom G6 to G8):
//! - the king sets the tax from 0 to 3 %; 0 removes it ([`TaxRate`]);
//! - it is paid on purchases from NPCs in the king's own kingdom and in Hagard and goes into the treasury
//!   ([`taxed_zone`], [`Kingdom::collect`]);
//! - the treasury starts every reign at 20 Golden Bars = 2,000,000,000 gold (K411 (11); [`TREASURY_AFTER_ELECTION`]);
//! - the king spends it on events and on gold sent to a named player ([`Kingdom::send`]);
//! - an event (XP, gold, battle points; gathering XP, crafting XP) lasts at most 3 hours ([`KING_EVENT_LONGEST`]).
//!
//! **Guessed** (registered in `docs/phase-8/guessed-values.md`, section "Kingdom", WP-2.2): the tax is rounded down
//! and paid on top of the price; a buyer pays the tax of its own nation's king; the rate is 0 at the start of a reign;
//! one event of a kind runs at a time; the limit of the gold sent at once ([`SEND_GOLD_LIMIT`]). **Not known**
//! (RE-2.4, A9): the price and the range of each event, the value of `send_gold_limit` (the client only bounds its
//! field by what the server sends), and how the client shows a taxed price (its own `GetShopGold` adds nothing).
//! The tax income is kept as one total, the treasury (K415 (4), (5): only purchases from NPCs pay it, and the
//! client's per-kind `KingSystemTaxInfo` never reaches the client, RE 1444b32a6). The ranking service keeps the
//! reigns in the approved tables `game.kingdom_treasury` and `game.king_event` (K412 (5)); the NPC shop charges the
//! tax (K412 (7)) and the market spares the Trader (K412 (8)).

use std::time::Instant;

use jiff::{SignedDuration, Timestamp};
use ro_content::{BonusKind, Nation};
use ro_util::{Gold, ZoneId};

/// The highest tax a king sets, in percent (official, F 18550).
pub const TAX_PERCENT_MAX: u8 = 3;

/// The treasury at the start of every reign: 20 Golden Bars = 2,000,000,000 gold (official "20 GB", F 19669 note 2;
/// the unit K411 (11)).
pub const TREASURY_AFTER_ELECTION: Gold = Gold(2_000_000_000);

/// The longest event a king starts: 3 hours (official, F 18550).
pub const KING_EVENT_LONGEST: SignedDuration = SignedDuration::from_hours(3);

/// The most gold the king sends at once (`send_gold_limit` of the window's `options`, A9 / RE-2.4: the client bounds
/// its send-gold field by it, and the server delivers the number). **Guessed:** no source names the value, and the
/// guide says the king spends the treasury freely (F 18550, F 19669 note 2), so the limit is the reign's starting
/// treasury and never binds more than the treasury itself does at the start of a reign; that it bounds one sending
/// (not the sum of a reign) is guessed as well. The user kept both (K415 (6)). Registered in `docs/phase-8/guessed-values.md`, section "Kingdom".
pub const SEND_GOLD_LIMIT: Gold = TREASURY_AFTER_ELECTION;

/// The Protean Kingdom (zone 1000, `docs/data/tables/zone_definition.md`).
const PROTEAN_KINGDOM: ZoneId = ZoneId(1000);
/// The Lunaskar Kingdom (zone 2000).
const LUNASKAR_KINGDOM: ZoneId = ZoneId(2000);
/// Hagard Castle (zone 4000).
const HAGARD: ZoneId = ZoneId(4000);

/// The parts of a whole.
const PERCENT: i64 = 100;

/// A tax rate of a kingdom, 0 to [`TAX_PERCENT_MAX`] percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TaxRate(u8);

impl TaxRate {
    /// The rate of `percent`; `None` above [`TAX_PERCENT_MAX`].
    pub const fn new(percent: u8) -> Option<Self> {
        if percent <= TAX_PERCENT_MAX {
            Some(Self(percent))
        } else {
            None
        }
    }

    /// Its percent.
    pub const fn percent(self) -> u8 {
        self.0
    }

    /// The tax on a purchase of `price` gold: the percent of it, rounded down (guessed). `None` for a negative price
    /// or one whose tax does not fit.
    pub fn of(self, price: Gold) -> Option<Gold> {
        if price.0 < 0 {
            return None;
        }
        let tax = price
            .0
            .checked_mul(i64::from(self.0))?
            .checked_div(PERCENT)?;
        Some(Gold(tax))
    }
}

/// Whether a purchase from an NPC in `zone` by a character of `buyer` pays its king's tax: in its own kingdom and in
/// Hagard (official); that the buyer's own king is the one paid is guessed. Karus is Lunaskar, Elmorad Protean.
pub fn taxed_zone(buyer: Nation, zone: ZoneId) -> bool {
    let own = match buyer {
        Nation::Karus => LUNASKAR_KINGDOM,
        Nation::Elmorad => PROTEAN_KINGDOM,
        Nation::All | Nation::None => return false,
    };
    zone == own || zone == HAGARD
}

/// The kinds of a king's event (official, F 18550: XP, gold and battle points active; gathering XP and crafting XP
/// passive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum KingEventKind {
    /// More experience from monsters.
    Experience,
    /// More gold.
    Gold,
    /// More battle points.
    BattlePoints,
    /// More gathering experience.
    GatheringExperience,
    /// More crafting experience.
    CraftingExperience,
}

/// An event a king started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KingEvent {
    /// Its kind.
    pub kind: KingEventKind,
    /// How much more, as the slider chose (percent, or points for battle points).
    pub value: i32,
    /// When it began.
    pub starts_at: Timestamp,
    /// When it ends.
    pub ends_at: Timestamp,
}

impl KingEvent {
    /// Whether it runs at `now`.
    pub fn runs_at(&self, now: Timestamp) -> bool {
        self.starts_at <= now && now < self.ends_at
    }
}

/// Why a deed of the king is refused; nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum KingdomRefusal {
    /// A tax above 3 %.
    #[error("the tax is 0 to 3 percent")]
    Tax,
    /// The treasury does not hold it.
    #[error("the treasury does not hold that much")]
    Treasury,
    /// An amount of 0 or below.
    #[error("the amount is not valid")]
    Amount,
    /// No time, or more than 3 hours.
    #[error("an event lasts up to 3 hours")]
    Length,
    /// An event of the kind runs (guessed).
    #[error("an event of this kind runs")]
    Running,
    /// More gold sent at once than [`SEND_GOLD_LIMIT`].
    #[error("more gold than may be sent at once")]
    SendLimit,
}

/// The kingdom of one nation during a reign.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kingdom {
    nation: Nation,
    tax: TaxRate,
    treasury: Gold,
    events: Vec<KingEvent>,
}

impl Kingdom {
    /// The kingdom at the start of a reign: the full treasury, no tax (guessed), no event.
    pub fn after_election(nation: Nation) -> Self {
        Self {
            nation,
            tax: TaxRate::default(),
            treasury: TREASURY_AFTER_ELECTION,
            events: Vec::new(),
        }
    }

    /// Its nation.
    pub const fn nation(&self) -> Nation {
        self.nation
    }

    /// The rate in force.
    pub const fn tax(&self) -> TaxRate {
        self.tax
    }

    /// The gold of the treasury.
    pub const fn treasury(&self) -> Gold {
        self.treasury
    }

    /// The events that run at `now`.
    pub fn running(&self, now: Timestamp) -> impl Iterator<Item = &KingEvent> {
        self.events.iter().filter(move |event| event.runs_at(now))
    }

    /// The king sets the tax to `percent`.
    ///
    /// # Errors
    /// [`KingdomRefusal::Tax`] above 3 %.
    pub fn set_tax(&mut self, percent: u8) -> Result<(), KingdomRefusal> {
        self.tax = TaxRate::new(percent).ok_or(KingdomRefusal::Tax)?;
        Ok(())
    }

    /// The tax of a purchase came in. A treasury that cannot hold more stays as it is: the gold is lost, never
    /// counted twice.
    pub fn collect(&mut self, tax: Gold) {
        if tax.0 > 0
            && let Some(after) = self.treasury.checked_add(tax)
        {
            self.treasury = after;
        }
    }

    /// The king sends `amount` of the treasury to a player.
    ///
    /// # Errors
    /// [`KingdomRefusal::Amount`], [`KingdomRefusal::SendLimit`] above [`SEND_GOLD_LIMIT`],
    /// [`KingdomRefusal::Treasury`].
    pub fn send(&mut self, amount: Gold) -> Result<(), KingdomRefusal> {
        if amount > SEND_GOLD_LIMIT {
            return Err(KingdomRefusal::SendLimit);
        }
        self.take(amount)
    }

    /// The king starts an event of `kind` worth `value` for `lasts`, at `price` of the treasury, at `now`.
    ///
    /// # Errors
    /// [`KingdomRefusal::Length`] for no time or more than 3 hours, [`KingdomRefusal::Running`] while one of the
    /// kind runs, [`KingdomRefusal::Amount`] for a negative price, [`KingdomRefusal::Treasury`].
    pub fn start_event(
        &mut self,
        kind: KingEventKind,
        value: i32,
        lasts: SignedDuration,
        price: Gold,
        now: Timestamp,
    ) -> Result<KingEvent, KingdomRefusal> {
        if lasts <= SignedDuration::ZERO || lasts > KING_EVENT_LONGEST {
            return Err(KingdomRefusal::Length);
        }
        if self.running(now).any(|event| event.kind == kind) {
            return Err(KingdomRefusal::Running);
        }
        let ends_at = now.checked_add(lasts).map_err(|_| KingdomRefusal::Length)?;
        if price.0 < 0 {
            return Err(KingdomRefusal::Amount);
        }
        if price.0 > 0 {
            self.take(price)?;
        }
        let event = KingEvent {
            kind,
            value,
            starts_at: now,
            ends_at,
        };
        self.events.retain(|old| old.runs_at(now));
        self.events.push(event);
        Ok(event)
    }

    fn take(&mut self, amount: Gold) -> Result<(), KingdomRefusal> {
        if amount.0 <= 0 {
            return Err(KingdomRefusal::Amount);
        }
        self.treasury = self
            .treasury
            .checked_sub(amount)
            .ok_or(KingdomRefusal::Treasury)?;
        Ok(())
    }
}

impl Kingdom {
    /// The kingdom as the database holds it; a stored tax outside 0 to 3 % reads as none.
    pub fn stored(
        nation: Nation,
        tax_percent: i16,
        treasury: Gold,
        events: Vec<KingEvent>,
    ) -> Self {
        let tax = u8::try_from(tax_percent)
            .ok()
            .and_then(TaxRate::new)
            .unwrap_or_default();
        Self {
            nation,
            tax,
            treasury,
            events,
        }
    }

    /// The treasury the database answered after a movement.
    pub fn set_treasury(&mut self, treasury: Gold) {
        self.treasury = treasury;
    }

    /// An event the database paid and wrote; the treasury is what it answered.
    pub fn record_event(&mut self, event: KingEvent, treasury: Gold, now: Timestamp) {
        self.events.retain(|old| old.runs_at(now));
        self.events.push(event);
        self.treasury = treasury;
    }
}

impl KingEventKind {
    /// Every kind, in the order of their codes from 1.
    pub const ALL: [Self; 5] = [
        Self::Experience,
        Self::Gold,
        Self::BattlePoints,
        Self::GatheringExperience,
        Self::CraftingExperience,
    ];

    /// The stored code (`game.king_event.kind`), and the `id` of its offer in the window.
    pub const fn code(self) -> i16 {
        match self {
            Self::Experience => 1,
            Self::Gold => 2,
            Self::BattlePoints => 3,
            Self::GatheringExperience => 4,
            Self::CraftingExperience => 5,
        }
    }

    /// The kind of a code.
    pub fn from_code(code: i16) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }

    /// The bonus of the server's bonus events it raises ([`crate::event::bonus`]): the same five rates.
    pub const fn bonus(self) -> BonusKind {
        match self {
            Self::Experience => BonusKind::Experience,
            Self::Gold => BonusKind::Gold,
            Self::BattlePoints => BonusKind::BattlePoints,
            Self::GatheringExperience => BonusKind::GatheringExperience,
            Self::CraftingExperience => BonusKind::CraftingExperience,
        }
    }
}

/// What the window offers of a kind (`buffs`: `title`, `cost`, `duration`, `min_value`, `max_value`; RE 7-29). The
/// numbers are not known (RE-2.4): all `guessed`, registered in `docs/phase-8/guessed-values.md`, section "Kingdom".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KingEventOffer {
    /// The kind.
    pub kind: KingEventKind,
    /// The title the window shows.
    pub title: &'static str,
    /// The price, paid from the treasury.
    pub cost: Gold,
    /// How long it lasts: the official longest, 3 hours.
    pub lasts: SignedDuration,
    /// The lowest rate, percent.
    pub minimum: i32,
    /// The highest rate, percent.
    pub maximum: i32,
}

/// The price of an event (`guessed`): a twentieth of a reign's treasury, so that a king can pay one a day for most of a
/// month.
const EVENT_COST: Gold = Gold(100_000_000);

/// The offers of the five kinds (`guessed` but the 3 hours).
pub const KING_EVENT_OFFERS: [KingEventOffer; 5] = [
    offer(KingEventKind::Experience, "XP BONUS", 10, 50),
    offer(KingEventKind::Gold, "GOLD BONUS", 5, 20),
    offer(KingEventKind::BattlePoints, "Battle Point Bonus", 5, 20),
    offer(
        KingEventKind::GatheringExperience,
        "Gathering XP Bonus",
        10,
        50,
    ),
    offer(
        KingEventKind::CraftingExperience,
        "Crafting XP Bonus",
        10,
        50,
    ),
];

const fn offer(
    kind: KingEventKind,
    title: &'static str,
    minimum: i32,
    maximum: i32,
) -> KingEventOffer {
    KingEventOffer {
        kind,
        title,
        cost: EVENT_COST,
        lasts: KING_EVENT_LONGEST,
        minimum,
        maximum,
    }
}

/// The offer of `id` (the kind's code).
pub fn offer_of(id: i16) -> Option<&'static KingEventOffer> {
    KING_EVENT_OFFERS
        .iter()
        .find(|offer| offer.kind.code() == id)
}

/// A king's event as the instances need it: the rate, and when it ends on their clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunningKingEvent {
    /// The rate it raises.
    pub kind: BonusKind,
    /// By how much, percent.
    pub percent: u16,
    /// From this moment on it counts no more.
    pub ends: Instant,
}

/// What the instances need of a kingdom: the tax of its NPC purchases and its running events.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KingdomView {
    /// The tax.
    pub tax: TaxRate,
    /// The events that run or will.
    pub events: Vec<RunningKingEvent>,
}

/// The two kingdoms as the instances know them (sent with [`crate::world::ranking::message::RankingInput::Kingdoms`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KingdomBoard {
    /// Lunaskar's (Karus).
    pub lunaskar: KingdomView,
    /// Protean's (Elmorad).
    pub protean: KingdomView,
}

impl KingdomBoard {
    /// The kingdom of `nation`.
    pub fn of(&self, nation: Nation) -> Option<&KingdomView> {
        match nation {
            Nation::Karus => Some(&self.lunaskar),
            Nation::Elmorad => Some(&self.protean),
            Nation::All | Nation::None => None,
        }
    }

    /// The tax a character of `buyer` pays on a purchase from an NPC in `zone`: its own king's in its kingdom and in
    /// Hagard ([`taxed_zone`]), none elsewhere.
    pub fn tax_for(&self, buyer: Nation, zone: ZoneId) -> TaxRate {
        if !taxed_zone(buyer, zone) {
            return TaxRate::default();
        }
        self.of(buyer)
            .map_or_else(TaxRate::default, |view| view.tax)
    }

    /// The highest rate of `kind` the events of `nation`'s king give at `now`; 0 without one.
    pub fn rate(&self, nation: Nation, kind: BonusKind, now: Instant) -> u16 {
        self.of(nation)
            .into_iter()
            .flat_map(|view| view.events.iter())
            .filter(|event| event.kind == kind && now < event.ends)
            .map(|event| event.percent)
            .max()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests;
