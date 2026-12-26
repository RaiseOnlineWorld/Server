//! What the clients are told of an event (Phase 7 Task 6; RE 7-02, 7-03 in `docs/phase-7/re-events.md`): the
//! start, the score, the pause and the end of a room, and the notices before an event. The run writes its own
//! records (R-PROTO-6).
//!
//! **Languages.** The client writes the texts of the room's records itself, in its own language: they carry
//! numbers and names. Only a script's notice is a text of the server; it goes out in the language of the
//! player ([`super::script::EventText::in_language`]). No record of the client tells the server its language,
//! so today that is English for everybody, as the client's own server texts are.

use std::time::Instant;

use ro_net_tcp::Framing;
use ro_protocol::enums::{EDungeonDifficulty, ETradeType, MmoESystemMessageType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::ClientEventsStatus;
use ro_protocol::tcp::{EventNotify, EventScoreUpdate};
use ro_protocol::text::Utf8String;
use ro_protocol::{FString, TcpMessage, constants};
use ro_util::ZoneId;

use super::message::{Announcement, StatusLine};
use super::run::EventRun;
use super::script::Winner;
use super::vote::Tally;
use crate::world::event::status::wire_event_id;

/// `TeamNotifierWithWidget.MsgType`, a free style name of the client's widget; none (`guessed`: which names
/// it knows is seen in the game).
const NO_STYLE: &str = "";

const FRAMING_NOTIFY: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_EVENT_NOTIFY);
const FRAMING_SQUAD: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_SQUAD_GAME_SIGNAL);
const FRAMING_SCORE: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_EVENT_SCORE_UPDATE);

/// The catalog frame kind (K94 P3) of a TCP record of an event; `None` for any other message.
pub(crate) fn framing(msg: &TcpMessage) -> Option<Framing> {
    match msg {
        TcpMessage::EventNotify(_) => Some(FRAMING_NOTIFY),
        TcpMessage::EventScoreUpdate(_) => Some(FRAMING_SCORE),
        TcpMessage::SquadGameSignal(_) => Some(FRAMING_SQUAD),
        _ => None,
    }
}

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
    /// `Client_UpdateClientTicketCount(NewTicketCount)` on the `SocialSystemComponent`.
    Tickets(social::ClientUpdateClientTicketCountParams),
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
            Self::Lucky(_) => social::ClientLuckyDrawResultParams::NAME,
            Self::Tickets(_) => social::ClientUpdateClientTicketCountParams::NAME,
            Self::SurrenderVote(_) => pc::ClientStartSurrenderVoteParams::NAME,
            Self::SurrenderChoice(_) => pc::ClientChangeStateSurrenderVoteEnableParams::NAME,
            Self::SurrenderEnded(_) => pc::ClientSurrenderVoteCompleteParams::NAME,
            Self::InactiveVote(_) => ps::TeamAfkVoteParams::NAME,
        }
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
    /// s2c 0x37 `event_notify`; `None` for an event whose number cannot go out.
    pub fn record(&self) -> Option<TcpMessage> {
        Some(TcpMessage::EventNotify(EventNotify {
            event_id: wire_event_id(self.event)?,
            finish_minutes: wire(u64::from(self.minutes)),
            event_name: Utf8String::from(self.name.as_str()),
        }))
    }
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

    use ro_util::EventId;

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
            minutes: 10,
        };
        let mut bytes = Vec::new();
        notice.record().unwrap().encode(&mut bytes).unwrap();
        // opcode, sub-opcode, event number, minutes, the name with its length
        let mut expected = vec![0x37, 0x01, 6, 0, 0, 0, 10, 0, 0, 0, 12, 0];
        expected.extend_from_slice(b"Blood Valley");
        assert_eq!(bytes, expected);
    }
}
