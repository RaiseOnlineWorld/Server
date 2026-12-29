//! Punishments on the ways that do not go through the zone (Phase 6 Task 19): the requests over the clan
//! socket (the clan's own texts, an entry of the party board) and the mutes on their way from World to the
//! chat task. World is real, over the repositories in memory; the instance is the test. The commands and the
//! ban on a booted server are in `wiring.rs`, what the chat task does with a mute in `ro-social`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod common;

use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jiff::Timestamp;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_db::{
    AccountRepo, AccountRow, CharacterRepo, MemAccountRepo, MemCharacterRepo, MemClanRepo,
    MemFriendRepo, MemMarketRepo, PasswordHash,
};
use ro_game::instance::{InstanceHandle, InstanceId, InstanceInput};
use ro_game::moderation::punishment::Forbidden;
use ro_game::social::clan::{ClanRules, Clans};
use ro_game::social::companions::Companions;
use ro_game::social::finder::{self, Board, FinderRules};
use ro_game::social::friend::{self, FriendDeps, FriendRules, FriendSocket, Invitation};
use ro_game::social::{SocialInput, SocialRefusal, SocialRepos, actor};
use ro_game::world::{
    ChannelKey, ChannelNo, ChannelOpen, EndpointId, HandedOver, SessionAccount, WorldConfig,
    WorldDeps, WorldHandle, spawn_world,
};
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_server::clan_yard::ClanLook;
use ro_server::clans::ClanDesk;
use ro_server::companions::{Desk, PUNISHED_TEXT};
use ro_server::moderation::{ChatPresence, MuteTarget};
use ro_server::wiring::{PresenceTarget, forward_presence};
use ro_social::{
    BoardAnswer, BoardAsk, BoardDraft, ClanAct, ClanForm, ClanService, ClanTerms, CompanionDesk,
    Mute, MutedLines, Presence, PresenceUpdate,
};
use ro_util::{CharacterId, Clock, ManualClock, ZoneId};
use tokio::sync::mpsc;

const DORION: ZoneId = ZoneId(7000);
const ENDPOINT: EndpointId = EndpointId(1);
const QUEUE: NonZeroUsize = NonZeroUsize::new(16).unwrap();
/// Nothing the test waits for takes that long (a hang guard).
const HANG: Duration = Duration::from_secs(10);

/// World with one instance, which the test plays.
struct Fixture {
    world: WorldHandle,
    clock: Arc<ManualClock>,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
    instance: mpsc::Receiver<InstanceInput>,
}

impl Fixture {
    async fn new() -> Self {
        let clock = Arc::new(ManualClock::new(1_800_000_000_000));
        let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
        let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
        let world = spawn_world(
            WorldConfig {
                credential_ttl_ms: 60_000,
                session_ttl_s: 7_200,
                instance_capacity: 10,
                queue_capacity: QUEUE,
            },
            WorldDeps {
                clock: clock.clone() as Arc<dyn Clock>,
                rng: Box::new(StdRng::seed_from_u64(19)),
                characters: characters.clone(),
            },
        )
        .handle;
        let (tx, instance) = mpsc::channel(QUEUE.get());
        let handle = InstanceHandle {
            id: InstanceId(1),
            tx,
        };
        let key = ChannelKey::new(DORION, ChannelNo::FIRST);
        world
            .open_channel(ChannelOpen::new(key, "Dorion", ENDPOINT, handle).unwrap())
            .await
            .unwrap();
        Self {
            world,
            clock,
            accounts,
            characters,
            instance,
        }
    }

    /// The character of a new account, not in the game yet.
    async fn player(&self, login: &str) -> (AccountRow, CharacterId) {
        // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
        let hash = PasswordHash::new(
            "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU",
        )
        .unwrap();
        let account = self.accounts.create(login, &hash).await.unwrap();
        let new = common::new_character(account.id, login);
        let character = self.characters.create(&new).await.unwrap().id;
        (account, character)
    }

    async fn enter(&self, (account, character): &(AccountRow, CharacterId)) -> HandedOver {
        let session = SessionAccount::from(account);
        let key = self.world.open_session(session).await.unwrap();
        self.world
            .select(account.id, &key, *character)
            .await
            .unwrap();
        self.world
            .resolve_tcp_login(ENDPOINT, key.as_str(), *character)
            .await
            .unwrap()
            .hand_over()
    }

    fn now(&self) -> Timestamp {
        Timestamp::from_millisecond(self.clock.unix_millis()).unwrap()
    }

    /// `kind` for `character` from now on, for `seconds`.
    fn punish(&self, character: CharacterId, kind: Kind, seconds: Option<u64>) {
        let now = self.now();
        self.characters.punish(PunishmentRow {
            affect_ip: false,
            affect_hardware: false,
            id: 1,
            owner: PunishmentOwner::Character(character),
            kind: i16::from(u8::from(kind)),
            starts_at: now,
            ends_at: seconds.map(|seconds| now + Duration::from_secs(seconds)),
        });
    }

    /// The next word of a service to a player.
    async fn told(&mut self) -> SocialInput {
        let next = async {
            loop {
                if let InstanceInput::Social(delivery) = self.instance.recv().await.unwrap() {
                    return delivery.input;
                }
            }
        };
        tokio::time::timeout(HANG, next)
            .await
            .expect("the player is told")
    }
}

/// Phase 6 Task 19: the name and the description of a clan are free text, so a muted player founds none and
/// describes none; the client's own line says why. Without the mute the clans themselves answer.
#[tokio::test]
async fn a_muted_player_writes_no_text_of_a_clan() {
    let mut f = Fixture::new().await;
    let muted = f.player("muted").await;
    let free = f.player("free").await;
    f.punish(muted.1, Kind::ChatPunishment, None);
    let _playing = (f.enter(&muted).await, f.enter(&free).await);
    let market = Arc::new(MemMarketRepo::new(f.characters.clone()));
    let repo = Arc::new(MemClanRepo::new(f.characters.clone(), market.clone()));
    let content = ro_content::ContentHandle::new(common::content());
    let rules = ClanRules::default();
    let owner = Clans::load(repo.clone(), content.snapshot(), rules)
        .await
        .unwrap();
    let (clans, _task) = actor::spawn(
        owner,
        actor::ActorDeps {
            route: Arc::new(f.world.clone()),
            commits: Arc::new(SocialRepos::new(repo.clone(), market)),
            clock: f.clock.clone(),
            queue: QUEUE,
        },
    );
    let look = ClanLook {
        rules,
        content,
        clock: f.clock.clone(),
    };
    let desk = ClanDesk::new(clans, repo, f.world.clone(), f.characters.clone(), look);
    // A founder needs no level since K401 (2), so the free player's foundation is refused for its name instead
    // (two letters, under the clans' `name_min`): the clans answer either way.
    let create = || {
        ClanAct::Create(ClanForm {
            name: "Wo".to_owned(),
            symbol: 1,
            description: "hello".to_owned(),
            application_type: 0,
            minimum_level: 1,
            minimum_points: 0,
        })
    };
    let describe = || {
        ClanAct::Describe(ClanTerms {
            description: "hello".to_owned(),
            application_type: 0,
            minimum_level: 1,
            minimum_points: 0,
        })
    };
    for (act, by_the_clans) in [
        (create as fn() -> ClanAct, Some(SocialRefusal::BadName)),
        (describe as fn() -> ClanAct, Some(SocialRefusal::NoClan)),
    ] {
        assert!(!desk.act(muted.1.0, act()).await);
        let told = f.told().await;
        assert!(
            matches!(told, SocialInput::Forbidden(Forbidden::Speech)),
            "{told:?}"
        );
        assert!(!desk.act(free.1.0, act()).await);
        let told = f.told().await;
        let SocialInput::Refused(reason) = told else {
            panic!("vacuum guard: the clans answer, got {told:?}");
        };
        assert!(by_the_clans.is_none_or(|expected| expected == reason));
    }
}

#[derive(Debug)]
struct NoSockets;

impl FriendSocket for NoSockets {
    fn invite(&self, _to: CharacterId, _invitation: &Invitation) -> bool {
        false
    }

    fn list_changed(&self, _to: CharacterId) {}
}

/// An entry of the party board needs both: to be allowed a party, and to write its title. The own state may
/// be asked for in any case.
#[tokio::test]
async fn a_punished_player_makes_no_entry_on_the_party_board() {
    let mut f = Fixture::new().await;
    let (friends, _task) = friend::spawn(FriendDeps {
        repo: Arc::new(MemFriendRepo::new(f.characters.clone())),
        socket: Arc::new(NoSockets),
        clock: f.clock.clone(),
        rng: Box::new(StdRng::seed_from_u64(8)),
        rules: FriendRules::default(),
        queue: QUEUE,
    });
    let board = Board::new(FinderRules::default(), HashMap::new());
    let route = Arc::new(f.world.clone());
    let (finder, _task) = finder::spawn(board, route, f.clock.clone(), QUEUE);
    let services = Companions { friends, finder };
    let desk = Desk::new(services, f.world.clone(), f.clock.clone());
    let enter = || {
        BoardAsk::Enter(BoardDraft {
            title: "hello".to_owned(),
            ..BoardDraft::default()
        })
    };
    let refused = BoardAnswer::Refused(PUNISHED_TEXT.to_owned());
    let mut playing = Vec::new();
    for (login, kind, forbidden) in [
        (
            "banned",
            Kind::JoinOrCreatePartyPunishment,
            Some(Forbidden::Party),
        ),
        (
            "muted",
            Kind::ChatWithoutWhisperPunishment,
            Some(Forbidden::Speech),
        ),
        ("quiet", Kind::ChatWhisperPunishment, None),
    ] {
        let player = f.player(login).await;
        f.punish(player.1, kind, Some(60));
        playing.push(f.enter(&player).await);
        let answer = desk.board(player.1.0, enter()).await;
        assert_eq!(
            answer == refused,
            forbidden.is_some(),
            "{login}: {answer:?}"
        );
        if let Some(expected) = forbidden {
            let told = f.told().await;
            assert!(
                matches!(told, SocialInput::Forbidden(what) if what == expected),
                "{login}: {told:?}"
            );
        }
        assert_ne!(desk.board(player.1.0, BoardAsk::State).await, refused);
    }
    // It ends by itself.
    f.clock.advance(Duration::from_secs(60));
    for player in &playing {
        assert_ne!(desk.board(player.row.id.0, enter()).await, refused);
    }
}

/// What the chat task is told, in order.
#[derive(Debug, Clone, PartialEq)]
enum Word {
    Mutes(i64, Vec<Mute>),
    Online(i64),
    Offline(i64),
    Resync,
}

#[derive(Clone, Default)]
struct Chat(Arc<Mutex<Vec<Word>>>);

impl Chat {
    fn put(&self, word: Word) {
        self.0.lock().unwrap().push(word);
    }

    /// The words so far, once there are `count`.
    async fn words(&self, count: usize) -> Vec<Word> {
        let wait = async {
            while self.0.lock().unwrap().len() < count {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(HANG, wait)
            .await
            .expect("the chat hears of it");
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

impl MuteTarget for Chat {
    async fn set(&self, character: i64, mutes: Vec<Mute>) {
        self.put(Word::Mutes(character, mutes));
    }
}

impl PresenceTarget for Chat {
    async fn update(&self, update: PresenceUpdate) {
        self.put(match update.presence {
            Presence::Online { .. } => Word::Online(update.character),
            Presence::Offline => Word::Offline(update.character),
        });
    }

    async fn resync(&self) {
        self.put(Word::Resync);
    }
}

/// The mutes of a player reach the chat before the word that it plays, so its first line is judged with
/// them; again after a GM's change, an empty list included; and for everybody after lost updates.
#[tokio::test]
async fn the_chat_knows_the_mutes_before_the_player() {
    let f = Fixture::new().await;
    let chat = Chat::default();
    let target = ChatPresence::new(
        f.world.clone(),
        chat.clone(),
        chat.clone(),
        f.clock.clone() as Arc<dyn Clock>,
    );
    let follow = forward_presence(
        f.world.subscribe_presence(),
        target.clone(),
        std::future::pending(),
    );
    let _follow = tokio::spawn(follow);
    let player = f.player("muted").await;
    let id = player.1.0;
    f.punish(player.1, Kind::ChatPunishment, None);
    let _playing = f.enter(&player).await;
    let forever = Mute {
        lines: MutedLines::All,
        from: None,
        until: None,
    };
    // It began at this very moment or before; the chat's clock runs on its own.
    let begun = |words: Vec<Word>| -> Vec<Word> {
        let now = std::time::Instant::now();
        let begun = |mute: Mute| Mute {
            from: mute.from.filter(|from| *from > now),
            ..mute
        };
        words
            .into_iter()
            .map(|word| match word {
                Word::Mutes(id, mutes) => Word::Mutes(id, mutes.into_iter().map(begun).collect()),
                word => word,
            })
            .collect()
    };
    assert_eq!(
        begun(chat.words(2).await),
        [Word::Mutes(id, vec![forever]), Word::Online(id)]
    );
    f.characters.pardon();
    f.world.punishments_changed(player.0.id).await.unwrap();
    assert_eq!(
        chat.words(2).await,
        [Word::Mutes(id, Vec::new()), Word::Online(id)]
    );
    target.resync().await;
    assert_eq!(
        chat.words(2).await,
        [Word::Mutes(id, Vec::new()), Word::Resync]
    );
}
