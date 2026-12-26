//! `Server_RunCraftingExchange(CraftingExchangeInfo)` (`0x1456D2AA0`): the checks in the body's order,
//! the draw, the bonuses and the one Exchange that takes the materials and the gold and gives the
//! rewards.
//!
//! Beside the official checks an input from the test shop is refused (K59), and what the item core
//! refuses: a protected item, more weight than the character carries.

use jiff::{SignedDuration, Timestamp};
use ro_content::Content;
use ro_content::profession::{
    CraftingRecipe, ProfessionReward, REWARD_RATE_SUM, RewardList, level_of,
};
use ro_protocol::enums::{
    CraftSytemType, EGiveItemType, EGoldLossType, EItemDeleteOperationType, MerchantState,
};
use ro_protocol::facts;
use ro_util::{Gold, ItemId};

use super::wire::sockets;
use crate::instance::InstancePlayer;
use crate::item::binding::may_be_used_up;
use crate::item::request::{Exchange, Give, Receive, TxnAction, TxnError, TxnLimits, TxnRequest};
use crate::item::txn::{Counterpart, EconomyReason, ItemTxn, TxnId};
use crate::item::{Container, NewItem, SlotRef, plan as plan_txn};
use crate::player::Player;
use crate::player::tcp_out::MOUNT_NONE;
use crate::random_stream::FRandomStream;
use crate::violation::{Severity, ViolationKind};
use crate::zone::channel_info::fact_i32;

/// Why a craft changes items and gold: the body's own numbers (give 7, remove 12, gold 14).
pub const REASON: EconomyReason = EconomyReason::Profession {
    gain: EGiveItemType::ObjectDrop,
    removal: EItemDeleteOperationType::DeleteOperationCraftingExchange,
    fee: EGoldLossType::Crafting,
};

const SECONDS_PER_MINUTE: i64 = 60;

/// Why nothing is crafted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CraftRefusal {
    /// The body ends without an answer.
    Silent,
    /// The channel's rules switch crafting off; no answer, as with the body's own switch.
    Disabled,
    /// The request names no recipe, or one the client's window does not show on this server: of another
    /// server's list, or switched off (K65 27-A).
    UnknownRecipe,
    /// `Client_CraftExchangeResult.iResultCode`.
    Busy,
    /// Not enough free weight.
    Weight,
    /// Not enough gold.
    Gold,
    /// `cLoseType` names no profession.
    LostExperience,
    /// The first stack of a material is too small.
    NotEnoughMaterial,
    /// A material is not in the inventory.
    MissingMaterial,
    /// A material cannot be taken, or no reward can be drawn.
    ExchangeFailed,
    /// The profession's level or experience.
    Profession,
    /// Not enough free slots.
    InventoryFull,
    /// The character rides.
    Mounted,
    /// No craft was started.
    NotStarted,
    /// The craft started too short a time ago.
    TooEarly,
    /// The profession's cooldown runs.
    Cooldown,
    /// The character's level.
    CharacterLevel,
    /// The character's ROW Assistant runs (PN 5.0.4, official; P9-185). Its code is the busy one
    /// (`guessed`: the official answer is not published).
    AssistantRuns,
}

impl CraftRefusal {
    /// The answer's code; `None` for no answer.
    pub fn code(self) -> Option<i32> {
        Some(fact_i32(match self {
            Self::Silent | Self::Disabled => return None,
            Self::UnknownRecipe | Self::Busy | Self::AssistantRuns => {
                facts::UDP_CRAFTING_RESULT_BUSY
            }
            Self::Weight => facts::UDP_CRAFTING_RESULT_WEIGHT,
            Self::Gold => facts::UDP_CRAFTING_RESULT_GOLD,
            Self::LostExperience => facts::UDP_CRAFTING_RESULT_LOST_EXPERIENCE,
            Self::NotEnoughMaterial => facts::UDP_CRAFTING_RESULT_NOT_ENOUGH_MATERIAL,
            Self::MissingMaterial => facts::UDP_CRAFTING_RESULT_MISSING_MATERIAL,
            Self::ExchangeFailed => facts::UDP_CRAFTING_RESULT_EXCHANGE_FAILED,
            Self::Profession => facts::UDP_CRAFTING_RESULT_PROFESSION,
            Self::InventoryFull => facts::UDP_CRAFTING_RESULT_INVENTORY_FULL,
            Self::Mounted => facts::UDP_CRAFTING_RESULT_MOUNTED,
            Self::NotStarted => facts::UDP_CRAFTING_RESULT_NOT_STARTED,
            Self::TooEarly => facts::UDP_CRAFTING_RESULT_TOO_EARLY,
            Self::Cooldown => facts::UDP_CRAFTING_RESULT_COOLDOWN,
            Self::CharacterLevel => facts::UDP_CRAFTING_RESULT_CHARACTER_LEVEL,
        }))
    }
}

impl CraftRefusal {
    /// The violation a refusal records (R-SEC-3): a recipe no window shows. The server chooses the
    /// materials, and a request can come too early by latency, so every other refusal is normal play.
    pub fn violation(self) -> Option<(ViolationKind, Severity)> {
        (self == Self::UnknownRecipe).then_some((ViolationKind::MalformedPacket, Severity::Medium))
    }
}

/// The code of a carried-out craft.
pub const DONE: i32 = fact_i32(facts::UDP_CRAFTING_RESULT_DONE);

/// What a craft does beside its Exchange, for its records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftNotice {
    /// The gold paid.
    pub cost: Gold,
    /// `GoldCarryCap`.
    pub cap: Gold,
    /// The profession that cools down, and until when.
    pub cooldown: Option<(CraftSytemType, Timestamp)>,
    /// The end its cooldown had before, set back when the Exchange is refused.
    pub cooldown_before: Option<Timestamp>,
    /// The experience given up.
    pub lost: Option<(CraftSytemType, i64)>,
    /// The experience gained.
    pub gained: Option<(CraftSytemType, i64)>,
    /// The items given, in their order.
    pub given: Vec<ItemId>,
}

impl Player {
    /// Whether the character may neither craft nor dismantle: dead, gathering, at a stall, trading, or
    /// an Exchange waits.
    pub(super) fn is_kept_from_craft(&self) -> bool {
        self.is_dead()
            || self.activity.merchant != MerchantState::MerchantStateNone
            || self.is_busy()
    }
}

/// Whether `who` is on its way out of the zone.
pub(super) fn is_going(who: &InstancePlayer) -> bool {
    who.transfer_pending() || who.is_leaving()
}

/// The first inventory slot that holds `item`.
fn first_stack(player: &Player, item: ItemId) -> Option<SlotRef> {
    player
        .inventory
        .iter(Container::Inventory)
        .find(|(_, held)| held.item == item)
        .map(|(at, _)| at)
}

/// The rewards of `list` that are given: all of them, or the one that is drawn. An item no table knows
/// is left out of a full list and spoils a draw; `may_be_nothing`: a drawn reward without an item gives
/// nothing (the extra list).
///
/// # Errors
/// [`CraftRefusal::ExchangeFailed`].
pub(super) fn given_of<'a>(
    list: &'a RewardList,
    content: &Content,
    stream: &mut FRandomStream,
    may_be_nothing: bool,
) -> Result<Vec<&'a ProfessionReward>, CraftRefusal> {
    let known = |reward: &&ProfessionReward| {
        reward
            .item
            .is_some_and(|item| content.items.get(item).is_some())
    };
    if list.rewards.is_empty() {
        return Ok(Vec::new());
    }
    if list.gives_all {
        return Ok(list.rewards.iter().filter(known).collect());
    }
    let drawn = list
        .drawn(stream.rand_range(0, REWARD_RATE_SUM - 1))
        .ok_or(CraftRefusal::ExchangeFailed)?;
    if may_be_nothing && drawn.item.is_none() {
        return Ok(Vec::new());
    }
    Some(drawn)
        .filter(known)
        .map(|reward| vec![reward])
        .ok_or(CraftRefusal::ExchangeFailed)
}

/// `reward` as a new item. `ExpirationTime` counts minutes from now (`guessed`: 1440 … 43200 are 1 …
/// 30 days).
pub(super) fn new_item(
    reward: &ProfessionReward,
    item: ItemId,
    now: Timestamp,
    content: &Content,
) -> NewItem {
    let lives = i64::from(reward.expiration_time).saturating_mul(SECONDS_PER_MINUTE);
    let pieces = content
        .items
        .get(item)
        .map_or(reward.amount, |def| reward.pieces(def));
    NewItem {
        flag: reward.flag,
        runes: sockets(reward),
        remaining_rental_time: reward.remaining_rental_time,
        expires_at: (lives > 0)
            .then(|| now.checked_add(SignedDuration::from_secs(lives)).ok())
            .flatten(),
        ..NewItem::plain(item, pieces, reward.duration)
    }
}

/// Plans `exchange` for `player`.
pub(super) fn planned(
    player: &Player,
    content: &Content,
    exchange: Exchange,
) -> Result<ItemTxn, TxnError> {
    plan_txn(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, content.mechanics.gold_carry_cap()),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Exchange(exchange),
        },
    )
}

/// Whether the profession of `recipe` is far enough (`MinCraftLevel`, `NeedCraftTypeAndXPInfo`).
fn is_skilled(player: &Player, recipe: &CraftingRecipe, content: &Content) -> bool {
    let experience = |kind| player.professions.get(kind).map(|row| row.experience);
    let level = recipe
        .profession_asset
        .as_deref()
        .and_then(|asset| content.professions.levels(asset))
        .zip(experience(recipe.crafting_type))
        .map_or(0, |(levels, held)| level_of(levels, held));
    (recipe.crafting_type == CraftSytemType::None || level >= recipe.minimum_crafting_level)
        && recipe.required_experience.iter().all(|(kind, required)| {
            *kind == CraftSytemType::None || experience(*kind).is_none_or(|held| held >= *required)
        })
}

/// Whether the craft of `recipe` ran long enough: `now − start ≥ (int)(time × 0.75)`.
fn ran_long_enough(
    player: &Player,
    recipe: &CraftingRecipe,
    content: &Content,
    started_at: i64,
    now: Timestamp,
) -> bool {
    /// The share of the time that must have passed.
    #[expect(clippy::cast_precision_loss, reason = "75")]
    const SHARE: f32 = facts::UDP_CRAFTING_START_TIME_PERCENT as f32 / 100.0;
    if recipe.success_time_s <= 0.0 {
        return true;
    }
    #[expect(clippy::cast_possible_truncation, reason = "cvttss2si of the body")]
    let required = (player.craft_seconds(recipe, content) * SHARE) as i64;
    now.as_second().saturating_sub(started_at) >= required
}

/// The checks before anything is drawn, in the body's order.
fn admitted(
    who: &InstancePlayer,
    recipe: &CraftingRecipe,
    content: &Content,
    now: Timestamp,
) -> Result<(), CraftRefusal> {
    use CraftRefusal as Refusal;
    let player = &who.player;
    let cooldown = player
        .professions
        .get(recipe.crafting_type)
        .and_then(|row| row.cooldown_ends_at);
    let started_at = player.professions.started_at();
    let slots = recipe
        .rewards
        .slots()
        .saturating_add(recipe.extra_rewards.slots())
        .saturating_add(1);
    let heavier = player.weight.carried.saturating_add(recipe.required_weight);
    let refusals = [
        (player.is_kept_from_craft() || is_going(who), Refusal::Busy),
        (
            recipe.cooldown_minutes > 0
                && recipe.crafting_type != CraftSytemType::None
                && cooldown.is_some_and(|ends_at| now < ends_at),
            Refusal::Cooldown,
        ),
        (player.activity.mount_item != MOUNT_NONE, Refusal::Mounted),
        (started_at.is_none(), Refusal::NotStarted),
        (
            started_at.is_some_and(|at| !ran_long_enough(player, recipe, content, at, now)),
            Refusal::TooEarly,
        ),
        (
            recipe.required_level > player.level,
            Refusal::CharacterLevel,
        ),
        (!is_skilled(player, recipe, content), Refusal::Profession),
        (
            recipe.required_weight != 0 && heavier > player.weight.maximum,
            Refusal::Weight,
        ),
        (recipe.price > player.gold, Refusal::Gold),
        (
            player.professions.get(recipe.lost_crafting_type).is_none(),
            Refusal::LostExperience,
        ),
        (recipe.rewards.rewards.is_empty(), Refusal::Silent),
        (
            player.inventory.free_slots(Container::Inventory) < slots,
            Refusal::InventoryFull,
        ),
    ];
    refusals
        .into_iter()
        .find(|(applies, _)| *applies)
        .map_or(Ok(()), |(_, refusal)| Err(refusal))
}

/// The materials of `recipe`: each from the first slot that holds it.
fn materials(player: &Player, recipe: &CraftingRecipe) -> Result<Vec<Give>, CraftRefusal> {
    let mut give: Vec<Give> = Vec::with_capacity(recipe.inputs.len());
    let mut missing = false;
    for input in &recipe.inputs {
        let held = first_stack(player, input.item)
            .and_then(|at| player.inventory.get(at).map(|held| (at, held)));
        let Some((at, held)) = held else {
            missing = true;
            continue;
        };
        if held.amount < input.amount {
            return Err(CraftRefusal::NotEnoughMaterial);
        }
        match give.iter_mut().find(|give| give.at == at) {
            Some(give) => give.count = give.count.saturating_add(input.amount),
            None => give.push(Give {
                at,
                count: input.amount,
            }),
        }
    }
    if missing {
        return Err(CraftRefusal::MissingMaterial);
    }
    let usable = give.iter().all(|give| {
        player.inventory.get(give.at).is_some_and(|held| {
            held.amount >= give.count && !held.is_test_shop_item && may_be_used_up(held.flag)
        })
    });
    if !usable {
        return Err(CraftRefusal::ExchangeFailed);
    }
    Ok(give)
}

/// The craft of `recipe` at `now`; the stream of `seed` draws the rewards and the double experience. The seed
/// is drawn once the checks passed: a refused request draws none.
///
/// # Errors
/// [`CraftRefusal`], the first check that fails.
pub fn plan(
    who: &InstancePlayer,
    recipe: &CraftingRecipe,
    content: &Content,
    now: Timestamp,
    seed: impl FnOnce() -> u32,
) -> Result<(ItemTxn, CraftNotice), CraftRefusal> {
    admitted(who, recipe, content, now)?;
    let player = &who.player;
    let give = materials(player, recipe)?;
    let stream = &mut FRandomStream::with_seed(seed());
    let mut rewards = given_of(&recipe.rewards, content, stream, false)?;
    rewards.extend(given_of(&recipe.extra_rewards, content, stream, true)?);
    let rewards: Vec<(ItemId, &ProfessionReward)> = rewards
        .into_iter()
        .filter_map(|reward| Some((reward.item?, reward)))
        .collect();
    let kind = recipe.crafting_type;
    let has_profession = kind != CraftSytemType::None;
    let cooldown = (recipe.cooldown_minutes > 0 && has_profession)
        .then(|| {
            let minutes = player.craft_cooldown_minutes(recipe, content);
            let lasts = SignedDuration::from_secs(minutes.saturating_mul(SECONDS_PER_MINUTE));
            now.checked_add(lasts).ok()
        })
        .flatten();
    let lost = (recipe.lost_experience != 0 && recipe.lost_crafting_type != CraftSytemType::None)
        .then_some((recipe.lost_crafting_type, recipe.lost_experience));
    let gained = (recipe.gained_experience != 0 && has_profession)
        .then(|| player.craft_experience(kind, recipe.gained_experience, content, stream))
        .filter(|gained| *gained != 0)
        .map(|gained| (kind, gained));
    let cost = player.craft_cost(recipe.price, content);
    let exchange = Exchange {
        receive: rewards
            .iter()
            .map(|(item, reward)| Receive::New(new_item(reward, *item, now, content)))
            .collect(),
        give,
        gold_delta: cost.0.saturating_neg(),
        reason: REASON,
        counterpart: Counterpart::None,
    };
    let notice = CraftNotice {
        cost,
        cap: content.mechanics.gold_carry_cap(),
        cooldown: cooldown.map(|ends_at| (kind, ends_at)),
        cooldown_before: player
            .professions
            .get(kind)
            .and_then(|row| row.cooldown_ends_at),
        lost,
        gained,
        given: rewards.iter().map(|(item, _)| *item).collect(),
    };
    planned(player, content, exchange)
        .map(|txn| (txn, notice))
        .map_err(|error| match error {
            TxnError::SlotLocked(_) => CraftRefusal::Busy,
            TxnError::Overweight => CraftRefusal::Weight,
            TxnError::NoRoom => CraftRefusal::InventoryFull,
            TxnError::Protected => CraftRefusal::ExchangeFailed,
            error => {
                tracing::error!(
                    character_id = player.character.0,
                    recipe = recipe.asset,
                    %error,
                    "craft refused by the item core"
                );
                CraftRefusal::ExchangeFailed
            }
        })
}
