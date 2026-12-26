//! Exile Island from the GM's command to the gate (K245 (2), `ro_server::jail`), with World and the database: a
//! sentence is written before the player is moved, and nobody gets away in between, not by a lost line and not by a
//! restart of the server; a second look at the rank is the database's; the gate opens when the time is over.

use std::future::Future;
use std::num::NonZeroUsize;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use glam::Vec3;
use jiff::Timestamp;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::{LevelSelection, Nation, StartPoint, ValueStatus, ZoneLevel};
use ro_db::jail::PgJail;
use ro_db::moderation::PgModeration;
use ro_db::{CharacterRepo, PgCharacterRepo};
use ro_game::gm::{
    BanNotice, GmAction, GmAudit, GmCall, GmClientCall, GmContext, GmError, GmForward, ZoneTransfer,
};
use ro_game::instance::{InstanceHandle, InstanceId, InstanceInput};
use ro_game::jail::{JAIL_ZONE, JailAsk, JailDesk, RELEASE_ZONE};
use ro_game::world::{
    ChannelKey, ChannelNo, ChannelOpen, EndpointId, HandedOver, SessionAccount, WorldConfig,
    WorldDeps, WorldHandle, spawn_world,
};
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_server::gm_panel::{Desks, spawn_gm_forward};
use ro_server::jail::{Jail, spawn_jail_desk_every};
use ro_server::moderation::Moderation;
use ro_util::{CharacterId, ClientBuild, Clock, ManualClock, ZoneId};
use tokio::sync::mpsc;

use super::window::hero;
use super::*;

const DORION: ZoneId = ZoneId(7000);
const ENDPOINT: EndpointId = EndpointId(1);
const START: Vec3 = Vec3::new(-348_636.0, -123_113.0, 346.0);
const MINUTE: Duration = Duration::from_secs(60);

/// How often the desk of the tests looks after the absent.
const LOOK: Duration = Duration::from_millis(20);

type Moves = Arc<Mutex<Vec<(CharacterId, ZoneId, Option<Vec3>)>>>;

/// Notes every move; refuses all of them while `is_closed`.
#[derive(Default)]
struct Ferry {
    moves: Moves,
    is_closed: Arc<Mutex<bool>>,
}

impl ZoneTransfer for Ferry {
    fn transfer(
        &self,
        character: CharacterId,
        zone: ZoneId,
        position: Option<Vec3>,
    ) -> Pin<Box<dyn Future<Output = Result<(), GmError>> + Send>> {
        let answer = if *self.is_closed.lock().unwrap() {
            Err(GmError::TransferUnderWay(character.0))
        } else {
            self.moves.lock().unwrap().push((character, zone, position));
            Ok(())
        };
        Box::pin(std::future::ready(answer))
    }
}

struct Island {
    desk: Desk,
    clock: Arc<ManualClock>,
    calls: mpsc::Sender<GmForward>,
    asks: JailDesk,
    context: GmContext,
    /// The seat of the island's channel.
    island: mpsc::Receiver<InstanceInput>,
    orders: mpsc::Receiver<InstanceInput>,
    rows: mpsc::Receiver<GmAudit>,
    records: PgJail,
    moves: Moves,
    is_closed: Arc<Mutex<bool>>,
    boss: CharacterId,
    ali: CharacterId,
    _players: Vec<HandedOver>,
}

fn island_content() -> ContentHandle {
    const LEVEL: &str = "/Game/Maps/JailIsland/L_JailIsland";
    let content =
        ro_content::test_support::ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
            .zone_level(ZoneLevel {
                zone_id: JAIL_ZONE,
                level_path: LEVEL.to_owned(),
                map_name: None,
                level_selection: LevelSelection::Only,
                is_default: true,
                landing_level_number: None,
                row_status: ValueStatus::Guessed,
            })
            .start_point(StartPoint {
                level_path: LEVEL.to_owned(),
                actor_name: "PlayerTown6".to_owned(),
                location_cm: START,
                rotation_pitch_deg: 0.0,
                rotation_yaw_deg: 0.0,
                rotation_roll_deg: 0.0,
                town_nation: Nation::Karus,
                random_radius_cm: 100.0,
                nation: Nation::Karus,
                minimum_level: 1,
                maximum_level: 83,
                // As in the level: not the zone's number.
                level_number: 21,
                gate_name: String::new(),
                // Every level lands here (0, as the other test start points).
                player_level_cap: 0,
            })
            .build()
            .unwrap();
    ContentHandle::new(content)
}

/// The rows a character's foreign keys need, for a Karus warrior in Dorion.
async fn character_rows(pool: &PgPool) {
    exec(
        pool,
        "INSERT INTO content.class_coefficient VALUES (101, 1,1,1,1,1,1,1,1,1,1,1,1,1,1,1) ON CONFLICT DO NOTHING; \
         INSERT INTO content.class_start VALUES \
             (12, 1, 0, 101, 100, 60, 60, 40, 40, 0, 'guessed', 41, 21, 'guessed', 7000, 0, 0, 0, 0, 0) \
             ON CONFLICT DO NOTHING; \
         INSERT INTO content.level_exp VALUES (1, 1000) ON CONFLICT DO NOTHING",
    )
    .await;
}

async fn enter(
    world: &WorldHandle,
    characters: &PgCharacterRepo,
    account: ro_db::AccountRow,
    name: &str,
) -> (CharacterId, HandedOver) {
    let new = ro_db::NewCharacter {
        name: name.to_owned(),
        ..hero(account.id)
    };
    let character = characters.create(&new).await.unwrap().id;
    let key = world
        .open_session(SessionAccount::from(&account))
        .await
        .unwrap();
    world.select(account.id, &key, character).await.unwrap();
    let player = world
        .resolve_tcp_login_from(ENDPOINT, key.as_str(), character, None)
        .await
        .unwrap()
        .hand_over();
    (character, player)
}

async fn island() -> Island {
    let desk = desk().await;
    let pool = desk.db.pool().clone();
    character_rows(&pool).await;
    let clock = Arc::new(ManualClock::new(START_MS));
    let characters = Arc::new(PgCharacterRepo::new(pool.clone()));
    let world = spawn_world(
        WorldConfig {
            credential_ttl_ms: 60_000,
            session_ttl_s: 7_200,
            instance_capacity: 10,
            queue_capacity: NonZeroUsize::new(16).unwrap(),
        },
        WorldDeps {
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(29)),
            characters: characters.clone(),
        },
    )
    .handle;
    let (tx, orders) = mpsc::channel(16);
    let open = ChannelOpen::new(
        ChannelKey::new(DORION, ChannelNo::FIRST),
        "Zone",
        ENDPOINT,
        InstanceHandle {
            id: InstanceId(1),
            tx,
        },
    );
    world.open_channel(open.unwrap()).await.unwrap();
    let (island_tx, island) = mpsc::channel(16);
    let open = ChannelOpen::new(
        ChannelKey::new(JAIL_ZONE, ChannelNo::FIRST),
        "Exile Island",
        ENDPOINT,
        InstanceHandle {
            id: InstanceId(2),
            tx: island_tx,
        },
    );
    world.open_channel(open.unwrap()).await.unwrap();
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let ali = desk.accounts.create("Ali", &hash).await.unwrap();
    let gm = desk.accounts.find_by_login("EditorGm").await.unwrap();
    let (boss, first) = enter(&world, &characters, gm.unwrap(), "Bosshero").await;
    let (ali, second) = enter(&world, &characters, ali, "Alihero").await;
    let ferry = Ferry::default();
    let (moves, is_closed) = (Arc::clone(&ferry.moves), Arc::clone(&ferry.is_closed));
    let (audit, rows) = mpsc::channel(16);
    let context = GmContext {
        world,
        transfer: Arc::new(ferry),
        development: false,
        notices: None,
        clock: clock.clone(),
        audit: Some(audit),
        events: None,
    };
    let moderation = Moderation::new(
        PgModeration::new(pool.clone()),
        context.world.clone(),
        clock.clone() as Arc<dyn Clock>,
    );
    let records = PgJail::new(pool);
    let jail = Jail::new(records.clone(), island_content());
    let desks = Desks {
        content: None,
        jail: Some(jail.clone()),
        moderation: Some(moderation),
    };
    Island {
        calls: spawn_gm_forward(context.clone(), Arc::new(desk.accounts.clone()), desks),
        asks: spawn_jail_desk_every(context.clone(), jail, LOOK),
        context,
        island,
        desk,
        clock,
        orders,
        rows,
        records,
        moves,
        is_closed,
        boss,
        ali,
        _players: vec![first, second],
    }
}

impl Island {
    /// `/zc <message>` of the GM; what came of it, as its history row says.
    async fn zc(&mut self, message: &str) -> String {
        self.typed("zonechange", message).await.detail
    }

    /// The command `name` with `message`, typed by the GM; its history row.
    async fn typed(&mut self, name: &str, message: &str) -> GmAudit {
        self.typed_by(self.boss, name, message).await;
        tokio::time::timeout(Duration::from_secs(10), self.rows.recv())
            .await
            .expect("a row in time")
            .unwrap()
    }

    /// The command `name` with `message`, typed by `who`; nothing is awaited.
    async fn typed_by(&self, who: CharacterId, name: &str, message: &str) {
        let call = GmCall::Command {
            name: name.to_owned(),
            message: message.to_owned(),
        };
        self.calls.send(GmForward { gm: who, call }).await.unwrap();
    }

    /// The punishments of Ali's character and account in the database: kind, whether of the account, and whether
    /// it has an end.
    async fn punishments(&self) -> Vec<(i16, bool, bool)> {
        sqlx::query_as(
            "SELECT punishment_type, account_id IS NOT NULL, ends_at IS NOT NULL \
             FROM game.character_punishment p \
             WHERE p.character_id = $1 \
                OR p.account_id = (SELECT account_id FROM game.character WHERE character_id = $1) \
             ORDER BY character_punishment_id",
        )
        .bind(self.ali.0)
        .fetch_all(self.desk.db.pool())
        .await
        .unwrap()
    }

    /// Waits until `done`, at most ten seconds.
    async fn until(&self, what: &str, done: impl AsyncFn() -> bool) {
        for _ in 0..500 {
            if done().await {
                return;
            }
            tokio::time::sleep(LOOK).await;
        }
        panic!("{what} did not happen");
    }

    /// The player stands on the island.
    async fn arrives(&self) {
        let entered = JailAsk::Entered {
            character: self.ali,
            logged_out_at: None,
        };
        self.asks.send(entered).await.unwrap();
    }

    async fn zone(&self) -> i32 {
        sqlx::query_scalar("SELECT zone_id FROM game.character WHERE character_id = $1")
            .bind(self.ali.0)
            .fetch_one(self.desk.db.pool())
            .await
            .unwrap()
    }

    fn moves(&self) -> Vec<(CharacterId, ZoneId, Option<Vec3>)> {
        std::mem::take(&mut *self.moves.lock().unwrap())
    }

    /// The minutes the player has left; `None` without a sentence.
    async fn left(&self) -> Option<i64> {
        let now = Timestamp::from_millisecond(self.clock.unix_millis()).unwrap();
        let sentence = self.records.sentence(self.ali).await.unwrap()?;
        Some((sentence.ends_at.as_second() - now.as_second()) / 60)
    }

    async fn order(&mut self) -> GmAction {
        let wait = async {
            loop {
                if let InstanceInput::Gm(order) = self.orders.recv().await.unwrap() {
                    return order.action;
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(10), wait)
            .await
            .expect("an order in time")
    }

    /// The next line somebody reads, and who.
    async fn line(&mut self) -> (CharacterId, String) {
        loop {
            if let GmAction::Line { character, text } = self.order().await {
                return (character, text);
            }
        }
    }
}

#[tokio::test]
async fn a_gm_sends_a_player_to_the_island_and_lets_it_out() {
    let mut i = island().await;
    assert_eq!(
        i.zc("5500 Alihero 30").await,
        "command zonechange 5500 30: done"
    );
    assert_eq!(i.moves().first(), Some(&(i.ali, JAIL_ZONE, Some(START))));
    let said = "Alihero goes to Exile Island for 30 minutes.".to_owned();
    assert_eq!(i.line().await, (i.boss, said));
    // The way there is no time on the island.
    i.clock.advance(MINUTE * 4);
    i.arrives().await;
    i.until("the begin", async || i.left().await == Some(30))
        .await;
    assert_eq!(
        i.zc("5500 Alihero 0").await,
        "command zonechange 5500 0: done"
    );
    assert_eq!(i.left().await, None);
}

/// Dead, or on another way: it is moved as soon as it can be, without the GM.
#[tokio::test]
async fn a_player_who_cannot_be_moved_now_is_moved_later() {
    let mut i = island().await;
    *i.is_closed.lock().unwrap() = true;
    assert_eq!(
        i.zc("5500 Alihero 60").await,
        "command zonechange 5500 60: done"
    );
    let (who, text) = i.line().await;
    assert_eq!(who, i.boss);
    assert!(text.contains("as soon as it can be moved"), "{text}");
    assert_eq!(i.moves(), []);
    *i.is_closed.lock().unwrap() = false;
    i.until("the move", async || !i.moves.lock().unwrap().is_empty())
        .await;
    assert_eq!(i.moves()[0], (i.ali, JAIL_ZONE, Some(START)));
}

/// The line is pulled between the order and the island: the next login is on the island, with all of the time.
#[tokio::test]
async fn who_pulls_the_plug_on_the_way_wakes_up_on_the_island() {
    let mut i = island().await;
    i.zc("5500 Alihero 10").await;
    // The hand-over reports the end of the stay when it is dropped.
    drop(i._players.pop());
    i.until("the store", async || i.zone().await == 5500).await;
    // A day later.
    i.clock.advance(MINUTE * 1_440);
    i.arrives().await;
    i.until("the begin", async || i.left().await == Some(10))
        .await;
}

/// The server restarts while the player is on the way: the new desk knows it from the database.
#[tokio::test]
async fn a_restart_forgets_nobody() {
    let mut i = island().await;
    *i.is_closed.lock().unwrap() = true;
    i.zc("5500 Alihero 10").await;
    // The old desk ends, and its list with it.
    let jail = Jail::new(i.records.clone(), island_content());
    i.asks = spawn_jail_desk_every(i.context.clone(), jail, LOOK);
    i.clock.advance(MINUTE * 60);
    i.arrives().await;
    i.until("the begin", async || i.left().await == Some(10))
        .await;
}

/// Without an open channel nothing is written: nobody could be put there.
#[tokio::test]
async fn a_closed_island_refuses_the_order() {
    let mut i = island().await;
    let key = ChannelKey::new(JAIL_ZONE, ChannelNo::FIRST);
    i.context.world.close_channel(key).await.unwrap();
    assert_eq!(
        i.zc("5500 Alihero 10").await,
        "command zonechange 5500 10: not_served"
    );
    assert_eq!(i.left().await, None);
}

/// P9-292 (b): the island closes while a prisoner is stored there. Nothing moves the prisoner elsewhere: its login is
/// refused until a channel of the island is open, then it enters that one, also when it is not the channel it was
/// on. The time does not run meanwhile. At the start of a server without a channel of the island the held are
/// counted for the error line.
#[tokio::test]
async fn a_closed_island_keeps_its_prisoners_until_it_opens() {
    let mut i = island().await;
    i.zc("5500 Alihero 10").await;
    drop(i._players.pop());
    i.until("the store", async || i.zone().await == 5500).await;
    let world = i.context.world.clone();
    world
        .close_channel(ChannelKey::new(JAIL_ZONE, ChannelNo::FIRST))
        .await
        .unwrap();
    let jail = Jail::new(i.records.clone(), island_content());
    assert_eq!(jail.locked_out(false).await.unwrap(), 1);
    assert_eq!(jail.locked_out(true).await.unwrap(), 0);

    let ali = i.desk.accounts.find_by_login("Ali").await.unwrap().unwrap();
    let key = world
        .open_session(SessionAccount::from(&ali))
        .await
        .unwrap();
    i.clock.advance(MINUTE * 60);
    let refused = world.select(ali.id, &key, i.ali).await;
    assert!(
        matches!(refused, Err(ro_game::world::WorldError::ZoneNotServed { zone }) if zone == JAIL_ZONE),
        "{refused:?}"
    );
    // Still stored on the island, and the sentence open and as long as it was given: it begins with the arrival.
    let sentence = i.records.sentence(i.ali).await.unwrap().unwrap();
    let given = sentence.ends_at.as_second() - sentence.starts_at.as_second();
    assert_eq!((i.zone().await, given), (5500, 600));

    let (island_tx, _island) = mpsc::channel(16);
    let second = ChannelNo::new(2).unwrap();
    let open = ChannelOpen::new(
        ChannelKey::new(JAIL_ZONE, second),
        "Exile Island",
        ENDPOINT,
        InstanceHandle {
            id: InstanceId(3),
            tx: island_tx,
        },
    );
    world.open_channel(open.unwrap()).await.unwrap();
    let selection = world.select(ali.id, &key, i.ali).await.unwrap();
    assert_eq!((selection.zone, selection.channel), (JAIL_ZONE, second));
}

/// World still holds the old rank of the GM; the account's row says otherwise, and that counts.
#[tokio::test]
async fn a_gm_who_lost_the_rank_sends_nobody() {
    let mut i = island().await;
    for rank in [1, 250] {
        i.desk
            .accounts
            .set_authority("EditorGm", rank)
            .await
            .unwrap();
        let row = i.zc("5500 Alihero 10").await;
        assert_eq!(row, "command zonechange 5500 10: not_a_gm");
    }
    assert_eq!((i.left().await, i.moves()), (None, vec![]));
}

/// The player is told its sentence in `Client_UpdatePunishment`: the times of the injected clock, as Unix seconds
/// in the server's zone (UTC+3), exactly (P9-275).
#[tokio::test]
async fn the_gate_opens_when_the_time_is_over() {
    let mut i = island().await;
    i.zc("5500 Alihero 10").await;
    // The time begins with the arrival, two minutes after the order.
    i.clock.advance(MINUTE * 2);
    i.arrives().await;
    i.asks.send(JailAsk::Ready(i.ali)).await.unwrap();
    let (character, call) = loop {
        if let GmAction::Tell { character, call } = i.order().await {
            break (character, call);
        }
    };
    i.moves();
    assert_eq!(character, i.ali);
    let GmClientCall::Jailed(notice) = call else {
        panic!("{call:?}");
    };
    let details = notice.punishment_details.unwrap();
    let arrived_s = START_MS / 1_000 + 120;
    assert_eq!(
        (
            i64::from(details.punishment_start_at),
            i64::from(details.punishment_end_at)
        ),
        (arrived_s + 10_800, arrived_s + 600 + 10_800)
    );
    // Vacuum guard: the stored sentence is real UTC; only the wire is moved, by the zone and nothing else.
    let stored = i.records.sentence(i.ali).await.unwrap().unwrap();
    assert_eq!(
        (stored.starts_at.as_second(), stored.ends_at.as_second()),
        (arrived_s, arrived_s + 600)
    );
    assert!(i.line().await.1.contains("10 more minute(s)"));

    i.clock.advance(MINUTE * 9);
    i.asks.send(JailAsk::AtTheGate(i.ali)).await.unwrap();
    assert!(i.line().await.1.contains("1 more minute(s)"));
    assert_eq!(i.moves(), []);

    i.clock.advance(MINUTE);
    i.asks.send(JailAsk::AtTheGate(i.ali)).await.unwrap();
    for _ in 0..200 {
        if !i.moves.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(i.moves(), [(i.ali, RELEASE_ZONE, None)]);
    i.until("the end of the sentence", async || i.left().await.is_none())
        .await;
}

/// Nine minutes served, an hour in the login screen: one minute is still left.
#[tokio::test]
async fn an_hour_outside_the_game_is_no_time_on_the_island() {
    let mut i = island().await;
    i.zc("5500 Alihero 10").await;
    i.arrives().await;
    i.until("the arrival", async || i.left().await == Some(10))
        .await;
    // Ready comes after everything before it is done.
    i.asks.send(JailAsk::Ready(i.ali)).await.unwrap();
    while i.line().await.0 != i.ali {}
    i.clock.advance(MINUTE * 9);
    let left_at = Timestamp::from_millisecond(i.clock.unix_millis()).unwrap();
    i.clock.advance(MINUTE * 60);
    let entered = JailAsk::Entered {
        character: i.ali,
        logged_out_at: Some(left_at),
    };
    i.asks.send(entered).await.unwrap();
    i.asks.send(JailAsk::Ready(i.ali)).await.unwrap();
    assert!(i.line().await.1.contains("1 more minute(s)"));
    assert_eq!(i.left().await, Some(1));
}

/// G-P8-70: the sentence is a row of Phase 6's one store, and World holds it at once: the player in the game is
/// punished with kind 9 from the order on, and no more after the GM lets it out.
#[tokio::test]
async fn world_holds_the_sentence_from_the_order_on() {
    let mut i = island().await;
    let world = i.context.world.clone();
    let clock = i.clock.clone();
    let now = move || Timestamp::from_millisecond(clock.unix_millis()).unwrap();
    let ali = i.ali;
    let held = async || {
        world
            .punishments_of(ali)
            .await
            .unwrap()
            .is_some_and(|p| p.active(Kind::TeleportPunishment, now()))
    };
    assert!(!held().await, "vacuum guard");
    assert_eq!(
        i.zc("5500 Alihero 10").await,
        "command zonechange 5500 10: done"
    );
    assert_eq!(i.punishments().await, [(9, false, true)]);
    assert!(held().await, "told before the GM's row is written");
    assert_eq!(
        i.zc("5500 Alihero 0").await,
        "command zonechange 5500 0: done"
    );
    assert!(!held().await);
}

/// G-P8-56, K293 (1): `/Mute`, `/DisableAttack` and `/Banned` of a full GM write one punishment each without an end
/// (the ban the account's), and their `Un…` end it; each call leaves its row with the player.
#[tokio::test]
async fn a_full_gm_punishes_by_name_until_the_un_command() {
    let mut i = island().await;
    let ali = i
        .desk
        .accounts
        .find_by_login("Ali")
        .await
        .unwrap()
        .unwrap()
        .id;
    assert_eq!(i.punishments().await, [], "vacuum guard");
    let mut expected = Vec::new();
    for (give, lift, kind, of_account, said) in [
        (
            "Mute",
            "UnMute",
            2,
            false,
            "Alihero: no chat from now on, until /UnMute Alihero.",
        ),
        (
            "DisableAttack",
            "UnDisableAttack",
            5,
            false,
            "Alihero: no attack and no skill from now on, until /UnDisableAttack Alihero.",
        ),
        (
            "Banned",
            "UnBanned",
            1,
            true,
            "Alihero: no login of the account from now on, until /UnBanned Alihero.",
        ),
    ] {
        let row = i.typed(give, "Alihero").await;
        assert_eq!(row.detail, format!("command {give}: done"));
        assert_eq!(row.target, Some((ali, i.ali)));
        assert_eq!(i.line().await, (i.boss, said.to_owned()));
        expected.push((kind, of_account, false));
        assert_eq!(i.punishments().await, expected, "{give}");
        // A second one writes nothing.
        assert_eq!(
            i.typed(give, "alihero").await.detail,
            format!("command {give}: done")
        );
        assert!(i.line().await.1.ends_with("already."));
        assert_eq!(i.punishments().await, expected, "{give} twice");

        i.clock.advance(MINUTE);
        assert_eq!(
            i.typed(lift, "Alihero").await.detail,
            format!("command {lift}: done")
        );
        assert!(i.line().await.1.ends_with("no more."));
        expected.pop();
        expected.push((kind, of_account, true));
        assert_eq!(i.punishments().await, expected, "{lift}");
        // Nothing open is left to lift.
        assert_eq!(
            i.typed(lift, "Alihero").await.detail,
            format!("command {lift}: not_open")
        );
        i.line().await;
    }
    assert_eq!(
        i.typed("Mute", "Nobody").await.detail,
        "command Mute: unknown_name"
    );
}

/// The next ban notice that reaches the instance behind `queue`, its other inputs skipped.
async fn ban_notice(queue: &mut mpsc::Receiver<InstanceInput>) -> BanNotice {
    let wait = async {
        loop {
            if let InstanceInput::BanNotice(notice) = queue.recv().await.unwrap() {
                return notice;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), wait)
        .await
        .expect("a ban notice in time")
}

/// K377 (2): `/Banned` and `/UnBanned` of a full GM reach every instance of the server, the channel of both
/// players and the island's channel alike, with the character's stored name whatever case the GM typed;
/// `/UnBanned` sends the unban record. A refused `/Banned` (an unknown name, a GM without the rank in its row) and
/// a second one while the ban stands send nothing: the first notice each instance gets is the one of the ban
/// that was given.
#[tokio::test]
async fn a_ban_and_its_end_are_told_to_every_instance() {
    let mut i = island().await;
    assert_eq!(
        i.typed("Banned", "Nobody").await.detail,
        "command Banned: unknown_name"
    );
    i.desk.accounts.set_authority("EditorGm", 1).await.unwrap();
    assert_eq!(
        i.typed("Banned", "alihero").await.detail,
        "command Banned: not_a_gm"
    );
    assert_eq!(i.punishments().await, [], "vacuum guard: nothing was given");
    i.desk.accounts.set_authority("EditorGm", 0).await.unwrap();
    assert_eq!(
        i.typed("Banned", "alihero").await.detail,
        "command Banned: done"
    );
    assert_eq!(i.punishments().await, [(1, true, false)]);
    let banned = BanNotice {
        name: "Alihero".to_owned(),
        is_banned: true,
    };
    assert_eq!(
        ban_notice(&mut i.orders).await,
        banned,
        "the players' channel"
    );
    assert_eq!(
        ban_notice(&mut i.island).await,
        banned,
        "the island's channel"
    );
    // A second `/Banned` while the ban stands gives nothing and tells nobody.
    assert_eq!(
        i.typed("Banned", "Alihero").await.detail,
        "command Banned: done"
    );
    assert_eq!(i.punishments().await, [(1, true, false)]);
    i.clock.advance(MINUTE);
    assert_eq!(
        i.typed("UnBanned", "ALIHERO").await.detail,
        "command UnBanned: done"
    );
    let freed = BanNotice {
        name: "Alihero".to_owned(),
        is_banned: false,
    };
    assert_eq!(
        ban_notice(&mut i.orders).await,
        freed,
        "the players' channel"
    );
    assert_eq!(
        ban_notice(&mut i.island).await,
        freed,
        "the island's channel"
    );
    // A mute is told to nobody.
    assert_eq!(
        i.typed("Mute", "Alihero").await.detail,
        "command Mute: done"
    );
    assert_eq!(
        i.typed("UnBanned", "Alihero").await.detail,
        "command UnBanned: not_open"
    );
    assert_eq!(
        i.typed("Banned", "Alihero").await.detail,
        "command Banned: done"
    );
    assert_eq!(ban_notice(&mut i.orders).await, banned, "after the mute");
    assert_eq!(ban_notice(&mut i.island).await, banned, "after the mute");
}

/// K364 (3): `/Banned` bans the character's account and not its machine: the row has no `AffectHardware`, and
/// another account noted on the same machine still opens its session. The vacuum guard sets the flag on the
/// same row by hand, after which a third account of that machine is refused (the machine compare of G-P8-61
/// reads the row).
#[tokio::test]
async fn the_typed_ban_bans_no_machine() {
    let mut i = island().await;
    let pool = i.desk.db.pool().clone();
    let world = i.context.world.clone();
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let ali = i.desk.accounts.find_by_login("Ali").await.unwrap().unwrap();
    let zed = i.desk.accounts.create("Zed", &hash).await.unwrap();
    let kaan = i.desk.accounts.create("Kaan", &hash).await.unwrap();
    for account in [ali.id, zed.id, kaan.id] {
        sqlx::query(
            "INSERT INTO game.account_hardware \
                 (account_id, hardware_hash, first_seen_at, last_seen_at, sightings) \
             VALUES ($1, decode(repeat('07', 32), 'hex'), now(), now(), 1)",
        )
        .bind(account.0)
        .execute(&pool)
        .await
        .unwrap();
    }
    let row = i.typed("Banned", "Alihero").await;
    assert_eq!(row.detail, "command Banned: done");
    i.line().await;
    assert_eq!(i.punishments().await, [(1, true, false)]);
    let machine: Vec<(bool,)> = sqlx::query_as(
        "SELECT is_hardware_affected FROM game.character_punishment WHERE account_id = $1",
    )
    .bind(ali.id.0)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(machine, [(false,)]);
    let opened = world.open_session(SessionAccount::from(&zed)).await;
    assert!(opened.is_ok(), "{opened:?}");
    // Vacuum guard: the same row as a machine ban shuts out Kaan, on the same machine.
    sqlx::query(
        "UPDATE game.character_punishment SET is_hardware_affected = true WHERE account_id = $1",
    )
    .bind(ali.id.0)
    .execute(&pool)
    .await
    .unwrap();
    let opened = world.open_session(SessionAccount::from(&kaan)).await;
    assert!(
        matches!(opened, Err(ro_game::world::WorldError::Punished)),
        "{opened:?}"
    );
}

/// K240 (5): the account's row decides at every call. A GM whose row lost the rank while World still knows the old
/// one punishes nobody; a player's own call is not carried out at all and leaves no row.
#[tokio::test]
async fn nobody_but_a_full_gm_punishes() {
    let mut i = island().await;
    // A player mutes itself: refused before anything is read, without a row.
    i.typed_by(i.ali, "Mute", "Alihero").await;
    for rank in [1, 250] {
        i.desk
            .accounts
            .set_authority("EditorGm", rank)
            .await
            .unwrap();
        let row = i.typed("Banned", "Alihero").await;
        assert_eq!(row.detail, "command Banned: not_a_gm", "{rank}");
    }
    assert_eq!(i.punishments().await, []);
}

/// G-P8-61, Q6: a ban of an account with `AffectHardware` refuses the session of another account that played on
/// one of its machines, where Phase 6 refuses a banned account; an account on another machine is not touched, and
/// once the ban is lifted the machine is free again.
#[tokio::test]
async fn a_machine_ban_opens_no_session_for_another_account_on_that_machine() {
    use ro_db::moderation::{PunishmentOrder, PunishmentOwner};
    let i = island().await;
    let pool = i.desk.db.pool().clone();
    let world = i.context.world.clone();
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let mut accounts = Vec::new();
    for (login, machine) in [("Mallory", 7), ("Zed", 7), ("Kaan", 8)] {
        let account = i.desk.accounts.create(login, &hash).await.unwrap();
        sqlx::query(
            "INSERT INTO game.account_hardware \
                 (account_id, hardware_hash, first_seen_at, last_seen_at, sightings) \
             VALUES ($1, decode(repeat(lpad(to_hex($2), 2, '0'), 32), 'hex'), now(), now(), 1)",
        )
        .bind(account.id.0)
        .bind(machine)
        .execute(&pool)
        .await
        .unwrap();
        accounts.push(account);
    }
    let [mallory, zed, kaan]: [ro_db::AccountRow; 3] = accounts.try_into().unwrap();
    let session =
        async |account: &ro_db::AccountRow| world.open_session(SessionAccount::from(account)).await;
    let moderation = Moderation::new(
        PgModeration::new(pool),
        world.clone(),
        i.clock.clone() as Arc<dyn Clock>,
    );
    let now = Timestamp::from_millisecond(i.clock.unix_millis()).unwrap();
    let ban = PunishmentOrder::Give {
        owner: PunishmentOwner::Account(mallory.id),
        kind: 1,
        starts_at: now,
        ends_at: None,
        machine: true,
    };
    let ban = moderation.change(i.desk.gm, ban).await.unwrap();
    for (account, is_refused) in [(&mallory, true), (&zed, true), (&kaan, false)] {
        let opened = session(account).await;
        assert_eq!(
            matches!(opened, Err(ro_game::world::WorldError::Punished)),
            is_refused,
            "{}: {opened:?}",
            account.login_name
        );
    }
    moderation
        .change(i.desk.gm, PunishmentOrder::Lift { id: ban.id })
        .await
        .unwrap();
    assert!(session(&zed).await.is_ok(), "lifted");
}

/// K364 (4): a machine ban does not shut out at once the accounts of that machine that play: Ali, in the game on
/// the banned account's machine, keeps playing unbanned in World's memory, while another account of the machine
/// is refused at its next login. The vacuum guard reads Ali's punishments again, as its next machine report
/// does (`hardware_log.rs`): then the machine ban holds for Ali too.
#[tokio::test]
async fn a_machine_ban_waits_for_the_next_login_of_the_other_accounts() {
    use ro_db::moderation::{PunishmentOrder, PunishmentOwner};
    let i = island().await;
    let pool = i.desk.db.pool().clone();
    let world = i.context.world.clone();
    let clock = i.clock.clone();
    let now = move || Timestamp::from_millisecond(clock.unix_millis()).unwrap();
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let ali = i.desk.accounts.find_by_login("Ali").await.unwrap().unwrap();
    let mallory = i.desk.accounts.create("Mallory", &hash).await.unwrap();
    let zed = i.desk.accounts.create("Zed", &hash).await.unwrap();
    for account in [ali.id, mallory.id, zed.id] {
        sqlx::query(
            "INSERT INTO game.account_hardware \
                 (account_id, hardware_hash, first_seen_at, last_seen_at, sightings) \
             VALUES ($1, decode(repeat('07', 32), 'hex'), now(), now(), 1)",
        )
        .bind(account.0)
        .execute(&pool)
        .await
        .unwrap();
    }
    let character = i.ali;
    let plays_unbanned = async || {
        world
            .punishments_of(character)
            .await
            .unwrap()
            .is_some_and(|p| !p.active(Kind::LoginPunishment, now()))
    };
    assert!(plays_unbanned().await, "vacuum guard: Ali plays");
    let moderation = Moderation::new(
        PgModeration::new(pool),
        world.clone(),
        i.clock.clone() as Arc<dyn Clock>,
    );
    let ban = PunishmentOrder::Give {
        owner: PunishmentOwner::Account(mallory.id),
        kind: 1,
        starts_at: now(),
        ends_at: None,
        machine: true,
    };
    moderation.change(i.desk.gm, ban).await.unwrap();
    assert!(plays_unbanned().await, "not at once");
    assert!(world.playing_character(character).await.unwrap().is_some());
    let opened = world.open_session(SessionAccount::from(&zed)).await;
    assert!(
        matches!(opened, Err(ro_game::world::WorldError::Punished)),
        "{opened:?}"
    );
    // Vacuum guard: read again, the machine ban holds for Ali.
    world.punishments_changed(ali.id).await.unwrap();
    assert!(!plays_unbanned().await, "read again, Ali is shut out");
}
