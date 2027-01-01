//! The requests and the items the server refuses.

use super::*;

use ro_game::event::message::EventInput;
use ro_game::event::registration::{RegistrationEnd, RegistrationNotice};

/// The requests the server refuses, each answered `ClinetTradeBaslatilmadi`: a kind not served (the clan
/// dungeon window, K398 (4)), a partner whose option refuses requests, one too far, a dead one, and a second
/// request at once.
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
        trade_type: Some(ETradeType::Dungeon),
    });
    assert_eq!(not_started(&t, mark), 1, "a kind not served");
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
        // The Skill Recovery Scroll: `item_services/skill_quest/recovery_scroll.rs` proves its other checks.
        CharacterRequest::SkillTransfer,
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

/// Phase 7 Task 14 (G-P4-79): who is registered for an event neither asks for a trade nor is asked, until the
/// registration is over.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn registered_player_cannot_trade() {
    let mut t = beside_a_partner().await;
    let (viewer, partner) = (t.h.viewer, t.partner);
    for who in [viewer, partner] {
        let character = t.h.instance.player(who).unwrap().player.character;
        let registered = RegistrationNotice::Registered {
            event: "war".to_owned(),
            starts_in: 600,
            is_squad: false,
            locks_market: false,
        };
        let over = RegistrationNotice::Over(RegistrationEnd::Own);
        for notice in [registered, over] {
            let is_registered = notice.is_registered() == Some(true);
            t.h.input(InstanceInput::Event(EventInput::Registration {
                character,
                notice,
            }));
            t.h.clock.advance(Duration::from_secs(3));
            t.h.ack();
            t.ask();
            let trade = (!is_registered).then_some([viewer, partner]);
            assert_eq!(t.trade_of(viewer), trade);
        }
        t.h.instance.trade_rpc(viewer, TradeRpc::CancelWait);
        t.h.ack();
    }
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

/// Phase 4 closing audit A-9 (P9-321): a stack offer the partner could not hold beside its own pieces
/// (`inventory.stack_maximum`) is refused with `ServerTradeItemFailedClinet` and changes nothing; one piece
/// fewer is taken (vacuum guard).
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_stack_the_partner_cannot_hold_is_refused() {
    const TAKEN: i64 = 39;
    let mut t = beside_a_partner().await;
    let partner = t.partner;
    // The partner holds what fits beside the 39 the viewer offers first, and not one piece more.
    let partner_pieces =
        u32::try_from(ro_protocol::facts::INVENTORY_STACK_MAXIMUM - TAKEN).unwrap();
    t.set_items(partner, &[(inv(0), potions(21, partner_pieces))], 500);
    // So many potions pass the test's weight: only the stack maximum may refuse here.
    t.h.instance.player_mut(partner).unwrap().weight.maximum = i32::MAX;
    t.open();
    let mark = t.mark();
    t.offer(0, i32::try_from(TAKEN).unwrap());
    assert!(
        t.viewer().inventory.is_offered(inv(0)),
        "vacuum guard: the stack fits"
    );
    assert!(
        t.calls::<pawn::ServerTradeItemFailedClinetParams>(mark)
            .is_empty(),
        "vacuum guard: taken"
    );
    let mark = t.mark();
    t.offer(0, 1);
    assert_eq!(
        t.calls::<pawn::ServerTradeItemFailedClinetParams>(mark)
            .len(),
        1,
        "one piece above the stack maximum"
    );
    t.partner(TradeRpc::Decide { kind: NORMAL });
    t.decide();
    let job = t
        .trade_job()
        .expect("the offer as it was before the refusal");
    let given: u32 = job.record.sides[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            ItemOpRecord::SetAmount { from, to, .. } => u32::try_from(from - to).ok(),
            _ => None,
        })
        .sum();
    assert_eq!(i64::from(given), TAKEN, "the refused piece is not offered");
}

/// Phase 4 closing audit A-9 (P9-321): with every offer slot taken (`udp.trade.offer_slots`) one more item
/// is not answered at all, as the official body does, and is not held.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_item_beyond_the_offer_slots_is_not_answered() {
    use ro_game::trade::offer::OFFER_SLOTS;
    let mut t = beside_a_partner().await;
    let slots = u16::try_from(OFFER_SLOTS).unwrap();
    let held: Vec<(SlotRef, ItemInstance)> = (0..=slots)
        .map(|n| (inv(n), sword(30 + i64::from(n))))
        .collect();
    let viewer = t.h.viewer;
    t.set_items(viewer, &held, 100);
    t.open();
    for n in 0..slots {
        t.offer(i32::from(n), 1);
    }
    t.h.ack();
    assert!(
        (0..slots).all(|n| t.viewer().inventory.is_offered(inv(n))),
        "vacuum guard: every offer slot is taken"
    );
    let mark = t.mark();
    t.offer(i32::from(slots), 1);
    t.h.ack();
    assert!(
        t.calls::<pawn::ServerTradeItemFailedClinetParams>(mark)
            .is_empty(),
        "no refusal"
    );
    assert!(
        t.calls::<pawn::ClinetTradeItemSuccesOwnerParams>(mark)
            .is_empty(),
        "no offer"
    );
    assert!(!t.viewer().inventory.is_offered(inv(slots)), "not held");
}

/// Phase 4 closing audit A-9 (P9-321): the two item numbers the official body refuses
/// (`udp.trade.refused_item_a`, `_b`) may not be offered, whatever else the item is; another number may.
#[test]
fn the_two_refused_item_numbers_are_not_offered() {
    use ro_game::trade::offer::OfferRefusal;
    use ro_game::trade::{Offer, Refusal, may_not_be_traded};
    let content = content();
    // The definition only answers whether the item stacks; the refusal is the item number's.
    let def = content.items.get(SWORD).unwrap();
    for number in [
        ro_protocol::facts::UDP_TRADE_REFUSED_ITEM_A,
        ro_protocol::facts::UDP_TRADE_REFUSED_ITEM_B,
    ] {
        let held = ItemInstance {
            item: ItemId(i32::try_from(number).unwrap()),
            ..sword(30)
        };
        assert_eq!(may_not_be_traded(&held), Some(Refusal::Item), "{number}");
        let mut offer = Offer::default();
        assert_eq!(
            offer.add_item(inv(0), &held, def, 1, 0),
            Err(OfferRefusal::Item(Refusal::Item)),
            "{number}"
        );
        assert!(offer.is_empty(), "{number}: nothing offered");
    }
    let mut offer = Offer::default();
    assert_eq!(may_not_be_traded(&sword(30)), None, "vacuum guard");
    assert_eq!(offer.add_item(inv(0), &sword(30), def, 1, 0), Ok(0));
}

/// Phase 4 closing audit A-9 (P9-321): gold beyond the balance beside what is offered already is refused
/// (`TradeRecvGoldChangeSuccesClinet` with `udp.trade.side.refused` and 0) and holds nothing more; the rest
/// of the balance is taken.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn gold_beyond_the_balance_is_refused() {
    use ro_game::trade::wire::SIDE_REFUSED;
    let mut t = beside_a_partner().await;
    let gold = |t: &mut Trade, amount: u64| {
        t.rpc(&pawn::ServerTradeGoldParams {
            new_exchange_gold: Some(amount),
        });
    };
    let refused = |t: &Trade, mark| {
        t.calls::<pawn::TradeRecvGoldChangeSuccesClinetParams>(mark)
            .iter()
            .filter(|c| {
                c.type_value.unwrap_or(0) == SIDE_REFUSED && c.new_exchange_gold.unwrap_or(0) == 0
            })
            .count()
    };
    t.open();
    let mark = t.mark();
    gold(&mut t, 60);
    assert_eq!(refused(&t, mark), 0, "vacuum guard: 60 of 100 taken");
    assert_eq!(t.viewer().inventory.reserve().gold_out, 60);
    let mark = t.mark();
    gold(&mut t, 41);
    assert_eq!(refused(&t, mark), 1, "60 and 41 pass the balance of 100");
    assert_eq!(
        t.viewer().inventory.reserve().gold_out,
        60,
        "nothing more held"
    );
    let mark = t.mark();
    gold(&mut t, 40);
    assert_eq!(refused(&t, mark), 0, "the whole balance is taken");
    assert_eq!(t.viewer().inventory.reserve().gold_out, 100);
}

/// Phase 4 closing audit A-9 (P9-321): an offer's gold never passes the carry cap, even beside a balance
/// above it, and an amount of 0 is no offer.
#[test]
fn gold_above_the_cap_or_zero_is_refused() {
    use ro_game::trade::Offer;
    use ro_game::trade::offer::OfferRefusal;
    let cap = CAP.0;
    let above = u64::try_from(cap).unwrap() + 1;
    let mut offer = Offer::default();
    assert_eq!(offer.add_gold(above, cap + 1, cap), Err(OfferRefusal::Gold));
    assert_eq!(offer.add_gold(0, cap, cap), Err(OfferRefusal::Gold));
    assert_eq!(offer.gold(), 0, "nothing offered");
    assert_eq!(
        offer.add_gold(u64::try_from(cap).unwrap(), cap + 1, cap),
        Ok(()),
        "vacuum guard: the cap itself is taken"
    );
    assert_eq!(
        offer.add_gold(1, cap + 1, cap),
        Err(OfferRefusal::Gold),
        "one more passes it"
    );
    assert_eq!(offer.gold(), cap);
}
