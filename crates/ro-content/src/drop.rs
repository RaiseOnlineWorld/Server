//! Monster drop tables, item drop limits and chest lots (`content.monster_drop_*`,
//! `content.item_drop_limit`, `content.exchange_reward*`; docs/data/tables).
//!
//! The operator tables are the server's own (K55, K56, K61): a slot or a chest lot names an item or a
//! group in two columns, exactly one of them. The monster tables are read the way the client's own
//! drop generator reads its native rows (`fpl` §5.3, K141, K143; bounds in [`crate::drop_bounds`]): a
//! monster's drop table is the one numbered as the monster, a slot's chance is a chance of 10,000, a
//! group's weights are cells of a 10,000-cell lottery, and a group member carries the conditions the
//! generator tests. A chance that is not entered is `None` and never fires. The chest tables are not
//! part of that generator; their chances stay as `exchange_reward.md` designs them (guessed).

use std::collections::{BTreeMap, BTreeSet};

use ro_protocol::enums::ItemFlag;
use ro_util::{ItemId, NpcId, ZoneId};

use crate::chest::ChestTable;
use crate::drop_bounds::{DROP_ROLL_SCALE, DROP_SLOTS, DropRowKey, DropRowProblem, RuneLayout};
use crate::zone::ZoneTable;
use crate::{ContentError, ItemTable, Nation};

/// `content.monster_drop_group.drop_group_id` / `content.exchange_reward_group.drop_group_id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DropGroupId(pub i32);

/// `content.monster_drop_slot.drop_rate` of a slot that can fire: a chance of 10,000, the client's
/// `u16` `sPercent` (verified, `fpl` §5.3). A roll of 1..=10,000 fires the slot when it is at most the
/// chance, so a chance of 10,000 or more always fires; above 10,000 adds nothing and is a report line
/// ([`DropCoverage::slots_above_scale`]). The column keeps its name (K144, exception to N-15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DropRate(pub u16);

impl DropRate {
    /// `true` if the roll `roll` (1..=10,000) fires a slot of this table chance, before any bonus
    /// (`roll > chance: continue`, `fpl` §5.3).
    pub fn fires_on(self, roll: u16) -> bool {
        roll <= self.0
    }

    /// `true` if every roll fires the slot.
    pub fn always_fires(self) -> bool {
        self.0 >= DROP_ROLL_SCALE
    }
}

/// What a slot or a chest lot gives (K56: exactly one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropReward {
    /// The item itself.
    Item(ItemId),
    /// One member of the group, chosen by weight.
    Group(DropGroupId),
}

/// Stored expiry of a created item (economy-client-evidence.md E-8): 0 never, below 10,000,000
/// minutes after the item is received, from 10,000,000 on a Unix time in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expiration {
    /// 0: the item never expires.
    Never,
    /// Minutes after the item is received.
    Minutes(u32),
    /// Unix time in seconds at which the item expires.
    UnixSeconds(u32),
}

/// The first stored value that is a Unix time instead of minutes (E-8).
const UNIX_TIME_FROM: i32 = 10_000_000;

impl Expiration {
    /// Reads the stored number; `None` for a negative one.
    pub fn from_stored(value: i32) -> Option<Self> {
        let value = u32::try_from(value).ok()?;
        Some(match value {
            0 => Self::Never,
            v if v < UNIX_TIME_FROM.unsigned_abs() => Self::Minutes(v),
            v => Self::UnixSeconds(v),
        })
    }
}

/// How a monster's drops are rolled: `content.npc_stat.item` (Rise `NpcTable.m_iItem`), which the
/// client's monster death 0x1457A0400 reads as the box mode, not as a drop table key (`fpl` §5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxMode {
    /// Below 0: the monster drops nothing.
    NoDrops,
    /// 0: one roll for the loot owner, shared by the owner or the owner's party.
    Shared,
    /// Above 0: one roll per player found around the corpse.
    PerPlayer,
}

impl BoxMode {
    /// The mode of a stored `m_iItem`: its sign decides.
    pub fn from_stored(value: i32) -> Self {
        match value.cmp(&0) {
            std::cmp::Ordering::Less => Self::NoDrops,
            std::cmp::Ordering::Equal => Self::Shared,
            std::cmp::Ordering::Greater => Self::PerPlayer,
        }
    }
}

/// One slot of a drop table (`content.monster_drop_slot`; the native `iItem`, `sPercent`, `RuinType`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropSlotDef {
    /// What the slot gives.
    pub reward: DropReward,
    /// The chance that the slot fires; `None` = not entered (stored NULL, or 0 where the table's check
    /// is missing): the client skips such a slot without a draw.
    pub rate: Option<DropRate>,
    /// The rune slots a direct item of this slot gets (`rune_type`, `fpl` §5.4).
    pub rune_layout: RuneLayout,
}

impl DropSlotDef {
    /// `true` if the slot has a chance.
    pub fn can_fire(&self) -> bool {
        self.rate.is_some()
    }
}

/// The slots of one drop table, in `slot_number` order (at most [`DROP_SLOTS`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DropTableDef {
    /// The slots; each slot with a chance is rolled on its own, one draw per such slot (`fpl` §5.3).
    pub slots: Vec<DropSlotDef>,
}

/// One member of a drop group (`monster_drop_group_item`, `exchange_reward_group_item`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropMember {
    /// The item given.
    pub item: ItemId,
    /// Pieces, at least 1 (a monster group member at most 9,999: [`crate::MEMBER_AMOUNT_MAXIMUM`]).
    pub amount: u32,
    /// Written to the created item's `Duration`; the unit is unresolved.
    pub duration: i32,
    /// When the created item expires.
    pub expiration: Expiration,
    /// At least 1. In a monster group: the cells the member fills in the group's 10,000-cell lottery
    /// (verified meaning, `fpl` §5.3; the copied value 1 is guessed). In a chest group: a relative
    /// chance (guessed, `exchange_reward.md`).
    pub weight: u32,
}

/// The conditions a looter must meet for a monster group member to take part in the lottery
/// (`fpl` §5.3, `group_pick`; each is tested only when it is not "none"). The meanings are verified,
/// the values are server defaults until the operator sets them (status guessed, K144).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemberConditions {
    /// The looter's zone number must equal it; `None` = any zone (stored 0).
    pub zone: Option<ZoneId>,
    /// The looter's nation must equal it; [`Nation::All`] = any nation.
    pub nation: Nation,
    /// Lowest looter level; 0 = no lower bound.
    pub level_minimum: u8,
    /// Highest looter level; 0 = no upper bound.
    pub level_maximum: u8,
    /// 0 = no party needed; N ≥ 1 = the looter is in a party whose member list holds at least N
    /// entries (the client's two party bytes, `monster_drop_group_item.md` decision 4).
    pub minimum_party_size: u8,
    /// Lowest `m_TotalGearScore`; 0 = none (compared unsigned, as the body does).
    pub minimum_gear_score: u32,
    /// Lowest `m_iActionPoints`; 0 = none (compared unsigned).
    pub minimum_action_points: u32,
}

impl MemberConditions {
    /// No condition: the columns' defaults.
    pub const NONE: Self = Self {
        zone: None,
        nation: Nation::All,
        level_minimum: 0,
        level_maximum: 0,
        minimum_party_size: 0,
        minimum_gear_score: 0,
        minimum_action_points: 0,
    };
}

/// One member of a monster drop group (`content.monster_drop_group_item`), as the client's
/// `group_pick` reads its native 80-byte element (`fpl` §5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonsterGroupMember {
    /// `member_number`: the member's place in the lottery order.
    pub member_number: u16,
    /// Item, pieces, duration, expiry and weight.
    pub member: DropMember,
    /// Who may get it.
    pub conditions: MemberConditions,
    /// The flag written to the dropped item (`NpcItemDropList.ItemFlage`); not a condition.
    pub item_flag: ItemFlag,
    /// The rune slots the dropped item gets (`fpl` §5.4).
    pub rune_layout: RuneLayout,
    /// `false` = the member never takes part.
    pub is_active: bool,
}

impl MonsterGroupMember {
    /// A member with the columns' defaults for everything but its item values: no condition, no flag,
    /// no rune slot, active (migration content 0022).
    pub fn unconditional(member_number: u16, member: DropMember) -> Self {
        Self {
            member_number,
            member,
            conditions: MemberConditions::NONE,
            item_flag: ItemFlag::ItemFlagNone,
            rune_layout: RuneLayout::None,
            is_active: true,
        }
    }
}

/// How many monsters with a drop table can drop anything (the `drop_coverage` report, G-P4-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropCoverage {
    /// Monsters with a drop table.
    pub monsters_with_table: usize,
    /// Of those, monsters whose table has no slot with a chance: they never drop.
    pub monsters_without_chance: usize,
    /// Slots in all tables.
    pub slots: usize,
    /// Slots without a chance.
    pub slots_without_chance: usize,
    /// Slots whose chance is above 10,000: they always fire, and the part above 10,000 adds nothing.
    pub slots_above_scale: usize,
}

/// The monsters' drop tables and the groups their slots name.
#[derive(Debug, Default)]
pub struct DropTables {
    /// Monsters with a `content.monster_drop_table` row: each has the drop table of its own number.
    monsters: BTreeSet<NpcId>,
    tables: BTreeMap<i32, DropTableDef>,
    groups: BTreeMap<DropGroupId, Vec<MonsterGroupMember>>,
}

impl DropTables {
    /// `links`: the `monster_drop_table` rows `(monster, drop table number)`; `slots`: `(drop table
    /// number, slot)` in slot order; `groups`: every group with its members in member order (a group
    /// may be empty). Fails, naming the row, when a monster links to another number than its own
    /// (K143) or when a table holds more than [`DROP_SLOTS`] slots.
    pub(crate) fn new(
        links: impl IntoIterator<Item = (NpcId, i32)>,
        slots: impl IntoIterator<Item = (i32, DropSlotDef)>,
        groups: BTreeMap<DropGroupId, Vec<MonsterGroupMember>>,
    ) -> Result<Self, ContentError> {
        let mut tables: BTreeMap<i32, DropTableDef> = BTreeMap::new();
        for (table, slot) in slots {
            let slots = &mut tables.entry(table).or_default().slots;
            slots.push(slot);
            if slots.len() > DROP_SLOTS {
                let position = i32::try_from(slots.len()).unwrap_or(i32::MAX);
                return Err(ContentError::DropRow {
                    row: DropRowKey::Slot {
                        drop_table_id: table,
                        slot_number: position,
                    },
                    problem: DropRowProblem::SlotPosition(position),
                });
            }
        }
        let mut monsters = BTreeSet::new();
        for (npc, table) in links {
            if table != npc.0 {
                return Err(ContentError::DropRow {
                    row: DropRowKey::Monster(npc.0),
                    problem: DropRowProblem::LinkedTable(table),
                });
            }
            tables.entry(table).or_default();
            monsters.insert(npc);
        }
        Ok(Self {
            monsters,
            tables,
            groups,
        })
    }

    /// The drop table of a monster: the table numbered as the monster (`m_sSid`, `fpl` §5.3), if the
    /// monster has a `monster_drop_table` row; the table holds no slot when none was entered.
    pub fn table_for(&self, npc: NpcId) -> Option<&DropTableDef> {
        if self.monsters.contains(&npc) {
            self.tables.get(&npc.0)
        } else {
            None
        }
    }

    /// The members of a group, in member order; `None` if the group does not exist.
    pub fn group(&self, group: DropGroupId) -> Option<&[MonsterGroupMember]> {
        self.groups.get(&group).map(Vec::as_slice)
    }

    /// Every group with its members, in group order.
    pub(crate) fn groups(&self) -> impl Iterator<Item = (DropGroupId, &[MonsterGroupMember])> {
        self.groups.iter().map(|(id, m)| (*id, m.as_slice()))
    }

    /// The `drop_coverage` report: what the operator tables let the monsters drop.
    pub fn coverage(&self) -> DropCoverage {
        let mut monsters_without_chance = 0;
        for npc in &self.monsters {
            let fires = self
                .table_for(*npc)
                .is_some_and(|t| t.slots.iter().any(DropSlotDef::can_fire));
            if !fires {
                monsters_without_chance += 1;
            }
        }
        let all_slots = || self.tables.values().flat_map(|t| &t.slots);
        DropCoverage {
            monsters_with_table: self.monsters.len(),
            monsters_without_chance,
            slots: all_slots().count(),
            slots_without_chance: all_slots().filter(|s| !s.can_fire()).count(),
            slots_above_scale: all_slots()
                .filter(|s| s.rate.is_some_and(|r| r.0 > DROP_ROLL_SCALE))
                .count(),
        }
    }

    /// Number of monsters with a drop table.
    pub fn monster_count(&self) -> usize {
        self.monsters.len()
    }

    /// Number of slots.
    pub fn slot_count(&self) -> usize {
        self.tables.values().map(|t| t.slots.len()).sum()
    }

    /// Number of groups.
    pub fn group_count(&self) -> usize {
        self.groups.len()
    }

    /// Number of group members.
    pub fn member_count(&self) -> usize {
        self.groups.values().map(Vec::len).sum()
    }
}

/// The caps on the drops of one item (`content.item_drop_limit`, Rise `DopLimit`). The generator
/// compares `ItemMaxDrop` and `ItemRuinMaxDrop` with running counters, and 0 means no cap (verified,
/// `fpl` §5.3, `direct_item` / `group_pick`). The two reset periods are not read by the generator and
/// stay guessed from the member names (`item_drop_limit.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropLimit {
    /// `item_maximum_drop` (`ItemMaxDrop`): most drops of the item; 0 = no cap.
    pub maximum_drop: u32,
    /// `reset_minutes`: the period in minutes, at least 1 (guessed).
    pub reset_minutes: u32,
    /// `item_rune_maximum_drop` (`ItemRuinMaxDrop`): most drops of the item with rune slots; 0 = no
    /// cap.
    pub rune_maximum_drop: u32,
    /// `reset_rune_minutes`: that period in minutes, at least 1 (guessed).
    pub rune_reset_minutes: u32,
}

impl DropLimit {
    /// The cap on the drops of the item; `None` = no cap (stored 0).
    pub fn item_cap(&self) -> Option<u32> {
        (self.maximum_drop != 0).then_some(self.maximum_drop)
    }

    /// The cap on the drops of the item with rune slots; `None` = no cap (stored 0).
    pub fn rune_cap(&self) -> Option<u32> {
        (self.rune_maximum_drop != 0).then_some(self.rune_maximum_drop)
    }
}

/// Item drop caps by item.
#[derive(Debug, Default)]
pub struct ItemDropLimits {
    limits: BTreeMap<ItemId, DropLimit>,
}

impl ItemDropLimits {
    pub(crate) fn new(rows: impl IntoIterator<Item = (ItemId, DropLimit)>) -> Self {
        Self {
            limits: rows.into_iter().collect(),
        }
    }

    /// The cap of `item`, if it has one.
    pub fn get(&self, item: ItemId) -> Option<&DropLimit> {
        self.limits.get(&item)
    }

    /// Number of caps.
    pub fn len(&self) -> usize {
        self.limits.len()
    }

    /// `true` if no cap is loaded.
    pub fn is_empty(&self) -> bool {
        self.limits.is_empty()
    }
}

/// Every item a drop table, a drop limit or a chest names exists, every group a slot or a lot names
/// exists (the foreign keys of the tables, checked again because the loader reads them without the
/// constraints' guarantee when the tables are built by hand), and every zone a monster group member's
/// condition names is a `content.zone_definition` row (no foreign key: 0 means any zone).
pub(crate) fn check_references(
    items: &ItemTable,
    zones: &ZoneTable,
    drops: &DropTables,
    limits: &ItemDropLimits,
    chests: &ChestTable,
) -> Result<(), ContentError> {
    let item = |table: &'static str, id: ItemId| -> Result<(), ContentError> {
        if items.get(id).is_none() {
            return Err(ContentError::UnknownItem {
                table,
                item_id: id.0,
            });
        }
        Ok(())
    };
    for slot in drops.tables.values().flat_map(|t| &t.slots) {
        match slot.reward {
            DropReward::Item(id) => item("monster_drop_slot", id)?,
            DropReward::Group(group) => {
                if drops.group(group).is_none() {
                    return Err(ContentError::UnknownDropGroup {
                        table: "monster_drop_slot",
                        group: group.0,
                    });
                }
            }
        }
    }
    for (group, members) in &drops.groups {
        for member in members {
            item("monster_drop_group_item", member.member.item)?;
            if let Some(zone) = member.conditions.zone
                && zones.definition(zone).is_none()
            {
                return Err(ContentError::DropRow {
                    row: DropRowKey::Member {
                        drop_group_id: group.0,
                        member_number: i32::from(member.member_number),
                    },
                    problem: DropRowProblem::UnknownZone(zone.0),
                });
            }
        }
    }
    for id in limits.limits.keys() {
        item("item_drop_limit", *id)?;
    }
    for (chest, lots) in &chests.chests {
        item("exchange_reward", *chest)?;
        for lot in lots {
            match lot.reward {
                DropReward::Item(id) => item("exchange_reward", id)?,
                DropReward::Group(group) => {
                    if chests.group(group).is_none() {
                        return Err(ContentError::UnknownDropGroup {
                            table: "exchange_reward",
                            group: group.0,
                        });
                    }
                }
            }
        }
    }
    for member in chests.groups.values().flatten() {
        item("exchange_reward_group_item", member.item)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "drop_tests.rs"]
mod tests;
