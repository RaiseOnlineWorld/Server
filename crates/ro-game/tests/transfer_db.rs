//! A zone transfer's destination across a server restart on Postgres (plan Phase 2 Task 27, spec 17:
//! the state persists across relogin and restart), and a GM teleport into another zone (Task 29's
//! `ZoneTransfer` seam, Task 27 fix round 2).
//!
//! The whole chain runs: a player in Dorion (World admission, zone TCP join, a simulated client's UDP
//! join) clicks the gate to Lunaskar, or a GM sends it there; World issues the transfer; the
//! instance sends `TeleportUserSucces` and, after the departure delay, removes the player with its
//! final save at the destination, which the persistence writer saves through `PgCharacterRepo`. The
//! client never arrives. Then a new World on the same database (the restart) selects the character
//! into Lunaskar at the arrival spot.
//!
//! Needs `RO_TEST_DB_URL` (fails without it, R-TEST-2). It runs in a rollback database
//! (`TestDb::tx`, K100): the writer's "commit" is the release of a savepoint on the test's one
//! connection, and the restarted World reads through that same connection (review R1-M-4). What it
//! shows is that the destination is what the final save wrote and what a new World selects from the
//! database; it does not exercise a second session's view of a real commit.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;
#[path = "common/ue_client.rs"]
mod ue_client;

use bytes::Bytes;
use glam::{IVec3, Vec3};
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, AccountRow, CharacterRepo, NewCharacter, PasswordHash, PgAccountRepo,
    PgCharacterRepo, StartGrant,
};
use ro_game::gm::{GmCommand, GmContext, GmOutcome, execute};
use ro_game::instance::{
    ActorIdRange, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceHandle, InstanceId,
    InstanceInput, PlayerJoin, UdpAttach, WorldNotifier,
};
use ro_game::movement::SpeedCheckConfig;
use ro_game::nav::AlwaysWalkable;
use ro_game::persist::{PersistConfig, PersistHandle, spawn_writer};
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::teleport::gate::TRANSFER_LEAVE_DELAY;
use ro_game::unit::PlayerId;
use ro_game::world::{
    AdmissionId, ChannelKey, ChannelNo, ChannelOpen, EndpointId, SessionAccount, WorldConfig,
    WorldDeps, WorldHandle, WorldTransfers, spawn_world,
};
use ro_game::zone::world_actors::ZoneSetup;
use ro_game::zone::{OutboundDatagram, TcpSessionDeps, UdpLinkId};
use ro_net_ue::{InitialSequences, NetGuidCache, UeConnection};
use ro_protocol::TcpMessage;
use ro_protocol::nmt::{Join, Netspeed, NmtMessage};
use ro_protocol::rep::FieldMask;
use ro_protocol::tcp::GateTeleportRequest;
use ro_protocol::text::AnsiString;
use ro_protocol::udp::SocialGameStateCRep;
use ro_util::{CharacterId, Clock, ManualClock, ZoneId};
use std::net::{Ipv4Addr, SocketAddr};
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use ue_client::Client;

const START_MILLIS: i64 = 1_765_000_000_000;
const DORION: ZoneId = ZoneId(common::DORION);
const LUNASKAR: ZoneId = ZoneId(common::LUNASKAR);
const QUEUE: usize = 64;
const DORION_ENDPOINT: EndpointId = EndpointId(1);
const LUNASKAR_ENDPOINT: EndpointId = EndpointId(2);
/// K91 (9): a save every 60 s (guessed); longer than this test runs.
const SAVE_INTERVAL_S: u64 = 60;
/// Upper bound of one database round trip of this test (hang guard, not a tolerance).
const GUARD: Duration = Duration::from_secs(60);
const KARUS: i32 = 1;
/// `ClassRace::OrcWarriorMale`, `CharacterClass::Warrior`, `EPlayerClass::Warlord`.
const RACE: i32 = 8;
const FAMILY: i32 = 0;
const CLASS: i32 = 106;
const CLIENT_ID: u8 = 4;
const SEQUENCES: InitialSequences = InitialSequences {
    server: 4415,
    client: 9030,
};
const LINK: UdpLinkId = UdpLinkId(77);

/// The content rows the character's foreign keys need: the class, its level, Dorion and Lunaskar.
async fn seed(db: &TestDb) {
    let pool = db.pool();
    sqlx::query("INSERT INTO content.class_coefficient VALUES ($1, 1,1,1,1,1,1,1,1,1,1,1,1,1,1,1) ON CONFLICT DO NOTHING")
        .bind(CLASS)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO content.class_start VALUES
         ($1, $2, $3, $4, 70, 70, 60, 50, 40, 10, 'guessed', 41, 21, 'guessed', 7000, 0, 0, 0, 0, 0)
         ON CONFLICT DO NOTHING",
    )
    .bind(RACE)
    .bind(KARUS)
    .bind(FAMILY)
    .bind(CLASS)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO content.level_exp VALUES (1, 1000) ON CONFLICT DO NOTHING")
        .execute(pool)
        .await
        .unwrap();
    for zone in [DORION, LUNASKAR] {
        sqlx::query(
            "INSERT INTO content.zone_definition VALUES
             ($1, 'z', 'z', 0, NULL, NULL, 0, 0, 0, 1, 100, 0, 0, 0, 0,
              false, false, false, false, 0, false, false, false, false, false, false, false,
              false, false, false, false, false, NULL, 100, NULL, 0, 0, 'guessed', 'test')
             ON CONFLICT DO NOTHING",
        )
        .bind(zone.0)
        .execute(pool)
        .await
        .unwrap();
    }
}

/// A new account with one level-1 Karus warrior standing at the Karus town of L_Dorion, 10 m from
/// the test gate.
async fn account(db: &TestDb) -> (AccountRow, CharacterId) {
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = PgAccountRepo::new(db.pool().clone())
        .create("Gatewalker", &hash)
        .await
        .unwrap();
    let row = common::warrior_row();
    let character = PgCharacterRepo::new(db.pool().clone())
        .create(&NewCharacter {
            account: account.id,
            name: "Gatewalker_hero".to_owned(),
            nation: KARUS,
            race: RACE,
            class: CLASS,
            level: 1,
            experience: 0,
            health: 41,
            mana: 21,
            strength: 70,
            stamina: 70,
            dexterity: 60,
            intelligence: 50,
            charisma: 40,
            stat_points: 10,
            skill_points: [0; 11],
            zone_id: DORION.0,
            position: common::KARUS_TOWN,
            rotation_yaw: 0.0,
            appearance: row.appearance,
            start: StartGrant::default(),
            guessed_fields: vec![],
        })
        .await
        .unwrap();
    // Phase 3 Task 23: a gate costs gold, charged when World issues the transfer.
    sqlx::query("UPDATE game.character SET gold = $1 WHERE character_id = $2")
        .bind(10 * common::GATE_COST)
        .bind(character.id.0)
        .execute(db.pool())
        .await
        .unwrap();
    (account, character.id)
}

fn setup() -> ZoneSetup {
    ZoneSetup {
        zone: DORION,
        zone_name: "Dorion".to_owned(),
        channel: 1,
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path: common::DORION_LEVEL.to_owned(),
        world_settings: Some("WorldSettings_1".to_owned()),
        level_actors: Vec::new(),
        npc_actor_ids: ActorIdRange {
            first: 257,
            last: 999,
        },
        spawned_actor_ids: ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
        game_state: SocialGameStateCRep::default(),
        game_state_fields: FieldMask::empty(),
        world_time_at_start_s: 0.0,
        elapsed_at_start_s: 0,
        netguids: NetGuidCache::new(),
    }
}

/// One run of the server: World on Postgres, the persistence writer, the Dorion instance and a
/// Lunaskar channel (a fake instance) with an advertised address.
struct Run {
    world: WorldHandle,
    persist: PersistHandle,
    instance: Instance,
    tx: mpsc::Sender<InstanceInput>,
    _lunaskar: mpsc::Receiver<InstanceInput>,
    _closed: mpsc::Sender<ro_game::instance::InstanceClosed>,
}

async fn start(db: &TestDb, clock: &Arc<ManualClock>) -> Run {
    let repo = Arc::new(PgCharacterRepo::new(db.pool().clone()));
    let spawned = spawn_world(
        WorldConfig {
            credential_ttl_ms: 60_000,
            session_ttl_s: 7_200,
            instance_capacity: 10,
            queue_capacity: NonZeroUsize::new(QUEUE).unwrap(),
        },
        WorldDeps {
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(27)),
            characters: repo.clone(),
        },
    );
    let (persist, _writer) = spawn_writer(
        repo,
        Arc::new(ro_db::PgItemRepo::new(db.pool().clone())),
        PersistConfig {
            save_interval_s: NonZeroU64::new(SAVE_INTERVAL_S).unwrap(),
            ..PersistConfig::default()
        },
        clock.clone() as Arc<dyn Clock>,
    );
    let (tx, rx) = mpsc::channel(QUEUE);
    let (notifier, _) = mpsc::channel(1);
    let id = InstanceId(1);
    let mut instance = Instance::new(
        id,
        InstanceDef {
            name: "Dorion 1".to_owned(),
            zone: DORION,
            channel: 1,
        },
        InstanceDeps {
            config: InstanceConfig {
                tick_hz: NonZeroU32::new(30).unwrap(),
                inbound_capacity: NonZeroUsize::new(QUEUE).unwrap(),
                player_actor_ids: ActorIdRange {
                    first: 9000,
                    last: 9999,
                },
            },
            clock: clock.clone(),
            nav: Arc::new(AlwaysWalkable),
            systems: Vec::new(),
            world: WorldNotifier::new(notifier),
            session: TcpSessionDeps {
                content: Arc::new(common::content()),
                social: SocialPorts {
                    chat_url: "https://chat.example.test:9443/".to_owned(),
                    auction_url: "https://auction.example.test:9444/".to_owned(),
                    clan_url: "https://clan.example.test:9096/".to_owned(),
                },
                events: ServerEvents::default(),
                speed_check: SpeedCheckConfig::K91,
                movement: ro_game::movement::MovementConfig::default(),
                wire: ro_protocol::wire_dump::WireDump::off(),
                transfers: Arc::new(WorldTransfers::new(
                    spawned.handle.clone(),
                    [DORION, LUNASKAR],
                )),
                server_zone: ro_game::server_zone::ServerZone::default(),
                server: ro_game::server_number::ServerNumber::DEVELOPMENT,
            },
            persist: persist.clone(),
            save_interval: Duration::from_secs(SAVE_INTERVAL_S),
            rng: Box::new(StdRng::seed_from_u64(25)),
            items: ro_game::instance::ItemDeps::new(ro_util::Gold(2_100_000_000)),
        },
        rx,
    );
    instance.set_zone(setup()).unwrap();
    spawned
        .handle
        .open_channel(
            ChannelOpen::new(
                ChannelKey::new(DORION, ChannelNo::FIRST),
                "Dorion",
                DORION_ENDPOINT,
                InstanceHandle { id, tx: tx.clone() },
            )
            .unwrap(),
        )
        .await
        .unwrap();
    let (lunaskar_tx, lunaskar) = mpsc::channel(QUEUE);
    let mut open = ChannelOpen::new(
        ChannelKey::new(LUNASKAR, ChannelNo::FIRST),
        "Lunaskar Kingdom",
        LUNASKAR_ENDPOINT,
        InstanceHandle {
            id: InstanceId(2),
            tx: lunaskar_tx,
        },
    )
    .unwrap();
    open.address = Some(SocketAddr::from((Ipv4Addr::new(203, 0, 113, 42), 2000)));
    spawned.handle.open_channel(open).await.unwrap();
    Run {
        world: spawned.handle,
        persist,
        instance,
        tx,
        _lunaskar: lunaskar,
        _closed: spawned.instance_closed,
    }
}

/// Runs ticks (33 ms apart) until `done` or the guard, handing the server's datagrams to `client`.
async fn tick_until(
    run: &mut Run,
    clock: &Arc<ManualClock>,
    client: &mut Client,
    out: &mut mpsc::Receiver<OutboundDatagram>,
    mut done: impl FnMut(&Instance) -> bool,
) {
    let deadline = tokio::time::Instant::now() + GUARD;
    while !done(&run.instance) {
        assert!(tokio::time::Instant::now() < deadline, "never happened");
        clock.advance(Duration::from_millis(33));
        run.instance.tick(clock.now());
        while let Ok(OutboundDatagram::Send { bytes, .. }) = out.try_recv() {
            client.receive(&bytes);
        }
        // World and the writer answer on other tasks.
        tokio::task::yield_now().await;
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

/// A player in Dorion: World's admission, the zone TCP join and a simulated client's UDP join.
struct Entered {
    admission: AdmissionId,
    id: PlayerId,
    client: Client,
    out: mpsc::Receiver<OutboundDatagram>,
    /// The client end of the zone TCP connection, kept open.
    _tcp: tokio::io::DuplexStream,
}

/// The player of `account` enters Dorion over TCP and UDP.
async fn enter(
    run: &mut Run,
    clock: &Arc<ManualClock>,
    account: &AccountRow,
    character: CharacterId,
) -> Entered {
    let key = run
        .world
        .open_session(SessionAccount::from(account))
        .await
        .unwrap();
    run.world.select(account.id, &key, character).await.unwrap();
    let admission = tokio::time::timeout(
        GUARD,
        run.world
            .resolve_tcp_login(DORION_ENDPOINT, key.as_str(), character),
    )
    .await
    .expect("the zone login never completed")
    .unwrap();
    let admission_id = admission.admission;
    let (tcp_out, tcp_client) = common::connection(clock.clone()).await;
    run.tx
        .send(InstanceInput::PlayerJoin(Box::new(PlayerJoin {
            admission,
            session_key: key.clone(),
            tcp_out,
        })))
        .await
        .unwrap();
    run.instance.tick(clock.now());
    let id = run.instance.player_id(character).expect("the player is in");
    let (out_tx, mut out) = mpsc::channel(4096);
    let mut client = Client::new(CLIENT_ID, SEQUENCES.server, SEQUENCES.client);
    let mut conn = UeConnection::new(CLIENT_ID, SEQUENCES, clock.now());
    let hello = client.control(&[NmtMessage::Netspeed(Netspeed { rate: 1 })]);
    conn.on_datagram(&client.packet(&[hello]), clock.now())
        .unwrap();
    run.tx
        .send(InstanceInput::UdpAttach(Box::new(UdpAttach {
            character,
            admission: admission_id,
            link: LINK,
            addr: SocketAddr::from((Ipv4Addr::LOCALHOST, 50_000)),
            conn: Box::new(conn),
            out: out_tx,
        })))
        .await
        .unwrap();
    let join = client.control(&[
        NmtMessage::Netspeed(Netspeed { rate: 100_000 }),
        NmtMessage::Join(Join {}),
    ]);
    run.tx
        .send(InstanceInput::Udp {
            character,
            link: LINK,
            client_id: CLIENT_ID,
            datagram: Bytes::from(client.packet(&[join])),
        })
        .await
        .unwrap();
    tick_until(run, clock, &mut client, &mut out, |i| {
        i.udp_session(id).is_some_and(|s| s.is_joined())
    })
    .await;
    Entered {
        admission: admission_id,
        id,
        client,
        out,
        _tcp: tcp_client,
    }
}

/// The player leaves Dorion for the transfer World issued, after the departure delay; returns its
/// row as the server's final save wrote it.
async fn depart(
    run: &mut Run,
    clock: &Arc<ManualClock>,
    db: &TestDb,
    player: &mut Entered,
    character: CharacterId,
) -> ro_db::CharacterRow {
    let id = player.id;
    tick_until(run, clock, &mut player.client, &mut player.out, |i| {
        i.player(id).is_some_and(|p| p.transfer_pending())
    })
    .await;
    clock.advance(TRANSFER_LEAVE_DELAY);
    tick_until(run, clock, &mut player.client, &mut player.out, |i| {
        i.player_id(character).is_none()
    })
    .await;
    assert_eq!(run.persist.clone().drain().await.unwrap(), 0);
    PgCharacterRepo::new(db.pool().clone())
        .load(character)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn destination_survives_restart() {
    let db = TestDb::tx().await;
    seed(&db).await;
    let (account, character) = account(&db).await;
    let clock = Arc::new(ManualClock::new(START_MILLIS));

    // First run: the player enters Dorion over TCP and UDP.
    let mut run = start(&db, &clock).await;
    let mut player = enter(&mut run, &clock, &account, character).await;

    // The gate to Lunaskar (menu index 0): World issues the transfer, the player leaves after the
    // departure delay and its final save at the destination commits. The client never arrives.
    run.tx
        .send(InstanceInput::Tcp {
            character,
            admission: player.admission,
            msg: TcpMessage::GateTeleportRequest(GateTeleportRequest {
                destination_index: 0,
                gate_guid: AnsiString::from_bytes(common::GATE_GUID.as_bytes().to_vec()),
            }),
        })
        .await
        .unwrap();
    let row = depart(&mut run, &clock, &db, &mut player, character).await;
    assert_eq!(row.zone_id, LUNASKAR.0, "the server's final save");
    assert_eq!(row.channel, Some(1));
    // The gate's cost is charged exactly once across the transfer, its Consume committed by the
    // writer before the final save (Task 23 review I-1): the seeded gold less one cost.
    let charged_once = 10 * common::GATE_COST - common::GATE_COST;
    assert_eq!(row.gold, charged_once);
    let arrival = row.position;
    let to_town = (arrival.as_vec3() - common::LUNASKAR_TOWN)
        .truncate()
        .length();
    // Whole centimetres are stored, each axis truncated (`as_ivec3`): the stored spot lies less
    // than one centimetre from the drawn one on each horizontal axis, so less than √2 cm away
    // (review R1-M-5).
    assert!(
        to_town <= common::LUNASKAR_TOWN_RADIUS + std::f32::consts::SQRT_2,
        "{to_town}"
    );
    drop(player);
    drop(run);

    // Second run: a new World on the same database selects the character into Lunaskar, where
    // the never-arrived client logs in.
    clock.advance(Duration::from_secs(120));
    let run = start(&db, &clock).await;
    let key = run
        .world
        .open_session(SessionAccount::from(&account))
        .await
        .unwrap();
    let selection = run.world.select(account.id, &key, character).await.unwrap();
    assert_eq!(selection.zone, LUNASKAR);
    assert_eq!(selection.channel, ChannelNo::FIRST);
    assert_eq!(selection.instance, InstanceId(2));
    let row = PgCharacterRepo::new(db.pool().clone())
        .load(character)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.position, arrival);
    assert_ne!(row.position, IVec3::new(0, 0, 0));
    // The row the destination loads holds the one charge.
    assert_eq!(row.gold, charged_once);
}

/// Where the GM sends the player in Lunaskar (test value in whole centimetres, so the stored row
/// holds it exactly).
const GM_SPOT: Vec3 = Vec3::new(175_000.0, 12_000.0, 2_100.0);

#[tokio::test]
async fn a_gm_teleport_into_another_zone_moves_the_player_there() {
    // Task 29's ZoneTransfer seam with Task 27's transfer (fix round 2): the GM teleport to a
    // position of Lunaskar goes through World to the player's Dorion instance, which starts the
    // gate's zone transfer to that position; World issues it, the player leaves with its final save
    // there, and the next selection goes to Lunaskar.
    let db = TestDb::tx().await;
    seed(&db).await;
    let (account, character) = account(&db).await;
    let clock = Arc::new(ManualClock::new(START_MILLIS));
    let mut run = start(&db, &clock).await;
    let mut player = enter(&mut run, &clock, &account, character).await;
    let ctx = GmContext {
        world: run.world.clone(),
        transfer: Arc::new(WorldTransfers::new(run.world.clone(), [DORION, LUNASKAR])),
        development: false,
        notices: None,
        clock: clock.clone() as Arc<dyn Clock>,
        audit: None,
        events: None,
    };
    let command = GmCommand::Teleport {
        character,
        zone: Some(LUNASKAR),
        position: Some(GM_SPOT),
    };
    let gm = tokio::spawn(async move { execute(&ctx, command).await });
    let row = depart(&mut run, &clock, &db, &mut player, character).await;
    assert_eq!(
        gm.await.unwrap(),
        Ok(GmOutcome::Accepted),
        "accepted once queued"
    );
    assert_eq!(row.zone_id, LUNASKAR.0, "the server's final save");
    assert_eq!(row.channel, Some(1));
    assert_eq!(row.position, IVec3::new(175_000, 12_000, 2_100));
    let key = run
        .world
        .open_session(SessionAccount::from(&account))
        .await
        .unwrap();
    let selection = run.world.select(account.id, &key, character).await.unwrap();
    assert_eq!(selection.zone, LUNASKAR);
    assert_eq!(selection.instance, InstanceId(2));
}
