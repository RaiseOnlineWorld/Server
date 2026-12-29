//! What each kind of event does by itself, driven by the tables (plan decision D2): the module a plain event
//! runs with, and the ground a script stands on. One module per run, so two events in one instance know
//! nothing of each other (K15).
//!
//! Every function runs in the apply phase and answers with [`EventAction`]s; the instance carries them out.
//!
//! **Built** ([`is_built`]): the time bosses, the bosses of an hour window, the seasonal events, the team war (kills of players, the
//! result and who is paid), the deathmatch (its character choice and its board included), the mount race (K390 (3)), and
//! the bonus events, which run in the director alone, and Sevenfold, whose machine the director runs for every channel
//! (K390 (3)). The rest of the kinds never starts: the director refuses them until their tasks are done.

use std::fmt;
use std::num::NonZeroU32;
use std::time::Instant;

use ro_content::CharacterClass;
use ro_content::event::config::{EventConfig, TeamWarConfig};
use ro_content::event::definition::EventModuleKind;
use ro_content::event::reward::{MatchResult, ResultKey};
use ro_util::CharacterId;

use super::free_for_all::death_match::{BoardLine, ChoiceRefusal, Match, MatchPhase, MatchRules};
use super::mount_race::RaceStep;
use super::mount_race::racing::Racing;
use super::run::{EventRun, Member, RunPlayer};
use super::script::{ScriptUnit, Winner};
use super::side::EventSide;
use super::state::RoomState;
use crate::reward::choice::Participant;

const PERCENT: u64 = 100;

/// Whether the event director can run an event of this kind.
pub const fn is_built(module: EventModuleKind) -> bool {
    match module {
        EventModuleKind::BossTime
        | EventModuleKind::BossHourWindow
        | EventModuleKind::TeamWar
        | EventModuleKind::Deathmatch
        | EventModuleKind::Seasonal
        | EventModuleKind::Bonus
        | EventModuleKind::LuckyDraw
        | EventModuleKind::HuntingRace
        | EventModuleKind::CollectionRace
        // The director runs its machine for every channel; its spawn groups stand like a seasonal event's
        // (K390 (3), `world/event/service/world_events.rs`).
        | EventModuleKind::Sevenfold
        // K390 (3): [`super::mount_race::racing`].
        | EventModuleKind::MountRace
        // K390 (3): the director runs the war's machine (`world/event/service/world_events/war.rs`).
        | EventModuleKind::CastleWar
        // K394: the director runs its machine (`world/event/service/world_events/five_clan.rs`).
        | EventModuleKind::FiveClan => true,
        // A dungeon is opened, ended and paid by the dungeon desk ([`super::dungeon::desk`]), never here.
        EventModuleKind::Dungeon => false,
    }
}

/// What a module wants done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventAction {
    /// A member made points for its team.
    Score {
        /// 1 or 2.
        team: u8,
        /// Whose points they are.
        by: Option<CharacterId>,
        /// How many.
        points: i32,
    },
    /// The run is over with this result.
    Finish(Winner),
    /// An attached event has nothing left to do in this instance (its boss is dead).
    Done,
    /// A rider reached the finish sooner than the race speed allows (the mount race): a violation.
    TooFast(CharacterId),
    /// A rider took a check point of the mount race (its number in the content's list): it gets one of the
    /// check point's items at random.
    Gift {
        /// The rider.
        character: CharacterId,
        /// The check point.
        gift_box: u16,
    },
}

/// Who died, once for each death.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fallen {
    /// A player.
    Player(CharacterId),
    /// A monster.
    Unit(ScriptUnit),
}

/// The behaviour of one kind of event. Every function has the answer of an event that does nothing.
pub trait EventModule: Send + fmt::Debug {
    /// The run began, or goes on after a restart.
    fn on_start(&mut self, _run: &EventRun, _now: Instant) -> Vec<EventAction> {
        Vec::new()
    }

    /// Once a tick while the run lasts.
    fn on_tick(&mut self, _run: &EventRun, _now: Instant) -> Vec<EventAction> {
        Vec::new()
    }

    /// A player came in, for the first time or again.
    fn on_player_enter(&mut self, _run: &EventRun, _player: &RunPlayer, _now: Instant) {}

    /// A player gave its place up.
    fn on_player_leave(&mut self, _run: &EventRun, _player: &RunPlayer, _now: Instant) {}

    /// Somebody died; `killer` = the player that did it.
    fn on_unit_killed(
        &mut self,
        _run: &EventRun,
        _fallen: &Fallen,
        _killer: Option<CharacterId>,
        _now: Instant,
    ) -> Vec<EventAction> {
        Vec::new()
    }

    /// The side of a member now (`can_attack`); `None` = the zone's rule decides.
    fn side_of(&self, _run: &EventRun, _player: &RunPlayer, _now: Instant) -> Option<EventSide> {
        None
    }

    /// Who won by the data: the time is up or the score is reached, and no script said it.
    fn decide(&self, _run: &EventRun) -> Winner {
        Winner::Nobody
    }

    /// Who is paid for `winner`, with what each one reached. Whoever is not in the answer gets nothing.
    fn participants(&self, _run: &EventRun, _winner: Winner) -> Vec<Participant> {
        Vec::new()
    }

    /// Whether `character` may pick a prepared character of `class` now (`sendDeathMatchReset`); `is_dead` = it lies
    /// dead. An event without prepared characters offers none.
    ///
    /// # Errors
    /// [`ChoiceRefusal`].
    fn may_choose(
        &self,
        _character: CharacterId,
        _class: CharacterClass,
        _is_dead: bool,
        _now: Instant,
    ) -> Result<(), ChoiceRefusal> {
        Err(ChoiceRefusal::NotInside)
    }

    /// `character` plays the prepared character of `class` it picked (apply phase, after the swap).
    fn chose(&mut self, _character: CharacterId, _class: CharacterClass) {}

    /// The board to send now (`Update_DM_LeaderBoard`), with whether the match is over; `None` = none is due.
    fn board_due(&mut self, _now: Instant) -> Option<(Vec<BoardLine>, bool)> {
        None
    }

    /// An accepted move of a member, from `step.from` to `step.to` (the mount race judges its finish).
    fn on_player_step(
        &mut self,
        _run: &EventRun,
        _character: CharacterId,
        _step: &RaceStep,
    ) -> Vec<EventAction> {
        Vec::new()
    }

    /// The riders to send now (`ClientUpdateRaceRank`), first place first; `None` = none is due.
    fn race_rank_due(&mut self, _run: &EventRun, _now: Instant) -> Option<Vec<CharacterId>> {
        None
    }
}

/// The module of `run`, at the start of the run.
pub fn module_of(run: &EventRun, now: Instant) -> Box<dyn EventModule> {
    let setup = run.setup();
    match (&setup.config, setup.module) {
        (EventConfig::TeamWar(config), _) => Box::new(TeamWar(config.clone())),
        (EventConfig::Deathmatch(config), _) => Box::new(Deathmatch(
            Match::new(
                MatchRules {
                    preparation: setup.preparation,
                    // The run's own clock ends it; a match without a length lasts as long as the room.
                    duration: setup.duration.unwrap_or(crate::deadline::LONGEST_WAIT),
                    winning_points: setup.winning_score,
                    points_per_kill: u32::try_from(setup.rules.player_kill_points).unwrap_or(1),
                    expelled_after_leaves: config.expelled_after_leaves,
                },
                now,
            ),
            config.pool_minimum_kills,
        )),
        (EventConfig::MountRace(config), _) => Box::new(Racing::new(config, setup.duration)),
        (_, EventModuleKind::BossTime) => Box::new(BossTime),
        _ => Box::new(Seasonal),
    }
}

/// The member's level as a gift group reads it.
fn level_of(member: &Member) -> u8 {
    u8::try_from(member.player.level.max(0)).unwrap_or(u8::MAX)
}

fn result_key(
    run: &EventRun,
    member: &Member,
    result: MatchResult,
    group: Option<u8>,
) -> ResultKey {
    ResultKey::Match {
        result,
        gift_group: group,
        difficulty: run.setup().difficulty.map(u8::from),
        gear_score: member.player.gear_score,
    }
}

/// A side only while the fight runs.
fn in_the_fight(state: RoomState, side: EventSide) -> EventSide {
    if state.is_running() {
        side
    } else {
        EventSide::Peace
    }
}

// ---------------------------------------------------------------------- team war

/// Two teams: a killed player of the other team is a point, the higher score wins.
///
/// The result pays each team by its outcome, the same list to every member: the winners `WinGift`, the losers
/// `LostGift`, both teams `BeraberGift` at a draw (verified for the base room `EventRoom_Bp`, which asks
/// `GiftVerCpp` once per team; `docs/phase-7/re-partA-events.md` A8). The level groups and the gear score of the
/// other rooms come on top through the reward rows.
#[derive(Debug)]
struct TeamWar(TeamWarConfig);

impl TeamWar {
    /// Whether a side with this result is paid at all, by the scores.
    fn pays(&self, result: MatchResult, scores: [u32; 2], own: u32) -> bool {
        let best = scores.into_iter().max().unwrap_or(0);
        let lowest = scores.into_iter().min().unwrap_or(0);
        match result {
            MatchResult::Win => true,
            MatchResult::Draw => self
                .0
                .draw_minimum_score
                .is_none_or(|needed| lowest >= needed.get()),
            MatchResult::Lose => {
                self.0
                    .loser_minimum_score
                    .is_none_or(|needed| own >= needed.get())
                    && self.0.loser_minimum_winner_percent.is_none_or(|percent| {
                        u64::from(own).saturating_mul(PERCENT)
                            >= u64::from(best).saturating_mul(u64::from(percent.get()))
                    })
            }
        }
    }
}

impl EventModule for TeamWar {
    /// A team of which nobody came is no opponent: the fight ends at once and pays nobody.
    fn on_start(&mut self, run: &EventRun, _now: Instant) -> Vec<EventAction> {
        let is_there = |team: u8| run.members().any(|member| member.player.team == Some(team));
        if is_there(1) && is_there(2) {
            Vec::new()
        } else {
            tracing::info!(event = %run.setup().code, "a team did not come: the fight does not take place");
            vec![EventAction::Finish(Winner::Nobody)]
        }
    }

    fn on_unit_killed(
        &mut self,
        run: &EventRun,
        fallen: &Fallen,
        killer: Option<CharacterId>,
        _now: Instant,
    ) -> Vec<EventAction> {
        let Fallen::Player(victim) = fallen else {
            // What a crystal or a tower is worth stands at its spawn point (Task 15).
            return Vec::new();
        };
        let team_of = |character: CharacterId| run.member(character).and_then(|m| m.player.team);
        match (killer.and_then(team_of), team_of(*victim)) {
            (Some(team), Some(other)) if team != other => vec![EventAction::Score {
                team,
                by: killer,
                points: run.setup().rules.player_kill_points,
            }],
            _ => Vec::new(),
        }
    }

    fn side_of(&self, run: &EventRun, player: &RunPlayer, _now: Instant) -> Option<EventSide> {
        let side = player.team.map_or(EventSide::Peace, EventSide::Team);
        Some(in_the_fight(run.state(), side))
    }

    fn decide(&self, run: &EventRun) -> Winner {
        match run.scores() {
            [one, two] if one > two => Winner::Team(1),
            [one, two] if two > one => Winner::Team(2),
            _ => Winner::Draw,
        }
    }

    fn participants(&self, run: &EventRun, winner: Winner) -> Vec<Participant> {
        let result_of = |team: u8| match winner {
            Winner::Team(won) if won == team => Some(MatchResult::Win),
            Winner::Team(_) => Some(MatchResult::Lose),
            Winner::Draw => Some(MatchResult::Draw),
            Winner::Player(_) | Winner::Nobody => None,
        };
        let best_of = |team: u8| {
            run.members()
                .filter(|member| member.player.team == Some(team))
                .map(|member| member.points)
                .max()
                .unwrap_or(0)
        };
        run.members()
            .filter_map(|member| {
                let team = member.player.team?;
                let result = result_of(team)?;
                let own = usize::from(team)
                    .checked_sub(1)
                    .and_then(|place| run.scores().get(place).copied())?;
                let has_share = self.0.reward_minimum_share_percent.is_none_or(|percent| {
                    u64::from(member.points).saturating_mul(PERCENT)
                        >= u64::from(best_of(team)).saturating_mul(u64::from(percent.get()))
                });
                if !has_share || !self.pays(result, run.scores(), own) {
                    return None;
                }
                let group = self
                    .0
                    .gift_group(level_of(member))
                    .map(std::num::NonZeroU8::get);
                Some(Participant {
                    character: member.player.character,
                    reached: result_key(run, member, result, group),
                    place: None,
                    team: Some(i16::from(team)),
                    is_inside: member.away_since.is_none(),
                    draws_from_pool: true,
                })
            })
            .collect()
    }
}

// ---------------------------------------------------------------------- deathmatch

/// Everybody against everybody ([`Match`]), with the kills a player needs for the draw of the pool.
#[derive(Debug)]
struct Deathmatch(Match, Option<NonZeroU32>);

impl EventModule for Deathmatch {
    fn on_player_enter(&mut self, run: &EventRun, player: &RunPlayer, now: Instant) {
        if let Err(refusal) = self.0.enter(player.character, now) {
            // It stands there and fights nobody; the reward task pays nobody without a place.
            tracing::info!(
                event = %run.setup().code,
                character_id = player.character.0,
                %refusal,
                "the player does not take part any more"
            );
        }
    }

    fn on_player_leave(&mut self, _run: &EventRun, player: &RunPlayer, _now: Instant) {
        self.0.leave(player.character, true);
    }

    fn on_unit_killed(
        &mut self,
        _run: &EventRun,
        fallen: &Fallen,
        killer: Option<CharacterId>,
        now: Instant,
    ) -> Vec<EventAction> {
        let Fallen::Player(victim) = fallen else {
            return Vec::new();
        };
        if self.0.died(*victim, killer, now) {
            let first = self.0.board().first().map(|line| line.character);
            vec![EventAction::Finish(
                first.map_or(Winner::Draw, Winner::Player),
            )]
        } else {
            Vec::new()
        }
    }

    fn side_of(&self, run: &EventRun, player: &RunPlayer, now: Instant) -> Option<EventSide> {
        // Whoever may be hurt by a second fighter is one itself.
        let fights = self.0.is_fighter(player.character, now);
        let side = if fights {
            EventSide::Free
        } else {
            EventSide::Peace
        };
        Some(in_the_fight(run.state(), side))
    }

    fn decide(&self, _run: &EventRun) -> Winner {
        match self.0.board().first() {
            Some(line) => Winner::Player(line.character),
            None => Winner::Nobody,
        }
    }

    fn may_choose(
        &self,
        character: CharacterId,
        class: CharacterClass,
        is_dead: bool,
        now: Instant,
    ) -> Result<(), ChoiceRefusal> {
        self.0.may_choose(character, class, is_dead, now)
    }

    fn chose(&mut self, character: CharacterId, class: CharacterClass) {
        self.0.chose(character, class);
    }

    fn board_due(&mut self, now: Instant) -> Option<(Vec<BoardLine>, bool)> {
        let board = self.0.board_due(now)?;
        Some((board, self.0.phase(now) == MatchPhase::Over))
    }

    fn participants(&self, run: &EventRun, winner: Winner) -> Vec<Participant> {
        if winner == Winner::Nobody {
            return Vec::new();
        }
        self.0
            .board()
            .into_iter()
            .filter_map(|line| {
                let member = run.member(line.character)?;
                let place = u16::try_from(line.place).ok()?;
                Some(Participant {
                    character: line.character,
                    reached: ResultKey::Placement(place),
                    place: Some(place),
                    team: None,
                    is_inside: member.away_since.is_none(),
                    draws_from_pool: self.1.is_none_or(|kills| line.kills >= kills.get()),
                })
            })
            .collect()
    }
}

// ---------------------------------------------------------------------- attached events

/// A boss at a fixed hour: the run is over in this instance when it is dead.
#[derive(Debug)]
struct BossTime;

impl EventModule for BossTime {
    fn on_unit_killed(
        &mut self,
        run: &EventRun,
        fallen: &Fallen,
        _killer: Option<CharacterId>,
        _now: Instant,
    ) -> Vec<EventAction> {
        match fallen {
            Fallen::Unit(unit) if run.wants_group(&unit.group) => vec![EventAction::Done],
            _ => Vec::new(),
        }
    }
}

/// Spawn groups that stand while the event runs, the bosses of an hour window among them; the instance brings
/// and takes them.
#[derive(Debug)]
struct Seasonal;

impl EventModule for Seasonal {}

#[cfg(test)]
mod tests;
