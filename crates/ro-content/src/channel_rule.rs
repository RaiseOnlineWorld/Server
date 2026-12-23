//! The rules of one channel of a zone (`content.zone_channel_rule`, `ChannelSpesificRulesData`):
//! crafting, fishing and drop switches, and whether the player helper may run. Server-owned
//! (`docs/data/tables/zone_channel_rule.md`); a channel without a row has every flag false.

use std::collections::BTreeMap;

use ro_util::ZoneId;

/// The flags of one channel's rule row (`ChannelSpesificRulesData` without its `ChannelId`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChannelRule {
    /// `IsRowEnable`: the player helper ("ROW Assistant") may run on the channel (Phase 4 Task 33).
    pub is_row_enable: bool,
    /// `IsCraftingDisabled`.
    pub is_crafting_disabled: bool,
    /// `IsFishingDisabled`.
    pub is_fishing_disabled: bool,
    /// `IsAllDropDisabled`.
    pub is_all_drop_disabled: bool,
    /// `IsItemDropDisabled`.
    pub is_item_drop_disabled: bool,
    /// `IsGoldDropDisabled`.
    pub is_gold_drop_disabled: bool,
}

/// The channel rule rows by (zone, channel number).
#[derive(Debug, Default)]
pub struct ChannelRuleTable {
    rules: BTreeMap<(ZoneId, i32), ChannelRule>,
}

impl ChannelRuleTable {
    pub(crate) fn new(rows: Vec<(ZoneId, i32, ChannelRule)>) -> Self {
        Self {
            rules: rows
                .into_iter()
                .map(|(zone, channel, rule)| ((zone, channel), rule))
                .collect(),
        }
    }

    /// The rule row of channel `channel` of `zone` (its main number), if it has one.
    pub fn rule(&self, zone: ZoneId, channel: u16) -> Option<&ChannelRule> {
        self.rules.get(&(zone, i32::from(channel)))
    }

    /// Number of rule rows.
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Whether the table has no row.
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
}
