//! The rooms of Inferno Temple (Phase 11 events WP-B; the official guide F 18698, edited 26 May 2026,
//! `docs/research/guide/events-2026-12-29.md` section 5): three rooms of four monsters for each team, one set per
//! nation, then the boss's room both teams share. Part of the `team_war` settings ([`super::config::TeamWarConfig`]
//! key `temple`); the module that runs them is `ro_game::event::temple`.
//!
//! The points are the level's own actors (`L_InfernoTemple`, build 2026-12-23): the `dungeonSpawner_C` of each room
//! (`LunaskarRoom1..3`, `ProteanRoom1..3`, the boss's `BossRoom`) and the `LocationPoint_C` past each room
//! (`Juraid_DoorNum` 1..3 per nation), where a team comes back to life once the room is clear.

use std::collections::BTreeSet;
use std::num::{NonZeroU8, NonZeroU32};

use serde::Deserialize;

use super::EventProblem;

/// The teams of a team war: 1 (A) and 2 (B).
const TEAMS: u8 = 2;

/// The rooms of the temple and what its boss is worth.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TempleConfig {
    /// The rooms before the boss's, room 1 first: the spawn point (`slot_object_name`) of each team's monsters.
    pub rooms: Vec<TempleRoom>,
    /// The monsters of one room (official: 4); a room is clear when so many of its point's monsters died.
    pub room_monsters: NonZeroU8,
    /// The spawn point of the boss in the shared last room.
    pub boss_point: String,
    /// What the boss's death adds to the score of the last hitter's team (official: 100); that team wins.
    pub boss_points: NonZeroU32,
    /// Where a team comes back to life once its rooms up to `room` are clear; before any, its start.
    pub respawn_points: Vec<TempleRespawn>,
}

/// One room of monsters: a point for each team.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TempleRoom {
    /// Team A's (Karus, the Lunaskar rooms) point.
    pub team_a: String,
    /// Team B's (El Morad, the Protean rooms) point.
    pub team_b: String,
}

/// The respawn point of a team once a room is clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TempleRespawn {
    /// The room, 1 = the first.
    pub room: NonZeroU8,
    /// 1 = team A, 2 = team B.
    pub team: NonZeroU8,
    /// Where, whole centimetres.
    pub center_cm: [i32; 3],
}

impl TempleConfig {
    /// The room (1 = the first) and the team (1 or 2) whose monsters stand at the spawn point `point`; `None` = the
    /// point is no room's.
    pub fn room_of(&self, point: &str) -> Option<(u8, u8)> {
        self.rooms.iter().zip(1_u8..).find_map(|(room, number)| {
            if room.team_a == point {
                Some((number, 1))
            } else if room.team_b == point {
                Some((number, 2))
            } else {
                None
            }
        })
    }

    /// The number of rooms before the boss's.
    pub fn room_count(&self) -> u8 {
        u8::try_from(self.rooms.len()).unwrap_or(u8::MAX)
    }

    /// Where `team` comes back to life with its rooms up to `cleared` clear: the point of the highest of them that has
    /// one; `None` = its start.
    pub fn respawn_of(&self, team: u8, cleared: u8) -> Option<[i32; 3]> {
        self.respawn_points
            .iter()
            .filter(|point| point.team.get() == team && point.room.get() <= cleared)
            .max_by_key(|point| point.room)
            .map(|point| point.center_cm)
    }

    /// Checks what serde cannot: rooms exist, every point is named once, and each respawn point belongs to a room and a
    /// team.
    pub(super) fn checked(self) -> Result<Self, EventProblem> {
        let problem = |text: String| Err(EventProblem::Configuration(format!("temple: {text}")));
        if self.rooms.is_empty() || self.rooms.len() >= usize::from(u8::MAX) {
            return problem(format!("{} rooms", self.rooms.len()));
        }
        let mut names = BTreeSet::new();
        let points = self
            .rooms
            .iter()
            .flat_map(|room| [&room.team_a, &room.team_b])
            .chain([&self.boss_point]);
        for point in points {
            if point.is_empty() || !names.insert(point.as_str()) {
                return problem(format!("the point {point:?} is empty or named twice"));
            }
        }
        let mut respawns = BTreeSet::new();
        for point in &self.respawn_points {
            let key = (point.room, point.team);
            if point.room.get() > self.room_count()
                || point.team.get() > TEAMS
                || !respawns.insert(key)
            {
                return problem(format!(
                    "the respawn point of room {} and team {} is no room's or named twice",
                    point.room, point.team
                ));
            }
        }
        Ok(self)
    }
}
