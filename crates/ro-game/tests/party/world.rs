//! World's side of the parties: what it checks itself, and the way of the changes to the instances. The
//! instances are queues the test reads; the repositories are the in-memory ones of `ro-db`.

use super::{DORION, LUNASKAR, channel_of};
use glam::Vec3;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_db::{
    AccountRepo, AccountRow, Appearance, CharacterRepo, MORPH_ARRAY_LEN, MemAccountRepo,
    MemCharacterRepo, NewCharacter, PasswordHash,
};
use ro_game::instance::{InstanceHandle, InstanceId, InstanceInput};
use ro_game::party::{
    PartyCause, PartyCommand, PartyInput, PartyMember, PartyRefusal, PartyUpdate, PartyVitals,
};
use ro_game::world::{
    ChannelOpen, EndpointId, HandedOver, PlayerChanged, SaveCommitted, SessionAccount, WorldConfig,
    WorldDeps, WorldHandle, WorldTransfers, spawn_world,
};
use ro_util::{CharacterId, Clock, ManualClock, ZoneId};
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::{self, Receiver};

const QUEUE: usize = 64;
const KARUS: i32 = 1;
const ELMORAD: i32 = 2;

struct Fixture {
    world: WorldHandle,
    clock: Arc<ManualClock>,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
}

/// A player in the game: the test plays its instance.
struct InGame {
    account: AccountRow,
    zone: ZoneId,
    member: PartyMember,
    handed: HandedOver,
}

fn endpoint(zone: ZoneId) -> EndpointId {
    EndpointId(if zone == DORION { 1 } else { 2 })
}

fn fixture() -> Fixture {
    let clock = Arc::new(ManualClock::new(1_765_000_000_000));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
    let world = spawn_world(
        WorldConfig {
            credential_ttl_ms: 60_000,
            session_ttl_s: 7_200,
            instance_capacity: 20,
            queue_capacity: NonZeroUsize::new(QUEUE).unwrap(),
        },
        WorldDeps {
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(57)),
            characters: characters.clone(),
        },
    )
    .handle;
    Fixture {
        world,
        clock,
        accounts,
        characters,
    }
}

impl Fixture {
    /// Opens channel 1 of `zone` with an inbound queue of `queue` places.
    async fn open(&self, zone: ZoneId, queue: usize) -> Receiver<InstanceInput> {
        let (tx, rx) = mpsc::channel(queue);
        let handle = InstanceHandle {
            id: InstanceId(endpoint(zone).0),
            tx,
        };
        let open = ChannelOpen::new(channel_of(zone), "Zone", endpoint(zone), handle).unwrap();
        self.world.open_channel(open).await.unwrap();
        rx
    }

    /// A new character of `nation` saved in `zone`, logged in there.
    async fn player(&self, name: &str, nation: i32, zone: ZoneId) -> InGame {
        let hash = PasswordHash::new(
            "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU",
        )
        .unwrap();
        let account = self.accounts.create(name, &hash).await.unwrap();
        let character = self
            .characters
            .create(&NewCharacter {
                account: account.id,
                name: name.to_owned(),
                nation,
                race: 12,
                class: 101,
                level: 60,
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
                zone_id: zone.0,
                position: Vec3::ZERO,
                rotation_yaw: 0.0,
                appearance: Appearance {
                    skin_color_index: 1,
                    eye_index: 2,
                    hair_index: 3,
                    hair_color: 4,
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
        let handed = self.enter(&account, character, zone).await;
        InGame {
            member: PartyMember {
                character,
                player_id: PartyMember::wire_id(character).unwrap(),
                name: name.to_owned(),
                class: 101,
                level: 60,
                awake_level: 0,
                channel: None,
                vitals: vitals(100),
            },
            account,
            zone,
            handed,
        }
    }

    async fn enter(
        &self,
        account: &AccountRow,
        character: CharacterId,
        zone: ZoneId,
    ) -> HandedOver {
        let key = self
            .world
            .open_session(SessionAccount::from(account))
            .await
            .unwrap();
        self.world
            .select(account.id, &key, character)
            .await
            .unwrap();
        self.world
            .resolve_tcp_login(endpoint(zone), key.as_str(), character)
            .await
            .unwrap()
            .hand_over()
    }

    async fn run(&self, by: &InGame, command: PartyCommand) -> Result<(), PartyRefusal> {
        self.world
            .party_command(by.member.clone(), command)
            .await
            .unwrap()
    }

    /// `to` joins the party of `by`.
    async fn join(&self, by: &InGame, to: &InGame) {
        let mut updates = self.world.subscribe_party();
        self.run(by, invite(to)).await.unwrap();
        let party = match updates.recv().await.unwrap() {
            PartyUpdate::Invited { invite, .. } => invite.party,
            other => panic!("{other:?}"),
        };
        self.run(to, PartyCommand::Accept(party)).await.unwrap();
    }

    async fn members(&self, of: CharacterId) -> Vec<CharacterId> {
        self.world
            .party_of(of)
            .await
            .unwrap()
            .map(|view| view.members.iter().map(|m| m.character).collect())
            .unwrap_or_default()
    }
}

impl InGame {
    fn id(&self) -> CharacterId {
        self.member.character
    }
}

fn invite(to: &InGame) -> PartyCommand {
    PartyCommand::Invite {
        to: to.id(),
        mixed_nations: false,
    }
}

fn vitals(hp: i32) -> PartyVitals {
    PartyVitals {
        max_hp: 100,
        hp,
        max_mp: 50,
        mp: 50,
        needs_equipment_repair: false,
        needs_weapon_repair: false,
    }
}

/// The party inputs waiting in an instance's queue.
fn inputs(rx: &mut Receiver<InstanceInput>) -> Vec<PartyInput> {
    let mut out = Vec::new();
    while let Ok(input) = rx.try_recv() {
        if let InstanceInput::Party(input) = input {
            out.push(input);
        }
    }
    out
}

/// The changes among `inputs`: cause, member, and the members after it.
fn changes(inputs: &[PartyInput]) -> Vec<(PartyCause, CharacterId, usize)> {
    inputs
        .iter()
        .filter_map(|input| match input {
            PartyInput::Update(PartyUpdate::Changed { view, cause, who }) => {
                Some((*cause, *who, view.members.len()))
            }
            _ => None,
        })
        .collect()
}

/// The instance of the party gets each change once: the invite where the invited player is, then the join.
#[tokio::test]
async fn the_instance_of_the_party_gets_each_change_once() {
    let f = fixture();
    let mut dorion = f.open(DORION, QUEUE).await;
    let ali = f.player("Ali", KARUS, DORION).await;
    let bea = f.player("Bea", KARUS, DORION).await;
    let cem = f.player("Cem", KARUS, DORION).await;
    f.join(&ali, &bea).await;
    let here = inputs(&mut dorion);
    assert!(
        matches!(&here[0], PartyInput::Update(PartyUpdate::Invited { to, .. }) if *to == bea.id()),
        "the invite comes first"
    );
    assert_eq!(changes(&here), [(PartyCause::Joined, bea.id(), 2)]);
    let view = f.world.party_of(ali.id()).await.unwrap().unwrap();
    assert!(
        view.members
            .iter()
            .all(|member| member.channel == Some(channel_of(DORION)))
    );
    f.join(&ali, &cem).await;
    assert_eq!(
        changes(&inputs(&mut dorion)),
        [(PartyCause::Joined, cem.id(), 3)]
    );
}

/// K357 (4), the user's official play: a party plays in one zone and channel, so a player of another zone or
/// channel is not invited.
#[tokio::test]
async fn an_invite_into_another_zone_or_channel_is_refused() {
    let f = fixture();
    let _dorion = f.open(DORION, QUEUE).await;
    let _lunaskar = f.open(LUNASKAR, QUEUE).await;
    let ali = f.player("Ali", KARUS, DORION).await;
    let bea = f.player("Bea", KARUS, LUNASKAR).await;
    let dan = f.player("Dan", KARUS, DORION).await;
    assert_eq!(
        f.run(&ali, invite(&bea)).await,
        Err(PartyRefusal::OtherChannel)
    );
    assert_eq!(
        f.run(&bea, invite(&ali)).await,
        Err(PartyRefusal::OtherChannel)
    );
    // Vacuum guard: a player of the same channel is invited.
    assert_eq!(f.run(&ali, invite(&dan)).await, Ok(()));
}

#[tokio::test]
async fn the_other_nation_joins_only_where_the_zone_allows_it() {
    let f = fixture();
    let _dorion = f.open(DORION, QUEUE).await;
    let ali = f.player("Ali", KARUS, DORION).await;
    let eda = f.player("Eda", ELMORAD, DORION).await;
    assert_eq!(
        f.run(&ali, invite(&eda)).await,
        Err(PartyRefusal::OtherNation)
    );
    let mixed = PartyCommand::Invite {
        to: eda.id(),
        mixed_nations: true,
    };
    assert_eq!(f.run(&ali, mixed).await, Ok(()));
}

#[tokio::test]
async fn an_id_beyond_the_wire_is_refused() {
    let f = fixture();
    let _dorion = f.open(DORION, QUEUE).await;
    let ali = f.player("Ali", KARUS, DORION).await;
    let beyond = CharacterId(i64::from(i32::MAX) + 1);
    let command = |to| PartyCommand::Invite {
        to,
        mixed_nations: false,
    };
    assert_eq!(
        f.run(&ali, command(beyond)).await,
        Err(PartyRefusal::IdBeyondWire)
    );
    assert_eq!(
        PartyMember::wire_id(beyond),
        Err(PartyRefusal::IdBeyondWire)
    );
    assert_eq!(
        PartyMember::wire_id(CharacterId(i64::from(i32::MAX))),
        Ok(i32::MAX)
    );
    assert_eq!(
        f.run(&ali, command(CharacterId(999_999))).await,
        Err(PartyRefusal::TargetNotPlaying)
    );
}

/// The leader's connection breaks and it logs in again within the time; the second time it does not.
/// World's own clock ends the place, without any command.
#[tokio::test(start_paused = true)]
async fn a_leader_that_does_not_come_back_loses_the_lead() {
    let f = fixture();
    let mut dorion = f.open(DORION, QUEUE).await;
    let ali = f.player("Ali", KARUS, DORION).await;
    let bea = f.player("Bea", KARUS, DORION).await;
    let cem = f.player("Cem", KARUS, DORION).await;
    f.join(&ali, &bea).await;
    f.join(&ali, &cem).await;
    let leader = ali.id();
    ali.handed.leave.report(SaveCommitted::Saved);
    // World takes the report before the clock moves on.
    tokio::time::sleep(Duration::from_millis(1)).await;
    f.clock.advance(Duration::from_secs(59));
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(f.members(bea.id()).await.len(), 3, "59 seconds");
    let again = f.enter(&ali.account, leader, ali.zone).await;
    f.clock.advance(Duration::from_secs(120));
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(f.members(bea.id()).await.len(), 3, "it is back");

    inputs(&mut dorion);
    again.leave.report(SaveCommitted::Saved);
    tokio::time::sleep(Duration::from_millis(1)).await;
    f.clock.advance(Duration::from_secs(60));
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(f.members(bea.id()).await, [bea.id(), cem.id()]);
    let view = f.world.party_of(cem.id()).await.unwrap().unwrap();
    assert_eq!(view.leader, bea.id());
    assert_eq!(
        changes(&inputs(&mut dorion)),
        [
            (PartyCause::Moved, leader, 3),
            (PartyCause::Lost, leader, 2)
        ]
    );
}

/// The kick reaches World while the member is between two instances: the new instance learns the state
/// when it asks for the entered player.
#[tokio::test]
async fn a_kick_during_a_zone_change_reaches_the_new_instance() {
    let f = fixture();
    // The members play in one channel (K357 (4)); Bea comes back to it after the kick.
    let mut dorion = f.open(DORION, QUEUE).await;
    let ali = f.player("Ali", KARUS, DORION).await;
    let bea = f.player("Bea", KARUS, DORION).await;
    let cem = f.player("Cem", KARUS, DORION).await;
    f.join(&ali, &bea).await;
    f.join(&ali, &cem).await;
    let kicked = bea.id();
    bea.handed.leave.report(SaveCommitted::Saved);
    // The next request finds the leave taken.
    f.run(&ali, PartyCommand::Kick(kicked)).await.unwrap();
    let _again = f.enter(&bea.account, kicked, DORION).await;
    inputs(&mut dorion);
    f.world
        .party_command(bea.member.clone(), PartyCommand::Resync)
        .await
        .unwrap()
        .unwrap();
    let states = inputs(&mut dorion);
    let [PartyInput::State(states)] = states.as_slice() else {
        panic!("{states:?}");
    };
    assert_eq!(states.len(), 1);
    assert_eq!((states[0].character, &states[0].party), (kicked, &None));
}

/// The queue of an instance is full when the party changes: it gets the state once there is room, and
/// the changes after it as usual.
#[tokio::test(start_paused = true)]
async fn an_instance_with_a_full_queue_recovers_the_party() {
    let f = fixture();
    // One channel holds the party (K357 (4)); its queue takes one input.
    let mut dorion = f.open(DORION, 1).await;
    let ali = f.player("Ali", KARUS, DORION).await;
    let bea = f.player("Bea", KARUS, DORION).await;
    let cem = f.player("Cem", KARUS, DORION).await;
    // The invite fills the queue; the join, a promotion and a second join are lost.
    f.join(&ali, &bea).await;
    f.run(&ali, PartyCommand::Promote(bea.id())).await.unwrap();
    f.join(&bea, &cem).await;
    let before = inputs(&mut dorion);
    assert!(
        matches!(
            before.as_slice(),
            [PartyInput::Update(PartyUpdate::Invited { .. })]
        ),
        "{before:?}"
    );
    tokio::time::sleep(Duration::from_secs(3)).await;
    let after = inputs(&mut dorion);
    let [PartyInput::State(states)] = after.as_slice() else {
        panic!("{after:?}");
    };
    let state = states.iter().find(|s| s.character == bea.id()).unwrap();
    let view = f.world.party_of(bea.id()).await.unwrap();
    assert_eq!(state.party, view);
    assert_eq!(view.unwrap().members.len(), 3);

    f.run(&cem, PartyCommand::Leave).await.unwrap();
    assert_eq!(
        changes(&inputs(&mut dorion)),
        [(PartyCause::Left, cem.id(), 2)]
    );
}

/// The members play in one instance (K357 (4)), which knows their health and mana itself: World keeps them for
/// the party view and sends that instance nothing.
#[tokio::test]
async fn vitals_reach_the_other_members_instances_only() {
    let f = fixture();
    let mut dorion = f.open(DORION, QUEUE).await;
    let ali = f.player("Ali", KARUS, DORION).await;
    let bea = f.player("Bea", KARUS, DORION).await;
    f.join(&ali, &bea).await;
    inputs(&mut dorion);
    let hurt = vitals(12);
    f.run(&ali, PartyCommand::Vitals(hurt)).await.unwrap();
    f.run(&ali, PartyCommand::Vitals(hurt)).await.unwrap();
    assert_eq!(inputs(&mut dorion), []);
    let view = f.world.party_of(bea.id()).await.unwrap().unwrap();
    assert_eq!(view.members[0].vitals, hurt);
}

/// A tick's command: taken without waiting, its refusal comes back to the instance as an input.
#[tokio::test]
async fn a_refused_request_comes_back_to_its_instance() {
    use ro_game::party::PartyPort;
    let f = fixture();
    let mut dorion = f.open(DORION, QUEUE).await;
    let ali = f.player("Ali", KARUS, DORION).await;
    let port = WorldTransfers::new(f.world.clone(), [DORION]);
    assert!(port.send(ali.member.clone(), PartyCommand::Leave));
    // Nobody asked for a refresh, so nobody is told.
    assert!(port.send(ali.member.clone(), PartyCommand::Refresh));
    assert_eq!(f.members(ali.id()).await, []);
    assert_eq!(
        inputs(&mut dorion),
        [PartyInput::Refused {
            by: ali.id(),
            reason: PartyRefusal::NotInParty,
        }]
    );
}

/// World does not run: a full queue refuses the command at once instead of holding up the tick.
#[tokio::test(flavor = "current_thread")]
async fn a_full_world_queue_refuses_without_waiting() {
    use ro_game::party::PartyPort;
    let f = fixture();
    let _dorion = f.open(DORION, QUEUE).await;
    let ali = f.player("Ali", KARUS, DORION).await;
    let port = WorldTransfers::new(f.world.clone(), [DORION]);
    // Without an await World's task does not get the thread.
    let taken = (0..QUEUE + 5)
        .filter(|_| port.send(ali.member.clone(), PartyCommand::Resync))
        .count();
    assert_eq!(taken, QUEUE);
}

#[tokio::test]
async fn a_player_that_changes_its_nation_leaves_the_party() {
    let f = fixture();
    let _dorion = f.open(DORION, QUEUE).await;
    let ali = f.player("Ali", KARUS, DORION).await;
    let bea = f.player("Bea", KARUS, DORION).await;
    let cem = f.player("Cem", KARUS, DORION).await;
    f.join(&ali, &bea).await;
    f.join(&ali, &cem).await;
    f.world
        .player_changed(PlayerChanged {
            character: bea.id(),
            name: "Bea2".to_owned(),
            nation: KARUS,
        })
        .await;
    assert_eq!(f.members(ali.id()).await.len(), 3, "a new name only");
    f.world
        .player_changed(PlayerChanged {
            character: bea.id(),
            name: "Bea2".to_owned(),
            nation: ELMORAD,
        })
        .await;
    assert_eq!(f.members(ali.id()).await, [ali.id(), cem.id()]);
}
