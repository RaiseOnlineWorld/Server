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
use ro_util::source_limit::Sources;
use serde_json::{Value, json};
use support::{
    ADDRESSED_SESSION, KNOWN_CHARACTER, KNOWN_SESSION, Running, SioClient, character_loads,
    end_session, start, start_with, test_config, wait_for_log,
};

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

/// The `Host` of a client sent to the server by address: chat and the marketplace's window both come to one
/// `address:port`, so the host names neither (live report 2026-12-28: the window's events were ignored as chat).
const BY_ADDRESS: &str = "203.0.113.7:8443";

/// A socket whose `Host` is [`BY_ADDRESS`]; the TLS name stays the auction host, as only the header matters.
async fn by_address(server: &Running) -> SioClient {
    server.market.open(Arc::new(Fair));
    let host = [("host", BY_ADDRESS)];
    SioClient::connect_with_headers(server.chat_auction, AUCTION, Some(&server.cert), "", &host)
        .await
}

fn session(character: i64, key: &str) -> Value {
    let hash = ro_social::registration_hash(&support::chat_salt(), character, key);
    json!({"character_id": character.to_string(), "session_key": key, "hash": hash})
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

/// P9-592: a `pazarItems` whose hash is not the one its character id and session key make binds nothing, though
/// the session plays the character; the client's own hash then binds it.
#[tokio::test]
async fn a_claim_with_a_wrong_hash_binds_nothing() {
    let server = start().await;
    let mut window = a_window(&server).await;
    window.emit("pazarMessage", list(3)).await;
    let mut wrong = session(KNOWN_CHARACTER, KNOWN_SESSION);
    wrong["hash"] = json!("0123456789abcdef0123456789abcdef");
    window.emit("pazarItems", wrong).await;
    window.expect_quiet().await;
    wait_for_log(&["service=\"auction\"", "kind=\"binding_mismatch\""]).await;
    // Vacuum guard: the right hash binds, and the waiting request is answered.
    window
        .emit("pazarItems", session(KNOWN_CHARACTER, KNOWN_SESSION))
        .await;
    assert_eq!(reply(&mut window).await, (json!(3), vec![78]));
}

/// K417: without the operator's `RO_CHAT_SALT` the hash is not looked at, as the secret of `/pre-login` without
/// its salt: the session key alone decides, so a claim without a session still binds nothing.
#[tokio::test]
async fn without_a_salt_the_session_key_alone_decides() {
    let mut cfg = test_config();
    cfg.chat_salt = None;
    let server = start_with(cfg).await;
    let mut window = a_window(&server).await;
    window.emit("pazarMessage", list(3)).await;
    let mut no_session = session(KNOWN_CHARACTER, "NoSession");
    no_session["hash"] = json!("0123456789abcdef0123456789abcdef");
    window.emit("pazarItems", no_session).await;
    window.expect_quiet().await;
    let mut wrong = session(KNOWN_CHARACTER, KNOWN_SESSION);
    wrong["hash"] = json!("0123456789abcdef0123456789abcdef");
    window.emit("pazarItems", wrong).await;
    assert_eq!(reply(&mut window).await, (json!(3), vec![78]));
}

/// P9-439: a socket whose session has ended gets no list, though it was bound while the session played.
#[tokio::test]
async fn a_socket_of_an_ended_session_gets_no_list() {
    let server = start().await;
    let mut window = a_window(&server).await;
    let key = format!("{KNOWN_SESSION}-auction-ends");
    window
        .emit("pazarItems", session(KNOWN_CHARACTER, &key))
        .await;
    window.emit("pazarMessage", list(3)).await;
    assert_eq!(reply(&mut window).await, (json!(3), vec![78]));
    end_session(&key);
    window.emit("pazarMessage", list(3)).await;
    window.expect_quiet().await;
}

/// P9-594: the binding looks the session up with the client's address, as the clan socket does: a GM's session
/// answers only at the address of the GM's login (K309 (6); the test directory knows [`ADDRESSED_SESSION`] only
/// so).
#[tokio::test]
async fn the_binding_looks_the_session_up_with_the_clients_address() {
    let server = start().await;
    let mut window = a_window(&server).await;
    window
        .emit("pazarItems", session(KNOWN_CHARACTER, ADDRESSED_SESSION))
        .await;
    window.emit("pazarMessage", list(2)).await;
    assert_eq!(reply(&mut window).await, (json!(2), vec![77]));
}

/// P9-594: one address has as many session lookups as the clan socket allows it, however many bindings its
/// sockets send: the lookup goes through World's queue, which every login shares.
#[tokio::test]
async fn one_source_cannot_have_auction_sessions_looked_up_without_end() {
    let mut cfg = test_config();
    cfg.players_per_address = 1;
    cfg.sources = Sources::counting_loopback();
    let server = start_with(cfg).await;
    let mut window = a_window(&server).await;
    let allowed = ro_social::CONNECTIONS_PER_PLAYER * 2;
    for _ in 0..allowed {
        window
            .emit("pazarItems", session(KNOWN_CHARACTER, "NoSession"))
            .await;
    }
    window
        .emit("pazarItems", session(KNOWN_CHARACTER, KNOWN_SESSION))
        .await;
    window.emit("pazarMessage", list(2)).await;
    window.expect_quiet().await;
    wait_for_log(&["service=\"auction\"", "too many session lookups"]).await;
}

/// P9-594: the check of each request that the session still plays the character asks the session alone; the
/// whole character (a database read in the server) is looked up once, at the binding.
#[tokio::test]
async fn a_request_does_not_look_the_character_up_again() {
    let server = start().await;
    let mut window = a_window(&server).await;
    let key = format!("{KNOWN_SESSION}-auction-loads");
    window
        .emit("pazarItems", session(KNOWN_CHARACTER, &key))
        .await;
    for number in [1, 2, 3, 2] {
        window.emit("pazarMessage", list(number)).await;
        reply(&mut window).await;
    }
    assert_eq!(character_loads(&key), 1);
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

/// Live report 2026-12-28 ("could not sell in the market"): the window's socket came with an address for its
/// `Host`, was taken for chat and got no list. A socket whose host names no service and whose first event is the
/// window's is an auction socket.
#[tokio::test]
async fn a_window_whose_host_is_an_address_is_served() {
    let server = start().await;
    let mut window = by_address(&server).await;
    window
        .emit("pazarItems", session(KNOWN_CHARACTER, KNOWN_SESSION))
        .await;
    window.emit("pazarMessage", list(1)).await;
    assert_eq!(reply(&mut window).await, (json!(1), vec![79]));
    window.emit("pazarMessage", list(2)).await;
    assert_eq!(reply(&mut window).await, (json!(2), vec![77]));
    window.emit("pazarMessage", json!({"MessageType": 0})).await;
    window.expect_quiet().await;
}

/// The same host whose first event is chat's stays a chat socket: the window's events on it list nothing.
#[tokio::test]
async fn a_socket_of_an_address_that_opened_with_chat_lists_nothing() {
    let server = start().await;
    let mut chat = by_address(&server).await;
    let registration = json!({"clanID": "-1", "zoneID": "7000"});
    chat.emit("ClientRegistration", registration).await;
    chat.emit("pazarItems", session(KNOWN_CHARACTER, KNOWN_SESSION))
        .await;
    chat.emit("pazarMessage", list(1)).await;
    chat.expect_quiet().await;
}
