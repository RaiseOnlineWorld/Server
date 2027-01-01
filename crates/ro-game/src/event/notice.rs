//! What the clients are told of an event (Phase 7 Task 6; RE 7-02, 7-03 in `docs/phase-7/re-events.md`): the
//! start, the score, the pause and the end of a room, and the notices before an event. The run writes its own
//! records (R-PROTO-6).
//!
//! **Languages.** The client writes the texts of the room's records itself, in its own language: they carry
//! numbers and names. Only a script's notice is a text of the server; it goes out in the language of the
//! player ([`super::script::EventText::in_language`]). No record of the client tells the server its language,
//! so today that is English for everybody, as the client's own server texts are.

use std::time::{Duration, Instant};

use ro_protocol::enums::{
    ECollectionRacePlusResultCode, EDungeonDifficulty, ETradeType, EevtRoomType,
    MmoESystemMessageType,
};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::{ClientEventsStatus, LeaderBoard};
use ro_protocol::tcp::{EventNotify, EventScoreUpdate};
use ro_protocol::text::Utf8String;
use ro_protocol::{FString, TcpMessage};
use ro_util::{EventId, ZoneId};

use super::free_for_all::character_swap::CharacterChoice;
use super::message::{Announcement, StatusLine};
use super::run::EventRun;
use super::script::Winner;
use super::vote::Tally;
use crate::progression::PawnTarget;
use crate::world::event::status::wire_event_id;

/// `TeamNotifierWithWidget.MsgType`, a free style name of the client's widget; none (`guessed`: which names
/// it knows is seen in the game).
const NO_STYLE: &str = "";

/// One record of an event on a player's UDP session.
#[derive(Debug, Clone, PartialEq)]
pub enum EventCall {
    /// `ClientEventStartNotify(…)` on the PlayerState: the room as it stands.
    Start(Box<ps::ClientEventStartNotifyParams>),
    /// `OnClientScoreUpdate(…)` on the PlayerState.
    Score(ps::OnClientScoreUpdateParams),
    /// `ClinetEventPause(…)` on the PlayerState.
    Pause(ps::ClinetEventPauseParams),
    /// `ClinetEventResumeWaitStatus(…)` on the PlayerState.
    ResumesIn(ps::ClinetEventResumeWaitStatusParams),
    /// `ClientGameEnded(EndGameFocus, bIsWinner)` on the controller. The focus is the player's own pawn: the
    /// engine turns the camera to it, and to nothing without one.
    Ended {
        /// Whether the player is on the winning side.
        is_winner: bool,
    },
    /// `TeamNotifierWithWidget(…)` on the PlayerState: a text to a team.
    TeamText(ps::TeamNotifierWithWidgetParams),
    /// `EventJoinButtonCallback(isSuccess)` on the PlayerState: whether a registration was taken.
    Joined(ps::EventJoinButtonCallbackParams),
    /// `PvpWaitingUI(EventType, iResultCode)` on the pawn: a waiting window.
    Waiting(pawn::PvpWaitingUiParams),
    /// `Client_ReceiveSystemMessage(…)` on the `SocialSystemComponent`: a text to everybody.
    Text(social::ClientReceiveSystemMessageParams),
    /// `Client_GetPlayerRanking(…)` on the controller: a ranking (Phase 7 Task 25).
    Ranking(Box<pc::ClientGetPlayerRankingParams>),
    /// `Client_LuckyDrawResult(resultType)` on the `SocialSystemComponent` (Phase 7 Task 30a).
    Lucky(social::ClientLuckyDrawResultParams),
    /// `Client_LuckyDrawInterplayResult(InterplayResult)` on the `SocialSystemComponent`: the acknowledgement of a
    /// participation (matrix-86 row 66, RE 110952233).
    LuckyInterplay(social::ClientLuckyDrawInterplayResultParams),
    /// `Client_LuckyDrawRollingResult(rollingResult)` on the `SocialSystemComponent`: the round was drawn (K403 (1),
    /// matrix-86 #67; the client stores the struct and reads none of it).
    LuckyRolled(Box<social::ClientLuckyDrawRollingResultParams>),
    /// `Client_UpdateClientTicketCount(NewTicketCount)` on the `SocialSystemComponent`.
    Tickets(social::ClientUpdateClientTicketCountParams),
    /// `Client_SetLuckyDrawDetails(ldSettings, IsRefresh)` on the `SocialSystemComponent`: the running round
    /// (K363).
    LuckyDetails(Box<social::ClientSetLuckyDrawDetailsParams>),
    /// `Client_GetSpinboardGroups(GroupDetails)` on the `SocialSystemComponent`: the wheels of the spin board.
    SpinGroups(Box<social::ClientGetSpinboardGroupsParams>),
    /// `Client_StartSurrenderVote(…)` on the controller: a vote to give up began, or its voices changed (Task 16).
    SurrenderVote(pc::ClientStartSurrenderVoteParams),
    /// `Client_ChangeStateSurrenderVoteEnable(…)` on the controller: the player's own choice.
    SurrenderChoice(pc::ClientChangeStateSurrenderVoteEnableParams),
    /// `Client_SurrenderVoteComplete(…)` on the controller.
    SurrenderEnded(pc::ClientSurrenderVoteCompleteParams),
    /// `Team_AFK_Vote(…)` on the PlayerState: does this player do nothing?
    InactiveVote(ps::TeamAfkVoteParams),
    /// `ClinetGetPlayerRank(…)` on the `SocialSystemComponent`: the ranking of the zone.
    Rank(Box<social::ClinetGetPlayerRankParams>),
    /// `GiftWidget(…)` on the PlayerState: the gift window of a room's result.
    Gifts(Box<ps::GiftWidgetParams>),
    /// `Client_GiveResultEventCompeteMatchReward(rewardList)` on the pawn: the winners of a room's pool
    /// ([`super::gifts::pool_winners`], P9-556).
    PoolWinners(Box<pawn::ClientGiveResultEventCompeteMatchRewardParams>),
    /// `SendClinetCollectionRacePlusAcceptResult(…)` on the pawn: the answer to an acceptance of the Collection
    /// Race Plus ([`super::collection_race::plus`]).
    RaceAccepted(pawn::SendClinetCollectionRacePlusAcceptResultParams),
    /// `SendClinetCollectionRacePlusCompleteResult(…)` on the pawn: the answer to a completion.
    RaceCompleted(pawn::SendClinetCollectionRacePlusCompleteResultParams),
    /// `SendClinetUpdateCollectionRacePlusAll(…)` on the pawn: the race and the player's state in it.
    RaceStatus(Box<pawn::SendClinetUpdateCollectionRacePlusAllParams>),
    /// `SendClinetUpdateCollectionRacePlusTask(…)` on the pawn: a kill counter changed.
    RaceTask(pawn::SendClinetUpdateCollectionRacePlusTaskParams),
    /// `SendClinetUpdateCollectionRacePlusGather(…)` on the pawn: a gather counter changed.
    RaceGather(pawn::SendClinetUpdateCollectionRacePlusGatherParams),
    /// `SendClinetUpdateCollectionRacePlusFish(…)` on the pawn: the fish counter changed.
    RaceFish(pawn::SendClinetUpdateCollectionRacePlusFishParams),
    /// `SendClinetCollectionRacePlusPartyCountChange(…)` on the pawn: the player's party size changed.
    RaceParty(pawn::SendClinetCollectionRacePlusPartyCountChangeParams),
    /// `sendPlayerDeathMatchInitPacket(JobID, gender)` on a pawn, a multicast: the prepared character the player of
    /// `on` plays now ([`super::free_for_all::character_swap`]).
    PreparedCharacter {
        /// The pawn: the player's own, or that of another player its connection sees.
        on: PawnTarget,
        /// The record.
        call: pawn::SendPlayerDeathMatchInitPacketParams,
    },
    /// `Update_DM_LeaderBoard(…)` on the PlayerState: the board of a death match.
    Board(Box<ps::UpdateDmLeaderBoardParams>),
    /// `removeAllPartyTournement()` on the PlayerState: the client wipes its party-tournament registrations
    /// (its `isRegisteredToPvP`) when a round begins and when it ends (RE p9-051: the event-room graphs call it
    /// at `ClientEventStartNotify` and at the finish; that the server sends it with both is `guessed`).
    RegistrationsCleared(ps::RemoveAllPartyTournementParams),
    /// `ClientEventStartNotifyMount(EventDurationSec)` on the PlayerState: the start notice of a mount race, with
    /// its seconds left (the race grants no mount, RE g1-mr).
    MountStart(ps::ClientEventStartNotifyMountParams),
    /// `ClientUpdateRaceRank(PlayersRankTablosu)` on the PlayerState: the riders of a mount race, first place
    /// first (K390 (3)).
    RaceRank(ps::ClientUpdateRaceRankParams),
    /// `Client_SevenFoldStatusUpdate(…)` on the controller: the status of Sevenfold (K390 (3)).
    Sevenfold(Box<pc::ClientSevenFoldStatusUpdateParams>),
    /// `Client_CastleDefenseWarStatusUpdate(…)` on the controller: the status of the castle war (K390 (3)).
    CastleWar(Box<pc::ClientCastleDefenseWarStatusUpdateParams>),
    /// `SetFiveClanCrystalClass(CrystalClass)` on the pawn: the class of the Five Clan crystal the player's team fights
    /// for (RE FC-CLASS e4c3a5d56, K394).
    FiveClanCrystal(pawn::SetFiveClanCrystalClassParams),
}

impl EventCall {
    /// The RPC's name, for logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Start(_) => ps::ClientEventStartNotifyParams::NAME,
            Self::Score(_) => ps::OnClientScoreUpdateParams::NAME,
            Self::Pause(_) => ps::ClinetEventPauseParams::NAME,
            Self::ResumesIn(_) => ps::ClinetEventResumeWaitStatusParams::NAME,
            Self::Ended { .. } => "ClientGameEnded",
            Self::TeamText(_) => ps::TeamNotifierWithWidgetParams::NAME,
            Self::Joined(_) => ps::EventJoinButtonCallbackParams::NAME,
            Self::Waiting(_) => pawn::PvpWaitingUiParams::NAME,
            Self::Text(_) => social::ClientReceiveSystemMessageParams::NAME,
            Self::Ranking(_) => pc::ClientGetPlayerRankingParams::NAME,
            Self::Rank(_) => social::ClinetGetPlayerRankParams::NAME,
            Self::Gifts(_) => ps::GiftWidgetParams::NAME,
            Self::PoolWinners(_) => pawn::ClientGiveResultEventCompeteMatchRewardParams::NAME,
            Self::Lucky(_) => social::ClientLuckyDrawResultParams::NAME,
            Self::LuckyInterplay(_) => social::ClientLuckyDrawInterplayResultParams::NAME,
            Self::LuckyRolled(_) => social::ClientLuckyDrawRollingResultParams::NAME,
            Self::Tickets(_) => social::ClientUpdateClientTicketCountParams::NAME,
            Self::LuckyDetails(_) => social::ClientSetLuckyDrawDetailsParams::NAME,
            Self::SpinGroups(_) => social::ClientGetSpinboardGroupsParams::NAME,
            Self::SurrenderVote(_) => pc::ClientStartSurrenderVoteParams::NAME,
            Self::SurrenderChoice(_) => pc::ClientChangeStateSurrenderVoteEnableParams::NAME,
            Self::SurrenderEnded(_) => pc::ClientSurrenderVoteCompleteParams::NAME,
            Self::InactiveVote(_) => ps::TeamAfkVoteParams::NAME,
            Self::RaceAccepted(_) => pawn::SendClinetCollectionRacePlusAcceptResultParams::NAME,
            Self::RaceCompleted(_) => pawn::SendClinetCollectionRacePlusCompleteResultParams::NAME,
            Self::RaceStatus(_) => pawn::SendClinetUpdateCollectionRacePlusAllParams::NAME,
            Self::RaceTask(_) => pawn::SendClinetUpdateCollectionRacePlusTaskParams::NAME,
            Self::RaceGather(_) => pawn::SendClinetUpdateCollectionRacePlusGatherParams::NAME,
            Self::RaceFish(_) => pawn::SendClinetUpdateCollectionRacePlusFishParams::NAME,
            Self::RaceParty(_) => pawn::SendClinetCollectionRacePlusPartyCountChangeParams::NAME,
            Self::PreparedCharacter { .. } => pawn::SendPlayerDeathMatchInitPacketParams::NAME,
            Self::Board(_) => ps::UpdateDmLeaderBoardParams::NAME,
            Self::RegistrationsCleared(_) => ps::RemoveAllPartyTournementParams::NAME,
            Self::MountStart(_) => ps::ClientEventStartNotifyMountParams::NAME,
            Self::RaceRank(_) => ps::ClientUpdateRaceRankParams::NAME,
            Self::Sevenfold(_) => pc::ClientSevenFoldStatusUpdateParams::NAME,
            Self::CastleWar(_) => pc::ClientCastleDefenseWarStatusUpdateParams::NAME,
            Self::FiveClanCrystal(_) => pawn::SetFiveClanCrystalClassParams::NAME,
        }
    }

    /// `SetFiveClanCrystalClass` naming `class`, the reference of a crystal's class (`TSubclassOf<MMO_Native_Player>`,
    /// sent as an object reference; RE FC-CLASS).
    pub fn five_clan_crystal(class: ro_protocol::ue::ObjectRef) -> Self {
        Self::FiveClanCrystal(pawn::SetFiveClanCrystalClassParams {
            crystal_class: Some(class),
        })
    }

    /// The answer to an acceptance of the Collection Race Plus.
    pub fn race_accepted(scenario: i32, code: ECollectionRacePlusResultCode) -> Self {
        Self::RaceAccepted(pawn::SendClinetCollectionRacePlusAcceptResultParams {
            scenario_id: Some(scenario),
            result_code: Some(code),
        })
    }

    /// The answer to a completion of the Collection Race Plus that paid nothing.
    pub fn race_completed(scenario: i32, code: ECollectionRacePlusResultCode) -> Self {
        Self::RaceCompleted(pawn::SendClinetCollectionRacePlusCompleteResultParams {
            scenario_id: Some(scenario),
            result_code: Some(code),
            rewards: Some(Vec::new()),
        })
    }

    /// The prepared character `choice` the player of `on` plays now.
    pub fn prepared_character(on: PawnTarget, choice: CharacterChoice) -> Self {
        Self::PreparedCharacter {
            on,
            call: pawn::SendPlayerDeathMatchInitPacketParams {
                job_id: Some(choice.job),
                gender: Some(choice.sex.to_wire()),
            },
        }
    }

    /// The board of a death match; `is_over` = the match ended and this is its last board.
    pub fn board(is_over: bool, lines: Vec<LeaderBoard>) -> Self {
        Self::Board(Box::new(ps::UpdateDmLeaderBoardParams {
            is_event_finished: is_over,
            leader_board: Some(lines),
        }))
    }

    /// A pause began (`true`) or is over, with the name of the player that pressed the button.
    pub fn pause(is_paused: bool, by: &str) -> Self {
        Self::Pause(ps::ClinetEventPauseParams {
            new_pause_event: is_paused,
            player_name: Some(FString::new(by)),
        })
    }

    /// The seconds until a paused fight goes on.
    pub fn resumes_in(seconds: u32) -> Self {
        Self::ResumesIn(ps::ClinetEventResumeWaitStatusParams {
            new_second: Some(wire(u64::from(seconds))),
        })
    }

    /// The riders of a mount race, first place first. Each is named by its character id: the client matches it with
    /// its own local `PlayerId`, which it sets from the character data (RE ca60ee7d1: Rise never replicates it).
    pub fn race_rank(riders: &[ro_util::CharacterId]) -> Self {
        Self::RaceRank(ps::ClientUpdateRaceRankParams {
            players_rank_tablosu: Some(
                riders
                    .iter()
                    .filter_map(|rider| i32::try_from(rider.0).ok())
                    .collect(),
            ),
        })
    }

    /// The registrations of the party tournament are over: the round begins or ends.
    pub fn registrations_cleared() -> Self {
        Self::RegistrationsCleared(ps::RemoveAllPartyTournementParams {})
    }

    /// The answer to a registration.
    pub fn joined(is_success: bool) -> Self {
        Self::Joined(ps::EventJoinButtonCallbackParams { is_success })
    }

    /// The window "Preparing" before the way into a room ([`super::registration`]).
    pub fn preparing() -> Self {
        Self::Waiting(pawn::PvpWaitingUiParams {
            event_type: Some(ETradeType::Dungeon),
            i_result_code: Some(0),
        })
    }

    /// The voices of a vote to give up. `begins` opens the window; without it the client only counts anew. The bar
    /// of the window is drawn for 30 seconds.
    pub fn surrender_vote(begins: bool, tally: Tally, seconds_left: u64) -> Self {
        Self::SurrenderVote(pc::ClientStartSurrenderVoteParams {
            b_is_start: begins,
            yes_choice_count: Some(count(tally.yes)),
            no_choice_count: Some(count(tally.no)),
            complete_choice_count: Some(count(tally.needed)),
            duration_time: Some(wire(seconds_left)),
        })
    }

    /// The player's own choice; `None` = it has not chosen, and may (that the switch says this is `guessed`: the
    /// window reads only the choice).
    pub fn surrender_choice(choice: Option<bool>) -> Self {
        const NO_CHOICE: i32 = -1;
        Self::SurrenderChoice(pc::ClientChangeStateSurrenderVoteEnableParams {
            b_state: choice.is_none(),
            selected_choice: Some(choice.map_or(NO_CHOICE, i32::from)),
        })
    }

    /// The end of a vote to give up.
    pub fn surrender_ended(is_surrendered: bool, team: u8, tally: Tally) -> Self {
        Self::SurrenderEnded(pc::ClientSurrenderVoteCompleteParams {
            b_is_surrendered: is_surrendered,
            surrendered_team_id: Some(i32::from(team)),
            yes_choice_count: Some(count(tally.yes)),
            no_choice_count: Some(count(tally.no)),
        })
    }

    /// The question whether `name` does nothing; `number` comes back with the voices.
    pub fn inactive_vote(number: i32, needed: usize, name: &str) -> Self {
        Self::InactiveVote(ps::TeamAfkVoteParams {
            target_player_id: Some(number),
            required_voters: Some(count(needed)),
            target_player_name: Some(FString::new(name)),
        })
    }

    /// A text of the event, to everybody or to one team.
    pub fn text(team: Option<u8>, text: &str) -> Self {
        match team {
            Some(team) => Self::TeamText(ps::TeamNotifierWithWidgetParams {
                team_number: Some(i32::from(team)),
                message: Some(FString::new(text)),
                msg_type: Some(FString::new(NO_STYLE)),
            }),
            None => Self::Text(social::ClientReceiveSystemMessageParams {
                system_message_type: Some(MmoESystemMessageType::Alert),
                message: Some(FString::new(text)),
            }),
        }
    }
}

fn count(voices: usize) -> i32 {
    i32::try_from(voices).unwrap_or(i32::MAX)
}

/// A count as the wire holds it; one beyond it is the largest.
fn wire(number: u64) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

impl EventRun {
    /// `ClientEventStartNotify`: the room as it stands at `now`, for a player of `team`. `monsters` is the
    /// number of monsters it holds.
    pub fn start_notify(&self, team: Option<u8>, monsters: u32, now: Instant) -> EventCall {
        let setup = self.setup();
        let [one, two] = self.scores();
        let [name_one, name_two] = &setup.team_names;
        EventCall::Start(Box::new(ps::ClientEventStartNotifyParams {
            event_duration_sec: Some(wire(self.seconds_left(now).unwrap_or(0))),
            team_a_score: Some(wire(u64::from(one))),
            team_b_score: Some(wire(u64::from(two))),
            max_score: Some(wire(u64::from(setup.winning_score.unwrap_or(0)))),
            room_type: Some(setup.zone_room_type),
            team_a_name: Some(FString::new(name_one)),
            team_b_name: Some(FString::new(name_two)),
            total_monsters: Some(wire(u64::from(monsters))),
            my_team_id: Some(team.unwrap_or(0)),
            difficulty: Some(setup.difficulty.unwrap_or(EDungeonDifficulty::Normal)),
        }))
    }

    /// `ClientEventStartNotifyMount`: the start notice of a mount race, with the race's seconds left (RE g1-mr: the
    /// race grants no mount); `None` for every other room ([`EevtRoomType::MountRace`]).
    pub fn mount_start_notify(&self, now: Instant) -> Option<EventCall> {
        let is_race = self.setup().room_type == Some(EevtRoomType::MountRace);
        is_race.then(|| {
            EventCall::MountStart(ps::ClientEventStartNotifyMountParams {
                event_duration_sec: Some(wire(self.seconds_left(now).unwrap_or(0))),
            })
        })
    }

    /// `OnClientScoreUpdate`: the scores as they are.
    pub fn score_call(&self) -> EventCall {
        let [one, two] = self.scores();
        EventCall::Score(ps::OnClientScoreUpdateParams {
            team_a_score: Some(wire(u64::from(one))),
            team_b_score: Some(wire(u64::from(two))),
            max_score: Some(wire(u64::from(self.setup().winning_score.unwrap_or(0)))),
        })
    }

    /// s2c 0x37 `event_score_update`, the same scores on the other transport; `None` for an event whose
    /// number cannot go out.
    pub fn score_record(&self) -> Option<TcpMessage> {
        let [one, two] = self.scores();
        Some(TcpMessage::EventScoreUpdate(EventScoreUpdate {
            event_id: wire_event_id(self.setup().event)?,
            team_a_score: wire(u64::from(one)),
            team_b_score: wire(u64::from(two)),
        }))
    }

    /// `ClientGameEnded` for a member of `team`.
    pub fn ended_call(&self, character: ro_util::CharacterId, team: Option<u8>) -> EventCall {
        EventCall::Ended {
            is_winner: match self.winner() {
                Some(Winner::Team(won)) => team == Some(won),
                Some(Winner::Player(won)) => won == character,
                Some(Winner::Draw | Winner::Nobody) | None => false,
            },
        }
    }
}

impl Announcement {
    /// s2c 0x37 `event_notify`; `None` for an event whose number cannot go out. The second field carries the
    /// seconds: the client puts it as it is into the `EventEndSeconds` of the join window it opens and counts that
    /// down (`MMOPlayerState_C.CreateEventWidget` -> `EventJoin_C.EventRegisterInGame`, live read of 2026-12-31).
    pub fn record(&self) -> Option<TcpMessage> {
        Some(TcpMessage::EventNotify(EventNotify {
            event_id: wire_event_id(self.event)?,
            finish_minutes: wire(u64::from(self.seconds)),
            event_name: Utf8String::from(self.name.as_str()),
        }))
    }

    /// The system line of a notice ([`super::message::NoticeKind::Line`]): the event and the whole minutes until its start, at least
    /// one. The words are ours (`guessed`): no recording shows the official line.
    pub fn line(&self) -> String {
        let minutes = self.seconds.div_ceil(SECONDS_PER_MINUTE).max(1);
        let unit = if minutes == 1 { "minute" } else { "minutes" };
        format!("{} starts in {minutes} {unit}.", self.name)
    }

    /// The same notice `elapsed` after it came: its seconds counted down; `None` once the start is reached.
    pub fn later(&self, elapsed: Duration) -> Option<Self> {
        let passed = u32::try_from(elapsed.as_secs()).unwrap_or(u32::MAX);
        let seconds = self.seconds.saturating_sub(passed);
        (seconds > 0).then(|| Self {
            seconds,
            ..self.clone()
        })
    }
}

/// The time of an `event_notify` that closes the event's join window: `CreateEventWidget` takes `-1` as
/// `GetEventWidgetById(EventId).RemoveFromParent()` (live read 2026-12-31, `docs/phase-11/re-event-notify-unit.md`).
const CLOSE_WINDOW: i32 = -1;

/// The whole seconds of a minute, for the line of a notice.
const SECONDS_PER_MINUTE: u32 = 60;

/// s2c 0x37 `event_notify` that closes the join window of `event` (`name` goes with it; the client does not read it
/// then); `None` for an event whose number cannot go out.
pub fn close_window(event: EventId, name: &str) -> Option<TcpMessage> {
    Some(TcpMessage::EventNotify(EventNotify {
        event_id: wire_event_id(event)?,
        finish_minutes: CLOSE_WINDOW,
        event_name: Utf8String::from(name),
    }))
}

/// `ClientRecvEventStatusMap`: the events of `lines` that run in `zone` or everywhere, with their seconds
/// left at `now`; 0 for one without a fixed length (`guessed`: no source shows such an entry).
pub fn status_map(
    lines: &[StatusLine],
    zone: ZoneId,
    now: Instant,
) -> ps::ClientRecvEventStatusMapParams {
    let entry = |line: &StatusLine| {
        let seconds = line.ends.map_or(0.0, |ends| {
            ends.saturating_duration_since(now).as_secs_f32()
        });
        Some(ClientEventsStatus {
            event_id: wire_event_id(line.event)?,
            event_name: FString::new(&line.name),
            event_end_seconds: seconds,
        })
    };
    ps::ClientRecvEventStatusMapParams {
        client_events_status: Some(
            lines
                .iter()
                .filter(|line| line.is_listed)
                .filter(|line| line.zone.is_none_or(|of| of == zone))
                .filter(|line| line.ends.is_none_or(|ends| ends > now))
                .filter_map(entry)
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::message::NoticeKind;
    use super::*;

    fn line(event: i32, zone: Option<i32>, ends: Option<Instant>) -> StatusLine {
        StatusLine {
            event: EventId(event),
            name: format!("event {event}"),
            zone: zone.map(ZoneId),
            ends,
            module: ro_content::event::definition::EventModuleKind::TeamWar,
            run: ro_db::EventRunId(1),
            is_listed: true,
        }
    }

    #[test]
    fn status_map_lists_running_events_only() {
        let now = Instant::now();
        let later = now + Duration::from_secs(90);
        let lines = [
            line(-1, Some(6000), None),
            line(-6, None, Some(later)),
            line(-7, Some(7000), Some(later)),
            line(-8, None, Some(now)),
        ];
        let listed: Vec<(i32, f32)> = status_map(&lines, ZoneId(6000), now)
            .client_events_status
            .unwrap()
            .iter()
            .map(|status| (status.event_id, status.event_end_seconds))
            .collect();
        assert_eq!(listed, [(1, 0.0), (6, 90.0)]);
    }

    #[test]
    fn event_notify_golden_shape() {
        let notice = Announcement {
            event: EventId(-6),
            name: "Blood Valley".to_owned(),
            seconds: 600,
            kind: NoticeKind::JoinWindow,
            to: None,
        };
        let mut bytes = Vec::new();
        notice.record().unwrap().encode(&mut bytes).unwrap();
        // opcode, sub-opcode, event number, the seconds (600 = 0x258) the client counts down, the name with its length
        let mut expected = vec![0x37, 0x01, 6, 0, 0, 0, 0x58, 0x02, 0, 0, 12, 0];
        expected.extend_from_slice(b"Blood Valley");
        assert_eq!(bytes, expected);
    }

    /// User 2026-12-31: the Deathmatch notice closed after a second, as the client counted the 1 of "1 minute" as
    /// seconds. A notice told later counts its seconds down, and none is left at the start.
    #[test]
    fn a_notice_told_later_counts_its_seconds_down() {
        let notice = Announcement {
            event: EventId(-10),
            name: "Deathmatch".to_owned(),
            seconds: 240,
            kind: NoticeKind::JoinWindow,
            to: None,
        };
        assert_eq!(
            notice.later(Duration::ZERO),
            Some(notice.clone()),
            "vacuum guard"
        );
        let later = notice.later(Duration::from_millis(30_900)).unwrap();
        assert_eq!(later.seconds, 210);
        assert_eq!(
            (later.event, later.name.as_str()),
            (EventId(-10), "Deathmatch")
        );
        assert_eq!(notice.later(Duration::from_secs(240)), None);
        assert_eq!(notice.later(Duration::from_secs(u64::MAX)), None);
    }

    /// K419: the notices before the registration opens are a system line with the whole minutes left.
    #[test]
    fn a_notice_line_names_the_event_and_its_minutes() {
        let notice = |seconds| Announcement {
            event: EventId(-10),
            name: "Deathmatch".to_owned(),
            seconds,
            kind: NoticeKind::Line,
            to: None,
        };
        assert_eq!(notice(600).line(), "Deathmatch starts in 10 minutes.");
        assert_eq!(notice(299).line(), "Deathmatch starts in 5 minutes.");
        assert_eq!(notice(60).line(), "Deathmatch starts in 1 minute.");
        assert_eq!(notice(0).line(), "Deathmatch starts in 1 minute.");
    }

    /// K419: an `event_notify` with -1 closes the event's join window.
    #[test]
    fn the_close_of_a_join_window_golden_shape() {
        let mut bytes = Vec::new();
        close_window(EventId(-10), "Deathmatch")
            .unwrap()
            .encode(&mut bytes)
            .unwrap();
        // opcode, sub-opcode, event number, -1, the name with its length
        let mut expected = vec![0x37, 0x01, 10, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 10, 0];
        expected.extend_from_slice(b"Deathmatch");
        assert_eq!(bytes, expected);
        assert_eq!(close_window(EventId(i32::MIN), "Deathmatch"), None);
    }
}
