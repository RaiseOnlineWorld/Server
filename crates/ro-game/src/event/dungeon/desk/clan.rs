//! The desk's side of the clan boss (Phase 7 Task 11c, zone 8000): the leader opens the room and goes in first, the
//! others follow while it is open.
//!
//! Everybody who enters needs a premium on its account (official: one entry a day with a premium, F 17971 edited
//! 2025-10-09; `EntryRefusal::NoPremium`, WP-2.7).
//!
//! The rights come with the request: whoever sends one ([`ClanStep`]) has asked the owner of the clans. Whoever leaves
//! the clan inside goes home after the same notice as somebody that leaves its party.
//!
//! `guessed`: the fewest players (official: 8) are counted over the members that play when the leader opens, because
//! the leader enters alone; a room that is starting or open is the only one of its clan.

use std::collections::BTreeSet;
use std::sync::Arc;

use ro_protocol::enums::EDungeonType;
use ro_util::{CharacterId, ZoneId};

use super::door::{Entered, Entry};
use super::{Desk, Done};
use crate::event::dungeon::entry::DungeonRefusal;
use crate::event::dungeon::group::GroupChange;
use crate::event::dungeon::port::{ClanRoomState, ClanRooms, ClanStep};
use crate::event::dungeon::wire::DungeonLine;
use crate::world::RoomKey;

/// The zone of the clan boss.
pub const CLAN_BOSS: ZoneId = ZoneId(8_000);
/// The place of the highest level in the boss's list of six.
const HIGHEST_LEVEL: i16 = 5;

/// The difficulty of the boss for a clan of `grade` with `action_points`: the boss has the level of the clan
/// (official). A clan without `top_level_points` for the highest one meets the one below it (`guessed`; the number is
/// the mechanic setting `ClanBossTopLevelActionPoints`, K386; official: PN 11.0.3 and PN 14.0.0,
/// `docs/research/web/2026-12-22-open-rules.md`, registered in `docs/phase-8/guessed-values.md`, P9-494).
pub fn boss_difficulty(grade: i16, action_points: i64, top_level_points: i64) -> u8 {
    let level = grade.saturating_sub(1).clamp(0, HIGHEST_LEVEL);
    let level = if level == HIGHEST_LEVEL && action_points < top_level_points {
        HIGHEST_LEVEL - 1
    } else {
        level
    };
    u8::try_from(level).unwrap_or(0)
}

/// The room of a clan.
#[derive(Debug)]
pub(super) struct ClanRun {
    /// `None` = it is being opened.
    room: Option<RoomKey>,
    /// Who went in or is on the way, and belongs to the clan as far as the desk was told.
    inside: BTreeSet<CharacterId>,
}

fn entry_of(zone: ZoneId, by: CharacterId, difficulty: u8) -> Entry {
    Entry {
        zone,
        kind: EDungeonType::Clan,
        difficulty,
        characters: vec![by],
        registered: Vec::new(),
    }
}

impl Desk {
    pub(super) async fn clan_asked(&mut self, by: CharacterId, clan: i32, step: ClanStep) {
        match step {
            ClanStep::Open { difficulty, online } => {
                self.open_clan(by, clan, difficulty, online).await
            }
            ClanStep::Join => self.join_clan(by, clan).await,
            ClanStep::Left => self.left_clan(by, clan).await,
            ClanStep::Members(members) => {
                let inside = self.clans.get(&clan).map(|run| run.inside.clone());
                for who in inside.unwrap_or_default() {
                    if !members.contains(&who) {
                        self.left_clan(who, clan).await;
                    }
                }
            }
        }
        self.publish_clans();
    }

    async fn open_clan(&mut self, by: CharacterId, clan: i32, difficulty: u8, online: u32) {
        if self.clans.contains_key(&clan) {
            self.line(by, DungeonLine::ClanRoomOpen).await;
            return;
        }
        let Some(least) = self.door.fewest(self.door.rules.clan_boss) else {
            self.line(by, DungeonLine::Refused(DungeonRefusal::Closed))
                .await;
            return;
        };
        if online < least {
            self.line(by, DungeonLine::Refused(DungeonRefusal::TooFew(least)))
                .await;
            return;
        }
        if !self.begin(by).await {
            return;
        }
        let run = ClanRun {
            room: None,
            inside: BTreeSet::from([by]),
        };
        self.clans.insert(clan, run);
        let door = Arc::clone(&self.door);
        // A task that panics sends this, so the clan does not stay at "starting" (P9-286).
        let if_lost = Done::ClanOpened {
            by,
            clan,
            entry: entry_of(door.rules.clan_boss, by, difficulty),
            result: Err(DungeonLine::Failed),
        };
        self.spawn(
            async move {
                let entry = entry_of(door.rules.clan_boss, by, difficulty);
                let result = door.enter(&entry).await;
                Done::ClanOpened {
                    by,
                    clan,
                    entry,
                    result,
                }
            },
            if_lost,
        );
    }

    async fn join_clan(&mut self, by: CharacterId, clan: i32) {
        let open = self
            .clans
            .get(&clan)
            .and_then(|run| self.rooms.get(&run.room?))
            .filter(|open| !open.is_over)
            .map(|open| (open.room, open.difficulty));
        let Some((room, difficulty)) = open else {
            self.line(by, DungeonLine::NoClanRoom).await;
            return;
        };
        if !self.begin(by).await {
            return;
        }
        // From now on: whoever leaves the clan on the way in goes home too.
        if let Some(run) = self.clans.get_mut(&clan) {
            run.inside.insert(by);
        }
        let door = Arc::clone(&self.door);
        let if_lost = Done::ClanJoined {
            by,
            clan,
            result: Err(DungeonLine::Failed),
        };
        self.spawn(
            async move {
                let result = door
                    .follow(room, &entry_of(door.rules.clan_boss, by, difficulty))
                    .await;
                Done::ClanJoined { by, clan, result }
            },
            if_lost,
        );
    }

    async fn left_clan(&mut self, who: CharacterId, clan: i32) {
        let Some(run) = self.clans.get_mut(&clan) else {
            return;
        };
        let (Some(key), true) = (run.room, run.inside.remove(&who)) else {
            return;
        };
        let now = self.door.clock.now();
        let change = GroupChange::Left { group: clan, who };
        let actions = match self.rooms.get_mut(&key).filter(|open| !open.is_over) {
            Some(open) => open.watch.changed(&change, now),
            None => return,
        };
        self.act(key, actions).await;
    }

    pub(super) async fn clan_opened(
        &mut self,
        by: CharacterId,
        clan: i32,
        entry: Entry,
        result: Result<Entered, DungeonLine>,
    ) {
        let mut is_stranger = false;
        match (&result, self.clans.get_mut(&clan)) {
            (Ok(entered), Some(run)) => {
                run.room = Some(entered.room.key);
                // It left the clan, or the clan ended, while the room was opened.
                is_stranger = !run.inside.contains(&by);
            }
            _ => {
                self.clans.remove(&clan);
            }
        }
        self.entered(by, entry, None, result).await;
        if is_stranger {
            if let Some(run) = self.clans.get_mut(&clan) {
                run.inside.insert(by);
            }
            self.left_clan(by, clan).await;
        }
        self.publish_clans();
    }

    pub(super) async fn clan_joined(
        &mut self,
        by: CharacterId,
        clan: i32,
        result: Result<(), DungeonLine>,
    ) {
        let Err(line) = result else {
            return;
        };
        if let Some(run) = self.clans.get_mut(&clan) {
            run.inside.remove(&by);
        }
        self.line(by, line).await;
    }

    /// Lets go of the rooms that are over, and shows the others where they changed.
    pub(super) fn publish_clans(&mut self) {
        let rooms = &self.rooms;
        self.clans.retain(|_, run| {
            run.room
                .is_none_or(|key| rooms.get(&key).is_some_and(|open| !open.is_over))
        });
        let shown: ClanRooms = self
            .clans
            .iter()
            .map(|(clan, run)| {
                let state = match run.room {
                    Some(_) => ClanRoomState::Open,
                    None => ClanRoomState::Starting,
                };
                (*clan, state)
            })
            .collect();
        self.clan_rooms.send_if_modified(|known| {
            let is_new = *known != shown;
            if is_new {
                *known = shown;
            }
            is_new
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The seeded `ClanBossTopLevelActionPoints` (migration content/0902).
    const SEEDED: i64 = 10_000;

    #[test]
    fn boss_level_is_the_clan_level() {
        for (grade, action_points, difficulty) in [
            (0, 0, 0),
            (1, 0, 0),
            (3, 0, 2),
            (5, 0, 4),
            (6, 9_999, 4),
            (6, 10_000, 5),
            (9, 10_000, 5),
        ] {
            assert_eq!(
                boss_difficulty(grade, action_points, SEEDED),
                difficulty,
                "{grade} {action_points}"
            );
        }
    }

    /// K386: the threshold of the highest level is the setting, not a number of the code.
    #[test]
    fn the_highest_level_follows_the_setting() {
        assert_eq!(boss_difficulty(6, 4_999, 5_000), 4);
        assert_eq!(boss_difficulty(6, 5_000, 5_000), 5);
        assert_eq!(
            boss_difficulty(6, 9_999, 0),
            5,
            "no threshold: the clan's level"
        );
        assert_eq!(
            boss_difficulty(3, 0, 5_000),
            2,
            "only the highest level needs points"
        );
    }
}
