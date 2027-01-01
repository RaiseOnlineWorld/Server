//! The classic anvil (`ServerUprageItemBp`): grade, refinement, refined grade, restoration and enchant.
//!
//! **The meaning of `Type`** (verified in the client's bytecode, Q-UP-10 of `docs/phase-4/RE-queue.md`):
//! the window has two call sites. Preview sends 2 at once; Confirm sends 1, only after the OK of its
//! dialog. The server half of the event in the shipped Blueprint answers a success with the committed
//! result only for 1. So 1 commits, 2 is a dry run that changes nothing, and every other value, which no
//! client sends, is refused. Steps 4 and 5 of `docs/phase-4/upgrade-parity.md` confirm it on the wire.
//!
//! **What is laid in.** `SlotScrollArray` names the scroll, the shards and the booster in one list:
//! - exactly one scroll the item takes;
//! - the shards a grade upgrade from +6 on needs, in any number of stacks. Shards that are not needed
//!   are left alone: the client's handler takes no shard by itself;
//! - at most one booster. The client's handler takes one piece of everything in the list but shards, so
//!   an item without a part in the upgrade is refused, never ignored: a second scroll too, also one that
//!   fits by its fee and has no chance or result.
//!
//! **Boosters.** The refined classes have their own two (`IsUpgradeBoosterUseable` `0x145745C60`). A
//! booster or a paid price that does not raise the capped chance is refused instead of taken (guessed,
//! registered). A guaranteed scroll carries the grade it is
//! made for in its duration, as the relic coupon does (`0x1457BA9D0` compares the coupon's duration
//! with the recipe's next grade); that the anvil's scrolls work the same way is guessed: without the
//! rule a scroll of +7 would guarantee +10.
//!
//! **The paid chance** (`PriceType`, `PriceValue`): `maximum_bonus × price / maximum_price` percent of
//! the base chance, as the window's slider maps both, computed exactly in integers (P9-327). Gold is
//! taken in the attempt's own Exchange; experience and battle points travel in the same transaction as its
//! price ([`ro_db::PricePoints`], P9-481, G-P4-61), only when the player has them: the experience within
//! its level, so the price never lowers the level. Rise Cash is not sold here.

use ro_content::{AnvilOperation, AnvilUpgrade, Content, ItemDef, NoUpgrade, UpgradeRate};
use ro_db::PricePoints;
use ro_protocol::enums::SpinBoardPriceType;
use ro_protocol::facts;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::{Gold, ItemId};

use super::chance::PaidPercent;
use super::{
    Ask, Attempt, Bonuses, Chance, Planned, Preview, UpgradeRefusal, bound_by, check_means,
    check_ready, fact, fee_of, inventory_slot, laid_item, laid_slots, renewed, take_shards,
    upgradeable,
};
use crate::instance::InstancePlayer;
use crate::item::{Give, ItemInstance, SlotRef, UpgradeOutcome};

fact!(TYPE_COMMIT: u8 = facts::UDP_UPGRADE_TYPE_COMMIT);
fact!(TYPE_PREVIEW: u8 = facts::UDP_UPGRADE_TYPE_PREVIEW);
fact!(ARCANA_SCROLL: i32 = facts::UDP_UPGRADE_ITEM_ARCANA_SCROLL);
fact!(GUARANTEED_SCROLL: i32 = facts::UDP_UPGRADE_ITEM_GUARANTEED_SCROLL);
fact!(LUCKY_CHARM: i32 = facts::UDP_UPGRADE_ITEM_LUCKY_CHARM);
fact!(GUARANTEED_REFINED_SCROLL: i32 = facts::UDP_UPGRADE_ITEM_GUARANTEED_REFINED_SCROLL);

const _: () = assert!(TYPE_COMMIT != TYPE_PREVIEW, "one value, two meanings");

/// The quality classes whose boosters are the refined ones (the mask of `0x145745C60`).
const REFINED_CLASSES: [i32; 4] = [5, 35, 38, 41];

/// The boosters of one item class.
struct BoosterPair {
    /// Adds the booster part of the rate.
    adds: ItemId,
    /// Makes the success certain.
    guarantees: ItemId,
}

/// The boosters of the plain classes.
const PLAIN: BoosterPair = BoosterPair {
    adds: ItemId(ARCANA_SCROLL),
    guarantees: ItemId(GUARANTEED_SCROLL),
};
/// The boosters of the refined classes.
const REFINED: BoosterPair = BoosterPair {
    adds: ItemId(LUCKY_CHARM),
    guarantees: ItemId(GUARANTEED_REFINED_SCROLL),
};

fn boosters_of(def: &ItemDef) -> &'static BoosterPair {
    if REFINED_CLASSES.contains(&def.gear.quality) {
        &REFINED
    } else {
        &PLAIN
    }
}

/// Whether `item` is a booster of the anvil, of either kind.
fn is_booster(item: ItemId) -> bool {
    [
        PLAIN.adds,
        PLAIN.guarantees,
        REFINED.adds,
        REFINED.guarantees,
    ]
    .contains(&item)
}

/// The kind of request `Type` names.
fn ask(kind: Option<u8>) -> Result<Ask, UpgradeRefusal> {
    match kind.unwrap_or(0) {
        TYPE_COMMIT => Ok(Ask::Commit),
        TYPE_PREVIEW => Ok(Ask::Preview),
        other => Err(UpgradeRefusal::UnknownType(other)),
    }
}

/// What lies beside the item, by its role.
struct Laid {
    upgrade: AnvilUpgrade,
    scroll: SlotRef,
    booster: Option<(SlotRef, ItemInstance)>,
    shards: Vec<Give>,
}

/// Sorts what is laid in by its role (module documentation).
fn sort_laid(
    who: &InstancePlayer,
    (main, def): (&ItemInstance, &ItemDef),
    slots: &[SlotRef],
    ask: Ask,
    content: &Content,
) -> Result<Laid, UpgradeRefusal> {
    let mut items = Vec::with_capacity(slots.len());
    for at in slots {
        items.push((*at, laid_item(&who.player, *at, main)?));
    }
    let mut scroll = None;
    let mut booster = None;
    let mut others = Vec::new();
    // Why a thing that looks like a scroll is none for this item.
    let mut unfit = None;
    for (at, item) in items {
        if is_booster(item.item) {
            if booster.replace((at, item)).is_some() {
                return Err(UpgradeRefusal::TooMany(item.item));
            }
            continue;
        }
        match content.upgrades.anvil(def, item.item) {
            Ok(upgrade) => {
                if scroll.replace((at, upgrade)).is_some() {
                    return Err(UpgradeRefusal::TooMany(item.item));
                }
            }
            Err(NoUpgrade::Scroll) => others.push((at, item)),
            Err(why) => unfit = Some(UpgradeRefusal::NoUpgrade(why)),
        }
    }
    if let Some(unfit) = unfit {
        return Err(unfit);
    }
    let Some((scroll, upgrade)) = scroll else {
        return Err(if others.is_empty() {
            UpgradeRefusal::NoScroll
        } else {
            // A scroll of another class or grade, or no scroll at all.
            UpgradeRefusal::NoUpgrade(NoUpgrade::Scroll)
        });
    };
    if let Some((_, foreign)) = others
        .iter()
        .find(|(_, item)| !content.upgrades.is_shard(item.item))
    {
        return Err(UpgradeRefusal::Foreign(foreign.item));
    }
    let shards = match ask {
        Ask::Preview => Vec::new(),
        Ask::Commit => take_shards(&others, upgrade.material)?,
    };
    Ok(Laid {
        upgrade,
        scroll,
        booster,
        shards,
    })
}

/// What the booster does to the chance: it adds its part, or it makes the success certain.
fn boosted(
    def: &ItemDef,
    upgrade: &AnvilUpgrade,
    booster: Option<&(SlotRef, ItemInstance)>,
) -> Result<(bool, bool), UpgradeRefusal> {
    let Some((_, item)) = booster else {
        return Ok((false, false));
    };
    let pair = boosters_of(def);
    let refused = Err(UpgradeRefusal::Booster(item.item));
    if item.item == pair.adds {
        Ok((true, false))
    } else if item.item == pair.guarantees
        && matches!(
            upgrade.operation,
            AnvilOperation::Grade | AnvilOperation::RefinedGrade
        )
        && item.duration == upgrade.result_grade
    {
        Ok((false, true))
    } else {
        refused
    }
}

/// What the paid chance costs: gold, or experience and battle points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PaidPrice {
    gold: Gold,
    points: Option<PricePoints>,
}

impl PaidPrice {
    /// Nothing is paid.
    const NONE: Self = Self {
        gold: Gold(0),
        points: None,
    };

    fn is_paid(&self) -> bool {
        self.gold.0 > 0 || self.points.is_some()
    }
}

/// The paid chance in percent of the base chance (an exact fraction, P9-327), and what it costs.
fn paid_chance(
    def: &ItemDef,
    kind: Option<SpinBoardPriceType>,
    price: i32,
    content: &Content,
) -> Result<(PaidPercent, PaidPrice), UpgradeRefusal> {
    let kind = kind.unwrap_or(SpinBoardPriceType::PriceNone);
    if price < 0 {
        return Err(UpgradeRefusal::BadPrice(price));
    }
    // The window names the currency of its slider also while the slider is at zero.
    if price == 0 {
        return Ok((PaidPercent::NONE, PaidPrice::NONE));
    }
    let booster = content
        .upgrades
        .external_booster(def.gear.quality, kind)
        .filter(|_| kind != SpinBoardPriceType::PriceRiseCash)
        .ok_or(UpgradeRefusal::PaidChance(kind))?;
    if price > booster.maximum_price {
        return Err(UpgradeRefusal::BadPrice(price));
    }
    let amount = i64::from(price);
    let points = |battle_points, experience| PricePoints {
        carried: None,
        battle_points,
        experience,
    };
    let paid = match kind {
        SpinBoardPriceType::PriceGold => PaidPrice {
            gold: Gold(amount),
            points: None,
        },
        SpinBoardPriceType::PriceBattlePoint => PaidPrice {
            gold: Gold(0),
            points: Some(points(amount, 0)),
        },
        SpinBoardPriceType::PriceExperience => PaidPrice {
            gold: Gold(0),
            points: Some(points(0, amount)),
        },
        SpinBoardPriceType::PriceNone | SpinBoardPriceType::PriceRiseCash => {
            return Err(UpgradeRefusal::PaidChance(kind));
        }
    };
    Ok((
        PaidPercent::of_price(price, booster.maximum_price, booster.maximum_bonus),
        paid,
    ))
}

/// Refuses points the player does not have: the battle points it holds, the experience within its level that
/// no other price holds already.
fn check_points(
    player: &crate::player::Player,
    points: Option<&PricePoints>,
    kind: Option<SpinBoardPriceType>,
) -> Result<(), UpgradeRefusal> {
    let Some(points) = points else {
        return Ok(());
    };
    if player.covers_price(points) {
        Ok(())
    } else {
        Err(UpgradeRefusal::NoPoints(
            kind.unwrap_or(SpinBoardPriceType::PriceNone),
        ))
    }
}

/// Refuses a booster that does not raise the chance of `rate` from `without` to more `with` it.
fn raises(
    rate: UpgradeRate,
    without: &Bonuses,
    with: &Bonuses,
    booster: Option<&(SlotRef, ItemInstance)>,
) -> Result<(), UpgradeRefusal> {
    match booster {
        Some((_, item)) if Chance::of(rate, with) <= Chance::of(rate, without) => {
            Err(UpgradeRefusal::Booster(item.item))
        }
        _ => Ok(()),
    }
}

/// What the request of the player `who` leads to (read-only).
///
/// # Errors
/// [`UpgradeRefusal`], the first check that failed.
pub fn plan(
    who: &InstancePlayer,
    params: &pawn::ServerUprageItemBpParams,
    content: &Content,
) -> Result<Planned, UpgradeRefusal> {
    let ask = ask(params.type_value)?;
    let at = inventory_slot(params.itemslot.unwrap_or(0))?;
    let slots = laid_slots(at, params.slot_scroll_array.iter().flatten())?;
    check_ready(who)?;
    let player = &who.player;
    let (item, def) = upgradeable(player, at, content)?;
    let laid = sort_laid(who, (&item, def), &slots, ask, content)?;
    let success = renewed(content, laid.upgrade.result, item.flag)?;
    let (booster, guaranteed) = boosted(def, &laid.upgrade, laid.booster.as_ref())?;
    let unaided = Bonuses {
        equipment_percent: player.derived.gear.set.upgrade_rate,
        ..Bonuses::default()
    };
    let with_booster = Bonuses {
        booster,
        guaranteed,
        ..unaided
    };
    let rate = laid.upgrade.rate;
    if ask == Ask::Preview {
        raises(rate, &unaided, &with_booster, laid.booster.as_ref())?;
        return Ok(Planned::Preview(Preview {
            success: laid.upgrade.result,
            failure: None,
            runes: item.runes,
            duration: 0,
        }));
    }
    let (paid_percent, price) = paid_chance(
        def,
        params.price_type,
        params.price_value.unwrap_or(0),
        content,
    )?;
    let all = Bonuses {
        paid_percent,
        ..with_booster
    };
    raises(
        rate,
        &Bonuses {
            paid_percent,
            ..unaided
        },
        &all,
        laid.booster.as_ref(),
    )?;
    let chance = Chance::of(rate, &all);
    if price.is_paid() && chance <= Chance::of(rate, &with_booster) {
        return Err(UpgradeRefusal::UselessPrice(
            params.price_value.unwrap_or(0),
        ));
    }
    let fee = fee_of(player, content, laid.upgrade.gold);
    let gold = fee
        .0
        .checked_add(price.gold.0)
        .map(Gold)
        .ok_or(UpgradeRefusal::NoGold)?;
    check_means(player, content, gold)?;
    check_points(player, price.points.as_ref(), params.price_type)?;
    let mut take = vec![Give {
        at: laid.scroll,
        count: 1,
    }];
    take.extend(laid.booster.map(|(at, _)| Give { at, count: 1 }));
    let shards = laid.shards.iter().map(|give| give.at).collect();
    take.extend(laid.shards);
    Ok(Planned::Attempt(Attempt {
        at,
        chance,
        success: bound_by(player, success, &take),
        failure: UpgradeOutcome::Destroyed,
        take,
        shards,
        gold,
        points: price.points,
        splits: false,
    }))
}
