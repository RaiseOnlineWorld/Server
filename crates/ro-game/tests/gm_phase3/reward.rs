//! The GM panel's reward buttons (P11-024): `Server_GmGiveRewardEx(strPlayerName, iRewardType, iRewardCount)`
//! with the kinds of RE 7b6631e44 (1 experience, 2 gold, 3 battle points, 4 action points), carried out through
//! World on the named character (`ro_game::gm::reward`).

use super::*;

/// The GM presses the reward button of kind `kind` with `amount` for itself.
fn press(g: &mut Gm, kind: u8, amount: i64) {
    let me = g.name();
    g.panel(&[call(
        &social::ServerGmGiveRewardExParams {
            str_player_name: name(&me),
            i_reward_type: Some(kind),
            i_reward_count: Some(amount),
        },
        component(),
    )]);
}

/// Experience, battle points and action points are the target instance's own: each changes once by the amount
/// and is told with its own record.
// covers: rpc:SocialSystemComponent_C.Server_GmGiveRewardEx
#[tokio::test]
async fn the_reward_buttons_give_experience_battle_points_and_action_points() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let (exp, loyalty, monthly, action) = {
        let p = g.player();
        (p.exp.0, p.loyalty, p.loyalty_monthly, p.action_points)
    };
    let mark = g.mark();
    for (kind, amount) in [(1, 1_000), (3, 250), (4, 40)] {
        press(&mut g, kind, amount);
        assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted), "{kind}");
    }
    g.h.tick();
    g.h.ack();
    let p = g.player();
    assert_eq!(
        (p.exp.0, p.loyalty, p.loyalty_monthly, p.action_points),
        (exp + 1_000, loyalty + 250, monthly + 250, action + 40)
    );
    assert_eq!(
        g.pawn_rpcs::<pawn::ChangeExpClinetParams>(mark).len(),
        1,
        "the experience is told once"
    );
    let shown = g.pawn_rpcs::<pawn::SendClinetLoyaltyChangeParams>(mark);
    assert_eq!(shown.len(), 1);
    assert_eq!(
        shown[0].new_loyalty,
        Some(u64::try_from(loyalty + 250).unwrap())
    );
    let points = g.pawn_rpcs::<pawn::SendClientActionPointsChangeParams>(mark);
    assert_eq!(points.len(), 1);
    assert_eq!(points[0].newi_action_points, Some(action + 40));
    g.no_item_job();
}

/// The gold button is the admin API's `gold`: one Exchange with its gold row (`EGoldLossType::GMProcess`),
/// applied after the commit.
#[tokio::test]
async fn the_gold_button_is_an_exchange() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let gold = g.player().gold;
    press(&mut g, 2, 300);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    let job = g.next_job();
    match job.record.log.as_slice() {
        [EconomyLogEntry::Gold { delta, reason }] => {
            assert_eq!(delta.get(), 300);
            assert_eq!(reason.get(), i16::from(u8::from(EGoldLossType::GmProcess)));
        }
        other => panic!("one gold row, not {other:?}"),
    }
    assert_eq!(g.player().gold, gold, "applied after the commit");
    job.done.send(Ok(())).unwrap();
    g.h.tick();
    assert_eq!(g.player().gold, Gold(gold.0 + 300));
}

/// An unknown kind, an amount below 1 and action points beyond `int32` are refused in the GM's instance: nothing
/// goes to World, nothing changes, and the GM reads why.
#[tokio::test]
async fn a_wrong_reward_is_refused_with_a_line() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let before = {
        let p = g.player();
        (p.exp.0, p.loyalty, p.action_points, p.gold)
    };
    let wrong = [
        (0, 100),
        (5, 100),
        (1, 0),
        (2, -100),
        (4, i64::from(i32::MAX) + 1),
    ];
    for (kind, amount) in wrong {
        press(&mut g, kind, amount);
        assert!(g.forwards.try_recv().is_err(), "{kind} {amount}");
    }
    let lines = drain(&mut g.h.tcp)
        .await
        .iter()
        .filter(|m| matches!(m, TcpMessage::WriteLogFromServer(_)))
        .count();
    assert_eq!(lines, wrong.len());
    let p = g.player();
    assert_eq!((p.exp.0, p.loyalty, p.action_points, p.gold), before);
    assert_eq!(g.violations("unauthorized_gm"), 0.0);
    g.no_item_job();
}
