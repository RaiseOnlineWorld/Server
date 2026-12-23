//! A partner that changes its offer again and again (Phase 4 Task 20, C-1): the other window gets one
//! record per changed offer slot and one of the gold at a time, the last value winning, and nobody
//! confirms or exchanges another offer than the one its window shows.

use super::*;

/// More offers than a channel holds reliable bunches (512).
const FLOOD: u32 = 600;

/// The gold the partner offers, as the viewer's window was told since `mark`.
fn partner_gold(t: &Trade, mark: usize) -> Vec<u64> {
    t.calls::<pawn::TradeRecvGoldChangeSuccesClinetParams>(mark)
        .iter()
        .filter(|c| c.type_value == Some(2))
        .map(|c| c.new_exchange_gold.unwrap_or(0))
        .collect()
}

/// The pieces of the partner's first offer slot, as the viewer's window was told since `mark`.
fn partner_pieces(t: &Trade, mark: usize) -> Vec<i32> {
    t.calls::<pawn::ClinetTradeItemSuccesTargetParams>(mark)
        .iter()
        .map(|c| c.trade_item.as_ref().unwrap().amount)
        .collect()
}

/// The window is open and the partner carries enough for a flood of single offers.
async fn open_with_a_rich_partner() -> Trade {
    let mut t = beside_a_partner().await;
    let partner = t.partner;
    t.set_items(partner, &[(inv(0), potions(21, FLOOD))], 5_000);
    t.open();
    t.h.ack();
    t
}

/// The whole flood in one tick.
// covers: rpc:ModularPlayerCharacter_C.TradeRecvGoldChangeSuccesClinet rpc:ModularPlayerCharacter_C.ClinetTradeItemSuccesTarget
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_flood_of_offers_in_one_tick_is_told_once() {
    let mut t = open_with_a_rich_partner().await;
    let mark = t.mark();
    for _ in 0..FLOOD {
        t.h.instance
            .trade_rpc(t.partner, TradeRpc::Gold { amount: 1 });
        t.h.instance
            .trade_rpc(t.partner, TradeRpc::Item { slot: 0, count: 1 });
    }
    t.h.ack();
    assert_eq!(partner_gold(&t, mark), [u64::from(FLOOD)]);
    assert_eq!(
        partner_pieces(&t, mark),
        [i32::try_from(FLOOD).unwrap()],
        "the pieces of the slot"
    );
    // The connection lives: the viewer's own request is served.
    let mark = t.mark();
    t.offer(1, 1);
    t.h.ack();
    assert_eq!(
        t.calls::<pawn::ClinetTradeItemSuccesOwnerParams>(mark)
            .len(),
        1
    );
}

/// The flood spread over ticks while the viewer's client acknowledges nothing: at most one record of the
/// gold waits, and once it is acknowledged the last value follows.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_slow_client_is_told_the_last_offer_and_keeps_its_connection() {
    let mut t = open_with_a_rich_partner().await;
    let mark = t.mark();
    for _ in 0..FLOOD {
        t.h.instance
            .trade_rpc(t.partner, TradeRpc::Gold { amount: 1 });
        t.h.instance.tick(t.h.clock.now());
    }
    for _ in 0..4 {
        t.h.ack();
    }
    assert_eq!(partner_gold(&t, mark), [1, u64::from(FLOOD)]);
}

/// A confirmation in the same tick as a change of the partner names a window that does not show it: it
/// counts for nothing, and what is exchanged is what both windows showed last.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn what_a_player_confirms_is_what_its_window_showed() {
    let mut t = open_with_a_rich_partner().await;
    let mark = t.mark();
    let partner = t.partner;
    for amount in [7, 5] {
        t.h.instance.trade_rpc(partner, TradeRpc::Gold { amount });
    }
    // The viewer's confirmation meets the change in one tick, before its window shows it. It comes first: the
    // record of the partner's confirmation would hold it back as well.
    let viewer = t.h.viewer;
    t.h.instance
        .trade_rpc(viewer, TradeRpc::Decide { kind: NORMAL });
    t.h.instance
        .trade_rpc(partner, TradeRpc::Decide { kind: NORMAL });
    t.h.ack();
    t.h.ack();
    assert!(
        t.trade_job().is_none(),
        "nobody confirmed an offer not shown"
    );
    let shown = partner_gold(&t, mark);
    assert_eq!(shown, [12], "vacuum guard: the window shows the change");
    t.partner(TradeRpc::Decide { kind: NORMAL });
    t.decide();
    let job = t.trade_job().expect("both confirmed what they saw");
    let given = job.record.sides[1].gold.map(|g| -g.delta.get());
    assert_eq!(given, i64::try_from(shown[0]).ok(), "seen = exchanged");
}

/// The viewer confirmed and its client lags; the partner changes its offer three times and confirms. The
/// viewer's window opens again once, with the offer as it is then and the confirmation given meanwhile.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_window_shown_again_tells_the_confirmation_given_meanwhile() {
    let mut t = open_with_a_rich_partner().await;
    let mark = t.mark();
    let confirm = call(
        &pawn::ServerTradeDecideParams {
            trade_type: Some(NORMAL),
            players_count: Some(2),
        },
        &udp::MODULAR_PLAYER_CHARACTER_C,
    );
    let bunch = t.h.client.actor_calls(t.pawn, true, &[confirm]);
    t.h.send(&[bunch]);
    // The record of the confirmation is not acknowledged from here on.
    let partner = t.partner;
    for amount in [1, 2, 4] {
        t.h.instance.trade_rpc(partner, TradeRpc::Gold { amount });
        t.h.instance.tick(t.h.clock.now());
    }
    t.h.instance
        .trade_rpc(partner, TradeRpc::Decide { kind: NORMAL });
    assert!(t.trade_job().is_none(), "the first confirmation is void");
    for _ in 0..4 {
        t.h.ack();
    }
    let windows = t.calls::<pawn::ExchangeAgreeTradeClinetSendParams>(mark);
    assert_eq!(windows.len(), 1, "one window for every change");
    assert_eq!(partner_gold(&t, mark), [7]);
    let confirmed: Vec<Option<u8>> = t
        .calls::<pawn::ExchangeDecideClinetSendParams>(mark)
        .iter()
        .map(|c| c.type_value)
        .collect();
    assert_eq!(confirmed, [Some(1), Some(2)], "the own one, the partner's");
    // The viewer confirms what it sees now.
    t.decide();
    let job = t.trade_job().expect("both confirmed");
    assert_eq!(job.record.sides[1].gold.map(|g| g.delta.get()), Some(-7));
}

/// Pieces of two stacks offered in one tick into one offer slot: the owner's window is told what is left
/// of both.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_owner_is_told_what_is_left_of_every_stack_it_offered() {
    let mut t = beside_a_partner().await;
    let viewer = t.h.viewer;
    t.set_items(
        viewer,
        &[(inv(0), potions(11, 40)), (inv(2), potions(13, 9))],
        100,
    );
    t.open();
    t.h.ack();
    let mark = t.mark();
    for (slot, count) in [(0, 5), (2, 4), (0, 1)] {
        t.h.instance
            .trade_rpc(viewer, TradeRpc::Item { slot, count });
    }
    t.h.ack();
    let mut told: Vec<(i32, i32, i32)> = t
        .calls::<pawn::ClinetTradeItemSuccesOwnerParams>(mark)
        .iter()
        .map(|c| {
            let (left, offered) = (c.inv_item.as_ref().unwrap(), c.trade_item.as_ref().unwrap());
            (left.slot_number, left.amount, offered.amount)
        })
        .collect();
    told.sort_unstable();
    assert_eq!(told, [(0, 34, 10), (2, 5, 10)]);
}

/// A client that used up its calls can still give the trade up: the cancel is never skipped, while an
/// offer sent with it is.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_cancel_passes_a_client_over_its_budget() {
    let mut t = open_with_a_rich_partner().await;
    let class = &udp::MODULAR_PLAYER_CHARACTER_C;
    let burst = usize::try_from(ro_game::pace::CALLS.burst.get()).unwrap();
    let block = call(
        &pawn::SendServerTradeBLockParams {
            is_trade_block: false,
        },
        class,
    );
    for packet in vec![block; burst].chunks(40) {
        let bunch = t.h.client.actor_calls(t.pawn, true, packet);
        t.h.send(&[bunch]);
    }
    let mark = t.mark();
    let offer = call(
        &pawn::ServerTradeItemParams {
            slot: Some(1),
            count: Some(1),
        },
        class,
    );
    let cancel = call(&pawn::ServerTradeCancelParams {}, class);
    let bunch = t.h.client.actor_calls(t.pawn, true, &[offer]);
    t.h.send(&[bunch]);
    assert!(!t.viewer().inventory.is_offered(inv(1)), "skipped");
    let bunch = t.h.client.actor_calls(t.pawn, true, &[cancel]);
    t.h.send(&[bunch]);
    t.h.ack();
    assert!(t.ended_back(mark));
    assert!(!t.viewer().trading());
}
