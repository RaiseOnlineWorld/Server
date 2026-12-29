//! The event requests and records of a player's UDP session (Phase 7 Task 6, [`crate::event`]): the
//! requests of the client carry nothing, and the records go out on the PlayerState, the controller and its
//! `SocialSystemComponent`.

use super::{Received, SessionError, Stage, UdpSession, ZoneNet, params, pc, ps, violation};
use crate::event::collection_race::plus::CollectionRaceRpc;
use crate::event::free_for_all::character_swap::{CharacterChoice, Sex};
use crate::event::notice::EventCall;
use crate::event::registration::RegistrationRpc;
use crate::instance::{EventRpc, InboundRpc, VoteRpc};
use crate::violation::{Severity, ViolationKind};
use crate::zone_ranking::RankingRpc;
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::enums::EZoneRankWindowType;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tables::ClassInfo;
use ro_protocol::ue::ObjectRef;
use ro_protocol::wire_dump::{Flow, Outcome, RpcObject};

/// The event request `name` of `class`; `Ok(None)` for another RPC.
pub(super) fn decode_event_rpc(
    class: &str,
    name: &str,
    payload: &Bits,
) -> Result<Option<EventRpc>, DecodeError> {
    Ok(Some(match (class, name) {
        (pc::ClinetGameEventEnterParams::CLASS, pc::ClinetGameEventEnterParams::NAME) => {
            params::<pc::ClinetGameEventEnterParams>(payload)?;
            EventRpc::State
        }
        (ps::PlayerPauseScoreParams::CLASS, ps::PlayerPauseScoreParams::NAME) => {
            params::<ps::PlayerPauseScoreParams>(payload)?;
            EventRpc::Pause
        }
        (
            ps::ServerForceResetAndRefundPvpParams::CLASS,
            ps::ServerForceResetAndRefundPvpParams::NAME,
        ) => {
            params::<ps::ServerForceResetAndRefundPvpParams>(payload)?;
            EventRpc::Registration(RegistrationRpc::Unregister)
        }
        (pawn::ServerPvpEscapeParams::CLASS, pawn::ServerPvpEscapeParams::NAME) => {
            params::<pawn::ServerPvpEscapeParams>(payload)?;
            EventRpc::Registration(RegistrationRpc::Escape)
        }
        (pc::ServerGetPlayerRankingParams::CLASS, pc::ServerGetPlayerRankingParams::NAME) => {
            let asked = params::<pc::ServerGetPlayerRankingParams>(payload)?;
            EventRpc::Ranking(RankingRpc::Window {
                window: asked.rank_type.unwrap_or(EZoneRankWindowType::None),
                is_bowl: asked.b_is_bowl_ranking,
            })
        }
        (social::ServerGetPlayerRankParams::CLASS, social::ServerGetPlayerRankParams::NAME) => {
            params::<social::ServerGetPlayerRankParams>(payload)?;
            EventRpc::Ranking(RankingRpc::Rank)
        }
        (social::ServerRankResetParams::CLASS, social::ServerRankResetParams::NAME) => {
            params::<social::ServerRankResetParams>(payload)?;
            EventRpc::Ranking(RankingRpc::Reset)
        }
        (
            social::ServerRegisterLuckyDrawEventParams::CLASS,
            social::ServerRegisterLuckyDrawEventParams::NAME,
        ) => {
            // The item, slot and amount the client offers are not used: the price is the server's.
            params::<social::ServerRegisterLuckyDrawEventParams>(payload)?;
            EventRpc::LuckyTicket
        }
        (social::GetLuckyDrawDetailsParams::CLASS, social::GetLuckyDrawDetailsParams::NAME) => {
            let asked = params::<social::GetLuckyDrawDetailsParams>(payload)?;
            EventRpc::LuckyDetails {
                is_refresh: asked.is_refresh,
            }
        }
        (
            social::ServerGetSpinboardGroupsParams::CLASS,
            social::ServerGetSpinboardGroupsParams::NAME,
        ) => {
            params::<social::ServerGetSpinboardGroupsParams>(payload)?;
            EventRpc::SpinGroups
        }
        (pc::ServerStartSurrenderVoteParams::CLASS, pc::ServerStartSurrenderVoteParams::NAME) => {
            params::<pc::ServerStartSurrenderVoteParams>(payload)?;
            EventRpc::Vote(VoteRpc::StartSurrender)
        }
        (pc::ServerApplySurrenderVoteParams::CLASS, pc::ServerApplySurrenderVoteParams::NAME) => {
            const YES: i32 = 1;
            // The engine does not send a 0, which is the no; what is neither is no yes.
            let voice = params::<pc::ServerApplySurrenderVoteParams>(payload)?;
            EventRpc::Vote(VoteRpc::Surrender {
                is_yes: voice.choice == Some(YES),
            })
        }
        (ps::ReceiveTeamAfkVoteParams::CLASS, ps::ReceiveTeamAfkVoteParams::NAME) => {
            let voice = params::<ps::ReceiveTeamAfkVoteParams>(payload)?;
            EventRpc::Vote(VoteRpc::Inactive {
                target: voice.target_player_id.unwrap_or(0),
                is_yes: voice.is_yes,
            })
        }
        (
            pc::ServerCollectionRacePlusAcceptRequestParams::CLASS,
            pc::ServerCollectionRacePlusAcceptRequestParams::NAME,
        ) => {
            params::<pc::ServerCollectionRacePlusAcceptRequestParams>(payload)?;
            EventRpc::CollectionRace(CollectionRaceRpc::Accept)
        }
        (
            pc::ServerCollectionRacePlusCompleteParams::CLASS,
            pc::ServerCollectionRacePlusCompleteParams::NAME,
        ) => {
            params::<pc::ServerCollectionRacePlusCompleteParams>(payload)?;
            EventRpc::CollectionRace(CollectionRaceRpc::Complete)
        }
        (
            pc::ServerCollectionRacePlusGetStatusAllParams::CLASS,
            pc::ServerCollectionRacePlusGetStatusAllParams::NAME,
        ) => {
            params::<pc::ServerCollectionRacePlusGetStatusAllParams>(payload)?;
            EventRpc::CollectionRace(CollectionRaceRpc::Status)
        }
        (pc::SendDeathMatchResetParams::CLASS, pc::SendDeathMatchResetParams::NAME) => {
            EventRpc::Character(character_choice(&params::<pc::SendDeathMatchResetParams>(
                payload,
            )?)?)
        }
        _ => return Ok(None),
    }))
}

/// The choice of `sendDeathMatchReset`; a `gender` that names no sex is refused (R-PROTO-7). The job is checked
/// against the room's characters in the apply phase. A parameter the client left out is the engine's default,
/// 0: the engine sends a parameter only when it differs from it (0 = male).
fn character_choice(asked: &pc::SendDeathMatchResetParams) -> Result<CharacterChoice, DecodeError> {
    const ENGINE_DEFAULT: i32 = 0;
    let job = asked.job_id.unwrap_or(ENGINE_DEFAULT);
    let gender = asked.gender.unwrap_or(ENGINE_DEFAULT);
    let sex = Sex::from_wire(gender).ok_or(DecodeError::InvalidEnum {
        field: "sendDeathMatchReset.gender",
        value: i128::from(gender),
    })?;
    Ok(CharacterChoice { job, sex })
}

/// Whether the call is one of the rankings or of the lucky draw on the controller's `SocialSystemComponent`.
pub(super) fn is_social_event_rpc(class: &str, name: &str) -> bool {
    class == social::ServerGetPlayerRankParams::CLASS
        && [
            social::ServerGetPlayerRankParams::NAME,
            social::ServerRankResetParams::NAME,
            social::ServerRegisterLuckyDrawEventParams::NAME,
            social::GetLuckyDrawDetailsParams::NAME,
            social::ServerGetSpinboardGroupsParams::NAME,
        ]
        .contains(&name)
}

impl UdpSession {
    /// A call of [`is_social_event_rpc`].
    pub(super) fn on_event_sub_call(
        &self,
        class: &'static ClassInfo,
        name: &'static str,
        index: u32,
        payload: &Bits,
        received: &mut Received,
    ) {
        let refused = match decode_event_rpc(class.name, name, payload) {
            Ok(Some(request)) if self.stage == Stage::Joined => {
                received.rpcs.push(InboundRpc::Event(request));
                None
            }
            Ok(_) => Some((
                ViolationKind::UnexpectedMessage,
                Severity::Low,
                "client call before the join",
            )),
            Err(error) => {
                tracing::debug!(rpc = name, %error, "event call parameters refused");
                Some((
                    ViolationKind::MalformedPacket,
                    Severity::Medium,
                    "event call parameters",
                ))
            }
        };
        let outcome = match refused {
            None => Outcome::Handled,
            Some((kind, severity, text)) => {
                received
                    .violations
                    .push(violation(self.character, kind, severity, text));
                Outcome::Refused
            }
        };
        self.wire.rpc(
            Flow::In,
            class.name,
            name,
            Some(index),
            RpcObject::SubObject,
            outcome,
            payload.as_bytes(),
            payload.len(),
        );
    }

    /// Writes one record of an event.
    pub(super) fn write_event_call(
        &mut self,
        call: EventCall,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        match call {
            EventCall::Start(p) => self.write_state_call(p.as_ref(), zone),
            EventCall::Score(p) => self.write_state_call(&p, zone),
            EventCall::Pause(p) => self.write_state_call(&p, zone),
            EventCall::ResumesIn(p) => self.write_state_call(&p, zone),
            EventCall::TeamText(p) => self.write_state_call(&p, zone),
            EventCall::Joined(p) => self.write_state_call(&p, zone),
            EventCall::Waiting(p) => self.write_pawn_call(&p, zone),
            EventCall::Text(p) => self.write_social_call(&p, zone),
            EventCall::Ranking(p) => self.write_controller_call(p.as_ref(), zone),
            EventCall::Rank(p) => self.write_social_call(p.as_ref(), zone),
            EventCall::Gifts(p) => self.write_state_call(p.as_ref(), zone),
            EventCall::PoolWinners(p) => self.write_pawn_call(p.as_ref(), zone),
            EventCall::Lucky(p) => self.write_social_call(&p, zone),
            EventCall::LuckyInterplay(p) => self.write_social_call(&p, zone),
            EventCall::LuckyRolled(p) => self.write_social_call(p.as_ref(), zone),
            EventCall::Tickets(p) => self.write_social_call(&p, zone),
            EventCall::LuckyDetails(p) => self.write_social_call(p.as_ref(), zone),
            EventCall::SpinGroups(p) => self.write_social_call(p.as_ref(), zone),
            EventCall::SurrenderVote(p) => self.write_controller_call(&p, zone),
            EventCall::SurrenderChoice(p) => self.write_controller_call(&p, zone),
            EventCall::SurrenderEnded(p) => self.write_controller_call(&p, zone),
            EventCall::InactiveVote(p) => self.write_state_call(&p, zone),
            EventCall::RaceAccepted(p) => self.write_pawn_call(&p, zone),
            EventCall::RaceCompleted(p) => self.write_pawn_call(&p, zone),
            EventCall::RaceStatus(p) => self.write_pawn_call(p.as_ref(), zone),
            EventCall::RaceTask(p) => self.write_pawn_call(&p, zone),
            EventCall::RaceGather(p) => self.write_pawn_call(&p, zone),
            EventCall::RaceFish(p) => self.write_pawn_call(&p, zone),
            EventCall::RaceParty(p) => self.write_pawn_call(&p, zone),
            EventCall::PreparedCharacter { on, call } => self.write_progression_on(on, &call, zone),
            EventCall::Board(p) => self.write_state_call(p.as_ref(), zone),
            EventCall::RegistrationsCleared(p) => self.write_state_call(&p, zone),
            EventCall::MountStart(p) => self.write_state_call(&p, zone),
            EventCall::RaceRank(p) => self.write_state_call(&p, zone),
            EventCall::Sevenfold(p) => self.write_controller_call(p.as_ref(), zone),
            EventCall::CastleWar(p) => self.write_controller_call(p.as_ref(), zone),
            EventCall::FiveClanCrystal(p) => self.write_pawn_call(&p, zone),
            EventCall::Ended { is_winner } => {
                let Some(pawn) = self.actors.as_ref().map(|actors| actors.ids.pawn) else {
                    return Ok(());
                };
                let ended = pc::ClientGameEndedParams {
                    end_game_focus: Some(ObjectRef::new(pawn.0)),
                    b_is_winner: is_winner,
                };
                self.write_controller_call(&ended, zone)
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;
    use crate::zone::udp_join::ClientRefs;
    use ro_bitstream::BitWriter;
    use ro_protocol::rep::Rpc;

    fn bits(rpc: &impl Rpc) -> Bits {
        let mut w = BitWriter::new();
        rpc.write_params(&mut w, &mut ClientRefs).unwrap();
        Bits::from_writer(w)
    }

    /// The requests carry nothing: one with a payload is refused, and the name on another class is none of
    /// ours.
    #[test]
    fn the_event_requests_are_read_and_a_payload_is_refused() {
        let empty = bits(&ps::PlayerPauseScoreParams {});
        let state = (
            pc::ClinetGameEventEnterParams::CLASS,
            pc::ClinetGameEventEnterParams::NAME,
        );
        let pause = (
            ps::PlayerPauseScoreParams::CLASS,
            ps::PlayerPauseScoreParams::NAME,
        );
        let read =
            |(class, name): (&str, &str), payload: &Bits| decode_event_rpc(class, name, payload);
        assert_eq!(read(state, &empty).unwrap(), Some(EventRpc::State));
        assert_eq!(read(pause, &empty).unwrap(), Some(EventRpc::Pause));
        assert_eq!(read((state.0, pause.1), &empty).unwrap(), None);
        for (name, request) in [
            (
                (
                    ps::ServerForceResetAndRefundPvpParams::CLASS,
                    ps::ServerForceResetAndRefundPvpParams::NAME,
                ),
                RegistrationRpc::Unregister,
            ),
            (
                (
                    pawn::ServerPvpEscapeParams::CLASS,
                    pawn::ServerPvpEscapeParams::NAME,
                ),
                RegistrationRpc::Escape,
            ),
        ] {
            assert_eq!(
                read(name, &empty).unwrap(),
                Some(EventRpc::Registration(request))
            );
        }
        let vote = (
            pc::ServerApplySurrenderVoteParams::CLASS,
            pc::ServerApplySurrenderVoteParams::NAME,
        );
        for (choice, is_yes) in [(1, true), (0, false), (-1, false), (2, false)] {
            let voice = bits(&pc::ServerApplySurrenderVoteParams {
                choice: Some(choice),
            });
            assert_eq!(
                read(vote, &voice).unwrap(),
                Some(EventRpc::Vote(VoteRpc::Surrender { is_yes })),
                "{choice}"
            );
        }
        let window = bits(&pc::ServerGetPlayerRankingParams {
            rank_type: Some(EZoneRankWindowType::CastleDefenseWarRank),
            b_is_bowl_ranking: true,
        });
        let name = (
            pc::ServerGetPlayerRankingParams::CLASS,
            pc::ServerGetPlayerRankingParams::NAME,
        );
        assert_eq!(
            read(name, &window).unwrap(),
            Some(EventRpc::Ranking(RankingRpc::Window {
                window: EZoneRankWindowType::CastleDefenseWarRank,
                is_bowl: true,
            }))
        );
        let reset = (
            social::ServerRankResetParams::CLASS,
            social::ServerRankResetParams::NAME,
        );
        assert_eq!(
            read(reset, &empty).unwrap(),
            Some(EventRpc::Ranking(RankingRpc::Reset))
        );
        let full = bits(&ps::ClinetEventResumeWaitStatusParams {
            new_second: Some(5),
        });
        assert!(read(state, &full).is_err());
        assert!(read(pause, &full).is_err());
    }

    /// The three requests of the Collection Race Plus window carry nothing; one with a payload is refused.
    #[test]
    fn the_race_window_requests_are_read_and_a_payload_is_refused() {
        let empty = bits(&ps::PlayerPauseScoreParams {});
        let full = bits(&ps::ClinetEventResumeWaitStatusParams {
            new_second: Some(5),
        });
        for (name, request) in [
            (
                pc::ServerCollectionRacePlusAcceptRequestParams::NAME,
                CollectionRaceRpc::Accept,
            ),
            (
                pc::ServerCollectionRacePlusCompleteParams::NAME,
                CollectionRaceRpc::Complete,
            ),
            (
                pc::ServerCollectionRacePlusGetStatusAllParams::NAME,
                CollectionRaceRpc::Status,
            ),
        ] {
            let class = pc::ServerCollectionRacePlusAcceptRequestParams::CLASS;
            assert_eq!(
                decode_event_rpc(class, name, &empty).unwrap(),
                Some(EventRpc::CollectionRace(request))
            );
            assert!(decode_event_rpc(class, name, &full).is_err(), "{name}");
        }
    }

    /// The death match choice: a job and a sex; a gender that names no sex and a short payload are refused.
    #[test]
    fn the_character_choice_is_read_and_a_foreign_gender_is_refused() {
        let name = (
            pc::SendDeathMatchResetParams::CLASS,
            pc::SendDeathMatchResetParams::NAME,
        );
        let read = |job: i32, gender: i32| {
            let asked = bits(&pc::SendDeathMatchResetParams {
                job_id: Some(job),
                gender: Some(gender),
            });
            decode_event_rpc(name.0, name.1, &asked)
        };
        assert_eq!(
            read(103, 1).unwrap(),
            Some(EventRpc::Character(CharacterChoice {
                job: 103,
                sex: Sex::Female
            }))
        );
        assert_eq!(
            read(101, 0).unwrap(),
            Some(EventRpc::Character(CharacterChoice {
                job: 101,
                sex: Sex::Male
            }))
        );
        for gender in [2, -1] {
            assert!(
                matches!(read(101, gender), Err(DecodeError::InvalidEnum { .. })),
                "{gender}"
            );
        }
        let short = bits(&ps::ClinetEventResumeWaitStatusParams {
            new_second: Some(5),
        });
        assert!(decode_event_rpc(name.0, name.1, &short).is_err());
    }

    /// K363: the details request carries its `IsRefresh`, a short or foreign payload is refused, and the call
    /// is one of the social component's.
    // covers: rpc:SocialSystemComponent_C.GetLuckyDrawDetails
    #[test]
    fn the_lucky_draw_details_request_is_read() {
        let name = (
            social::GetLuckyDrawDetailsParams::CLASS,
            social::GetLuckyDrawDetailsParams::NAME,
        );
        assert!(is_social_event_rpc(name.0, name.1));
        for is_refresh in [true, false] {
            let asked = bits(&social::GetLuckyDrawDetailsParams { is_refresh });
            assert_eq!(
                decode_event_rpc(name.0, name.1, &asked).unwrap(),
                Some(EventRpc::LuckyDetails { is_refresh })
            );
        }
        let wrong = bits(&ps::ClinetEventResumeWaitStatusParams {
            new_second: Some(5),
        });
        assert!(decode_event_rpc(name.0, name.1, &wrong).is_err());
    }

    /// The spin board's request carries nothing; one with a payload is refused.
    // covers: rpc:SocialSystemComponent_C.Server_GetSpinboardGroups
    #[test]
    fn the_spin_board_groups_request_is_read() {
        let name = (
            social::ServerGetSpinboardGroupsParams::CLASS,
            social::ServerGetSpinboardGroupsParams::NAME,
        );
        assert!(is_social_event_rpc(name.0, name.1));
        let empty = bits(&social::ServerGetSpinboardGroupsParams {});
        assert_eq!(
            decode_event_rpc(name.0, name.1, &empty).unwrap(),
            Some(EventRpc::SpinGroups)
        );
        let full = bits(&social::GetLuckyDrawDetailsParams { is_refresh: true });
        assert!(decode_event_rpc(name.0, name.1, &full).is_err());
    }
}
