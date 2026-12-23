//! `Server_RunDismantle(DismantleAsset, SlotIndex, ItemId)` (`0x1456D4D30`): an item of the inventory
//! becomes a reward of the rule the client names. The body compares the rule with the item by quality
//! alone, so `EquipType` decides nothing here either. An item of the test shop is refused (K59).

use jiff::Timestamp;
use ro_content::profession::{DismantleRule, ProfessionReward};
use ro_content::{Content, upgrade_level};
use ro_protocol::enums::{EGiveItemType, EGoldLossType, EItemDeleteOperationType, ItemFlag};
use ro_protocol::facts;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::{Gold, ItemId};

use super::exchange::{given_of, is_going, new_item, planned};
use crate::instance::InstancePlayer;
use crate::item::protection::is_protected;
use crate::item::request::{Exchange, Give, Receive, TxnError};
use crate::item::txn::{Counterpart, EconomyReason, ItemTxn};
use crate::item::{Container, ItemInstance, SlotRef};
use crate::random_stream::FRandomStream;
use crate::violation::{Severity, ViolationKind};
use crate::zone::channel_info::fact_i32;

/// Why a dismantling changes items and gold: the body's own numbers (give 10, remove 8, gold 17).
pub const REASON: EconomyReason = EconomyReason::Profession {
    gain: EGiveItemType::ExchangeSystem,
    removal: EItemDeleteOperationType::DeleteOperationDismantle,
    fee: EGoldLossType::Dismantle,
};

/// The item qualities no rule takes (the body's bit set).
const REFUSED_CLASSES: [i32; 4] = [5, 35, 38, 41];
/// The kinds of accessories, which must not be upgraded at all.
const ACCESSORY_KINDS: std::ops::RangeInclusive<i32> = 91..=94;
/// The highest upgrade level of any other item.
const MAXIMUM_UPGRADE: i32 = 6;

/// The code of a carried-out dismantling.
pub const DONE: i32 = fact_i32(facts::UDP_DISMANTLE_RESULT_DONE);

/// `Client_DismantleResult.iResultCode` of a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DismantleRefusal {
    /// No rule, no slot or no item.
    BadRequest,
    /// The rule has no reward that can be drawn.
    NoReward,
    /// The rule is off.
    RuleOff,
    /// A slot outside the inventory.
    BadSlot,
    /// The item is protected, timed or bound by its flag, which its window shows.
    Forbidden,
    /// The slot holds another item, or the item may not be dismantled.
    NotAllowed,
    /// The item is of another quality.
    OtherQuality,
    /// Not enough gold.
    Gold,
    /// Not enough free weight.
    Weight,
    /// Not enough free slots.
    InventoryFull,
    /// The item could not be taken.
    NotRemoved,
    /// The character is busy.
    Busy,
}

impl DismantleRefusal {
    /// The answer's code.
    pub fn code(self) -> i32 {
        fact_i32(match self {
            Self::BadRequest | Self::NoReward => facts::UDP_DISMANTLE_RESULT_BAD_REQUEST,
            Self::RuleOff => facts::UDP_DISMANTLE_RESULT_RULE_OFF,
            Self::BadSlot | Self::Forbidden | Self::NotAllowed => {
                facts::UDP_DISMANTLE_RESULT_NOT_ALLOWED
            }
            Self::OtherQuality => facts::UDP_DISMANTLE_RESULT_OTHER_QUALITY,
            Self::Gold => facts::UDP_DISMANTLE_RESULT_GOLD,
            Self::Weight => facts::UDP_DISMANTLE_RESULT_WEIGHT,
            Self::InventoryFull => facts::UDP_DISMANTLE_RESULT_INVENTORY_FULL,
            Self::NotRemoved => facts::UDP_DISMANTLE_RESULT_NOT_REMOVED,
            Self::Busy => facts::UDP_DISMANTLE_RESULT_BUSY,
        })
    }
}

impl DismantleRefusal {
    /// The violation a refusal records (R-SEC-3): a request a client that follows its own window never
    /// sends; `None` for normal play and for a race with another change.
    pub fn violation(self) -> Option<(ViolationKind, Severity)> {
        match self {
            Self::BadRequest | Self::BadSlot => {
                Some((ViolationKind::MalformedPacket, Severity::Medium))
            }
            Self::Forbidden => Some((ViolationKind::UnexpectedMessage, Severity::Low)),
            _ => None,
        }
    }
}

/// A dismantling, for its records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DismantleNotice {
    /// The gold paid.
    pub cost: Gold,
    /// `GoldCarryCap`.
    pub cap: Gold,
    /// The reward the answer names: the last one given.
    pub reward: ProfessionReward,
}

/// Whether the held item may not be dismantled at all (slot checks of the body).
fn is_forbidden(held: &ItemInstance) -> bool {
    let barred = matches!(
        held.flag,
        ItemFlag::ItemFlagDuplicate
            | ItemFlag::ItemFlagRented
            | ItemFlag::ItemFlagSealed
            | ItemFlag::ItemFlagNft
            | ItemFlag::ItemFlagWaitingprocess
    );
    barred || held.expires_at.is_some() || is_protected(held.flag)
}

/// The dismantling `params` ask for by `rule`; the stream of `seed` draws the rewards, once the checks
/// passed.
///
/// # Errors
/// [`DismantleRefusal`], the first check that fails.
pub fn plan(
    who: &InstancePlayer,
    params: &social::ServerRunDismantleParams,
    rule: Option<&DismantleRule>,
    content: &Content,
    now: Timestamp,
    seed: impl FnOnce() -> u32,
) -> Result<(ItemTxn, DismantleNotice), DismantleRefusal> {
    use DismantleRefusal as Refusal;
    let player = &who.player;
    let item = ItemId(params.item_id.unwrap_or(0));
    let index = params.slot_index.unwrap_or(0);
    let rule = rule
        .filter(|_| item.0 > 0 && index != -1)
        .ok_or(Refusal::BadRequest)?;
    if rule.rewards.rewards.is_empty() {
        return Err(Refusal::NoReward);
    }
    if !rule.is_active {
        return Err(Refusal::RuleOff);
    }
    // The body refuses while a skill is applied: here a cast that is open (`guessed`).
    let is_casting = player.unit.combat.open_cast.is_some();
    if player.is_kept_from_craft() || is_casting || is_going(who) {
        return Err(Refusal::Busy);
    }
    let at = u16::try_from(index)
        .ok()
        .and_then(|index| SlotRef::new(Container::Inventory, index))
        .ok_or(Refusal::BadSlot)?;
    let held = player
        .inventory
        .get(at)
        .filter(|held| held.item == item)
        .ok_or(Refusal::NotAllowed)?;
    if is_forbidden(held) {
        return Err(Refusal::Forbidden);
    }
    if held.is_test_shop_item {
        return Err(Refusal::NotAllowed);
    }
    let def = content
        .items
        .get(item)
        .filter(|def| def.gear.quality == rule.item_class)
        .ok_or(Refusal::OtherQuality)?;
    let (upgrade, _) = upgrade_level(&def.item.name, def.gear.quality);
    let highest = if ACCESSORY_KINDS.contains(&def.item.kind) {
        0
    } else {
        MAXIMUM_UPGRADE
    };
    if REFUSED_CLASSES.contains(&def.gear.quality) || upgrade > highest {
        return Err(Refusal::NotAllowed);
    }
    if rule.price > player.gold {
        return Err(Refusal::Gold);
    }
    if player.weight.carried.saturating_add(rule.required_weight) > player.weight.maximum {
        return Err(Refusal::Weight);
    }
    if player.inventory.free_slots(Container::Inventory) < rule.rewards.slots() {
        return Err(Refusal::InventoryFull);
    }
    let stream = &mut FRandomStream::with_seed(seed());
    let rewards: Vec<(ItemId, &ProfessionReward)> = given_of(&rule.rewards, content, stream, false)
        .map_err(|_| Refusal::NoReward)?
        .into_iter()
        .filter(|reward| reward.amount > 0)
        .filter_map(|reward| Some((reward.item?, reward)))
        .collect();
    let named = rewards.last().ok_or(Refusal::NoReward)?.1;
    let exchange = Exchange {
        receive: rewards
            .iter()
            .map(|(item, reward)| Receive::New(new_item(reward, *item, now, content)))
            .collect(),
        give: vec![Give { at, count: 1 }],
        gold_delta: rule.price.0.saturating_neg(),
        reason: REASON,
        counterpart: Counterpart::None,
    };
    let notice = DismantleNotice {
        cost: rule.price,
        cap: content.mechanics.gold_carry_cap(),
        reward: *named,
    };
    planned(player, content, exchange)
        .map(|txn| (txn, notice))
        .map_err(|error| match error {
            TxnError::SlotLocked(_) => Refusal::Busy,
            TxnError::Overweight => Refusal::Weight,
            TxnError::NoRoom => Refusal::InventoryFull,
            error => {
                tracing::error!(
                    character_id = player.character.0,
                    rule = rule.asset,
                    %error,
                    "dismantling refused by the item core"
                );
                Refusal::NotRemoved
            }
        })
}
