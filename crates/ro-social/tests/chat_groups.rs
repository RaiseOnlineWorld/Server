//! The chat of Phase 6 Task 5: party, clan and alliance lines, whose hearers are asked for with each line;
//! the client's identity token; the rate of a character. Real sockets on a running server; the test plays
//! World and the clans' owner.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::net::{IpAddr, Ipv4Addr};

use ro_social::{ChatIdentity, ChatLimits, ChatScope, Presence, PresenceUpdate};
use serde_json::{Value, json};
use support::{Running, SioClient, TestChat, start_chat, wait_for_log};

const CHAT: &str = "chat.riseonlineworld.com";
const DORION: i32 = 7000;
const LUNASKAR: i32 = 2000;
const PARTY: i32 = 4;
const CLAN: i32 = 5;
const WHISPER: i32 = 6;
const GLOBAL: i32 = 8;
const ALLIANCE: i32 = 12;
const GROUPS: [(i32, ChatScope); 3] = [
    (PARTY, ChatScope::Party),
    (CLAN, ChatScope::Clan),
    (ALLIANCE, ChatScope::Alliance),
];
/// Room for every line of a test.
const ROOMY: ChatLimits = ChatLimits {
    messages_per_s: 50,
    burst: 50,
    max_text_chars: 255,
};

fn identity(character: i64, name: &str, zone_number: i32) -> ChatIdentity {
    ChatIdentity {
        account: character,
        character,
        name: name.to_owned(),
        nation: 1,
        is_gm: false,
        zone_number,
        instance: zone_number.unsigned_abs(),
        clan_id: -1,
        transfer_to: None,
    }
}

async fn connect(server: &Running, guid: &str, token: &str) -> SioClient {
    let query = format!("&GUID={guid}&RND=r&TKN={token}");
    SioClient::connect(server.chat_auction, CHAT, Some(&server.cert), &query).await
}

async fn register(client: &mut SioClient, clan: i64, zone: i32) {
    let registration = json!({"clanID": clan.to_string(), "zoneID": zone.to_string()});
    client.emit("ClientRegistration", registration).await;
}

async fn is_bound(character: i64) {
    wait_for_log(&["chat socket bound", &format!("character_id={character}")]).await;
}

/// A socket bound to `who`, whose GUID is its name.
async fn bound(server: &Running, who: &ChatIdentity) -> SioClient {
    let mut client = connect(server, &who.name, "t").await;
    register(&mut client, who.clan_id, who.zone_number).await;
    is_bound(who.character).await;
    client
}

fn directory(players: &[ChatIdentity]) -> TestChat {
    let chat = TestChat::default();
    for who in players {
        chat.set(&who.name, who.clone());
    }
    chat
}

async fn say(client: &mut SioClient, message_type: i32, text: &str) {
    let line = json!({"Message": text, "MessageType": f64::from(message_type)});
    client.emit("chatMessage", line).await;
}

/// The next line of `client`: who said what.
async fn heard(client: &mut SioClient) -> (String, String) {
    let data = heard_whole(client).await;
    let text = |key: &str| data[key].as_str().unwrap().to_owned();
    (text("PlayerName"), text("Message"))
}

async fn heard_whole(client: &mut SioClient) -> Value {
    let (event, data) = client.next_event().await;
    assert_eq!(event, "chatMessage");
    data
}

fn spoken(name: &str, text: &str) -> (String, String) {
    (name.to_owned(), text.to_owned())
}

fn online(character: i64, zone_number: i32) -> PresenceUpdate {
    PresenceUpdate {
        character,
        presence: Presence::Online {
            zone_number,
            instance: zone_number.unsigned_abs(),
            peer: Some(IpAddr::V4(Ipv4Addr::LOCALHOST)),
        },
    }
}

fn offline(character: i64) -> PresenceUpdate {
    PresenceUpdate {
        character,
        presence: Presence::Offline,
    }
}

/// `party_line_reaches_other_zones`, and the same for a clan and an alliance: the members hear the line
/// wherever they play, the speaker too; a player beside the speaker who is no member does not.
#[tokio::test]
async fn a_group_line_reaches_the_members_in_other_zones_and_nobody_else() {
    let players = [
        identity(1101, "Ali", DORION),
        identity(1102, "Bora", LUNASKAR),
        identity(1103, "Cem", DORION),
    ];
    let chat = directory(&players);
    for (_, scope) in GROUPS {
        // The third member has no chat socket.
        chat.set_group(scope, 12, &[1101, 1102, 1199]);
    }
    let server = start_chat(chat, ROOMY).await;
    let mut ali = bound(&server, &players[0]).await;
    let mut bora = bound(&server, &players[1]).await;
    let mut cem = bound(&server, &players[2]).await;
    for (message_type, _) in GROUPS {
        say(&mut ali, message_type, "together").await;
        for client in [&mut ali, &mut bora] {
            let data = heard_whole(client).await;
            let channel = if message_type == CLAN { "12" } else { "0" };
            assert_eq!(
                (&data["PlayerId"], &data["PlayerName"], &data["channelId"]),
                (&json!("1101"), &json!("Ali"), &json!(channel)),
                "{message_type}"
            );
            assert_eq!(data["MessageType"], json!(message_type));
        }
    }
    cem.expect_quiet().await;
}

/// What the client says about itself is not read: neither a clan nor a name nor a list of recipients.
#[tokio::test]
async fn a_forged_clan_id_is_ignored() {
    let players = [
        identity(1201, "Ali", DORION),
        identity(1202, "Bora", DORION),
        identity(1203, "Cem", DORION),
    ];
    let chat = directory(&players);
    chat.set_group(ChatScope::Clan, 12, &[1201, 1202]);
    chat.set_group(ChatScope::Clan, 99, &[1203]);
    let server = start_chat(chat, ROOMY).await;
    let mut ali = bound(&server, &players[0]).await;
    let mut bora = bound(&server, &players[1]).await;
    let mut cem = bound(&server, &players[2]).await;
    let forged = json!({
        "Message": "hello",
        "MessageType": f64::from(CLAN),
        "IRP": ["1203"],
        "clanID": "99",
        "channelId": "99",
        "PlayerId": "1203",
        "PlayerName": "Cem",
        "isGM": 1,
    });
    ali.emit("chatMessage", forged).await;
    let data = heard_whole(&mut bora).await;
    assert_eq!(
        (
            &data["PlayerId"],
            &data["PlayerName"],
            &data["channelId"],
            &data["isGM"]
        ),
        (&json!("1201"), &json!("Ali"), &json!("12"), &json!(0))
    );
    cem.expect_quiet().await;
}

/// `kicked_member_stops_hearing_at_once`: the line that is asked for after the kick neither reaches the
/// member nor is spoken by it, also when it was written before the kick.
#[tokio::test]
async fn a_kicked_member_neither_hears_nor_speaks_from_the_same_moment_on() {
    let players = [
        identity(1301, "Ali", DORION),
        identity(1302, "Bora", DORION),
    ];
    let chat = directory(&players);
    let server = start_chat(chat.clone(), ROOMY).await;
    let mut ali = bound(&server, &players[0]).await;
    let mut bora = bound(&server, &players[1]).await;
    for (message_type, scope) in GROUPS {
        chat.set_group(scope, 12, &[1301, 1302]);
        // Vacuum guard: a member hears.
        say(&mut ali, message_type, "before").await;
        assert_eq!(heard(&mut ali).await, spoken("Ali", "before"));
        assert_eq!(heard(&mut bora).await, spoken("Ali", "before"));
        // Both write, then the kick comes before either line has its hearers.
        chat.hold_groups();
        say(&mut ali, message_type, "about you").await;
        say(&mut bora, message_type, "last word").await;
        wait_for_n_logs("chat line received", 3).await;
        chat.set_group(scope, 12, &[1301]);
        chat.release_groups();
        assert_eq!(heard(&mut ali).await, spoken("Ali", "about you"));
        ali.expect_quiet().await;
        bora.expect_quiet().await;
        support::clear_log();
    }
}

/// A zone change or a kick from the server in the middle of a line: the speaker has left when the hearers
/// are known, so the line goes nowhere, and the lines behind it neither, also after the player is back.
#[tokio::test]
async fn a_line_whose_speaker_left_meanwhile_is_not_spoken() {
    let players = [
        identity(1401, "Ali", DORION),
        identity(1402, "Bora", DORION),
    ];
    let chat = directory(&players);
    chat.set_group(ChatScope::Party, 3, &[1401, 1402]);
    let server = start_chat(chat.clone(), ROOMY).await;
    let mut ali = bound(&server, &players[0]).await;
    let mut bora = bound(&server, &players[1]).await;
    chat.hold_groups();
    say(&mut ali, PARTY, "one").await;
    say(&mut ali, PARTY, "two").await;
    wait_for_n_logs("chat line received", 2).await;
    server.presence.update(offline(1401)).await;
    wait_for_log(&["chat binding ended", "character_id=1401"]).await;
    chat.set("Ali", identity(1401, "Ali", LUNASKAR));
    register(&mut ali, -1, LUNASKAR).await;
    server.presence.update(online(1401, LUNASKAR)).await;
    chat.release_groups();
    wait_for_log(&["chat socket bound", "character_id=1401", "zone=2000"]).await;
    say(&mut ali, PARTY, "three").await;
    assert_eq!(heard(&mut bora).await, spoken("Ali", "three"));
    assert_eq!(heard(&mut ali).await, spoken("Ali", "three"));
}

/// The lines that wait belong to the character that wrote them: the next one of the socket does not say
/// them.
#[tokio::test]
async fn waiting_lines_are_not_spoken_by_the_next_character() {
    let players = [
        identity(1501, "Ali", DORION),
        identity(1502, "Bora", DORION),
    ];
    let chat = directory(&players);
    chat.set_group(ChatScope::Party, 3, &[1501, 1502, 1503]);
    let server = start_chat(chat.clone(), ROOMY).await;
    let mut ali = bound(&server, &players[0]).await;
    let mut bora = bound(&server, &players[1]).await;
    chat.hold_groups();
    for text in ["one", "two", "three"] {
        say(&mut ali, PARTY, text).await;
    }
    chat.set("Ali", identity(1503, "Twink", DORION));
    register(&mut ali, -1, DORION).await;
    wait_for_log(&["chat registration waits for the running lookup"]).await;
    chat.release_groups();
    is_bound(1503).await;
    say(&mut ali, PARTY, "four").await;
    // The first line had its ask running while Ali was still bound.
    assert_eq!(heard(&mut bora).await, spoken("Ali", "one"));
    assert_eq!(heard(&mut bora).await, spoken("Twink", "four"));
}

/// Group lines of one player keep their order, and at most eight wait behind the one that is asked for.
#[tokio::test]
async fn group_lines_keep_their_order_and_are_bounded() {
    let players = [identity(1601, "Ali", DORION)];
    let chat = directory(&players);
    chat.set_group(ChatScope::Clan, 12, &[1601]);
    let server = start_chat(chat.clone(), ROOMY).await;
    let mut ali = bound(&server, &players[0]).await;
    chat.hold_groups();
    for n in 0..10 {
        say(&mut ali, CLAN, &format!("m{n}")).await;
    }
    wait_for_log(&["kind=\"flood\"", "lines waiting for their hearers"]).await;
    chat.release_groups();
    for n in 0..9 {
        assert_eq!(heard(&mut ali).await, spoken("Ali", &format!("m{n}")));
    }
    ali.expect_quiet().await;
}

/// A new connection does not give a flooding player a new allowance.
#[tokio::test]
async fn the_rate_belongs_to_the_character_not_to_its_socket() {
    let limits = ChatLimits {
        messages_per_s: 0,
        burst: 2,
        max_text_chars: 255,
    };
    let players = [identity(1701, "Ali", DORION)];
    let server = start_chat(directory(&players), limits).await;
    let mut first = bound(&server, &players[0]).await;
    for text in ["one", "two"] {
        say(&mut first, GLOBAL, text).await;
        assert_eq!(heard(&mut first).await, spoken("Ali", text));
    }
    let mut second = connect(&server, "Ali", "t").await;
    register(&mut second, -1, DORION).await;
    wait_for_log(&["chat socket superseded by a newer one"]).await;
    say(&mut second, GLOBAL, "three").await;
    second.expect_quiet().await;
    wait_for_log(&["chat flood", "character_id=1701"]).await;
    // A new stay in the game begins with a full allowance.
    server.presence.update(offline(1701)).await;
    server.presence.update(online(1701, DORION)).await;
    wait_for_n_logs("chat socket bound", 3).await;
    say(&mut second, GLOBAL, "four").await;
    assert_eq!(heard(&mut second).await, spoken("Ali", "four"));
}

/// The name of a line is the player's name now: World announces a renamed player again.
#[tokio::test]
async fn a_renamed_player_speaks_with_the_new_name() {
    let players = [identity(1801, "Ali", DORION)];
    let chat = directory(&players);
    let server = start_chat(chat.clone(), ROOMY).await;
    let mut ali = bound(&server, &players[0]).await;
    chat.set("Ali", identity(1801, "Kaya", DORION));
    server.presence.update(online(1801, DORION)).await;
    // The new name comes from an ask of its own; until it is there the old one stands.
    for n in 0.. {
        assert!(n < 40, "the new name never came");
        say(&mut ali, GLOBAL, "who am I").await;
        if heard(&mut ali).await == spoken("Kaya", "who am I") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let bound = support::log_text().matches("chat socket bound").count();
    assert_eq!(bound, 1, "the binding stayed");
}

/// MD5 of account 71, character 5101 and the made-up key, computed outside this program.
const TOKEN_ALI: &str = "4b71a26b933a31904eca7b7c5a26c2f5";
/// The same for account 72 and character 5102.
const TOKEN_BORA: &str = "f014c9137cb7c09aeba323f07dae41d7";

/// Two players of one house, in one zone and without a clan: the directory answers both for every socket.
fn house() -> TestChat {
    let chat = TestChat::default();
    for (account, character, name) in [(71, 5101, "Ali"), (72, 5102, "Bora")] {
        let who = ChatIdentity {
            account,
            ..identity(character, name, DORION)
        };
        chat.add("house", who);
    }
    chat.with_key("made-up-key")
}

/// Both players behind one address chat, which the rule by address cannot give them (K128).
#[tokio::test]
async fn two_players_behind_one_address_both_chat_with_their_tokens() {
    let server = start_chat(house(), ROOMY).await;
    let mut ali = connect(&server, "house", TOKEN_ALI).await;
    register(&mut ali, -1, DORION).await;
    is_bound(5101).await;
    let mut bora = connect(&server, "house", TOKEN_BORA).await;
    register(&mut bora, -1, DORION).await;
    is_bound(5102).await;
    wait_for_log(&["chat socket bound", "rule=\"token\""]).await;
    say(&mut ali, GLOBAL, "from Ali").await;
    for client in [&mut ali, &mut bora] {
        assert_eq!(heard(client).await, spoken("Ali", "from Ali"));
    }
    let whisper = json!({"Message": "psst", "MessageType": f64::from(WHISPER), "RMP": "5101"});
    bora.emit("chatMessage", whisper).await;
    assert_eq!(heard(&mut ali).await, spoken("Bora", "psst"));
    let log = support::log_text();
    assert!(!log.contains(TOKEN_ALI) && !log.contains(TOKEN_BORA));
}

/// `a_housemate_socket_cannot_speak_as_the_other_player`: whatever a socket claims, it is the character of
/// its token or nobody.
#[tokio::test]
async fn a_socket_without_a_fitting_token_speaks_for_nobody() {
    let chat = house();
    let server = start_chat(chat.clone(), ROOMY).await;
    // Bora is alone in Lunaskar: by address, a registration naming that zone would be Bora's.
    chat.clear("house");
    for (account, character, name, zone) in
        [(71, 5101, "Ali", DORION), (72, 5102, "Bora", LUNASKAR)]
    {
        let who = ChatIdentity {
            account,
            ..identity(character, name, zone)
        };
        chat.add("house", who);
    }
    for token in ["0123456789abcdef0123456789abcdef", ""] {
        let mut socket = connect(&server, "house", token).await;
        register(&mut socket, -1, LUNASKAR).await;
        say(&mut socket, GLOBAL, "I am Bora").await;
        socket.expect_quiet().await;
    }
    wait_for_n_logs("no character found for the chat socket", 2).await;
    let mut ali = connect(&server, "house", TOKEN_ALI).await;
    register(&mut ali, -1, LUNASKAR).await;
    is_bound(5101).await;
    say(&mut ali, GLOBAL, "I am Bora").await;
    assert_eq!(heard(&mut ali).await, spoken("Ali", "I am Bora"));
}

/// Waits (bounded) until `count` log lines carry `part`.
async fn wait_for_n_logs(part: &str, count: usize) {
    let deadline = tokio::time::Instant::now() + support::WAIT;
    while support::log_text().matches(part).count() < count {
        assert!(
            tokio::time::Instant::now() < deadline,
            "not {count} lines with {part:?}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// Phase 6 T5's `a_changed_clan_checks_the_binding_again` (carried as A-9, P9-413, to Phase 7 Task 1): after a
/// clan change the registration is judged against the clan World reports now. A client that still names its
/// old clan binds nothing and counts a mismatch; naming the new clan binds it.
#[tokio::test]
async fn a_changed_clan_checks_the_binding_again() {
    let ali = identity(1801, "Ali", DORION);
    let chat = directory(std::slice::from_ref(&ali));
    let server = start_chat(chat.clone(), ROOMY).await;
    // Ali joins clan 12: World's identity says so from now on.
    let joined = ChatIdentity {
        clan_id: 12,
        ..ali.clone()
    };
    chat.set(&ali.name, joined.clone());
    let mut old = connect(&server, &ali.name, "t").await;
    register(&mut old, ali.clan_id, DORION).await;
    wait_for_log(&["kind=\"binding_mismatch\"", "detail=\"clan\""]).await;
    let mut new = connect(&server, &joined.name, "t").await;
    register(&mut new, joined.clan_id, DORION).await;
    is_bound(joined.character).await;
}
