//! The lucky draw and the spin board on the clan socket (Phase 7 Tasks 28 and 30b) end to end on loopback. The test
//! is the server behind them.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod support;

use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use ro_protocol::facts;
use ro_protocol::socketio::{
    ClanDungeonReply, ClanDungeonReplyClan, GetClan, GuildBoss, GuildBossControl, GuildBossState,
};
use ro_social::king::{KingNames, KingReply, KingRequest};
use ro_social::lucky::{LuckyReply, LuckyRequest, PrizeItem, REQUEST_EVENT, WinnerEntry};
use ro_social::spin::{COIN_WHEEL, SpinAnswer, SpinAsk, SpinReward};
use ro_social::{BossAsk, BossDesk, BossRoom, GameDesk, KingDesk, LuckyAnswer};
use serde_json::{Value, json};
use support::{KNOWN_CHARACTER, KNOWN_SESSION, Running, SioClient, end_session, start};

const CLAN: &str = "clan.riseonlineworld.com";
const CHEST: SpinReward = SpinReward {
    item: 385_054_000,
    count: 1,
    duration: 1,
    expires: 0,
    rental: 0,
    flag: 0,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Lucky(LuckyRequest),
    Spin(SpinAsk),
}

/// Keeps what was asked; the wheel gives [`CHEST`] as long as `is_rich`.
#[derive(Default)]
struct Desk {
    asked: Mutex<Vec<(i64, Asked)>>,
    is_rich: bool,
}

impl GameDesk for Desk {
    fn lucky(&self, by: i64, ask: LuckyRequest) -> BoxFuture<'static, Option<LuckyAnswer>> {
        self.asked.lock().unwrap().push((by, Asked::Lucky(ask)));
        let answer = match ask {
            LuckyRequest::Winners { .. } => Some(LuckyAnswer::Shown(LuckyReply::Winners {
                winners: vec![WinnerEntry {
                    name: "Bea".to_owned(),
                    deposit: 3,
                    rewards: vec![PrizeItem::new(385_166_000, 1, 1)],
                }],
                event: REQUEST_EVENT,
            })),
            LuckyRequest::Join { id: 9, .. } => Some(LuckyAnswer::Line {
                is_success: false,
                text: "Over.".to_owned(),
            }),
            LuckyRequest::Join { .. } => None,
            _ => Some(LuckyAnswer::Shown(LuckyReply::List {
                results: Vec::new(),
                event: REQUEST_EVENT,
            })),
        };
        Box::pin(std::future::ready(answer))
    }

    fn spin(&self, by: i64, ask: SpinAsk) -> BoxFuture<'static, Option<SpinAnswer>> {
        self.asked.lock().unwrap().push((by, Asked::Spin(ask)));
        let answer = match ask {
            SpinAsk::Games => SpinAnswer::Games(vec![(COIN_WHEEL, vec![CHEST])]),
            SpinAsk::Balance => SpinAnswer::Balance(7),
            SpinAsk::Play { .. } if self.is_rich => SpinAnswer::Won(CHEST),
            SpinAsk::Play { .. } => SpinAnswer::Refused("Too poor.".to_owned()),
            SpinAsk::History { .. } => SpinAnswer::History(vec![CHEST]),
        };
        Box::pin(std::future::ready(Some(answer)))
    }
}

async fn connect(server: &Running, key: &str) -> SioClient {
    let query = format!("&character_id={KNOWN_CHARACTER}&session_key={key}");
    let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), &query).await;
    let (_, data) = client.next_event().await;
    assert_eq!(data["sub_type"], json!("handshake_login"));
    client
}

async fn answer(client: &mut SioClient, event: &str, payload: Value) -> Value {
    client.emit(event, payload).await;
    let (name, data) = client.next_event().await;
    assert_eq!(name, format!("{event}-message"));
    data
}

// covers: socketio:clan.c2s.spin socketio:clan.s2c.spin_games socketio:clan.s2c.spin_won
// covers: socketio:clan.s2c.spin_balance socketio:clan.s2c.spin_history
#[tokio::test]
async fn a_spin_is_answered_with_its_prize_and_the_new_balance() {
    let server = start().await;
    let desk = Arc::new(Desk {
        is_rich: true,
        ..Desk::default()
    });
    server.clans.open_games(desk.clone());
    let mut client = connect(&server, KNOWN_SESSION).await;
    let games = answer(&mut client, "spin", json!({"action": "games"})).await;
    assert_eq!(games["games"][0]["id"], json!(5));
    let play = json!({"action": "play", "id": "5"});
    let won = answer(&mut client, "spin", play).await;
    assert_eq!(won["reward"]["icon_id"], json!("385054000"));
    let (_, balance) = client.next_event().await;
    assert_eq!(
        (&balance["action"], &balance["coin"]),
        (&json!("balance"), &json!(7))
    );
    let past = json!({"action": "history", "game_id": "5"});
    let past = answer(&mut client, "spin", past).await;
    assert_eq!(past["results"][0]["item_id"], json!("385054000"));
    let by = |ask| (KNOWN_CHARACTER, Asked::Spin(ask));
    assert_eq!(
        *desk.asked.lock().unwrap(),
        [
            by(SpinAsk::Games),
            by(SpinAsk::Play { wheel: 5 }),
            by(SpinAsk::Balance),
            by(SpinAsk::History { wheel: 5 }),
        ]
    );
}

// covers: socketio:clan.s2c.spin_line socketio:clan.s2c.lucky_line
#[tokio::test]
async fn a_refusal_is_a_line_and_changes_no_balance() {
    let server = start().await;
    server.clans.open_games(Arc::new(Desk::default()));
    let mut client = connect(&server, KNOWN_SESSION).await;
    let play = json!({"action": "play", "id": "5"});
    let refused = answer(&mut client, "spin", play).await;
    assert_eq!(refused, json!({"type": "error", "message": "Too poor."}));
    let join = json!({"action": "join", "id": "9"});
    let over = answer(&mut client, "lucky", join).await;
    assert_eq!(over, json!({"type": "error", "message": "Over."}));
    client.expect_quiet().await;
}

// covers: socketio:clan.c2s.lucky socketio:clan.s2c.lucky_winners socketio:clan.s2c.lucky_joined_news
#[tokio::test]
async fn the_lists_of_the_lucky_draw_and_its_news() {
    let server = start().await;
    let desk = Arc::new(Desk::default());
    server.clans.open_games(desk.clone());
    let mut client = connect(&server, KNOWN_SESSION).await;
    let winners = json!({"action": "winners", "id": "479"});
    let shown = answer(&mut client, "lucky", winners).await;
    assert_eq!(
        shown["winnersData"],
        json!([{ "name": "Bea", "deposit": 3, "rewards": [{
            "ITEM_ID": "385166000", "COUNT": "1", "DURATION": "1", "EXP": "0", "FLAG": "0", "RENTAL": "0",
        }] }])
    );
    // A ticket that is under way: the game says what became of it, and every socket hears of the sale.
    client
        .emit("lucky", json!({"action": "join", "id": "479"}))
        .await;
    client.expect_quiet().await;
    server.clans.lucky_news(&LuckyReply::LuckyJoined {
        max_joiner: 10,
        active_lucky_id: 479,
        current_joiner: 2,
        results: Vec::new(),
        event: REQUEST_EVENT,
    });
    let (name, news) = client.next_event().await;
    assert_eq!(name, "lucky-message");
    assert_eq!(
        (&news["action"], &news["current_joiner"]),
        (&json!("lucky_joined"), &json!(2))
    );
}

/// P9-500: the news of a sale names its buyers, so only a socket whose `handshake_login` verified its session
/// hears it; a socket without a session key and one whose key names no session do not.
#[tokio::test]
async fn the_lucky_news_reaches_only_verified_sockets() {
    let server = start().await;
    let mut verified = connect(&server, KNOWN_SESSION).await;
    let mut bare = SioClient::connect(server.clan, CLAN, Some(&server.cert), "").await;
    let query = format!("&character_id={KNOWN_CHARACTER}&session_key=NoSuchSession");
    let mut wrong_key = SioClient::connect(server.clan, CLAN, Some(&server.cert), &query).await;
    // Both strangers are connected and were told nothing.
    bare.expect_quiet().await;
    wrong_key.expect_quiet().await;
    server.clans.lucky_news(&LuckyReply::LuckyJoined {
        max_joiner: 10,
        active_lucky_id: 479,
        current_joiner: 1,
        results: Vec::new(),
        event: REQUEST_EVENT,
    });
    // Vacuum guard: the news went out, to the verified socket.
    let (name, news) = verified.next_event().await;
    assert_eq!(
        (name.as_str(), &news["action"]),
        ("lucky-message", &json!("lucky_joined"))
    );
    bare.expect_quiet().await;
    wrong_key.expect_quiet().await;
}

/// A payment is asked for only when the session still plays the character; what is malformed is dropped.
#[tokio::test]
async fn nobody_pays_with_a_login_that_is_over() {
    let server = start().await;
    let desk = Arc::new(Desk {
        is_rich: true,
        ..Desk::default()
    });
    server.clans.open_games(desk.clone());
    let key = format!("{KNOWN_SESSION}-games-over");
    let mut client = connect(&server, &key).await;
    for (event, payload) in [
        ("spin", json!({"action": "play", "id": "-5"})),
        ("spin", json!([])),
        ("lucky", json!({"action": "join"})),
    ] {
        client.emit(event, payload).await;
    }
    end_session(&key);
    client
        .emit("spin", json!({"action": "play", "id": "5"}))
        .await;
    client
        .emit("lucky", json!({"action": "join", "id": "479"}))
        .await;
    client.expect_quiet().await;
    assert_eq!(*desk.asked.lock().unwrap(), []);
}

/// One king; keeps what was asked.
#[derive(Default)]
struct Throne(Mutex<Vec<(i64, KingRequest)>>);

impl KingDesk for Throne {
    fn is_king(&self, _: i64) -> BoxFuture<'static, bool> {
        Box::pin(std::future::ready(true))
    }

    fn king(&self, by: i64, ask: KingRequest) -> BoxFuture<'static, Option<KingReply>> {
        self.0.lock().unwrap().push((by, ask.clone()));
        let reply = match ask {
            KingRequest::Current => KingReply::Current(KingNames {
                lunaskar: Some("Bea".to_owned()),
                ..KingNames::default()
            }),
            KingRequest::Next => KingReply::Next(None),
            KingRequest::Applicants => KingReply::Applicants(Vec::new()),
            _ => KingReply::Line {
                is_success: false,
                text: "Only the king.".to_owned(),
            },
        };
        Box::pin(std::future::ready(Some(reply)))
    }
}

// covers: socketio:clan.c2s.kingdom socketio:clan.s2c.king_current socketio:clan.s2c.king_list
// covers: socketio:clan.s2c.king_line
#[tokio::test]
async fn the_kingdom_window_is_answered_and_a_member_cannot_manage() {
    let server = start().await;
    let throne = Arc::new(Throne::default());
    server.clans.open_kings(throne.clone());
    let mut client = connect(&server, KNOWN_SESSION).await;
    client
        .emit("kingdom", json!({"action": "current", "self": "activite"}))
        .await;
    let (name, current) = client.next_event().await;
    assert_eq!(name, "king-message");
    assert_eq!(current["current"]["lunaskar"]["name"], json!("Bea"));
    assert_eq!(current["self"], json!("activite"));
    let (_, times) = client.next_event().await;
    assert_eq!(times, json!({"action": "next", "self": "activite"}));
    let vote = json!({"action": "applicant", "self": "allvoting"});
    client.emit("kingdom", vote).await;
    let (_, list) = client.next_event().await;
    assert_eq!(
        (&list["self"], &list["results"]),
        (&json!("allvoting"), &json!([]))
    );
    let give = json!({"action": "manage", "do": "add_title", "nick": "Bea", "id": "2", "self": "add_title"});
    client.emit("kingdom", give).await;
    let (_, refused) = client.next_event().await;
    assert_eq!(
        refused,
        json!({"action": "manage", "self": "add_title", "type": "error", "message": "Only the king."})
    );
    // The note of a candidate reaches the desk (K258 (1)), which judges it.
    let note = json!({"action": "applicant_note", "note": "Vote for me", "self": "voting"});
    client.emit("kingdom", note).await;
    let (_, answered) = client.next_event().await;
    assert_eq!(
        (&answered["action"], &answered["self"]),
        (&json!("applicant_note"), &json!("voting"))
    );
    assert!(throne.0.lock().unwrap().iter().any(|(_, ask)| *ask
        == KingRequest::Note {
            note: "Vote for me".to_owned()
        }));
    // WP-2.2: gold of the treasury is asked of the desk, which judges it (here: refused); what a client made up does
    // not come back to it.
    let gold =
        json!({"action": "manage", "do": "send_gold", "value": "9", "nick": "Bea", "self": "<x>"});
    client.emit("kingdom", gold).await;
    let (_, refused) = client.next_event().await;
    assert_eq!(
        (&refused["type"], &refused["self"]),
        (&json!("error"), &json!(""))
    );
    assert!(throne.0.lock().unwrap().iter().any(|(_, ask)| *ask
        == KingRequest::SendGold {
            name: "Bea".to_owned(),
            gold: 9
        }));
    client.emit("kingdom", json!({"action": "crown"})).await;
    client.expect_quiet().await;
    assert_eq!(
        throne.0.lock().unwrap().len(),
        6,
        "current, its times, the list, the title, the note, the gold"
    );
    assert!(
        throne
            .0
            .lock()
            .unwrap()
            .iter()
            .all(|(by, _)| *by == KNOWN_CHARACTER)
    );
}

/// The nomination page fills its list from the members of the own clan.
#[tokio::test]
async fn the_members_for_the_kingdom_window_carry_its_marker() {
    let server = start().await;
    let mut client = connect(&server, KNOWN_SESSION).await;
    for (asked, marker) in [
        (json!({"self": "kingdom-system"}), "kingdom-system"),
        (json!({"self": "else"}), ""),
        (json!({}), ""),
    ] {
        client.emit("get-members", asked).await;
        let (_, reply) = client.next_event().await;
        assert_eq!(reply["self"], json!(marker));
    }
}

/// The key that opens the page of the king comes from the server's own list, and only a king has it.
#[tokio::test]
async fn only_a_king_is_told_to_be_one() {
    for has_throne in [true, false] {
        let server = start().await;
        if has_throne {
            server.clans.open_kings(Arc::new(Throne::default()));
        }
        let query = format!("&character_id={KNOWN_CHARACTER}&session_key={KNOWN_SESSION}");
        let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), &query).await;
        let (_, login) = client.next_event().await;
        let is_king = login.pointer("/character/is_king");
        assert_eq!(is_king, has_throne.then_some(&json!(1)), "{login}");
    }
}

/// The boss room of the clan; keeps what was asked.
#[derive(Default)]
struct Den(Mutex<Vec<(i64, BossAsk)>>);

impl BossDesk for Den {
    fn room(&self, _: i64) -> BoxFuture<'static, BossRoom> {
        Box::pin(std::future::ready(BossRoom::Open))
    }

    fn ask(&self, by: i64, ask: BossAsk) -> BoxFuture<'static, ()> {
        self.0.lock().unwrap().push((by, ask));
        Box::pin(std::future::ready(()))
    }
}

// covers: socketio:clan.c2s.guild_boss socketio:clan.c2s.get_clan socketio:clan.s2c.clan_dungeon_reply
// covers: socketio:clan.s2c.guild_boss_state
#[tokio::test]
async fn guild_boss_state_follows_the_run() {
    let server = start().await;
    let den = Arc::new(Den::default());
    server.clans.open_bosses(den.clone());
    let mut client = connect(&server, KNOWN_SESSION).await;
    client.emit("get-clan", json!({"self": "dungeon"})).await;
    let (name, state) = client.next_event().await;
    assert_eq!(name, "message");
    assert_eq!(
        state,
        json!({"event": "get-clan", "self": "dungeon", "clan": {"guild_status": 1, "guild_boss": 1}})
    );
    for action in ["open", "join", "buy"] {
        client.emit("guild-boss", json!({"action": action})).await;
    }
    client.expect_quiet().await;
    let asked = [BossAsk::Open, BossAsk::Join].map(|ask| (KNOWN_CHARACTER, ask));
    assert_eq!(*den.0.lock().unwrap(), asked);
    for (room, status) in [
        (BossRoom::Starting, -1),
        (BossRoom::Open, 1),
        (BossRoom::None, 0),
    ] {
        server.clans.boss_room(KNOWN_CHARACTER, room);
        let (_, told) = client.next_event().await;
        assert_eq!(told, json!({"event": "guild-boss", "guild_status": status}));
    }
}

/// P9-342: the dungeon window's records are the catalog's. The answers read back as the client reads them, and the
/// entry of the clan is the registered guess (P9-502, fact `socketio.clan.dungeon.guild_boss`).
#[test]
fn the_dungeon_window_records_are_the_catalog_shapes() {
    let reply = ClanDungeonReply::new(ClanDungeonReplyClan {
        guild_status: GuildBossState::GUILD_STATUS_OPEN,
        guild_boss: facts::SOCKETIO_CLAN_DUNGEON_GUILD_BOSS,
    });
    let value = serde_json::to_value(&reply).unwrap();
    assert_eq!(
        value,
        json!({"event": "get-clan", "self": "dungeon", "clan": {"guild_status": 1, "guild_boss": 1}})
    );
    assert_eq!(
        serde_json::from_value::<ClanDungeonReply>(value).unwrap(),
        reply
    );
    for (status, sign) in [
        (GuildBossState::GUILD_STATUS_STARTING, -1),
        (GuildBossState::GUILD_STATUS_CLOSED, 0),
        (GuildBossState::GUILD_STATUS_OPEN, 1),
    ] {
        let push = serde_json::to_value(GuildBossState::new(status)).unwrap();
        assert_eq!(push, json!({"event": "guild-boss", "guild_status": status}));
        assert_eq!(status.signum(), sign, "the window reads only the sign");
    }
    let asks = [
        (json!({"action": "open"}), true),
        (json!({"action": "join"}), true),
        (json!({}), false),
        (json!({"action": 1}), false),
        (json!(["open"]), false),
    ];
    for (payload, decodes) in asks {
        let got = serde_json::from_value::<GuildBoss>(payload.clone());
        assert_eq!(got.is_ok(), decodes, "{payload}");
    }
    let control =
        serde_json::from_value::<GuildBossControl>(json!({"controltype": "START"})).unwrap();
    assert_eq!(control.control_type, "START");
    assert!(serde_json::from_value::<GuildBossControl>(json!({"control": "START"})).is_err());
    let window = serde_json::from_value::<GetClan>(json!({"self": "dungeon"})).unwrap();
    assert_eq!(window.window.as_deref(), Some("dungeon"));
    assert!(window.clan_id.is_none(), "the dungeon window names no clan");
    assert!(serde_json::from_value::<GetClan>(json!({"self": 7})).is_err());
}

/// R-PROTO-7: a request of the window that does not decode asks nothing and is answered by nothing.
#[tokio::test]
async fn a_malformed_clan_boss_request_asks_nothing() {
    let server = start().await;
    let den = Arc::new(Den::default());
    server.clans.open_bosses(den.clone());
    let mut client = connect(&server, KNOWN_SESSION).await;
    for payload in [json!({}), json!({"action": 1}), json!({"action": "OPEN"})] {
        client.emit("guild-boss", payload).await;
    }
    client.emit("guild-boss-control", json!({})).await;
    client
        .emit("guild-boss-control", json!({"controltype": 1}))
        .await;
    client.expect_quiet().await;
    assert!(den.0.lock().unwrap().is_empty());
    // Vacuum guard: the same socket is heard once its request is well formed.
    client.emit("guild-boss", json!({"action": "join"})).await;
    client.expect_quiet().await;
    assert_eq!(*den.0.lock().unwrap(), [(KNOWN_CHARACTER, BossAsk::Join)]);
}

/// U11 (`docs/phase-9/re-u9-u10-u11-u15-ranking-guildboss-recovery.md`): the window's START button sends
/// `guild-boss-control` with `controltype` `START`; it opens the room as `guild-boss` `open` does (`guessed`). Any other
/// control is refused.
// covers: socketio:clan.c2s.guild_boss_control
#[tokio::test]
async fn the_start_button_opens_the_clan_boss() {
    let server = start().await;
    let den = Arc::new(Den::default());
    server.clans.open_bosses(den.clone());
    let mut client = connect(&server, KNOWN_SESSION).await;
    for control in ["START", "STOP"] {
        client
            .emit("guild-boss-control", json!({"controltype": control}))
            .await;
    }
    client.expect_quiet().await;
    assert_eq!(*den.0.lock().unwrap(), [(KNOWN_CHARACTER, BossAsk::Open)]);
}
