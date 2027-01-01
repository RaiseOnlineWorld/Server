//! Item upgrade (Phase 4 Task 11b; K27, K40, K141, K188, K193; `docs/phase-4/re-upgrade.md`,
//! `docs/phase-4/upgrade-tables.md`): the anvil ([`anvil`]), the accessories ([`accessory`]), relics
//! and Nyra ([`rewindable`]) and the list of what an item needs ([`required`]).
//!
//! **Requests.** c2s `ServerUprageItemBp`, `Server_JewelryUpgradeRequest` and
//! `Server_RewindableUpgradeRequest` on the pawn, `GetUpgradeRequiredDatas_Server` on the
//! controller's `SocialSystemComponent` ([`UpgradeRpc`]). Each of the first three asks for a preview or
//! for the real upgrade.
//!
//! **The server decides everything** (R-PROTO-7). The client names slots; the item, the scroll, the
//! shards, the boosters, the fee, the chance and the result come from the player's inventory and the
//! content. The client's item number must be the item of the slot, its slider percentage is not read.
//!
//! **One attempt** is checked in this order: the request's shape, the player's state, the item, what
//! is laid beside it, the operation, the boosters, the paid chance, the free weight, the gold, the
//! cooldown. Then the instance draws one roll from its own generator, and one Exchange
//! ([`crate::item::become_item`]) takes the materials and the gold and changes or destroys the item in
//! one database transaction with its economy rows. The outcome reaches the client only after the
//! commit; an attempt the database refused changed nothing and is told as "not ready".
//!
//! | | success | failure |
//! |---|---|---|
//! | anvil | the result item, its table duration | the item is destroyed |
//! | accessory | the result item, its table duration; a degrade two of them (official, F 21292) | the item is destroyed (official, F 17975) |
//! | relic, Nyra | the success item, the duration kept | the fail item, the duration kept |
//!
//! The scroll, the shards, the boosters, the second accessory and the gold are taken in both cases. The
//! item keeps its serial, runes, expiry, rental time and test-shop mark; an item that binds on upgrade
//! (`SOULBOUNDLOCK`) is bound by a success, as the windows warn. At the anvil and in the accessory window
//! the strictest binding of everything that is taken passes to the result too (K197 (2)); relics and Nyra
//! follow the client's executor, which leaves the item's flag.
//!
//! **Answers** ([`wire`]) are the records the shipped server half of the Blueprint and the native result
//! handlers fix.

use ro_content::{Content, ItemDef, NoUpgrade};
use ro_protocol::enums::{EUpgradeRequestType, ItemFlag};
use ro_protocol::facts;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::{Gold, ItemId};

use crate::instance::InstancePlayer;
use crate::item::binding::{may_be_used_up, strictest};
use crate::item::protection::is_protected;
use crate::item::{
    Container, Give, ItemInstance, ItemTxn, SlotRef, TxnAction, TxnError, TxnId, TxnLimits,
    TxnRequest, Upgrade, UpgradeOutcome, plan,
};
use crate::player::Player;

pub mod accessory;
pub mod action_points;
pub mod announce;
pub mod anvil;
pub mod arcstone;
pub mod chance;
mod refusal;
pub mod required;
pub mod rewindable;
pub mod tally;
pub mod wire;

pub use chance::{Bonuses, CERTAIN, Chance};
pub use refusal::UpgradeRefusal;
pub use wire::{Preview, UpgradeNotice, Window};

/// A non-negative fact as the type `T`; out of range fails the build.
macro_rules! fact {
    ($name:ident: $ty:ty = $fact:expr) => {
        const $name: $ty = {
            let value: i64 = $fact;
            assert!(
                value >= 0 && value <= <$ty>::MAX as i64,
                "fact out of range"
            );
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "range checked by the assert above; which lint fires depends on the type"
            )]
            let value = value as $ty;
            value
        };
    };
}
pub(crate) use fact;

fact!(FREE_WEIGHT: u32 = facts::UDP_UPGRADE_FREE_WEIGHT);

/// An upgrade request of a client's UDP RPCs, its parameters checked for their types.
#[derive(Debug, Clone, PartialEq)]
pub enum UpgradeRpc {
    /// `ServerUprageItemBp(Type, itemslot, SlotScrollArray, AnvilActor, PriceType, PriceValue,
    /// ExBoosterPercentage)`.
    Anvil(Box<pawn::ServerUprageItemBpParams>),
    /// `Server_JewelryUpgradeRequest(Type, MainItemSlot, MainItemID, RequiredItems, Materials)`.
    Accessory(Box<pawn::ServerJewelryUpgradeRequestParams>),
    /// `Server_RewindableUpgradeRequest(Type, MainItemSlot, MainItemID, RequiredItems,
    /// RewindableUpgradeAsset)`.
    Rewindable(Box<pawn::ServerRewindableUpgradeRequestParams>),
    /// `GetUpgradeRequiredDatas_Server(ItemId, ScrollID, IsOnlyGradeUpdate)`.
    Required(social::GetUpgradeRequiredDatasServerParams),
}

/// Which [`UpgradeRpc`] a call is, before its parameters are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UpgradeRpcName {
    Anvil,
    Accessory,
    Rewindable,
    Required,
}

/// The upgrade RPCs by class and name, for the UDP session's call decoder.
pub(crate) fn rpc_name(class: &str, name: &str) -> Option<UpgradeRpcName> {
    Some(match (class, name) {
        (pawn::ServerUprageItemBpParams::CLASS, pawn::ServerUprageItemBpParams::NAME) => {
            UpgradeRpcName::Anvil
        }
        (
            pawn::ServerJewelryUpgradeRequestParams::CLASS,
            pawn::ServerJewelryUpgradeRequestParams::NAME,
        ) => UpgradeRpcName::Accessory,
        (
            pawn::ServerRewindableUpgradeRequestParams::CLASS,
            pawn::ServerRewindableUpgradeRequestParams::NAME,
        ) => UpgradeRpcName::Rewindable,
        (
            social::GetUpgradeRequiredDatasServerParams::CLASS,
            social::GetUpgradeRequiredDatasServerParams::NAME,
        ) => UpgradeRpcName::Required,
        _ => return None,
    })
}

/// What a request asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Show the result; nothing changes.
    Preview,
    /// Try the upgrade.
    Commit,
}

impl Ask {
    /// The `Type` of the accessory and the relic window; any other value is refused. An absent `Type` is the
    /// engine's default, 0 = `None`, which asks for nothing: refused like the `None` it stands for.
    fn of_request_type(kind: Option<EUpgradeRequestType>) -> Result<Self, UpgradeRefusal> {
        match kind {
            Some(EUpgradeRequestType::PreviewNextItem) => Ok(Self::Preview),
            Some(EUpgradeRequestType::UpgradeItem) => Ok(Self::Commit),
            Some(EUpgradeRequestType::None) | None => Err(UpgradeRefusal::UnknownType(0)),
        }
    }
}

/// An attempt whose every check passed but the cooldown: the instance rolls and starts it.
#[derive(Debug, Clone, PartialEq)]
pub struct Attempt {
    /// The slot of the item.
    pub at: SlotRef,
    /// The chance of success.
    pub chance: Chance,
    /// What a success does.
    pub success: UpgradeOutcome,
    /// What a failure does.
    pub failure: UpgradeOutcome,
    /// What is taken in both cases.
    pub take: Vec<Give>,
    /// The slots of `take` that hold shards (the anvil's result record leaves them to the server).
    pub shards: Vec<SlotRef>,
    /// The fee and the paid chance, taken in both cases.
    pub gold: Gold,
    /// The paid chance's price in battle points or experience, taken in both cases (P9-481); `None` = none.
    pub points: Option<ro_db::PricePoints>,
    /// A success gives two pieces of the result: an accessory degrade (official: F 21292 / F 21293,
    /// 2025-06-05, "it splits into two of the lower level").
    pub splits: bool,
}

/// What a valid request leads to.
#[derive(Debug, Clone, PartialEq)]
pub enum Planned {
    /// The answer of a preview.
    Preview(Preview),
    /// An attempt to roll.
    Attempt(Attempt),
}

impl Attempt {
    /// The Exchange of the attempt with the outcome of `succeeded`; `new_year` is the occurrence of the New Year
    /// event that runs on the server, if any ([`crate::broken_pool`]).
    ///
    /// # Errors
    /// [`TxnError`]: the item core refused it; nothing changed.
    pub fn transaction(
        &self,
        player: &Player,
        content: &Content,
        succeeded: bool,
        new_year: Option<ro_db::EventRunId>,
    ) -> Result<ItemTxn, TxnError> {
        let outcome = self.outcome(succeeded);
        // K412 (3): during the New Year an item that breaks on its way to +7 or higher goes into the pool as +1.
        let broken = match (outcome, self.success, new_year) {
            (
                UpgradeOutcome::Destroyed,
                UpgradeOutcome::Becomes { item: target, .. },
                Some(run),
            ) => player
                .inventory
                .get(self.at)
                .and_then(|held| crate::broken_pool::pooled(content, held.item, target, run)),
            _ => None,
        };
        // K319: the item a failure destroys is kept for the Gift of Reclamation.
        let lost = (outcome == UpgradeOutcome::Destroyed)
            .then(|| player.inventory.get(self.at))
            .flatten()
            .and_then(|held| {
                let def = content.items.get(held.item)?;
                crate::item_recovery::lost(held, def, content.mechanics.gold_carry_cap())
            });
        let txn = plan(
            &player.inventory,
            player.gold,
            &content.items,
            &TxnLimits::for_player(player, content.mechanics.gold_carry_cap()),
            TxnRequest {
                id: TxnId::DRAFT,
                character: player.character,
                action: TxnAction::Upgrade(Upgrade {
                    at: self.at,
                    outcome,
                    take: self.take.clone(),
                    gold: self.gold,
                    second_piece: succeeded && self.splits,
                }),
            },
        )?;
        let txn = match self.points {
            Some(price) => txn.with_reward(ro_db::RewardWrite::Points { price, spin: None }),
            None => txn,
        };
        let txn = match lost {
            Some(kept) => txn.with_recovery(ro_db::RecoveryWrite::Keep(vec![kept])),
            None => txn,
        };
        Ok(match broken {
            Some(item) => txn.with_broken_pool(ro_db::BrokenPoolWrite::Pool(item)),
            None => txn,
        })
    }

    /// What the attempt does to the item.
    pub fn outcome(&self, succeeded: bool) -> UpgradeOutcome {
        if succeeded {
            self.success
        } else {
            self.failure
        }
    }
}

/// The player may use the upgrade windows: alive, not busy, not on its way to another zone (the busy
/// and dead tests of `0x1457BA9D0`), and not registered for an event (WP-5.9; maintenance notes F 21019,
/// 2025-01-03: after Join for Inferno Temple the item upgrade cannot be used; that every event's registration
/// counts is ours, guessed).
fn check_ready(who: &InstancePlayer) -> Result<(), UpgradeRefusal> {
    if who.player.is_dead() {
        return Err(UpgradeRefusal::Dead);
    }
    if who.player.is_busy() || who.transfer_pending() || who.is_registered() {
        return Err(UpgradeRefusal::Busy);
    }
    Ok(())
}

/// The inventory slot a request names.
pub(crate) fn inventory_slot(index: u8) -> Result<SlotRef, UpgradeRefusal> {
    SlotRef::new(Container::Inventory, u16::from(index)).ok_or(UpgradeRefusal::BadSlot(index))
}

/// The slots laid beside the item `main`: inventory slots, each named once, none of them the item's.
fn laid_slots<'a>(
    main: SlotRef,
    indexes: impl IntoIterator<Item = &'a u8>,
) -> Result<Vec<SlotRef>, UpgradeRefusal> {
    let mut slots = Vec::new();
    for index in indexes {
        // No slot repeats, so the list never grows past the inventory.
        let at = inventory_slot(*index)?;
        if at == main || slots.contains(&at) {
            return Err(UpgradeRefusal::SlotTwice(at));
        }
        slots.push(at);
    }
    Ok(slots)
}

/// The item to upgrade in `at` with its row, if it may be upgraded:
/// - `IsUprageSlot` (`0x14579BC80`, the windows test it before they send): no flag `RENTED`,
///   `DUPLICATE`, `SEALED`, `BOUND`, none from 100 on (K193), no expiration time;
/// - the flags whose names refuse an upgrade (P4-RE-13) and the two lock states of an item;
/// - no rental time and one piece (a relic's executor refuses a countable item).
fn upgradeable<'c>(
    player: &Player,
    at: SlotRef,
    content: &'c Content,
) -> Result<(ItemInstance, &'c ItemDef), UpgradeRefusal> {
    let item = *player
        .inventory
        .get(at)
        .ok_or(UpgradeRefusal::EmptySlot(at))?;
    if player.inventory.is_locked(at) {
        return Err(UpgradeRefusal::Busy);
    }
    if is_protected(item.flag) {
        return Err(UpgradeRefusal::Protected(item.item));
    }
    if matches!(
        item.flag,
        ItemFlag::ItemFlagDuplicate
            | ItemFlag::ItemFlagSealed
            | ItemFlag::ItemFlagBound
            | ItemFlag::ItemFlagNotUpgrade
            | ItemFlag::ItemFlagNotUpgradetrademerchant
            | ItemFlag::ItemFlagLockall
            | ItemFlag::ItemFlagWaitingprocess
    ) {
        return Err(UpgradeRefusal::ForbiddenFlag(item.flag));
    }
    if item.flag == ItemFlag::ItemFlagRented
        || item.remaining_rental_time > 0
        || item.expires_at.is_some()
    {
        return Err(UpgradeRefusal::Timed(item.item));
    }
    let def = content
        .items
        .get(item.item)
        .ok_or(UpgradeRefusal::NoUpgrade(NoUpgrade::Kind))?;
    if def.is_stack() || def.is_pseudo() || item.amount != 1 {
        return Err(UpgradeRefusal::NoUpgrade(NoUpgrade::Kind));
    }
    Ok((item, def))
}

/// The item laid in `at`, if it may be used up: not protected (K193: destroying one is refused; the
/// relic executor passes over the flags 3 and from 100 on), not a duplicate or a locked one, and no
/// test-shop item beside a `main` item without the mark: the free piece would go into an item that can
/// be traded (K59; the item core refuses it too, [`crate::item::become_item`]).
fn laid_item(
    player: &Player,
    at: SlotRef,
    main: &ItemInstance,
) -> Result<ItemInstance, UpgradeRefusal> {
    let item = *player
        .inventory
        .get(at)
        .ok_or(UpgradeRefusal::EmptySlot(at))?;
    if player.inventory.is_locked(at) {
        return Err(UpgradeRefusal::Busy);
    }
    if is_protected(item.flag) {
        return Err(UpgradeRefusal::Protected(item.item));
    }
    if !may_be_used_up(item.flag) {
        return Err(UpgradeRefusal::ForbiddenFlag(item.flag));
    }
    if item.is_test_shop_item && !main.is_test_shop_item {
        return Err(UpgradeRefusal::TestShopPiece(item.item));
    }
    Ok(item)
}

/// The shards an attempt takes, from the slots laid in: the first stacks that hold them.
fn take_shards(
    laid: &[(SlotRef, ItemInstance)],
    material: Option<ro_content::UpgradeMaterial>,
) -> Result<Vec<Give>, UpgradeRefusal> {
    let Some(material) = material else {
        return Ok(Vec::new());
    };
    let mut left = material.count;
    let mut out = Vec::new();
    for (at, item) in laid.iter().filter(|(_, item)| item.item == material.item) {
        let count = left.min(item.amount);
        if count > 0 {
            out.push(Give { at: *at, count });
            left = left.saturating_sub(count);
        }
    }
    if left > 0 {
        return Err(UpgradeRefusal::MissingShards(material.item));
    }
    Ok(out)
}

/// The flag of an item after a success: one that binds on upgrade (`SOULBOUNDLOCK` 13) is bound
/// (`SOULBOUND` 12), every other flag stays.
fn flag_after_success(flag: ItemFlag) -> ItemFlag {
    if flag == ItemFlag::ItemFlagSoulboundlock {
        ItemFlag::ItemFlagSoulbound
    } else {
        flag
    }
}

/// `success` with the strictest binding of the item and of everything in `take` (K197 (2);
/// [`crate::item::binding`]): a piece that binds on upgrade binds the result.
fn bound_by(player: &Player, success: UpgradeOutcome, take: &[Give]) -> UpgradeOutcome {
    let UpgradeOutcome::Becomes {
        item,
        duration,
        flag,
    } = success
    else {
        return success;
    };
    let used = take
        .iter()
        .filter_map(|give| player.inventory.get(give.at))
        .map(|piece| flag_after_success(piece.flag));
    UpgradeOutcome::Becomes {
        item,
        duration,
        flag: strictest(used.chain([flag])),
    }
}

/// The result `item` of a success at full duration (`content.item.duration`): the client's own handlers
/// write the table duration of the new item (`0x14579C1D0`, `0x14577E5D0`).
fn renewed(
    content: &Content,
    item: ItemId,
    flag: ItemFlag,
) -> Result<UpgradeOutcome, UpgradeRefusal> {
    let def = content
        .items
        .get(item)
        .filter(|_| content.items.is_reachable(item))
        .ok_or(UpgradeRefusal::NoUpgrade(NoUpgrade::Result))?;
    Ok(UpgradeOutcome::Becomes {
        item,
        duration: def.item.duration.max(0),
        flag: flag_after_success(flag),
    })
}

/// Ten free weight units (`0x1457BA9D0`; that the anvil and the accessories ask for them too is
/// guessed), and the gold.
fn check_means(player: &Player, content: &Content, gold: Gold) -> Result<(), UpgradeRefusal> {
    let carried = player
        .inventory
        .total_weight(&content.items)
        .map_err(|error| UpgradeRefusal::Planner(error.into()))?;
    let wanted = carried.checked_add(FREE_WEIGHT);
    if wanted.is_none_or(|wanted| wanted > TxnLimits::max_weight_of(player)) {
        return Err(UpgradeRefusal::NoWeight);
    }
    if player.gold.0 < gold.0 {
        return Err(UpgradeRefusal::NoGold);
    }
    Ok(())
}

/// The fee `gold` less the discount of the player's premium and clan.
fn fee_of(player: &Player, content: &Content, gold: Gold) -> Gold {
    chance::fee(
        gold,
        player
            .premiums
            .modifiers(&content.premiums)
            .upgrade_discount_percent()
            .saturating_add(player.clan_bonuses.discount_percent),
    )
}
