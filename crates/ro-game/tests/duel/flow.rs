//! The duel from the question to the start, as the viewer's client sends and sees it.

use glam::Vec3;
use ro_game::duel::{DuelPhase, DuelRpc, NO_STAKE_SLOT};
use ro_game::trade::TradeRpc;
use ro_protocol::enums::{ETradeType, PlayerResHpType, PvpDuelError};
use ro_protocol::rpcs::mmo_player_controller_c as pc;

use super::{HEALTH, Pair, pair, pair_in, zone};

/// The refusals the viewer's client got since `mark` (a value of 0 is not sent).
fn refusals(p: &Pair, mark: usize) -> Vec<u8> {
    p.calls::<pc::ClinetSendMessageTypeParams>(mark)
        .iter()
        .map(|c| {
            assert_eq!(c.type_message, None, "DaulMode, the zero");
            c.message_class.unwrap_or(0)
        })
        .collect()
}

fn ask_partner(p: &mut Pair) {
    let target = Some(p.pawn(p.partner));
    p.rpc(&pc::ServerCommandModeIsAgreeParams {
        target_player: target,
    });
}

/// Question, window, stake, ready, start: every record in its order, and both tied through the countdown
/// into the fight. The ring lies between the two.
// covers: rpc:MMOPlayerController_C.ServerCommandModeIsAgree rpc:MMOPlayerController_C.ServerCommandModePvpTradeOkey
// covers: rpc:MMOPlayerController_C.ServerCommandModePvpTradeReady rpc:MMOPlayerController_C.ClinetPvPCommandModeStartBeginUI
// covers: rpc:MMOPlayerController_C.ClinetPvPCommandModeStartUI rpc:MMOPlayerController_C.ClinetCommandModeStart
// covers: rpc:MMOPlayerController_C.ClinetCommandModeCancel
#[tokio::test]
async fn the_duel_starts_after_question_window_and_ready() {
    let mut p = pair().await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    let mark = p.mark();
    ask_partner(&mut p);
    assert!(refusals(&p, mark).is_empty());
    assert_eq!(p.phase(viewer), None);
    p.accept(partner, viewer);
    let windows = p.calls::<pc::ClinetPvPCommandModeStartBeginUiParams>(mark);
    assert_eq!(windows.len(), 1);
    assert_eq!(
        windows[0].target_player.as_ref().unwrap().net_guid,
        p.pawn(partner).net_guid
    );
    p.rpc(&pc::ServerCommandModePvpTradeOkeyParams {
        slot: Some(NO_STAKE_SLOT),
        trade_gold: None,
    });
    p.as_player(
        partner,
        DuelRpc::Stake {
            slot: NO_STAKE_SLOT,
            gold: 0,
        },
    );
    p.as_player(partner, DuelRpc::Ready);
    assert!(p.calls::<pc::ClinetCommandModeStartParams>(mark).is_empty());
    p.rpc(&pc::ServerCommandModePvpTradeReadyParams {});
    let states: Vec<_> = p
        .calls::<pc::ClinetPvPCommandModeStartUiParams>(mark)
        .iter()
        .map(|c| c.state.unwrap())
        .collect();
    // Own stake, the partner's, the ready step, the partner ready, the own side ready.
    assert_eq!(states, [1, 2, 5, 4, 3]);
    assert_eq!(p.calls::<pc::ClinetCommandModeCancelParams>(mark).len(), 1);
    let starts = p.calls::<pc::ClinetCommandModeStartParams>(mark);
    assert_eq!(starts.len(), 1);
    assert_eq!(
        starts[0].target_player.as_ref().unwrap().net_guid,
        p.pawn(partner).net_guid
    );
    let centre = starts[0].combat_location.unwrap();
    let between = p
        .player(viewer)
        .unit
        .position
        .midpoint(p.player(partner).unit.position);
    assert_eq!(
        (centre.x, centre.y, centre.z),
        (
            f64::from(between.x),
            f64::from(between.y),
            f64::from(between.z)
        )
    );
    for who in [viewer, partner] {
        assert_eq!(p.phase(who), Some(DuelPhase::Countdown));
    }
    p.later(2);
    assert_eq!(p.phase(viewer), Some(DuelPhase::Countdown));
    p.later(1);
    for who in [viewer, partner] {
        assert_eq!(p.phase(who), Some(DuelPhase::Fight));
    }
}

/// The partner's question reaches the viewer with the partner's pawn and name; the viewer's accept names
/// that pawn. Closing the window ends it for both.
// covers: rpc:MMOPlayerController_C.ClinetCommandModeIsAgree rpc:MMOPlayerController_C.ServerCommandModeAccept
// covers: rpc:MMOPlayerController_C.ServerCommandModeCancel
#[tokio::test]
async fn a_question_is_shown_and_a_closed_window_ends_it() {
    let mut p = pair().await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    let mark = p.mark();
    p.ask(partner, viewer);
    let asked = p.calls::<pc::ClinetCommandModeIsAgreeParams>(mark);
    assert_eq!(asked.len(), 1);
    let name = ro_protocol::FString::new(&p.player(partner).name);
    assert_eq!(asked[0].player_name, Some(name));
    let asker = asked[0].target_player.clone().unwrap();
    assert_eq!(asker.net_guid, p.pawn(partner).net_guid);
    p.rpc(&pc::ServerCommandModeAcceptParams {
        target_player: Some(p.pawn(partner)),
    });
    assert_eq!(
        p.calls::<pc::ClinetPvPCommandModeStartBeginUiParams>(mark)
            .len(),
        1
    );
    p.rpc(&pc::ServerCommandModeCancelParams {});
    assert_eq!(p.calls::<pc::ClinetCommandModeCancelParams>(mark).len(), 1);
    // Nothing is left of it: a late ready starts nothing.
    p.as_player(partner, DuelRpc::Ready);
    p.rpc(&pc::ServerCommandModePvpTradeReadyParams {});
    assert!(p.calls::<pc::ClinetCommandModeStartParams>(mark).is_empty());
    assert_eq!(p.phase(viewer), None);
}

/// The refusals the client hears, each with its own value.
// covers: rpc:MMOPlayerController_C.ClinetSendMessageType
#[tokio::test]
async fn a_refused_question_is_told() {
    let code = |e: PvpDuelError| vec![u8::from(e)];
    for case in ["dead", "far", "weak", "blinking"] {
        let mut p = pair().await;
        let partner = p.partner;
        let expected = match case {
            "dead" => {
                p.h.instance.player_mut(partner).unwrap().activity.posture =
                    PlayerResHpType::PlayerUserDead;
                PvpDuelError::PvpDualShopOrDeadError
            }
            "far" => {
                let at = p.player(p.h.viewer).unit.position + Vec3::X * 1_000.0;
                p.h.move_to(partner, at);
                PvpDuelError::PvpDualFar
            }
            "weak" => {
                p.h.instance.player_mut(partner).unwrap().unit.health = 99;
                PvpDuelError::PvpDualHpLimit
            }
            _ => {
                p.h.instance.player_mut(partner).unwrap().abnormal_type =
                    ro_game::player::AbnormalType::Blinking;
                PvpDuelError::PvpDualStateError
            }
        };
        let mark = p.mark();
        ask_partner(&mut p);
        assert_eq!(refusals(&p, mark), code(expected), "{case}");
    }
    let mut p = pair_in(zone(|z| z.is_war_zone = true), None).await;
    let mark = p.mark();
    ask_partner(&mut p);
    assert_eq!(refusals(&p, mark), code(PvpDuelError::PvpDualDisabledZone));
}

/// A duel is no way out of a fight: who was hit less than 10 s ago can neither ask nor get ready.
#[tokio::test]
async fn a_fight_under_way_refuses_a_duel() {
    let mut p = pair().await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    p.ask(viewer, partner);
    p.accept(partner, viewer);
    for who in [viewer, partner] {
        p.as_player(
            who,
            DuelRpc::Stake {
                slot: NO_STAKE_SLOT,
                gold: 0,
            },
        );
    }
    p.as_player(viewer, DuelRpc::Ready);
    // A real enemy strikes with the window open.
    let enemy = p.another(super::VIEWER + Vec3::Y * 200.0);
    p.hits(&[(enemy, partner, 10)]);
    assert_eq!(
        p.player(partner).unit.health,
        HEALTH - 10,
        "vacuum guard: the hit counted"
    );
    let mark = p.mark();
    p.as_player(partner, DuelRpc::Ready);
    assert_eq!(p.phase(viewer), None, "not started");
    assert_eq!(
        refusals(&p, mark),
        vec![u8::from(PvpDuelError::PvpDualStateError)]
    );
    assert_eq!(p.calls::<pc::ClinetCommandModeCancelParams>(mark).len(), 1);
    p.later(9);
    let mark = p.mark();
    ask_partner(&mut p);
    assert_eq!(
        refusals(&p, mark),
        vec![u8::from(PvpDuelError::PvpDualStateError)]
    );
    p.later(1);
    let mark = p.mark();
    ask_partner(&mut p);
    assert!(refusals(&p, mark).is_empty(), "calm again");
}

/// The partner's confirmed stake reaches the viewer's window as `ClinetCommandModePvpTradeOkey`: no item
/// (`ItemId` 0, RE fbb9c637e) and no gold while only the empty stake is taken. The viewer's own confirm
/// is not echoed back to it.
// covers: rpc:MMOPlayerController_C.ClinetCommandModePvpTradeOkey
#[tokio::test]
async fn the_partners_stake_is_shown_to_the_viewer() {
    let mut p = pair().await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    p.ask(viewer, partner);
    p.accept(partner, viewer);
    let mark = p.mark();
    p.rpc(&pc::ServerCommandModePvpTradeOkeyParams {
        slot: Some(NO_STAKE_SLOT),
        trade_gold: None,
    });
    assert!(
        p.calls::<pc::ClinetCommandModePvpTradeOkeyParams>(mark)
            .is_empty(),
        "the own stake is not echoed"
    );
    p.as_player(
        partner,
        DuelRpc::Stake {
            slot: NO_STAKE_SLOT,
            gold: 0,
        },
    );
    let shown: Vec<_> = p
        .calls::<pc::ClinetCommandModePvpTradeOkeyParams>(mark)
        .iter()
        // The engine does not send a zero parameter.
        .map(|c| (c.item_id.unwrap_or(0), c.trade_gold.unwrap_or(0)))
        .collect();
    assert_eq!(shown, [(0, 0)]);
}

/// Until the stake is built an item or gold is refused, and the window stays open for the empty one.
#[tokio::test]
async fn a_stake_is_refused_until_it_is_built() {
    let mut p = pair().await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    p.ask(viewer, partner);
    p.accept(partner, viewer);
    let mark = p.mark();
    p.rpc(&pc::ServerCommandModePvpTradeOkeyParams {
        slot: None,
        trade_gold: None,
    });
    p.rpc(&pc::ServerCommandModePvpTradeOkeyParams {
        slot: Some(NO_STAKE_SLOT),
        trade_gold: Some(5),
    });
    assert_eq!(
        refusals(&p, mark),
        vec![
            u8::from(PvpDuelError::PvpDualItemError),
            u8::from(PvpDuelError::PvpDualGoldError)
        ]
    );
    assert!(
        p.calls::<pc::ClinetPvPCommandModeStartUiParams>(mark)
            .is_empty()
    );
    p.rpc(&pc::ServerCommandModePvpTradeOkeyParams {
        slot: Some(NO_STAKE_SLOT),
        trade_gold: None,
    });
    assert_eq!(
        p.calls::<pc::ClinetPvPCommandModeStartUiParams>(mark).len(),
        1
    );
}

/// G-P4-79, first half: a player in a stake window or a duel neither asks for a trade nor is asked.
#[tokio::test]
async fn duellist_cannot_trade() {
    let mut p = pair().await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    let third = p.another(super::VIEWER + Vec3::Y * 200.0);
    let trade = |p: &mut Pair, from, to| {
        let target = Some(p.pawn(to));
        p.h.instance.trade_rpc(
            from,
            TradeRpc::Request {
                target,
                kind: ETradeType::Normal,
            },
        );
        p.h.ack();
        p.h.instance.trade_of(from)
    };
    p.fight();
    assert_eq!(trade(&mut p, third, viewer), None);
    assert_eq!(trade(&mut p, partner, third), None);
    p.hits(&[(viewer, partner, HEALTH)]);
    p.later(3);
    assert_eq!(
        trade(&mut p, third, viewer),
        Some([third, viewer]),
        "vacuum guard: free again after the duel"
    );
}
