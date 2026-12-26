//! Gate costs on the wire, and the test shop.

use super::*;

// ---------------------------------------------------------------- gate costs on the wire

fn gate_request(destination_index: u8) -> ro_protocol::TcpMessage {
    ro_protocol::TcpMessage::GateTeleportRequest(ro_protocol::tcp::GateTeleportRequest {
        destination_index,
        gate_guid: ro_protocol::text::AnsiString::from_bytes(common::GATE_GUID.as_bytes().to_vec()),
    })
}

/// The test gate's OrcCamp entry: a destination in the player's own zone (`common::GATE_MENU`).
const TO_ORC_CAMP: u8 = 1;

/// The test gate's LunaskarKingdom entry: a destination in another zone (`common::GATE_MENU`).
const TO_LUNASKAR: u8 = 0;

#[tokio::test]
async fn an_npc_serves_nobody_whose_zone_transfer_is_under_way() {
    // Task 23 review I-2: the interaction gate itself refuses a player whose zone transfer is under
    // way, for every NPC function, so nothing an NPC does lowers its gold between the gate's cost
    // check and the charge at World's answer.
    let mut s = shop().await;
    s.set(&[(0, stack(1, POTION, 5))], Gold(5 * common::GATE_COST));
    let merchant = NpcActorRef(s.npc(MERCHANT));
    let check = |s: &Shop| {
        gate(
            s.instance_player(),
            &merchant,
            NpcFunction::Shop,
            &s.h.instance.view(),
            &s.content.mechanics,
        )
    };
    assert!(check(&s).is_ok());
    s.h.send_tcp(gate_request(TO_LUNASKAR));
    s.h.tick();
    assert!(s.instance_player().transfer_pending(), "World was asked");
    assert_eq!(check(&s), Err(InteractionRefusal::Busy));
    // On the wire: both shop sides answer busy (112), nothing is planned, the gold stays.
    let mark = s.mark();
    s.buy(&[(POTION, 1)]);
    s.sell(&[(POTION, 0, 1)]);
    assert_eq!(s.buying_errors(mark), [BuyingErrorCode::BuyerBusy]);
    assert_eq!(s.selling_errors(mark), [SellingErrorCode::SellerBusy]);
    s.no_job();
    assert_eq!(s.gold(), 5 * common::GATE_COST);
    assert_eq!(s.state(), [(0, POTION.0, 5)]);
}

// covers: rpc:ModularPlayerCharacter_C.Client_GateTeleportCostError
#[tokio::test]
async fn gate_without_gold_sends_the_cost_error_and_does_not_travel() {
    let mut s = shop().await;
    s.set(&[], Gold(common::GATE_COST - 1));
    let at = s.player().unit.position;
    let mark = s.mark();
    s.h.send_tcp(gate_request(TO_ORC_CAMP));
    s.h.tick();
    let errors = s.calls::<pawn::ClientGateTeleportCostErrorParams>(mark);
    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors[0].final_cost,
        Some(i32::try_from(common::GATE_COST).unwrap()),
        "the destination's TeleportCost, unchanged (K122)"
    );
    assert_eq!(s.player().unit.position, at);
    assert_eq!(s.gold(), common::GATE_COST - 1);
    s.no_job();
}

#[tokio::test]
async fn gate_cost_is_deducted_once() {
    let mut s = shop().await;
    s.set(&[], Gold(5 * common::GATE_COST));
    let at = s.player().unit.position;
    let mark = s.mark();
    s.h.send_tcp(gate_request(TO_ORC_CAMP));
    s.h.tick();
    assert_ne!(s.player().unit.position, at, "teleported");
    // One Consume of the cost, applied at once and written behind (D-1), one gold record.
    let job = s.next_job();
    assert_eq!(
        job.record.gold.map(|g| g.delta.get()),
        Some(-common::GATE_COST)
    );
    job.done.send(Ok(())).unwrap();
    s.no_job();
    assert_eq!(s.gold(), 4 * common::GATE_COST);
    let cost = common::GATE_COST.unsigned_abs();
    assert_eq!(s.gold_changes(mark), [(1, cost, 4 * cost)]);
    s.h.tick();
    s.no_job();
    assert_eq!(s.gold(), 4 * common::GATE_COST, "never twice");
}

// ---------------------------------------------------------------- the test shop

// covers: rpc:SocialSystemComponent_C.Server_GetFreeShop rpc:SocialSystemComponent_C.Client_GetFreeShop
// covers: rpc:SocialSystemComponent_C.Server_TestShopGiveRewardItem
#[tokio::test]
async fn closed_test_shop_refuses_and_records() {
    // Open (K55's default): the shop says so and gives a list-1000 item, marked (K59).
    let mut s = shop().await;
    let mark = s.mark();
    s.social_rpc(&social::ServerGetFreeShopParams {});
    assert_eq!(s.free_shop_answers(mark), [true]);
    s.social_rpc(&social::ServerTestShopGiveRewardItemParams {
        item_id: Some(TEST_CAPE.0),
        i_reward_count: Some(1),
    });
    let job = s.next_job();
    let given = job
        .record
        .ops
        .iter()
        .find_map(|op| match op {
            ro_db::ItemOpRecord::Create { item, .. } => Some(item.clone()),
            _ => None,
        })
        .unwrap();
    assert!(given.is_test_shop_item);
    assert_eq!(
        given.item_flag,
        i16::from(u8::from(ItemFlag::ItemFlagNotTrademerchant))
    );
    let reasons: Vec<i16> = job
        .record
        .log
        .iter()
        .map(|row| match row {
            ro_db::EconomyLogEntry::Item { reason, .. }
            | ro_db::EconomyLogEntry::Gold { reason, .. }
            | ro_db::EconomyLogEntry::Currency { reason, .. } => reason.get(),
        })
        .collect();
    assert_eq!(
        reasons,
        [i16::from(u8::from(EGiveItemType::FreeShopReward))]
    );
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(s.state(), [(0, TEST_CAPE.0, 1)]);
    // More than the row's pieces, and an item outside list 1000: refused and recorded.
    s.social_rpc(&social::ServerTestShopGiveRewardItemParams {
        item_id: Some(TEST_CAPE.0),
        i_reward_count: Some(4),
    });
    s.social_rpc(&social::ServerTestShopGiveRewardItemParams {
        item_id: Some(POTION.0),
        i_reward_count: Some(1),
    });
    s.no_job();
    assert_eq!(s.violations("malformed_packet"), 1.0);
    assert_eq!(s.violations("unexpected_message"), 1.0);

    // Closed: the shop says so and refuses and records every give.
    let mut s = shop_with(false).await;
    let mark = s.mark();
    s.social_rpc(&social::ServerGetFreeShopParams {});
    assert_eq!(s.free_shop_answers(mark), [false]);
    s.social_rpc(&social::ServerTestShopGiveRewardItemParams {
        item_id: Some(TEST_CAPE.0),
        i_reward_count: Some(1),
    });
    s.no_job();
    assert!(s.state().is_empty());
    assert_eq!(s.violations("unexpected_message"), 1.0);
}

/// Final review B m-6: a valid test-shop give is refused while the player is busy (its last give
/// waits for its commit) and within `GIVE_INTERVAL` of its last give; nothing is queued for it, so
/// one client cannot fill the writer with gives.
#[tokio::test]
async fn test_shop_gives_wait_for_the_last_one_and_the_interval() {
    let mut s = shop().await;
    let give = social::ServerTestShopGiveRewardItemParams {
        item_id: Some(TEST_CAPE.0),
        i_reward_count: Some(1),
    };
    s.social_rpc(&give);
    let job = s.next_job();
    // Busy: the first give waits for its commit.
    s.social_rpc(&give);
    s.no_job();
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(s.state(), [(0, TEST_CAPE.0, 1)]);
    // Committed, but within the interval of the last give.
    s.social_rpc(&give);
    s.no_job();
    // After the interval: given again (the cape stacks, so the slot holds two).
    s.h.clock.advance(ro_game::shop::test_shop::GIVE_INTERVAL);
    s.social_rpc(&give);
    s.commit();
    assert_eq!(
        s.state(),
        [(0, TEST_CAPE.0, 2)],
        "vacuum guard: a give after the interval lands"
    );
}

#[test]
fn a_test_shop_give_is_an_exchange_with_the_test_shop() {
    let (player, content) = lone_player(&[], Gold(0));
    let txn = ro_game::shop::test_shop::give(&player, TEST_CAPE.0, 3, true, &content).unwrap();
    assert_eq!(txn.counterpart(), Counterpart::TestShop);
    assert_eq!(txn.gold_delta(), 0);
    assert_eq!(
        ro_game::shop::test_shop::give(&player, TEST_CAPE.0, 3, false, &content),
        Err(ShopRefusal::TestShopClosed)
    );
}

/// The admin command closes the shop in a running instance and opens it again (G-P3-57).
#[tokio::test]
async fn the_test_shop_closes_in_every_instance() {
    let mut s = shop().await;
    let give = social::ServerTestShopGiveRewardItemParams {
        item_id: Some(TEST_CAPE.0),
        i_reward_count: Some(1),
    };
    let answer = |s: &mut Shop| {
        let mark = s.mark();
        s.social_rpc(&social::ServerGetFreeShopParams {});
        s.free_shop_answers(mark)
    };
    assert_eq!(answer(&mut s), [true], "vacuum guard: open at the start");
    s.h.input(ro_game::instance::InstanceInput::TestShop { is_open: false });
    assert_eq!(answer(&mut s), [false]);
    s.social_rpc(&give);
    s.no_job();
    assert!(s.state().is_empty());
    s.h.input(ro_game::instance::InstanceInput::TestShop { is_open: true });
    assert_eq!(answer(&mut s), [true]);
    s.social_rpc(&give);
    let _given = s.next_job();
}
