//! One trade per player with three and four players (Phase 4 Task 10 review I-1): a question waiting for
//! its answer counts as a trade for both of its players; a third player's request to either is refused, the
//! ask-back answers the right question, and an ended trade frees its players for the next one.

use super::*;

/// The viewer V, its partner B, and C and D beside them.
struct Four {
    t: Trade,
    b: PlayerId,
    b_pawn: ObjectRef,
    c: PlayerId,
    c_pawn: ObjectRef,
    d_pawn: ObjectRef,
}

async fn four() -> Four {
    let mut t = beside_a_partner().await;
    let (c, c_pawn) = t.another(VIEWER + Vec3::new(0.0, 200.0, 0.0));
    let (_, d_pawn) = t.another(VIEWER + Vec3::new(0.0, -200.0, 0.0));
    t.h.update();
    let (b, b_pawn) = (t.partner, t.partner_pawn.clone());
    Four {
        t,
        b,
        b_pawn,
        c,
        c_pawn,
        d_pawn,
    }
}

impl Four {
    fn v(&self) -> PlayerId {
        self.t.h.viewer
    }

    fn not_started(&self, mark: usize) -> usize {
        self.t
            .calls::<pawn::ClinetTradeBaslatilmadiParams>(mark)
            .len()
    }

    fn window_with(&self, mark: usize) -> Vec<Option<ObjectRef>> {
        self.t
            .calls::<pawn::ExchangeAgreeTradeClinetSendParams>(mark)
            .into_iter()
            .map(|c| c.target_trader)
            .collect()
    }
}

/// V asks B. C's requests to B and to V are refused (and do not count towards C's cooldown: C asks D at once);
/// B's ask-back opens the window of V and B.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_asked_player_and_the_asker_are_not_asked_by_a_third() {
    let mut f = four().await;
    let (v, b, c) = (f.v(), f.b, f.c);
    f.t.ask();
    assert_eq!(
        f.t.trade_of(b),
        Some([v, b]),
        "vacuum guard: the question is open"
    );
    let (b_pawn, c_pawn, d_pawn) = (f.b_pawn.clone(), f.c_pawn.clone(), f.d_pawn.clone());
    let viewer_pawn = f.t.viewer_pawn();
    f.t.ask_as(c, &b_pawn);
    assert_eq!(
        f.t.trade_of(b),
        Some([v, b]),
        "C's request to the asked player"
    );
    assert_eq!(f.t.trade_of(c), None);
    f.t.ask_as(c, &viewer_pawn);
    assert_eq!(f.t.trade_of(v), Some([v, b]), "C's request to the asker");
    assert_eq!(f.t.trade_of(c), None);
    f.t.ask_as(c, &d_pawn);
    assert!(
        f.t.trade_of(c).is_some(),
        "a refused request counts towards no cooldown"
    );
    let mark = f.t.mark();
    f.t.ask_as(b, &viewer_pawn);
    assert_eq!(
        f.window_with(mark),
        vec![Some(b_pawn.clone())],
        "B's ask-back answers V"
    );
    assert!(f.t.viewer().trading() && f.t.partner_player().trading());
    let _ = c_pawn;
}

/// B asks V. C's request to V is refused; V's ask-back opens the window with B; V asks C: refused (V trades).
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_viewer_asked_by_one_answers_that_one() {
    let mut f = four().await;
    let (v, b, c) = (f.v(), f.b, f.c);
    let viewer_pawn = f.t.viewer_pawn();
    let (b_pawn, c_pawn) = (f.b_pawn.clone(), f.c_pawn.clone());
    let mark = f.t.mark();
    f.t.ask_as(b, &viewer_pawn);
    assert_eq!(
        f.t.calls::<pawn::TradeKabulPencereParams>(mark).len(),
        1,
        "vacuum guard: V is asked"
    );
    f.t.ask_as(c, &viewer_pawn);
    assert_eq!(
        f.t.trade_of(v),
        Some([b, v]),
        "C's request to the asked viewer"
    );
    assert_eq!(f.t.trade_of(c), None);
    let mark = f.t.mark();
    f.t.ask();
    assert_eq!(
        f.window_with(mark),
        vec![Some(b_pawn)],
        "the ask-back opens B's window"
    );
    f.t.later();
    let mark = f.t.mark();
    f.t.rpc(&pawn::SendServerTradeTargetParams {
        trade_target_player: Some(c_pawn),
        trade_type: Some(NORMAL),
    });
    assert_eq!(f.not_started(mark), 1, "V trades already");
    assert_eq!(f.t.trade_of(c), None);
}

/// V asks B, B accepts; C asks V and B: refused. V cancels: both are free, C asks B and B accepts; V's
/// request to B or C now is refused, and C's and B's window is not V's.
// covers: rpc:ModularPlayerCharacter_C.ServerTradeCancel
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_ended_trade_frees_its_players_and_touches_no_other() {
    let mut f = four().await;
    let (v, b, c) = (f.v(), f.b, f.c);
    let viewer_pawn = f.t.viewer_pawn();
    let (b_pawn, c_pawn) = (f.b_pawn.clone(), f.c_pawn.clone());
    f.t.open();
    f.t.ask_as(c, &viewer_pawn);
    f.t.later();
    f.t.ask_as(c, &b_pawn);
    assert_eq!(f.t.trade_of(c), None, "both players of a window are busy");
    let mark = f.t.mark();
    f.t.rpc(&pawn::ServerTradeCancelParams {});
    assert!(f.t.ended_back(mark), "vacuum guard: V's window closed");
    assert_eq!((f.t.trade_of(v), f.t.trade_of(b)), (None, None));
    f.t.later();
    f.t.ask_as(c, &b_pawn);
    f.t.h
        .instance
        .trade_rpc(b, TradeRpc::Agree { kind: NORMAL });
    f.t.h.ack();
    assert_eq!(f.t.trade_of(b), Some([c, b]));
    assert!(f.t.partner_player().trading());
    let mark = f.t.mark();
    f.t.ask();
    f.t.later();
    f.t.rpc(&pawn::SendServerTradeTargetParams {
        trade_target_player: Some(c_pawn),
        trade_type: Some(NORMAL),
    });
    assert_eq!(f.not_started(mark), 2, "B and C trade with each other");
    assert!(!f.t.viewer().trading());
    assert!(f.window_with(mark).is_empty(), "no window for V");
}

/// V asks B and gives up the question; C then asks B and is answered; V's ask meanwhile is refused, and the
/// end of C's question leaves V alone.
// covers: rpc:ModularPlayerCharacter_C.ServerTradeCancelWait rpc:ModularPlayerCharacter_C.ExchangeCancelClinetSend
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_question_given_up_frees_the_asked_player() {
    let mut f = four().await;
    let (v, b, c) = (f.v(), f.b, f.c);
    let b_pawn = f.b_pawn.clone();
    f.t.ask();
    let mark = f.t.mark();
    f.t.rpc(&pawn::ServerTradeCancelWaitParams {});
    assert_eq!(
        f.t.calls::<pawn::ExchangeCancelClinetSendParams>(mark)[0].type_value,
        Some(3)
    );
    assert_eq!(f.t.trade_of(b), None);
    f.t.ask_as(c, &b_pawn);
    assert_eq!(f.t.trade_of(b), Some([c, b]));
    f.t.later();
    let mark = f.t.mark();
    f.t.ask();
    assert_eq!(f.not_started(mark), 1, "B is asked by C");
    f.t.h.instance.trade_rpc(b, TradeRpc::CancelWait);
    f.t.h.ack();
    assert_eq!(
        (f.t.trade_of(b), f.t.trade_of(c), f.t.trade_of(v)),
        (None, None, None)
    );
    assert!(
        f.t.calls::<pawn::ExchangeCancelClinetSendParams>(mark)
            .is_empty(),
        "V hears nothing of C's question"
    );
}
