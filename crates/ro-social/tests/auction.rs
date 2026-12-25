//! The marketplace's lists on the auction socket (Phase 6 Task 17) end to end on loopback. The test is the
//! market; what an entry holds is `auction::wire`'s.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod support;

use std::sync::Arc;

use ro_protocol::enums::{ERuinFlagType, ERuinLimitedSlotType, ERuinType};
use ro_protocol::structs::{InventorySlotInfo, ItemRuinSlot, RuinSlotDetails};
use ro_social::{MarketGood, MarketList, MarketSeller, MarketService};
use serde_json::{Value, json};
use support::{KNOWN_CHARACTER, KNOWN_SESSION, Running, SioClient, start, wait_for_log};

const AUCTION: &str = "auction.riseonlineworld.com";
const CLAN: &str = "clan.riseonlineworld.com";

/// 77 sells, 78 orders, 79 has a merchant.
#[derive(Debug)]
struct Fair;

fn good(name: &str) -> MarketGood {
    let slot = RuinSlotDetails {
        is_slot_empty: true,
        is_slot_open: false,
        slot_type: ERuinType::Lock,
        slot_value: 0,
        limited_slot: ERuinLimitedSlotType::None,
        ruin_flag: ERuinFlagType::None,
        ruin_expiration_time: 0,
    };
    let item = InventorySlotInfo {
        item_num: 41,
        amount: 6,
        slot_number: 0,
        duration: 1,
        remaining_rental_time: 0,
        expiration_time: 0,
        ruin: ItemRuinSlot {
            slot1: slot.clone(),
            slot2: slot.clone(),
            slot3: slot.clone(),
            slot4: slot,
        },
        serial_num: 501,
        b_flag: 0,
    };
    MarketGood::new(name, 3, item)
}

impl MarketService for Fair {
    fn sellers(&self, list: MarketList) -> Arc<[Arc<MarketSeller>]> {
        let character = match list {
            MarketList::Sales => 77,
            MarketList::BuyOrders => 78,
            MarketList::Merchants => 79,
        };
        let goods = vec![good("Elixir"), good("Sword")];
        let place = (7000, [0; 3]);
        let seller = MarketSeller::new(character, "Seller".to_owned(), place, 1_000, goods);
        Arc::from([Arc::new(seller)])
    }

    fn not_ordered(&self) -> Arc<[i32]> {
        Arc::from([156_212_041, 41])
    }
}

async fn a_window(server: &Running) -> SioClient {
    server.market.open(Arc::new(Fair));
    SioClient::connect(server.chat_auction, AUCTION, Some(&server.cert), "").await
}

fn session(character: i64, key: &str) -> Value {
    json!({"character_id": character.to_string(), "session_key": key, "hash": "h"})
}

fn list(number: i32) -> Value {
    json!({"MessageType": 1, "PazarType": number, "RightClickedPlayerId": -1, "ZoneId": 7000})
}

/// The sellers of the next reply, with the kind of the list.
async fn reply(window: &mut SioClient) -> (Value, Vec<i64>) {
    let (event, data) = window.next_event().await;
    assert_eq!(event, "pazarMessage");
    assert_eq!(data["opType"], "GetAllItems");
    let sellers = data["data"].as_array().unwrap().iter();
    let sellers = sellers.map(|entry| entry["PlayerID"].as_i64().unwrap());
    (data["PazarType"].clone(), sellers.collect())
}

// covers: socketio:chat_auction.c2s.pazar_items socketio:chat_auction.c2s.pazar_message
// covers: socketio:chat_auction.s2c.pazar_message_reply socketio:chat_auction.c2s.pazar_search
#[tokio::test]
async fn a_window_lists_and_searches() {
    let server = start().await;
    let mut window = a_window(&server).await;
    // The client sends both at once; whichever is handled first, the list comes.
    window
        .emit("pazarItems", session(KNOWN_CHARACTER, KNOWN_SESSION))
        .await;
    window.emit("pazarMessage", list(1)).await;
    assert_eq!(reply(&mut window).await, (json!(1), vec![79]));
    for (number, seller) in [(2, 77), (3, 78)] {
        window.emit("pazarMessage", list(number)).await;
        assert_eq!(reply(&mut window).await, (json!(number), vec![seller]));
    }
    // After a click on a merchant: its lines alone.
    let clicked = json!({"MessageType": 1, "PazarType": 2, "RightClickedPlayerId": 5, "ZoneId": 1});
    window.emit("pazarMessage", clicked).await;
    assert_eq!(reply(&mut window).await, (json!(2), vec![]));

    let search = |text: &str| json!({"PazarType": 2, "ItemName": text, "IsSearchFullName": false});
    window.emit("hcr@es2", search("elix")).await;
    let (_, data) = window.next_event().await;
    let info = data["data"][0]["MerchantInfo"].as_str().unwrap();
    let info: Value = serde_json::from_str(info).unwrap();
    assert_eq!(info["pazarItemler"].as_array().unwrap().len(), 1);
    window.emit("hcr@es2", search("el")).await;
    window.emit("pazarMessage", json!({"MessageType": 0})).await;
    window.expect_quiet().await;
}

#[tokio::test]
async fn an_unbound_socket_gets_no_list() {
    let server = start().await;
    let mut window = a_window(&server).await;
    window.emit("pazarMessage", list(2)).await;
    window.expect_quiet().await;
    // No session, and another character than the session plays.
    window
        .emit("pazarItems", session(KNOWN_CHARACTER, "NoSession"))
        .await;
    window
        .emit("pazarItems", session(KNOWN_CHARACTER + 1, KNOWN_SESSION))
        .await;
    window.expect_quiet().await;
    wait_for_log(&["service=\"auction\"", "kind=\"binding_mismatch\""]).await;
    // The last request that waited is answered, and only that one.
    window.emit("pazarMessage", list(3)).await;
    window.expect_quiet().await;
    window
        .emit("pazarItems", session(KNOWN_CHARACTER, KNOWN_SESSION))
        .await;
    assert_eq!(reply(&mut window).await, (json!(3), vec![78]));
    window.expect_quiet().await;
}

/// The recorded shape: the numbers as text.
// covers: socketio:clan.c2s.buy_market_blacklist socketio:clan.s2c.buy_market_blacklist_reply
#[tokio::test]
async fn the_items_nobody_may_order_are_named() {
    let server = start().await;
    let ask = async |server: &Running| {
        let mut clan = SioClient::connect(server.clan, CLAN, Some(&server.cert), "").await;
        clan.emit("buy-market-blacklist", json!({})).await;
        clan.next_event().await
    };
    let told = |items: Value| {
        let reply = json!({
            "type": "success",
            "event": "buy-market-blacklist",
            "item_ids": items,
        });
        ("message".to_owned(), reply)
    };
    assert_eq!(ask(&server).await, told(json!([])));
    server.market.open(Arc::new(Fair));
    let items = json!([{"item_id": "156212041"}, {"item_id": "41"}]);
    assert_eq!(ask(&server).await, told(items));
}
