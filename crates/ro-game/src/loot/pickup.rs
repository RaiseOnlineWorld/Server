//! The pick-up of a box entry (plan Phase 3 Task 30; D-1, D-2, spec §11.4): `LootItem(slot)` of the
//! box the player opened last (`TryToLootBox`) becomes one Exchange with the ground
//! (`Counterpart::Ground`), planned here from the entry's lean contents:
//!
//! - an item: a new item ([`Receive::New`], its serial drawn when the instance applies the
//!   transaction, K58) of `EGiveItemType::MonsterDrop`; the server picks the slot (a stack of the
//!   item first), so a full inventory or the weight refuses it (`LootNoRoom`);
//! - the gold with every bonus of the player ([`gold_of`]): a gold credit of
//!   `EGoldLossType::NpcDrop` within `GoldCarryCap` (refused, never clamped). A gold entry of 0 pieces (the generator pushes it, `fpl` §5.3) is taken without a
//!   transaction: nothing changes hands.
//!
//! Nothing changes until the commit (lock first, apply after commit): the entry is held by the
//! pick-up meanwhile ([`super::container::EntryState::Claimed`]), so two players cannot take it in
//! one tick, a refused commit offers it again and an unknown outcome takes it for good (K145).

use jiff::{SignedDuration, Timestamp};
use ro_content::{Content, Expiration};
use ro_protocol::enums::{EGiveItemType, EGoldLossType, ELootErrorCodes};
use ro_util::{Gold, ItemId};

use super::DropEntry;
use crate::item::{
    Counterpart, EconomyReason, Exchange, ItemTxn, NewItem, Receive, TxnAction, TxnError, TxnId,
    TxnLimits, TxnRequest, plan,
};
use crate::player::{Player, RuneSlot};

/// Seconds in a minute (an expiry stored in minutes, E-8).
const SECONDS_PER_MINUTE: i64 = 60;

/// Why a loot request was refused; nothing changed. The client's `ELootErrorCodes` names it
/// ([`Self::code`]): the code travels in `ServerLootItemGet`'s `LotStatus`, a Blueprint function
/// that never reaches the wire (G-P3-38), and `LootError`'s text is not resolved (G-P3-35), so a
/// refusal is logged and answered with nothing (registered).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LootRefusal {
    /// The player is dead.
    #[error("the player is dead")]
    Dead,
    /// The reference names no loot box of the instance.
    #[error("no such loot box")]
    UnknownBox,
    /// The box is beyond the loot range (`LootRangeCm`, K159).
    #[error("the box is beyond the loot range")]
    TooFar,
    /// A magic loot of a player who wears no item that loots by magic (Phase 4 Task 31,
    /// [`super::magic`]).
    #[error("the player wears no magic looter")]
    NoMagicLooter,
    /// A magic loot of a box beyond `udp.magic_loot.range_cm` (Phase 4 Task 31).
    #[error("the box is beyond the magic loot range")]
    BeyondMagicRange,
    /// A box a magic loot was served from already (Phase 4 Task 35).
    #[error("the box was looted by magic already")]
    MagicOpened,
    /// The player may not loot the box (yet).
    #[error("the player may not loot the box")]
    NotEligible,
    /// `LootItem` without an open box.
    #[error("no box is open")]
    NoOpenBox,
    /// The slot names no entry.
    #[error("no entry at the slot")]
    NoSuchSlot,
    /// The entry was taken or another pick-up holds it.
    #[error("the entry is taken")]
    Taken,
    /// No room: a full inventory, the weight or the stack maximum.
    #[error("no room for the item")]
    NoRoom,
    /// The gold would pass the carry cap.
    #[error("the gold carry cap would be passed")]
    GoldCap,
    /// The planner refused the item for another reason (an unknown, unreachable or pseudo item: a
    /// content fault).
    #[error("the item cannot be received: {0}")]
    Item(TxnError),
}

impl LootRefusal {
    /// The key of the `LootError` text (a Blueprint-style literal without a namespace) and the text the player
    /// reads (K404 (2): our own short texts, `guessed`; no recording holds an official one).
    pub fn text(self) -> (&'static str, &'static str) {
        match self {
            Self::NoRoom => ("LootNoRoom", "There is no room for this item."),
            Self::GoldCap => ("LootGoldCap", "You cannot carry more gold."),
            Self::Taken => ("LootTaken", "This item was taken already."),
            Self::NotEligible => ("LootNotYours", "You may not take this item yet."),
            Self::TooFar | Self::BeyondMagicRange => ("LootTooFar", "The box is too far away."),
            Self::Dead => ("LootDead", "You cannot loot while dead."),
            Self::NoMagicLooter => ("LootNoMagicLooter", "You wear no magic looter."),
            Self::UnknownBox
            | Self::MagicOpened
            | Self::NoOpenBox
            | Self::NoSuchSlot
            | Self::Item(_) => ("LootFailed", "The item could not be taken."),
        }
    }

    /// The client's code of the refusal (`ELootErrorCodes`): `LootNoRoom` for no room, `LootError`
    /// for everything else; the party outcome codes are `party::share`'s (`Receiver::code`, and the gold split's
    /// behind the build flag `party-gold-outcome`, P9-410).
    pub fn code(self) -> ELootErrorCodes {
        match self {
            Self::NoRoom => ELootErrorCodes::LootNoRoom,
            _ => ELootErrorCodes::LootError,
        }
    }
}

/// The expiry of an item picked up at `now` from the stored number `expiration` (E-8): never,
/// minutes after the pick-up, or a Unix time in seconds.
fn expires_at(expiration: i32, now: Timestamp) -> Option<Timestamp> {
    expiry_of(Expiration::from_stored(expiration)?, now)
}

/// The expiry of an item received at `now`.
pub(crate) fn expiry_of(expiration: Expiration, now: Timestamp) -> Option<Timestamp> {
    match expiration {
        Expiration::Never => None,
        Expiration::Minutes(m) => {
            let seconds = i64::from(m).saturating_mul(SECONDS_PER_MINUTE);
            now.checked_add(SignedDuration::from_secs(seconds)).ok()
        }
        Expiration::UnixSeconds(s) => Timestamp::from_second(i64::from(s)).ok(),
    }
}

/// The duration a received item gets: `duration` as dropped, or the item row's when it is 0 (the
/// generator's record carries a duration only after a group pick, `fpl` §5.3). Observed: the
/// official session's `Bone Crusher (+2)` entry showed 0 in its box and arrived with 7500, its
/// row's (`udp-loot.jsonl`; fix round 1, review I-1). An item the content does not hold keeps 0
/// (the plan refuses it).
pub fn received_duration(content: &Content, item: ItemId, duration: i32) -> i32 {
    if duration != 0 {
        return duration;
    }
    content.items.get(item).map_or(0, |def| def.item.duration)
}

/// The item a box entry gives (lean contents to an item request): its pieces, duration (the row's
/// when the entry has none, [`received_duration`]), flag, expiry and the rune slots the generator
/// opened.
pub fn new_item(entry: &DropEntry, content: &Content, now: Timestamp) -> Option<NewItem> {
    let amount = u32::try_from(entry.count).ok().filter(|n| *n > 0)?;
    let duration = received_duration(content, entry.item, entry.duration);
    let mut item = NewItem::plain(entry.item, amount, duration);
    item.flag = entry.flag;
    item.expires_at = expires_at(entry.expiration, now);
    for (slot, rune) in item.runes.iter_mut().zip(entry.runes) {
        *slot = RuneSlot {
            is_empty: rune.is_empty,
            is_open: rune.is_open,
            kind: rune.kind,
            ..RuneSlot::default()
        };
    }
    Some(item)
}

/// The Exchange of `player`'s pick-up of `entry` at `now`; `None` for a gold entry of 0 pieces,
/// which is taken without one.
///
/// # Errors
/// [`LootRefusal::NoRoom`], [`LootRefusal::GoldCap`], [`LootRefusal::Item`].
pub fn plan_take(
    player: &Player,
    entry: &DropEntry,
    content: &Content,
    now: Timestamp,
) -> Result<Option<ItemTxn>, LootRefusal> {
    let (receive, gold_delta, reason) = if entry.is_gold() {
        if entry.count <= 0 {
            return Ok(None);
        }
        (
            Vec::new(),
            gold_of(player, entry, content).0,
            EconomyReason::Gold(EGoldLossType::NpcDrop),
        )
    } else {
        let item = new_item(entry, content, now).ok_or(LootRefusal::Item(TxnError::ZeroCount))?;
        (
            vec![Receive::New(item)],
            0,
            EconomyReason::ItemGain(EGiveItemType::MonsterDrop),
        )
    };
    plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, content.mechanics.gold_carry_cap()),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Exchange(Exchange {
                receive,
                give: Vec::new(),
                gold_delta,
                reason,
                counterpart: Counterpart::Ground,
            }),
        },
    )
    .map(Some)
    .map_err(|error| match error {
        TxnError::NoRoom
        | TxnError::Overweight
        | TxnError::StackOverflow
        | TxnError::SlotLocked(_) => LootRefusal::NoRoom,
        TxnError::GoldCap => LootRefusal::GoldCap,
        other => LootRefusal::Item(other),
    })
}

/// The gold an entry credits `player` (0 for an item): its pieces with every bonus of the player
/// ([`Player::loot_gold`]; `0x1457CAC60`, called by the pick-up `0x1455CCC30`). The box shows its pieces.
pub fn gold_of(player: &Player, entry: &DropEntry, content: &Content) -> Gold {
    if entry.is_gold() {
        player.loot_gold(i64::from(entry.count), content)
    } else {
        Gold(0)
    }
}
