//! The requests and the items the server refuses.

use super::*;

/// The requests the server refuses, each answered `ClinetTradeBaslatilmadi`: another kind than Normal, a
/// partner whose option refuses requests, one too far, a dead one, and a second request at once.
// covers: rpc:ModularPlayerCharacter_C.ClinetTradeBaslatilmadi
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_refused_request_is_answered_not_started() {
    let mut t = beside_a_partner().await;
    let not_started = |t: &Trade, mark| t.calls::<pawn::ClinetTradeBaslatilmadiParams>(mark).len();
    let wait = |t: &mut Trade| {
        t.h.clock.advance(Duration::from_secs(3));
        t.h.ack();
    };
    let mark = t.mark();
    t.rpc(&pawn::SendServerTradeTargetParams {
        trade_target_player: Some(t.partner_pawn.clone()),
        trade_type: Some(ETradeType::PvP),
    });
    assert_eq!(not_started(&t, mark), 1, "another kind");
    wait(&mut t);
    t.partner(TradeRpc::Block { blocked: true });
    let mark = t.mark();
    t.ask();
    assert_eq!(not_started(&t, mark), 1, "blocked");
    t.partner(TradeRpc::Block { blocked: false });
    wait(&mut t);
    let far = VIEWER + Vec3::new(1000.0, 0.0, 0.0);
    t.h.move_to(t.partner, far);
    let mark = t.mark();
    t.ask();
    assert_eq!(not_started(&t, mark), 1, "1000 cm away");
    t.h.move_to(t.partner, VIEWER + Vec3::new(200.0, 0.0, 0.0));
    wait(&mut t);
    t.h.instance.player_mut(t.partner).unwrap().activity.posture = PlayerResHpType::PlayerUserDead;
    let mark = t.mark();
    t.ask();
    assert_eq!(not_started(&t, mark), 1, "dead");
    t.h.instance.player_mut(t.partner).unwrap().activity.posture =
        PlayerResHpType::PlayerUserStanding;
    wait(&mut t);
    let mark = t.mark();
    t.ask();
    t.ask();
    assert_eq!(not_started(&t, mark), 1, "a second request at once");
    assert!(!t.viewer().trading(), "the question is open, no window");
}

/// What may not be offered (`ServerTradeItem_Impl` and the task's rulings): bound, soulbound, protected,
/// sealed, not-for-trade, an item of the test shop, a timed or rented one. Each is answered
/// `ServerTradeItemFailedClinet` and holds nothing.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_untradeable_item_is_refused() {
    let mut t = beside_a_partner().await;
    let flagged = |flag: ItemFlag| ItemInstance { flag, ..sword(30) };
    let mut refused = vec![
        flagged(ItemFlag::ItemFlagBound),
        flagged(ItemFlag::ItemFlagSoulbound),
        flagged(ItemFlag::ItemFlagNotTrade),
        flagged(ItemFlag::ItemFlagSealed),
        flagged(ItemFlag::try_from(100u8).unwrap()),
        ItemInstance {
            is_test_shop_item: true,
            ..sword(30)
        },
        flagged(ItemFlag::ItemFlagRented),
    ];
    refused.push(ItemInstance {
        expires_at: Some(jiff::Timestamp::from_second(2_000_000_000).unwrap()),
        ..sword(30)
    });
    t.open();
    for held in refused {
        let viewer = t.h.viewer;
        t.h.instance.player_mut(viewer).unwrap().inventory = {
            let mut inventory = Inventory::new();
            inventory.place(inv(5), held, false).unwrap();
            inventory
        };
        let mark = t.mark();
        t.offer(5, 1);
        assert_eq!(
            t.calls::<pawn::ServerTradeItemFailedClinetParams>(mark)
                .len(),
            1,
            "{held:?}"
        );
        assert!(!t.viewer().inventory.is_offered(inv(5)), "{held:?}");
    }
}

/// Phase 4 Task 13 review M-5: a slot a trade offer holds is not registered as a mount or pet: the
/// registration's lock check covers the trade's offers (`Inventory::is_locked`).
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_offered_slot_is_not_registered() {
    use ro_game::animal::{RegisterRefusal, plan_registration};
    let mut t = beside_a_partner().await;
    t.open();
    let at = jiff::Timestamp::UNIX_EPOCH;
    let registration = |t: &Trade| plan_registration(t.viewer(), 1, SWORD.0, &t.content, at);
    assert_eq!(
        registration(&t),
        Err(RegisterRefusal::NotAnAnimal(SWORD)),
        "vacuum guard: past the lock check"
    );
    t.offer(1, 1);
    assert!(
        t.viewer().inventory.is_offered(inv(1)),
        "vacuum guard: offered"
    );
    assert_eq!(registration(&t), Err(RegisterRefusal::Locked));
}

/// Phase 4 Task 27 review M3: an awakening asked for while a trade window is open is refused before any
/// check of its row (the service gate: a trading player is busy), with the refusal line and no job.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_awakening_during_a_trade_is_refused() {
    use ro_game::item::service::ServiceRpc;
    let mut t = beside_a_partner().await;
    t.open();
    assert!(t.viewer().trading(), "vacuum guard: the viewer trades");
    t.h.tcp.drain().await;
    let viewer = t.h.viewer;
    t.h.instance
        .service_request(viewer, ServiceRpc::AwakeUpgrade);
    t.h.ack();
    let jobs: Vec<PersistJob> = std::iter::from_fn(|| t.jobs.try_recv().ok()).collect();
    assert!(
        !jobs.iter().any(|job| matches!(job, PersistJob::ItemTxn(_))),
        "no item transaction: {jobs:?}"
    );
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
    assert_eq!(
        texts,
        [ro_game::awake::refusal_text(
            ro_game::awake::AwakeRefusal::Busy
        )]
    );
}

/// Phase 4 Task 34: no character service starts while a trade window is open, the free one neither.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_character_service_during_a_trade_is_refused() {
    use ro_game::character_service::CharacterRequest;
    use ro_game::item::service::ServiceRpc;
    use ro_protocol::rpcs::mmo_player_controller_c::ServerExchangePremiumCouponParams;
    let mut t = beside_a_partner().await;
    t.open();
    assert!(t.viewer().trading(), "vacuum guard: the viewer trades");
    let before = (t.viewer().name.clone(), t.viewer().class);
    let viewer = t.h.viewer;
    for request in [
        CharacterRequest::Name(Some("Newname".to_owned())),
        CharacterRequest::JobIndex(3),
        CharacterRequest::Coupon(ServerExchangePremiumCouponParams {
            item_id: Some(810_410_100),
            itemslot: Some(0),
        }),
    ] {
        t.h.instance
            .service_request(viewer, ServiceRpc::Character(request));
    }
    t.h.ack();
    let jobs: Vec<PersistJob> = std::iter::from_fn(|| t.jobs.try_recv().ok()).collect();
    assert!(
        !jobs.iter().any(|job| matches!(job, PersistJob::ItemTxn(_))),
        "no item transaction: {jobs:?}"
    );
    assert_eq!((t.viewer().name.clone(), t.viewer().class), before);
}

/// An offer of a slot outside the inventory is refused like any other and is a violation; the client names
/// no such slot.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_offer_of_a_slot_outside_the_inventory_is_a_violation() {
    let mut t = beside_a_partner().await;
    t.open();
    t.offer(5, 1);
    assert_eq!(t.violations("malformed_packet"), 0.0, "an empty slot");
    let mark = t.mark();
    for (n, slot) in [-1, 32, i32::MAX].into_iter().enumerate() {
        t.offer(slot, 1);
        let expected = u32::try_from(n + 1).unwrap();
        assert_eq!(t.violations("malformed_packet"), f64::from(expected));
    }
    let refused = t.calls::<pawn::ServerTradeItemFailedClinetParams>(mark);
    assert_eq!(refused.len(), 3);
}
