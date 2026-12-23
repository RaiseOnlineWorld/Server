//! Opening a chest item (the roadmap's "chest lots"; plan Phase 3 Task 30, study S16): the c2s
//! `Server_ExchangeItemRun(pTargetNpc, RequiredItemID, RequiredSlot)` on the controller's
//! `SocialSystemComponent` (R3-04 read its shape live) becomes one Exchange that destroys one
//! piece of the chest and creates the rewards its `content.exchange_reward` lots give (K55, K56).
//! Not part of the monster generator: the lot chances are `exchange_reward.md`'s design (guessed).
//!
//! **The roll** ([`roll_lots`]): every active lot with a chance, of the player's nation and level
//! range, and with a member when it names a group, takes part (`exchange_reward.md` 2d step 1); a
//! chest with none is refused and kept (step 2, [`TxnError::NoCandidate`]). The lots with a
//! weight give exactly one of them, chosen in proportion to the weights; each lot with a chance in
//! basis points gives on its own roll of 1 ..= 10000. A group lot gives one member of its group,
//! chosen in proportion to the members' weights. The draws come from a stream seeded from the
//! instance's injected RNG (R-ARCH-8).
//!
//! **The room first** (fix round 1 of the task review, m-9; registered): before any draw the opening
//! checks the room of the chest's largest reward set ([`largest_rewards`]) and is refused without a
//! roll when it does not fit, so the room a player keeps never filters the rolled rewards; the seed
//! of the roll is drawn only then. A rolled item without a duration gets its row's
//! ([`super::pickup::received_duration`]). A reward of an item that counts its uses in its duration is one
//! piece with as many uses as the row has pieces ([`ro_content::reward_pieces`], guessed).
//!
//! **A protected chest** is refused and kept (K198 (2)); nothing is drawn, and the player is told.
//!
//! **What is open.** `Client_ExchangeItemRunResult(ResultCode, ExchangeItemGroup)`'s codes are not
//! resolved, so the answer is not sent (R-PROTO-1, gap row); the inventory change goes out as the
//! whole inventory, with a record of its own for a used-up chest (`TxnNotice::Changed`, guessed).

use jiff::Timestamp;
use ro_content::{
    ChestChance, ChestLot, ChestTable, Content, DropReward, Expiration, Nation, reward_pieces,
};
use ro_protocol::enums::{EGiveItemType, EItemDeleteOperationType};
use ro_util::ItemId;

use crate::item::protection::is_protected;
use crate::item::weight::weight_of;
use crate::item::{
    Container, Counterpart, EconomyReason, Exchange, Give, ItemTxn, NewItem, Receive, SlotRef,
    TxnAction, TxnError, TxnId, TxnLimits, TxnRequest, plan,
};
use crate::player::Player;
use crate::random_stream::FRandomStream;

/// The roll of a lot in basis points (`RandRange(1, 10000)`).
const BASIS_POINTS_MIN: i32 = 1;
/// Its upper bound: a chance of 10000 always gives.
const BASIS_POINTS_MAX: i32 = 10_000;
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
    lot.can_be_given()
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

/// The item a lot (or its group's drawn member) gives.
fn reward(lot: &ChestLot, table: &ChestTable, stream: &mut FRandomStream) -> Option<NewItem> {
    match lot.reward {
        DropReward::Item(item) => {
            let mut new = NewItem::plain(
                item,
                lot.count.unwrap_or(ONE_PIECE),
                lot.duration.unwrap_or(0),
            );
            new.flag = lot.item_flag;
            new.expires_at = lot.expiration.and_then(expiry);
            Some(new)
        }
        DropReward::Group(group) => {
            let members = table.group(group)?;
            let weights: Vec<u32> = members.iter().map(|m| m.weight).collect();
            let m = members.get(weighted(&weights, stream)?)?;
            let mut new = NewItem::plain(m.item, m.amount, m.duration);
            new.flag = lot.item_flag;
            new.expires_at = expiry(m.expiration);
            Some(new)
        }
    }
}

/// An absolute expiry; a relative one (minutes) is set when the item is received, which a chest
/// reward has no record of here, so only a Unix time is carried (guessed).
fn expiry(expiration: Expiration) -> Option<Timestamp> {
    match expiration {
        Expiration::UnixSeconds(s) => Timestamp::from_second(i64::from(s)).ok(),
        Expiration::Never | Expiration::Minutes(_) => None,
    }
}

/// The rewards of opening `chest` for `opener` (module documentation).
pub fn roll_lots(
    chest: ItemId,
    content: &Content,
    opener: Opener,
    stream: &mut FRandomStream,
) -> Vec<NewItem> {
    let table = &content.chests;
    let Some(lots) = table.lots(chest) else {
        return Vec::new();
    };
    let mut rewards = Vec::new();
    let weighted_lots: Vec<&ChestLot> = lots
        .iter()
        .filter(|l| {
            takes_part(l, content, opener) && matches!(l.chance, Some(ChestChance::Weight(_)))
        })
        .collect();
    let weights: Vec<u32> = weighted_lots
        .iter()
        .filter_map(|l| match l.chance {
            Some(ChestChance::Weight(w)) => Some(w),
            _ => None,
        })
        .collect();
    if let Some(lot) = weighted(&weights, stream).and_then(|i| weighted_lots.get(i))
        && let Some(item) = reward(lot, table, stream)
    {
        rewards.push(item);
    }
    for lot in lots.iter().filter(|l| takes_part(l, content, opener)) {
        if let Some(ChestChance::BasisPoints(bp)) = lot.chance
            && stream.rand_range(BASIS_POINTS_MIN, BASIS_POINTS_MAX) <= i32::from(bp)
            && let Some(item) = reward(lot, table, stream)
        {
            rewards.push(item);
        }
    }
    rewards
}

/// The room the largest reward set of a chest can take: a reward fills the stacks of its kind and
/// takes at most one new inventory slot (`item::planner`), so a set needs at most one free slot per
/// choice that can give (the weighted pick, and each lot with a chance in basis points above 0)
/// and at most the heaviest candidate's weight per choice.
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

/// The room the largest reward set of opening `chest` can take for `opener` ([`RewardRoom`]).
pub fn largest_rewards(chest: ItemId, content: &Content, opener: Opener) -> RewardRoom {
    let table = &content.chests;
    let Some(lots) = table.lots(chest) else {
        return RewardRoom::default();
    };
    let mut room = RewardRoom::default();
    let weighted: Vec<(ItemId, u32)> = lots
        .iter()
        .filter(|l| {
            takes_part(l, content, opener) && matches!(l.chance, Some(ChestChance::Weight(_)))
        })
        .flat_map(|l| candidates(l, table))
        .collect();
    if !weighted.is_empty() {
        room.slots = room.slots.saturating_add(1);
        room.weight = room.weight.saturating_add(heaviest(&weighted, content));
    }
    for lot in lots.iter().filter(|l| takes_part(l, content, opener)) {
        if matches!(lot.chance, Some(ChestChance::BasisPoints(bp)) if bp > 0) {
            room.slots = room.slots.saturating_add(1);
            room.weight = room
                .weight
                .saturating_add(heaviest(&candidates(lot, table), content));
        }
    }
    room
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

/// The Exchange of opening the chest `chest` in `slot`: one piece given, the rolled rewards
/// received (`EGiveItemType::ExchangeSystem` and `EItemDeleteOperationType::DeleteOperationItemExchange`
/// rows); a chest whose lots took part but gave nothing on their rolls is consumed alone
/// (`exchange_reward.md` 2d step 4). A chest without a lot that takes part is refused and kept
/// (step 2); then the room of the largest reward set is checked; `seed` (the roll's stream) is
/// drawn only when both pass.
///
/// # Errors
/// [`TxnError`]: the slot does not hold the chest, it is protected, no lot takes part
/// ([`TxnError::NoCandidate`]), the largest reward set does not fit (no room, weight), or the
/// planner refused.
pub fn open(
    player: &Player,
    chest: ItemId,
    slot: SlotRef,
    content: &Content,
    seed: impl FnOnce() -> u32,
) -> Result<ItemTxn, TxnError> {
    let held = player
        .inventory
        .get(slot)
        .ok_or(TxnError::EmptySlot(slot))?;
    let lots = content
        .chests
        .lots(chest)
        .filter(|_| held.item == chest)
        .ok_or(TxnError::UnknownItem(chest))?;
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
    let mut rewards = roll_lots(chest, content, opener, &mut stream);
    for reward in &mut rewards {
        // An item the content does not hold is refused by the plan.
        if let Some(def) = content.items.get(reward.item) {
            (reward.amount, reward.duration) = reward_pieces(def, reward.amount, reward.duration);
        }
        reward.duration = super::pickup::received_duration(content, reward.item, reward.duration);
    }
    let reason = if rewards.is_empty() {
        EconomyReason::ItemRemoval(EItemDeleteOperationType::DeleteOperationItemExchange)
    } else {
        EconomyReason::ItemExchange {
            gain: EGiveItemType::ExchangeSystem,
            removal: EItemDeleteOperationType::DeleteOperationItemExchange,
        }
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
                receive: rewards.into_iter().map(Receive::New).collect(),
                give: vec![Give {
                    at: slot,
                    count: CHEST_PIECES,
                }],
                gold_delta: 0,
                reason,
                counterpart: Counterpart::None,
            }),
        },
    )
}
