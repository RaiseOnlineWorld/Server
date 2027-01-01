//! The social systems end to end on the booted server (Phase 6 Task 20, closing-scan row P6-C6).
//!
//! Three clients go the way of the game client, each from a loopback address of its own: a session and the
//! selection of its character through World (what the login API does for it), the zone TCP login, then the
//! clan socket (verified by its `session_key` and `character_id`), the chat socket (bound by the address of
//! its zone login and its `ClientRegistration`, K128) and, for the marketplace window, the auction socket.
//! Then, each with its exact values and a guard that it did not happen by accident:
//!
//! - chat: a whisper reaches its target and nobody else, a zone line (Yell) and a global line reach all
//!   three;
//! - party: two invitations and their acceptance over the zone connection (c2s 0x27/0x03 and 0x27/0x04), the
//!   membership record (s2c 0x27/0x06) on each member's own zone connection, World's view of the party, and
//!   a party line in each of the three chat windows;
//! - clan: founded over the clan socket (its price leaves the founder's gold), an invitation accepted, the
//!   clan in the list of the player outside it and its two members in the leader's member list;
//! - market: a buy order in the marketplace window of another player, and an empty list of sales beside it;
//! - friends: an invitation shown and accepted, and each player in the other's list.
//!
//! **What this test cannot drive** is the client's UDP connection. The invitation popup of a party is an
//! RPC on the player's `MMOPlayerState_C` (`ClinetStatePartyInvite`), so the invited client takes the id of
//! the party from World's party updates, which carry the same `InvitePartID`. The orders of the marketplace
//! are UDP RPCs (`ServerBuyPazarKurNative`), so the buy order is written into the database before the boot,
//! where the market's owner reads it at its start (K171); its way in through the instance is ro-game's
//! (`instance/market_desk`). The load part of Task 20 (200 listings and 300 players in one instance) is
//! Phase 8 Task 30 (ro-bench).
//!
//! Needs `RO_TEST_DB_URL` (db category; a missing variable fails, R-TEST-2). The server runs on real
//! sockets and a real database, so the test runs on real time (see `wiring.rs`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod common;
#[path = "e2e_social/restart.rs"]
mod restart;
#[path = "e2e_social/sio.rs"]
mod sio;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use common::{DORION, SHOP_ITEM, WAIT, ZoneClient, account_with_character, certs, config, seed};
use ro_db::market::{ListingId, ListingKind};
use ro_db::test_support::TestDb;
use ro_db::{AccountRow, CharacterRepo, PgCharacterRepo};
use ro_game::party::{PartyId, PartyUpdate};
use ro_game::social::clan::ClanRules;
use ro_game::world::{ChannelKey, ChannelNo, SessionAccount};
use ro_protocol::enums::{EPlayerClass, Nation};
use ro_protocol::socketio::{
    ChatMessage, ChatMessageOut, ClanInvitation, ClientRegistration, CreateClan,
    FriendsInviteReply, FriendsRequest, GetClans, GetMembers, HandshakeLogin, JoinClan, PazarItems,
    PazarMessage, PazarMessageReply, Service,
};
use ro_protocol::tcp::{self, PartyMembershipSet};
use ro_protocol::{CLIENT_BUILD, TcpMessage, facts};
use ro_server::boot::Running;
use ro_server::config::Mode;
use ro_server::shutdown::StopCause;
use ro_social::ClanRole;
use ro_util::CharacterId;
use ro_util::credential::SessionKey;
use serde_json::{Value, json};
use sio::{Sio, SioEvent};
use tokio::sync::broadcast;

/// The loopback addresses the three clients connect from, one each (the chat binds a socket by the
/// address of its player's zone login; three players behind one address in one zone bind nothing, K128).
const ARIA_AT: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 11);
const BRAM_AT: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 12);
const CORA_AT: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 13);

/// The channel of Dorion the test server serves (`common::network_rows`).
const CHANNEL: u16 = 1;

/// The founder's gold before the clan: its price and as much again.
const FOUNDER_GOLD: i64 = 2_000_000;

/// The clan Aria founds.
const CLAN: &str = "Wolves";
const CLAN_SYMBOL: i64 = 3;
const CLAN_TEXT: &str = "We hunt together.";
const CLAN_APPLICATION: i64 = 1;
const CLAN_MIN_LEVEL: i64 = 1;
const CLAN_MIN_POINTS: i64 = 0;

/// Cora's buy order in the marketplace, written before the boot.
const ORDER: ListingId = ListingId(4242);
const ORDER_PRICE: i64 = 150;
const ORDER_AMOUNT: i32 = 4;
/// When it was listed, in Unix seconds (2026-12-20T00:00:00Z).
const LISTED_AT: i64 = 1_797_724_800;
/// Where the figure of Cora's orders stands, in whole centimetres.
const ORDER_PLACE: [i32; 3] = [-103_610, -2_891, -56];

/// The chat lines of the test.
const WHISPER: &str = "only for you";
const ZONE_LINE: &str = "hello Dorion";
const GLOBAL_LINE: &str = "hello world";
const PARTY_LINE: &str = "stay close";

/// How long a link that must stay open is watched.
const QUIET: std::time::Duration = std::time::Duration::from_millis(500);

/// How long one probe of a chat binding waits for its echo: the Say line asks the instance who sees the
/// speaker, which the chat task bounds with its directory timeout (5 s, ours).
const PROBE_WAIT: std::time::Duration = std::time::Duration::from_secs(6);

/// One client: the zone connection, the clan socket and the chat socket of one player.
struct Client {
    /// The character name (`<login>_hero`, `common::new_character`).
    name: String,
    character: CharacterId,
    local: IpAddr,
    key: SessionKey,
    zone: ZoneClient,
    clan: Sio,
    chat: Sio,
}

impl Client {
    /// The character id as the zone connection writes it.
    fn wire_id(&self) -> i32 {
        i32::try_from(self.character.0).unwrap()
    }
}

/// The address the server's side-service listener of `service` is bound to.
fn social_addr(running: &Running, service: Service) -> SocketAddr {
    running
        .addrs()
        .social
        .iter()
        .find(|(of, _)| *of == service)
        .map(|(_, addr)| *addr)
        .unwrap_or_else(|| panic!("no {service:?} listener"))
}

/// The wire zone number of the served channel of Dorion: what `ClientRegistration.zoneID` names.
fn zone_number() -> i32 {
    ChannelNo::new(CHANNEL)
        .and_then(|channel| ChannelKey::new(DORION, channel).wire_zone_number())
        .unwrap()
        .0
}

/// The level of the founder in these tests: none is needed (K401 (2)), so the first.
const FOUNDER_LEVEL: i32 = 1;

/// The founder can found a clan: twice the price in gold (no level is asked, K401 (2)).
async fn ready_to_found(db: &TestDb, founder: CharacterId) {
    let pool = db.pool();
    sqlx::query("INSERT INTO content.level_exp VALUES ($1, 1000) ON CONFLICT DO NOTHING")
        .bind(FOUNDER_LEVEL)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE game.character SET level = $2, gold = $3 WHERE character_id = $1")
        .bind(founder.0)
        .bind(FOUNDER_LEVEL)
        .bind(FOUNDER_GOLD)
        .execute(pool)
        .await
        .unwrap();
}

/// Cora's buy order and the place of its figure, as the market repository writes them
/// (`docs/data/tables/market_listing.md`, `market_order_place.md`): the ordered item in the database's
/// content (every NOT NULL column with its zero value, as `wiring/web_shop.rs` does), the place, the order
/// holding the gold of what is open.
async fn seed_buy_order(db: &TestDb, owner: CharacterId) {
    let pool = db.pool();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DO $$ DECLARE c text; v text; BEGIN \
         SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                string_agg(CASE WHEN column_name = 'item_id' THEN '{}' \
                WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
         FROM information_schema.columns WHERE table_schema = 'content' \
         AND table_name = 'item' AND is_nullable = 'NO'; \
         EXECUTE format('INSERT INTO content.item (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); \
         END $$",
        SHOP_ITEM.0
    )))
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO game.market_order_place \
         (character_id, zone_id, channel, position_x, position_y, position_z, yaw) \
         VALUES ($1, $2, $3, $4, $5, $6, 0)",
    )
    .bind(owner.0)
    .bind(DORION.0)
    .bind(i16::try_from(CHANNEL).unwrap())
    .bind(ORDER_PLACE[0])
    .bind(ORDER_PLACE[1])
    .bind(ORDER_PLACE[2])
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO game.market_listing \
         (market_listing_id, character_id, kind, stall_character_id, item_id, unit_price, \
          amount_left, item_serial, escrow_gold, listed_at, expires_at) \
         VALUES ($1, $2, $3, NULL, $4, $5, $6, NULL, $7, to_timestamp($8::bigint), \
                 now() + interval '7 days')",
    )
    .bind(ORDER.0)
    .bind(owner.0)
    .bind(ListingKind::BuyOrder.code())
    .bind(SHOP_ITEM.0)
    .bind(ORDER_PRICE)
    .bind(ORDER_AMOUNT)
    .bind(ORDER_PRICE * i64::from(ORDER_AMOUNT))
    .bind(LISTED_AT)
    .execute(pool)
    .await
    .unwrap();
}

/// [`enter_as`] of a character in no clan yet.
async fn enter(
    running: &Running,
    tls: &Arc<rustls::ClientConfig>,
    local: Ipv4Addr,
    who: (AccountRow, CharacterId),
) -> Client {
    let (client, login) = enter_as(running, tls, local, who).await;
    assert!(login["clan"].is_null(), "no clan yet: {login}");
    client
}

/// Opens a session and selects the character through World, logs in at the zone endpoint from `local`,
/// opens the clan socket and waits for its `handshake_login`, opens the chat socket. Returns the client and
/// the `handshake_login`, whose `clan` names the character's clan.
async fn enter_as(
    running: &Running,
    tls: &Arc<rustls::ClientConfig>,
    local: Ipv4Addr,
    (account, character): (AccountRow, CharacterId),
) -> (Client, Value) {
    let local = IpAddr::V4(local);
    let world = running.world();
    let key = world
        .open_session(SessionAccount::from(&account))
        .await
        .unwrap();
    world.select(account.id, &key, character).await.unwrap();
    let mut zone = ZoneClient::connect_from(running.addrs().zone[0].tcp, local).await;
    zone.login(&account, character, key.as_str()).await;
    let name = format!("{}_hero", account.login_name);

    let query = format!("&session_key={}&character_id={}", key.as_str(), character.0);
    let clan_addr = social_addr(running, Service::Clan);
    let host = facts::SOCKETIO_CLAN_HOST;
    let mut clan = Sio::connect(&name, local, clan_addr, host, tls, &query).await;
    let (login, _) = clan
        .until("handshake_login", |event, data| {
            event == HandshakeLogin::EVENT && data["sub_type"] == json!("handshake_login")
        })
        .await;
    assert_eq!(login["character"]["id"], json!(character.0), "{login}");
    assert_eq!(
        login["character"]["user_id"],
        json!(account.id.0),
        "{login}"
    );
    assert_eq!(login["character"]["name"], json!(name), "{login}");

    let chat_addr = social_addr(running, Service::ChatAuction);
    let host = facts::SOCKETIO_CHAT_HOST;
    let chat = Sio::connect(&name, local, chat_addr, host, tls, "").await;
    let client = Client {
        name,
        character,
        local,
        key,
        zone,
        clan,
        chat,
    };
    (client, login)
}

/// The s2c `chatMessage` of `sender`'s line `text` of `message_type`: the sender's identity as the server
/// knows it, `channelId` "0" (no Guild line here), no game master.
fn line_of(sender: &Client, message_type: i32, text: &str) -> ChatMessageOut {
    ChatMessageOut::new(
        sender.character.0.to_string(),
        sender.name.clone(),
        i32::from(Nation::Karus as u8),
        "0".to_owned(),
        ChatMessageOut::IS_GM_PLAYER,
        message_type,
        text.to_owned(),
    )
}

/// A chat line as the client writes it: `MessageType` a JSON float.
fn chat_line(message_type: i32, text: &str) -> Value {
    json!({"Message": text, "MessageType": f64::from(message_type)})
}

/// Whether an event is the s2c `chatMessage` with `text`.
fn is_line(event: &str, data: &Value, text: &str) -> bool {
    event == ChatMessageOut::EVENT && data["Message"] == json!(text)
}

/// The chat lines among `events` that carry `text`.
fn lines_with(events: &[SioEvent], text: &str) -> usize {
    events
        .iter()
        .filter(|(event, data)| is_line(event, data, text))
        .count()
}

/// The chat line with `text` that `client` receives, read as the struct of the catalog.
async fn receive_line(client: &mut Client, text: &str) -> (ChatMessageOut, Vec<SioEvent>) {
    let (data, before) = client
        .chat
        .until(text, |event, data| is_line(event, data, text))
        .await;
    (serde_json::from_value(data).unwrap(), before)
}

/// Registers the chat socket as the client does at its connect and waits until it is bound: a Say line
/// without `IRP` reaches its speaker alone, and only from a bound socket (an unbound socket's line is
/// refused). A registration is answered by nothing, so the probe is the way to see the binding.
async fn register(client: &mut Client) {
    let registration = json!({
        "clanID": facts::TCP_PLAYER_ID_NONE.to_string(),
        "zoneID": zone_number().to_string(),
    });
    client.chat.emit(ClientRegistration::EVENT, registration);
    let deadline = tokio::time::Instant::now() + WAIT;
    for attempt in 0_u32.. {
        let probe = format!("probe {attempt}");
        let say = ChatMessage::MESSAGE_TYPE_SAY;
        client.chat.emit(ChatMessage::EVENT, chat_line(say, &probe));
        loop {
            let Some((event, data)) = client.chat.next_within(PROBE_WAIT).await else {
                break;
            };
            if is_line(&event, &data, &probe) {
                let echo: ChatMessageOut = serde_json::from_value(data).unwrap();
                assert_eq!(echo, line_of(client, say, &probe));
                return;
            }
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the chat socket of {} was not bound within {WAIT:?}",
            client.name
        );
    }
}

/// The first s2c message on `zone` that `wanted` accepts, with every message before it; fails the test,
/// naming `what`, when the connection closes or none comes in time.
async fn zone_until(
    zone: &mut ZoneClient,
    what: &str,
    wanted: impl Fn(&TcpMessage) -> bool,
) -> (TcpMessage, Vec<TcpMessage>) {
    let deadline = tokio::time::Instant::now() + WAIT;
    let mut before = Vec::new();
    loop {
        let msg = zone
            .recv()
            .await
            .unwrap_or_else(|| panic!("the zone connection closed before {what}"));
        if wanted(&msg) {
            return (msg, before);
        }
        before.push(msg);
        assert!(
            tokio::time::Instant::now() < deadline,
            "no {what} within {WAIT:?}"
        );
    }
}

/// The party World invited `to` into, from World's party updates (the client reads the same id from its
/// invitation popup, a UDP call).
async fn invited(updates: &mut broadcast::Receiver<PartyUpdate>, to: CharacterId) -> PartyId {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let update = tokio::time::timeout_at(deadline, updates.recv())
            .await
            .unwrap_or_else(|_| panic!("no invitation of {to:?} within {WAIT:?}"))
            .unwrap();
        if let PartyUpdate::Invited { invite, to: who } = update
            && who == to
        {
            return invite.party;
        }
    }
}

/// The member's own membership record of `party` on its zone connection (s2c 0x27/0x06); every such
/// record before it names the same party.
async fn membership(client: &mut Client, party: PartyId, is_leader: bool) -> PartyMembershipSet {
    let what = format!("the party record of {}", client.name);
    let (msg, before) = zone_until(&mut client.zone, &what, |msg| {
        matches!(msg, TcpMessage::PartyMembershipSet(m)
            if m.party_id == party.0 && m.is_party_leader == is_leader)
    })
    .await;
    for earlier in &before {
        if let TcpMessage::PartyMembershipSet(m) = earlier {
            assert_eq!(m.party_id, party.0, "{} saw another party", client.name);
        }
    }
    match msg {
        TcpMessage::PartyMembershipSet(m) => m,
        other => panic!("not a membership record: {other:?}"),
    }
}

/// c2s 0x27/0x03: invite `to` into the party.
fn party_invite(to: &Client) -> TcpMessage {
    TcpMessage::PartyInvite(tcp::PartyInvite {
        user_id: to.wire_id(),
    })
}

/// Whether an event of the clan socket is a `message` whose `event` key is `inner`.
fn is_message(event: &str, data: &Value, inner: &str) -> bool {
    event == HandshakeLogin::EVENT && data["event"] == json!(inner)
}

#[tokio::test]
async fn three_players_meet_on_every_social_way() {
    let db = TestDb::pooled().await;
    seed(&db).await;
    common::seed_network(&db, Mode::Development).await;
    let rules = ClanRules::default();
    let aria = account_with_character(&db, "Aria").await;
    let bram = account_with_character(&db, "Bram").await;
    let cora = account_with_character(&db, "Cora").await;
    ready_to_found(&db, aria.1).await;
    seed_buy_order(&db, cora.1).await;
    let certs = certs();
    let logs = tempfile::tempdir().unwrap();
    let running = common::boot_retrying(&db, || {
        config(&db, Mode::Development, CLIENT_BUILD, logs.path(), &certs)
    })
    .await
    .unwrap();
    let tls = sio::trusting(&certs.cert_der);

    let mut a = enter(&running, &tls, ARIA_AT, aria).await;
    let mut b = enter(&running, &tls, BRAM_AT, bram).await;
    let mut c = enter(&running, &tls, CORA_AT, cora).await;
    for client in [&mut a, &mut b, &mut c] {
        register(client).await;
    }

    chat(&mut a, &mut b, &mut c).await;
    party(&running, &mut a, &mut b, &mut c).await;
    clan(&mut a, &mut b, &mut c).await;
    market(&running, &tls, &b, &c).await;
    friends(&mut a, &mut c).await;

    let founder = a.character;
    drop((a, b, c));
    let report = running.shutdown(StopCause::Requested).await;
    assert_eq!(report.instances, 1);
    // The price of the clan left the founder's gold, and nothing else did.
    let stored = PgCharacterRepo::new(db.pool().clone())
        .load(founder)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.gold, FOUNDER_GOLD - rules.create_cost);
}

/// Phase 8 Task 19, "a kick closes every link": the admin API's kick of a player ends it as a normal leave,
/// World ends its login session, and with it its Socket.IO connections (the clan socket and the bound chat
/// socket), and its zone TCP connection closes. Another player keeps all of its links and its session. The
/// UDP link is not driven here: ro-game's `gm::a_kick_closes_the_tcp_and_udp_links_and_ends_the_session`
/// proves that the endpoint is told to forget it.
#[tokio::test]
async fn a_kick_closes_tcp_udp_and_sockets() {
    let db = TestDb::pooled().await;
    seed(&db).await;
    common::seed_network(&db, Mode::Development).await;
    let aria = account_with_character(&db, "Aria").await;
    let bram = account_with_character(&db, "Bram").await;
    let certs = certs();
    let logs = tempfile::tempdir().unwrap();
    let running = common::boot_retrying(&db, || {
        config(&db, Mode::Development, CLIENT_BUILD, logs.path(), &certs)
    })
    .await
    .unwrap();
    let tls = sio::trusting(&certs.cert_der);
    let mut a = enter(&running, &tls, ARIA_AT, aria).await;
    let mut b = enter(&running, &tls, BRAM_AT, bram).await;
    for client in [&mut a, &mut b] {
        register(client).await;
    }
    let world = running.world();
    // Vacuum guard: both sessions are live before the kick.
    assert!(world.session_account(&a.key).await.is_ok());

    let answer = reqwest::Client::new()
        .post(format!("http://{}/cmd/kick", running.admin_addr()))
        .json(&json!({ "args": [a.character.0.to_string()] }))
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status().as_u16(), 200);
    let body: Value = answer.json().await.unwrap();
    assert_eq!(body["accepted"], json!(true), "{body}");

    // The zone TCP connection closes (what was queued for the player still arrives first).
    let mut read = 0_u32;
    while a.zone.recv().await.is_some() {
        read += 1;
        assert!(
            read < 10_000,
            "the zone connection of the kicked player stays open"
        );
    }
    assert!(
        a.clan.closed_within(WAIT).await,
        "the clan socket stayed open"
    );
    assert!(
        a.chat.closed_within(WAIT).await,
        "the chat socket stayed open"
    );
    assert!(
        world.session_account(&a.key).await.is_err(),
        "World still knows the kicked player's session"
    );

    // Another player keeps its links and its session.
    assert!(
        !b.clan.closed_within(QUIET).await,
        "another player's clan socket"
    );
    assert!(
        !b.chat.closed_within(QUIET).await,
        "another player's chat socket"
    );
    assert!(world.session_account(&b.key).await.is_ok());
    assert!(world.instance_of(b.character).await.unwrap().is_some());

    drop((a, b));
    let report = running.shutdown(StopCause::Requested).await;
    assert_eq!(report.instances, 1);
}

/// A whisper reaches its target alone (no echo to its sender, official session 3 S3.1); a zone line and a
/// global line reach all three, each with the speaker's identity.
async fn chat(a: &mut Client, b: &mut Client, c: &mut Client) {
    let whisper = ChatMessage::MESSAGE_TYPE_WHISPER;
    let mut line = chat_line(whisper, WHISPER);
    line["RMP"] = json!(b.character.0.to_string());
    a.chat.emit(ChatMessage::EVENT, line);
    let (got, _) = receive_line(b, WHISPER).await;
    assert_eq!(got, line_of(a, whisper, WHISPER));

    // Bram speaks only after the whisper reached him, and the chat task delivers in order: whoever got the
    // whisper got it before this line.
    let yell = ChatMessage::MESSAGE_TYPE_YELL;
    let mut line = chat_line(yell, ZONE_LINE);
    line["IRP"] = json!([
        a.character.0.to_string(),
        b.character.0.to_string(),
        c.character.0.to_string(),
    ]);
    b.chat.emit(ChatMessage::EVENT, line);
    let expected = line_of(b, yell, ZONE_LINE);
    for client in [&mut *a, &mut *b, &mut *c] {
        let (got, before) = receive_line(client, ZONE_LINE).await;
        assert_eq!(got, expected, "{}", client.name);
        assert_eq!(
            lines_with(&before, WHISPER),
            0,
            "{} heard the whisper",
            client.name
        );
    }

    let global = ChatMessage::MESSAGE_TYPE_GLOBAL;
    c.chat
        .emit(ChatMessage::EVENT, chat_line(global, GLOBAL_LINE));
    let expected = line_of(c, global, GLOBAL_LINE);
    for client in [&mut *a, &mut *b, &mut *c] {
        let (got, _) = receive_line(client, GLOBAL_LINE).await;
        assert_eq!(got, expected, "{}", client.name);
    }
}

/// Aria invites Bram, then Cora, over the zone connection; each accepts. Every member gets its own
/// membership record, World knows the party of three with Aria leading, and Aria's party line reaches all
/// three chat windows.
async fn party(running: &Running, a: &mut Client, b: &mut Client, c: &mut Client) {
    let world = running.world();
    let mut updates = world.subscribe_party();
    assert_eq!(world.party_of(a.character).await.unwrap(), None);

    a.zone.send(&party_invite(b)).await;
    let party = invited(&mut updates, b.character).await;
    let accept = tcp::PartyInviteAccept {
        invite_part_id: party.0,
    };
    b.zone.send(&TcpMessage::PartyInviteAccept(accept)).await;
    let leader = membership(a, party, true).await;
    let first = membership(b, party, false).await;

    a.zone.send(&party_invite(c)).await;
    assert_eq!(invited(&mut updates, c.character).await, party);
    let accept = tcp::PartyInviteAccept {
        invite_part_id: party.0,
    };
    c.zone.send(&TcpMessage::PartyInviteAccept(accept)).await;
    let second = membership(c, party, false).await;
    // Three players, three actors.
    let mut actors = vec![leader.actor_id, first.actor_id, second.actor_id];
    actors.sort_unstable();
    actors.dedup();
    assert_eq!(actors.len(), 3, "{actors:?}");

    let view = world.party_of(b.character).await.unwrap().unwrap();
    assert_eq!((view.id, view.leader), (party, a.character));
    let members: Vec<CharacterId> = view.members.iter().map(|m| m.character).collect();
    assert_eq!(members, [a.character, b.character, c.character]);

    let kind = ChatMessage::MESSAGE_TYPE_PARTY;
    a.chat.emit(ChatMessage::EVENT, chat_line(kind, PARTY_LINE));
    let expected = line_of(a, kind, PARTY_LINE);
    for client in [&mut *a, &mut *b, &mut *c] {
        let (got, _) = receive_line(client, PARTY_LINE).await;
        assert_eq!(got, expected, "{}", client.name);
    }
}

/// Aria founds the clan over the clan socket and invites Bram, who accepts; Cora, outside it, finds it in
/// the list with its two members, and Aria's member list shows both with their ranks.
async fn clan(a: &mut Client, b: &mut Client, c: &mut Client) {
    let form = json!({
        "name": CLAN,
        "symbol": CLAN_SYMBOL,
        "description": CLAN_TEXT,
        "application_type": CLAN_APPLICATION,
        "min_point": CLAN_MIN_POINTS,
        "min_level": CLAN_MIN_LEVEL,
    });
    a.clan.emit(CreateClan::EVENT, form);
    let (founded, _) = a
        .clan
        .until("the founder's join-clan", |event, data| {
            is_message(event, data, "join-clan")
        })
        .await;
    let joined_text = format!("You are in the clan {CLAN} now.");
    assert_eq!(founded["text"], json!(joined_text), "{founded}");
    let view = &founded["clan"];
    let clan_id = view["id"].as_i64().unwrap();
    assert!(clan_id > 0, "{view}");
    let nation = i64::from(Nation::Karus as u8);
    let expected = [
        ("name", json!(CLAN)),
        ("nation", json!(nation)),
        ("symbol", json!(CLAN_SYMBOL.to_string())),
        ("description", json!(CLAN_TEXT)),
        ("leader", json!(a.character.0)),
        ("leader_name", json!(a.name)),
        ("parent_id", json!(0)),
        ("grade", json!(0)),
        ("application_type", json!(CLAN_APPLICATION)),
        ("min_level", json!(CLAN_MIN_LEVEL)),
        ("min_point", json!(CLAN_MIN_POINTS)),
        ("total_member", json!(1)),
    ];
    for (key, value) in &expected {
        assert_eq!(&view[*key], value, "{key} of {view}");
    }

    a.clan.emit(
        ro_protocol::socketio::ClanInvite::EVENT,
        json!({"id": b.character.0}),
    );
    let (asked, _) = b
        .clan
        .until("the clan invitation", |event, data| {
            event == ClanInvitation::EVENT && data["type"] == json!("invite")
        })
        .await;
    let invitation =
        ClanInvitation::new(CLAN.to_owned(), a.name.clone(), a.character.0.to_string());
    assert_eq!(asked, serde_json::to_value(&invitation).unwrap());
    b.clan
        .emit(JoinClan::EVENT, json!({"hash": invitation.hash}));
    let (joined, _) = b
        .clan
        .until("the newcomer's join-clan", |event, data| {
            is_message(event, data, "join-clan")
        })
        .await;
    assert_eq!(joined["text"], json!(joined_text), "{joined}");
    assert_eq!(joined["clan"]["id"], json!(clan_id), "{joined}");
    assert_eq!(joined["clan"]["total_member"], json!(2), "{joined}");

    c.clan.emit(GetClans::EVENT, json!({"search": CLAN}));
    let (listed, _) = c
        .clan
        .until("the clan list", |event, data| {
            is_message(event, data, GetClans::EVENT)
        })
        .await;
    let rows = listed["results"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{listed}");
    let row = &rows[0];
    let expected = [
        ("id", json!(clan_id)),
        ("name", json!(CLAN)),
        ("grade", json!(0)),
        ("ranking", json!(1)),
        ("min_level", json!(CLAN_MIN_LEVEL)),
        ("min_point", json!(CLAN_MIN_POINTS)),
        ("application_type", json!(CLAN_APPLICATION)),
        ("total_member", json!(2)),
        ("max_member", json!(rules_member_limit())),
        ("total_bp", json!("0")),
    ];
    for (key, value) in &expected {
        assert_eq!(&row[*key], value, "{key} of {row}");
    }

    a.clan.emit(GetMembers::EVENT, json!({}));
    let (members, _) = a
        .clan
        .until("the member list", |event, data| {
            is_message(event, data, GetMembers::EVENT)
        })
        .await;
    let rows = members["members"].as_array().unwrap();
    // The rows in the order of the character ids: Aria's account and character were made first.
    let shown: Vec<(Value, Value, Value, Value, Value)> = rows
        .iter()
        .map(|row| {
            (
                row["character_id"].clone(),
                row["name"].clone(),
                row["role"].clone(),
                row["nclan_id"].clone(),
                row["is_online"].clone(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            (
                json!(a.character.0),
                json!(a.name),
                json!(ClanRole::Leader.code()),
                json!(clan_id),
                json!(1)
            ),
            (
                json!(b.character.0),
                json!(b.name),
                json!(ClanRole::Member.code()),
                json!(clan_id),
                json!(1)
            ),
        ],
        "{members}"
    );
}

/// The members a clan without a Main Hall takes (`ClanRules::member_limit`).
fn rules_member_limit() -> i64 {
    ClanRules::default().member_limit
}

/// Bram's marketplace window: the auction socket names his session, then asks for the buy orders (Cora's
/// order, with its price, pieces and place) and for the sales (none).
async fn market(running: &Running, tls: &Arc<rustls::ClientConfig>, b: &Client, c: &Client) {
    let addr = social_addr(running, Service::ChatAuction);
    let host = facts::SOCKETIO_AUCTION_HOST;
    let who = format!("{} (marketplace)", b.name);
    let mut window = Sio::connect(&who, b.local, addr, host, tls, "").await;
    let claim = json!({
        "character_id": b.character.0.to_string(),
        "session_key": b.key.as_str(),
        "hash": ro_social::registration_hash(&common::chat_salt(), b.character.0, b.key.as_str()),
    });
    window.emit(PazarItems::EVENT, claim);
    let ask = |list: i32| {
        json!({
            "MessageType": PazarMessage::MESSAGE_TYPE_OPEN,
            "PazarType": list,
            "ZoneId": zone_number(),
        })
    };
    let buy_orders = PazarMessage::PAZAR_TYPE_BUY_ORDERS;
    window.emit(PazarMessage::EVENT, ask(buy_orders));
    let (list, _) = window
        .until("the buy orders", |event, data| {
            event == PazarMessageReply::EVENT && data["PazarType"] == json!(buy_orders)
        })
        .await;
    assert_eq!(list["opType"], json!("GetAllItems"), "{list}");
    let entries = list["data"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{list}");
    let entry = &entries[0];
    assert_eq!(entry["PlayerID"], json!(c.character.0), "{entry}");
    assert_eq!(entry["ZoneID"], json!(zone_number()), "{entry}");
    assert_eq!(entry["UnixTime"], json!(LISTED_AT), "{entry}");
    let info: Value = serde_json::from_str(entry["MerchantInfo"].as_str().unwrap()).unwrap();
    assert_eq!(info["fPlayerName"], json!(c.name), "{info}");
    assert_eq!(info["ownerPlayerId"], json!(c.character.0), "{info}");
    let [x, y, z] = ORDER_PLACE;
    let at = json!({"x": x, "y": y, "z": z});
    assert_eq!(info["spawnLocation"]["translation"], at, "{info}");
    let lines = info["pazarItemler"].as_array().unwrap();
    assert_eq!(lines.len(), 1, "{info}");
    let line = &lines[0];
    assert_eq!(line["price"], json!(ORDER_PRICE.to_string()), "{line}");
    let items = &line["items"];
    assert_eq!(items["itemNum"], json!(SHOP_ITEM.0), "{line}");
    assert_eq!(items["amount"], json!(ORDER_AMOUNT), "{line}");
    assert_eq!(items["slotNumber"], json!(0), "{line}");
    // The serial number of a line of the marketplace is its order's number.
    assert_eq!(items["serialNum"], json!(ORDER.0.to_string()), "{line}");

    // Nobody sells anything: the order is a buy order and nothing else.
    let sales = PazarMessage::PAZAR_TYPE_SALES;
    window.emit(PazarMessage::EVENT, ask(sales));
    let (list, _) = window
        .until("the sales", |event, data| {
            event == PazarMessageReply::EVENT && data["PazarType"] == json!(sales)
        })
        .await;
    assert_eq!(list["data"], json!([]), "{list}");
}

/// Aria asks Cora to be friends; Cora sees the invitation and accepts it; each is in the other's list.
async fn friends(a: &mut Client, c: &mut Client) {
    let is_list = |event: &str, data: &Value| {
        is_message(event, data, FriendsRequest::EVENT) && data["action"] == json!("list")
    };
    let invite = json!({"action": "invite", "name": c.name});
    a.clan.emit(FriendsRequest::EVENT, invite);
    // The answer to an invitation is the list as it is: still empty, and no refusal before it.
    let (list, before) = a.clan.until("the list after the invitation", is_list).await;
    assert_eq!(list["results"], json!([]), "{list}");
    let refusals: Vec<_> = before
        .iter()
        .filter(|(event, data)| is_message(event, data, FriendsRequest::EVENT))
        .collect();
    assert!(refusals.is_empty(), "{refusals:?}");

    let (asked, _) = c
        .clan
        .until("the friend invitation", |event, data| {
            is_message(event, data, "friend")
        })
        .await;
    assert_eq!(asked["type"], json!("success"), "{asked}");
    assert_eq!(asked["name"], json!(a.name), "{asked}");
    let hash = asked["hash"].as_str().unwrap().to_owned();
    assert!(!hash.is_empty(), "{asked}");

    c.clan.emit(
        FriendsRequest::EVENT,
        json!({"action": "accept", "hash": hash}),
    );
    let (said, _) = c
        .clan
        .until("the line of the acceptance", |event, data| {
            is_message(event, data, FriendsRequest::EVENT) && data["action"] == json!("accept")
        })
        .await;
    let text = format!("{} is your friend now.", a.name);
    let reply = FriendsInviteReply::new("accept".to_owned(), text);
    assert_eq!(said, serde_json::to_value(&reply).unwrap());
    let (list, _) = c.clan.until("Cora's list", is_list).await;
    assert_eq!(friends_shown(&list), [friend(a)], "{list}");

    a.clan
        .emit(FriendsRequest::EVENT, json!({"action": "list"}));
    let (list, _) = a.clan.until("Aria's list", is_list).await;
    assert_eq!(friends_shown(&list), [friend(c)], "{list}");
}

/// The keys of a friend list entry the test knows, of every entry of `list` (`created_at`, the time of the
/// friendship, is left out).
fn friends_shown(list: &Value) -> Vec<Value> {
    let keys = ["id", "target_character_id", "name", "class", "is_online"];
    let entries = list["results"].as_array().unwrap();
    entries
        .iter()
        .map(|entry| keys.iter().map(|key| (*key, entry[*key].clone())).collect())
        .map(|pairs: Vec<(&str, Value)>| {
            Value::Object(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
        })
        .collect()
}

/// What a friend list shows of `client` while it plays, on the keys of [`friends_shown`].
fn friend(client: &Client) -> Value {
    json!({
        "id": client.character.0,
        "target_character_id": client.character.0,
        "name": client.name,
        "class": i64::from(EPlayerClass::Warlord as u8),
        "is_online": 1,
    })
}
