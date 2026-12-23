//! The 60 seconds between two job changes across stays (K208, fix round 1 M-1, M-2): the leave tells
//! World, World keeps the time per character past the login session, the next entry brings it back.

use super::*;
use ro_game::instance::{InstanceInput, LeaveReason, PlayerJoin};
use ro_game::world::{SaveCommitted, SessionAccount, WorldError};

/// The viewer leaves with `reason` and its final save commits.
async fn leaves(s: &mut Services, reason: LeaveReason) {
    s.leave(reason);
    s.h.tick();
    loop {
        match s.jobs.try_recv().expect("the final save") {
            PersistJob::FinalSave { done, .. } => {
                done.send(SaveCommitted::Saved).unwrap();
                return;
            }
            PersistJob::ItemTxn(job) => panic!("{:?}", job.record),
            _ => {}
        }
    }
}

/// The character enters again with a new login; what its entry says of the last job change.
async fn enters_again(s: &mut Services, account: AccountId) -> Option<std::time::Instant> {
    let character = s.h.character;
    let world = s.h.world.clone();
    let login = SessionAccount {
        id: account,
        login_name: "Again".to_owned(),
        authority: 0,
    };
    let key = world.open_session(login).await.unwrap();
    world.select(account, &key, character).await.unwrap();
    let admission = loop {
        let endpoint = crate::zone_join::ENDPOINT;
        match world
            .resolve_tcp_login(endpoint, key.as_str(), character)
            .await
        {
            Err(WorldError::TeleportWait) => tokio::task::yield_now().await,
            admitted => break admitted.unwrap(),
        }
    };
    let (tcp_out, _client) = crate::common::connection(s.h.clock.clone()).await;
    s.h.admission = admission.admission;
    let join = PlayerJoin {
        admission,
        session_key: key,
        tcp_out,
    };
    s.h.inbound
        .try_send(InstanceInput::PlayerJoin(Box::new(join)))
        .unwrap();
    s.h.tick();
    let id = s.h.instance.player_id(character).expect("it is in again");
    s.h.viewer = id;
    s.h.instance.player(id).unwrap().last_job_change_at()
}

#[tokio::test]
async fn a_new_login_does_not_end_the_wait_after_a_job_change() {
    let mut s = with(NAME_SCROLL).await;
    let account = s.player().account;
    press_job(&mut s, 3);
    let changed_at = s.h.clock.now();
    s.answer(Ok(()));
    for reason in [LeaveReason::Logout, LeaveReason::Disconnected] {
        leaves(&mut s, reason).await;
        s.h.clock.advance(Duration::from_secs(10));
        // The second stay changes no job: World still knows the first one's.
        assert_eq!(
            enters_again(&mut s, account).await,
            Some(changed_at),
            "{reason:?}"
        );
    }
}
