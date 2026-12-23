//! The group report: how the members of each monster drop group fill the group's 10,000-cell
//! lottery (`group_pick` of the client's drop generator 0x1457921B0, `fpl` §5.3). Printed with the
//! `drop_coverage` report at boot. Its lines are not errors: the operator enters the weights (Task 36),
//! and the client cuts silently what does not fit.
//!
//! The fill is the one a looter who meets every member condition sees: the client walks the first
//! 251 members in member order, skips an inactive member without giving it cells, and gives each
//! other member `min(weight, free cells)` until the 10,000 cells are full. The member conditions only
//! ever remove members from that walk.

use ro_protocol::enums::ItemFlag;

use crate::drop::{DropGroupId, DropTables, MonsterGroupMember};
use crate::drop_bounds::{GROUP_MEMBER_LIMIT, LOTTERY_CELLS};

/// One group of the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupFill {
    /// The group.
    pub group: DropGroupId,
    /// Its members.
    pub members: usize,
    /// The sum of the weights of the active members among the first 251.
    pub weight_sum: u64,
    /// The cells no member fills: the chance, out of 10,000, that the group gives nothing.
    pub empty_cells: u32,
    /// Members after the 251st: the client never reaches them, so they never drop.
    pub beyond_member_limit: usize,
    /// Active members among the first 251 that get no cell because the cells before them are full:
    /// they never drop.
    pub cut_by_cells: usize,
    /// Members whose flag is `ITEM_FLAG_WAITINGPROCESS`, which character load clears (K59).
    pub waiting_process_flags: usize,
}

impl GroupFill {
    /// `true` if the group leaves cells empty, cuts a member, or flags an item to be cleared: a line
    /// the operator should look at.
    pub fn needs_attention(&self) -> bool {
        self.empty_cells > 0
            || self.beyond_member_limit > 0
            || self.cut_by_cells > 0
            || self.waiting_process_flags > 0
    }
}

/// The fill of every monster drop group, in group order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GroupReport {
    /// One line per group.
    pub groups: Vec<GroupFill>,
}

/// The counts of a [`GroupReport`], for the boot log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupReportSummary {
    /// Groups in the report.
    pub groups: usize,
    /// Groups whose weights leave cells empty (a chance of nothing).
    pub groups_with_empty_cells: usize,
    /// Groups longer than 251 members.
    pub groups_beyond_member_limit: usize,
    /// Members after the 251st of their group.
    pub members_beyond_member_limit: usize,
    /// Members that get no cell.
    pub members_cut_by_cells: usize,
    /// Members flagged `ITEM_FLAG_WAITINGPROCESS`.
    pub members_waiting_process: usize,
}

impl GroupReport {
    /// The counts of the report.
    pub fn summary(&self) -> GroupReportSummary {
        let count = |f: fn(&GroupFill) -> bool| self.groups.iter().filter(|g| f(g)).count();
        let sum = |f: fn(&GroupFill) -> usize| self.groups.iter().map(f).sum();
        GroupReportSummary {
            groups: self.groups.len(),
            groups_with_empty_cells: count(|g| g.empty_cells > 0),
            groups_beyond_member_limit: count(|g| g.beyond_member_limit > 0),
            members_beyond_member_limit: sum(|g| g.beyond_member_limit),
            members_cut_by_cells: sum(|g| g.cut_by_cells),
            members_waiting_process: sum(|g| g.waiting_process_flags),
        }
    }

    /// The line of `group`, if the group exists.
    pub fn group(&self, group: DropGroupId) -> Option<&GroupFill> {
        self.groups.iter().find(|g| g.group == group)
    }
}

impl DropTables {
    /// The group report of every monster drop group.
    pub fn group_report(&self) -> GroupReport {
        GroupReport {
            groups: self.groups().map(|(id, m)| fill(id, m)).collect(),
        }
    }
}

/// The fill of one group, as the client's lottery loop builds it.
fn fill(group: DropGroupId, members: &[MonsterGroupMember]) -> GroupFill {
    let mut filled: u32 = 0;
    let mut weight_sum: u64 = 0;
    let mut cut_by_cells = 0;
    for member in members.iter().take(GROUP_MEMBER_LIMIT) {
        if !member.is_active {
            continue;
        }
        let weight = member.member.weight;
        weight_sum = weight_sum.saturating_add(u64::from(weight));
        let free = LOTTERY_CELLS.saturating_sub(filled);
        if free == 0 {
            cut_by_cells += 1;
            continue;
        }
        filled = filled.saturating_add(weight.min(free));
    }
    GroupFill {
        group,
        members: members.len(),
        weight_sum,
        empty_cells: LOTTERY_CELLS.saturating_sub(filled),
        beyond_member_limit: members.len().saturating_sub(GROUP_MEMBER_LIMIT),
        cut_by_cells,
        waiting_process_flags: members
            .iter()
            .filter(|m| m.item_flag == ItemFlag::ItemFlagWaitingprocess)
            .count(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use ro_util::{ItemId, NpcId};

    use super::*;
    use crate::drop::{DropMember, Expiration};

    fn member(number: u16, weight: u32) -> MonsterGroupMember {
        MonsterGroupMember::unconditional(
            number,
            DropMember {
                item: ItemId(1),
                amount: 1,
                duration: 0,
                expiration: Expiration::Never,
                weight,
            },
        )
    }

    fn report(groups: Vec<(i32, Vec<MonsterGroupMember>)>) -> GroupReport {
        let groups: BTreeMap<DropGroupId, Vec<MonsterGroupMember>> = groups
            .into_iter()
            .map(|(id, m)| (DropGroupId(id), m))
            .collect();
        DropTables::new([(NpcId(1), 1)], [], groups)
            .unwrap()
            .group_report()
    }

    #[test]
    fn group_report_names_weights_below_ten_thousand_and_cut_members() {
        let mut inactive = member(3, 500);
        inactive.is_active = false;
        let mut flagged = member(9, 1);
        flagged.item_flag = ItemFlag::ItemFlagWaitingprocess;
        let long: Vec<MonsterGroupMember> = (1..=260).map(|n| member(n, 1)).collect();
        let r = report(vec![
            // 2500 + 2500 = 5000: half the cells give nothing
            (1, vec![member(1, 2500), member(2, 2500)]),
            // exactly full
            (2, vec![member(1, 4000), inactive, member(4, 6000)]),
            // 6000 + 5000: the second gets 4000 cells, the third none, the fourth none
            (
                3,
                vec![member(1, 6000), member(2, 5000), member(3, 1), member(4, 7)],
            ),
            // 260 members of weight 1: 251 take part, 9 never drop
            (4, long),
            (5, vec![flagged]),
            // a group without members gives nothing
            (6, vec![]),
        ]);
        let line = |g| *r.group(DropGroupId(g)).unwrap();
        assert_eq!(
            line(1),
            GroupFill {
                group: DropGroupId(1),
                members: 2,
                weight_sum: 5000,
                empty_cells: 5000,
                beyond_member_limit: 0,
                cut_by_cells: 0,
                waiting_process_flags: 0,
            }
        );
        assert_eq!(
            (
                line(2).weight_sum,
                line(2).empty_cells,
                line(2).cut_by_cells
            ),
            (10_000, 0, 0)
        );
        assert!(!line(2).needs_attention());
        assert_eq!(
            (
                line(3).weight_sum,
                line(3).empty_cells,
                line(3).cut_by_cells
            ),
            (11_008, 0, 2)
        );
        assert_eq!(
            (
                line(4).members,
                line(4).weight_sum,
                line(4).empty_cells,
                line(4).beyond_member_limit
            ),
            (260, 251, 10_000 - 251, 9)
        );
        assert_eq!(line(5).waiting_process_flags, 1);
        assert_eq!((line(6).members, line(6).empty_cells), (0, 10_000));
        assert_eq!(
            r.summary(),
            GroupReportSummary {
                groups: 6,
                groups_with_empty_cells: 4,
                groups_beyond_member_limit: 1,
                members_beyond_member_limit: 9,
                members_cut_by_cells: 2,
                members_waiting_process: 1,
            }
        );
    }
}
