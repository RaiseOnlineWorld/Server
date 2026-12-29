//! What has to be computed again after an edit. The content itself is replaced as a whole; these are the
//! copies and sums that live outside it (looked up in the code of 2026-12-22).
//!
//! | Edited | Held where | Then |
//! |---|---|---|
//! | an item's values | the sums of everybody who wears it (`Player::refresh_stats`: maxima, attack, defence, weight limit, gear score) | [`Affected::worn`]: recalculated in every instance |
//! | an item's `weight` | the carried weight of everybody who has it in a slot that weighs | [`Affected::carried`]: summed again |
//! | an item's prices | nowhere: a purchase reads them | nothing; an open shop window shows the client's own price anyway |
//! | what a set gives | as an item's values | [`Affected::sets`]: recalculated in every instance, which counts everybody again after any edit |
//! | a monster's values | its maximum HP and MP, taken at the spawn; the rest is read at each use | [`Affected::monsters`]: a body that stands keeps its maxima until it respawns, so no fight changes under the players |
//! | a skill, a trigger | a running buff keeps the exact amounts it added and takes off the same ones | nothing to compute; [`Affected::skills`], [`Affected::triggers`]: the new rows go to the clients |
//! | a drop or a shop row | nowhere: a death or a request reads them | nothing |
//!
//! What the server derives while loading (the upgrade classes from the items, the speed effects from the
//! buffs) is made anew with the content. The web shop holds a copy of the content from the start: it sells
//! by its own product rows, which no edit changes.

use std::collections::BTreeSet;

use ro_util::{ItemId, NpcId};

use super::edit::CellChange;
use super::table::EditTable;
use crate::magic::MagicId;
use crate::magic_trigger::MagicTriggerId;

/// The rows whose edit reaches further than the content.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Affected {
    /// Items whose wearers are recalculated.
    pub worn: BTreeSet<ItemId>,
    /// Items whose carriers' weight is summed again.
    pub carried: BTreeSet<ItemId>,
    /// Sets, of either table, by number: the clients keep showing their own values.
    pub sets: BTreeSet<i32>,
    /// Monsters whose bodies keep their old maxima until they respawn.
    pub monsters: BTreeSet<NpcId>,
    /// Skills whose rows go to every client, and to those who enter later.
    pub skills: BTreeSet<MagicId>,
    /// Triggers, as the skills.
    pub triggers: BTreeSet<MagicTriggerId>,
    /// Every edited item: the clients keep showing their own values, which the GM is told.
    pub shown_unchanged: BTreeSet<ItemId>,
}

impl Affected {
    /// What `changes` reach.
    pub fn of(changes: &[CellChange]) -> Self {
        let mut affected = Self::default();
        for change in changes {
            let key = change.cell.row.first;
            match change.cell.table {
                EditTable::Item => {
                    let item = ItemId(key);
                    affected.shown_unchanged.insert(item);
                    match change.cell.column {
                        "buy_price" | "sell_price" => {}
                        "weight" => {
                            affected.carried.insert(item);
                        }
                        _ => {
                            affected.worn.insert(item);
                        }
                    }
                }
                EditTable::ItemSet | EditTable::ItemSetExtra => {
                    affected.sets.insert(key);
                }
                EditTable::Magic
                | EditTable::MagicType1
                | EditTable::MagicType2
                | EditTable::MagicType3
                | EditTable::MagicType4
                | EditTable::MagicType5
                | EditTable::MagicType6
                | EditTable::MagicType7
                | EditTable::MagicType8
                | EditTable::MagicType9
                | EditTable::MagicType18 => {
                    affected.skills.insert(MagicId(key));
                }
                EditTable::MagicTrigger => {
                    affected.triggers.insert(MagicTriggerId(key));
                }
                EditTable::NpcStat => {
                    affected.monsters.insert(NpcId(key));
                }
                EditTable::NpcShopItem
                | EditTable::MonsterDropSlot
                | EditTable::MonsterDropGroupItem => {}
            }
        }
        affected
    }

    /// Whether a player who wears `worn` has to be recalculated.
    pub fn reaches_wearer(&self, worn: impl IntoIterator<Item = ItemId>) -> bool {
        !self.worn.is_empty() && worn.into_iter().any(|item| self.worn.contains(&item))
    }

    /// Whether the weight of a player who holds `held` has to be summed again.
    pub fn reaches_carrier(&self, held: impl IntoIterator<Item = ItemId>) -> bool {
        !self.carried.is_empty() && held.into_iter().any(|item| self.carried.contains(&item))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overrides::{Cell, CellValue, RowKey};

    fn change(table: EditTable, row: RowKey, column: &'static str) -> CellChange {
        assert!(table.column(column).is_some(), "{table:?}.{column}");
        CellChange {
            cell: Cell { table, row, column },
            old: None,
            new: Some(CellValue::Integer(1)),
            was: CellValue::Integer(0),
            becomes: CellValue::Integer(1),
            reverts: None,
        }
    }

    #[test]
    fn only_who_wears_the_item_is_recalculated() {
        let (sword, ore) = (ItemId(120_110_001), ItemId(379_000_000));
        let affected = Affected::of(&[
            change(EditTable::Item, RowKey::one(sword.0), "defense"),
            change(EditTable::Item, RowKey::one(ore.0), "weight"),
        ]);
        assert!(affected.reaches_wearer([ItemId(1), sword]));
        assert!(!affected.reaches_wearer([ItemId(1), ore]));
        assert!(!affected.reaches_wearer([]));
        assert!(affected.reaches_carrier([ore]));
        assert!(!affected.reaches_carrier([sword]));
        assert_eq!(affected.shown_unchanged, BTreeSet::from([sword, ore]));
    }

    #[test]
    fn a_price_or_a_drop_recalculates_nobody() {
        let affected = Affected::of(&[
            change(EditTable::MonsterDropSlot, RowKey::two(750, 1), "drop_rate"),
            change(EditTable::NpcShopItem, RowKey::two(1000, 5), "sell_price"),
        ]);
        assert_eq!(affected, Affected::default());
        let affected = Affected::of(&[change(EditTable::Item, RowKey::one(5), "buy_price")]);
        assert!(affected.worn.is_empty() && affected.carried.is_empty());
    }

    #[test]
    fn a_skill_goes_to_the_clients_and_a_monster_waits_for_its_respawn() {
        let affected = Affected::of(&[
            change(
                EditTable::MagicType3,
                RowKey::one(30_019_901),
                "first_damage",
            ),
            change(EditTable::Magic, RowKey::one(30_019_901), "mana_cost"),
            change(
                EditTable::MagicTrigger,
                RowKey::one(30_154_864),
                "required_charge_count",
            ),
            change(EditTable::NpcStat, RowKey::one(750), "maximum_health"),
        ]);
        assert_eq!(affected.skills, BTreeSet::from([MagicId(30_019_901)]));
        assert_eq!(
            affected.triggers,
            BTreeSet::from([MagicTriggerId(30_154_864)])
        );
        assert_eq!(affected.monsters, BTreeSet::from([NpcId(750)]));
    }
}
