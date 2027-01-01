//! Inferno Temple (Phase 11 events WP-B): the team war of [`super::module`] with the temple's rooms on top, after the
//! official guide F 18698 (edited 26 May 2026, read 2026-12-29; `docs/research/guide/events-2026-12-29.md` section 5).
//!
//! - **Rooms.** Each team fights through three rooms of four monsters of its own, then both meet in the boss's room
//!   ([`TempleConfig`]). A room is clear when its monsters died, whoever killed them.
//! - **Doors.** The iron door of a room opens when the room is clear, and by itself once the room's time is up: the
//!   guide says the doors open every 10 minutes even with the monsters alive. Door `n` therefore opens at the latest
//!   `n` intervals into the fight (`door_interval_minutes`), on the fight's own clock, so a pause holds the doors too.
//!   That the time runs from the start of the fight and not from the opening of the door before is `guessed` (the
//!   guide names both "10 minutes in every room" and "every 10 minutes"; K410 (7) chose the fight's start). The door
//!   is the level's `BP_Door_C` of the team's nation (`Juraid_Nation`) and the room (`Juraid_DoorNum`); the official
//!   room controller `EventRoom_Bp_COM_C` opens it with `OpenTheDoor`, whose multicast `OpenDoorMultiCast` plays the
//!   opening on every client (RE E1, `docs/phase-11/re-p11-e1-inferno-temple-doors.md` on phase-4-item). The class's
//!   net cache is known (RE B17 Q4, `re-p11-batch17-seven-statics.md`: the replicated `IsOpened?` and the reliable,
//!   parameterless multicast `OpenDoorMultiCast`, the class's one net function), but the instance does not send it yet
//!   ([`EventAction::DoorOpened`]): the door actors stand in a streaming sublevel the level export did not capture,
//!   so their names and paths are not known (a live read; R-PROTO-1).
//! - **Rooms by the score.** The official controller compares the nation's event score, which the server pushes
//!   (`CmdModifyEventScore` → `ClientOnScoreChanged` → `CheckDoors`), with 4, 8 and 12 (RE B17 Q5). Here a room opens
//!   when its four monsters died, the same as +1 per room monster without the players' kills; that rule is the
//!   server's and is `guessed`.
//! - **Respawn.** When a team's door opens, its revive point moves past that room (its `respawn_points`), its start
//!   before ([`EventModule::revive_point`]): the door's `ModifyTown` moves the nation's town to the opened room
//!   (`MMOEventRoom:UpdatePlayersTownRuntime`, RE E1), so a door opened by its time moves it too. The teleport button
//!   keeps leading to the start (the town points of its side; whether `UpdatePlayersTownRuntime` also moves the button's
//!   town is not known).
//! - **Boss.** Its death adds `boss_points` (official 100) to the team of the last hitter, and that team wins at once
//!   (F 18698: the last hitter's nation wins). Its box goes to the largest damage, which is the loot owner's rule for
//!   every monster ([`crate::loot::owner`], mode 0): nothing of it is decided here.
//! - Everything else, players' kills, sides, the result by the scores and who is paid, is the team war's.

use std::time::{Duration, Instant};

use ro_content::event::config::TeamWarConfig;
use ro_content::event::temple::TempleConfig;
use ro_util::CharacterId;

use super::module::{EventAction, EventModule, Fallen, TeamWar};
use super::run::{EventRun, RunPlayer};
use super::script::Winner;
use super::side::EventSide;
use crate::reward::choice::Participant;

const SECONDS_PER_MINUTE: u64 = 60;
/// The teams: 1 (A) and 2 (B).
const TEAMS: [u8; 2] = [1, 2];

/// What one team reached in the temple.
#[derive(Debug, Default)]
struct Progress {
    /// The deaths at each room's point, room 1 first.
    kills: Vec<u8>,
    /// The doors told to the instance already: doors 1 to this one are open.
    doors_open: u8,
}

/// The run of a temple.
#[derive(Debug)]
pub(super) struct Temple {
    war: TeamWar,
    rooms: TempleConfig,
    door_interval: Option<Duration>,
    /// Team A, team B.
    teams: [Progress; 2],
}

impl Temple {
    /// The temple of `config`, whose `temple` is `rooms`.
    pub(super) fn new(config: TeamWarConfig, rooms: TempleConfig) -> Self {
        let door_interval = config
            .door_interval_minutes
            .map(|minutes| Duration::from_secs(u64::from(minutes.get()) * SECONDS_PER_MINUTE));
        let room_count = usize::from(rooms.room_count());
        Self {
            war: TeamWar::new(config),
            rooms,
            door_interval,
            teams: [(); 2].map(|()| Progress {
                kills: vec![0; room_count],
                doors_open: 0,
            }),
        }
    }

    fn progress(&self, team: u8) -> Option<&Progress> {
        self.teams.get(usize::from(team.checked_sub(1)?))
    }

    fn progress_mut(&mut self, team: u8) -> Option<&mut Progress> {
        self.teams.get_mut(usize::from(team.checked_sub(1)?))
    }

    /// The rooms of `team` that are clear one after the other from room 1.
    fn cleared(&self, team: u8) -> u8 {
        let needed = self.rooms.room_monsters.get();
        self.progress(team).map_or(0, |progress| {
            let clear = progress.kills.iter().take_while(|kills| **kills >= needed);
            u8::try_from(clear.count()).unwrap_or(u8::MAX)
        })
    }

    /// How far the fight is: its length less what is left, so that a pause stops it too. `None` = the run has no
    /// fixed length or is not fighting.
    fn fought(run: &EventRun, now: Instant) -> Option<Duration> {
        if !run.state().is_running() {
            return None;
        }
        let length = run.setup().duration?;
        let left = Duration::from_secs(run.seconds_left(now)?);
        Some(length.saturating_sub(left))
    }

    /// The doors of `team` that are open now: door `n` is open when rooms 1 to `n` are clear or their time is up.
    fn doors_open(&self, team: u8, fought: Option<Duration>) -> u8 {
        let by_time = match (self.door_interval, fought) {
            (Some(interval), Some(fought)) if !interval.is_zero() => {
                let doors = fought.as_secs() / interval.as_secs().max(1);
                u8::try_from(doors).unwrap_or(u8::MAX)
            }
            _ => 0,
        };
        self.cleared(team).max(by_time).min(self.rooms.room_count())
    }
}

impl EventModule for Temple {
    fn on_start(&mut self, run: &EventRun, now: Instant) -> Vec<EventAction> {
        self.war.on_start(run, now)
    }

    fn on_tick(&mut self, run: &EventRun, now: Instant) -> Vec<EventAction> {
        let fought = Self::fought(run, now);
        let mut actions = self.war.on_tick(run, now);
        for team in TEAMS {
            let open = self.doors_open(team, fought);
            let Some(progress) = self.progress_mut(team) else {
                continue;
            };
            while progress.doors_open < open {
                progress.doors_open = progress.doors_open.saturating_add(1);
                actions.push(EventAction::DoorOpened {
                    team,
                    door: progress.doors_open,
                });
            }
        }
        actions
    }

    fn on_player_enter(&mut self, run: &EventRun, player: &RunPlayer, now: Instant) {
        self.war.on_player_enter(run, player, now);
    }

    fn on_player_exit(&mut self, run: &EventRun, player: &RunPlayer, now: Instant) {
        self.war.on_player_exit(run, player, now);
    }

    fn on_unit_killed(
        &mut self,
        run: &EventRun,
        fallen: &Fallen,
        killer: Option<CharacterId>,
        now: Instant,
    ) -> Vec<EventAction> {
        let Fallen::Unit(unit) = fallen else {
            return self.war.on_unit_killed(run, fallen, killer, now);
        };
        if unit.point == self.rooms.boss_point {
            let team = killer
                .and_then(|character| run.member(character))
                .and_then(|member| member.player.team);
            let Some(team) = team else {
                // Nobody of a team struck last: the scores decide at the end.
                tracing::info!(event = %run.setup().code, "the temple's boss died without a team's last hit");
                return Vec::new();
            };
            let points = i32::try_from(self.rooms.boss_points.get()).unwrap_or(i32::MAX);
            return vec![
                EventAction::Score {
                    team,
                    by: killer,
                    points,
                },
                EventAction::Finish(Winner::Team(team)),
            ];
        }
        if let Some((room, team)) = self.rooms.room_of(&unit.point) {
            let kills = room
                .checked_sub(1)
                .and_then(|place| self.progress_mut(team)?.kills.get_mut(usize::from(place)));
            if let Some(kills) = kills {
                *kills = kills.saturating_add(1);
            }
            // A room's monster is worth nothing to the score (no source names points for them).
            return Vec::new();
        }
        self.war.on_unit_killed(run, fallen, killer, now)
    }

    fn side_of(&self, run: &EventRun, player: &RunPlayer, now: Instant) -> Option<EventSide> {
        self.war.side_of(run, player, now)
    }

    fn decide(&self, run: &EventRun) -> Winner {
        self.war.decide(run)
    }

    fn participants(&self, run: &EventRun, winner: Winner) -> Vec<Participant> {
        self.war.participants(run, winner)
    }

    fn revive_point(&self, _run: &EventRun, player: &RunPlayer) -> Option<[i32; 3]> {
        let team = player.team?;
        // RE E1: the door's `ModifyTown` moves the town as it opens, however it opened.
        let open = self
            .progress(team)
            .map_or(0, |progress| progress.doors_open);
        self.rooms.respawn_of(team, open)
    }
}

#[cfg(test)]
mod tests;
