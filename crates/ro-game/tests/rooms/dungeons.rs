//! The dungeon desk (Phase 7 Tasks 10 and 11a) over World and the keeper: who enters, what it costs, what
//! happens when somebody of the group cannot, and how a finished dungeon ends. The test plays the instances:
//! it answers the desk's questions about the players ([`Hall`]).

use super::*;

use ro_content::event::EventRows;
use ro_content::event::definition::EventDefinitionRow;
use ro_content::event::dungeon::{DungeonDifficultyRow, DungeonRow, DungeonRows};
use ro_content::test_support::ContentBuilder;
use ro_content::{
    Content, LevelSelection, Nation, PlayerClass, Race, StartPoint, ValueStatus, ZoneLevel,
};
use ro_db::UsedEntries;
use ro_game::event::dungeon::desk::{DungeonDeps, DungeonRules, EntryReader, spawn_dungeon_desk};
use ro_game::event::dungeon::entry::{DungeonRefusal, EntryRefusal, Renewal};
use ro_game::event::dungeon::group::{Group, GroupChange, GroupFuture, Groups};
use ro_game::event::dungeon::port::{
    ClanRoomState, ClanRooms, ClanStep, DungeonDesk, DungeonInput, DungeonNotice, DungeonRequest,
    MemberFacts,
};
use ro_game::event::dungeon::wire::DungeonLine;
use ro_game::game_day::game_day;
use ro_protocol::enums::{EDungeonDifficulty, EDungeonType};
use ro_util::{AccountId, ClientBuild, ItemId};

const LEVEL: &str = "/Game/Maps/Swamp/L_Swamp";
const GROUP: i32 = 9;
const KEY: i32 = 700_000_001;
const ONCE: &str = r#"{"entry":{"daily":1},"minimum_players":1}"#;
const PAIR: &str = r#"{"entry":{"daily":1},"minimum_players":2}"#;
const UNKNOWN_KEY: &str =
    r#"{"entry":{"key":{"item_id":null,"price_gold":10000000}},"minimum_players":1}"#;
const WITH_KEY: &str =
    r#"{"entry":{"key":{"item_id":700000001,"price_gold":10000000}},"minimum_players":1}"#;

fn content(configuration: &str) -> Arc<Content> {
    let start = StartPoint {
        level_path: LEVEL.to_owned(),
        actor_name: "Start".to_owned(),
        location_cm: START,
        rotation_pitch_deg: 0.0,
        rotation_yaw_deg: 180.0,
        rotation_roll_deg: 0.0,
        town_nation: Nation::Karus,
        random_radius_cm: 0.0,
        nation: Nation::Karus,
        minimum_level: 1,
        maximum_level: 85,
        level_number: ROOM_ZONE.0,
        gate_name: String::new(),
        player_level_cap: 0,
    };
    let definition = EventDefinitionRow {
        event: EVENT,
        code: "darkness_cavern".to_owned(),
        name: "Darkness Cavern".to_owned(),
        module: "dungeon".to_owned(),
        room_type: Some(101),
        zone: Some(ROOM_ZONE),
        run_mode: "instance".to_owned(),
        minimum_level: None,
        maximum_level: None,
        minimum_battle_point: None,
        duration_minutes: Some(60),
        preparation_minutes: None,
        pause_minutes: None,
        winning_score: None,
        priority: 0,
        exclusive_group: None,
        rule_override: "{}".to_owned(),
        configuration: configuration.to_owned(),
        configuration_version: 1,
        is_enabled: true,
        row_status: ValueStatus::Guessed,
    };
    Arc::new(
        ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
            .zone_level(ZoneLevel {
                zone_id: ROOM_ZONE,
                level_path: LEVEL.to_owned(),
                map_name: None,
                level_selection: LevelSelection::Only,
                is_default: true,
                landing_level_number: None,
                row_status: ValueStatus::Verified,
            })
            .start_point(start)
            .events(EventRows {
                definitions: vec![definition],
                ..EventRows::default()
            })
            .dungeons(DungeonRows {
                dungeons: vec![DungeonRow {
                    zone: ROOM_ZONE,
                    title: "Darkness Cavern".to_owned(),
                    maximum_players: [1, 2, 3, 0],
                }],
                difficulties: vec![DungeonDifficultyRow {
                    zone: ROOM_ZONE,
                    difficulty: 0,
                    level_range: "70-85".to_owned(),
                }],
                ..DungeonRows::default()
            })
            .build()
            .unwrap(),
    )
}

/// Who has used its entry.
#[derive(Default)]
struct Spent(Mutex<Vec<UsedEntries>>);

impl EntryReader for Spent {
    fn used<'a>(
        &'a self,
        accounts: &'a [AccountId],
        zone: ZoneId,
    ) -> LedgerFuture<'a, Result<Vec<UsedEntries>, DbError>> {
        assert_eq!(zone, ROOM_ZONE);
        let used = self.0.lock().unwrap();
        let found = used
            .iter()
            .filter(|used| accounts.contains(&used.account))
            .copied()
            .collect();
        Box::pin(async move { Ok(found) })
    }
}

/// The one party of the test, and who was asked into it.
#[derive(Default)]
struct Party {
    group: Mutex<Option<Group>>,
    asked: Mutex<Vec<CharacterId>>,
}

impl Groups for Party {
    fn of(&self, character: CharacterId) -> GroupFuture<'_, Option<Group>> {
        let group = self.group.lock().unwrap().clone();
        Box::pin(async move { group.filter(|group| group.members.contains(&character)) })
    }

    fn invite(&self, group: i32, character: CharacterId) -> GroupFuture<'_, bool> {
        assert_eq!(group, GROUP);
        self.asked.lock().unwrap().push(character);
        Box::pin(async { true })
    }
}

/// What the instance of a player does with a key.
#[derive(Clone, Copy)]
enum Bag {
    /// The transaction commits: the record is written with it.
    Pays,
    /// It is refused.
    Refuses,
    /// It commits, but the player is gone before the instance can say so.
    PaysAndIsLost,
}

/// Plays an instance: answers questions, keeps the rest for the test.
struct Hall {
    facts: Arc<Mutex<BTreeMap<CharacterId, MemberFacts>>>,
    heard: mpsc::UnboundedReceiver<InstanceInput>,
}

impl Hall {
    fn new(mut queue: mpsc::Receiver<InstanceInput>, ledger: Arc<MemLedger>, bag: Bag) -> Self {
        let facts: Arc<Mutex<BTreeMap<CharacterId, MemberFacts>>> = Arc::default();
        let (keep, heard) = mpsc::unbounded_channel();
        let known = Arc::clone(&facts);
        tokio::spawn(async move {
            while let Some(input) = queue.recv().await {
                let input = match input {
                    InstanceInput::Dungeon(input) => *input,
                    other => {
                        let _ = keep.send(other);
                        continue;
                    }
                };
                match input {
                    DungeonInput::Ask(question) => {
                        let found = known.lock().unwrap().get(&question.character).cloned();
                        if let Some(facts) = found {
                            let _ = question.reply.send(facts);
                        }
                    }
                    DungeonInput::PayKey(payment) => {
                        assert_eq!(payment.key, ItemId(KEY));
                        match bag {
                            Bag::Refuses => {
                                let _ = payment.reply.send(false);
                            }
                            Bag::Pays => {
                                ledger.enter(&payment.entry).await.unwrap();
                                let _ = payment.reply.send(true);
                            }
                            Bag::PaysAndIsLost => ledger.enter(&payment.entry).await.unwrap(),
                        }
                    }
                    told => {
                        let _ = keep.send(InstanceInput::Dungeon(Box::new(told)));
                    }
                }
            }
        });
        Self { facts, heard }
    }

    fn knows(&self, player: &Player, change: impl FnOnce(&mut MemberFacts)) {
        let mut facts = MemberFacts {
            name: "Somebody".to_owned(),
            class: PlayerClass::LunaskarMage,
            clan: None,
            account: player.account.id,
            level: 80,
            nation: Nation::Karus,
            race: Race::try_from(12_u8).unwrap(),
            is_alive: true,
            is_busy: false,
            is_in_duel: false,
            is_registered: false,
            is_in_room: false,
            is_solo_punished: false,
            is_group_punished: false,
            has_premium: true,
            is_game_master: false,
            keys: 1,
        };
        change(&mut facts);
        self.facts.lock().unwrap().insert(player.character, facts);
    }

    /// The next thing the test cares about: a room order or a word of the desk.
    async fn next(&mut self) -> InstanceInput {
        loop {
            let input = tokio::time::timeout(Duration::from_secs(5), self.heard.recv())
                .await
                .expect("something is said")
                .expect("the hall is open");
            // The end of the wait in the pool is only kept by the instance.
            let is_kept = matches!(
                &input,
                InstanceInput::Dungeon(input)
                    if matches!(**input, DungeonInput::Tell { notice: DungeonNotice::Called, .. })
            );
            if matches!(input, InstanceInput::Room(_) | InstanceInput::Dungeon(_)) && !is_kept {
                return input;
            }
        }
    }

    async fn line(&mut self, character: CharacterId) -> DungeonLine {
        match self.next().await {
            InstanceInput::Dungeon(input) => match *input {
                DungeonInput::Tell {
                    character: told,
                    notice: DungeonNotice::Line(line),
                } => {
                    assert_eq!(told, character);
                    line
                }
                other => panic!("expected a line, got {other:?}"),
            },
            other => panic!("expected a line, got {other:?}"),
        }
    }

    async fn order(&mut self, character: CharacterId) -> RoomStep {
        match self.next().await {
            InstanceInput::Room(order) => {
                assert_eq!(order.character, character);
                order.step
            }
            other => panic!("expected a room order, got {other:?}"),
        }
    }
}

struct Scene {
    f: Fixture,
    hall: Hall,
    desk: DungeonDesk,
    /// The rooms of the clans as the desk shows them.
    shown: tokio::sync::watch::Receiver<ClanRooms>,
    spent: Arc<Spent>,
    party: Arc<Party>,
}

async fn scene(configuration: &str, bag: Bag) -> Scene {
    let f = fixture();
    let dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let hall = Hall::new(dorion, f.ledger.clone(), bag);
    let spent = Arc::new(Spent::default());
    let party = Arc::new(Party::default());
    let (clan_rooms, shown) = tokio::sync::watch::channel(ClanRooms::new());
    let desk = spawn_dungeon_desk(DungeonDeps {
        world: f.world.clone(),
        keeper: f.keeper.clone(),
        content: content(configuration),
        entries: spent.clone(),
        groups: party.clone(),
        clock: f.clock.clone(),
        rng: Box::new(StdRng::seed_from_u64(10)),
        rules: DungeonRules {
            linger: Duration::ZERO,
            clan_boss: ROOM_ZONE,
            ..DungeonRules::default()
        },
        clan_rooms,
    });
    Scene {
        f,
        shown,
        hall,
        desk,
        spent,
        party,
    }
}

impl Scene {
    async fn player(&self, login: &str) -> Player {
        let player = self.f.player(login).await;
        self.hall.knows(&player, |_| {});
        player
    }

    fn form_party(&self, members: &[&Player]) {
        *self.party.group.lock().unwrap() = Some(Group {
            id: GROUP,
            leader: members[0].character,
            members: members.iter().map(|member| member.character).collect(),
        });
    }

    async fn register(&self, by: &Player, kind: EDungeonType) {
        self.desk
            .send(DungeonRequest::Enter {
                by: by.character,
                zone: ROOM_ZONE,
                kind,
                difficulty: EDungeonDifficulty::Normal,
            })
            .await
            .unwrap();
    }

    fn today(&self) -> i32 {
        let now = Timestamp::from_millisecond(self.f.clock.unix_millis()).unwrap();
        game_day(now, 540).0
    }

    async fn nobody_paid(&self, players: &[&Player]) {
        for player in players {
            assert_eq!(self.f.ledger.record(player.character), None);
            assert_eq!(self.f.ledger.purse(player.character), 1);
        }
        assert!(self.f.ledger.ends().iter().all(Option::is_some));
    }
}

fn refused(character: CharacterId, why: EntryRefusal) -> DungeonLine {
    DungeonLine::Refused(DungeonRefusal::Member { character, why })
}

#[tokio::test]
async fn a_player_enters_a_solo_cave_for_one_entry_of_the_day() {
    let mut s = scene(ONCE, Bag::Refuses).await;
    let ali = s.player("Ali").await;
    s.register(&ali, EDungeonType::Solo).await;
    assert!(matches!(
        s.hall.order(ali.character).await,
        RoomStep::Enter(issued) if issued.zone == ROOM_ZONE
    ));
    let record = s.f.ledger.record(ali.character).unwrap();
    assert_eq!(record.charge, EntryCharge::Count { day: s.today() });
    assert_eq!(s.f.ledger.purse(ali.character), 0);
}

#[tokio::test]
async fn a_party_of_which_one_has_no_entry_stays_outside() {
    let mut s = scene(ONCE, Bag::Refuses).await;
    let (ali, kaan) = (s.player("Ali").await, s.player("Kaan").await);
    s.form_party(&[&ali, &kaan]);
    let used = |day: i32| UsedEntries {
        account: kaan.account.id,
        day,
        count: 1,
    };
    s.spent.0.lock().unwrap().push(used(s.today()));
    s.register(&ali, EDungeonType::Group).await;
    assert_eq!(
        s.hall.line(ali.character).await,
        refused(kaan.character, EntryRefusal::NoEntries)
    );
    s.nobody_paid(&[&ali, &kaan]).await;
    assert!(s.f.ledger.ends().is_empty(), "no room was opened");
    // The entry of yesterday is history, and both go.
    *s.spent.0.lock().unwrap() = vec![used(s.today() - 1)];
    s.register(&ali, EDungeonType::Group).await;
    for _ in 0..2 {
        assert!(matches!(
            s.hall.next().await,
            InstanceInput::Room(order) if matches!(order.step, RoomStep::Enter(_))
        ));
    }
    for player in [&ali, &kaan] {
        assert!(s.f.ledger.record(player.character).is_some());
    }
}

#[tokio::test]
async fn a_count_that_another_channel_used_meanwhile_closes_the_room_again() {
    // The check saw an entry; the write, which decides, does not find one.
    let mut s = scene(ONCE, Bag::Refuses).await;
    let (ali, kaan) = (s.player("Ali").await, s.player("Kaan").await);
    s.form_party(&[&ali, &kaan]);
    s.f.ledger.fill_purse(kaan.character, 0);
    s.register(&ali, EDungeonType::Group).await;
    assert_eq!(
        s.hall.line(ali.character).await,
        refused(kaan.character, EntryRefusal::NoEntries)
    );
    assert_eq!(s.f.ledger.ends(), [Some(EndReason::Cancelled)]);
    s.nobody_paid(&[&ali]).await;
}

/// A change of a player's facts for one case of a test.
type Change<T> = fn(&mut T);

#[tokio::test]
async fn each_check_of_a_member_is_told() {
    let mut s = scene(ONCE, Bag::Refuses).await;
    let ali = s.player("Ali").await;
    let cases: [(Change<MemberFacts>, EntryRefusal); 6] = [
        (|facts| facts.level = 69, EntryRefusal::Level),
        (|facts| facts.is_alive = false, EntryRefusal::Dead),
        (|facts| facts.is_busy = true, EntryRefusal::Trading),
        (|facts| facts.is_in_duel = true, EntryRefusal::Duel),
        (|facts| facts.is_in_room = true, EntryRefusal::Room),
        (|facts| facts.is_registered = true, EntryRefusal::Registered),
    ];
    for (change, why) in cases {
        s.hall.knows(&ali, change);
        s.register(&ali, EDungeonType::Solo).await;
        assert_eq!(
            s.hall.line(ali.character).await,
            refused(ali.character, why)
        );
    }
    s.nobody_paid(&[&ali]).await;
}

/// The desk asks at every entry; each punishment closes its own kind of dungeon, for a member too.
#[tokio::test]
async fn a_punished_player_enters_no_dungeon_of_that_kind() {
    let mut s = scene(ONCE, Bag::Refuses).await;
    let (ali, kaan) = (s.player("Ali").await, s.player("Kaan").await);
    s.hall.knows(&ali, |facts| facts.is_solo_punished = true);
    s.register(&ali, EDungeonType::Solo).await;
    let punished = |who: &Player| refused(who.character, EntryRefusal::Punished);
    assert_eq!(s.hall.line(ali.character).await, punished(&ali));
    s.form_party(&[&ali, &kaan]);
    s.hall.knows(&kaan, |facts| facts.is_group_punished = true);
    s.register(&ali, EDungeonType::Group).await;
    assert_eq!(s.hall.line(ali.character).await, punished(&kaan));
    s.clan(
        &kaan,
        ClanStep::Open {
            difficulty: 0,
            online: 1,
        },
    )
    .await;
    assert_eq!(s.hall.line(kaan.character).await, punished(&kaan));
    s.nobody_paid(&[&ali, &kaan]).await;
    // Ali's punishment is not that of a group, and Kaan's is over.
    s.hall.knows(&kaan, |_| {});
    s.register(&ali, EDungeonType::Group).await;
    for who in [&ali, &kaan] {
        let step = s.hall.order(who.character).await;
        assert!(matches!(step, RoomStep::Enter(_)));
    }
}

#[tokio::test]
async fn only_the_leader_takes_the_party_in() {
    let mut s = scene(ONCE, Bag::Refuses).await;
    let (ali, kaan) = (s.player("Ali").await, s.player("Kaan").await);
    s.form_party(&[&ali, &kaan]);
    s.register(&kaan, EDungeonType::Group).await;
    assert_eq!(s.hall.line(kaan.character).await, DungeonLine::NotLeader);
    s.register(&ali, EDungeonType::Clan).await;
    assert_eq!(
        s.hall.line(ali.character).await,
        DungeonLine::Refused(DungeonRefusal::Kind)
    );
    s.nobody_paid(&[&ali, &kaan]).await;
}

#[tokio::test]
async fn a_cave_whose_key_is_not_known_is_closed_to_players_and_open_to_a_game_master() {
    let mut s = scene(UNKNOWN_KEY, Bag::Refuses).await;
    let ali = s.player("Ali").await;
    s.register(&ali, EDungeonType::Solo).await;
    assert_eq!(
        s.hall.line(ali.character).await,
        DungeonLine::Refused(DungeonRefusal::KeyUnknown)
    );
    s.nobody_paid(&[&ali]).await;
    s.hall.knows(&ali, |facts| facts.is_game_master = true);
    s.register(&ali, EDungeonType::Solo).await;
    assert!(matches!(
        s.hall.order(ali.character).await,
        RoomStep::Enter(_)
    ));
    let record = s.f.ledger.record(ali.character).unwrap();
    assert_eq!(record.charge, EntryCharge::Free);
}

/// P11-109: a group dungeon (Dragon's Lair: a group of 8, PN 4.0.0) is closed to a player alone, but a game master
/// alone may look at it, as at a cave whose key is unknown: it counts nothing (guessed, GM tooling; the live read of
/// the level's gate and elevator needs a way in).
#[tokio::test]
async fn a_group_dungeon_is_closed_to_one_player_and_open_to_a_game_master_alone() {
    let mut s = scene(PAIR, Bag::Refuses).await;
    let ali = s.player("Ali").await;
    s.register(&ali, EDungeonType::Group).await;
    assert_eq!(
        s.hall.line(ali.character).await,
        DungeonLine::Refused(DungeonRefusal::TooFew(2))
    );
    s.nobody_paid(&[&ali]).await;
    s.hall.knows(&ali, |facts| facts.is_game_master = true);
    s.register(&ali, EDungeonType::Group).await;
    assert!(matches!(
        s.hall.order(ali.character).await,
        RoomStep::Enter(_)
    ));
    let record = s.f.ledger.record(ali.character).unwrap();
    assert_eq!(record.charge, EntryCharge::Free);
}

/// A game master in a group is one of the group: the group's rules hold, and its entry counts.
#[tokio::test]
async fn a_game_master_in_a_group_enters_as_the_group_does() {
    let mut s = scene(PAIR, Bag::Refuses).await;
    let (ali, kaan) = (s.player("Ali").await, s.player("Kaan").await);
    s.hall.knows(&ali, |facts| facts.is_game_master = true);
    s.form_party(&[&ali, &kaan]);
    s.register(&ali, EDungeonType::Group).await;
    let (ali, _) = go_in(&mut s, ali).await;
    let record = s.f.ledger.record(ali.character).unwrap();
    assert_eq!(record.charge, EntryCharge::Count { day: s.today() });
}

#[tokio::test]
async fn a_dungeon_the_server_cannot_run_is_closed() {
    let mut s = scene(ONCE, Bag::Refuses).await;
    let ali = s.player("Ali").await;
    // Kaleb's Dungeon: its door and its crystal are not known (Task 11b).
    s.desk
        .send(DungeonRequest::Enter {
            by: ali.character,
            zone: ZoneId(9000),
            kind: EDungeonType::Solo,
            difficulty: EDungeonDifficulty::Normal,
        })
        .await
        .unwrap();
    assert_eq!(
        s.hall.line(ali.character).await,
        DungeonLine::Refused(DungeonRefusal::Closed)
    );
}

#[tokio::test]
async fn no_key_no_entry() {
    let mut s = scene(WITH_KEY, Bag::Pays).await;
    let ali = s.player("Ali").await;
    s.hall.knows(&ali, |facts| facts.keys = 0);
    s.register(&ali, EDungeonType::Solo).await;
    assert_eq!(
        s.hall.line(ali.character).await,
        refused(ali.character, EntryRefusal::NoKey)
    );
    s.nobody_paid(&[&ali]).await;
    s.hall.knows(&ali, |_| {});
    s.register(&ali, EDungeonType::Solo).await;
    assert!(matches!(
        s.hall.order(ali.character).await,
        RoomStep::Enter(_)
    ));
    let record = s.f.ledger.record(ali.character).unwrap();
    assert_eq!(
        record.charge,
        EntryCharge::Item {
            item: ItemId(KEY),
            count: 1
        }
    );
}

#[tokio::test]
async fn a_key_whose_payment_fails_or_is_lost_stays_or_comes_back() {
    for bag in [Bag::Refuses, Bag::PaysAndIsLost] {
        let mut s = scene(WITH_KEY, bag).await;
        let ali = s.player("Ali").await;
        s.register(&ali, EDungeonType::Solo).await;
        assert_eq!(s.hall.line(ali.character).await, DungeonLine::Failed);
        s.nobody_paid(&[&ali]).await;
        assert_eq!(s.f.ledger.ends(), [Some(EndReason::Cancelled)]);
    }
}

#[tokio::test]
async fn unknown_dungeon_answers_false_zero() {
    let mut s = scene(ONCE, Bag::Refuses).await;
    let ali = s.player("Ali").await;
    s.spent.0.lock().unwrap().push(UsedEntries {
        account: ali.account.id,
        day: s.today() - 1,
        count: 1,
    });
    // Without a premium the count of an earlier day stays.
    for (zone, has_premium, answer) in [
        (ZoneId(4_711), true, (false, 0)),
        (ROOM_ZONE, true, (true, 1)),
        (ROOM_ZONE, false, (true, 0)),
    ] {
        s.desk
            .send(DungeonRequest::Remaining {
                by: ali.character,
                account: ali.account.id,
                has_premium,
                zone,
            })
            .await
            .unwrap();
        let InstanceInput::Dungeon(input) = s.hall.next().await else {
            panic!("expected the answer");
        };
        assert!(
            matches!(
                *input,
                DungeonInput::Tell { notice: DungeonNotice::Remaining(told), .. } if told == answer
            ),
            "{input:?}"
        );
    }
}

/// `player` follows its order into the room and tells the room's number.
async fn go_in(s: &mut Scene, player: Player) -> (Player, OpenedRoom) {
    let RoomStep::Enter(issued) = s.hall.order(player.character).await else {
        panic!("expected the order to enter");
    };
    player.held.leave.report(SaveCommitted::Saved);
    let held =
        s.f.teleport(ROOM_ENDPOINT, &player.key, player.character, &issued)
            .await
            .unwrap()
            .hand_over();
    let views = s.f.world.rooms().await.unwrap();
    let view = views.first().unwrap();
    let room = OpenedRoom {
        run: view.run,
        key: view.key,
        event: EVENT,
        room_type: RoomType::None,
    };
    (Player { held, ..player }, room)
}

#[tokio::test]
async fn kicked_party_member_leaves_the_dungeon() {
    let mut s = scene(PAIR, Bag::Refuses).await;
    let (ali, kaan) = (s.player("Ali").await, s.player("Kaan").await);
    s.form_party(&[&ali, &kaan]);
    s.register(&ali, EDungeonType::Group).await;
    // The orders come in the order of the group: the leader first.
    let (ali, room) = go_in(&mut s, ali).await;
    let (kaan, _) = go_in(&mut s, kaan).await;
    let mut inside = Hall::new(s.f.queue(room), s.f.ledger.clone(), Bag::Refuses);
    s.desk
        .send(DungeonRequest::Group(GroupChange::Left {
            group: GROUP,
            who: kaan.character,
        }))
        .await
        .unwrap();
    assert_eq!(inside.line(kaan.character).await, DungeonLine::GoesHome(10));
    s.f.clock.advance(Duration::from_secs(10));
    // The desk looks at its deadlines once a second.
    assert!(matches!(
        inside.order(kaan.character).await,
        RoomStep::Return { .. }
    ));
    assert_eq!(s.f.ledger.end_of(room.run), Some(None), "the others go on");
    assert!(s.f.ledger.record(ali.character).is_some());
}

const CLAN: i32 = 12;

impl Scene {
    async fn clan(&self, by: &Player, step: ClanStep) {
        let by = by.character;
        let clan = CLAN;
        let request = DungeonRequest::Clan { by, clan, step };
        self.desk.send(request).await.unwrap();
    }
}

#[tokio::test]
async fn a_clan_follows_its_leader_and_who_leaves_the_clan_goes_home() {
    let mut s = scene(PAIR, Bag::Refuses).await;
    let (ali, kaan) = (s.player("Ali").await, s.player("Kaan").await);
    let open = |online| ClanStep::Open {
        difficulty: 4,
        online,
    };
    s.clan(&kaan, ClanStep::Join).await;
    assert_eq!(s.hall.line(kaan.character).await, DungeonLine::NoClanRoom);
    s.clan(&ali, open(1)).await;
    let too_few = DungeonLine::Refused(DungeonRefusal::TooFew(2));
    assert_eq!(s.hall.line(ali.character).await, too_few);
    assert!(s.shown.borrow().is_empty());

    s.clan(&ali, open(2)).await;
    let (ali, room) = go_in(&mut s, ali).await;
    let is_open = |rooms: &ClanRooms| rooms.get(&CLAN) == Some(&ClanRoomState::Open);
    s.shown.wait_for(is_open).await.unwrap();
    // A clan has one room.
    s.clan(&kaan, open(2)).await;
    assert_eq!(s.hall.line(kaan.character).await, DungeonLine::ClanRoomOpen);
    s.clan(&kaan, ClanStep::Join).await;
    let (kaan, same) = go_in(&mut s, kaan).await;
    assert_eq!(room.run, same.run);
    for player in [&ali, &kaan] {
        assert_eq!(s.f.ledger.purse(player.character), 0, "each pays its entry");
    }

    let mut inside = Hall::new(s.f.queue(room), s.f.ledger.clone(), Bag::Refuses);
    s.clan(&kaan, ClanStep::Left).await;
    assert_eq!(inside.line(kaan.character).await, DungeonLine::GoesHome(10));
    s.f.clock.advance(Duration::from_secs(10));
    assert!(matches!(
        inside.order(kaan.character).await,
        RoomStep::Return { .. }
    ));
    assert_eq!(s.f.ledger.end_of(room.run), Some(None), "the others go on");
}

/// The clan ends while its boss room is open, or while it is being opened: everybody goes home, and the room is no
/// room of the clan any more once it is empty.
#[tokio::test]
async fn a_clan_that_is_disbanded_leaves_its_boss() {
    for is_opening in [false, true] {
        let mut s = scene(ONCE, Bag::Refuses).await;
        let ali = s.player("Ali").await;
        let open = ClanStep::Open {
            difficulty: 0,
            online: 1,
        };
        s.clan(&ali, open.clone()).await;
        // Lost news end in a comparison: a clan that is gone has no members.
        let ended = if is_opening {
            ClanStep::Left
        } else {
            ClanStep::Members(Vec::new())
        };
        if is_opening {
            s.clan(&ali, ended.clone()).await;
        }
        let (ali, room) = go_in(&mut s, ali).await;
        let mut inside = Hall::new(s.f.queue(room), s.f.ledger.clone(), Bag::Refuses);
        let is_open = |rooms: &ClanRooms| rooms.get(&CLAN) == Some(&ClanRoomState::Open);
        s.shown.wait_for(is_open).await.unwrap();
        if !is_opening {
            s.clan(&ali, ended).await;
            assert_eq!(inside.line(ali.character).await, DungeonLine::GoesHome(10));
        }
        s.f.clock.advance(Duration::from_secs(10));
        assert!(matches!(
            inside.order(ali.character).await,
            RoomStep::Return { .. }
        ));
    }
}

#[tokio::test]
async fn reset_waits_for_an_offline_member() {
    let mut s = scene(PAIR, Bag::Refuses).await;
    let (ali, kaan) = (s.player("Ali").await, s.player("Kaan").await);
    s.form_party(&[&ali, &kaan]);
    s.register(&ali, EDungeonType::Group).await;
    let (ali, room) = go_in(&mut s, ali).await;
    let (kaan, _) = go_in(&mut s, kaan).await;
    // The leader goes home; the other one loses its connection and may still come back.
    let mut inside = Hall::new(s.f.queue(room), s.f.ledger.clone(), Bag::Refuses);
    s.f.world.leave_room(ali.character).await.unwrap();
    let RoomStep::Return { issued, .. } = inside.order(ali.character).await else {
        panic!("expected the way home");
    };
    ali.held.leave.report(SaveCommitted::Saved);
    let _home =
        s.f.teleport(DORION_ENDPOINT, &ali.key, ali.character, &issued)
            .await
            .unwrap()
            .hand_over();
    kaan.held.leave.report(SaveCommitted::Saved);
    s.f.settle().await;
    let reset = DungeonRequest::Reset { by: ali.character };
    s.desk.send(reset.clone()).await.unwrap();
    assert_eq!(s.hall.line(ali.character).await, DungeonLine::GroupInside);
    // Its place given up, the room can go.
    s.f.world.leave_room(kaan.character).await.unwrap();
    s.f.settle().await;
    s.desk.send(reset).await.unwrap();
    assert_eq!(s.hall.line(ali.character).await, DungeonLine::Reset);
}

/// F 16764 (K411): the players go to town after the linger of the room (30 s official, none here); the room
/// itself stays open for who is late ([`ro_game::world::event::LATE_GRACE`]).
#[tokio::test]
async fn a_finished_dungeon_ends_once_sends_its_players_to_town_and_waits_for_the_late() {
    let mut s = scene(ONCE, Bag::Refuses).await;
    let ali = s.player("Ali").await;
    s.register(&ali, EDungeonType::Solo).await;
    let (ali, room) = go_in(&mut s, ali).await;
    let mut inside = Hall::new(s.f.queue(room), s.f.ledger.clone(), Bag::Refuses);
    for _ in 0..2 {
        s.desk
            .send(DungeonRequest::Finished { room: room.key })
            .await
            .unwrap();
    }
    // Asked for no time at all, the line says so and the player goes to town at once.
    assert_eq!(inside.line(ali.character).await, DungeonLine::Finished(0));
    assert!(matches!(
        inside.order(ali.character).await,
        RoomStep::Return { .. }
    ));
    assert_eq!(
        s.f.ledger.end_of(room.run),
        Some(Some(EndReason::Completed))
    );
    let views = s.f.world.rooms().await.unwrap();
    assert!(
        views[0].settled && !views[0].closing,
        "the room waits for who is late"
    );
    assert_eq!(s.f.ledger.record(ali.character), None);
}

#[tokio::test]
async fn a_group_of_the_pool_enters_together() {
    let mut s = scene(PAIR, Bag::Refuses).await;
    let (ali, kaan) = (s.player("Ali").await, s.player("Kaan").await);
    for player in [&ali, &kaan] {
        s.desk
            .send(DungeonRequest::Pool {
                by: player.character,
                zone: ROOM_ZONE,
                difficulty: EDungeonDifficulty::Normal,
            })
            .await
            .unwrap();
        if player.character == ali.character {
            // The state of the pool, then the line.
            let InstanceInput::Dungeon(input) = s.hall.next().await else {
                panic!("expected the pool");
            };
            assert!(
                matches!(
                    *input,
                    DungeonInput::Tell {
                        notice: DungeonNotice::Pool {
                            current: 1,
                            maximum: 2,
                            difficulty: EDungeonDifficulty::Normal,
                        },
                        ..
                    }
                ),
                "{input:?}"
            );
            assert_eq!(s.hall.line(ali.character).await, DungeonLine::PoolJoined);
        }
    }
    let mut ordered = Vec::new();
    for _ in 0..2 {
        match s.hall.next().await {
            InstanceInput::Room(order) => ordered.push(order.character),
            other => panic!("expected an order, got {other:?}"),
        }
    }
    ordered.sort_unstable();
    let mut both = [ali.character, kaan.character];
    both.sort_unstable();
    assert_eq!(ordered, both);
}

#[test]
fn entry_rules_match_the_table() {
    // The solo caves are open, and Land of Despair and Dragon's Lair on their guessed levels (K316); the reset
    // is at 12:00 in Turkey; entries renew for a premium only.
    let rules = DungeonRules::default();
    assert_eq!(
        rules.open,
        [8_000, 8_500, 15_000, 15_500, 16_500, 17_000, 17_500]
            .map(ZoneId)
            .into()
    );
    assert_eq!(rules.reset_minute_utc, 540);
    assert_eq!(rules.renewal, Renewal::NeedsPremium);
}
