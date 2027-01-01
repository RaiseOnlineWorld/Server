//! Channels (Phase 2 Task 17; spec 8 as amended by Task 2; K113 Q2/Q3, K119 (1)): the wire zone
//! number and name of channel n, World's channel registry (numbers from the game-server rows,
//! fill-first in channel-number order, seats per channel, open/close), the channel's endpoint in
//! the selection, the in-zone channel list `zoneChannelInfo` and the 0x35 zone card of channel n.
//! Channels opened and closed by load (Phase 8 Task 25) are in `channels/load.rs`.
//! Quick: in-memory repositories, fake instances, no database.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use glam::Vec3;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_db::{
    AccountRepo, AccountRow, Appearance, CharacterRepo, MORPH_ARRAY_LEN, MemAccountRepo,
    MemCharacterRepo, NewCharacter, PasswordHash,
};
use ro_game::instance::{InstanceHandle, InstanceId, InstanceInput};
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::world::{
    ChannelEntry, ChannelKey, ChannelListUpdate, ChannelNo, ChannelOpen, ChannelRules, EndpointId,
    SessionAccount, WorldConfig, WorldDeps, WorldError, WorldHandle, channel_name, room_name,
    spawn_world, wire_zone_number,
};
use ro_game::zone::channel_info::{self, rules_data, zone_channel_info};
use ro_protocol::FString;
use ro_protocol::structs::{ChannelSpesificRulesData, ZoneNetworkChannel};
use ro_util::credential::SessionKey;
use ro_util::{CharacterId, Clock, ManualClock, ZoneId};
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

const DORION: ZoneId = ZoneId(common::DORION);
const QUEUE: usize = 16;
const START_MILLIS: i64 = 1_765_000_000_000;
/// How long a test waits for an input that must not come (World answers every request first).
const QUIET: Duration = Duration::from_millis(200);

fn ch(n: u16) -> ChannelNo {
    ChannelNo::new(n).unwrap()
}

fn key(n: u16) -> ChannelKey {
    ChannelKey::new(DORION, ch(n))
}

// ------------------------------------------------------------------------------------------------
// Numbering
// ------------------------------------------------------------------------------------------------

#[test]
fn channel_two_of_dorion_is_7001() {
    // Official session (Task 13): channel 1 = zone 7000 "Dorion 1", channel 2 = zone 7001.
    assert_eq!(wire_zone_number(DORION, ChannelNo::FIRST), Some(DORION));
    assert_eq!(wire_zone_number(DORION, ch(2)), Some(ZoneId(7001)));
    assert_eq!(key(5).wire_zone_number(), Some(ZoneId(7004)));
    assert_eq!(channel_name("Dorion", ch(2)), "Dorion 2");
    let entry = ChannelEntry::new(key(2), "Dorion", ChannelRules::default()).unwrap();
    assert_eq!(
        (entry.wire_zone, entry.name.as_str()),
        (ZoneId(7001), "Dorion 2")
    );
}

#[test]
fn a_room_server_names_itself_name_dash_zone() {
    // K409 (11): the official room servers name themselves "<name>-<zone>" (0x35 and SetZoneName of the
    // recordings of 2026-12-25 and 2026-12-26): the zone name in one word, then its number.
    assert_eq!(
        room_name("Land of Despair", ZoneId(15000)),
        "LandOfDespair-15000"
    );
    assert_eq!(room_name("SnowWar", ZoneId(18501)), "SnowWar-18501");
    // Words already capitalised keep their inner capitals; extra blanks are dropped.
    assert_eq!(
        room_name(" Death  Match ", ZoneId(18000)),
        "DeathMatch-18000"
    );
}

#[test]
fn wire_number_overflow_is_refused() {
    let top = ZoneId(i32::MAX);
    assert_eq!(wire_zone_number(top, ChannelNo::FIRST), Some(top));
    assert_eq!(wire_zone_number(top, ch(2)), None);
    assert!(
        ChannelEntry::new(ChannelKey::new(top, ch(2)), "Top", ChannelRules::default()).is_none()
    );
    assert_eq!(ChannelNo::new(0), None, "channels count from 1");
}

/// Phase 5 Task 5b, package 6: a provisional (negative) zone number, as the clan dungeon's -5, gets no wire
/// number, no channel entry and no world, so it can reach no client; the content keeps the zone prepared.
#[test]
fn a_provisional_zone_number_never_reaches_the_wire() {
    for provisional in [ZoneId(-1), ZoneId(-2), ZoneId(-4), ZoneId(-5)] {
        assert_eq!(wire_zone_number(provisional, ChannelNo::FIRST), None);
        assert_eq!(wire_zone_number(provisional, ch(2)), None);
        assert!(
            ChannelEntry::new(
                ChannelKey::new(provisional, ChannelNo::FIRST),
                "Clan Dungeon",
                ChannelRules::default()
            )
            .is_none()
        );
        // Dorion stays: the class starts of the common content land there.
        let content = common::content_builder(common::dorion())
            .zone(ro_content::ZoneDefinition {
                zone_id: provisional,
                ..common::dorion()
            })
            .build()
            .unwrap();
        let setup = ro_game::zone::world_actors::ZoneSetup::from_content(
            &content,
            provisional,
            1,
            None,
            ro_game::instance::ActorIdRange {
                first: 257,
                last: 999,
            },
            ro_game::instance::ActorIdRange {
                first: 1_000_000,
                last: 1_000_999,
            },
        );
        assert!(
            matches!(
                setup,
                Err(ro_game::zone::world_actors::ZoneSetupError::Provisional(zone)) if zone == provisional.0
            ),
            "{setup:?}"
        );
    }
    // vacuum guard: a real number keeps its wire number
    assert_eq!(
        wire_zone_number(ZoneId(1), ChannelNo::FIRST),
        Some(ZoneId(1))
    );
}

// ------------------------------------------------------------------------------------------------
// World: registry, selection, open/close, channel list
// ------------------------------------------------------------------------------------------------

struct Fixture {
    world: WorldHandle,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
    /// World's clock (Phase 8 Task 25: the wait of an empty channel).
    clock: Arc<ManualClock>,
    /// Where the instances' supervisors report an end: a test reports a crash through it (G-P8-24).
    closed: mpsc::Sender<ro_game::instance::InstanceClosed>,
}

fn fixture(default_capacity: u32) -> Fixture {
    let clock = Arc::new(ManualClock::new(START_MILLIS));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
    let spawned = spawn_world(
        WorldConfig {
            credential_ttl_ms: 60_000,
            session_ttl_s: 7_200,
            instance_capacity: default_capacity,
            queue_capacity: NonZeroUsize::new(QUEUE).unwrap(),
        },
        WorldDeps {
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(17)),
            characters: characters.clone(),
        },
    );
    Fixture {
        world: spawned.handle,
        accounts,
        characters,
        clock,
        closed: spawned.instance_closed,
    }
}

fn hash() -> PasswordHash {
    PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
        .unwrap()
}

impl Fixture {
    /// Opens channel `n` of Dorion on `endpoint` with `capacity` seats (`None`: the default) as
    /// instance `n`; returns the instance's inbound receiver.
    async fn open(
        &self,
        n: u16,
        endpoint: u32,
        capacity: Option<u32>,
    ) -> mpsc::Receiver<InstanceInput> {
        let (tx, rx) = mpsc::channel(QUEUE);
        let mut open = ChannelOpen::new(
            key(n),
            "Dorion",
            EndpointId(endpoint),
            InstanceHandle {
                id: InstanceId(u32::from(n)),
                tx,
            },
        )
        .unwrap();
        open.capacity = capacity;
        self.world.open_channel(open).await.unwrap();
        rx
    }

    /// A logged-in account with a character in Dorion: its session key and character.
    async fn player(&self, login: &str) -> (AccountRow, SessionKey, CharacterId) {
        let account = self.accounts.create(login, &hash()).await.unwrap();
        let character = self
            .characters
            .create(&NewCharacter {
                account: account.id,
                name: format!("{login}_hero"),
                nation: 1,
                race: 12,
                class: 101,
                level: 1,
                experience: 0,
                health: 41,
                mana: 21,
                strength: 100,
                stamina: 60,
                dexterity: 60,
                intelligence: 40,
                charisma: 40,
                stat_points: 0,
                skill_points: [0; 11],
                zone_id: DORION.0,
                position: Vec3::new(100.0, -200.0, 300.0),
                rotation_yaw: 90.0,
                appearance: Appearance {
                    skin_color_index: 1,
                    eye_index: 2,
                    hair_index: 3,
                    hair_color: -4,
                    eye_color: 5,
                    lip_edge_color: 6,
                    lip_center_color: 7,
                    eye_shadow_color: 8,
                    eyelash_color: 9,
                    head_tattoo_image_index: 255,
                    tattoo_color: 10,
                    mask_scalar: 11,
                    fade_distance: 12,
                    morph_array: vec![0; MORPH_ARRAY_LEN],
                },
                start: ro_db::StartGrant::default(),
                guessed_fields: vec![],
            })
            .await
            .unwrap()
            .id;
        let key = self
            .world
            .open_session(SessionAccount::from(&account))
            .await
            .unwrap();
        (account, key, character)
    }

    async fn select(&self, login: &str) -> Result<ro_game::world::Selection, WorldError> {
        let (account, key, character) = self.player(login).await;
        self.world.select(account.id, &key, character).await
    }
}

/// The next channel list an instance got.
async fn next_list(rx: &mut mpsc::Receiver<InstanceInput>) -> Vec<ChannelEntry> {
    next_update(rx).await.list
}

/// The next channel list an instance got, with its generation.
async fn next_update(rx: &mut mpsc::Receiver<InstanceInput>) -> ChannelListUpdate {
    match tokio::time::timeout(Duration::from_secs(5), rx.recv()).await {
        Ok(Some(InstanceInput::ChannelList(update))) => update,
        other => panic!("expected a channel list, got {other:?}"),
    }
}

/// Asserts the instance gets no input within [`QUIET`].
async fn nothing(rx: &mut mpsc::Receiver<InstanceInput>) {
    if let Ok(Some(input)) = tokio::time::timeout(QUIET, rx.recv()).await {
        panic!("expected nothing, got {input:?}");
    }
}

fn numbers(list: &[ChannelEntry]) -> Vec<(u16, i32, &str)> {
    list.iter()
        .map(|e| (e.key.channel.get(), e.wire_zone.0, e.name.as_str()))
        .collect()
}

#[tokio::test]
async fn fill_first_uses_channel_order_from_config() {
    // Channel 2 opens before channel 1: the selection still takes channel 1, the row's number,
    // never the registration order.
    let f = fixture(10);
    let _ch2 = f.open(2, 2, None).await;
    let _ch1 = f.open(1, 1, None).await;
    let selection = f.select("Ali").await.unwrap();
    assert_eq!(selection.channel, ChannelNo::FIRST);
    assert_eq!(selection.instance, InstanceId(1));
    let overview = f.world.overview().await.unwrap();
    let channels: Vec<(u32, u32)> = overview
        .instances
        .iter()
        .map(|i| (i.instance_id, i.channel))
        .collect();
    assert_eq!(
        channels,
        [(1, 1), (2, 2)],
        "channel-number order, numbers from the rows"
    );
}

#[tokio::test]
async fn full_channel_sends_the_next_player_to_channel_two() {
    let f = fixture(10);
    let _ch1 = f.open(1, 1, Some(2)).await;
    let _ch2 = f.open(2, 2, None).await;
    let mut picked = Vec::new();
    for login in ["Ali", "Kaan", "Ayse"] {
        picked.push(f.select(login).await.unwrap().channel.get());
    }
    assert_eq!(picked, [1, 1, 2], "channel 1 has two seats");
}

#[tokio::test]
async fn every_channel_full_is_refused() {
    let f = fixture(1);
    let _ch1 = f.open(1, 1, None).await;
    f.select("Ali").await.unwrap();
    assert!(matches!(
        f.select("Kaan").await,
        Err(WorldError::ChannelsFull { zone }) if zone == DORION
    ));
}

#[tokio::test]
async fn selection_names_the_channel_endpoint() {
    let f = fixture(10);
    let _ch1 = f.open(1, 1, Some(1)).await;
    let _ch2 = f.open(2, 7, None).await;
    let first = f.select("Ali").await.unwrap();
    assert_eq!(
        (first.zone_endpoint, first.channel.get()),
        (EndpointId(1), 1)
    );
    let second = f.select("Kaan").await.unwrap();
    assert_eq!(
        (second.zone_endpoint, second.channel.get(), second.zone),
        (EndpointId(7), 2, DORION),
        "channel 2's own endpoint; the zone stays the main number"
    );
}

#[tokio::test]
async fn close_channel_refused_while_occupied() {
    let f = fixture(10);
    let _ch1 = f.open(1, 1, None).await;
    let _ch2 = f.open(2, 2, None).await;
    // a selection reserves a seat on channel 1
    f.select("Ali").await.unwrap();
    assert!(matches!(
        f.world.close_channel(key(1)).await,
        Err(WorldError::ChannelBusy { zone, channel }) if zone == DORION && channel == ChannelNo::FIRST
    ));
    // the empty channel 2 closes; then it is no longer open
    f.world.close_channel(key(2)).await.unwrap();
    assert!(matches!(
        f.world.close_channel(key(2)).await,
        Err(WorldError::ChannelNotOpen { .. })
    ));
    // the same channel cannot open twice
    let (tx, _rx) = mpsc::channel(QUEUE);
    let again = ChannelOpen::new(
        key(1),
        "Dorion",
        EndpointId(1),
        InstanceHandle {
            id: InstanceId(9),
            tx,
        },
    )
    .unwrap();
    assert!(matches!(
        f.world.open_channel(again).await,
        Err(WorldError::ChannelOpen { .. })
    ));
}

#[tokio::test]
async fn a_zone_without_an_open_channel_is_not_served() {
    let f = fixture(10);
    assert!(matches!(
        f.select("Ali").await,
        Err(WorldError::ZoneNotServed { zone }) if zone == DORION
    ));
}

#[tokio::test]
async fn channel_list_reaches_every_instance_when_a_channel_opens() {
    let f = fixture(10);
    let mut ch1 = f.open(1, 1, None).await;
    nothing(&mut ch1).await;
    let mut ch2 = f.open(2, 2, None).await;
    let expected = [(1, 7000, "Dorion 1"), (2, 7001, "Dorion 2")];
    let first = next_update(&mut ch1).await;
    assert_eq!(numbers(&first.list), expected);
    assert_eq!(
        next_update(&mut ch2).await,
        first,
        "every channel gets the same list"
    );
    // a third channel: both earlier channels and the new one get the longer list, newer
    let mut ch3 = f.open(3, 3, None).await;
    let mut second = Vec::new();
    for rx in [&mut ch1, &mut ch2, &mut ch3] {
        let update = next_update(rx).await;
        assert_eq!(update.list.len(), 3);
        second.push(update.generation);
    }
    assert!(second.iter().all(|g| *g > first.generation), "{second:?}");
    // closing channel 3 tells the other two, newer again
    f.world.close_channel(key(3)).await.unwrap();
    for rx in [&mut ch1, &mut ch2] {
        let update = next_update(rx).await;
        assert_eq!(numbers(&update.list), expected);
        assert!(update.generation > second[0]);
    }
}

#[tokio::test]
async fn single_channel_zone_sends_an_empty_channel_list() {
    // A single-channel zone's one instance is told nothing (its zoneChannelInfo stays the class
    // default, the empty array) ...
    let f = fixture(10);
    let mut ch1 = f.open(1, 1, None).await;
    nothing(&mut ch1).await;
    // ... and a list of one channel is the empty array.
    let one = vec![ChannelEntry::new(key(1), "Dorion", ChannelRules::default()).unwrap()];
    assert!(zone_channel_info(&one, ch(1)).is_empty());
    // A zone that drops back to one channel tells its last channel so (an empty array again).
    let mut ch2 = f.open(2, 2, None).await;
    next_list(&mut ch1).await;
    next_list(&mut ch2).await;
    f.world.close_channel(key(2)).await.unwrap();
    let last = next_list(&mut ch1).await;
    assert_eq!(last.len(), 1);
    assert!(zone_channel_info(&last, ch(1)).is_empty());
}

// ------------------------------------------------------------------------------------------------
// zoneChannelInfo and 0x35
// ------------------------------------------------------------------------------------------------

/// The official form (official session 2, R-06 #2): the rows list only the zone's other channels,
/// each with `ChannelId` 1 (fact `udp.channel_rules.channel_id`), and their own rules.
#[test]
fn zone_channel_info_lists_the_other_channels_with_channel_id_1() {
    let rules = ChannelRules {
        is_row_enable: true,
        is_fishing_disabled: true,
        ..ChannelRules::default()
    };
    let list = vec![
        ChannelEntry::new(key(1), "Dorion", ChannelRules::default()).unwrap(),
        ChannelEntry::new(key(2), "Dorion", rules).unwrap(),
        ChannelEntry::new(key(3), "Dorion", ChannelRules::default()).unwrap(),
    ];
    let row = |zone: i32, name: &str, rules: ChannelRules| ZoneNetworkChannel {
        m_n_zone_number: zone,
        zone_name: FString::new(name),
        zone_spesific_parameters: ChannelSpesificRulesData {
            channel_id: 1,
            is_row_enable: rules.is_row_enable,
            is_crafting_disabled: false,
            is_fishing_disabled: rules.is_fishing_disabled,
            is_all_drop_disabled: false,
            is_item_drop_disabled: false,
            is_gold_drop_disabled: false,
        },
    };
    // Channel 1 sees 2 and 3 (official Dorion 1 listed only "7001 Dorion 2").
    assert_eq!(
        zone_channel_info(&list, ch(1)),
        [
            row(7001, "Dorion 2", rules),
            row(7002, "Dorion 3", ChannelRules::default())
        ]
    );
    // Channel 2 sees 1 and 3, never itself (official Dorion 2 listed only "7000 Dorion 1").
    let two = zone_channel_info(&list, ch(2));
    assert_eq!(
        two,
        [
            row(7000, "Dorion 1", ChannelRules::default()),
            row(7002, "Dorion 3", ChannelRules::default())
        ]
    );
    // Every ChannelId is the observed 1, whatever the channel.
    assert_eq!(rules_data(rules).channel_id, 1);
    assert_eq!(channel_info::CHANNEL_ID, 1);
    assert_eq!(
        rules_data(rules),
        zone_channel_info(&list, ch(1))[0].zone_spesific_parameters
    );
}

#[test]
fn zone_info_0x35_carries_the_wire_number() {
    let zone = common::dorion();
    let p = common::player(&common::warrior_row(), 1);
    let social = SocialPorts {
        chat_url: "https://chat.example.test:9443/".to_owned(),
        auction_url: "https://auction.example.test:9444/".to_owned(),
        clan_url: "https://clan.example.test:9096/".to_owned(),
    };
    for (channel, number, name) in [
        (1, 7000, "Dorion 1"),
        (2, 7001, "Dorion 2"),
        (5, 7004, "Dorion 5"),
    ] {
        let info = p
            .zone_info(&zone, channel, &social, ServerEvents::default())
            .unwrap();
        assert_eq!(info.zone_number, number, "channel {channel}");
        // official session 2: channel 2's three zone fields are all 7001 (the chat ids too)
        assert_eq!(
            (info.general_chat_id, info.trade_chat_id),
            (number, number),
            "channel {channel}"
        );
        assert_eq!(info.zone_name.as_bytes(), name.as_bytes());
    }
    assert!(
        p.zone_info(&zone, 0, &social, ServerEvents::default())
            .is_err(),
        "no channel 0"
    );
}

// ------------------------------------------------------------------------------------------------
// K127: the channel stored per character
// ------------------------------------------------------------------------------------------------

impl Fixture {
    /// Saves `character` as last seen on channel `channel` of its zone.
    async fn store_channel(&self, character: CharacterId, channel: u16) {
        let row = self.characters.load(character).await.unwrap().unwrap();
        self.characters
            .save_snapshot(&ro_db::CharacterSnapshot {
                id: row.id,
                zone_id: row.zone_id,
                channel: Some(channel),
                position: Vec3::new(1.0, 2.0, 3.0),
                rotation_yaw: row.rotation_yaw,
                level: row.level,
                experience: row.experience,
                writes_level_and_experience: true,
                health: row.health,
                mana: row.mana,
                appearance: row.appearance.clone(),
                game_total_seconds: row.game_total_seconds,
                logged_out_at: None,
                shortcuts: None,
                progress: None,
                saved_skills: None,
                professions: None,
                item_durations: Vec::new(),
                item_rune_flags: Vec::new(),
                item_decrements: Vec::new(),
                premiums: None,
                helper: None,
                auto_loot: None,
                hides_equipment_info: None,
                points: None,
                quests: ro_db::QuestSave::default(),
                settled_rewards: Vec::new(),
            })
            .await
            .unwrap();
    }

    /// A player whose character was last on channel `channel`, selected now.
    async fn select_stored(
        &self,
        login: &str,
        channel: u16,
    ) -> Result<ro_game::world::Selection, WorldError> {
        let (account, key, character) = self.player(login).await;
        self.store_channel(character, channel).await;
        self.world.select(account.id, &key, character).await
    }
}

#[tokio::test]
async fn relogin_takes_the_stored_channel_if_open() {
    // K127 (K121 U-4): a character last on channel 2 returns to channel 2 although channel 1 has
    // seats (fill-first alone would pick channel 1).
    let f = fixture(10);
    let _ch1 = f.open(1, 1, None).await;
    let _ch2 = f.open(2, 2, None).await;
    let selection = f.select_stored("Ali", 2).await.unwrap();
    assert_eq!(
        (
            selection.channel.get(),
            selection.zone_endpoint,
            selection.zone
        ),
        (2, EndpointId(2), DORION)
    );
    // vacuum guard: without a stored channel, fill-first takes channel 1
    assert_eq!(f.select("Kaan").await.unwrap().channel, ChannelNo::FIRST);
}

#[tokio::test]
async fn a_stored_channel_that_is_closed_or_full_falls_back_to_fill_first() {
    let f = fixture(10);
    let _ch1 = f.open(1, 1, None).await;
    let _ch2 = f.open(2, 2, Some(1)).await;
    // channel 3 is not open
    assert_eq!(
        f.select_stored("Ali", 3).await.unwrap().channel,
        ChannelNo::FIRST
    );
    // channel 2's one seat goes to the first character stored there, the next one falls back
    assert_eq!(f.select_stored("Kaan", 2).await.unwrap().channel.get(), 2);
    assert_eq!(
        f.select_stored("Ayse", 2).await.unwrap().channel,
        ChannelNo::FIRST
    );
}

#[test]
fn player_info_0x31_carries_the_channel_wire_zone_and_the_save_keeps_the_channel() {
    let mut p = common::player(&common::warrior_row(), 1);
    assert_eq!(
        p.inventory_sync().unwrap().zone,
        7000,
        "channel 1: the main zone"
    );
    p.channel = 2;
    // K127: 0x31 PlayerInfoDb.Zone is the channel's wire zone number; the save keeps the main
    // zone and the channel apart
    assert_eq!(p.inventory_sync().unwrap().zone, 7001);
    let snapshot = p.snapshot();
    assert_eq!((snapshot.zone_id, snapshot.channel), (7000, Some(2)));
    p.channel = 0;
    assert!(p.inventory_sync().is_err(), "no channel 0");
}

// ------------------------------------------------------------------------------------------------
// Close refusal (Task 17 review I-3)
// ------------------------------------------------------------------------------------------------

fn busy(result: Result<(), WorldError>, n: u16) {
    assert!(
        matches!(
            result,
            Err(WorldError::ChannelBusy { zone, channel }) if zone == DORION && channel.get() == n
        ),
        "channel {n}: {result:?}"
    );
}

#[tokio::test]
async fn close_channel_refused_with_an_admitted_player() {
    let f = fixture(10);
    let _ch1 = f.open(1, 1, None).await;
    let _ch2 = f.open(2, 2, None).await;
    let (account, session_key, character) = f.player("Ali").await;
    f.world
        .select(account.id, &session_key, character)
        .await
        .unwrap();
    // the zone login uses the ticket up: the player is in the game on channel 1, nothing else
    // holds the channel (the admission is kept, as an instance would: dropping it ends the
    // in-game record)
    let _admitted = f
        .world
        .resolve_tcp_login(EndpointId(1), session_key.as_str(), character)
        .await
        .unwrap();
    busy(f.world.close_channel(key(1)).await, 1);
    // vacuum guard: the empty channel closes
    f.world.close_channel(key(2)).await.unwrap();
}

#[tokio::test]
async fn close_channel_refused_with_a_login_in_progress() {
    let f = fixture(10);
    let mut ch1 = f.open(1, 1, None).await;
    let (account, session_key, character) = f.player("Ali").await;
    f.world
        .select(account.id, &session_key, character)
        .await
        .unwrap();
    // in the game on channel 1 (the admission is kept)
    let _admitted = f
        .world
        .resolve_tcp_login(EndpointId(1), session_key.as_str(), character)
        .await
        .unwrap();
    // the character was last on channel 2 (K127), which opens now: the next selection takes it,
    // and its zone login waits for the channel-1 player's final save
    f.store_channel(character, 2).await;
    let _ch2 = f.open(2, 2, None).await;
    let _ = next_list(&mut ch1).await;
    let selection = f
        .world
        .select(account.id, &session_key, character)
        .await
        .unwrap();
    assert_eq!(selection.channel.get(), 2);
    let world = f.world.clone();
    let session = session_key.as_str().to_owned();
    let login = tokio::spawn(async move {
        world
            .resolve_tcp_login(EndpointId(2), &session, character)
            .await
    });
    // the channel-1 instance is told to drop its player: the login is in its barrier stage
    match tokio::time::timeout(Duration::from_secs(5), ch1.recv()).await {
        Ok(Some(InstanceInput::PlayerLeave { character: c, .. })) => assert_eq!(c, character),
        other => panic!("expected the previous player's leave, got {other:?}"),
    }
    // channel 2 has no player and no reservation, only the login in progress
    busy(f.world.close_channel(key(2)).await, 2);
    assert!(!login.is_finished(), "the login still waits");
}

// ------------------------------------------------------------------------------------------------
// CurrentChannelSpesificRules (Task 17 review I-4)
// ------------------------------------------------------------------------------------------------

/// Sweep A (P11-055), checked again for the follow-ups: the official room servers replicate `GameShopTax` 3.0
/// (Land of Despair 2026-12-26, the Snowball War 2026-12-25), every other zone server 2.0; the marketplace rates
/// (`GameAHTax`) are the same on both. A room's setup takes `MarketRoomMerchantTaxPercent` (content 0990).
#[test]
fn a_room_replicates_its_own_merchant_tax() {
    use ro_content::test_support::ContentBuilder;
    use ro_content::{LevelSelection, ValueStatus, ZoneLevel};
    use ro_game::instance::ActorIdRange;
    use ro_game::zone::world_actors::ZoneSetup;
    use ro_util::ClientBuild;

    let content = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(common::dorion())
        .zone_level(ZoneLevel {
            zone_id: DORION,
            level_path: "/Game/Maps/Dorion/L_Dorion".to_owned(),
            map_name: None,
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Verified,
        })
        .build()
        .unwrap();
    let mut setup = ZoneSetup::from_content(
        &content,
        DORION,
        1,
        None,
        ActorIdRange {
            first: 257,
            last: 999,
        },
        ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap();
    assert_eq!(setup.game_state.game_shop_tax.value().copied(), Some(2.0));
    let marketplace = setup.game_state.game_ah_tax.value().cloned();
    assert_eq!(marketplace.as_ref().map(Vec::len), Some(10), "vacuum guard");
    setup.room_market_taxes(&content);
    assert_eq!(setup.game_state.game_shop_tax.value().copied(), Some(3.0));
    assert_eq!(
        setup.game_state.game_ah_tax.value().cloned(),
        marketplace,
        "the marketplace rates stay"
    );
}

#[test]
fn channel_rules_come_from_the_rule_row_and_set_only_true_flags() {
    use ro_content::test_support::ContentBuilder;
    use ro_content::{ChannelRule, LevelSelection, ValueStatus, ZoneLevel};
    use ro_game::instance::ActorIdRange;
    use ro_game::zone::world_actors::{ZoneNet, ZoneSetup};
    use ro_util::ClientBuild;

    let rule = ChannelRule {
        is_row_enable: true,
        is_fishing_disabled: true,
        ..ChannelRule::default()
    };
    let content = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(common::dorion())
        .zone_level(ZoneLevel {
            zone_id: DORION,
            level_path: "/Game/Maps/Dorion/L_Dorion".to_owned(),
            map_name: None,
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Verified,
        })
        .channel_rule(DORION, 2, rule)
        .build()
        .unwrap();
    let npc_ids = ActorIdRange {
        first: 257,
        last: 999,
    };
    let players = ActorIdRange {
        first: 9000,
        last: 9999,
    };
    let clock = ManualClock::new(START_MILLIS);
    let net = |channel: u32| {
        let setup = ZoneSetup::from_content(
            &content,
            DORION,
            channel,
            None,
            npc_ids,
            ro_game::instance::ActorIdRange {
                first: 1_000_000,
                last: 1_000_999,
            },
        )
        .unwrap();
        ZoneNet::new(setup, clock.now(), 30, players).unwrap()
    };
    // channel 2 has the row: its true flags are set, the false ones keep the class default; its
    // ChannelId is the observed 1 (official Dorion 2), not the channel number
    let two = net(2);
    let rep = two.game_state();
    assert_eq!(
        rep.current_channel_spesific_rules_channel_id.value(),
        Some(&1)
    );
    assert_eq!(
        rep.current_channel_spesific_rules_is_row_enable.value(),
        Some(&true)
    );
    assert_eq!(
        rep.current_channel_spesific_rules_is_fishing_disabled
            .value(),
        Some(&true)
    );
    for unset in [
        &rep.current_channel_spesific_rules_is_crafting_disabled,
        &rep.current_channel_spesific_rules_is_all_drop_disabled,
        &rep.current_channel_spesific_rules_is_item_drop_disabled,
        &rep.current_channel_spesific_rules_is_gold_drop_disabled,
    ] {
        assert_eq!(unset.value(), None);
    }
    // channel 1 has no row: only the channel id is set
    let one = net(1);
    let rep = one.game_state();
    assert_eq!(
        rep.current_channel_spesific_rules_channel_id.value(),
        Some(&1)
    );
    assert_eq!(
        rep.current_channel_spesific_rules_is_row_enable.value(),
        None
    );
    assert_eq!(
        rep.current_channel_spesific_rules_is_fishing_disabled
            .value(),
        None
    );
}

#[path = "channels/load.rs"]
mod load;
