//! The friends (Phase 6 Task 14, `ro_game::social::friend`): invitations, lists, who sees whom play. No
//! database: the memory repository of `ro-db`, which follows the rules of the Postgres one, with its
//! injected faults. The test stands where the instances (cards), World (sightings) and the clan sockets
//! are. The tests run on paused tokio time; the server's own time is a manual clock.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::collections::BTreeSet;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use glam::Vec3;
use rand::SeedableRng;
use ro_db::{
    AccountRepo, Appearance, CharacterRepo, FriendRepo, MORPH_ARRAY_LEN, MemAccountRepo,
    MemCharacterRepo, MemFriendRepo, NewCharacter, PasswordHash, StartGrant, TxnFault,
};
use ro_game::social::friend::{
    Friend, FriendAnswer, FriendCommand, FriendDeps, FriendHandle, FriendRefusal, FriendRules,
    FriendSocket, Invitation, spawn,
};
use ro_game::social::roster::{Card, LINGER, Place, Sighting};
use ro_util::{CharacterId, ManualClock, ZoneId};

const START_MS: i64 = 1_800_000_000_000;
/// The least time between two words to one player.
const INTERVAL: Duration = Duration::from_secs(5);
const LIFETIME: Duration = Duration::from_secs(60);

/// The clan sockets: who has one, and what they were sent.
#[derive(Debug, Default)]
struct Sockets {
    open: Mutex<BTreeSet<CharacterId>>,
    invitations: Mutex<Vec<(CharacterId, Invitation)>>,
    words: Mutex<Vec<CharacterId>>,
}

impl FriendSocket for Sockets {
    fn invite(&self, to: CharacterId, invitation: &Invitation) -> bool {
        let is_open = self.open.lock().unwrap().contains(&to);
        if is_open {
            let sent = (to, invitation.clone());
            self.invitations.lock().unwrap().push(sent);
        }
        is_open
    }

    fn list_changed(&self, to: CharacterId) {
        self.words.lock().unwrap().push(to);
    }
}

struct World {
    clock: Arc<ManualClock>,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
    repo: Arc<MemFriendRepo>,
    sockets: Arc<Sockets>,
    friends: FriendHandle,
}

impl World {
    fn new(rules: FriendRules) -> Self {
        let clock = Arc::new(ManualClock::new(START_MS));
        let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
        let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
        let repo = Arc::new(MemFriendRepo::new(characters.clone()));
        let sockets = Arc::new(Sockets::default());
        let friends = start(&clock, &repo, &sockets, rules);
        Self {
            clock,
            accounts,
            characters,
            repo,
            sockets,
            friends,
        }
    }

    async fn create(&self, name: &str) -> CharacterId {
        let hash = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU";
        let hash = PasswordHash::new(hash).unwrap();
        let account = self.accounts.create(name, &hash).await.unwrap();
        let new = NewCharacter {
            account: account.id,
            name: name.to_owned(),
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
            zone_id: 7000,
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
            start: StartGrant::default(),
            guessed_fields: vec![],
        };
        self.characters.create(&new).await.unwrap().id
    }

    /// The character comes into the game with a clan socket.
    async fn enter(&self, character: CharacterId, name: &str) {
        self.sockets.open.lock().unwrap().insert(character);
        self.friends.sighting(online(character, 7000)).await;
        assert!(self.friends.card(card(character, name)));
        settle().await;
    }

    async fn player(&self, name: &str) -> CharacterId {
        let character = self.create(name).await;
        self.enter(character, name).await;
        character
    }

    async fn invite(&self, by: CharacterId, name: &str) -> Result<FriendAnswer, FriendRefusal> {
        let command = FriendCommand::Invite(name.to_owned());
        self.friends.ask(by, command).await
    }

    async fn accept(&self, by: CharacterId, hash: &str) -> Result<FriendAnswer, FriendRefusal> {
        let command = FriendCommand::Accept(hash.to_owned());
        self.friends.ask(by, command).await
    }

    /// The last invitation, and who got it.
    fn invitation(&self) -> (CharacterId, Invitation) {
        let sent = self.sockets.invitations.lock().unwrap();
        sent.last().expect("an invitation was shown").clone()
    }

    async fn befriend(&self, a: CharacterId, b: CharacterId, b_name: &str) {
        assert_eq!(self.invite(a, b_name).await, Ok(FriendAnswer::Asked));
        let (to, invitation) = self.invitation();
        assert_eq!(to, b);
        let added = self.accept(b, &invitation.hash).await;
        assert!(matches!(added, Ok(FriendAnswer::Added { .. })), "{added:?}");
        settle().await;
    }

    async fn list(&self, of: CharacterId) -> Vec<Friend> {
        match self.friends.ask(of, FriendCommand::List).await {
            Ok(FriendAnswer::List(list)) => list,
            other => panic!("no list: {other:?}"),
        }
    }

    /// Name, level and whether it plays, of each friend.
    async fn seen(&self, of: CharacterId) -> Vec<(String, i32, bool)> {
        let list = self.list(of).await;
        list.into_iter()
            .map(|f| (f.name, f.level, f.is_online))
            .collect()
    }

    /// The stored friends of `of`.
    async fn stored(&self, of: CharacterId) -> Vec<CharacterId> {
        let rows = self.repo.load(of).await.unwrap();
        rows.into_iter().map(|row| row.friend).collect()
    }

    fn words(&self) -> Vec<CharacterId> {
        std::mem::take(&mut *self.sockets.words.lock().unwrap())
    }

    /// Lets the server's time pass, and the task's clock tick after it.
    async fn pass(&self, time: Duration) {
        self.clock.advance(time);
        tokio::time::sleep(Duration::from_millis(1_100)).await;
        settle().await;
    }
}

fn start(
    clock: &Arc<ManualClock>,
    repo: &Arc<MemFriendRepo>,
    sockets: &Arc<Sockets>,
    rules: FriendRules,
) -> FriendHandle {
    let (friends, _task) = spawn(FriendDeps {
        repo: repo.clone(),
        socket: sockets.clone(),
        clock: clock.clone(),
        rng: Box::new(rand::rngs::StdRng::seed_from_u64(14)),
        rules,
        queue: NonZeroUsize::new(16).unwrap(),
    });
    friends
}

/// Paused time: it passes only once every task waits.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(1)).await;
}

fn online(character: CharacterId, zone: i32) -> Sighting {
    let zone = ZoneId(zone);
    Sighting::Online(
        character,
        Place {
            zone,
            wire_zone: zone,
        },
    )
}

fn card(character: CharacterId, name: &str) -> Card {
    Card {
        character,
        name: name.to_owned(),
        nation: 1,
        class: 101,
        level: 60,
        awake_level: 0,
        clan_name: String::new(),
    }
}

fn refused(reason: FriendRefusal) -> Result<FriendAnswer, FriendRefusal> {
    Err(reason)
}

#[tokio::test(start_paused = true)]
async fn an_accepted_invitation_makes_two_friends() {
    let world = World::new(FriendRules::default());
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    assert_eq!(world.invite(ayla, " berk ").await, Ok(FriendAnswer::Asked));
    let (to, invitation) = world.invitation();
    assert_eq!((to, invitation.name.as_str()), (berk, "Ayla"));
    assert_eq!(invitation.hash.len(), 32);
    assert!(
        world.stored(ayla).await.is_empty(),
        "nothing before the answer"
    );
    world.words();

    let added = world.accept(berk, &invitation.hash).await;
    let name = "Ayla".to_owned();
    assert_eq!(added, Ok(FriendAnswer::Added { name }));
    settle().await;
    assert_eq!(world.words(), [ayla], "who accepted has the answer");
    assert_eq!(world.stored(ayla).await, [berk]);
    assert_eq!(world.stored(berk).await, [ayla]);
    assert_eq!(world.seen(ayla).await, [("Berk".to_owned(), 60, true)]);
    assert_eq!(world.seen(berk).await, [("Ayla".to_owned(), 60, true)]);
    assert_eq!(
        world.accept(berk, &invitation.hash).await,
        refused(FriendRefusal::NoInvitation),
        "once"
    );
}

#[tokio::test(start_paused = true)]
async fn accept_without_a_request_adds_nobody() {
    let world = World::new(FriendRules::default());
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    let cem = world.player("Cem").await;
    let no = refused(FriendRefusal::NoInvitation);
    assert_eq!(world.accept(berk, "").await, no);
    world.invite(ayla, "Berk").await.unwrap();
    let (_, invitation) = world.invitation();
    // Neither the one who asked nor a third one can answer it.
    assert_eq!(world.accept(ayla, &invitation.hash).await, no);
    assert_eq!(world.accept(cem, &invitation.hash).await, no);
    world.pass(LIFETIME).await;
    assert_eq!(world.accept(berk, &invitation.hash).await, no, "too late");
    for who in [ayla, berk, cem] {
        assert!(world.stored(who).await.is_empty());
    }
}

/// Offline, unknown, renamed, without a clan socket: one answer, so a name cannot be tried out.
#[tokio::test(start_paused = true)]
async fn a_name_that_cannot_be_asked_has_one_answer() {
    let world = World::new(FriendRules::default());
    let ayla = world.player("Ayla").await;
    world.create("Offline").await;
    let renamed = world.player("Berk").await;
    assert!(world.friends.card(card(renamed, "Selin")));
    let deaf = world.player("Deaf").await;
    world.sockets.open.lock().unwrap().remove(&deaf);
    for name in ["Offline", "Nobody", "Berk", "Deaf", ""] {
        assert_eq!(
            world.invite(ayla, name).await,
            refused(FriendRefusal::NotOnline),
            "{name}"
        );
    }
    assert_eq!(world.invite(ayla, "Selin").await, Ok(FriendAnswer::Asked));
    assert_eq!(
        world.invite(ayla, "AYLA").await,
        refused(FriendRefusal::Yourself)
    );
}

#[tokio::test(start_paused = true)]
async fn both_ask_each_other_and_are_friends_once() {
    let world = World::new(FriendRules::default());
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    let (first, second) = tokio::join!(world.invite(ayla, "Berk"), world.invite(berk, "Ayla"));
    assert_eq!(first, Ok(FriendAnswer::Asked));
    let name = "Ayla".to_owned();
    assert_eq!(second, Ok(FriendAnswer::Added { name }));
    assert_eq!(world.stored(ayla).await, [berk]);
    assert_eq!(world.stored(berk).await, [ayla]);
    // The dialog that is still open leads nowhere.
    let (_, invitation) = world.invitation();
    assert_eq!(
        world.accept(berk, &invitation.hash).await,
        refused(FriendRefusal::NoInvitation)
    );
    assert_eq!(
        world.invite(ayla, "Berk").await,
        refused(FriendRefusal::AlreadyFriends)
    );
}

#[tokio::test(start_paused = true)]
async fn the_other_nation_is_a_setting() {
    for (across_nations, expected) in [
        (true, Ok(FriendAnswer::Asked)),
        (false, refused(FriendRefusal::OtherNation)),
    ] {
        let world = World::new(FriendRules {
            across_nations,
            ..FriendRules::default()
        });
        let ayla = world.player("Ayla").await;
        let berk = world.player("Berk").await;
        assert!(world.friends.card(Card {
            nation: 2,
            ..card(berk, "Berk")
        }));
        assert_eq!(world.invite(ayla, "Berk").await, expected);
    }
}

#[tokio::test(start_paused = true)]
async fn a_full_list_takes_nobody_from_either_side() {
    let world = World::new(FriendRules {
        list_limit: 1,
        ..FriendRules::default()
    });
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    let cem = world.player("Cem").await;
    // Both wait for an answer of Berk, who has one place.
    world.invite(ayla, "Berk").await.unwrap();
    let (_, of_ayla) = world.invitation();
    world.invite(cem, "Berk").await.unwrap();
    let (_, of_cem) = world.invitation();
    assert!(world.accept(berk, &of_ayla.hash).await.is_ok());
    assert_eq!(
        world.accept(berk, &of_cem.hash).await,
        refused(FriendRefusal::ListFull)
    );
    assert_eq!(
        world.invite(cem, "Berk").await,
        refused(FriendRefusal::TheirListFull)
    );
    assert_eq!(
        world.invite(ayla, "Cem").await,
        refused(FriendRefusal::ListFull)
    );
    assert!(world.stored(cem).await.is_empty());
}

/// P9-432: an accept refused for a full list leaves the invitation, so it can be accepted once there is room.
#[tokio::test(start_paused = true)]
async fn a_refused_accept_keeps_the_invitation() {
    let world = World::new(FriendRules {
        list_limit: 1,
        ..FriendRules::default()
    });
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    let cem = world.player("Cem").await;
    world.invite(ayla, "Berk").await.unwrap();
    let (_, of_ayla) = world.invitation();
    world.invite(cem, "Berk").await.unwrap();
    let (_, of_cem) = world.invitation();
    assert!(world.accept(berk, &of_ayla.hash).await.is_ok());
    assert_eq!(
        world.accept(berk, &of_cem.hash).await,
        refused(FriendRefusal::ListFull)
    );
    let removed = world.friends.ask(berk, FriendCommand::Remove(ayla)).await;
    assert_eq!(removed, Ok(FriendAnswer::Removed));
    settle().await;
    assert!(world.accept(berk, &of_cem.hash).await.is_ok());
    settle().await;
    assert_eq!(world.stored(berk).await, [cem]);
}

/// The list of who asked filled up while it was away: only the database knows, and it refuses.
#[tokio::test(start_paused = true)]
async fn a_list_that_filled_meanwhile_is_refused_by_the_database() {
    let world = World::new(FriendRules {
        list_limit: 1,
        ..FriendRules::default()
    });
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    let cem = world.create("Cem").await;
    world.invite(ayla, "Berk").await.unwrap();
    let (_, invitation) = world.invitation();
    let filled = ro_db::FriendChange::Add {
        a: ayla,
        b: cem,
        limit: 1,
        at: jiff::Timestamp::from_millisecond(START_MS).unwrap(),
    };
    world.repo.commit(filled).await.unwrap();
    assert_eq!(
        world.accept(berk, &invitation.hash).await,
        refused(FriendRefusal::Failed)
    );
    assert_eq!(world.stored(ayla).await, [cem]);
    assert!(world.stored(berk).await.is_empty());
    settle().await;
    assert_eq!(world.seen(ayla).await, [("Cem".to_owned(), 1, false)]);
}

#[tokio::test(start_paused = true)]
async fn a_flood_of_invitations_is_stopped() {
    let world = World::new(FriendRules {
        sent_limit: 2,
        waiting_limit: 2,
        ..FriendRules::default()
    });
    let ayla = world.player("Ayla").await;
    let mut others = Vec::new();
    for name in ["Berk", "Cem", "Derya"] {
        others.push(world.player(name).await);
    }
    world.invite(ayla, "Berk").await.unwrap();
    for _ in 0..3 {
        assert_eq!(
            world.invite(ayla, "Berk").await,
            refused(FriendRefusal::StillWaiting)
        );
    }
    world.invite(ayla, "Cem").await.unwrap();
    assert_eq!(
        world.invite(ayla, "Derya").await,
        refused(FriendRefusal::TooManySent)
    );
    // Berk has one dialog; one more is shown, the next is not.
    world.invite(others[1], "Berk").await.unwrap();
    assert_eq!(
        world.invite(others[2], "Berk").await,
        refused(FriendRefusal::TooManyWaiting)
    );
    assert_eq!(world.sockets.invitations.lock().unwrap().len(), 3);
    world.pass(LIFETIME).await;
    assert_eq!(world.invite(ayla, "Derya").await, Ok(FriendAnswer::Asked));
}

#[tokio::test(start_paused = true)]
async fn friend_removal_is_mutual() {
    let world = World::new(FriendRules::default());
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    let cem = world.player("Cem").await;
    world.befriend(ayla, berk, "Berk").await;
    world.pass(INTERVAL).await;
    world.words();
    let remove = |of, who| world.friends.ask(of, FriendCommand::Remove(who));
    assert_eq!(remove(ayla, cem).await, refused(FriendRefusal::NotFriends));
    assert_eq!(remove(ayla, berk).await, Ok(FriendAnswer::Removed));
    settle().await;
    assert_eq!(world.words(), [berk]);
    assert!(world.list(ayla).await.is_empty() && world.list(berk).await.is_empty());
    assert!(world.stored(ayla).await.is_empty() && world.stored(berk).await.is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_friend_is_seen_coming_and_going_but_not_changing_the_zone() {
    let world = World::new(FriendRules::default());
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    let cem = world.player("Cem").await;
    world.befriend(ayla, berk, "Berk").await;
    world.pass(INTERVAL).await;
    world.words();

    world.friends.sighting(Sighting::Offline(berk)).await;
    world.pass(LINGER - Duration::from_secs(1)).await;
    world.friends.sighting(online(berk, 7100)).await;
    world.pass(LINGER).await;
    assert!(world.words().is_empty(), "a change of the zone is no news");
    assert_eq!(world.seen(ayla).await, [("Berk".to_owned(), 60, true)]);

    world.friends.sighting(Sighting::Offline(berk)).await;
    settle().await;
    world.pass(LINGER).await;
    assert_eq!(world.words(), [ayla], "nobody but the friend, not {cem:?}");
    // It keeps the level of its last card, though the row still says 1.
    assert_eq!(world.seen(ayla).await, [("Berk".to_owned(), 60, false)]);

    world.pass(INTERVAL).await;
    world.enter(berk, "Berk").await;
    assert_eq!(world.words(), [ayla]);
    assert_eq!(world.seen(ayla).await, [("Berk".to_owned(), 60, true)]);
}

/// World's word that a friend left was lost: the full list, which follows such a loss, puts it right.
#[tokio::test(start_paused = true)]
async fn the_status_is_right_again_after_a_lost_word() {
    let world = World::new(FriendRules::default());
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    world.befriend(ayla, berk, "Berk").await;
    world.pass(INTERVAL).await;
    world.words();
    let place = Place {
        zone: ZoneId(7000),
        wire_zone: ZoneId(7000),
    };
    world
        .friends
        .sighting(Sighting::All(vec![(ayla, place)]))
        .await;
    settle().await;
    world.pass(LINGER).await;
    assert_eq!(world.words(), [ayla]);
    assert_eq!(world.seen(ayla).await, [("Berk".to_owned(), 60, false)]);
}

#[tokio::test(start_paused = true)]
async fn many_changes_are_one_word_in_five_seconds_and_the_last_one_counts() {
    let world = World::new(FriendRules::default());
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    world.befriend(ayla, berk, "Berk").await;
    world.pass(INTERVAL).await;
    world.words();
    for level in 61..=64 {
        let card = Card {
            level,
            ..card(berk, "Berk")
        };
        assert!(world.friends.card(card));
    }
    settle().await;
    assert_eq!(world.words(), [ayla]);
    world.pass(INTERVAL - Duration::from_millis(1)).await;
    assert!(world.words().is_empty());
    world.pass(Duration::from_millis(1)).await;
    assert_eq!(world.words(), [ayla], "the held back word");
    world.pass(INTERVAL).await;
    assert!(world.words().is_empty(), "nothing more to say");
    assert_eq!(world.seen(ayla).await, [("Berk".to_owned(), 64, true)]);
}

#[tokio::test(start_paused = true)]
async fn renamed_friend_shows_the_new_name() {
    let world = World::new(FriendRules::default());
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    world.befriend(ayla, berk, "Berk").await;
    assert!(world.friends.card(card(berk, "Selin")));
    assert_eq!(world.seen(ayla).await, [("Selin".to_owned(), 60, true)]);
    world.friends.sighting(Sighting::Offline(berk)).await;
    settle().await;
    world.pass(LINGER).await;
    assert_eq!(world.seen(ayla).await, [("Selin".to_owned(), 60, false)]);
}

#[tokio::test(start_paused = true)]
async fn friend_list_survives_a_restart() {
    let mut world = World::new(FriendRules::default());
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    world.befriend(ayla, berk, "Berk").await;
    world.friends.stop().await;
    assert_eq!(
        world.invite(ayla, "Berk").await,
        refused(FriendRefusal::Closing)
    );
    world.friends = start(
        &world.clock,
        &world.repo,
        &world.sockets,
        FriendRules::default(),
    );
    assert_eq!(
        world.friends.ask(ayla, FriendCommand::List).await,
        refused(FriendRefusal::NotPlaying)
    );
    world.enter(ayla, "Ayla").await;
    assert_eq!(world.seen(ayla).await, [("Berk".to_owned(), 1, false)]);
}

/// The answer of the commit was lost: what the rows say is answered, both ways.
#[tokio::test(start_paused = true)]
async fn a_lost_answer_of_the_database_is_read_back() {
    let world = World::new(FriendRules::default());
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    world.invite(ayla, "Berk").await.unwrap();
    let (_, invitation) = world.invitation();
    world.characters.inject_txn_fault(TxnFault::LoseAnswer);
    let added = world.accept(berk, &invitation.hash).await;
    assert!(matches!(added, Ok(FriendAnswer::Added { .. })), "{added:?}");
    assert_eq!(world.stored(ayla).await, [berk]);

    world.characters.inject_txn_fault(TxnFault::Refuse);
    let remove = FriendCommand::Remove(berk);
    let kept = world.friends.ask(ayla, remove.clone()).await;
    assert_eq!(kept, refused(FriendRefusal::Failed));
    assert_eq!(world.stored(ayla).await, [berk]);
    assert_eq!(world.list(ayla).await.len(), 1);
    // Nothing is stuck.
    let removed = world.friends.ask(ayla, remove).await;
    assert_eq!(removed, Ok(FriendAnswer::Removed));
}

/// Who asked went offline before the answer: the friendship is written all the same.
#[tokio::test(start_paused = true)]
async fn an_answer_reaches_a_player_that_left() {
    let world = World::new(FriendRules::default());
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    world.invite(ayla, "Berk").await.unwrap();
    let (_, invitation) = world.invitation();
    world.friends.sighting(Sighting::Offline(ayla)).await;
    settle().await;
    world.pass(LINGER).await;
    let added = world.accept(berk, &invitation.hash).await;
    assert!(matches!(added, Ok(FriendAnswer::Added { .. })), "{added:?}");
    assert_eq!(world.stored(ayla).await, [berk]);
    assert_eq!(world.seen(berk).await, [("Ayla".to_owned(), 1, false)]);
}

/// A command that comes while the asker's list is read again after a change waits for that read: the inviter
/// asks for its list right after the other accepted and sees the new friend, without waiting itself (batch17's
/// `e2e_social` restart red: the list was answered from the rows before the change).
#[tokio::test(start_paused = true)]
async fn the_inviters_list_right_after_the_accept_shows_the_friend() {
    let world = World::new(FriendRules::default());
    let ayla = world.player("Ayla").await;
    let berk = world.player("Berk").await;
    world.invite(ayla, "Berk").await.unwrap();
    let (_, invitation) = world.invitation();
    // Vacuum guard: before the accept the list is empty.
    assert!(world.list(ayla).await.is_empty());
    let added = world.accept(berk, &invitation.hash).await;
    assert!(matches!(added, Ok(FriendAnswer::Added { .. })), "{added:?}");
    // No settle: the list is asked at once.
    let seen: Vec<CharacterId> = world.list(ayla).await.iter().map(|f| f.character).collect();
    assert_eq!(seen, [berk]);
}
