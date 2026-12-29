//! The requests of the client's Collection Race Plus window (Phase 7 Task 31, RE 7-25 in
//! `docs/phase-7/re-events.md`) and what the server answers while no race runs.
//!
//! A running race answers in the event service ([`super::race`], K391 (1)). **While no race runs**, and in an
//! instance that has no event service, every request meets the client's own "not running" state:
//!
//! - an acceptance is answered `NotRunning` for scenario 0 (`SendClinetCollectionRacePlusAcceptResult`);
//! - a completion is answered `NotRunning` for scenario 0 without a reward
//!   (`SendClinetCollectionRacePlusCompleteResult`);
//! - the window's status request gets no answer (`guessed`): `SendClinetUpdateCollectionRacePlusAll` carries a
//!   whole scenario, and an empty one would draw an empty race in the window.
//!
//! The scenario 0 of the answers is ours (`guessed`, `docs/phase-8/guessed-values.md`): no scenario of the
//! client has that number.

use ro_protocol::enums::ECollectionRacePlusResultCode;

use crate::event::notice::EventCall;

/// The scenario number of an answer while no race runs (`guessed`).
pub const NO_SCENARIO: i32 = 0;

/// What the client asks of the Collection Race Plus window. The three requests carry nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionRaceRpc {
    /// `Server_CollectionRacePlusAcceptRequest()`: take part in the running race.
    Accept,
    /// `Server_CollectionRacePlusComplete()`: hand the finished race in for its reward.
    Complete,
    /// `Server_CollectionRacePlusGetStatusAll()`: the window asks for the race and the own counters.
    Status,
}

/// The answer to `request` while no race runs; `None` = none is sent.
pub fn answer_without_race(request: CollectionRaceRpc) -> Option<EventCall> {
    let code = ECollectionRacePlusResultCode::NotRunning;
    match request {
        CollectionRaceRpc::Accept => Some(EventCall::race_accepted(NO_SCENARIO, code)),
        CollectionRaceRpc::Complete => Some(EventCall::race_completed(NO_SCENARIO, code)),
        CollectionRaceRpc::Status => None,
    }
}

#[cfg(test)]
#[allow(clippy::panic, reason = "test code")]
mod tests {
    use super::*;

    #[test]
    fn without_a_race_accept_and_complete_are_not_running_and_status_is_unanswered() {
        let not_running = Some(ECollectionRacePlusResultCode::NotRunning);
        match answer_without_race(CollectionRaceRpc::Accept) {
            Some(EventCall::RaceAccepted(answer)) => {
                assert_eq!(answer.scenario_id, Some(NO_SCENARIO));
                assert_eq!(answer.result_code, not_running);
            }
            other => panic!("{other:?}"),
        }
        match answer_without_race(CollectionRaceRpc::Complete) {
            Some(EventCall::RaceCompleted(answer)) => {
                assert_eq!(answer.scenario_id, Some(NO_SCENARIO));
                assert_eq!(answer.result_code, not_running);
                assert!(
                    answer.rewards.as_ref().is_some_and(Vec::is_empty),
                    "no reward: {answer:?}"
                );
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(answer_without_race(CollectionRaceRpc::Status), None);
    }
}
