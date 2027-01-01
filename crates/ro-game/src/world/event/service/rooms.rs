//! The rooms of the occurrences: opened for the players that registered, paid once with their result, closed
//! after a while.
//!
//! **A room is told of its event before its first player comes.** The attach is in the queue of the instance
//! before anybody is moved; when the instance does not take it, the room is closed and nobody goes there.
//!
//! **The end of a room** (plan rule 11, [`super::super::finish`]): the instance reports its result; World says
//! who is inside and who lost the connection a moment ago; the gifts are chosen; the end and the payments are
//! written in one transaction; only then do the players see the result. A paid end the database refuses for
//! good shows no result: the room stops (P9-484). Then the room stays open for as long
//! as a late player may still come back ([`LATE_GRACE`]), and for the time the result is shown.
//!
//! **The instance decides who won, World who is there.** What the instance reports of a player counts only
//! while World knows the player as a member of the room.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Instant;

use ro_content::EventSettingKey as Key;
use ro_db::{EndReason, EventRoomRunId, EventRunId, RoomOpener};
use ro_protocol::enums::{EDungeonDifficulty, EEventRoomWinnerType};
use ro_util::{CharacterId, EventId};

use super::super::director::RunTicket;
use super::super::finish::{self, LATE_GRACE, RoomPayment};
use super::super::keeper::{OpenedRoom, RoomMember, RoomPlan};
use super::EventService;
use super::instances::{event, send};
use crate::deadline::lock_until;
use crate::event::gifts::gifts_of;
use crate::event::message::{Attach, EventInput, EventReport, RoomResult};
use crate::event::run::{RoomFacts, RunKey, RunSetup};
use crate::event::script::Winner;
use crate::instance::InstanceHandle;
use crate::reward::choice::{Participant, payments};
use crate::world::RoomRoll;

/// The players for one room.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct MatchedRoom {
    /// Who enters.
    pub members: Vec<RoomMember>,
    /// The names of team A and B, empty without teams.
    pub team_names: [String; 2],
    /// The difficulty, for an event that has one.
    pub difficulty: Option<EDungeonDifficulty>,
}

/// An open room of an occurrence.
pub(super) struct Room {
    ticket: RunTicket,
    instance: InstanceHandle,
    /// Its result is written: it closes at this moment. `None` = it runs.
    closes: Option<Instant>,
    /// Who left the fight: each leave counts once, however often the button is pressed.
    left: BTreeSet<CharacterId>,
}

/// `EEventRoomWinnerType` of a result; `None` for a room without teams.
fn winner_type(result: &RoomResult) -> Option<i16> {
    result.scores?;
    let winner = match result.winner {
        Winner::Team(1) => EEventRoomWinnerType::TeamAWin,
        Winner::Team(2) => EEventRoomWinnerType::TeamBWin,
        Winner::Draw => EEventRoomWinnerType::Draw,
        Winner::Team(_) | Winner::Player(_) | Winner::Nobody => EEventRoomWinnerType::None,
    };
    Some(i16::from(u8::from(winner)))
}

/// The ones of `reported` World knows in the room, each once: inside, or on the way back.
pub(super) fn counted(reported: &[Participant], roll: &RoomRoll) -> Vec<Participant> {
    let mut counted: Vec<Participant> = Vec::with_capacity(reported.len());
    for who in reported {
        let is_inside = roll.inside.contains(&who.character);
        if !is_inside && !roll.late.contains(&who.character) {
            continue;
        }
        if counted.iter().any(|known| known.character == who.character) {
            continue;
        }
        counted.push(Participant { is_inside, ..*who });
    }
    counted
}

impl EventService {
    pub(super) async fn take_report(&mut self, report: EventReport) {
        match report {
            EventReport::MonumentFell {
                owner,
                owner_clan_name,
            } => {
                let now = self.wall();
                if self.world_events.monument_fell(owner, owner_clan_name, now) {
                    tracing::info!(nation = ?owner.nation, clan_id = owner.clan.map(|clan| clan.0), "the sevenfold monument fell");
                }
            }
            EventReport::WarEntry {
                character,
                instance,
                clan,
                is_punished,
            } => self.war_entry(character, instance, clan, is_punished).await,
            EventReport::WarLeft { clan } => self.world_events.war_left(clan),
            EventReport::SevenfoldEntry {
                character,
                instance,
                clan,
                nation,
                is_punished,
            } => {
                self.sevenfold_entry(character, instance, clan, nation, is_punished)
                    .await;
            }
            EventReport::SevenfoldTravel {
                character,
                instance,
                clan,
                nation,
                is_punished,
            } => {
                self.sevenfold_travel(character, instance, clan, nation, is_punished)
                    .await;
            }
            EventReport::SevenfoldLeft { character } => {
                self.world_events.sevenfold_left(character);
            }
            EventReport::FiveClanEntry {
                character,
                instance,
                clan,
                is_punished,
            } => {
                self.five_clan_entry(character, instance, clan, is_punished)
                    .await;
            }
            EventReport::FiveClanLeft { clan } => self.world_events.five_clan_left(clan),
            EventReport::FiveClanCrystal { base } => self.five_clan_crystal(base).await,
            EventReport::FiveClanDeath {
                character,
                instance,
            } => self.five_clan_death(character, instance).await,
            EventReport::FiveClanBoss { percent } => self.five_clan_boss(percent),
            EventReport::FiveClanBossDied { clan } => {
                let now = self.wall();
                if self.world_events.five_clan_boss_died(clan, now) {
                    tracing::info!(
                        clan_id = clan.map(|clan| clan.0),
                        "the titan's arena boss died"
                    );
                }
            }
            EventReport::CrystalDestroyed { clan } => {
                let now = self.wall();
                if self.world_events.crystal_destroyed(clan, now) {
                    tracing::info!(clan_id = clan.0, "the castle's crystal changed its holder");
                }
            }
            EventReport::Finished(result) => self.finish_room(*result).await,
            EventReport::Done {
                run: RunKey::Occurrence(run),
                instance,
            } => self.run_done(run, instance).await,
            EventReport::Memory {
                run: RunKey::Occurrence(run),
                memory,
            } => {
                if let Some(live) = self.live.values_mut().find(|live| live.run == run)
                    && live.memory != memory
                {
                    live.memory = memory;
                    live.is_memory_dirty = true;
                }
            }
            EventReport::Registration { by, request } => self.registration_asked(by, request).await,
            EventReport::Left {
                room,
                character,
                is_inside,
                counts,
            } => self.left_room(room, character, is_inside, counts).await,
            EventReport::LuckyJoin {
                by,
                has_free_ticket,
                choice,
            } => self.lucky_asked(by, has_free_ticket, choice).await,
            EventReport::LuckyDetails { by, is_refresh } => {
                self.lucky_details(by, is_refresh).await;
            }
            EventReport::LuckyPaid {
                run,
                hold,
                character,
                refused,
            } => self.lucky_paid(run, hold, character, refused).await,
            EventReport::Hunted { points, at } => self.hunted(&points, at),
            EventReport::Race(report) => self.race_report(report).await,
            // A room ends with its result and keeps nothing over a restart.
            EventReport::Done { .. } | EventReport::Memory { .. } => {}
        }
    }

    /// Opens the rooms of an occurrence. The answer names who is on the way into one (empty = not one stands) and who
    /// was registered at the registration's close.
    pub(super) async fn open_rooms(
        &mut self,
        ticket: RunTicket,
        event: EventId,
    ) -> (Vec<CharacterId>, Vec<CharacterId>) {
        let mut inside = Vec::new();
        let (matched_rooms, registered) = self.matched_rooms(ticket).await;
        for matched in matched_rooms {
            let players: Vec<CharacterId> = matched
                .members
                .iter()
                .map(|member| member.entrant.character)
                .collect();
            let Some((opened, instance)) = self.stand_room(ticket, event, &matched).await else {
                self.tell_matched(&players, false).await;
                continue;
            };
            let entered = self.let_in(opened, matched.members).await;
            if entered.is_empty() {
                tracing::warn!(
                    room_run = opened.run.0,
                    "nobody enters the room of an event"
                );
                let reason = EndReason::Cancelled;
                self.deps.rooms.close(opened.run, reason).await;
                continue;
            }
            inside.extend(entered);
            let room = Room {
                ticket,
                instance,
                closes: None,
                left: BTreeSet::new(),
            };
            self.rooms.insert(opened.run, room);
            if let Some(live) = self.live.get_mut(&ticket) {
                live.rooms.insert(opened.run);
            }
        }
        (inside, registered)
    }

    /// The occurrence a room belongs to.
    fn occurrence_of(&self, room: EventRoomRunId) -> Option<(EventRunId, EventId)> {
        let ticket = self.rooms.get(&room)?.ticket;
        self.live.get(&ticket).map(|live| (live.run, live.event))
    }

    /// Counts a leave of `character` out of a room; `None` = it counts already, or the room is none of an
    /// occurrence.
    pub(super) fn first_leave(
        &mut self,
        room: EventRoomRunId,
        character: CharacterId,
    ) -> Option<(EventRunId, EventId)> {
        self.rooms
            .get_mut(&room)?
            .left
            .insert(character)
            .then(|| self.occurrence_of(room))
            .flatten()
    }

    /// Opens a room for `matched` and gives it its event; `None` = nothing of it is left.
    async fn stand_room(
        &mut self,
        ticket: RunTicket,
        event_id: EventId,
        matched: &MatchedRoom,
    ) -> Option<(OpenedRoom, InstanceHandle)> {
        let live = self.live.get(&ticket)?;
        let (occurrence, schedule) = (live.run, live.schedule);
        let definition = self.deps.content.events.definition(event_id)?;
        let Some(zone) = definition.zone else {
            tracing::error!(event_id = event_id.0, "an event with rooms has no zone");
            return None;
        };
        let expected = u32::try_from(matched.members.len()).unwrap_or(u32::MAX);
        let settings = &self.deps.content.event_settings;
        let minutes = |minutes: Option<u32>| {
            std::time::Duration::from_secs(u64::from(minutes.unwrap_or(0)).saturating_mul(60))
        };
        let plan = RoomPlan {
            event: event_id,
            room_type: RoomPlan::room_type_of(&self.deps.content, zone),
            occurrence: Some(occurrence),
            zone,
            level_path: definition.level_path.clone(),
            difficulty: matched.difficulty.map(u8::from),
            opened_by: RoomOpener::Match,
            capacity: expected,
            roster: Vec::new(),
            away_limit: Some(settings.duration(Key::EventAwayMs)),
            // The planned end for the record; a pause makes it later.
            duration: definition.duration_minutes.map(|length| {
                settings
                    .duration(Key::EventRoomStartWaitMs)
                    .saturating_add(minutes(definition.preparation_minutes))
                    .saturating_add(minutes(Some(length)))
            }),
        };
        let opened = match self.deps.rooms.open(plan).await {
            Ok(opened) => opened,
            Err(error) => {
                tracing::warn!(event_id = event_id.0, %error, "room of an event not opened");
                return None;
            }
        };
        let facts = RoomFacts {
            occurrence: Some(occurrence),
            schedule,
            expected,
            difficulty: matched.difficulty,
            team_names: matched.team_names.clone(),
        };
        let Some(instance) = self.prepare_room(opened, facts).await else {
            tracing::warn!(room_run = opened.run.0, "room does not take its event");
            self.deps
                .rooms
                .close(opened.run, EndReason::Cancelled)
                .await;
            return None;
        };
        Some((opened, instance))
    }

    /// Lets the players in one by one: one that cannot be moved any more keeps nobody else out. The answer names
    /// who is on the way (empty = nobody).
    async fn let_in(&mut self, room: OpenedRoom, members: Vec<RoomMember>) -> Vec<CharacterId> {
        let mut entered = Vec::new();
        for member in self.still_ready(members).await {
            let who = member.entrant.character;
            self.tell_matched(&[who], true).await;
            match self.deps.rooms.enter(room, vec![member]).await {
                Ok(()) => entered.push(who),
                Err(error) => {
                    tracing::info!(room_run = room.run.0, character_id = who.0, %error, "a player does not enter its room");
                    self.tell_matched(&[who], false).await;
                }
            }
        }
        entered
    }

    /// Gives the empty room its scripts, the bonus list and its event.
    async fn prepare_room(
        &mut self,
        opened: OpenedRoom,
        facts: RoomFacts,
    ) -> Option<InstanceHandle> {
        let setup = RunSetup::room(&self.deps.content, opened.event, opened.run, facts)?;
        // The whole comparison, which gives the new instance the bonus list and the status map too.
        self.tell_instances().await;
        let places = self.deps.world.places().await.ok()?;
        let instance = places
            .into_iter()
            .find(|place| place.room == Some(opened.run))?
            .handle;
        let attach = Attach {
            setup: Arc::new(setup),
            reports: self.reporter.clone(),
        };
        let is_ready = self.send_scripts(&instance).await
            && send(&instance, event(EventInput::Attach(Box::new(attach)))).await;
        is_ready.then_some(instance)
    }

    /// A room has its result: writes and pays it (module documentation).
    async fn finish_room(&mut self, result: RoomResult) {
        let RunKey::Room(run) = result.run else {
            return;
        };
        if self
            .rooms
            .get(&run)
            .is_none_or(|room| room.closes.is_some())
        {
            tracing::debug!(room_run = run.0, "result of a room that is not open");
            return;
        }
        let Some(roll) = self.deps.rooms.settle(run).await else {
            // It closes already, or everybody left before the result: World's report ends it.
            tracing::info!(room_run = run.0, "room closed before its result");
            return;
        };
        let content = &self.deps.content;
        let gifts = payments(
            &content.events,
            &content.items,
            result.event,
            &counted(&result.participants, &roll),
            &mut *self.deps.rng,
        );
        let written = finish::RoomResult {
            winner: winner_type(&result),
            scores: result.scores.map(|[one, two]| {
                let score = |points: u32| i32::try_from(points).unwrap_or(i32::MAX);
                (score(one), score(two))
            }),
        };
        // The gift windows show the item lines of who is paid now (`GiftWidget`).
        let gift_lines = gifts_of(&gifts.now);
        // The winners of the pool are shown to the room (P9-556).
        let winners = gifts.drawn.clone();
        if self.deps.rooms.pay(run, &roll, written, gifts).await == RoomPayment::Unpaid {
            // Nothing was written: the room shows no result and closes now (P9-484).
            self.stop_room(run, EndReason::Unpaid).await;
            return;
        }
        let shown = self
            .deps
            .content
            .event_settings
            .duration(Key::EventResultMs);
        let closes = lock_until(self.deps.clock.now(), LATE_GRACE.max(shown));
        if let Some(room) = self.rooms.get_mut(&run) {
            room.closes = Some(closes);
        }
        let key = RunKey::Room(run);
        if !self.tell_room(run, EventInput::Paid { run: key }).await {
            tracing::warn!(room_run = run.0, "room not told that its result is paid");
        }
        if !gift_lines.is_empty()
            && !self
                .tell_room(
                    run,
                    EventInput::Gifts {
                        run: key,
                        gifts: gift_lines,
                    },
                )
                .await
        {
            tracing::debug!(room_run = run.0, "room not told its gifts");
        }
        if !winners.is_empty()
            && !self
                .tell_room(run, EventInput::PoolWinners { run: key, winners })
                .await
        {
            tracing::debug!(room_run = run.0, "room not told the winners of its pool");
        }
    }

    /// Closes the paid rooms whose time is over, and forgets the ones World closed by itself: everybody had
    /// left, or the instance failed.
    pub(super) async fn close_finished_rooms(&mut self) {
        if self.rooms.is_empty() {
            return;
        }
        let Ok(open) = self.deps.world.rooms().await else {
            return;
        };
        let now = self.deps.clock.now();
        let over: Vec<(EventRoomRunId, bool)> = self
            .rooms
            .iter()
            .filter_map(|(run, room)| {
                let is_gone = !open.iter().any(|view| view.run == *run);
                let is_due = room.closes.is_some_and(|closes| closes <= now);
                (is_gone || is_due).then_some((*run, is_gone))
            })
            .collect();
        for (run, is_gone) in over {
            if is_gone {
                // World closed it: nobody of it is paid any more (P9-483).
                self.deps.rooms.instance_ended(run);
            } else {
                self.deps.rooms.close(run, EndReason::Completed).await;
            }
            self.forget_room(run);
        }
    }

    fn forget_room(&mut self, run: EventRoomRunId) {
        let Some(room) = self.rooms.remove(&run) else {
            return;
        };
        if let Some(live) = self.live.get_mut(&room.ticket) {
            live.rooms.remove(&run);
        }
    }

    /// Stops the rooms of an occurrence without paying them. A room that is paid already keeps its time, so
    /// that nobody of its late players loses anything, unless the server itself stops.
    pub(super) async fn stop_rooms_of(&mut self, ticket: RunTicket, reason: EndReason) {
        let stopping: Vec<EventRoomRunId> = self
            .rooms
            .iter()
            .filter(|(_, room)| {
                room.ticket == ticket && (room.closes.is_none() || reason == EndReason::ServerStop)
            })
            .map(|(run, _)| *run)
            .collect();
        for run in stopping {
            self.stop_room(run, reason).await;
        }
    }

    /// Stops one room without paying it: the instance ends its event, the room closes, the service forgets it.
    async fn stop_room(&mut self, run: EventRoomRunId, reason: EndReason) {
        let key = RunKey::Room(run);
        self.tell_room(run, EventInput::Stop { run: key }).await;
        self.deps.rooms.close(run, reason).await;
        self.forget_room(run);
    }

    /// Tells an open room of an event; `false` = there is none, or it did not take it.
    pub(super) async fn tell_room(&mut self, run: EventRoomRunId, input: EventInput) -> bool {
        let Some(instance) = self.rooms.get(&run).map(|room| room.instance.clone()) else {
            return false;
        };
        send(&instance, event(input)).await
    }

    /// The new scripts for the rooms that still run.
    pub(super) async fn tell_rooms_scripts(&mut self) {
        let running: Vec<InstanceHandle> = self
            .rooms
            .values()
            .filter(|room| room.closes.is_none())
            .map(|room| room.instance.clone())
            .collect();
        for instance in running {
            self.send_scripts(&instance).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use ro_content::event::reward::ResultKey;

    use super::*;

    fn participant(character: i64, is_inside: bool) -> Participant {
        Participant {
            character: CharacterId(character),
            reached: ResultKey::Placement(1),
            place: None,
            team: None,
            is_inside,
            draws_from_pool: true,
        }
    }

    #[test]
    fn world_decides_who_is_there() {
        let reported = [
            participant(1, true),
            // The instance thinks it is away, World has it back.
            participant(2, false),
            // The connection broke after the report.
            participant(3, true),
            // It left on purpose.
            participant(4, true),
            participant(1, true),
        ];
        let roll = RoomRoll {
            inside: vec![CharacterId(1), CharacterId(2)],
            late: vec![CharacterId(3)],
        };
        assert_eq!(
            counted(&reported, &roll),
            [
                participant(1, true),
                participant(2, true),
                participant(3, false)
            ]
        );
    }
}
