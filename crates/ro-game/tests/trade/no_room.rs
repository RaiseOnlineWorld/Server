//! A confirmed trade that one side has no room for (Phase 4 closing audit A-8, P9-305): the gold passes the
//! receiver's carry cap, or the items pass its maximum weight or its free slots. The trade ends with the
//! no-room text (`udp.trade.text.no_room`), both windows get everything back and nothing is written.
//! Each case runs beside the same trade one unit smaller, which fits and is written (vacuum guard).

use super::*;

/// The texts of the refusal lines the viewer heard since the last drain.
async fn texts(t: &mut Trade) -> Vec<String> {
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
        .collect()
}

/// What both confirmations of the open window did.
struct Confirmed {
    /// The viewer heard the no-room text.
    no_room: bool,
    /// The viewer's window closed with everything given back.
    back: bool,
    /// The Exchange's job, if one was queued.
    job: Option<TradeJob>,
}

/// The partner, then the viewer, confirms the open window.
async fn confirm(t: &mut Trade) -> Confirmed {
    t.h.tcp.drain().await;
    let mark = t.mark();
    t.partner(TradeRpc::Decide { kind: NORMAL });
    t.decide();
    t.h.ack();
    let job = t.trade_job();
    let no_room = texts(t)
        .await
        .iter()
        .any(|text| text == ro_protocol::facts::UDP_TRADE_TEXT_NO_ROOM);
    Confirmed {
        no_room,
        back: t.ended_back(mark),
        job,
    }
}

/// The trade ended for no room: the text, the window back, no job, nothing held and nothing changed.
fn assert_ended_for_no_room(t: &Trade, confirmed: &Confirmed, gold: (Gold, Gold), case: &str) {
    assert!(confirmed.no_room, "{case}: the no-room text");
    assert!(confirmed.back, "{case}: the window gives everything back");
    assert!(confirmed.job.is_none(), "{case}: nothing is written");
    assert!(
        !t.viewer().trading() && !t.partner_player().trading(),
        "{case}"
    );
    for player in [t.viewer(), t.partner_player()] {
        assert!(!player.inventory.has_locks(), "{case}: nothing held");
        assert_eq!(
            player.inventory.reserve(),
            ro_game::item::Reserve::default(),
            "{case}: nothing reserved"
        );
    }
    assert_eq!(
        (t.viewer().gold, t.partner_player().gold),
        gold,
        "{case}: no gold moved"
    );
}

/// The vacuum guard: the same trade one unit smaller is written, without the no-room text.
fn assert_written(confirmed: &Confirmed, case: &str) {
    assert!(confirmed.job.is_some(), "vacuum guard ({case}): it fits");
    assert!(!confirmed.no_room, "vacuum guard ({case}): no text");
}

/// 50 gold to a partner whose balance would pass the carry cap by one.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_trade_whose_gold_passes_the_receivers_cap_ends_for_no_room() {
    const OFFERED: i64 = 50;
    for (partner_gold, fits) in [(CAP.0 - OFFERED + 1, false), (CAP.0 - OFFERED, true)] {
        let mut t = beside_a_partner().await;
        let partner = t.partner;
        t.set_items(partner, &[(inv(0), potions(21, 10))], partner_gold);
        t.open();
        t.rpc(&pawn::ServerTradeGoldParams {
            new_exchange_gold: Some(u64::try_from(OFFERED).unwrap()),
        });
        assert_eq!(
            t.viewer().inventory.reserve().gold_out,
            OFFERED,
            "vacuum guard: the gold is offered"
        );
        let confirmed = confirm(&mut t).await;
        if fits {
            assert_written(&confirmed, "gold at the cap");
            continue;
        }
        assert_ended_for_no_room(
            &t,
            &confirmed,
            (Gold(100), Gold(partner_gold)),
            "gold above the cap",
        );
    }
}

/// The sword (weight 30) to a partner whose potions weigh 480 of its 500, or 470.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_trade_whose_items_pass_the_receivers_weight_ends_for_no_room() {
    for (held, fits) in [(240, false), (235, true)] {
        let mut t = beside_a_partner().await;
        let partner = t.partner;
        t.set_items(partner, &[(inv(0), potions(21, held))], 500);
        t.open();
        t.offer(1, 1);
        assert!(
            t.viewer().inventory.is_offered(inv(1)),
            "vacuum guard: offered"
        );
        let confirmed = confirm(&mut t).await;
        if fits {
            assert_written(&confirmed, "weight at the maximum");
            continue;
        }
        assert_ended_for_no_room(
            &t,
            &confirmed,
            (Gold(100), Gold(500)),
            "weight above the maximum",
        );
        assert_eq!(
            t.viewer().inventory.get(inv(1)).unwrap().serial,
            ItemSerial(12),
            "the sword stays"
        );
        assert_eq!(
            t.partner_player().inventory.get(inv(0)).unwrap().amount,
            held
        );
    }
}

/// The sword to a partner whose every inventory slot is taken, or all but one.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_trade_whose_items_pass_the_receivers_slots_ends_for_no_room() {
    let slots = Container::Inventory.slot_count();
    for (filled, fits) in [(slots, false), (slots - 1, true)] {
        let mut t = beside_a_partner().await;
        // One potion a slot: light enough that only the slots refuse.
        let held: Vec<(SlotRef, ItemInstance)> = (0..filled)
            .map(|n| (inv(n), potions(100 + i64::from(n), 1)))
            .collect();
        let partner = t.partner;
        t.set_items(partner, &held, 500);
        t.open();
        t.offer(1, 1);
        assert!(
            t.viewer().inventory.is_offered(inv(1)),
            "vacuum guard: offered"
        );
        let confirmed = confirm(&mut t).await;
        if fits {
            assert_written(&confirmed, "one slot free");
            continue;
        }
        assert_ended_for_no_room(&t, &confirmed, (Gold(100), Gold(500)), "no slot free");
        assert_eq!(
            t.viewer().inventory.get(inv(1)).unwrap().serial,
            ItemSerial(12),
            "the sword stays"
        );
        assert_eq!(
            t.partner_player()
                .inventory
                .iter(Container::Inventory)
                .count(),
            usize::from(slots)
        );
    }
}
