//! Opening a chest item (the roadmap's "chest lots"; plan Phase 3 Task 30, study S16): the c2s
//! `Server_ExchangeItemRun(pTargetNpc, RequiredItemID, RequiredSlot)` on the controller's
//! `SocialSystemComponent` (R3-04 read its shape live) becomes one Exchange that destroys one
//! piece of the chest and creates the rewards its `content.exchange_reward` lots give (K55, K56).
//! Not part of the monster generator: the lot chances are `exchange_reward.md`'s design (guessed).
//!
//! **The roll** ([`roll_lot`], K294: "a chest always gives exactly one item"): every active lot with a
//! chance, of the player's nation and level range, and with a member when it names a group, takes
//! part (`exchange_reward.md` 2d step 1); a chest with none is refused and kept (step 2,
//! [`TxnError::NoCandidate`]). Exactly one of them is given, chosen in proportion to
//! [`ChestLot::opening_weight`]: its weight, or one equal-weight outcome for a lot with a chance in
//! basis points (the K172 placeholder of every copied `RATE_INFO_EXCHANGE` row; each row is one outcome
//! of the client's wheel, `docs/phase-4/re-fortune-teller-exchange.md`). A group lot gives one member
//! of its group, chosen in proportion to the members' weights. The draws come from a stream seeded
//! from the instance's injected RNG (R-ARCH-8).
//!
//! **The room first** (fix round 1 of the task review, m-9; registered): before any draw the opening
//! checks the room of the chest's largest reward set ([`largest_rewards`]) and is refused without a
//! roll when it does not fit, so the room a player keeps never filters the rolled rewards; the seed
//! of the roll is drawn only then. A rolled item without a duration gets its row's
//! ([`super::pickup::received_duration`]). A reward of an item that counts its uses in its duration is one
//! piece with as many uses as the row has pieces ([`ro_content::reward_pieces`], guessed).
//! A reward whose `item_expiration` counts minutes (`exchange_reward.md`, verified: below 10,000,000)
//! ends that many minutes after the opening's time, as a picked-up item's does
//! ([`super::pickup::expiry_of`]); a Unix time is kept (P9-302).
//!
//! **A protected chest** is refused and kept (K198 (2)); nothing is drawn, and the player is told.
//!
//! **The answer** (`docs/phase-4/re-fortune-teller-exchange.md`): the client's wheel waits for
//! `Client_ExchangeItemRunResult(ResultCode, ExchangeItemGroup)` without a timeout, so every request is
//! answered ([`exchange_group`], the instance's `loot::requests`): 0 and the won lot once the opening
//! committed, the refusal's [`ChestResult`] and an empty group on every refusal (RE8-14's codes; which
//! refusal is which is our mapping), without a chat line: the client shows its own text. The
//! inventory change goes out as the whole inventory, with a record of its own for a used-up chest
//! (`TxnNotice::Changed`, guessed).

use jiff::Timestamp;
use ro_content::{ChestLot, ChestTable, Content, DropReward, Expiration, Nation, reward_pieces};
use ro_protocol::enums::{EGiveItemType, EItemDeleteOperationType};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::ExchangeItemGroup;
use ro_protocol::{FString, facts};
use ro_util::ItemId;

use super::pickup::expiry_of;
use crate::item::protection::is_protected;
use crate::item::weight::weight_of;
use crate::item::{
    Container, Counterpart, EconomyReason, Exchange, Give, ItemTxn, NewItem, Receive, SlotRef,
    TxnAction, TxnError, TxnId, TxnLimits, TxnRequest, plan,
};
use crate::player::Player;
use crate::random_stream::FRandomStream;
use crate::zone::channel_info::fact_u8;

/// The outcome of a chest opening as `Client_ExchangeItemRunResult.ResultCode` tells it: the four texts of
/// the client's `WBP_ExchangeItem.ExchangeResult` (RE8-14, verified from the bytecode; catalog facts
/// `udp.exchange_item.result.*`). Which refusal of ours is which ([`ChestResult::of_refusal`]) is our own
/// mapping (`guessed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChestResult {
    /// The opening was done: the slot is cleared and the reward shown.
    Success,
    /// The player is busy or dead.
    BusyOrDead,
    /// The bag is full or the weight would be passed.
    BagFullOrWeight,
    /// The items do not match: every other refusal.
    Mismatch,
    /// The item named is no chest (it has no exchange group): code 4, which the client shows with the text
    /// of [`Self::Mismatch`] (official answer to an equipment piece, recording of 2026-12-25, P11-053).
    NotAChest,
}

impl ChestResult {
    /// The byte on the wire.
    pub const fn code(self) -> u8 {
        fact_u8(match self {
            Self::Success => facts::UDP_EXCHANGE_ITEM_RESULT_DONE,
            Self::BusyOrDead => facts::UDP_EXCHANGE_ITEM_RESULT_BUSY_OR_DEAD,
            Self::BagFullOrWeight => facts::UDP_EXCHANGE_ITEM_RESULT_BAG_FULL_OR_WEIGHT,
            Self::Mismatch => facts::UDP_EXCHANGE_ITEM_RESULT_MATERIALS_MISMATCH,
            Self::NotAChest => facts::UDP_EXCHANGE_ITEM_RESULT_NOT_A_CHEST,
        })
    }

    /// The result of a refusal of the opening's plan: a full bag and the weight are
    /// [`Self::BagFullOrWeight`] (code 2, official on 2026-12-25), an item without an exchange group
    /// [`Self::NotAChest`] (code 4, official on 2026-12-25), a stack a pending exchange holds is
    /// [`Self::BusyOrDead`], every other refusal [`Self::Mismatch`] (these two `guessed`).
    pub const fn of_refusal(error: TxnError) -> Self {
        match error {
            TxnError::NoRoom | TxnError::Overweight => Self::BagFullOrWeight,
            TxnError::NotAChest(_) => Self::NotAChest,
            TxnError::SlotLocked(_) => Self::BusyOrDead,
            _ => Self::Mismatch,
        }
    }
}
/// The scale of `EXCHANGE_ITEM_GROUP.Droprate` the server fills: the won lot's share of the opening
/// in ten-thousandths (guessed; `RATE_INFO_EXCHANGE` has no column of its own).
const DROPRATE_SCALE: u64 = 10_000;
/// The pieces of an item lot without a count.
const ONE_PIECE: u32 = 1;
/// The chest piece an opening takes.
const CHEST_PIECES: u32 = 1;

/// What the player is, as a lot's conditions read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opener {
    /// The player's nation.
    pub nation: Nation,
    /// The player's level.
    pub level: u16,
}

/// Whether `lot` takes part in an opening by `opener` (`exchange_reward.md` 2d step 1): active
/// with a chance, of the opener's nation and level, and with at least one member when it names a
/// group (a lot of an empty group never counts as filled). A lot of an item the client cannot look up
/// never takes part: no instance of one may be made (item.md decision 6), so its roll would refuse the
/// whole opening after the draw. The build has one, `Exalted Ruby Axe (+1)`, in three chests.
fn takes_part(lot: &ChestLot, content: &Content, opener: Opener) -> bool {
    lot.opening_weight().is_some()
        && (lot.nation == Nation::All || lot.nation == opener.nation)
        && (lot.level_minimum == 0 || opener.level >= lot.level_minimum)
        && (lot.level_maximum == 0 || opener.level <= lot.level_maximum)
        && match lot.reward {
            DropReward::Item(item) => content.items.is_reachable(item),
            DropReward::Group(group) => {
                let members = content.chests.group(group);
                members.is_some_and(|m| !m.is_empty())
            }
        }
}

/// A weighted choice among `weights` (each at least 1): the index drawn by `RandRange(1, sum)`.
fn weighted(weights: &[u32], stream: &mut FRandomStream) -> Option<usize> {
    let sum: u64 = weights.iter().map(|w| u64::from(*w)).sum();
    let top = i32::try_from(sum).ok().filter(|s| *s > 0)?;
    let mut roll = i64::from(stream.rand_range(1, top));
    for (i, w) in weights.iter().enumerate() {
        roll -= i64::from(*w);
        if roll <= 0 {
            return Some(i);
        }
    }
    None
}

/// The item a lot (or its group's drawn member) gives, received at `now`.
fn reward(
    lot: &ChestLot,
    table: &ChestTable,
    now: Timestamp,
    stream: &mut FRandomStream,
) -> Option<NewItem> {
    match lot.reward {
        DropReward::Item(item) => {
            let mut new = NewItem::plain(
                item,
                lot.count.unwrap_or(ONE_PIECE),
                lot.duration.unwrap_or(0),
            );
            new.flag = lot.item_flag;
            new.expires_at = lot
                .expiration
                .and_then(|expiration| expiry_of(expiration, now));
            Some(new)
        }
        DropReward::Group(group) => {
            let members = table.group(group)?;
            let weights: Vec<u32> = members.iter().map(|m| m.weight).collect();
            let m = members.get(weighted(&weights, stream)?)?;
            let mut new = NewItem::plain(m.item, m.amount, m.duration);
            new.flag = lot.item_flag;
            new.expires_at = expiry_of(m.expiration, now);
            Some(new)
        }
    }
}

/// The chat line of a chest the opening refused for any reason but a full bag, the weight and a
/// protection (our own text, `guessed`). Only a right-click over c2s 0x29 gets a line: the wheel shows the
/// client's own text of its result code.
pub const NOT_OPENED_TEXT: &str = "The chest could not be opened.";

/// The chat line of a refused right-click opening (`error`, the plan's or the room check's): the client's
/// own texts of a full bag and of the weight (the bank's, `udp.bank.text.*`: that the chest says the same
/// is `guessed`), the protection's line, else [`NOT_OPENED_TEXT`].
pub fn refusal_text(error: TxnError) -> &'static str {
    match error {
        TxnError::NoRoom => ro_protocol::facts::UDP_BANK_TEXT_INVENTORY_FULL,
        TxnError::Overweight => ro_protocol::facts::UDP_BANK_TEXT_TOO_HEAVY,
        TxnError::Protected => crate::item::inbound::PROTECTED_TEXT,
        _ => NOT_OPENED_TEXT,
    }
}

/// `Client_ExchangeItemRunResult(result, group)` of opening `chest`: the won lot as an
/// `EXCHANGE_ITEM_GROUP`, or a group of zeros without one (a refusal; `guessed`). `ID` is the lot's row
/// number within the chest; the lot has no description, zone or rune, so those are empty or 0.
pub fn exchange_result(
    result: ChestResult,
    chest: ItemId,
    won: Option<&WonLot>,
) -> social::ClientExchangeItemRunResultParams {
    let group = match won {
        Some(won) => {
            let lot = &won.lot;
            ExchangeItemGroup {
                id: i32::from(lot.slot_number),
                required_id: chest.0,
                group_description: FString::new(""),
                zone_id: 0,
                nation: u8::from(lot.nation),
                level_min: u8::try_from(lot.level_minimum).unwrap_or(u8::MAX),
                level_max: u8::try_from(lot.level_maximum).unwrap_or(u8::MAX),
                item_id: match lot.reward {
                    DropReward::Item(item) => item.0,
                    DropReward::Group(group) => group.0,
                },
                item_duration: lot.duration.unwrap_or(0),
                item_count: lot
                    .count
                    .map_or(0, |count| i32::try_from(count).unwrap_or(i32::MAX)),
                ruin_type: 0,
                item_flag: u8::from(lot.item_flag),
                item_expiration: match lot.expiration {
                    Some(Expiration::Minutes(value) | Expiration::UnixSeconds(value)) => {
                        i32::try_from(value).unwrap_or(i32::MAX)
                    }
                    Some(Expiration::Never) | None => 0,
                },
                droprate: won.droprate,
                status: lot.is_active,
            }
        }
        None => ExchangeItemGroup {
            id: 0,
            required_id: chest.0,
            group_description: FString::new(""),
            zone_id: 0,
            nation: 0,
            level_min: 0,
            level_max: 0,
            item_id: 0,
            item_duration: 0,
            item_count: 0,
            ruin_type: 0,
            item_flag: 0,
            item_expiration: 0,
            droprate: 0,
            status: false,
        },
    };
    social::ClientExchangeItemRunResultParams {
        result_code: Some(result.code()),
        exchange_item_group: Some(group),
    }
}

/// The lot an opening gives, with its share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WonLot {
    /// The lot.
    pub lot: ChestLot,
    /// Its share of the opening in ten-thousandths (`EXCHANGE_ITEM_GROUP.Droprate`, guessed scale).
    pub droprate: i32,
}

/// The one lot opening `chest` gives `opener` at `now` and the item it makes (module documentation,
/// K294); `None` when no lot takes part, or a group lot's member is missing.
pub fn roll_lot(
    chest: ItemId,
    content: &Content,
    opener: Opener,
    now: Timestamp,
    stream: &mut FRandomStream,
) -> Option<(WonLot, NewItem)> {
    let table = &content.chests;
    let lots: Vec<(&ChestLot, u32)> = table
        .lots(chest)?
        .iter()
        .filter(|l| takes_part(l, content, opener))
        .filter_map(|l| Some((l, l.opening_weight()?)))
        .collect();
    let weights: Vec<u32> = lots.iter().map(|(_, w)| *w).collect();
    let (lot, weight) = lots.get(weighted(&weights, stream)?)?;
    let item = reward(lot, table, now, stream)?;
    let total: u64 = weights.iter().map(|w| u64::from(*w)).sum();
    let share = u64::from(*weight)
        .saturating_mul(DROPRATE_SCALE)
        .checked_div(total)
        .unwrap_or(0);
    let won = WonLot {
        lot: (*lot).clone(),
        droprate: i32::try_from(share).unwrap_or(i32::MAX),
    };
    Some((won, item))
}

/// The room the largest reward set of a chest can take: a reward fills the stacks of its kind and
/// takes at most one new inventory slot (`item::planner`), so a set needs at most one free slot per
/// choice that can give and at most the heaviest candidate's weight per choice; since K294 an
/// opening is one choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RewardRoom {
    /// Free inventory slots.
    pub slots: usize,
    /// Weight.
    pub weight: u32,
}

/// The candidates of a lot: its item, or every member of its group, with their pieces.
fn candidates(lot: &ChestLot, table: &ChestTable) -> Vec<(ItemId, u32)> {
    match lot.reward {
        DropReward::Item(item) => vec![(item, lot.count.unwrap_or(ONE_PIECE))],
        DropReward::Group(group) => table
            .group(group)
            .unwrap_or_default()
            .iter()
            .map(|m| (m.item, m.amount))
            .collect(),
    }
}

/// The heaviest of `candidates` (an item the content does not hold weighs nothing here: the plan
/// refuses it).
fn heaviest(candidates: &[(ItemId, u32)], content: &Content) -> u32 {
    candidates
        .iter()
        .map(|(item, amount)| {
            content
                .items
                .get(*item)
                .map_or(0, |def| weight_of(def, *amount).unwrap_or(u32::MAX))
        })
        .max()
        .unwrap_or(0)
}

/// The room the largest reward set of opening `chest` can take for `opener` ([`RewardRoom`]): one
/// choice (K294), so one free slot and its heaviest candidate.
pub fn largest_rewards(chest: ItemId, content: &Content, opener: Opener) -> RewardRoom {
    let table = &content.chests;
    let Some(lots) = table.lots(chest) else {
        return RewardRoom::default();
    };
    let candidates: Vec<(ItemId, u32)> = lots
        .iter()
        .filter(|l| takes_part(l, content, opener))
        .flat_map(|l| candidates(l, table))
        .collect();
    if candidates.is_empty() {
        return RewardRoom::default();
    }
    RewardRoom {
        slots: 1,
        weight: heaviest(&candidates, content),
    }
}

/// Whether `player` has the room of `need`: the free inventory slots, and the weight carried plus
/// what pending exchanges add plus `need`'s within the player's maximum.
///
/// # Errors
/// [`TxnError::NoRoom`], [`TxnError::Overweight`].
fn check_room(player: &Player, need: RewardRoom, content: &Content) -> Result<(), TxnError> {
    if player.inventory.free_slots(Container::Inventory) < need.slots {
        return Err(TxnError::NoRoom);
    }
    if need.weight > 0 {
        let carried = player.inventory.total_weight(&content.items)?;
        let after = carried
            .checked_add(player.inventory.reserve().weight_in)
            .and_then(|held| held.checked_add(need.weight));
        if after.is_none_or(|after| after > TxnLimits::max_weight_of(player)) {
            return Err(TxnError::Overweight);
        }
    }
    Ok(())
}

/// The Exchange of opening the chest `chest` in `slot`: one piece given, the one reward its drawn lot
/// gives received (K294; `EGiveItemType::ExchangeSystem` and
/// `EItemDeleteOperationType::DeleteOperationItemExchange` rows). A chest without a lot that takes
/// part is refused and kept (`exchange_reward.md` 2d step 2); then the room of the largest reward set
/// is checked; `seed` (the roll's stream) is drawn only when both pass. A lot that takes part always
/// gives (a group lot names a group with a member, whose weights the load checks to be at least 1);
/// should the drawn lot give nothing all the same (a server fault), the opening is refused and the
/// chest kept, logged at `error` ([`TxnError::NoReward`], K294: every opening gives exactly one
/// reward). `now` is the opening's time, from which a reward's minutes of life count.
///
/// # Errors
/// [`TxnError`]: the slot does not hold the chest, it is protected, no lot takes part
/// ([`TxnError::NoCandidate`]), the largest reward set does not fit (no room, weight), the drawn lot
/// gives nothing ([`TxnError::NoReward`]), or the planner refused.
pub fn open(
    player: &Player,
    chest: ItemId,
    slot: SlotRef,
    content: &Content,
    now: Timestamp,
    seed: impl FnOnce() -> u32,
) -> Result<ItemTxn, TxnError> {
    opening(player, chest, slot, content, now, seed).map(|o| o.txn)
}

/// A chest opening ready to start: its Exchange and the lot it gives (K294: always one; a drawn lot that
/// gives nothing refuses the opening, [`TxnError::NoReward`]).
#[derive(Debug, Clone)]
pub struct ChestOpening {
    /// The Exchange.
    pub txn: ItemTxn,
    /// The lot it gives.
    pub won: Option<WonLot>,
}

/// [`open`] with the lot it gives, for `Client_ExchangeItemRunResult`.
///
/// # Errors
/// As [`open`].
pub fn opening(
    player: &Player,
    chest: ItemId,
    slot: SlotRef,
    content: &Content,
    now: Timestamp,
    seed: impl FnOnce() -> u32,
) -> Result<ChestOpening, TxnError> {
    let held = player
        .inventory
        .get(slot)
        .ok_or(TxnError::EmptySlot(slot))?;
    // The slot holds another item than the one named: the materials do not match.
    if held.item != chest {
        return Err(TxnError::UnknownItem(chest));
    }
    let lots = content
        .chests
        .lots(chest)
        .ok_or(TxnError::NotAChest(chest))?;
    if is_protected(held.flag) {
        return Err(TxnError::Protected);
    }
    let level = u16::try_from(player.level.max(0)).unwrap_or(u16::MAX);
    let opener = Opener {
        nation: player.nation,
        level,
    };
    // `exchange_reward.md` 2d step 2: no lot takes part, so the opening is refused and the chest
    // kept (no seed drawn).
    if !lots.iter().any(|l| takes_part(l, content, opener)) {
        return Err(TxnError::NoCandidate(chest));
    }
    check_room(player, largest_rewards(chest, content, opener), content)?;
    let mut stream = FRandomStream::with_seed(seed());
    // K294: every opening gives exactly one reward. A lot took part, so a draw that gives nothing is a
    // server fault (a group member of weight 0 passed the load): refused, and the chest kept.
    let Some((won, mut reward)) = roll_lot(chest, content, opener, now, &mut stream) else {
        tracing::error!(
            chest = chest.0,
            "a chest lot took part but the draw gave no item; the opening is refused"
        );
        return Err(TxnError::NoReward(chest));
    };
    // An item the content does not hold is refused by the plan.
    if let Some(def) = content.items.get(reward.item) {
        (reward.amount, reward.duration) = reward_pieces(def, reward.amount, reward.duration);
    }
    reward.duration = super::pickup::received_duration(content, reward.item, reward.duration);
    let reason = EconomyReason::ItemExchange {
        gain: EGiveItemType::ExchangeSystem,
        removal: EItemDeleteOperationType::DeleteOperationItemExchange,
    };
    let txn = plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, content.mechanics.gold_carry_cap()),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Exchange(Exchange {
                receive: vec![Receive::New(reward)],
                give: vec![Give {
                    at: slot,
                    count: CHEST_PIECES,
                }],
                gold_delta: 0,
                reason,
                counterpart: Counterpart::None,
            }),
        },
    )?;
    Ok(ChestOpening {
        txn,
        won: Some(won),
    })
}
