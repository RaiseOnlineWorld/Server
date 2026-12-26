//! Item recovery and the Gift of Reclamation (K319; `docs/data/tables/recoverable_item.md`): what a character
//! sold to an NPC or lost in a failed upgrade is kept, and can be bought back once.
//!
//! **Keeping.** A sale ([`crate::shop::sell`]) keeps every line it sells, a failed anvil or accessory upgrade
//! ([`crate::upgrade::Attempt::transaction`]) the item it destroys: [`sold`] and [`lost`] make the row, the item
//! transaction writes it in the same database transaction as the removal (`ro_db::RecoveryWrite::Keep`). Nothing
//! is kept in memory (K171): a window's list is read when it asks (`ro_db::RecoverableItems::kept`, with
//! [`kept_after`] and [`LISTED`]).
//!
//! **Claiming.** [`claim`] plans one Exchange that gives the kept item back (a new serial, everything else as it
//! was) and takes its price; it is refused when the row is claimed already, too old, not affordable or the bag
//! has no room. The transaction carries `ro_db::RecoveryWrite::Claim`: the database marks the row in the same
//! transaction and refuses the whole of it when the row was claimed meanwhile, so a row is bought back once
//! (spec 11.4). An unknown commit outcome follows the item core's path (K145: the player is disconnected and the
//! next entry loads what the database decided).
//!
//! **Guessed** (R-PROTO-10, `docs/phase-8/guessed-values.md`): the prices ([`sold`]: what the sale paid;
//! [`lost`]: [`LOST_PRICE_FACTOR`] times the item's `BuyPrice`), [`KEPT_FOR`] and [`LISTED`].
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
//! [`ReclaimTerms`] in the [`ClaimOrder`], which [`reclaim`] plans: the same Exchange and once-only mark as a
//! buy, with the asset's fee and item. A lost row without terms is never claimed ([`claim`]).

use jiff::{SignedDuration, Timestamp};
use ro_content::{ItemDef, ItemRecovery, ItemServiceTable, ItemTable};
use ro_db::{KeptItem, RecoverableItem, RecoverableSource, RecoveryWrite};
use ro_protocol::enums::ItemFlag;
use ro_util::{CharacterId, Gold, ItemId};

use crate::item::{
    Counterpart, EconomyReason, Exchange, Inventory, ItemInstance, ItemTxn, NewItem, Receive,
    TxnAction, TxnError, TxnId, TxnLimits, TxnRequest, plan,
};

/// How long a kept item can be claimed (guessed: a player who plays every week finds it).
pub const KEPT_FOR: SignedDuration = SignedDuration::from_hours(7 * 24);

/// How many items of one source a window lists, newest first (guessed).
pub const LISTED: i64 = 50;

/// A lost item costs its `BuyPrice` times this per piece (guessed: HDKO's buy-back of a destroyed item,
/// `Upc::RepurchasePrice`, inspiration only).
pub const LOST_PRICE_FACTOR: i64 = 30;

/// The economy reason of a claim.
pub const REASON: EconomyReason = EconomyReason::ItemRecovery;

/// The oldest time still served at `now` (exclusive): a row kept at it or before is too old. `None` only
/// for a clock outside the range of a timestamp.
pub fn kept_after(now: Timestamp) -> Option<Timestamp> {
    now.checked_sub(KEPT_FOR).ok()
}

/// The row of `pieces` pieces of `held` sold for `paid` gold; bought back for the same gold. `None` for what
/// is never kept: a test-shop item (K59), an item with an end, no piece, a negative price, or an item whose
/// values do not fit a row.
pub fn sold(held: &ItemInstance, pieces: u32, paid: i64) -> Option<KeptItem> {
    if !is_kept(held) || pieces == 0 || paid < 0 {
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
    if !is_kept(held) {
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

/// Whether an item may be kept at all.
fn is_kept(held: &ItemInstance) -> bool {
    !held.is_test_shop_item && held.expires_at.is_none() && held.amount > 0
}

/// Why a claim is refused. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimRefusal {
    /// The player may not act now: dead, stunned, busy, on its way to another zone or leaving.
    Busy,
    /// The database refused the transaction: the row was claimed meanwhile, or what it expected of the
    /// inventory and the gold no longer held.
    NotCommitted,
    /// No row of this number is kept for the character and still served.
    NotKept,
    /// The row was claimed already.
    Claimed,
    /// The row was kept longer ago than [`KEPT_FOR`].
    TooOld,
    /// The gold does not cover the price.
    NotEnoughGold,
    /// The bag has no room or the weight would pass the maximum.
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

/// The Exchange that gives the sold item `entry` back to `character` at `now` and takes its price, read
/// against the character's `inventory` and `gold` (read-only). A lost row is reclaimed only on its recovery
/// row's terms ([`reclaim`], K341 (3)): here it is [`ClaimRefusal::NotKept`].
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
    now: Timestamp,
) -> Result<ItemTxn, ClaimRefusal> {
    if entry.kept.source == RecoverableSource::LostInUpgrade {
        return Err(ClaimRefusal::NotKept);
    }
    let (held, kept_after) = claimable(entry, now)?;
    let wallet = Wallet {
        inventory,
        gold,
        items,
        limits,
    };
    give_back(
        &wallet,
        character,
        entry,
        held,
        entry.kept.price,
        kept_after,
    )
}

/// The Exchange of the reclaim of the lost row `entry` by `character` on `terms` (K341 (3)): the asset's
/// `RecoveredItemID` with its flag comes back (everything else as the lost item was, as the GM page's
/// recovery keeps it) for the asset's fee, with the same once-only mark as a buy. `premium`: whether the
/// player has an active premium now. Read-only.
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
    now: Timestamp,
) -> Result<ItemTxn, ClaimRefusal> {
    let (held, kept_after) = claimable(entry, now)?;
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
    give_back(&wallet, character, entry, given, terms.fee.0, kept_after)
}

/// What a claim is planned against (read-only).
struct Wallet<'a> {
    inventory: &'a Inventory,
    gold: Gold,
    items: &'a ItemTable,
    limits: &'a TxnLimits,
}

/// The kept item of `entry` and the oldest time served at `now`, when the row can be claimed at all.
fn claimable(
    entry: &RecoverableItem,
    now: Timestamp,
) -> Result<(ItemInstance, Timestamp), ClaimRefusal> {
    if entry.claimed_at.is_some() {
        return Err(ClaimRefusal::Claimed);
    }
    let kept_after = kept_after(now).ok_or(ClaimRefusal::Failed)?;
    if entry.kept_at <= kept_after {
        return Err(ClaimRefusal::TooOld);
    }
    let held = ItemInstance::from_row(&entry.kept.item).map_err(|_| ClaimRefusal::Unusable)?;
    if !is_kept(&held) {
        return Err(ClaimRefusal::Unusable);
    }
    Ok((held, kept_after))
}

/// The Exchange that gives `given` to `character` for `price` gold and marks `entry` claimed.
fn give_back(
    wallet: &Wallet<'_>,
    character: CharacterId,
    entry: &RecoverableItem,
    given: ItemInstance,
    price: i64,
    kept_after: Timestamp,
) -> Result<ItemTxn, ClaimRefusal> {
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
                receive: vec![Receive::New(NewItem::from(given))],
                give: Vec::new(),
                gold_delta: price,
                reason: REASON,
                counterpart: Counterpart::None,
            }),
        },
    )
    .map_err(|error| match error {
        TxnError::NotEnoughGold => ClaimRefusal::NotEnoughGold,
        TxnError::NoRoom | TxnError::Overweight | TxnError::StackOverflow => ClaimRefusal::NoRoom,
        TxnError::UnknownItem(_) | TxnError::PseudoItem(_) => ClaimRefusal::Unusable,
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
        kept_after,
    }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use ro_content::{Item, ItemDef, ItemRecovery, ItemServiceTable};
    use ro_db::{RecoverableItem, RecoverableSource};
    use ro_protocol::enums::ItemFlag;
    use ro_util::{Gold, ItemId, ItemSerial};

    use super::{KEPT_FOR, LOST_PRICE_FACTOR, ReclaimTerms, kept_after, lost, reclaim_terms, sold};
    use crate::item::ItemInstance;

    fn def(buy_price: i64) -> ItemDef {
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
            countable: 0,
        });
        def.buy_price = Gold(buy_price);
        def
    }

    fn sword() -> ItemInstance {
        ItemInstance::plain(ItemSerial(9), ItemId(120_010_041), 1, 100)
    }

    #[test]
    fn a_sold_line_is_kept_with_its_pieces_and_bought_back_for_what_it_paid() {
        let stack = ItemInstance::plain(ItemSerial(4), ItemId(389_010_000), 10, 0);
        let kept = sold(&stack, 4, 160).unwrap();
        assert_eq!(kept.source, RecoverableSource::Sold);
        assert_eq!(
            (kept.item.serial, kept.item.item_id, kept.item.amount),
            (4, 389_010_000, 4)
        );
        assert_eq!((kept.sale_price, kept.price), (160, 160));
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
        assert!(sold(&sword(), 1, 10).is_some(), "vacuum guard");
        assert!(sold(&marked, 1, 10).is_none());
        assert!(lost(&marked, &def(1), Gold(10)).is_none());
        let ending = ItemInstance {
            expires_at: Some(jiff::Timestamp::from_second(1_900_000_000).unwrap()),
            ..sword()
        };
        assert!(sold(&ending, 1, 10).is_none());
        assert!(sold(&sword(), 0, 10).is_none());
        assert!(sold(&sword(), 1, -1).is_none());
    }

    #[test]
    fn an_item_is_served_for_seven_days() {
        let now = jiff::Timestamp::from_second(1_800_000_000).unwrap();
        assert_eq!(KEPT_FOR.as_secs(), 604_800);
        assert_eq!(
            kept_after(now),
            Some(jiff::Timestamp::from_second(1_800_000_000 - 604_800).unwrap())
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
