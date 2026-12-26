//! Which spawn groups an instance spawns: by zone, level and channel (G-P3-40; Phase 7 Task 8;
//! `docs/data/event-spawn-model.md` section 3).
//!
//! An instance of zone Z that loads level L spawns the groups `content.zone_spawn_group` names for (Z, L).
//! Both the link (`zone_spawn_group.channel_number`) and the group (`spawn_group.channel_number`,
//! `spawn_group.maximum_channel_number`) can narrow a group to some channels; a group stands where all of
//! them allow it. A group without a link is an event group: only an event brings it.
//!
//! **Once per zone or once per channel.** A group without a limit stands on every channel, each channel with
//! its own bodies and its own clocks: a boss lives once per channel. A group limited to one channel stands
//! once in the zone. It never moves: while that channel is closed, the zone has none.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU16;

use ro_util::ZoneId;

use crate::npc_stat::NpcStatTable;
use crate::spawn::{SpawnPointDef, SpawnTable};
use crate::spawn_report::{LevelSpawnReport, level_report};

/// The channels a spawn group or its link to a zone allows. The default allows every channel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChannelLimit {
    /// `channel_number`: this channel only; `None` = no such limit.
    pub only: Option<NonZeroU16>,
    /// `maximum_channel_number`: this channel and the lower ones; `None` = no such limit.
    pub up_to: Option<NonZeroU16>,
}

impl ChannelLimit {
    /// Whether channel `channel` (from 1) is allowed.
    pub fn allows(self, channel: u16) -> bool {
        self.only.is_none_or(|only| only.get() == channel)
            && self.up_to.is_none_or(|last| channel <= last.get())
    }
}

/// `content.zone_spawn_group` and the channel columns of `content.spawn_group`.
#[derive(Debug, Clone, Default)]
pub struct SpawnRules {
    /// The groups that name a channel, by code.
    groups: BTreeMap<String, ChannelLimit>,
    /// The zones that spawn a group by default, by group code.
    zones: BTreeMap<String, BTreeMap<ZoneId, ChannelLimit>>,
}

impl SpawnRules {
    /// Rules without a row: no zone spawns anything.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the channels of group `code`.
    pub fn limit_group(&mut self, code: impl Into<String>, limit: ChannelLimit) {
        self.groups.insert(code.into(), limit);
    }

    /// Zone `zone` spawns group `code` by default, on the channels of `limit`.
    pub fn link(&mut self, zone: ZoneId, code: impl Into<String>, limit: ChannelLimit) {
        self.zones
            .entry(code.into())
            .or_default()
            .insert(zone, limit);
    }

    /// Whether any zone spawns group `code` by default.
    pub fn is_level_group(&self, code: &str) -> bool {
        self.zones.contains_key(code)
    }

    /// The channels of group `code` itself, whatever zone spawns it.
    fn group(&self, code: &str) -> ChannelLimit {
        self.groups.get(code).copied().unwrap_or_default()
    }

    fn spawns(&self, zone: ZoneId, code: &str, channel: u16) -> bool {
        self.group(code).allows(channel)
            && self
                .zones
                .get(code)
                .and_then(|zones| zones.get(&zone))
                .is_some_and(|limit| limit.allows(channel))
    }
}

impl SpawnTable {
    /// The table with the rules of `content.zone_spawn_group`. A table without rules
    /// ([`SpawnTable::new`], used by tests) spawns every level group in every zone and channel.
    #[must_use]
    pub fn with_rules(mut self, rules: SpawnRules) -> Self {
        self.rules = Some(rules);
        self
    }

    /// Whether the channel columns of group `code` allow `channel`. An event group stands on no zone's
    /// list, so this is the only limit an event has to obey.
    pub fn group_allows(&self, code: &str, channel: u16) -> bool {
        self.rules
            .as_ref()
            .is_none_or(|rules| rules.group(code).allows(channel))
    }

    /// Whether channel `channel` of `zone` spawns the group of `point` by default, switched on or not.
    fn belongs_to(&self, point: &SpawnPointDef, zone: ZoneId, channel: u16) -> bool {
        match &self.rules {
            None => point.group.is_level_group,
            Some(rules) => rules.spawns(zone, &point.group.code, channel),
        }
    }

    /// The points of `level_path` whose group channel `channel` of `zone` spawns by default: the enabled
    /// groups only, their points of every class, switched on or not, in the table's order.
    pub fn for_instance(
        &self,
        zone: ZoneId,
        level_path: &str,
        channel: u16,
    ) -> impl Iterator<Item = &SpawnPointDef> {
        self.for_level(level_path)
            .iter()
            .filter(move |point| point.group.is_enabled && self.belongs_to(point, zone, channel))
    }

    /// The spawn report of `level_path` for channel `channel` of `zone`: [`SpawnTable::spawnable`]
    /// without the level groups of other zones and channels. `None` for a level without points. The points
    /// keep the table's order, on which the instance's draws depend.
    pub fn spawnable_for(
        &self,
        zone: ZoneId,
        level_path: &str,
        channel: u16,
        stats: &NpcStatTable,
    ) -> Option<LevelSpawnReport> {
        let points = self.for_level(level_path);
        (!points.is_empty()).then(|| {
            level_report(
                points.iter().filter(|point| {
                    !point.group.is_level_group || self.belongs_to(point, zone, channel)
                }),
                stats,
            )
        })
    }

    /// The enabled level groups of `level_path` that channel `channel` of `zone` leaves to other zones or
    /// channels, for the log: a limit is never obeyed without a word.
    pub fn groups_elsewhere(&self, zone: ZoneId, level_path: &str, channel: u16) -> Vec<&str> {
        let codes: BTreeSet<&str> = self
            .for_level(level_path)
            .iter()
            .filter(|point| {
                point.group.is_enabled
                    && point.group.is_level_group
                    && !self.belongs_to(point, zone, channel)
            })
            .map(|point| point.group.code.as_str())
            .collect();
        codes.into_iter().collect()
    }

    /// The points of group `code` in `level_path`, in the table's order.
    pub fn group_points<'a>(
        &'a self,
        level_path: &str,
        code: &'a str,
    ) -> impl Iterator<Item = &'a SpawnPointDef> {
        self.for_level(level_path)
            .iter()
            .filter(move |point| point.group.code == code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(only: Option<u16>, up_to: Option<u16>) -> ChannelLimit {
        ChannelLimit {
            only: only.and_then(NonZeroU16::new),
            up_to: up_to.and_then(NonZeroU16::new),
        }
    }

    fn allowed(limit: ChannelLimit) -> Vec<u16> {
        (1..=5).filter(|n| limit.allows(*n)).collect()
    }

    #[test]
    fn a_limit_allows_its_channels_only() {
        assert_eq!(allowed(ChannelLimit::default()), [1, 2, 3, 4, 5]);
        assert_eq!(allowed(limit(Some(2), None)), [2]);
        assert_eq!(allowed(limit(None, Some(2))), [1, 2]);
        assert_eq!(allowed(limit(Some(2), Some(3))), [2]);
        assert_eq!(allowed(limit(Some(3), Some(2))), [0_u16; 0]);
    }

    #[test]
    fn the_link_and_the_group_both_narrow() {
        let zone = ZoneId(6000);
        let mut rules = SpawnRules::new();
        rules.limit_group("a", limit(None, Some(2)));
        rules.link(zone, "a", limit(Some(2), None));
        rules.link(zone, "b", ChannelLimit::default());
        let on =
            |code: &str| -> Vec<u16> { (1..=3).filter(|n| rules.spawns(zone, code, *n)).collect() };
        assert_eq!(on("a"), [2]);
        assert_eq!(on("b"), [1, 2, 3]);
        assert_eq!(on("event"), [0_u16; 0], "no zone names it");
        assert!(!rules.spawns(ZoneId(7000), "b", 1), "another zone");
        assert!(rules.is_level_group("a") && !rules.is_level_group("event"));
    }
}
