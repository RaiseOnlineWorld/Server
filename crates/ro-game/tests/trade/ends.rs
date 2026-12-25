//! The ends of a trade before its Exchange, and after it.

use super::*;

/// An open window ends, everything given back and nothing held, when the partner walks 1000 cm away,
/// dies, leaves, starts a zone transfer, opens a stall, gathers or turns enemy (another nation in a zone
/// where the nations fight; Phase 4 closing audit A-10, P9-322); an unanswered question ends after its
/// time with `ExchangeCancelClinetSend(3)`.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_trade_ends_when_a_side_cannot_go_on() {
    for end in [
        "walks away",
        "dies",
        "leaves",
        "a zone transfer",
        "a stall",
        "gathering",
        "enemy nations",
    ] {
        let mut t = beside_a_partner().await;
        t.open();
        t.offer(1, 1);
        assert!(
            t.viewer().inventory.is_offered(inv(1)),
            "{end}: vacuum guard"
        );
        let mark = t.mark();
        match end {
            "walks away" => t.h.move_to(t.partner, VIEWER + Vec3::new(1000.0, 0.0, 0.0)),
            "dies" => {
                t.h.instance.player_mut(t.partner).unwrap().activity.posture =
                    PlayerResHpType::PlayerUserDead;
            }
            "a zone transfer" => {
                let points = vec![ro_game::teleport::town::TownPoint {
                    center: VIEWER,
                    radius_cm: 0.0,
                }];
                let at = t.h.clock.now();
                t.h.instance
                    .apply(&mut vec![ro_game::effect::Effect::StartTransfer {
                        unit: ro_game::unit::UnitRef::Player(t.partner),
                        zone: ZoneId(common::DORION + 1),
                        points,
                        at,
                        cost: Gold(0),
                        is_gm_order: false,
                    }]);
                assert!(
                    t.h.instance.player(t.partner).unwrap().transfer_pending(),
                    "vacuum guard: the transfer is under way"
                );
            }
            "a stall" => {
                t.h.instance
                    .player_mut(t.partner)
                    .unwrap()
                    .activity
                    .merchant = ro_protocol::enums::MerchantState::MerchantStateSelling;
            }
            "gathering" => {
                t.h.instance.player_mut(t.partner).unwrap().activity.posture =
                    PlayerResHpType::PlayerUserIsMining;
            }
            "enemy nations" => {
                use ro_content::Nation;
                // The test zone (`common::dorion`) lets the two nations fight, not one nation.
                let enemy = if t.viewer().nation == Nation::Karus {
                    Nation::Elmorad
                } else {
                    Nation::Karus
                };
                t.h.instance.player_mut(t.partner).unwrap().nation = enemy;
            }
            _ => {
                let character = t.partner_player().character;
                t.h.inbound
                    .try_send(InstanceInput::PlayerLeave {
                        character,
                        admission: t.partner_admission,
                        reason: ro_game::instance::LeaveReason::Disconnected,
                    })
                    .unwrap();
            }
        }
        t.h.ack();
        t.h.ack();
        assert!(t.ended_back(mark), "{end}");
        assert!(!t.viewer().trading(), "{end}");
        assert!(!t.viewer().inventory.has_locks(), "{end}");
        assert_eq!(
            t.viewer().inventory.get(inv(1)).unwrap().serial,
            ItemSerial(12)
        );
        t.decide();
        assert!(t.trade_job().is_none(), "{end}: nothing is written");
    }
    let mut t = beside_a_partner().await;
    let mark = t.mark();
    t.ask();
    for _ in 0..31 {
        t.h.clock.advance(Duration::from_secs(1));
        t.h.ack();
    }
    let cancelled = t.calls::<pawn::ExchangeCancelClinetSendParams>(mark);
    assert_eq!(cancelled.len(), 1);
    assert_eq!(cancelled[0].type_value, Some(3));
}

/// Review M-1: the partner leaves while the Exchange waits, at its deadline, and the database refuses a new
/// serial of the trade. The retry cannot run without the partner: the viewer's window ends, nothing held.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_retry_whose_partner_left_ends_the_window() {
    let mut t = beside_a_partner().await;
    // The partner holds no potion: the five make a new stack.
    let partner = t.partner;
    t.set_items(partner, &[], 500);
    t.open();
    t.offer(0, 5);
    t.partner(TradeRpc::Gold { amount: 10 });
    t.partner(TradeRpc::Decide { kind: NORMAL });
    t.decide();
    let job = t.trade_job().expect("vacuum guard: the Exchange waits");
    let new = job.record.sides[1]
        .ops
        .iter()
        .find_map(|op| match op {
            ItemOpRecord::Create { item, .. } => Some(item.serial),
            _ => None,
        })
        .expect("vacuum guard: the partner receives a new stack");
    let character = t.partner_player().character;
    t.h.inbound
        .try_send(InstanceInput::PlayerLeave {
            character,
            admission: t.partner_admission,
            reason: ro_game::instance::LeaveReason::Disconnected,
        })
        .unwrap();
    for _ in 0..4 {
        t.h.clock.advance(Duration::from_secs(1));
        t.h.ack();
    }
    assert!(
        t.h.instance.player(t.partner).is_none(),
        "vacuum guard: the partner left at the deadline"
    );
    let mark = t.mark();
    job.done
        .send(Err(ItemTxnFailure::SerialTaken(ItemSerial(new))))
        .unwrap();
    t.h.ack();
    assert!(t.ended_back(mark), "the window ends");
    assert!(!t.viewer().trading());
    assert!(!t.viewer().inventory.has_locks(), "nothing held");
    assert_eq!(
        t.viewer().inventory.reserve(),
        ro_game::item::Reserve::default()
    );
    assert_eq!(t.viewer().inventory.get(inv(0)).unwrap().amount, 40);
}

/// The purchase of a sword by `who`, which waits for its commit (as a pick-up of a pet or a removal of an
/// ended item does beside an open window): its job, unanswered.
fn waiting_exchange(t: &mut Trade, who: PlayerId) -> ro_game::persist::ItemTxnJob {
    use ro_game::item::{
        Counterpart, EconomyReason, Exchange, NewItem, Receive, TxnAction, TxnId, TxnRequest, plan,
    };
    let player = &t.h.instance.player(who).unwrap().player;
    let txn = plan(
        &player.inventory,
        player.gold,
        &t.content.items,
        &t.h.instance.txn_limits(who).unwrap(),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Exchange(Exchange {
                receive: vec![Receive::New(NewItem::plain(SWORD, 1, 100))],
                give: Vec::new(),
                gold_delta: 0,
                reason: EconomyReason::ItemGain(ro_protocol::enums::EGiveItemType::MonsterDrop),
                counterpart: Counterpart::Ground,
            }),
        },
    )
    .unwrap();
    t.h.instance
        .apply(&mut vec![ro_game::effect::Effect::ItemTxn {
            player: who,
            txn,
        }]);
    loop {
        if let PersistJob::ItemTxn(job) = t.jobs.try_recv().expect("the exchange's job") {
            return job;
        }
    }
}

/// Final review M-4: an exchange that touches no offered slot (a pick-up of a pet, an ended item) ends no
/// open window, whichever side it is of and whatever its answer; the trade can be confirmed beside it.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_exchange_beside_the_offers_leaves_the_window_open() {
    for of_viewer in [true, false] {
        for answer in [Ok(()), Err(ItemTxnFailure::Conflict)] {
            let mut t = beside_a_partner().await;
            t.open();
            t.offer(1, 1);
            let who = if of_viewer { t.h.viewer } else { t.partner };
            let mark = t.mark();
            let job = waiting_exchange(&mut t, who);
            for _ in 0..3 {
                t.h.ack();
            }
            let waits = t.h.instance.player(who).unwrap().player.has_pending_txn();
            assert!(waits, "vacuum guard: the exchange waits");
            assert!(!t.ended_back(mark), "{of_viewer} {answer:?}");
            assert!(t.viewer().trading() && t.partner_player().trading());
            assert!(t.viewer().inventory.is_offered(inv(1)));
            // Confirmed beside it: the trade starts, its sword and the waiting one take slots of their own.
            t.partner(TradeRpc::Decide { kind: NORMAL });
            t.decide();
            let trade = t.trade_job().expect("the trade starts beside it");
            job.done.send(answer).unwrap();
            t.h.ack();
            trade.done.send(Ok(())).unwrap();
            t.h.ack();
            let swords = |p: &ro_game::player::Player| {
                p.inventory
                    .iter(Container::Inventory)
                    .filter(|(_, item)| item.item == SWORD)
                    .count()
            };
            let extra = usize::from(answer.is_ok());
            assert_eq!(
                (swords(t.viewer()), swords(t.partner_player())),
                if of_viewer {
                    (extra, 1)
                } else {
                    (0, 1 + extra)
                }
            );
            assert!(!t.viewer().inventory.has_locks());
            assert!(!t.partner_player().inventory.has_locks());
        }
    }
}

/// The question itself still needs two players with nothing under way.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn no_trade_is_asked_or_agreed_beside_a_waiting_exchange() {
    for agrees in [true, false] {
        let mut t = beside_a_partner().await;
        let viewer = t.h.viewer;
        let _job = if agrees {
            t.ask();
            let partner = t.partner;
            waiting_exchange(&mut t, partner)
        } else {
            waiting_exchange(&mut t, viewer)
        };
        if agrees {
            t.partner(TradeRpc::Agree { kind: NORMAL });
        } else {
            t.ask();
        }
        assert!(!t.viewer().trading() && !t.partner_player().trading());
        assert_eq!(t.trade_of(viewer), None);
    }
}
