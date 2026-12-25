//! The awake level (Phase 4 Task 27, G-P4-70; `docs/phase-4/re-item-services.md` B5, B6, B6a, A7).
//!
//! **The window.** The character window's button `btnCharacterAwakeningLevel` (`WBP_MasterHLM`) sends
//! `Server_CanAwakeLevelChange()`; the answer `Client_CanAwakeLevelcHange(MaxAwakeLevel)` opens
//! `WBP_AwakeningLevel` when the value is above 0 (`MMOPlayerController_C` `OnCanAwakeLevelChange`). The
//! value is the highest active awake level ([`ro_content::AwakeTable::max_active_level`], 10 in the
//! build); the window shows `{m_bAwakeLevel} / {MaxAwakeLevel}` and the next level's row. It is sent only
//! when asked for: sent at the entry it would open the window.
//!
//! **The upgrade.** The window's confirm sends the no-argument `Server_UpgradeAwakeLevel()`; the client
//! checks nothing, so the server does, in this order (the server's body is not read, B6a: the order and
//! what follows a success are ours, `guessed`, `docs/phase-3/guessed-values.md` rows "P4 T27"):
//!
//! 1. the player may ask (alive, not stunned, not busy: no exchange of its own waits);
//! 2. the next level's row is active (so the awake level is below the highest active one);
//! 3. its level is the row's `MainCharacterLevel` (85);
//! 4. its experience bar is full: the counter has reached the maximum it holds (`InitMaxExpValue`:
//!    `content.level_exp` of 85 at awake level 0, the awake row's `NeedMaxXP` above). This is the
//!    requirement 900010000 "Level Up" of `RequiredItemList`, which the window shows as the experience
//!    bar ([`FULL_EXPERIENCE_ITEM`], B6);
//! 5. the rest of `RequiredItemList`: Coin 900000000 as gold, Action Point 900004000 as action points,
//!    every other entry as pieces of that item in the inventory (Skill Books 389044000 in the build); a
//!    pseudo item of another character value is refused (none in the build).
//!
//! The cost goes through one Exchange of [`crate::item::txn`] (`DeleteOperationAwakeningLevelChange`,
//! `EGoldLossType::AwakeningLevelChange`) that also raises the stored awake level, sets the counter and
//! takes the action points ([`ro_db::AwakeChange`], logged as an `economy_log` row of kind 4 with the fee's
//! reason, Phase 6 Task 18); memory follows after the commit. The full bar is
//! used up: the counter keeps what was above the maximum (the level-up loop's carry,
//! [`crate::progression::level`]). Then the level records (`ChangePlayerLvlClinet` with the new awake
//! level, the two multicasts), the recalc with the new row's bonuses ([`crate::player::stats`], step 8)
//! and a save. `IsResetQuest` is false in every row and is not served.

use std::collections::BTreeMap;

use ro_content::{AwakeRequirement, Content};
use ro_db::AwakeChange;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_util::{Exp, Gold, ItemId};

use crate::item::protection::is_protected;
use crate::item::request::{Exchange, Give, TxnAction, TxnError, TxnLimits, TxnRequest};
use crate::item::txn::{Counterpart, EconomyReason, ItemTxn, TxnId};
use crate::item::{Container, plan};
use crate::loot::GOLD_ITEM;
use crate::player::Player;

/// `RequiredItemList`'s "Level Up": the experience bar must be full. The window tests `ItemNum ==
/// 900010000` and shows the bar instead of an item (`WBP_AwakeningLevel` mem 0x5c3, B6).
pub const FULL_EXPERIENCE_ITEM: ItemId = ItemId(900_010_000);

/// `RequiredItemList`'s "Action Point": a character value, not an item (the pseudo item of
/// `content.item` named Action Point, `awake_level_required_item.md`).
pub const ACTION_POINT_ITEM: ItemId = ItemId(900_004_000);

/// What an awakening changes besides the items and the gold: the stored values ([`AwakeChange`]) and the
/// experience the full bar uses up, taken from the counter memory holds when the commit is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Awakening {
    /// What the transaction writes.
    pub change: AwakeChange,
    /// The experience used up.
    pub spent: Exp,
}

/// Why an awakening was refused. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AwakeRefusal {
    /// The player may not ask now (dead, stunned, busy, leaving, an awakening waits).
    Busy,
    /// The awake level is the highest active one.
    AtMaximum,
    /// The player's level is not the row's character level.
    WrongLevel,
    /// The experience bar is not full.
    NotFullExperience,
    /// Not enough gold.
    Gold,
    /// Not enough action points.
    ActionPoints,
    /// Not enough pieces of a required item (protected and locked stacks do not count).
    Items(ItemId),
    /// A requirement this server cannot take (a pseudo item of another value, a row that breaks the
    /// arithmetic): a data fault, logged.
    Unservable,
    /// The planner refused the Exchange.
    Planner(TxnError),
}

/// The chat line of a refusal: our own English text, `guessed` (no refusal record of the official server
/// is known, G-P4-70).
pub fn refusal_text(refusal: AwakeRefusal) -> &'static str {
    match refusal {
        AwakeRefusal::Busy | AwakeRefusal::Unservable | AwakeRefusal::Planner(_) => {
            "You cannot awaken now."
        }
        AwakeRefusal::AtMaximum => "Your awakening level is at its maximum.",
        AwakeRefusal::WrongLevel => "Your character level is not high enough to awaken.",
        AwakeRefusal::NotFullExperience => "Your experience bar must be full to awaken.",
        AwakeRefusal::Gold => "Not enough Gold!",
        AwakeRefusal::ActionPoints => "Not enough Action Points!",
        AwakeRefusal::Items(_) => "You do not have the required items.",
    }
}

/// The chat line of a done awakening (`guessed`, as [`refusal_text`]).
pub const DONE_TEXT: &str = "Your awakening level has risen.";

impl Player {
    /// `Client_CanAwakeLevelcHange(MaxAwakeLevel)`: the highest active awake level of `content`, at most
    /// 255.
    pub fn awake_window(&self, content: &Content) -> pc::ClientCanAwakeLevelcHangeParams {
        let max = content.awake.max_active_level();
        pc::ClientCanAwakeLevelcHangeParams {
            max_awake_level: Some(u8::try_from(max.max(0)).unwrap_or(u8::MAX)),
        }
    }
}

/// The cost of a row: gold, action points and the item pieces, read against `player`.
struct Cost {
    gold: i64,
    action_points: i32,
    give: Vec<Give>,
}

/// `RequiredItemList` added up: the gold, the action points and the pieces of each item (an item named
/// twice counts once, with both amounts).
#[derive(Debug, PartialEq, Eq)]
struct Tally {
    gold: i64,
    action_points: i32,
    items: BTreeMap<ItemId, i64>,
}

/// The tally of `required` (module documentation, step 5). A row this server cannot take is
/// [`AwakeRefusal::Unservable`]: a negative amount, a sum that overflows, or a row that costs neither gold
/// nor an item (its Exchange would remove nothing, which the item transaction refuses; review M2).
fn tally(required: &[AwakeRequirement]) -> Result<Tally, AwakeRefusal> {
    let mut tally = Tally {
        gold: 0,
        action_points: 0,
        items: BTreeMap::new(),
    };
    for need in required {
        if need.amount < 0 {
            return Err(AwakeRefusal::Unservable);
        }
        match need.item {
            item if item == FULL_EXPERIENCE_ITEM => {}
            item if item == GOLD_ITEM => {
                tally.gold = tally
                    .gold
                    .checked_add(need.amount)
                    .ok_or(AwakeRefusal::Unservable)?;
            }
            item if item == ACTION_POINT_ITEM => {
                let points = i32::try_from(need.amount).map_err(|_| AwakeRefusal::Unservable)?;
                tally.action_points = tally
                    .action_points
                    .checked_add(points)
                    .ok_or(AwakeRefusal::Unservable)?;
            }
            item => {
                let amount = tally.items.entry(item).or_insert(0);
                *amount = amount
                    .checked_add(need.amount)
                    .ok_or(AwakeRefusal::Unservable)?;
            }
        }
    }
    tally.items.retain(|_, amount| *amount > 0);
    if tally.gold == 0 && tally.items.is_empty() {
        return Err(AwakeRefusal::Unservable);
    }
    Ok(tally)
}

/// The pieces of `item` the inventory gives for `amount`: the first stacks in slot order that no pending
/// exchange holds, no protection keeps (K193 (1)) and the test shop did not give (K59).
fn pieces(player: &Player, item: ItemId, amount: i64) -> Result<Vec<Give>, AwakeRefusal> {
    let inventory = &player.inventory;
    let mut left = u32::try_from(amount).map_err(|_| AwakeRefusal::Unservable)?;
    let mut give = Vec::new();
    for (at, held) in inventory.iter(Container::Inventory) {
        if left == 0 {
            break;
        }
        let kept = is_protected(held.flag) || held.is_test_shop_item;
        if held.item != item || inventory.is_locked(at) || kept {
            continue;
        }
        let count = left.min(held.amount);
        give.push(Give { at, count });
        left = left.saturating_sub(count);
    }
    if left > 0 {
        return Err(AwakeRefusal::Items(item));
    }
    Ok(give)
}

/// The cost of `required` for `player` (module documentation, step 5).
fn cost_of(
    player: &Player,
    content: &Content,
    required: &[AwakeRequirement],
) -> Result<Cost, AwakeRefusal> {
    let tally = tally(required)?;
    let mut give = Vec::new();
    for (item, amount) in &tally.items {
        let def = content.items.get(*item).ok_or(AwakeRefusal::Unservable)?;
        if def.is_pseudo() {
            return Err(AwakeRefusal::Unservable);
        }
        give.extend(pieces(player, *item, *amount)?);
    }
    if player.gold.0 < tally.gold {
        return Err(AwakeRefusal::Gold);
    }
    if player.action_points < tally.action_points {
        return Err(AwakeRefusal::ActionPoints);
    }
    Ok(Cost {
        gold: tally.gold,
        action_points: tally.action_points,
        give,
    })
}

/// The awakening `player` asks for (read-only; module documentation, steps 2 … 5): its Exchange, with
/// the gold it costs. Step 1 is the caller's.
///
/// # Errors
/// [`AwakeRefusal`], the first check that fails.
pub fn plan_awakening(player: &Player, content: &Content) -> Result<(ItemTxn, Gold), AwakeRefusal> {
    let level_cap = content.mechanics.count(ro_content::CountKey::LevelCap);
    let from = player.awake_level;
    // The next row is active only below the highest active level (the window's `m_bAwakeLevel <
    // MaxAwakeLevel`; the active rows follow each other, 1 … 10 in the build).
    let to = from.checked_add(1).ok_or(AwakeRefusal::AtMaximum)?;
    let row = content
        .awake
        .row(to)
        .filter(|row| row.is_active)
        .ok_or(AwakeRefusal::AtMaximum)?;
    if player.level != row.main_character_level {
        return Err(AwakeRefusal::WrongLevel);
    }
    let maximum = content
        .levels
        .maximum_experience(player.level, from, level_cap)
        .ok_or(AwakeRefusal::Unservable)?;
    if maximum.0 <= 0 || player.exp.0 < maximum.0 {
        return Err(AwakeRefusal::NotFullExperience);
    }
    let cost = cost_of(player, content, &row.required)?;
    let gold_delta = cost.gold.checked_neg().ok_or(AwakeRefusal::Unservable)?;
    let action = TxnAction::Exchange(Exchange {
        receive: Vec::new(),
        give: cost.give,
        gold_delta,
        reason: EconomyReason::Awakening,
        counterpart: Counterpart::None,
    });
    let txn = plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, content.mechanics.gold_carry_cap()),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action,
        },
    )
    .map_err(AwakeRefusal::Planner)?;
    let awakening = Awakening {
        change: AwakeChange {
            from,
            to,
            experience: player.exp.0.saturating_sub(maximum.0).max(0),
            action_points: cost.action_points,
        },
        spent: maximum,
    };
    Ok((txn.with_awake(awakening), Gold(cost.gold)))
}

/// Apply phase, after the commit: `player` holds the awakening (the experience from the counter it holds
/// now, so a gain while the exchange waited stays).
pub fn carry_out(player: &mut Player, awakening: Awakening) {
    player.awake_level = awakening.change.to;
    player.exp = Exp(player.exp.0.saturating_sub(awakening.spent.0).max(0));
    player.action_points = player
        .action_points
        .saturating_sub(awakening.change.action_points)
        .max(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn need(item: ItemId, amount: i64) -> AwakeRequirement {
        AwakeRequirement { item, amount }
    }

    const BOOK: ItemId = ItemId(389_044_000);

    #[test]
    fn the_tally_adds_up_each_kind_and_skips_the_experience_bar() {
        let required = [
            need(GOLD_ITEM, 50),
            need(ACTION_POINT_ITEM, 250),
            need(BOOK, 1),
            need(FULL_EXPERIENCE_ITEM, 1),
            need(BOOK, 2),
            need(GOLD_ITEM, 5),
        ];
        assert_eq!(
            tally(&required),
            Ok(Tally {
                gold: 55,
                action_points: 250,
                items: BTreeMap::from([(BOOK, 3)]),
            }),
            "an item named twice counts once, with both amounts"
        );
    }

    #[test]
    fn a_row_the_server_cannot_take_is_unservable() {
        for (what, required) in [
            (
                "a negative amount",
                vec![need(GOLD_ITEM, 1), need(BOOK, -1)],
            ),
            (
                "no gold and no item",
                vec![need(ACTION_POINT_ITEM, 250), need(FULL_EXPERIENCE_ITEM, 1)],
            ),
            (
                "an overflowing sum",
                vec![need(GOLD_ITEM, i64::MAX), need(GOLD_ITEM, 1)],
            ),
        ] {
            assert_eq!(tally(&required), Err(AwakeRefusal::Unservable), "{what}");
        }
        assert!(
            tally(&[need(BOOK, 1)]).is_ok(),
            "vacuum guard: an item alone is served"
        );
    }
}
