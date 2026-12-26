//! A web shop order sent into the game (Phase 4 Task 28, K204 (4)): `ServerSendWebShop(ID, HASH,
//! SECRET)` on the controller, checked against the player's account and session, delivered by one
//! Exchange after its commit; refused with a chat line and nothing queued otherwise. The anti-dupe
//! steps: the same order sent twice at once, a refused commit, a send that waits for its commit.

use ro_content::{CashShopItem, CashShopLimits, CashShopProduct, CashShopProductId, Nation};
use ro_db::ItemTxnRecord;
use ro_game::cash_shop::WaitingOrder;
use ro_game::cash_shop::token::{KEY_BYTES, ShopKey};
use ro_game::item::ItemTxnFailure;
use ro_protocol::FString;
use ro_protocol::enums::{CashShopCategory, CashShopCurrency};
use ro_protocol::rpcs::mmo_player_controller_c as pc;

use super::*;

const POTIONS: i32 = 54;
const ELMORAD_SWORD: i32 = 60;
/// Potions that stay bound for two days, and a row whose hours pass the last second the wire carries.
const BOUND_POTIONS: i32 = 61;
const BOUND_FOREVER: i32 = 62;
const BOUND_HOURS: u32 = 48;
/// Potions that are never traded: bound for two days, or not at all.
const UNTRADED_POTIONS: i32 = 63;
const NEVER_BOUND: i32 = 64;
/// Potions that are never sold either, and ones that the bank does not take.
const NEVER_SOLD: i32 = 65;
const NEVER_BANKED: i32 = 66;
const ORDER: i64 = 41;

pub fn key() -> ShopKey {
    ShopKey::new([3; KEY_BYTES])
}

fn product(id: i32, item: ItemId, count: u32, limits: CashShopLimits) -> CashShopProduct {
    CashShopProduct {
        id: CashShopProductId(id),
        name: format!("product {id}"),
        description: String::new(),
        price: 500,
        currency: CashShopCurrency::RiseCash,
        old_price: None,
        stock: None,
        limits,
        is_on_sale: true,
        is_giftable: true,
        sort_order: 0,
        categories: vec![(CashShopCategory::General, 0)],
        images: Vec::new(),
        items: vec![CashShopItem {
            item,
            count,
            use_count: None,
            duration_hours: Some(720),
            bound_hours: 0,
            is_tradable: true,
            is_sellable: true,
            is_bankable: true,
        }],
        premiums: Vec::new(),
    }
}

pub fn potions_product() -> CashShopProduct {
    product(POTIONS, POTION, 5, CashShopLimits::default())
}

/// The products with a binding or a limit of the trade.
pub fn bound_products() -> [CashShopProduct; 4] {
    [
        (BOUND_POTIONS, BOUND_HOURS, true),
        (BOUND_FOREVER, u32::MAX, true),
        (UNTRADED_POTIONS, BOUND_HOURS, false),
        (NEVER_BOUND, 0, false),
    ]
    .map(|(id, bound_hours, is_tradable)| {
        let mut bound = product(id, POTION, 5, CashShopLimits::default());
        bound.items[0].bound_hours = bound_hours;
        bound.items[0].is_tradable = is_tradable;
        bound.items[0].duration_hours = None;
        bound
    })
}

pub fn elmorad_sword_product() -> CashShopProduct {
    product(
        ELMORAD_SWORD,
        SWORD,
        1,
        CashShopLimits {
            nation: Some(Nation::Elmorad),
            ..CashShopLimits::default()
        },
    )
}

/// What the page is told since `mark` (`ClinetSendWebShop`): the order, the text and the code.
fn page_answers(b: &Bank, mark: usize) -> Vec<(Option<i32>, String, Option<i32>)> {
    b.h.controller_calls_since::<pc::ClinetSendWebShopParams>(mark)
        .into_iter()
        .map(|p| {
            let text = p.web_shop.unwrap().to_text().unwrap();
            (p.id, text, p.code)
        })
        .collect()
}

/// The recorded delivery (2026-12-22): `ClientReceiveLoot` per piece, then `ClinetSendWebShop` with the
/// request's number and its text unchanged and the code 0 (a zero is not sent); no chat line and no
/// whole inventory.
// covers: rpc:MMOPlayerController_C.ClinetSendWebShop
#[tokio::test]
async fn a_delivery_is_told_by_its_pieces_and_the_answer_to_the_page() {
    let mut b = at_the_bank().await;
    let mut rpc = send(&b, ORDER, POTIONS);
    // The text goes back as it came, not as the number it was read as.
    rpc.web_shop = Some(FString::new("054"));
    let mark = b.mark();
    controller_rpc(&mut b, &rpc);
    assert!(
        page_answers(&b, mark).is_empty(),
        "nothing before the commit"
    );
    b.h.tcp.drain().await;
    b.answer(Ok(()));
    b.h.ack();
    let loot = b.calls::<pawn::ClientReceiveLootParams>(mark);
    let pieces: Vec<_> = loot
        .iter()
        .map(|l| {
            let item = l.new_item.as_ref().unwrap();
            (item.item_num, item.amount, item.slot_number, l.picket)
        })
        .collect();
    assert_eq!(pieces, [(POTION.0, 5, 0, false)]);
    assert!(b.calls::<pawn::UpdateInventoryParams>(mark).is_empty());
    assert_eq!(page_answers(&b, mark), [(Some(41), "054".to_owned(), None)]);
    let msgs = b.h.tcp.drain().await;
    assert!(
        !msgs
            .iter()
            .any(|m| matches!(m, TcpMessage::WriteLogFromServer(_))),
        "{msgs:?}"
    );
}

/// A refusal the official page knows is answered with its code (the page's `withdrawStatus`: 11 not in the
/// game or not alive, 12 the inventory is full, 13 too heavy); any other refusal has no known code and
/// sends none.
#[tokio::test]
async fn a_refused_send_tells_the_page_the_official_code() {
    let code = |b: &Bank, mark| {
        page_answers(b, mark)
            .into_iter()
            .map(|(id, _, code)| {
                assert_eq!(id, Some(41));
                code
            })
            .collect::<Vec<_>>()
    };
    let mut b = at_the_bank().await;
    let full: Vec<(SlotRef, ItemInstance)> = (0..Container::Inventory.slot_count())
        .map(|i| (inv(i), arrows(10_000 + i64::from(i), MAX_STACK)))
        .collect();
    b.set_items(&full);
    let rpc = send(&b, ORDER, POTIONS);
    let mark = b.mark();
    controller_rpc(&mut b, &rpc);
    b.h.ack();
    assert_eq!(code(&b, mark), [Some(12)], "full");

    b.set_items(&[]);
    let maximum = b.player().weight.maximum;
    b.player_mut().weight.maximum = 0;
    let mark = b.mark();
    controller_rpc(&mut b, &rpc);
    b.h.ack();
    assert_eq!(code(&b, mark), [Some(13)], "too heavy");
    b.player_mut().weight.maximum = maximum;

    let posture = b.player().activity.posture;
    b.player_mut().activity.posture = ro_protocol::enums::PlayerResHpType::PlayerUserDead;
    let mark = b.mark();
    controller_rpc(&mut b, &rpc);
    b.h.ack();
    assert_eq!(code(&b, mark), [Some(11)], "dead");
    b.player_mut().activity.posture = posture;

    let foreign = send(&b, ORDER, ELMORAD_SWORD);
    let forged = pc::ServerSendWebShopParams {
        crc_web_shop: Some(FString::new(&"0".repeat(64))),
        ..rpc.clone()
    };
    for rpc in [&foreign, &forged] {
        let mark = b.mark();
        controller_rpc(&mut b, rpc);
        b.h.ack();
        assert!(code(&b, mark).is_empty(), "no known code");
        b.no_job();
    }
    // Vacuum guard: the same send is delivered now.
    controller_rpc(&mut b, &rpc);
    b.answer(Ok(()));
}

/// The slot 0 of the inventory: flag and end of the binding in memory, and the same two of its record.
fn binding(b: &Bank) -> [(u8, i32); 2] {
    let held = b.player().inventory.get(inv(0)).unwrap();
    let record = b.player().slot_record(inv(0)).unwrap();
    [
        (u8::from(held.flag), held.remaining_rental_time),
        (record.flag, record.remaining_rental_time),
    ]
}

/// What [`binding`] gives for a piece bound (`flag`) until `end`: the record names the end in the server's
/// local time, 3 hours ahead (docs/phase-4/wire-times.md); 0 is no end.
fn bound_form(flag: ItemFlag, end: i32) -> [(u8, i32); 2] {
    let told = if end == 0 { 0 } else { end + 3 * 3600 };
    [(u8::from(flag), end), (u8::from(flag), told)]
}

/// The potions of slot 0, bound (`flag`) until `ends_in` seconds from now.
fn bound_until(b: &mut Bank, flag: ItemFlag, ends_in: i64) -> i32 {
    let end = i32::try_from(b.now().as_second() + ends_in).unwrap();
    let mut held = potions(1, 5);
    held.flag = flag;
    held.remaining_rental_time = end;
    b.set_items(&[(inv(0), held)]);
    end
}

/// K249: a piece with `bound_hours` is delivered bound (flag 5) with the end of its binding, the
/// delivery's second plus the hours, in memory, in the stored row and on the wire; it cannot be traded. A
/// piece without them is free.
#[tokio::test]
async fn a_bound_piece_is_delivered_bound_until_its_hours_have_passed() {
    let mut b = at_the_bank().await;
    let end = i32::try_from(b.now().as_second() + i64::from(BOUND_HOURS) * 3600).unwrap();
    let rpc = send(&b, ORDER, BOUND_POTIONS);
    let mark = b.mark();
    controller_rpc(&mut b, &rpc);
    let record = b.answer(Ok(()));
    b.h.ack();
    let [ro_db::ItemOpRecord::Create { item, .. }] = record.ops.as_slice() else {
        panic!("{:?}", record.ops);
    };
    assert_eq!((item.item_flag, item.remaining_rental_time), (5, end));
    assert_eq!(binding(&b), bound_form(ItemFlag::ItemFlagBound, end));
    let loot = b.calls::<pawn::ClientReceiveLootParams>(mark);
    let told = loot[0].new_item.as_ref().unwrap();
    assert_eq!(
        (told.b_flag, told.remaining_rental_time),
        (5, end + 3 * 3600)
    );
    let held = b.player().inventory.get(inv(0)).unwrap();
    assert_eq!(
        ro_game::trade::may_not_be_traded(held),
        Some(ro_game::trade::Refusal::Flag(ItemFlag::ItemFlagBound))
    );

    let mut b = at_the_bank().await;
    let rpc = send(&b, ORDER, POTIONS);
    controller_rpc(&mut b, &rpc);
    b.answer(Ok(()));
    assert_eq!(binding(&b), [(0, 0); 2]);
}

/// Two products that are never traded nor sold; the bank takes the first alone.
pub fn unsold_products() -> [CashShopProduct; 2] {
    [(NEVER_SOLD, true), (NEVER_BANKED, false)].map(|(id, is_bankable)| {
        let mut unsold = product(id, POTION, 5, CashShopLimits::default());
        unsold.items[0].is_tradable = false;
        unsold.items[0].is_sellable = false;
        unsold.items[0].is_bankable = is_bankable;
        unsold.items[0].duration_hours = None;
        unsold
    })
}

/// K255 (1): a piece that is never sold has the client's flag 10 for good, one that the bank refuses as well
/// 21. No time opens either, a trade takes neither and the bank only the first.
#[tokio::test]
async fn a_piece_that_is_never_sold_stays_closed() {
    for (product, flag, banked) in [
        (NEVER_SOLD, ItemFlag::ItemFlagNotTrademerchant, true),
        (NEVER_BANKED, ItemFlag::ItemFlagNotTrademerchantbank, false),
    ] {
        let mut b = at_the_bank().await;
        let rpc = send(&b, ORDER, product);
        controller_rpc(&mut b, &rpc);
        b.answer(Ok(()));
        b.pass(std::time::Duration::from_secs(3));
        assert_eq!(binding(&b), [(u8::from(flag), 0); 2]);
        let held = b.player().inventory.get(inv(0)).unwrap();
        assert_eq!(
            ro_game::trade::may_not_be_traded(held),
            Some(ro_game::trade::Refusal::Flag(flag))
        );
        let said = b.ask((DEPOSIT, 0, 0, 5)).await;
        if banked {
            assert!(said.is_empty(), "{said:?}");
            b.answer(Ok(()));
            assert_eq!(b.state()[0].0, Container::Bank);
        } else {
            assert_eq!(said, ["Item Bad slot!"]);
            b.no_job();
        }
    }
}

/// K252 (1): a piece that is never traded is delivered closed for a trade and a stall (flag 10) with its
/// end, and without hours open for a stall only (flag 6) at once. No player gets it by a trade.
#[tokio::test]
async fn a_piece_that_is_never_traded_is_delivered_so() {
    for (product, hours, flag) in [
        (
            UNTRADED_POTIONS,
            BOUND_HOURS,
            ItemFlag::ItemFlagNotTrademerchant,
        ),
        (NEVER_BOUND, 0, ItemFlag::ItemFlagNotTrade),
    ] {
        let mut b = at_the_bank().await;
        let end = match hours {
            0 => 0,
            hours => i32::try_from(b.now().as_second() + i64::from(hours) * 3600).unwrap(),
        };
        let rpc = send(&b, ORDER, product);
        controller_rpc(&mut b, &rpc);
        b.answer(Ok(()));
        assert_eq!(binding(&b), bound_form(flag, end));
        let held = b.player().inventory.get(inv(0)).unwrap();
        assert_eq!(
            ro_game::trade::may_not_be_traded(held),
            Some(ro_game::trade::Refusal::Flag(flag))
        );
    }
}

/// Hours that pass the last second the wire carries deliver nothing; the order waits.
#[tokio::test]
async fn a_binding_beyond_the_clock_is_refused() {
    let mut b = at_the_bank().await;
    let rpc = send(&b, ORDER, BOUND_FOREVER);
    controller_rpc(&mut b, &rpc);
    b.no_job();
    assert!(b.state().is_empty());
    let said = texts(&b.h.tcp.drain().await);
    assert_eq!(said, ["Web shop: the order could not be sent."]);
}

/// The piece is free in the second its end names: open flag, no end, tradable. It stays where it is,
/// nothing is written and nothing is sent; a protected piece stays protected.
#[tokio::test]
async fn a_piece_whose_binding_ended_is_free_and_stays() {
    for (bound, free) in [
        (ItemFlag::ItemFlagBound, ItemFlag::ItemFlagNone),
        (ItemFlag::ItemFlagSealedBound, ItemFlag::ItemFlagSealedNone),
        // K252 (1): a player's stall opens for it, a trade never.
        (
            ItemFlag::ItemFlagNotTrademerchant,
            ItemFlag::ItemFlagNotTrade,
        ),
        (
            ItemFlag::ItemFlagSealedNotTrademerchant,
            ItemFlag::ItemFlagSealedNotTrade,
        ),
    ] {
        let mut b = at_the_bank().await;
        let end = bound_until(&mut b, bound, 3);
        b.pass(std::time::Duration::from_secs(2));
        assert_eq!(
            binding(&b),
            bound_form(bound, end),
            "vacuum guard: a second before"
        );
        let mark = b.mark();
        b.pass(std::time::Duration::from_secs(2));
        assert_eq!(binding(&b), [(u8::from(free), 0); 2]);
        assert_eq!(b.state().len(), 1, "not deleted");
        b.no_job();
        assert!(b.calls::<pawn::UpdateInventoryParams>(mark).is_empty());
        let held = b.player().inventory.get(inv(0)).unwrap();
        assert_eq!(
            ro_game::trade::may_not_be_traded(held).is_none(),
            free == ItemFlag::ItemFlagNone
        );
    }
}

/// A slot a pending exchange holds keeps its binding until the exchange is over; then it is free.
#[tokio::test]
async fn a_held_slot_is_freed_after_its_exchange() {
    let mut b = at_the_bank().await;
    let end = bound_until(&mut b, ItemFlag::ItemFlagBound, 2);
    assert!(b.ask((DEPOSIT, 0, 0, 5)).await.is_empty());
    let job = b.next_job();
    b.pass(std::time::Duration::from_secs(3));
    assert_eq!(binding(&b)[0], (5, end), "vacuum guard: held");
    job.done.send(Err(ItemTxnFailure::Conflict)).unwrap();
    b.pass(std::time::Duration::from_secs(2));
    assert_eq!(binding(&b), [(0, 0); 2]);
}

/// A binding that ended while its owner was away is gone at the entry, before the first list is written; any
/// other flag with an old value stays as it is.
#[tokio::test]
async fn a_binding_that_ended_offline_is_gone_at_the_entry() {
    let mut b = at_the_bank().await;
    let content = content();
    let now_s = b.now().as_second();
    bound_until(&mut b, ItemFlag::ItemFlagBound, -10);
    b.player_mut().recalc_at_entry(&content, now_s).unwrap();
    assert_eq!(binding(&b), [(0, 0); 2]);
    let end = bound_until(&mut b, ItemFlag::ItemFlagSoulbound, -10);
    b.player_mut().recalc_at_entry(&content, now_s).unwrap();
    assert_eq!(binding(&b), [(12, end); 2]);
}

/// A delivery the database refuses is told with the line of a refused send (review M-6); the page has no
/// code for it.
#[tokio::test]
async fn a_delivery_refused_at_its_commit_is_told() {
    let mut b = at_the_bank().await;
    let rpc = send(&b, ORDER, POTIONS);
    let mark = b.mark();
    controller_rpc(&mut b, &rpc);
    b.h.tcp.drain().await;
    b.answer(Err(ItemTxnFailure::Conflict));
    b.h.ack();
    let said = texts(&b.h.tcp.drain().await);
    assert_eq!(said, ["Web shop: the order could not be sent."]);
    assert!(page_answers(&b, mark).is_empty());
    assert!(b.state().is_empty());
}

/// The send of `order` of `product` with the token of the player's own session.
fn send(b: &Bank, order: i64, product: i32) -> pc::ServerSendWebShopParams {
    send_piece(b, order, product, None)
}

/// The send of `order`, which holds the free piece `reward` of the premium `product`.
fn send_piece(
    b: &Bank,
    order: i64,
    product: i32,
    reward: Option<ItemId>,
) -> pc::ServerSendWebShopParams {
    let player = b.player();
    let waiting = WaitingOrder {
        order,
        product: CashShopProductId(product),
        reward,
    };
    let session = player.session.session_key.as_str();
    let secret = key().secret(&waiting, player.account, session).unwrap();
    pc::ServerSendWebShopParams {
        id: Some(i32::try_from(order).unwrap()),
        web_shop: Some(FString::new(&waiting.hash())),
        crc_web_shop: Some(FString::new(&secret)),
    }
}

/// The send of `order` with the text `hash` the page wrote, signed for the player's account and session.
fn signed(b: &Bank, order: i64, hash: &str) -> pc::ServerSendWebShopParams {
    let player = b.player();
    let secret = key()
        .secret_of(
            order,
            hash,
            player.account,
            player.session.session_key.as_str(),
        )
        .unwrap();
    pc::ServerSendWebShopParams {
        id: Some(i32::try_from(order).unwrap()),
        web_shop: Some(FString::new(hash)),
        crc_web_shop: Some(FString::new(&secret)),
    }
}

fn controller_rpc<R: Rpc>(b: &mut Bank, rpc: &R) {
    let channel = b.h.pc_channel();
    let bunch =
        b.h.client
            .actor_calls(channel, true, &[call(rpc, &udp::MMO_PLAYER_CONTROLLER_C)]);
    b.h.send(&[bunch]);
}

// covers: rpc:MMOPlayerController_C.ServerSendWebShop
#[tokio::test]
async fn a_sent_order_is_delivered_after_its_commit_and_marks_the_order() {
    let mut b = at_the_bank().await;
    b.set_items(&[(inv(0), sword(1))]);
    let rpc = send(&b, ORDER, POTIONS);
    controller_rpc(&mut b, &rpc);
    assert_eq!(
        b.state(),
        [(Container::Inventory, 0, 1, SWORD.0, 1)],
        "nothing before the commit"
    );
    let record = b.answer(Ok(()));
    let Some(ro_db::ShopOrderWrite::Deliver(order)) = record.shop_order.as_deref() else {
        panic!("a delivery: {:?}", record.shop_order);
    };
    assert_eq!(
        (order.order, order.product, order.account),
        (ORDER, POTIONS, b.player().account.0)
    );
    assert!(order.premiums.is_none());
    let shop = record.counterpart.unwrap();
    assert_eq!((shop.kind, shop.id), (7, Some(i64::from(POTIONS))));
    assert_eq!(record.gold, None);
    let rows: Vec<(i32, i32, i16)> = record
        .log
        .iter()
        .map(|e| match e {
            ro_db::EconomyLogEntry::Item {
                item_id,
                amount,
                reason,
                ..
            } => (*item_id, amount.get(), reason.get()),
            other => panic!("only item rows: {other:?}"),
        })
        .collect();
    // EGiveItemType::ShopingMall (8).
    assert_eq!(rows, [(POTION.0, 5, 8)]);
    let state = b.state();
    assert_eq!(state.len(), 2);
    assert!(
        state.contains(&(Container::Inventory, 1, 5_000, POTION.0, 5)),
        "{state:?}"
    );
    let potions = b.player().inventory.get(inv(1)).unwrap();
    assert_eq!(
        potions.expires_at,
        Some(b.now() + jiff::SignedDuration::from_hours(720))
    );
}

/// Phase 8 Task 12 (G-P4-182): the send gives what the order was sold with, not what the product gives
/// now, and the client cannot change that text.
#[tokio::test]
async fn an_order_gives_what_was_sold() {
    let mut b = at_the_bank().await;
    let player = b.player();
    let sold = format!("{POTIONS};i{},2,-,-,0,111", POTION.0);
    let secret = key()
        .secret_of(
            ORDER,
            &sold,
            player.account,
            player.session.session_key.as_str(),
        )
        .unwrap();
    let rpc = |hash: &str| pc::ServerSendWebShopParams {
        id: Some(i32::try_from(ORDER).unwrap()),
        web_shop: Some(FString::new(hash)),
        crc_web_shop: Some(FString::new(&secret)),
    };
    for forged in [
        format!("{POTIONS};i{},200,-,-,0,111", POTION.0),
        format!("{POTIONS};i{},2,-,-,168,011", POTION.0),
        POTIONS.to_string(),
    ] {
        controller_rpc(&mut b, &rpc(&forged));
        b.no_job();
    }
    assert_eq!(b.violations("unexpected_message"), 3.0);
    controller_rpc(&mut b, &rpc(&sold));
    b.answer(Ok(()));
    let state = b.state();
    assert_eq!(state.len(), 1);
    assert_eq!(
        (state[0].3, state[0].4),
        (POTION.0, 2),
        "the product gives 5"
    );
    let potions = b.player().inventory.get(inv(0)).unwrap();
    assert_eq!(potions.expires_at, None, "the product's would end");
}

/// Phase 8 Task 12 (G-P4-182, Phase 4 review m-4): a free piece whose item has left the premium since the purchase
/// is delivered from the line its order keeps, with the binding and limits that line was sold with (K374 (2)), and
/// gives no premium. The same order without lines is looked up in the product as it is now, finds no such piece and
/// waits; it is no forgery.
#[tokio::test]
async fn a_waiting_free_piece_is_delivered_after_its_item_left_the_premium() {
    let mut b = at_the_bank().await;
    // Vacuum guard: the premium still has free pieces, and arrows are not among them any more.
    let premium = b
        .content
        .cash_shop
        .get(CashShopProductId(XP_PREMIUM))
        .unwrap();
    assert!(!premium.items.is_empty());
    assert!(
        premium.items.iter().all(|row| row.item != ARROW),
        "{premium:?}"
    );
    let plain = signed(&b, ORDER, &format!("{XP_PREMIUM}/{}", ARROW.0));
    controller_rpc(&mut b, &plain);
    b.no_job();
    assert!(b.state().is_empty());
    assert_eq!(b.violations("unexpected_message"), 0.0);
    // Sold bound for a week and never traded: flag 10 until the week has passed.
    let end = i32::try_from(b.now().as_second() + i64::from(PIECE_BOUND_HOURS) * 3600).unwrap();
    let kept = signed(
        &b,
        ORDER,
        &format!(
            "{XP_PREMIUM}/{0};i{0},3,-,-,{PIECE_BOUND_HOURS},011",
            ARROW.0
        ),
    );
    controller_rpc(&mut b, &kept);
    let record = b.answer(Ok(()));
    let delivery = delivery_of(&record);
    assert_eq!((delivery.order, delivery.reward), (ORDER, Some(ARROW.0)));
    assert!(delivery.premiums.is_none());
    let state = b.state();
    assert_eq!(state.len(), 1, "{state:?}");
    assert_eq!((state[0].3, state[0].4), (ARROW.0, 3));
    assert_eq!(
        binding(&b),
        bound_form(ItemFlag::ItemFlagNotTrademerchant, end)
    );
    assert!(b.player().premiums.entries().is_empty());
    assert_eq!(b.violations("unexpected_message"), 0.0);
}

/// K374 (2): an order is delivered with the binding and limits it was sold with, not with what its product's row
/// says at the delivery. Potions sold open from a product that binds them now are delivered free; potions sold
/// bound and never traded from a product that is open now are delivered so.
#[tokio::test]
async fn a_changed_product_still_delivers_by_the_orders_own_rules() {
    let end =
        |b: &Bank| i32::try_from(b.now().as_second() + i64::from(BOUND_HOURS) * 3600).unwrap();
    for (product, rules, sold_bound) in [
        (BOUND_POTIONS, "0,111".to_owned(), false),
        (POTIONS, format!("{BOUND_HOURS},011"), true),
    ] {
        let mut b = at_the_bank().await;
        // Vacuum guard: the product's row now differs from what the order was sold with.
        let row = b
            .content
            .cash_shop
            .get(CashShopProductId(product))
            .unwrap()
            .items[0];
        assert_eq!(
            (row.bound_hours, row.is_tradable),
            if sold_bound {
                (0, true)
            } else {
                (BOUND_HOURS, true)
            },
            "{product}"
        );
        let hash = format!("{product};i{},5,-,-,{rules}", POTION.0);
        let rpc = signed(&b, ORDER, &hash);
        controller_rpc(&mut b, &rpc);
        let record = b.answer(Ok(()));
        let [ro_db::ItemOpRecord::Create { item, .. }] = record.ops.as_slice() else {
            panic!("{:?}", record.ops);
        };
        let expected = if sold_bound {
            bound_form(ItemFlag::ItemFlagNotTrademerchant, end(&b))
        } else {
            [(0, 0); 2]
        };
        assert_eq!(
            (i32::from(item.item_flag), item.remaining_rental_time),
            (i32::from(expected[0].0), expected[0].1),
            "{product}"
        );
        assert_eq!(binding(&b), expected, "{product}");
        let held = b.player().inventory.get(inv(0)).unwrap();
        assert_eq!(
            ro_game::trade::may_not_be_traded(held),
            sold_bound.then_some(ro_game::trade::Refusal::Flag(
                ItemFlag::ItemFlagNotTrademerchant
            )),
            "{product}"
        );
    }
}

#[tokio::test]
async fn a_forged_or_foreign_token_is_refused_with_nothing_queued() {
    let mut b = at_the_bank().await;
    let good = send(&b, ORDER, POTIONS);
    let forged = [
        pc::ServerSendWebShopParams {
            id: Some(42),
            ..good.clone()
        },
        pc::ServerSendWebShopParams {
            web_shop: Some(FString::new("55")),
            ..good.clone()
        },
        pc::ServerSendWebShopParams {
            crc_web_shop: Some(FString::new(&"0".repeat(64))),
            ..good.clone()
        },
        pc::ServerSendWebShopParams {
            web_shop: Some(FString::new("x")),
            ..good.clone()
        },
        pc::ServerSendWebShopParams {
            id: Some(-41),
            ..good.clone()
        },
    ];
    // Vacuum guard: every forged form is tried (an empty send is ignored quietly instead).
    assert_eq!(forged.len(), 5);
    for rpc in &forged {
        controller_rpc(&mut b, rpc);
        b.no_job();
        assert!(b.state().is_empty(), "{rpc:?}");
        let said = texts(&b.h.tcp.drain().await);
        assert_eq!(said, ["Web shop: the order could not be sent."], "{rpc:?}");
    }
    assert_eq!(b.violations("unexpected_message"), 5.0);
}

#[tokio::test]
async fn no_room_or_another_nation_refuses_the_send_and_the_order_waits() {
    let mut b = at_the_bank().await;
    let rpc = send(&b, ORDER, ELMORAD_SWORD);
    controller_rpc(&mut b, &rpc);
    b.no_job();
    let said = texts(&b.h.tcp.drain().await);
    assert_eq!(
        said,
        ["Web shop: this character cannot use the product. Send it with another character."]
    );
    // A full inventory: no slot for the potions.
    let full: Vec<(SlotRef, ItemInstance)> = (0..Container::Inventory.slot_count())
        .map(|i| (inv(i), arrows(10_000 + i64::from(i), MAX_STACK)))
        .collect();
    b.set_items(&full);
    let rpc = send(&b, ORDER, POTIONS);
    controller_rpc(&mut b, &rpc);
    b.no_job();
    let said = texts(&b.h.tcp.drain().await);
    assert_eq!(
        said,
        ["Web shop: your inventory has no room for this order. It waits in your orders box."]
    );
}

#[tokio::test]
async fn the_same_order_sent_twice_is_delivered_once() {
    let mut b = at_the_bank().await;
    let rpc = send(&b, ORDER, POTIONS);
    controller_rpc(&mut b, &rpc);
    b.h.tcp.drain().await;
    // A second send while the first waits for its commit: the player is busy, refused at once.
    controller_rpc(&mut b, &rpc);
    let said = texts(&b.h.tcp.drain().await);
    assert_eq!(
        said,
        ["Web shop: the order cannot be sent now. Try again in a moment."]
    );
    let first = b.next_job();
    b.no_job();
    first.done.send(Ok(())).unwrap();
    b.h.tick();
    // A send after the delivery: the database delivers an order once and refuses it.
    controller_rpc(&mut b, &rpc);
    b.answer(Err(ItemTxnFailure::Conflict));
    let potions: u32 = b
        .state()
        .iter()
        .filter(|held| held.3 == POTION.0)
        .map(|held| held.4)
        .sum();
    assert_eq!(potions, 5);
}

#[tokio::test]
async fn a_refused_commit_gives_nothing_and_the_order_can_be_sent_again() {
    let mut b = at_the_bank().await;
    let rpc = send(&b, ORDER, POTIONS);
    controller_rpc(&mut b, &rpc);
    b.answer(Err(ItemTxnFailure::Conflict));
    assert!(b.state().is_empty());
    // The order still waits: a later send delivers it. While it waits for its commit the player
    // holds a pending exchange, which keeps a leave until the answer (the handover barrier).
    controller_rpc(&mut b, &rpc);
    let job = b.next_job();
    assert!(b.player().has_pending_txn());
    job.done.send(Ok(())).unwrap();
    b.h.tick();
    // The refused attempt drew serial 5000; the delivery draws the next one.
    assert_eq!(b.state(), [(Container::Inventory, 0, 5_001, POTION.0, 5)]);
}

// ---------------------------------------------------------------- Task 28 fix round 1

const XP_PREMIUM: i32 = 304;
const ELITE_PREMIUM: i32 = 285;
const AP_PREMIUM: i32 = 506;
const AP_POTIONS: i32 = 510;
const COIN_POTION: i32 = 511;
/// The same two products, of a limited stock (P9-324).
const AP_STOCK: i32 = 512;
const COIN_STOCK: i32 = 513;
/// `EPremiumType`: 1 Elite, 4 XP.
const ELITE: u8 = 1;
const XP: u8 = 4;
const AP_PRICE: i64 = 300;
const COIN_PRICE: i64 = 60;

fn with_premium(mut p: CashShopProduct, kind: u8) -> CashShopProduct {
    p.premiums = vec![ro_content::CashShopPremium {
        kind: ro_content::PremiumKind(kind),
        hours: 720,
    }];
    p
}

/// XP Premium: 720 hours of XP and two free pieces with rules of their own (like 306): potions bound
/// for seven days, and a sword that is never traded.
pub fn xp_premium_product() -> CashShopProduct {
    let mut p = with_premium(
        product(XP_PREMIUM, POTION, 1, CashShopLimits::default()),
        XP,
    );
    p.items[0].bound_hours = PIECE_BOUND_HOURS;
    p.items.push(CashShopItem {
        item: SWORD,
        bound_hours: 0,
        is_tradable: false,
        ..p.items[0]
    });
    p
}
const PIECE_BOUND_HOURS: u32 = 168;

/// The same for Action Points (like 506).
pub fn xp_premium_for_points() -> CashShopProduct {
    let mut p = xp_premium_product();
    p.id = CashShopProductId(AP_PREMIUM);
    p.currency = CashShopCurrency::ActionPoint;
    p
}

/// Elite Premium: the premium only (like 285).
pub fn elite_product() -> CashShopProduct {
    let mut p = with_premium(
        product(ELITE_PREMIUM, POTION, 1, CashShopLimits::default()),
        ELITE,
    );
    p.items.clear();
    p
}

/// Two potions for Action Points.
pub fn ap_product() -> CashShopProduct {
    let mut p = product(AP_POTIONS, POTION, 2, CashShopLimits::default());
    p.currency = CashShopCurrency::ActionPoint;
    p.price = AP_PRICE;
    p
}

/// A potion for gold (Coin).
pub fn coin_product() -> CashShopProduct {
    let mut p = product(COIN_POTION, POTION, 1, CashShopLimits::default());
    p.currency = CashShopCurrency::Coin;
    p.price = COIN_PRICE;
    p
}

/// [`ap_product`] with one piece left in memory's copy of the stock (P9-324).
pub fn ap_stock_product() -> CashShopProduct {
    let mut p = ap_product();
    p.id = CashShopProductId(AP_STOCK);
    p.stock = Some(1);
    p
}

/// [`coin_product`] with one piece left in memory's copy of the stock (P9-324).
pub fn coin_stock_product() -> CashShopProduct {
    let mut p = coin_product();
    p.id = CashShopProductId(COIN_STOCK);
    p.stock = Some(1);
    p
}

fn delivery_of(record: &ItemTxnRecord) -> &ro_db::ShopOrderDelivery {
    match record.shop_order.as_deref() {
        Some(ro_db::ShopOrderWrite::Deliver(d)) => d,
        other => panic!("a delivery: {other:?}"),
    }
}

#[tokio::test]
async fn an_empty_send_is_ignored_quietly() {
    let mut b = at_the_bank().await;
    b.h.tcp.drain().await;
    let empty = [
        pc::ServerSendWebShopParams {
            id: None,
            web_shop: None,
            crc_web_shop: None,
        },
        pc::ServerSendWebShopParams {
            id: Some(0),
            web_shop: Some(FString::new("")),
            crc_web_shop: Some(FString::new("")),
        },
    ];
    for rpc in &empty {
        controller_rpc(&mut b, rpc);
        b.no_job();
        assert!(texts(&b.h.tcp.drain().await).is_empty(), "{rpc:?}");
    }
    assert_eq!(b.violations("unexpected_message"), 0.0);
    // Vacuum guard: a forged send is still told and recorded.
    let forged = pc::ServerSendWebShopParams {
        id: Some(41),
        web_shop: Some(FString::new("54")),
        crc_web_shop: Some(FString::new(&"0".repeat(64))),
    };
    controller_rpc(&mut b, &forged);
    assert_eq!(texts(&b.h.tcp.drain().await).len(), 1);
    assert_eq!(b.violations("unexpected_message"), 1.0);
}

#[tokio::test]
async fn a_premiums_own_order_gives_the_premium_and_none_of_its_pieces() {
    let mut b = at_the_bank().await;
    let rpc = send(&b, ORDER, XP_PREMIUM);
    controller_rpc(&mut b, &rpc);
    assert!(
        b.player().premiums.entries().is_empty(),
        "nothing before the commit"
    );
    let end = b.now().as_second() + 720 * 3600;
    let record = b.answer(Ok(()));
    let saved = delivery_of(&record)
        .premiums
        .as_ref()
        .expect("the premiums are written");
    let row = saved
        .rows
        .iter()
        .find(|r| r.premium_type == i16::from(XP))
        .expect("the XP row");
    assert_eq!(row.expires_at.as_second(), end);
    let held: Vec<(u8, i32)> = b
        .player()
        .premiums
        .entries()
        .iter()
        .map(|e| (e.kind.0, e.ends_at_s()))
        .collect();
    assert_eq!(held, [(XP, i32::try_from(end).unwrap())]);
    assert!(record.ops.is_empty(), "{:?}", record.ops);
    assert!(b.state().is_empty(), "the pieces have orders of their own");
}

/// K256 (3): each free piece of a premium is sent alone, with the flags and the binding of its own row, and
/// gives no premium.
#[tokio::test]
async fn each_free_piece_is_delivered_alone_with_its_own_flags() {
    let mut b = at_the_bank().await;
    let end = i32::try_from(b.now().as_second() + i64::from(PIECE_BOUND_HOURS) * 3600).unwrap();
    let not_traded = u8::from(ItemFlag::ItemFlagNotTrade);
    for (at, item, bound) in [(0_u8, POTION, (5, end)), (1, SWORD, (not_traded, 0))] {
        let order = ORDER + i64::from(at);
        let rpc = send_piece(&b, order, XP_PREMIUM, Some(item));
        controller_rpc(&mut b, &rpc);
        let record = b.answer(Ok(()));
        let delivery = delivery_of(&record);
        assert_eq!((delivery.order, delivery.reward), (order, Some(item.0)));
        assert!(delivery.premiums.is_none());
        assert_eq!(b.state().len(), usize::from(at) + 1);
        let held = b.player().inventory.get(inv(at.into())).unwrap();
        assert_eq!(held.item, item);
        assert_eq!((u8::from(held.flag), held.remaining_rental_time), bound);
    }
    assert!(b.player().premiums.entries().is_empty());
}

/// K256 (3): with a full inventory the page gets the error of the piece (code 12) and nothing is taken from
/// the shop; the premium itself needs no room. The piece is delivered once there is room.
#[tokio::test]
async fn a_free_piece_without_room_answers_with_the_error_and_waits() {
    let mut b = at_the_bank().await;
    let full: Vec<(SlotRef, ItemInstance)> = (0..Container::Inventory.slot_count())
        .map(|i| (inv(i), arrows(10_000 + i64::from(i), MAX_STACK)))
        .collect();
    b.set_items(&full);
    let piece = send_piece(&b, ORDER, XP_PREMIUM, Some(SWORD));
    let mark = b.mark();
    controller_rpc(&mut b, &piece);
    b.h.ack();
    b.no_job();
    let hash = format!("{XP_PREMIUM}/{}", SWORD.0);
    assert_eq!(
        page_answers(&b, mark),
        [(i32::try_from(ORDER).ok(), hash, Some(12))]
    );
    let premium = send(&b, ORDER + 1, XP_PREMIUM);
    controller_rpc(&mut b, &premium);
    b.answer(Ok(()));
    assert_eq!(b.player().premiums.entries().len(), 1);
    b.set_items(&full[1..]);
    controller_rpc(&mut b, &piece);
    b.answer(Ok(()));
    assert_eq!(b.player().inventory.get(inv(0)).unwrap().item, SWORD);
}

/// The token of one piece opens no other, and a product has only its own pieces.
#[tokio::test]
async fn a_token_of_one_piece_opens_no_other() {
    let mut b = at_the_bank().await;
    let good = send_piece(&b, ORDER, XP_PREMIUM, Some(POTION));
    let named = |text: String| pc::ServerSendWebShopParams {
        web_shop: Some(FString::new(&text)),
        ..good.clone()
    };
    let wrong = [
        named(XP_PREMIUM.to_string()),
        named(format!("{XP_PREMIUM}/{}", SWORD.0)),
        // Rightly signed, but no such free piece.
        send_piece(&b, ORDER, XP_PREMIUM, Some(ItemId(1))),
        send_piece(&b, ORDER, POTIONS, Some(POTION)),
    ];
    for rpc in &wrong {
        controller_rpc(&mut b, rpc);
        b.no_job();
        assert!(b.state().is_empty(), "{rpc:?}");
    }
    assert_eq!(b.violations("unexpected_message"), 2.0);
    controller_rpc(&mut b, &good);
    b.answer(Ok(()));
    assert_eq!(b.state().len(), 1, "vacuum guard");
}

/// A premium bought in the instance names its free pieces for the database.
#[tokio::test]
async fn a_premium_bought_with_points_names_its_free_pieces() {
    let mut b = at_the_bank().await;
    let price = xp_premium_for_points().price;
    b.player_mut().action_points = i32::try_from(price).unwrap();
    for (product, rewards) in [(AP_PREMIUM, vec![POTION, SWORD]), (AP_POTIONS, vec![])] {
        let product = CashShopProductId(product);
        let txn = ro_game::cash_shop::plan_purchase(b.player(), product, &b.content).unwrap();
        let Some(ro_game::cash_shop::ShopWrite::Purchase(purchase)) = txn.shop_order() else {
            panic!("a purchase");
        };
        assert_eq!(purchase.rewards, rewards);
    }
}

#[tokio::test]
async fn a_product_of_premiums_only_is_delivered_without_an_item() {
    let mut b = at_the_bank().await;
    let rpc = send(&b, ORDER, ELITE_PREMIUM);
    controller_rpc(&mut b, &rpc);
    let record = b.answer(Ok(()));
    assert!(record.ops.is_empty(), "no item: {:?}", record.ops);
    assert_eq!(delivery_of(&record).order, ORDER);
    assert!(record.log.is_empty());
    let kinds: Vec<u8> = b
        .player()
        .premiums
        .entries()
        .iter()
        .map(|e| e.kind.0)
        .collect();
    assert_eq!(kinds, [ELITE]);
    assert!(b.state().is_empty());
}

fn buy(
    b: &mut Bank,
    product: i32,
) -> tokio::sync::oneshot::Receiver<ro_game::cash_shop::ShopPurchaseReply> {
    let (reply, answer) = tokio::sync::oneshot::channel();
    let character = b.player().character;
    b.h.input(ro_game::instance::InstanceInput::ShopPurchase(Box::new(
        ro_game::cash_shop::ShopPurchaseOrder {
            character,
            product: CashShopProductId(product),
            reply,
        },
    )));
    answer
}

fn purchase_of(record: &ItemTxnRecord) -> &ro_db::ShopOrderPurchase {
    match record.shop_order.as_deref() {
        Some(ro_db::ShopOrderWrite::Purchase(p)) => p,
        other => panic!("a purchase: {other:?}"),
    }
}

// covers: rpc:ModularPlayerCharacter_C.SendClientActionPointsChange
#[tokio::test]
async fn action_points_pay_after_the_commit_and_never_below_zero() {
    use ro_game::cash_shop::{PurchaseRefusal, ShopPurchaseReply};
    let mut b = at_the_bank().await;
    b.player_mut().action_points = 400;
    let mark = b.mark();
    let mut answer = buy(&mut b, AP_POTIONS);
    assert!(answer.try_recv().is_err(), "no answer before the commit");
    assert_eq!(
        b.player().action_points,
        400,
        "nothing paid before the commit"
    );
    let record = b.answer(Ok(()));
    let paid = purchase_of(&record);
    assert_eq!(
        (
            paid.product,
            paid.price,
            paid.currency,
            paid.action_points.map(|d| d.get())
        ),
        (AP_POTIONS, AP_PRICE, 2, Some(-AP_PRICE))
    );
    assert!(record.ops.is_empty(), "the items wait in the orders box");
    assert_eq!(record.gold, None);
    assert_eq!(answer.try_recv().unwrap(), ShopPurchaseReply::Committed);
    assert_eq!(b.player().action_points, 100);
    // The client is told its new points (re-review R1-M-3).
    let told: Vec<Option<i32>> = b
        .calls::<pawn::SendClientActionPointsChangeParams>(mark)
        .iter()
        .map(|call| call.newi_action_points)
        .collect();
    assert_eq!(told, [Some(100)]);
    // 100 left: the next one is refused with nothing queued.
    let mut refused = buy(&mut b, AP_POTIONS);
    b.no_job();
    assert_eq!(
        refused.try_recv().unwrap(),
        ShopPurchaseReply::Refused(PurchaseRefusal::ActionPoints)
    );
    assert_eq!(b.player().action_points, 100);
}

#[tokio::test]
async fn gold_pays_a_coin_product_and_a_refused_commit_pays_nothing() {
    use ro_game::cash_shop::{PurchaseRefusal, ShopPurchaseReply};
    let mut b = at_the_bank().await;
    // 100 gold in the hands (`set_items`).
    let mut first = buy(&mut b, COIN_POTION);
    let record = b.answer(Err(ItemTxnFailure::Conflict));
    assert_eq!(record.gold.map(|g| g.delta.get()), Some(-COIN_PRICE));
    assert_eq!(purchase_of(&record).action_points, None);
    assert!(matches!(
        first.try_recv().unwrap(),
        ShopPurchaseReply::Refused(_)
    ));
    assert_eq!(b.player().gold, Gold(100));
    let mut second = buy(&mut b, COIN_POTION);
    b.answer(Ok(()));
    assert_eq!(second.try_recv().unwrap(), ShopPurchaseReply::Committed);
    assert_eq!(b.player().gold, Gold(40));
    let mut third = buy(&mut b, COIN_POTION);
    b.no_job();
    assert_eq!(
        third.try_recv().unwrap(),
        ShopPurchaseReply::Refused(PurchaseRefusal::Gold)
    );
}

/// P9-324 (audit A-12): memory holds the stock as it was loaded, so only the database sees the last
/// piece go. Its refusal of the commit is answered "sold out", not "not written", for Action Points
/// and gold alike, and nothing is paid.
#[tokio::test]
async fn a_purchase_the_database_finds_sold_out_is_answered_sold_out_and_pays_nothing() {
    use ro_game::cash_shop::{PurchaseRefusal, ShopPurchaseReply};
    let mut b = at_the_bank().await;
    b.player_mut().action_points = 400;
    let mark = b.mark();
    let mut points = buy(&mut b, AP_STOCK);
    let record = b.answer(Err(ItemTxnFailure::SoldOut));
    // Vacuum guard: the purchase reached the database as one of a limited stock, paid in points.
    let asked = purchase_of(&record);
    assert_eq!(
        (
            asked.product,
            asked.limited_stock,
            asked.action_points.map(|d| d.get())
        ),
        (AP_STOCK, true, Some(-AP_PRICE))
    );
    assert_eq!(
        points.try_recv().unwrap(),
        ShopPurchaseReply::Refused(PurchaseRefusal::SoldOut)
    );
    assert_eq!(b.player().action_points, 400, "no point paid");
    assert!(
        b.calls::<pawn::SendClientActionPointsChangeParams>(mark)
            .is_empty(),
        "no new points told"
    );
    // 100 gold in the hands (`set_items`).
    let mut gold = buy(&mut b, COIN_STOCK);
    let record = b.answer(Err(ItemTxnFailure::SoldOut));
    let asked = purchase_of(&record);
    assert_eq!(
        (
            asked.product,
            asked.limited_stock,
            record.gold.map(|g| g.delta.get())
        ),
        (COIN_STOCK, true, Some(-COIN_PRICE))
    );
    assert_eq!(
        gold.try_recv().unwrap(),
        ShopPurchaseReply::Refused(PurchaseRefusal::SoldOut)
    );
    assert_eq!(b.player().gold, Gold(100), "no gold paid");
    b.no_job();
}

#[tokio::test]
async fn two_purchases_at_once_cannot_both_spend_the_last_points() {
    use ro_game::cash_shop::{PurchaseRefusal, ShopPurchaseReply};
    let mut b = at_the_bank().await;
    b.player_mut().action_points = 300;
    let _first = buy(&mut b, AP_POTIONS);
    let mut second = buy(&mut b, AP_POTIONS);
    assert_eq!(
        second.try_recv().unwrap(),
        ShopPurchaseReply::Refused(PurchaseRefusal::Busy)
    );
    let job = b.next_job();
    b.no_job();
    job.done.send(Ok(())).unwrap();
    b.h.tick();
    assert_eq!(b.player().action_points, 0);
}

/// Review I-4: the premiums a delivery writes are the ones memory holds after its commit, also when
/// the active premium has ended: the bought one becomes the active one in both.
#[tokio::test]
async fn a_delivery_writes_the_bought_premium_active_when_the_held_one_has_ended() {
    let mut b = at_the_bank().await;
    let start = b.now();
    let table = b.content.premiums.clone();
    b.player_mut()
        .premiums
        .give(
            ro_content::PremiumKind(ELITE),
            60,
            start.as_second(),
            &table,
        )
        .unwrap();
    let later = start + jiff::SignedDuration::from_secs(120);
    let txn = ro_game::cash_shop::plan_delivery(
        b.player(),
        ro_game::cash_shop::WaitingOrder {
            order: ORDER,
            product: CashShopProductId(XP_PREMIUM),
            reward: None,
        },
        &b.content,
        CAP,
        later,
        None,
    )
    .unwrap();
    let Some(ro_game::cash_shop::ShopWrite::Deliver(delivery)) = txn.shop_order() else {
        panic!("a delivery");
    };
    let active: Vec<i16> = delivery
        .premiums
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .filter(|row| row.is_active)
        .map(|row| row.premium_type)
        .collect();
    assert_eq!(active, [i16::from(XP)]);
}

/// Review M-10: a save queued while a delivery of premiums waits carries no premiums (it would run
/// after the delivery and write the old end over the new one), and so confirms no deletion of a
/// removed premium; the next save after the commit carries both.
#[tokio::test]
async fn a_save_beside_a_waiting_premium_delivery_leaves_the_premiums_alone() {
    let mut b = at_the_bank().await;
    let now_s = b.now().as_second();
    let table = b.content.premiums.clone();
    let premiums = &mut b.player_mut().premiums;
    for kind in [XP, ELITE] {
        premiums
            .give(ro_content::PremiumKind(kind), 3_600, now_s, &table)
            .unwrap();
    }
    assert!(b.player().snapshot().premiums.is_some(), "vacuum guard");
    let rpc = send(&b, ORDER, XP_PREMIUM);
    controller_rpc(&mut b, &rpc);
    let job = loop {
        match b.jobs.try_recv() {
            Ok(PersistJob::ItemTxn(job)) => break job,
            Ok(_) => {}
            Err(error) => panic!("no delivery queued: {error:?}"),
        }
    };
    // A GM takes the other premium while the delivery waits.
    assert!(
        b.player_mut()
            .premiums
            .remove(ro_content::PremiumKind(ELITE), now_s)
    );
    assert!(b.player().snapshot().premiums.is_none(), "while it waits");
    let mut saves = 0;
    for _ in 0..600 {
        b.pass(std::time::Duration::from_secs(1));
        while let Ok(job) = b.jobs.try_recv() {
            match job {
                PersistJob::Snapshot(snapshot) => {
                    assert!(snapshot.premiums.is_none());
                    saves += 1;
                }
                other => panic!("a save that confirms no deletion: {other:?}"),
            }
        }
        if saves > 0 {
            break;
        }
    }
    assert!(
        saves > 0,
        "vacuum guard: a save ran while the delivery waited"
    );
    job.done.send(Ok(())).unwrap();
    b.h.tick();
    let after = b.player().snapshot().premiums.expect("the next save");
    let xp = after
        .rows
        .iter()
        .find(|row| row.premium_type == i16::from(XP))
        .unwrap();
    assert_eq!(xp.expires_at.as_second(), now_s + 3_600 + 720 * 3_600);
    assert_eq!(after.removed, [(i16::from(ELITE), 0)]);
}

// ---------------------------------------------------------------- Task 28 fix round 2

/// Gives the player `kind` for an hour, which marks the premiums changed for every later save.
fn hold_premium(b: &mut Bank, kind: u8) {
    let now_s = b.now().as_second();
    let table = b.content.premiums.clone();
    b.player_mut()
        .premiums
        .give(ro_content::PremiumKind(kind), 3_600, now_s, &table)
        .unwrap();
    assert!(b.player().snapshot().premiums.is_some(), "vacuum guard");
}

/// The next queued item transaction, behind any periodic save.
fn next_txn(b: &mut Bank) -> ro_game::persist::ItemTxnJob {
    std::iter::from_fn(|| b.jobs.try_recv().ok())
        .find_map(|job| match job {
            PersistJob::ItemTxn(job) => Some(job),
            _ => None,
        })
        .expect("a transaction is queued")
}

/// The final save of the player who was disconnected.
fn final_save(b: &mut Bank) -> ro_db::CharacterSnapshot {
    std::iter::from_fn(|| b.jobs.try_recv().ok())
        .find_map(|job| match job {
            PersistJob::FinalSave { snapshot, .. } => Some(snapshot),
            _ => None,
        })
        .expect("the disconnect's final save")
}

/// Re-review R1-I-1: the final save of a player disconnected for a premium delivery's unknown
/// outcome carries no premiums. Written after the delivery, it leaves the stored end right whether
/// the database held the delivery or not.
#[tokio::test]
async fn a_final_save_after_an_unknown_outcome_never_undoes_a_premium_delivery() {
    use ro_db::{CharacterRepo, ItemRepo};
    for committed in [true, false] {
        let mut b = at_the_bank().await;
        hold_premium(&mut b, XP);
        let repo = std::sync::Arc::clone(&b.h.characters);
        let account = b.player().account;
        let held = b.player().snapshot().premiums.unwrap();
        repo.set_premiums(account, &held);
        repo.add_shop_order(ORDER, account, XP_PREMIUM);
        let end = |repo: &ro_db::MemCharacterRepo| {
            let rows = repo.premiums(account);
            assert_eq!(rows.len(), 1, "vacuum guard: {rows:?}");
            rows[0].expires_at.as_second()
        };
        let before = end(&repo);
        let rpc = send(&b, ORDER, XP_PREMIUM);
        controller_rpc(&mut b, &rpc);
        let job = next_txn(&mut b);
        if committed {
            repo.apply_txn(&job.record).await.unwrap();
        }
        job.done.send(Err(ItemTxnFailure::OutcomeUnknown)).unwrap();
        b.h.tick();
        let last = final_save(&mut b);
        assert!(last.premiums.is_none(), "{:?}", last.premiums);
        repo.save_snapshot(&last).await.unwrap();
        let bought = if committed { 720 * 3_600 } else { 0 };
        assert_eq!(end(&repo), before + bought, "committed: {committed}");
    }
}

/// Re-review R1-I-1: memory cannot follow the premiums the database wrote (the mirror fails), so
/// the player is disconnected, writes none and loads the stored ones next.
#[tokio::test]
async fn a_failed_premium_mirror_disconnects_without_writing_the_premiums() {
    let mut b = at_the_bank().await;
    hold_premium(&mut b, XP);
    let rpc = send(&b, ORDER, XP_PREMIUM);
    controller_rpc(&mut b, &rpc);
    let job = next_txn(&mut b);
    // Memory's end moves close to the last second the wire carries, so 720 hours more do not fit.
    let now_s = b.now().as_second();
    let table = b.content.premiums.clone();
    let left = i64::from(i32::MAX) - (now_s + 3_600) - 60;
    b.player_mut()
        .premiums
        .give(ro_content::PremiumKind(XP), left, now_s, &table)
        .unwrap();
    job.done.send(Ok(())).unwrap();
    b.h.tick();
    let last = final_save(&mut b);
    assert!(last.premiums.is_none(), "{:?}", last.premiums);
}

/// Re-review R1-M-1: a purchase whose outcome is unknown is not answered as refused: the points may
/// be paid and the order written.
#[tokio::test]
async fn an_unknown_purchase_outcome_is_not_a_refusal() {
    use ro_game::cash_shop::ShopPurchaseReply;
    for failure in [ItemTxnFailure::OutcomeUnknown, ItemTxnFailure::Lost] {
        let mut b = at_the_bank().await;
        b.player_mut().action_points = 400;
        let mut answer = buy(&mut b, AP_POTIONS);
        b.answer(Err(failure));
        assert_eq!(
            answer.try_recv(),
            Ok(ShopPurchaseReply::Unknown),
            "{failure:?}"
        );
    }
}

/// Re-review R1-M-2: a player who leaves at the deadline takes its waiting purchase with it: the
/// shop's call ends at once (the outcome is not known) instead of at its timeout.
#[tokio::test]
async fn a_player_who_leaves_at_the_deadline_ends_its_waiting_purchase() {
    use tokio::sync::oneshot::error::TryRecvError;
    let mut b = at_the_bank().await;
    b.player_mut().action_points = 400;
    let mut answer = buy(&mut b, AP_POTIONS);
    let _unanswered = b.next_job();
    let leave = ro_game::instance::InstanceInput::PlayerLeave {
        character: b.player().character,
        admission: b.h.admission,
        reason: ro_game::instance::LeaveReason::Logout,
    };
    b.h.input(leave);
    b.pass(std::time::Duration::from_secs(1));
    assert_eq!(
        answer.try_recv(),
        Err(TryRecvError::Empty),
        "the leave waits for the commit"
    );
    b.pass(std::time::Duration::from_secs(40));
    assert!(
        b.h.instance.player(b.h.viewer).is_none(),
        "vacuum guard: the player left"
    );
    assert_eq!(answer.try_recv(), Err(TryRecvError::Closed));
}
