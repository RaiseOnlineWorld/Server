//! Item recovery and the Gift of Reclamation (K319; `docs/data/tables/recoverable_item.md`): what a character
//! sold to an NPC, lost in a failed upgrade or threw away (K412 (1)) is kept, and can be bought back once.
//!
//! **Keeping.** A sale ([`crate::shop::sell`]) keeps every line it sells, a failed anvil or accessory upgrade
//! ([`crate::upgrade::Attempt::transaction`]) the item it destroys, the player's own deletion
//! (`DestroyInventoryStack`, [`crate::item::inbound::destroy_request`]) the item it throws away: [`sold`],
//! [`lost`] and [`thrown`] make the row, the item transaction writes it in the same database transaction as the
//! removal (`ro_db::RecoveryWrite::Keep`). A
//! stackable item (arrows, potions, fish) is never kept (official forum F 31073, 2026-10-29). Nothing is kept in
//! memory (K171): a window's list is read when it asks (`ro_db::RecoverableItems::kept`, with
//! [`RecoveryCalendar::served_since`] and [`LISTED`]).
//!
//! **The month** (F 31073): the list shows the last [`LISTED`] items and starts again on the first day of each
//! month, so a row is listed and claimable only while it was kept in the month of now. The month begins with
//! the game day dated the first in the server's zone, at the daily reset, the boundary of every other monthly
//! reset of the server (the month of points, `crate::player::points::PointCalendar`; the ranking season, K247
//! (4)): 22:00 Turkish time on the first by default. That moment within the first is guessed.
//!
//! **Claiming.** [`claim`] plans one Exchange that takes the price and carries `ro_db::RecoveryWrite::Claim`
//! with the item: the database marks the row and puts the item (a new serial, everything else as it was) into
//! the claimer's Auction House box (`game.market_claim`, container 101; F 31073: a recovered item arrives
//! through the Auction House inbox) in the same transaction, and refuses the whole of it when the row was
//! claimed meanwhile, so a row is bought back once (spec 11.4). The claim is refused when the row is claimed
//! already, of an earlier month or not affordable. The instance tells the market to read the box again once
//! the claim committed, so the box the player is shown holds it. An unknown commit outcome follows the item
//! core's path (K145: the player is disconnected and the next entry loads what the database decided).
//!
//! **Values**: [`LISTED`] and the monthly start are observed (F 31073); [`THROWN_PRICE`] is decided (K412 (1));
//! the other prices ([`sold`]: what the sale paid; [`lost`]: [`LOST_PRICE_FACTOR`] times the item's `BuyPrice`)
//! and the moment of the month's start are guessed (R-PROTO-10, `docs/phase-8/guessed-values.md`).
//!
//! **The windows.** The Item-recovery window's buy comes through the clan socket (`ro_social::recovery`):
//! `ro_server::item_recovery` reads the lists and hands claims to the claimer's instance
//! (`InstanceInput::ItemRecoveryClaim` with [`ClaimOrder`] and [`ClaimReply`]).
//!
//! **The reclaim of a lost item** (K319, K341 (3); `docs/phase-9/re-k319-item-recovery-reclamation.md`). No
//! player recovery window sends `Server_RecoverItem` (that request is the GM page's,
//! [`crate::item::service::recovery`]); the player reclaims a lost item with the same `item-recovery` buy as a
//! sold one. Only a lost item whose item has a client recovery row (`content.item_recovery`, the
//! `ItemRecoverSystemData` row: `MainItemID` with its `MainItemFlag`) can be reclaimed ([`reclaim_terms`]):
//! it comes back as the row's `RecoveredItemID` for the gold `RecovedCostPrice`, behind a premium when
//! `NeedPremiumForExchange` says so; no Gift item is used. The server wiring hands such a row with its
//! [`ReclaimTerms`] in the [`ClaimOrder`], which [`reclaim`] plans: the same Exchange, box delivery and
//! once-only mark as a buy, with the asset's fee and item. A lost row without terms is never claimed
//! ([`claim`]).

use jiff::Timestamp;
use ro_content::{ItemDef, ItemRecovery, ItemServiceTable, ItemTable};
use ro_db::{KeptItem, RecoverableItem, RecoverableSource, RecoveryWrite};
use ro_protocol::enums::ItemFlag;
use ro_util::{CharacterId, Gold, ItemId, ItemSerial};

use crate::game_day::{DAILY_RESET_MINUTE_UTC, GameDay, game_day};
use crate::item::{
    Counterpart, EconomyReason, Exchange, Inventory, ItemInstance, ItemTxn, TxnAction, TxnError,
    TxnId, TxnLimits, TxnRequest, plan,
};
use crate::player::points::PointCalendar;
use crate::server_zone::ServerZone;

/// How many items the Item-recovery list shows, newest first: the last 100 (observed, official forum F 31073,
/// 2026-10-29). Each window reads at most this many of one source.
pub const LISTED: i64 = 100;

/// The day of the month the list starts again on: the first (observed, F 31073).
pub const MONTH_STARTS_ON: i8 = 1;

/// A lost item costs its `BuyPrice` times this per piece (guessed: HDKO's buy-back of a destroyed item,
/// `Upc::RepurchasePrice`, inspiration only).
pub const LOST_PRICE_FACTOR: i64 = 30;

/// What buying back a thrown-away item costs: a flat 1,000,000 gold, whatever the item (decided, K412 (1), the
/// user, 2026-12-29: "1m"; the official forum F 31073 names a fee but no amount).
pub const THROWN_PRICE: Gold = Gold(1_000_000);

/// The economy reason of a claim.
pub const REASON: EconomyReason = EconomyReason::ItemRecovery;

/// The serial a claim's item carries until the instance draws its own (K58,
/// [`crate::item::ItemTxn::creates`]): the item goes into the box, never into a slot of the planned inventory.
pub const BOX_DRAFT_SERIAL: ItemSerial = ItemSerial(i64::MAX);

/// When the month of the item recovery begins (F 31073: on the first day of each month): at the daily reset of
/// the game day dated the first in the server's zone, as the month of points and the ranking season begin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveryCalendar {
    /// The minute of the UTC day a game day starts at (the setting `daily_reset_minute_utc`, K219 (5)).
    pub reset_minute_utc: u16,
    /// The server's zone (the setting `server_utc_offset_hours`).
    pub zone: ServerZone,
}

impl Default for RecoveryCalendar {
    /// The official server's: 22:00 Turkish time, UTC+3.
    fn default() -> Self {
        Self {
            reset_minute_utc: DAILY_RESET_MINUTE_UTC,
            zone: ServerZone::default(),
        }
    }
}

impl RecoveryCalendar {
    /// The start of the month served at `now` (inclusive): a row kept at it or later is listed and claimable,
    /// one kept before it is not. `None` for a moment no calendar holds.
    pub fn served_since(self, now: Timestamp) -> Option<Timestamp> {
        let month = PointCalendar {
            reset_minute_utc: self.reset_minute_utc,
            zone: self.zone,
            reset_day_of_month: MONTH_STARTS_ON,
        }
        .period(now)?;
        // Game days follow each other one per date: the first of the month lies as many days back as its date.
        let back = month.starts.until(month.day).ok()?.get_days();
        let today = game_day(now, self.reset_minute_utc);
        let first = GameDay(today.0.checked_sub(back)?);
        Some(first.starts_at(self.reset_minute_utc))
    }
}

/// The row of `pieces` pieces of `held` (of the item `def`) sold for `paid` gold; bought back for the same gold.
/// `None` for what is never kept: a stackable item (F 31073), a test-shop item (K59), an item with an end, no
/// piece, a negative price, or an item whose values do not fit a row.
pub fn sold(held: &ItemInstance, def: &ItemDef, pieces: u32, paid: i64) -> Option<KeptItem> {
    if !is_kept(held, def) || pieces == 0 || paid < 0 {
        return None;
    }
    let item = ItemInstance {
        amount: pieces,
        ..*held
    }
    .to_row()
    .ok()?;
    Some(KeptItem {
        source: RecoverableSource::Sold,
        item,
        sale_price: paid,
        price: paid,
    })
}

/// The row of `held`, destroyed by a failed upgrade; `def` is its item. It costs [`LOST_PRICE_FACTOR`] times
/// its `BuyPrice` per piece, at most `cap` (the gold carry cap: more could never be paid). `None` as for
/// [`sold`].
pub fn lost(held: &ItemInstance, def: &ItemDef, cap: Gold) -> Option<KeptItem> {
    if !is_kept(held, def) {
        return None;
    }
    let price = def
        .buy_price
        .0
        .max(0)
        .checked_mul(i64::from(held.amount))
        .and_then(|price| price.checked_mul(LOST_PRICE_FACTOR))
        .map_or(cap.0, |price| price.min(cap.0))
        .max(0);
    Some(KeptItem {
        source: RecoverableSource::LostInUpgrade,
        item: held.to_row().ok()?,
        sale_price: 0,
        price,
    })
}

/// The row of `held` (of the item `def`), thrown away by the player (K412 (1)); bought back for [`THROWN_PRICE`].
/// `None` as for [`sold`]: a stackable item (F 31073), a test-shop item (K59), an item with an end, or an item
/// whose values do not fit a row.
pub fn thrown(held: &ItemInstance, def: &ItemDef) -> Option<KeptItem> {
    if !is_kept(held, def) {
        return None;
    }
    Some(KeptItem {
        source: RecoverableSource::ThrownAway,
        item: held.to_row().ok()?,
        sale_price: 0,
        price: THROWN_PRICE.0,
    })
}

/// Whether an item of `def` may be kept at all: never a stackable one (arrows, potions, fish; F 31073).
fn is_kept(held: &ItemInstance, def: &ItemDef) -> bool {
    !def.is_stack() && is_whole(held)
}

/// Whether a stored item can come back as it was.
fn is_whole(held: &ItemInstance) -> bool {
    !held.is_test_shop_item && held.expires_at.is_none() && held.amount > 0
}

/// Why a claim is refused. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimRefusal {
    /// The player may not act now: dead, stunned, busy, on its way to another zone or leaving.
    Busy,
    /// The database refused the transaction: the row was claimed meanwhile, the box had no free slot, or what
    /// it expected of the gold no longer held.
    NotCommitted,
    /// No row of this number is kept for the character and still served.
    NotKept,
    /// The row was claimed already.
    Claimed,
    /// The row was kept before the month served began (F 31073: the list starts again each month).
    TooOld,
    /// The gold does not cover the price.
    NotEnoughGold,
    /// No room for the item. The item goes into the Auction House box, whose free slot only the database
    /// knows (a full box is [`Self::NotCommitted`]): no claim plans this any more; kept for the clan socket's
    /// labels.
    NoRoom,
    /// The kept item cannot be given (its item is gone from the content, or a stored value is broken).
    Unusable,
    /// The reclaim of a lost item asks for an active premium and the player has none (`NeedPremiumForExchange`).
    NeedsPremium,
    /// The planner refused it otherwise (logged).
    Failed,
}
impl ClaimRefusal {
    /// The log label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::NotCommitted => "not_committed",
            Self::NotKept => "not_kept",
            Self::Claimed => "claimed",
            Self::TooOld => "too_old",
            Self::NotEnoughGold => "not_enough_gold",
            Self::NoRoom => "no_room",
            Self::Unusable => "unusable",
            Self::NeedsPremium => "needs_premium",
            Self::Failed => "failed",
        }
    }
}

/// A claim the server wiring hands to the claimer's instance ([`crate::instance::InstanceInput::ItemRecoveryClaim`]),
/// with the row as the window's list read it. The instance checks the row again; the database decides whether
/// the mark takes.
#[derive(Debug)]
pub struct ClaimOrder {
    /// The claimer: the character of the verified socket, never a name from the client.
    pub character: CharacterId,
    /// The kept row.
    pub entry: RecoverableItem,
    /// `None` for a buy of a sold row (the row's own item and price); the terms of the lost row's recovery row
    /// for a reclaim ([`reclaim_terms`], [`reclaim`]).
    pub terms: Option<ReclaimTerms>,
    /// The answer; a dropped sender means the outcome is not known (the instance ended or the player left).
    pub reply: tokio::sync::oneshot::Sender<ClaimReply>,
}

/// What the reclaim of a lost item costs and gives (K341 (3)): the `ItemRecoverSystemData` row of its item
/// (`content.item_recovery`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReclaimTerms {
    /// The lost item (`MainItemID`).
    pub item: ItemId,
    /// The flag it carried (`MainItemFlag`).
    pub flag: ItemFlag,
    /// What comes back (`RecoveredItemID`).
    pub recovered: ItemId,
    /// Its flag (`RecoveredItemFlag`).
    pub recovered_flag: ItemFlag,
    /// The fee in gold (`RecovedCostPrice`).
    pub fee: Gold,
    /// Whether the player needs an active premium (`NeedPremiumForExchange`).
    pub needs_premium: bool,
}

impl From<&ItemRecovery> for ReclaimTerms {
    fn from(row: &ItemRecovery) -> Self {
        Self {
            item: row.item,
            flag: row.flag,
            recovered: row.recovered,
            recovered_flag: row.recovered_flag,
            fee: row.price,
            needs_premium: row.needs_premium,
        }
    }
}

/// The terms of the reclaim of the kept row `entry` (K341 (3)): the `content.item_recovery` row of the lost
/// item, when its flag is the one the item carried. `None` for a sold row, for a lost item without such a row
/// (it cannot be reclaimed) and for a stored item that cannot be read.
pub fn reclaim_terms(services: &ItemServiceTable, entry: &RecoverableItem) -> Option<ReclaimTerms> {
    if entry.kept.source != RecoverableSource::LostInUpgrade {
        return None;
    }
    let held = ItemInstance::from_row(&entry.kept.item).ok()?;
    services
        .recovery_of(held.item)
        .filter(|row| row.flag == held.flag)
        .map(ReclaimTerms::from)
}

/// How a claim ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimReply {
    /// The item is back and the price paid: the database committed.
    Claimed,
    /// Refused; nothing changed.
    Refused(ClaimRefusal),
    /// The database may hold the claim or not (K145): the player was disconnected and loads the stored
    /// state next.
    Unknown,
    /// The character is not in this instance.
    NotHere,
}

/// The Exchange that takes the price of the sold or thrown-away item `entry` from `character` (its row's price:
/// what the sale paid, or [`THROWN_PRICE`]) and gives the item back into its
/// Auction House box (F 31073), read against the character's `inventory` and `gold` (read-only). `since` is the
/// start of the month served now ([`RecoveryCalendar::served_since`]). A lost row is reclaimed only on its
/// recovery row's terms ([`reclaim`], K341 (3)): here it is [`ClaimRefusal::NotKept`].
///
/// # Errors
/// [`ClaimRefusal`], the first check that fails.
pub fn claim(
    inventory: &Inventory,
    gold: Gold,
    items: &ItemTable,
    limits: &TxnLimits,
    character: CharacterId,
    entry: &RecoverableItem,
    since: Timestamp,
) -> Result<ItemTxn, ClaimRefusal> {
    if entry.kept.source == RecoverableSource::LostInUpgrade {
        return Err(ClaimRefusal::NotKept);
    }
    let held = claimable(entry, since)?;
    let wallet = Wallet {
        inventory,
        gold,
        items,
        limits,
    };
    give_back(&wallet, character, entry, held, entry.kept.price, since)
}

/// The Exchange of the reclaim of the lost row `entry` by `character` on `terms` (K341 (3)): the asset's
/// `RecoveredItemID` with its flag comes back into the Auction House box (everything else as the lost item was,
/// as the GM page's recovery keeps it) for the asset's fee, with the same once-only mark as a buy. `premium`:
/// whether the player has an active premium now; `since` as for [`claim`]. Read-only.
///
/// # Errors
/// [`ClaimRefusal`], the first check that fails; a row that is not the reclaim's is [`ClaimRefusal::NotKept`].
#[expect(
    clippy::too_many_arguments,
    reason = "the claim's inputs and the reclaim's own two"
)]
pub fn reclaim(
    inventory: &Inventory,
    gold: Gold,
    items: &ItemTable,
    limits: &TxnLimits,
    character: CharacterId,
    entry: &RecoverableItem,
    terms: &ReclaimTerms,
    premium: bool,
    since: Timestamp,
) -> Result<ItemTxn, ClaimRefusal> {
    let held = claimable(entry, since)?;
    if entry.kept.source != RecoverableSource::LostInUpgrade
        || held.item != terms.item
        || held.flag != terms.flag
    {
        return Err(ClaimRefusal::NotKept);
    }
    if terms.needs_premium && !premium {
        return Err(ClaimRefusal::NeedsPremium);
    }
    let given = ItemInstance {
        item: terms.recovered,
        flag: terms.recovered_flag,
        ..held
    };
    let wallet = Wallet {
        inventory,
        gold,
        items,
        limits,
    };
    give_back(&wallet, character, entry, given, terms.fee.0, since)
}

/// What a claim is planned against (read-only).
struct Wallet<'a> {
    inventory: &'a Inventory,
    gold: Gold,
    items: &'a ItemTable,
    limits: &'a TxnLimits,
}

/// The kept item of `entry`, when the row can be claimed at all in the month served since `since`.
fn claimable(entry: &RecoverableItem, since: Timestamp) -> Result<ItemInstance, ClaimRefusal> {
    if entry.claimed_at.is_some() {
        return Err(ClaimRefusal::Claimed);
    }
    if entry.kept_at < since {
        return Err(ClaimRefusal::TooOld);
    }
    let held = ItemInstance::from_row(&entry.kept.item).map_err(|_| ClaimRefusal::Unusable)?;
    if !is_whole(&held) {
        return Err(ClaimRefusal::Unusable);
    }
    Ok(held)
}

/// The Exchange that takes `price` gold from `character`, marks `entry` claimed and puts `given` into the
/// character's Auction House box (F 31073) under a serial the instance draws ([`BOX_DRAFT_SERIAL`] until then).
fn give_back(
    wallet: &Wallet<'_>,
    character: CharacterId,
    entry: &RecoverableItem,
    given: ItemInstance,
    price: i64,
    since: Timestamp,
) -> Result<ItemTxn, ClaimRefusal> {
    // The item must exist in the content and be one that lies in a slot.
    let def = wallet.items.get(given.item).ok_or(ClaimRefusal::Unusable)?;
    if def.is_pseudo() {
        return Err(ClaimRefusal::Unusable);
    }
    let item = ItemInstance {
        serial: BOX_DRAFT_SERIAL,
        ..given
    }
    .to_row()
    .map_err(|_| ClaimRefusal::Unusable)?;
    let price = Some(price)
        .filter(|price| *price >= 0)
        .and_then(i64::checked_neg)
        .ok_or(ClaimRefusal::Failed)?;
    let txn = plan(
        wallet.inventory,
        wallet.gold,
        wallet.items,
        wallet.limits,
        TxnRequest {
            id: TxnId::DRAFT,
            character,
            action: TxnAction::Exchange(Exchange {
                // Nothing into the bags: the item waits in the box.
                receive: Vec::new(),
                give: Vec::new(),
                gold_delta: price,
                reason: REASON,
                counterpart: Counterpart::None,
            }),
        },
    )
    .map_err(|error| match error {
        TxnError::NotEnoughGold => ClaimRefusal::NotEnoughGold,
        error => {
            tracing::error!(
                character_id = character.0,
                kept = entry.id,
                %error,
                "a claim of a kept item was refused by the item core"
            );
            ClaimRefusal::Failed
        }
    })?;
    Ok(txn.with_recovery(RecoveryWrite::Claim {
        id: entry.id,
        kept_since: since,
        item: Box::new(item),
    }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use ro_content::{Item, ItemDef, ItemRecovery, ItemServiceTable};
    use ro_db::{RecoverableItem, RecoverableSource};
    use ro_protocol::enums::ItemFlag;
    use ro_util::{Gold, ItemId, ItemSerial};

    use super::{
        LISTED, LOST_PRICE_FACTOR, MONTH_STARTS_ON, ReclaimTerms, RecoveryCalendar, THROWN_PRICE,
        lost, reclaim_terms, sold, thrown,
    };
    use crate::item::ItemInstance;
    use crate::server_zone::ServerZone;

    fn def(buy_price: i64) -> ItemDef {
        def_counted(buy_price, 0)
    }

    /// A stackable item (`countable` 1): arrows, potions, fish.
    fn stackable() -> ItemDef {
        def_counted(10, 1)
    }

    fn def_counted(buy_price: i64, countable: i32) -> ItemDef {
        let mut def = ItemDef::from_item(Item {
            item_id: ItemId(120_010_041),
            extension_number: 0,
            name: String::new(),
            kind: 0,
            slot: 0,
            race_code: 0,
            class_code: 0,
            required_level: 0,
            weight: 1,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 100,
            countable,
        });
        def.buy_price = Gold(buy_price);
        def
    }

    fn sword() -> ItemInstance {
        ItemInstance::plain(ItemSerial(9), ItemId(120_010_041), 1, 100)
    }

    #[test]
    fn a_sold_line_is_kept_with_its_pieces_and_bought_back_for_what_it_paid() {
        let kept = sold(&sword(), &def(3_000), 1, 160).unwrap();
        assert_eq!(kept.source, RecoverableSource::Sold);
        assert_eq!(
            (kept.item.serial, kept.item.item_id, kept.item.amount),
            (9, 120_010_041, 1)
        );
        assert_eq!((kept.sale_price, kept.price), (160, 160));
    }

    /// F 31073: stackable items (arrows, potions, fish) cannot be recovered, so a sale or a loss never keeps one.
    #[test]
    fn a_stackable_sale_is_not_kept() {
        let potions = ItemInstance::plain(ItemSerial(4), ItemId(389_010_000), 10, 0);
        assert!(
            sold(&potions, &def(10), 4, 160).is_some(),
            "vacuum guard: the same pieces of a single item are kept"
        );
        assert!(sold(&potions, &stackable(), 4, 160).is_none());
        assert!(
            sold(&potions, &stackable(), 10, 400).is_none(),
            "nor a whole stack"
        );
        assert!(lost(&potions, &stackable(), Gold(2_100_000_000)).is_none());
    }

    /// K412 (1): a thrown-away item is kept whole and bought back for a flat 1,000,000 gold.
    #[test]
    fn a_thrown_away_item_is_kept_at_one_million() {
        assert_eq!(THROWN_PRICE, Gold(1_000_000));
        let kept = thrown(&sword(), &def(3_000)).unwrap();
        assert_eq!(kept.source, RecoverableSource::ThrownAway);
        assert_eq!(
            (kept.item.serial, kept.item.item_id, kept.item.amount),
            (9, 120_010_041, 1)
        );
        assert_eq!((kept.sale_price, kept.price), (0, 1_000_000));
        // The same whatever the item is worth.
        assert_eq!(thrown(&sword(), &def(0)).unwrap().price, 1_000_000);
    }

    /// F 31073 and K412 (1): a stackable, a test-shop item and an item with an end are never kept.
    #[test]
    fn a_thrown_away_stackable_is_not_kept() {
        let potions = ItemInstance::plain(ItemSerial(4), ItemId(389_010_000), 10, 0);
        assert!(thrown(&potions, &def(10)).is_some(), "vacuum guard");
        assert!(thrown(&potions, &stackable()).is_none());
        let marked = ItemInstance {
            is_test_shop_item: true,
            ..sword()
        };
        assert!(thrown(&marked, &def(1)).is_none());
        let ending = ItemInstance {
            expires_at: Some(jiff::Timestamp::from_second(1_900_000_000).unwrap()),
            ..sword()
        };
        assert!(thrown(&ending, &def(1)).is_none());
    }

    #[test]
    fn a_lost_item_costs_thirty_times_its_buy_price_at_most_the_cap() {
        assert_eq!(LOST_PRICE_FACTOR, 30);
        let kept = lost(&sword(), &def(3_000), Gold(2_100_000_000)).unwrap();
        assert_eq!(kept.source, RecoverableSource::LostInUpgrade);
        assert_eq!((kept.sale_price, kept.price), (0, 90_000));
        assert_eq!(
            lost(&sword(), &def(3_000), Gold(50_000)).unwrap().price,
            50_000
        );
        assert_eq!(
            lost(&sword(), &def(i64::MAX), Gold(70_000)).unwrap().price,
            70_000
        );
        assert_eq!(lost(&sword(), &def(0), Gold(70_000)).unwrap().price, 0);
    }

    #[test]
    fn a_test_shop_item_and_an_item_with_an_end_are_never_kept() {
        let marked = ItemInstance {
            is_test_shop_item: true,
            ..sword()
        };
        assert!(sold(&sword(), &def(1), 1, 10).is_some(), "vacuum guard");
        assert!(sold(&marked, &def(1), 1, 10).is_none());
        assert!(lost(&marked, &def(1), Gold(10)).is_none());
        let ending = ItemInstance {
            expires_at: Some(jiff::Timestamp::from_second(1_900_000_000).unwrap()),
            ..sword()
        };
        assert!(sold(&ending, &def(1), 1, 10).is_none());
        assert!(sold(&sword(), &def(1), 0, 10).is_none());
        assert!(sold(&sword(), &def(1), 1, -1).is_none());
    }

    fn utc(text: &str) -> jiff::Timestamp {
        text.parse().unwrap()
    }

    /// F 31073: the last 100 items; the list starts again on the first day of each month.
    #[test]
    fn the_list_holds_one_hundred_items_and_starts_again_on_the_first() {
        assert_eq!(LISTED, 100);
        assert_eq!(MONTH_STARTS_ON, 1);
    }

    /// The month begins at the daily reset of the game day dated the first (22:00 Turkish time = 19:00 UTC on
    /// the first), the boundary of the month of points and the ranking season.
    #[test]
    fn a_row_of_last_month_is_not_served_after_the_first() {
        let calendar = RecoveryCalendar::default();
        let january = Some(utc("2027-01-01T19:00:00Z"));
        for now in [
            "2027-01-01T19:00:00Z",
            "2027-01-02T00:00:00Z",
            "2027-01-15T12:00:00Z",
            "2027-01-31T23:59:59Z",
            "2027-02-01T18:59:59Z",
        ] {
            assert_eq!(calendar.served_since(utc(now)), january, "{now}");
        }
        // Before the reset of the first, December is still served.
        assert_eq!(
            calendar.served_since(utc("2027-01-01T18:59:59Z")),
            Some(utc("2026-12-01T19:00:00Z"))
        );
        // A month of 28 days ends on its last day's reset.
        assert_eq!(
            calendar.served_since(utc("2027-03-01T19:00:00Z")),
            Some(utc("2027-03-01T19:00:00Z"))
        );
        assert_eq!(
            calendar.served_since(utc("2027-03-01T18:00:00Z")),
            Some(utc("2027-02-01T19:00:00Z"))
        );
    }

    #[test]
    fn the_month_follows_the_reset_minute_and_the_zone() {
        // Midnight UTC resets in a UTC server: the month begins at midnight of the first.
        let utc_server = RecoveryCalendar {
            reset_minute_utc: 0,
            zone: ServerZone::from_hours(0).unwrap(),
        };
        assert_eq!(
            utc_server.served_since(utc("2027-01-01T00:00:00Z")),
            Some(utc("2027-01-01T00:00:00Z"))
        );
        assert_eq!(
            utc_server.served_since(utc("2026-12-31T23:59:59Z")),
            Some(utc("2026-12-01T00:00:00Z"))
        );
    }

    /// The build's one recovery row (K341 (3)): 121210047 soulbound back as 121210046 for 50,000 gold.
    fn services() -> ItemServiceTable {
        let row = ItemRecovery {
            asset: "/Game/Test/ItemRecoverModule/SoulBound.SoulBound".to_owned(),
            item: ItemId(121_210_047),
            flag: ItemFlag::ItemFlagSoulbound,
            recovered: ItemId(121_210_046),
            recovered_flag: ItemFlag::ItemFlagNone,
            price: Gold(50_000),
            needs_premium: false,
        };
        ItemServiceTable::new(Vec::new(), vec![row], Vec::new()).unwrap()
    }

    /// A kept row of `item` with `flag` from `source`.
    fn row(item: i32, flag: ItemFlag, source: RecoverableSource) -> RecoverableItem {
        let held = ItemInstance {
            flag,
            ..ItemInstance::plain(ItemSerial(9), ItemId(item), 1, 100)
        };
        let mut kept = lost(&held, &def(10), Gold(2_100_000_000)).unwrap();
        kept.source = source;
        RecoverableItem {
            id: 6,
            kept,
            kept_at: jiff::Timestamp::from_second(1_800_000_000).unwrap(),
            claimed_at: None,
        }
    }

    #[test]
    fn only_a_lost_item_with_a_recovery_row_of_its_flag_has_reclaim_terms() {
        let services = services();
        let soulbound = ItemFlag::ItemFlagSoulbound;
        assert_eq!(
            reclaim_terms(
                &services,
                &row(121_210_047, soulbound, RecoverableSource::LostInUpgrade)
            ),
            Some(ReclaimTerms {
                item: ItemId(121_210_047),
                flag: soulbound,
                recovered: ItemId(121_210_046),
                recovered_flag: ItemFlag::ItemFlagNone,
                fee: Gold(50_000),
                needs_premium: false,
            }),
            "vacuum guard: the row's terms"
        );
        for (what, entry) in [
            (
                "no recovery row",
                row(120_010_041, soulbound, RecoverableSource::LostInUpgrade),
            ),
            (
                "another flag",
                row(
                    121_210_047,
                    ItemFlag::ItemFlagNone,
                    RecoverableSource::LostInUpgrade,
                ),
            ),
            (
                "sold, not lost",
                row(121_210_047, soulbound, RecoverableSource::Sold),
            ),
        ] {
            assert_eq!(reclaim_terms(&services, &entry), None, "{what}");
        }
    }
}
