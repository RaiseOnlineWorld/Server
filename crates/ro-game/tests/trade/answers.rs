//! The answers of the asked player, sent by its client: it accepts (`ServerTradeAgree`), and it wants no
//! question at all (`SendServerTradeBLock`).

use super::*;

/// The partner asks and the viewer's client accepts: both windows open. The question alone opens none.
// covers: rpc:ModularPlayerCharacter_C.ServerTradeAgree rpc:ModularPlayerCharacter_C.TradeKabulPencere
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_asked_client_accepts_and_the_window_opens() {
    let mut t = beside_a_partner().await;
    let viewer_pawn = t.viewer_pawn();
    let mark = t.mark();
    let partner = t.partner;
    t.ask_as(partner, &viewer_pawn);
    let asked = t.calls::<pawn::TradeKabulPencereParams>(mark);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].trade_atan_player, Some(t.partner_pawn.clone()));
    let opened = |t: &Trade| {
        t.calls::<pawn::ExchangeAgreeTradeClinetSendParams>(mark)
            .len()
    };
    assert_eq!(opened(&t), 0, "vacuum guard: only asked");
    assert!(!t.viewer().trading());
    t.rpc(&pawn::ServerTradeAgreeParams {
        trade_type: Some(NORMAL),
    });
    assert_eq!(opened(&t), 1);
    assert!(t.viewer().trading() && t.partner_player().trading());
}

/// The option of the viewer's client that refuses every question, and its end.
// covers: rpc:ModularPlayerCharacter_C.SendServerTradeBLock
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_option_of_the_client_refuses_every_question() {
    let mut t = beside_a_partner().await;
    let viewer_pawn = t.viewer_pawn();
    let partner = t.partner;
    t.rpc(&pawn::SendServerTradeBLockParams {
        is_trade_block: true,
    });
    let mark = t.mark();
    t.ask_as(partner, &viewer_pawn);
    assert!(t.calls::<pawn::TradeKabulPencereParams>(mark).is_empty());
    assert_eq!(t.trade_of(partner), None);
    t.later();
    t.rpc(&pawn::SendServerTradeBLockParams {
        is_trade_block: false,
    });
    t.ask_as(partner, &viewer_pawn);
    assert_eq!(t.calls::<pawn::TradeKabulPencereParams>(mark).len(), 1);
}
