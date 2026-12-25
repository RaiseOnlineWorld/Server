//! Durability: the port of `ItemWoreOut` (K141; `docs/phase-3/formulas-skill-damage.md` (`fsd`) §8,
//! body `0x14579C830`) and the repair price (`fpl` §6.4, `GetNeedRepairGold` `0x14552F640`).
//!
//! **Wear** ([`wear_amount`], [`wear`]): `trunc(sqrtss(f32(damage) × 0.05))` in single precision.
//! Observed 193 of 193 in the official session 2026-12-12 (`official-session-mining.md` §2): it
//! replaces the "−1 per landed basic hit" of pre-flight M18, which held only for 20-HP targets.
//! The damage is the applied amount of the HP change (`fsd` §8.3): against an NPC after the clamp to
//! its remaining HP; against a player before the victim's own reductions. The caller (Task 24's HP
//! change) passes it; a miss, a heal, a raw change, a change without a source and an over-time tick
//! wear nothing (the caller does not call).
//!
//! **Restore** ([`restore`]): the body's types 3 (to the maximum) and 4 (by percent). The store callee
//! `0x1457BCFA0` holds the new duration at the row's maximum and writes and sends nothing for a duration
//! that does not change, nor for the kinds [`super::NOT_REPAIRED`] (read 2026-12-22).
//!
//! **Notify.** The body's low-durability notice (the percent of the maximum falls into 65..=69 or
//! 25..=29) is a flag of the change ([`DurabilityChange::notify`]). The callee that names its record
//! (`0x1457BCFA0`) was not read, so no record is sent for it (R-PROTO-1; the captured wear sends
//! s2c 0x34/0x00 only).

use ro_content::{ItemDef, ItemTable};
use ro_util::{Gold, ItemSerial};

use crate::item::{Container, Inventory, SlotRef};
use crate::player::stats::arith::{cvtt, cvtt64};
use crate::player::stats::is_shield;

/// `0.05f` (`0x3D4CCCCD` at `0x148F773E4`): the share of the damage under the square root.
const WEAR_FACTOR: f32 = 0.05;
/// The slot order table at `0x14BEEC430`: the weapons, the five armour slots, the seven gathering
/// tools (`fsd` §8.2).
const WEAR_SLOTS: [u16; 14] = [6, 8, 1, 4, 10, 12, 13, 24, 25, 26, 27, 28, 29, 30];
/// How many of [`WEAR_SLOTS`] a dealt hit visits (type 1: the weapons).
const DEALT_SLOTS: usize = 2;
/// The gathering-tool slots: a hit touches none of them (`fsd` §8.2), a turn at a node wears one
/// ([`wear_tool`]).
const TOOL_SLOTS: std::ops::RangeInclusive<u16> = 24..=30;
/// The weapon slots.
const WEAPON_SLOTS: [u16; 2] = [6, 8];
/// The percent bands of the low-durability notice (`fsd` §8.2).
const NOTIFY_BANDS: [std::ops::RangeInclusive<i32>; 2] = [65..=69, 25..=29];
/// The width of a notice step (`p / 5`).
const NOTIFY_STEP: i32 = 5;
/// `0.75f` of the repair price (`fpl` §6.4).
const REPAIR_EXPONENT: f32 = 0.75;
/// `0.0001f` of the repair price.
const REPAIR_LINEAR: f32 = 0.0001;
/// The `− 10` of `(BuyPrice − 10)`.
const REPAIR_PRICE_OFFSET: i64 = 10;

/// The durability one HP change of `damage` costs: `trunc(sqrtss(f32(damage) × 0.05))` (`fsd`
/// §8.1). The body is called only with the positive amount of a damaging change; 0 for anything
/// else.
pub fn wear_amount(damage: i32) -> i32 {
    if damage <= 0 {
        return 0;
    }
    // CVTDQ2PS of the body: the same rounding to nearest.
    let f = damage as f32;
    cvtt((f * WEAR_FACTOR).sqrt())
}

/// Who wears: the unit that dealt the damage (the body's type 1) or the unit that took it (type
/// 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WearKind {
    /// Type 1: the weapons in slots 6 and 8, not a shield.
    Dealt,
    /// Type 2: the armour slots 1, 4, 10, 12, 13 and a shield worn in slot 6 or 8.
    Taken,
}

/// How a restore sets the duration (the body's types 3 and 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restore {
    /// Type 3: to the content row's `Duration` (the maximum).
    Full,
    /// Type 4: plus `idiv(maximum × percent, 100)`.
    Percent(i32),
}

/// One changed duration: a Consume `SetDuration` and its s2c 0x34 push.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DurabilityChange {
    /// The slot.
    pub at: SlotRef,
    /// The item expected there.
    pub serial: ItemSerial,
    /// The duration before.
    pub from: i32,
    /// The duration after, not negative.
    pub to: i32,
    /// The body's low-durability notice (module documentation).
    pub notify: bool,
}

/// `trunc(f64(d) × (1.0 / f64(max)) × 100.0)`.
fn percent_of_maximum(duration: i32, maximum: i32) -> i32 {
    cvtt64(f64::from(duration) * (1.0 / f64::from(maximum)) * 100.0)
}

/// The notice of a wear from `old` to `new` of an item whose maximum is `maximum` (`fsd` §8.2).
fn notice(old: i32, new: i32, maximum: i32) -> bool {
    if maximum <= 0 {
        return false;
    }
    let p_new = percent_of_maximum(new, maximum);
    let p_old = percent_of_maximum(old, maximum);
    p_new / NOTIFY_STEP != p_old / NOTIFY_STEP
        && NOTIFY_BANDS.iter().any(|band| band.contains(&p_new))
}

/// The visited slots of `WEAR_SLOTS` with an item and its content row.
fn visited<'a>(
    inventory: &'a Inventory,
    items: &'a ItemTable,
    count: usize,
) -> impl Iterator<Item = (SlotRef, &'a crate::item::ItemInstance, &'a ItemDef)> + 'a {
    WEAR_SLOTS.iter().take(count).filter_map(move |index| {
        let at = SlotRef::new(Container::Equipment, *index)?;
        let item = inventory.get(at)?;
        let def = items.get(item.item)?;
        Some((at, item, def))
    })
}

/// The changes a wear of `kind` by `damage` makes on the worn items of `inventory` (`fsd` §8.2): a
/// wear of 0 changes nothing; a slot wears only when it holds an item with duration left, to
/// `old − wear`, or 0 when the wear reaches it.
pub fn wear(
    inventory: &Inventory,
    items: &ItemTable,
    kind: WearKind,
    damage: i32,
) -> Vec<DurabilityChange> {
    let amount = wear_amount(damage);
    if amount == 0 {
        return Vec::new();
    }
    let count = match kind {
        WearKind::Dealt => DEALT_SLOTS,
        WearKind::Taken => WEAR_SLOTS.len(),
    };
    visited(inventory, items, count)
        .filter(|(at, _, def)| {
            let index = at.index();
            let tool = TOOL_SLOTS.contains(&index);
            let weapon = WEAPON_SLOTS.contains(&index);
            let shield = is_shield(def);
            match kind {
                WearKind::Dealt => !shield,
                WearKind::Taken => !tool && (!weapon || shield),
            }
        })
        .filter_map(|(at, item, def)| worn(at, item, def, amount))
        .collect()
}

/// The wear of the gathering tool `serial` by one turn, as a hit of `damage` wears a weapon.
pub fn wear_tool(
    inventory: &Inventory,
    items: &ItemTable,
    serial: ItemSerial,
    damage: i32,
) -> Option<DurabilityChange> {
    let amount = wear_amount(damage);
    let (at, item, def) = visited(inventory, items, WEAR_SLOTS.len())
        .find(|(at, item, _)| TOOL_SLOTS.contains(&at.index()) && item.serial == serial)?;
    (amount > 0).then(|| worn(at, item, def, amount)).flatten()
}

/// `item` worn by `amount`; `None` for one that is broken already.
fn worn(
    at: SlotRef,
    item: &crate::item::ItemInstance,
    def: &ItemDef,
    amount: i32,
) -> Option<DurabilityChange> {
    let old = item.duration;
    if old <= 0 {
        return None;
    }
    let to = old.saturating_sub(amount).max(0);
    Some(DurabilityChange {
        at,
        serial: item.serial,
        from: old,
        to,
        notify: to == 0 || notice(old, to, def.item.duration),
    })
}

/// The changes a restore makes on the worn items of `inventory`: every visited slot (all 14) with an
/// item that misses durability, broken ones among them, always notified (`fsd` §8.2 types 3 and 4), held
/// at the maximum.
pub fn restore(inventory: &Inventory, items: &ItemTable, how: Restore) -> Vec<DurabilityChange> {
    visited(inventory, items, WEAR_SLOTS.len())
        .filter(|(_, _, def)| !super::NOT_REPAIRED.contains(&def.item.kind))
        .filter_map(|(at, item, def)| {
            let maximum = def.item.duration;
            let to = match how {
                Restore::Full => maximum,
                Restore::Percent(percent) => {
                    let added = i64::from(maximum).checked_mul(i64::from(percent))? / 100;
                    let raised = i64::from(item.duration).checked_add(added)?;
                    i32::try_from(raised.min(i64::from(maximum))).ok()?
                }
            };
            (to > item.duration).then_some(DurabilityChange {
                at,
                serial: item.serial,
                from: item.duration,
                to,
                notify: true,
            })
        })
        .collect()
}

/// The repair price of an item whose content row has `buy_price` and the maximum duration `maximum`,
/// at duration `current` (`fpl` §6.4, `GetNeedRepairGold` `0x14552F640`, before the premium's discount,
/// which the repair takes off; the clan term is Phase 6): 0 when nothing is missing; else
/// `trunc(((powf(f32(BuyPrice), 0.75) + f32(BuyPrice − 10) × 0.0001) × f32(maximum − current)) /
/// f32(maximum))`, in single precision, at least 0.
pub fn repair_price(buy_price: Gold, current: i32, maximum: i32) -> Gold {
    if maximum == current {
        return Gold(0);
    }
    // cvtsi2ss of the body (BuyPrice is an i32 column): the same rounding to nearest.
    let (price, offset) = (
        buy_price.0 as f32,
        buy_price.0.saturating_sub(REPAIR_PRICE_OFFSET) as f32,
    );
    let (missing, whole) = (
        i64::from(maximum).saturating_sub(i64::from(current)) as f32,
        maximum as f32,
    );
    let cost = cvtt(((price.powf(REPAIR_EXPONENT) + offset * REPAIR_LINEAR) * missing) / whole);
    Gold(i64::from(cost.max(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notice_marks_the_two_bands() {
        // 70 % -> 69 %: a new band and a new step.
        assert!(notice(700, 690, 1000));
        // Inside the band but the same step of 5.
        assert!(!notice(690, 680, 1000));
        // Outside the bands.
        assert!(!notice(600, 590, 1000));
        assert!(notice(300, 290, 1000));
        assert!(!notice(300, 290, 0), "no maximum");
    }
}
