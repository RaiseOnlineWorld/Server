//! The whole flow and the swap trick over the wire.

use super::*;

/// The whole flow: request, window, offers both ways, a confirmation the client sent before it had the
/// partner's last change (ignored), both confirmations, one job with both sides, the commit carried out.
// covers: rpc:ModularPlayerCharacter_C.SendServerTradeTarget rpc:ModularPlayerCharacter_C.ExchangeAgreeTradeClinetSend
// covers: rpc:ModularPlayerCharacter_C.ServerTradeItem rpc:ModularPlayerCharacter_C.ClinetTradeItemSuccesOwner
// covers: rpc:ModularPlayerCharacter_C.ServerTradeItemFailedClinet rpc:ModularPlayerCharacter_C.ServerTradeDecide
// covers: rpc:ModularPlayerCharacter_C.ExchangeDecideClinetSend rpc:ModularPlayerCharacter_C.ClinetTradeItemlerVerildi
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_trade_opens_offers_confirms_and_commits_both_sides_at_once() {
    let mut t = beside_a_partner().await;
    let mark = t.mark();
    t.open();
    let opened = t.calls::<pawn::ExchangeAgreeTradeClinetSendParams>(mark);
    assert_eq!(opened[0].target_trader, Some(t.partner_pawn.clone()));
    assert!(t.viewer().trading() && t.partner_player().trading());
    // The sword, then more potions than the viewer holds.
    let mark = t.mark();
    t.offer(1, 1);
    assert_eq!(
        t.calls::<pawn::ClinetTradeItemSuccesOwnerParams>(mark)
            .len(),
        1
    );
    t.offer(0, 41);
    assert_eq!(
        t.calls::<pawn::ServerTradeItemFailedClinetParams>(mark)
            .len(),
        1
    );
    assert!(t.viewer().inventory.is_offered(inv(1)));
    // The partner offers 50 gold; the client loses that packet and confirms meanwhile: ignored.
    t.h.instance
        .trade_rpc(t.partner, TradeRpc::Gold { amount: 50 });
    t.h.instance.tick(t.h.clock.now());
    while t.h.out.try_recv().is_ok() {}
    let mark = t.mark();
    t.decide();
    t.h.instance
        .trade_rpc(t.partner, TradeRpc::Decide { kind: NORMAL });
    t.h.ack();
    assert!(
        t.trade_job().is_none(),
        "a confirmation of an older window is not one"
    );
    // The resend arrives; the viewer sees 50 gold offered and confirms again.
    for _ in 0..100 {
        if !t
            .calls::<pawn::TradeRecvGoldChangeSuccesClinetParams>(mark)
            .is_empty()
        {
            break;
        }
        t.h.clock.advance(Duration::from_millis(50));
        t.h.ack();
    }
    let gold = t.calls::<pawn::TradeRecvGoldChangeSuccesClinetParams>(mark);
    assert_eq!(gold.last().unwrap().type_value, Some(2));
    assert_eq!(gold.last().unwrap().new_exchange_gold, Some(50));
    let mark = t.mark();
    t.decide();
    let job = t.trade_job().expect("one job writes both sides");
    let [own, theirs] = &job.record.sides;
    assert_eq!(own.character, t.viewer().character);
    assert_eq!(own.gold.map(|g| g.delta.get()), Some(50));
    assert_eq!(theirs.gold.map(|g| g.delta.get()), Some(-50));
    assert!(
        own.ops
            .iter()
            .any(|op| matches!(op, ItemOpRecord::Delete { serial: 12, .. }))
    );
    assert!(
        theirs
            .ops
            .iter()
            .any(|op| matches!(op, ItemOpRecord::Create { item, .. } if item.serial == 12)),
        "the sword keeps its serial"
    );
    assert_eq!(
        t.calls::<pawn::ExchangeDecideClinetSendParams>(mark)[0].type_value,
        Some(1)
    );
    job.done.send(Ok(())).unwrap();
    let mark = t.mark();
    t.h.ack();
    let ended = t.calls::<pawn::ClinetTradeItemlerVerildiParams>(mark);
    assert_eq!(ended.len(), 1);
    assert!(!ended[0].is_back);
    assert_eq!(t.viewer().gold, Gold(150));
    assert_eq!(t.partner_player().gold, Gold(450));
    assert!(t.viewer().inventory.get(inv(1)).is_none());
    assert!(
        t.partner_player()
            .inventory
            .all()
            .any(|e| e.item.serial == ItemSerial(12))
    );
    assert!(!t.viewer().trading() && !t.partner_player().trading());
    assert!(!t.viewer().inventory.has_locks());
}

/// The swap trick: after the partner confirmed, the viewer changes its offer; both confirmations are
/// taken back, the window opens again with both offers, and the partner's old confirmation commits nothing.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_change_after_a_confirmation_shows_the_window_again() {
    let mut t = beside_a_partner().await;
    t.open();
    t.offer(1, 1);
    let mark = t.mark();
    t.partner(TradeRpc::Decide { kind: NORMAL });
    assert_eq!(
        t.calls::<pawn::ExchangeDecideClinetSendParams>(mark)[0].type_value,
        Some(2)
    );
    let mark = t.mark();
    t.offer(0, 5);
    assert_eq!(
        t.calls::<pawn::ExchangeAgreeTradeClinetSendParams>(mark)
            .len(),
        1,
        "the window again"
    );
    assert!(
        t.calls::<pawn::ClinetTradeItemSuccesOwnerParams>(mark)
            .len()
            >= 2,
        "both offered items again"
    );
    t.decide();
    assert!(
        t.trade_job().is_none(),
        "the partner's confirmation was taken back"
    );
    t.partner(TradeRpc::Decide { kind: NORMAL });
    let job = t.trade_job().expect("both confirmed the new offers");
    let given: u32 = job.record.sides[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            ItemOpRecord::SetAmount { from, to, .. } => u32::try_from(from - to).ok(),
            _ => None,
        })
        .sum();
    assert_eq!(given, 5, "the five potions go with the sword");
}

/// Review M-3: the same gold both ways and no item moves nothing: the trade ends as cancelled, without the
/// no-room text and without a job.
// covers: rpc:ModularPlayerCharacter_C.ServerTradeGold
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_same_gold_both_ways_ends_as_cancelled() {
    let mut t = beside_a_partner().await;
    t.open();
    t.rpc(&pawn::ServerTradeGoldParams {
        new_exchange_gold: Some(50),
    });
    t.partner(TradeRpc::Gold { amount: 50 });
    t.h.tcp.drain().await;
    let mark = t.mark();
    t.partner(TradeRpc::Decide { kind: NORMAL });
    t.decide();
    t.h.ack();
    assert!(t.ended_back(mark), "vacuum guard: the window closed");
    assert!(t.trade_job().is_none(), "nothing to write");
    let texts: Vec<String> =
        t.h.tcp
            .drain()
            .await
            .into_iter()
            .filter_map(|msg| match msg {
                ro_protocol::TcpMessage::WriteLogFromServer(line) => {
                    line.log_text.to_str().ok().map(str::to_owned)
                }
                _ => None,
            })
            .collect();
    assert!(texts.is_empty(), "no refusal text: {texts:?}");
    assert_eq!(
        (t.viewer().gold, t.partner_player().gold),
        (Gold(100), Gold(500))
    );
}

/// Review M-6: a new serial the source draws that a player of the instance holds is drawn again, as for
/// every other transaction; the trade goes on.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_new_serial_a_player_holds_is_drawn_again() {
    let mut t = beside_a_partner().await;
    // The source's next serials (it starts at 5000) are held by a third player.
    let holder = t.holder_of(&[(inv(0), sword(5_000)), (inv(1), sword(5_001))]);
    assert!(t.h.instance.player(holder).is_some(), "vacuum guard");
    // The partner holds no potion: the five make a new stack.
    let partner = t.partner;
    t.set_items(partner, &[], 500);
    t.open();
    t.offer(0, 5);
    t.partner(TradeRpc::Decide { kind: NORMAL });
    t.decide();
    let job = t.trade_job().expect("the trade is not refused");
    let new: Vec<i64> = job.record.sides[1]
        .ops
        .iter()
        .filter_map(|op| match op {
            ItemOpRecord::Create { item, .. } => Some(item.serial),
            _ => None,
        })
        .collect();
    assert_eq!(new.len(), 1, "vacuum guard: one new stack");
    assert!(new[0] > 5_001, "drawn again: {new:?}");
}
