//! What the copy compares of each operator row: its key, its copied columns, its operator values
//! (`monster_drop_slot.md` 2f), and why a table check would refuse it.

use super::rows::{
    Attributes, ChestCandidate, DropGroup, DropTableLink, GroupMember, MonsterSlot, Reward, Target,
};
use super::seed::{MONSTER_GROUP_ID_MAXIMUM, MONSTER_MEMBER_AMOUNT_MAXIMUM, MONSTER_SLOTS_MAXIMUM};

/// A row of an operator table as the copy sees it.
pub(crate) trait SeedRow: Clone {
    type Key: Ord + Clone;
    type Copied: PartialEq;
    fn key(&self) -> Self::Key;
    /// The columns taken from the client lists.
    fn copied(&self) -> Self::Copied;
    /// This seed row with the operator values of the table's row.
    fn keeping_operator_values(&self, existing: &Self) -> Self;
    /// The key for the report, e.g. `drop table 55001 slot 2`.
    fn describe_key(&self) -> String;
    /// The copied columns for the report.
    fn describe_copied(&self) -> String;
    /// The items the row refers to through a foreign key to `content.item`.
    fn items(&self) -> Vec<i32>;
    /// Why the table's checks would refuse the row, if they would (listed as blocked instead).
    fn invalid(&self) -> Option<String> {
        None
    }
}

impl SeedRow for DropTableLink {
    type Key = i32;
    type Copied = ();
    fn key(&self) -> i32 {
        self.npc_id
    }
    fn copied(&self) {}
    fn keeping_operator_values(&self, existing: &Self) -> Self {
        existing.clone()
    }
    fn describe_key(&self) -> String {
        format!("npc {}", self.npc_id)
    }
    fn describe_copied(&self) -> String {
        format!("drop table {}", self.drop_table_id)
    }
    fn items(&self) -> Vec<i32> {
        Vec::new()
    }
}

impl SeedRow for MonsterSlot {
    type Key = (i32, i16);
    type Copied = Target;
    fn key(&self) -> (i32, i16) {
        (self.drop_table_id, self.slot_number)
    }
    fn copied(&self) -> Target {
        self.target
    }
    fn keeping_operator_values(&self, existing: &Self) -> Self {
        Self {
            drop_rate: existing.drop_rate,
            verified_on: existing.verified_on.clone(),
            rune_type: existing.rune_type,
            ..self.clone()
        }
    }
    fn describe_key(&self) -> String {
        format!(
            "drop table {} slot {}",
            self.drop_table_id, self.slot_number
        )
    }
    fn describe_copied(&self) -> String {
        self.target.to_string()
    }
    fn items(&self) -> Vec<i32> {
        self.target.item_id().into_iter().collect()
    }
    /// The bounds of the client's drop generator (`monster_drop_slot.md` 2f, K143): a row the table's
    /// checks would refuse is listed as blocked, so the copy's transaction does not abort on it.
    fn invalid(&self) -> Option<String> {
        if self.slot_number > MONSTER_SLOTS_MAXIMUM {
            return Some(format!(
                "slot {} is beyond the client's {MONSTER_SLOTS_MAXIMUM} slots (monster_drop_slot_slot_number_check)",
                self.slot_number
            ));
        }
        match self.target {
            Target::Group(group) => group_bound(group),
            Target::Item(item) if item <= MONSTER_GROUP_ID_MAXIMUM => Some(format!(
                "item {item} is at most {MONSTER_GROUP_ID_MAXIMUM}: the client would read it as a group (monster_drop_slot_item_id_check)"
            )),
            Target::Item(_) => None,
        }
    }
}

/// Why a monster group number breaks the generator's group range, if it does.
fn group_bound(group: i32) -> Option<String> {
    (group > MONSTER_GROUP_ID_MAXIMUM).then(|| {
        format!(
            "group {group} is above {MONSTER_GROUP_ID_MAXIMUM}: the client would read it as an item (drop_group_id check)"
        )
    })
}

/// The bounds only the monster groups carry (the chest groups are not part of the drop generator):
/// a group number above 1,000,000 (`monster_drop_group.md` section 3).
pub(crate) fn monster_group_bounds(group: &DropGroup) -> Option<String> {
    group_bound(group.drop_group_id)
}

/// The bounds only the monster group members carry: the member of a group above 1,000,000 (its group
/// is blocked too) and an amount above 9,999 (`monster_drop_group_item.md` section 3).
pub(crate) fn monster_member_bounds(member: &GroupMember) -> Option<String> {
    group_bound(member.drop_group_id).or_else(|| {
        (member.attributes.amount > MONSTER_MEMBER_AMOUNT_MAXIMUM).then(|| {
            format!(
                "amount {} is above {MONSTER_MEMBER_AMOUNT_MAXIMUM}: the client skips the member (amount check)",
                member.attributes.amount
            )
        })
    })
}

/// No bound beyond the row's own checks.
pub(crate) fn no_bounds<R>(_: &R) -> Option<String> {
    None
}

impl SeedRow for DropGroup {
    type Key = i32;
    type Copied = ();
    fn key(&self) -> i32 {
        self.drop_group_id
    }
    fn copied(&self) {}
    fn keeping_operator_values(&self, existing: &Self) -> Self {
        existing.clone()
    }
    fn describe_key(&self) -> String {
        format!("group {}", self.drop_group_id)
    }
    fn describe_copied(&self) -> String {
        String::new()
    }
    fn items(&self) -> Vec<i32> {
        Vec::new()
    }
}

impl SeedRow for GroupMember {
    type Key = (i32, i16);
    type Copied = (i32, Attributes);
    fn key(&self) -> (i32, i16) {
        (self.drop_group_id, self.member_number)
    }
    fn copied(&self) -> Self::Copied {
        (self.item_id, self.attributes)
    }
    fn keeping_operator_values(&self, existing: &Self) -> Self {
        Self {
            weight: existing.weight,
            ..self.clone()
        }
    }
    fn describe_key(&self) -> String {
        format!("group {} member {}", self.drop_group_id, self.member_number)
    }
    fn describe_copied(&self) -> String {
        format!("item {} {}", self.item_id, self.attributes)
    }
    fn items(&self) -> Vec<i32> {
        vec![self.item_id]
    }
    fn invalid(&self) -> Option<String> {
        (self.attributes.amount < 1).then(|| {
            format!(
                "amount {} is below 1 (the member would give nothing; amount check)",
                self.attributes.amount
            )
        })
    }
}

impl SeedRow for ChestCandidate {
    type Key = i32;
    type Copied = (i32, i16, Reward);
    fn key(&self) -> i32 {
        self.exchange_reward_id
    }
    fn copied(&self) -> Self::Copied {
        (self.required_item_id, self.slot_number, self.reward)
    }
    fn keeping_operator_values(&self, existing: &Self) -> Self {
        Self {
            settings: existing.settings.clone(),
            ..self.clone()
        }
    }
    fn describe_key(&self) -> String {
        format!("candidate {}", self.exchange_reward_id)
    }
    fn describe_copied(&self) -> String {
        format!(
            "chest {} slot {}: {}",
            self.required_item_id, self.slot_number, self.reward
        )
    }
    fn items(&self) -> Vec<i32> {
        let mut items = vec![self.required_item_id];
        items.extend(self.reward.target().item_id());
        items
    }
    fn invalid(&self) -> Option<String> {
        match self.reward {
            Reward::Item { attributes, .. } if attributes.amount < 1 => Some(format!(
                "item count {} is below 1 (the candidate would give nothing; exchange_reward_item_count_check)",
                attributes.amount
            )),
            _ => None,
        }
    }
}
