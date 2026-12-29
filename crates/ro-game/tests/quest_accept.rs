//! Taking, finishing and giving up quests (Phase 5 Tasks 9a, 9b, 11 and 14): the rules of an accept in
//! their official order, the way through the quest's script, the items of an accept and of a turn-in, the
//! wheel, and what the client is told. The rules are asked directly (`quest_accept/rules.rs`); everything
//! else goes through the instance's tick with the simulated engine client, joined over UDP. The scripts are
//! the test's own (`ro_game::quest::script::QuestScripts`): Lua is `ro-script`'s. None of these records was
//! captured with a quest in it, so there is no byte golden; the records are read back from the client's end
//! (`quest_accept/wire.rs`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "quest_accept/bag.rs"]
mod bag;
mod common;
#[path = "quest_accept/crowd.rs"]
mod crowd;
#[path = "quest_accept/delivery.rs"]
mod delivery;
#[path = "quest_accept/history.rs"]
mod history;
#[path = "quest_accept/lists.rs"]
mod lists;
#[path = "quest_accept/reload.rs"]
mod reload;
#[path = "common/remote.rs"]
mod remote;
#[path = "quest_accept/rules.rs"]
mod rules;
#[path = "quest_accept/scripts.rs"]
mod scripts;
#[path = "quest_accept/slot_teleport.rs"]
mod slot_teleport;
#[path = "quest_accept/times.rs"]
mod times;
#[path = "quest_accept/turn_in.rs"]
mod turn_in;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "quest_accept/wheel.rs"]
mod wheel;
#[path = "quest_accept/wire.rs"]
mod wire;
#[path = "common/zone_join.rs"]
mod zone_join;

use std::num::NonZeroUsize;
use std::sync::Arc;

use glam::Vec3;
use jiff::{SignedDuration, Timestamp};
use remote::{Harness, VIEWER, placed, tuning};
use ro_content::quest::{
    KillTarget, KillTask, QuestRegistration, QuestTasks, RegistrationType, ZoneBase,
};
use ro_content::test_support::{ContentBuilder, kill_quest};
use ro_content::{Content, LevelActor, NpcTemplate, Quest, RawBoxLife};
use ro_db::QuestChange;
use ro_game::item::CountingSerials;
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::player::Player;
use ro_game::quest::log::QuestLog;
use ro_game::quest::rules::QuestSettings;
use ro_game::zone::world_actors::ZoneSetup;
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{FString, udp};
use ro_util::{Clock, NpcId, QuestHash, QuestId, ZoneId};
use tokio::sync::mpsc;
use ue_client::call;

/// The giver of most quests, 5 m from the player, and its neighbour, who offers none of them.
pub const GIVER: NpcId = NpcId(7114);
pub const OTHER: NpcId = NpcId(7111);
const GIVER_NAME: &str = "AgathaQuest";
const OTHER_NAME: &str = "AltheaPotionMerchant3";
pub const WOLF: NpcId = NpcId(70_033);

pub const WOLVES: QuestId = QuestId(1);
pub const BEARS: QuestId = QuestId(2);
/// The same name as [`WOLVES`]: the same hash.
pub const WOLVES_AGAIN: QuestId = QuestId(3);
/// May be taken again at once.
pub const DAILY_BREAD: QuestId = QuestId(4);
/// May be taken again after [`HOURS`].
pub const HOURLY: QuestId = QuestId(5);
/// Comes after [`WOLVES`].
pub const NEXT: QuestId = QuestId(6);
/// Has a time limit of [`MINUTES`].
pub const HURRY: QuestId = QuestId(7);
/// Nobody offers it.
pub const OFF: QuestId = QuestId(8);
pub const DELIVERY: QuestId = QuestId(9);
/// The other nation's copy of [`BEARS`], by its friend hash.
pub const BEARS_OF_THE_OTHERS: QuestId = QuestId(10);
pub const HOURS: u32 = 9;
pub const MINUTES: u32 = 240;

/// `quest` asks for two kinds of wolves, three and five of them.
pub fn hunt(id: QuestId) -> Quest {
    let mut quest = kill_quest(id.0, &format!("Test/Quest{}", id.0), WOLF, 3);
    if let QuestTasks::Kill(tasks) = &mut quest.tasks {
        tasks.push(KillTask {
            targets: vec![KillTarget::Monster(WOLF)],
            kills: 5,
            hours: None,
            slot_names: Vec::new(),
        });
    }
    quest
}

fn quests() -> Vec<Quest> {
    let mut quests: Vec<Quest> = (1..=10).map(|id| hunt(QuestId(id))).collect();
    let mut change = |id: QuestId, change: &dyn Fn(&mut Quest)| {
        change(quests.iter_mut().find(|quest| quest.id == id).unwrap());
    };
    change(WOLVES_AGAIN, &|q| q.hash = QuestHash(WOLVES.0));
    change(DAILY_BREAD, &|q| q.is_repeatable = true);
    change(HOURLY, &|q| q.repeat_hours = Some(HOURS));
    change(NEXT, &|q| {
        q.previous = Some(ro_content::quest::PreviousQuest {
            quest: WOLVES,
            hash: Some(QuestHash(WOLVES.0)),
        });
    });
    change(HURRY, &|q| q.expiration_minutes = Some(MINUTES));
    change(DELIVERY, &|q| q.ends_at_other_npc = true);
    change(BEARS_OF_THE_OTHERS, &|q| {
        q.friend_hash = Some(QuestHash(BEARS.0));
    });
    quests
}

fn template(npc_id: NpcId) -> NpcTemplate {
    NpcTemplate {
        npc_id,
        name: format!("NPC {}", npc_id.0),
        actor_class_path: String::new(),
        skeletal_mesh_path: String::new(),
        animation_instance_path: String::new(),
        capsule_height_cm: 90.0,
        capsule_radius_cm: 40.0,
        pawn_capsule_height_cm: 90.0,
        pawn_capsule_radius_cm: 40.0,
        scale_x: 1.0,
        scale_y: 1.0,
        scale_z: 1.0,
        family_type: 0,
        npc_title: 0,
        is_target_select_disabled: false,
        box_life: RawBoxLife(0.0),
    }
}

/// Every quest starts at [`GIVER`] in Dorion, but [`OFF`].
pub fn registration(quest: QuestId) -> QuestRegistration {
    QuestRegistration {
        id: quest.0,
        quest,
        kind: RegistrationType::Start,
        npc: Some(GIVER),
        zone: ZoneBase(common::DORION),
        is_every_server: true,
        is_enabled: quest != OFF,
    }
}

/// The world of `quests` with the two NPCs.
pub fn world(quests: Vec<Quest>) -> ContentBuilder {
    let mut builder = common::content_builder(common::dorion())
        .with_premiums()
        .npc(template(WOLF));
    for (name, npc, at) in [
        (GIVER_NAME, GIVER, VIEWER + Vec3::X * 500.0),
        (OTHER_NAME, OTHER, VIEWER + Vec3::Y * 500.0),
    ] {
        builder = builder
            .level_actor(
                common::DORION_LEVEL,
                placed(name, udp::NPC_C.name, Some(npc.0), at),
            )
            .npc_init_seed(remote::npc_seed(npc.0));
    }
    for quest in quests {
        builder = builder
            .quest_registration(registration(quest.id))
            .quest(quest);
    }
    builder.level_actor(
        common::DORION_LEVEL,
        LevelActor {
            placement: None,
            ..placed(
                remote::WORLD_SETTINGS,
                udp::WORLD_SETTINGS.name,
                None,
                Vec3::ZERO,
            )
        },
    )
}

pub fn content() -> Content {
    world(quests()).build().unwrap()
}

/// The path of a quest of the tests.
pub fn path(quest: QuestId) -> String {
    format!("/Game/MMO/Quests/Test/Quest{0}.Quest{0}", quest.0)
}

/// The reference of the asset `path` as the client writes it before the server has named it.
pub fn by_path(path: &str) -> ObjectRef {
    let (package, object) = path.rsplit_once('.').unwrap();
    let inside = |outer, name| ObjectRef {
        net_guid: ObjectRef::DEFAULT_GUID,
        export: Some(Box::new(ObjectExport {
            flags: ObjectRef::HAS_PATH,
            path: Some(ObjectPath {
                outer,
                name: FString::new(name),
                network_checksum: None,
            }),
        })),
    };
    inside(inside(ObjectRef::new(0), package), object)
}

/// A transfer port that serves every zone and never answers: a zone transfer stays under way.
#[derive(Debug)]
struct Unanswered;

impl ro_game::world::TransferPort for Unanswered {
    fn serves(&self, _zone: ZoneId) -> bool {
        true
    }

    fn request(&self, _request: ro_game::world::TransferRequest) {}
}

/// A joined player 5 m from both NPCs. The persistence handle has no writer: the test reads the jobs.
pub struct Stay {
    pub h: Harness,
    pub jobs: mpsc::Receiver<PersistJob>,
    /// What was read from the queue and is not answered: dropping a job would say that it was lost.
    held: Vec<PersistJob>,
}

pub async fn stay() -> Stay {
    stay_with(content).await
}

pub async fn stay_with(content: fn() -> Content) -> Stay {
    let setup = ZoneSetup::from_content(
        &content(),
        ZoneId(common::DORION),
        1,
        None,
        remote::NPC_IDS,
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap();
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let h = Harness::new_using(setup, &tuning(128, 0), None, move |deps| {
        deps.session.content = Arc::new(content());
        deps.persist = persist;
        deps.items.serials = Some(Box::new(CountingSerials::starting_at(5_000)));
        deps.session.transfers = Arc::new(Unanswered);
    })
    .await;
    Stay {
        h,
        jobs,
        held: Vec::new(),
    }
}

impl Stay {
    pub fn player_mut(&mut self) -> &mut Player {
        self.h.instance.player_mut(self.h.viewer).unwrap()
    }

    pub fn log(&self) -> &QuestLog {
        &self.h.instance.player(self.h.viewer).unwrap().player.quests
    }

    pub fn now(&self) -> Timestamp {
        Timestamp::from_millisecond(self.h.clock.unix_millis()).unwrap()
    }

    pub fn quest(&self, quest: QuestId) -> Quest {
        self.h
            .instance
            .content()
            .quests
            .quest(quest)
            .unwrap()
            .clone()
    }

    /// The accepted quests, in the order of the list.
    pub fn accepted(&self) -> Vec<QuestId> {
        self.log()
            .accepted()
            .iter()
            .map(|quest| quest.quest)
            .collect()
    }

    /// Finishes `quest`, accepted before, as the turn-in will (Task 11).
    pub fn finish(&mut self, quest: QuestId, repeatable_at: Option<Timestamp>) {
        let now = self.now();
        let txn = ro_game::item::TxnId(9_000);
        let log = &mut self.player_mut().quests;
        log.begin_turn_in(quest, txn).unwrap();
        log.turned_in(txn, now, repeatable_at, ro_db::OwedPoints::default())
            .unwrap();
    }

    pub fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }

    /// The calls `R` the client got on its pawn since `mark`.
    pub fn calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        self.h.calls_since::<R>(mark, self.h.pawn_channel())
    }

    /// The names of the quest records on the pawn since `mark`, in order.
    pub fn told(&self, mark: usize) -> Vec<&'static str> {
        let mut names = self.names(mark);
        names.retain(|name| name.contains("Quest"));
        names
    }

    /// The names of all records on the pawn since `mark`, in order.
    pub fn names(&self, mark: usize) -> Vec<&'static str> {
        let channel = self.h.pawn_channel();
        self.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MODULAR_PLAYER_CHARACTER_C))
            .filter_map(|item| match item {
                ue_client::Item::Rpc(name, _) => Some(name),
                _ => None,
            })
            .collect()
    }

    /// The reference of a level actor by its NetGUID.
    pub fn npc(&self, name: &str) -> ObjectRef {
        // Its NetGUID: a dynamic one where the build spawns the level's NPCs (client 17.0.0 and later).
        let guid = self
            .h
            .instance
            .zone()
            .unwrap()
            .level_actor_guid(name)
            .unwrap_or_else(|| panic!("{name} is not in the cache"));
        ObjectRef::new(guid.0)
    }

    pub fn giver(&self) -> ObjectRef {
        self.npc(GIVER_NAME)
    }

    pub fn other(&self) -> ObjectRef {
        self.npc(OTHER_NAME)
    }

    /// The client calls the pawn RPCs `calls` in one bunch (one tick).
    pub fn send(&mut self, calls: &[ro_bitstream::BitWriter]) {
        let channel = self.h.pawn_channel();
        let bunch = self.h.client.actor_calls(channel, true, calls);
        self.h.send(&[bunch]);
    }

    /// `AcceptQuest` of each of `quests` at the giver, all in one tick.
    pub fn accept(&mut self, quests: &[QuestId]) {
        let npc = self.giver();
        let calls: Vec<_> = quests
            .iter()
            .map(|quest| accept_call(by_path(&path(*quest)), npc.clone()))
            .collect();
        self.send(&calls);
    }

    /// `ServerGiveQuest`.
    pub fn abandon(&mut self, quest: ObjectRef) {
        let params = pawn::ServerGiveQuestParams { quest: Some(quest) };
        self.send(&[call(&params, &udp::MODULAR_PLAYER_CHARACTER_C)]);
    }

    /// The quest jobs queued since the last look; they stay unanswered.
    pub fn quest_jobs(&mut self) -> Vec<QuestChange> {
        let mut changes = Vec::new();
        while let Ok(job) = self.jobs.try_recv() {
            if let PersistJob::Quest(quest) = &job {
                changes.push(quest.record.change.clone());
            }
            self.held.push(job);
        }
        changes
    }

    pub fn advance(&mut self, by: SignedDuration) {
        self.h.clock.advance(by.unsigned_abs());
        self.h.tick();
    }
}

pub fn accept_call(quest: ObjectRef, npc: ObjectRef) -> ro_bitstream::BitWriter {
    let params = pawn::AcceptQuestParams {
        quest: Some(quest),
        quest_npc: Some(npc),
    };
    call(&params, &udp::MODULAR_PLAYER_CHARACTER_C)
}

// covers: rpc:ModularPlayerCharacter_C.AcceptQuest rpc:ModularPlayerCharacter_C.ClinetNewAcceptQuest
#[tokio::test]
async fn accept_appends_with_fresh_counters() {
    let mut s = stay().await;
    s.accept(&[BEARS]);
    let mark = s.mark();
    s.accept(&[HURRY]);
    assert_eq!(s.accepted(), [BEARS, HURRY]);
    let now = s.now();
    let quest = *s.log().get(HURRY).unwrap();
    assert_eq!(quest.tasks, [0; 5]);
    assert_eq!((quest.accepted_at, quest.count()), (now, 0));
    let limit = SignedDuration::from_mins(i64::from(MINUTES));
    assert_eq!(quest.expires_at, Some(now + limit));
    assert_eq!(s.told(mark), ["ClinetNewAcceptQuest"], "that record alone");
    let told = s.calls::<pawn::ClinetNewAcceptQuestParams>(mark);
    let told = told[0].new_quest_durum.clone().unwrap();
    assert_eq!(told.task_progress.quest_hash, HURRY.0);
    assert_eq!(s.log().get(BEARS).unwrap().expires_at, None);
}

/// Two accepts of one quest in one tick, and one of the quest that counts as it: taken once, told once.
#[tokio::test]
async fn two_accepts_in_one_tick_take_one() {
    let mut s = stay().await;
    let mark = s.mark();
    s.accept(&[WOLVES, WOLVES, WOLVES_AGAIN]);
    assert_eq!(s.accepted(), [WOLVES]);
    assert_eq!(s.told(mark), ["ClinetNewAcceptQuest"]);
}

/// The last free place of the list is given once.
#[tokio::test]
async fn apply_checks_again_after_two_accepts_in_one_tick() {
    let mut s = stay().await;
    let places = |maximum_accepted| QuestSettings {
        maximum_accepted,
        ..QuestSettings::default()
    };
    s.h.instance.set_quest_settings(places(2));
    s.accept(&[WOLVES]);
    let mark = s.mark();
    s.accept(&[BEARS, HURRY]);
    assert_eq!(s.accepted(), [WOLVES, BEARS]);
    assert_eq!(s.told(mark), ["ClinetNewAcceptQuest"]);
    s.h.instance.set_quest_settings(places(3));
    s.accept(&[HURRY]);
    assert_eq!(s.accepted(), [WOLVES, BEARS, HURRY], "vacuum guard");
}

#[tokio::test]
async fn an_npc_that_does_not_offer_the_quest_is_refused() {
    let mut s = stay().await;
    let mark = s.mark();
    let (giver, other) = (s.giver(), s.other());
    let quest = || by_path(&path(WOLVES));
    // Another NPC, no NPC, the quest itself as the NPC.
    for npc in [other, ObjectRef::new(0), quest()] {
        s.send(&[accept_call(quest(), npc)]);
        assert_eq!(s.accepted(), []);
    }
    let far = |s: &Stay| {
        let names = s.names(mark);
        names
            .into_iter()
            .filter(|name| *name == "NpcMesafeError")
            .count()
    };
    assert_eq!(far(&s), 0, "the client has no line for these");
    // Too far away: the client's own line (`NpcMesafeError`, as a shop's, P9-344).
    let at = s.player_mut().unit.position;
    s.player_mut().unit.position = at + Vec3::X * 5_000.0;
    s.send(&[accept_call(quest(), giver.clone())]);
    assert_eq!(s.accepted(), []);
    assert_eq!(far(&s), 1);
    s.player_mut().unit.position = at;
    assert_eq!(
        s.told(mark),
        [] as [&str; 0],
        "no quest record for a refusal"
    );
    s.send(&[accept_call(quest(), giver)]);
    assert_eq!(s.accepted(), [WOLVES], "vacuum guard");
}

/// The gate refuses a player on its way to another zone, so no quest is taken behind its final save.
#[tokio::test]
async fn a_player_changing_the_zone_accepts_nothing() {
    let mut s = stay().await;
    start_transfer(&mut s);
    s.accept(&[WOLVES]);
    assert_eq!(s.accepted(), []);
}

/// The player asks the test gate for the zone of the other town; World never answers.
pub fn start_transfer(s: &mut Stay) {
    // The entry LunaskarKingdom of `common::GATE_MENU`.
    const TO_LUNASKAR: u8 = 0;
    let guid = common::GATE_GUID.as_bytes().to_vec();
    s.player_mut().gold = ro_util::Gold(5 * common::GATE_COST);
    s.h.send_tcp(ro_protocol::TcpMessage::GateTeleportRequest(
        ro_protocol::tcp::GateTeleportRequest {
            destination_index: TO_LUNASKAR,
            gate_guid: ro_protocol::text::AnsiString::from_bytes(guid),
        },
    ));
    s.h.tick();
    let placed = s.h.instance.player(s.h.viewer).unwrap();
    assert!(placed.transfer_pending(), "World was asked");
}

/// A repeatable quest comes again at once, with fresh counters and the completions it had.
#[tokio::test]
async fn a_repeatable_quest_can_be_taken_again_at_once() {
    let mut s = stay().await;
    s.accept(&[DAILY_BREAD]);
    s.player_mut()
        .quests
        .raise(DAILY_BREAD, ro_content::quest::TaskIndex(0), 2, 3);
    s.finish(DAILY_BREAD, None);
    assert_eq!(s.accepted(), []);
    s.accept(&[DAILY_BREAD]);
    let again = *s.log().get(DAILY_BREAD).unwrap();
    assert_eq!((again.tasks, again.count()), ([0; 5], 1));
}

// covers: rpc:ModularPlayerCharacter_C.ServerGiveQuest rpc:ModularPlayerCharacter_C.ClinetGiveQuest
#[tokio::test]
async fn abandon_sends_the_old_index() {
    let mut s = stay().await;
    s.accept(&[WOLVES, BEARS, HURRY]);
    assert_eq!(s.quest_jobs(), []);
    let mark = s.mark();
    s.abandon(by_path(&path(BEARS)));
    assert_eq!(s.accepted(), [WOLVES, HURRY]);
    assert_eq!(
        s.told(mark),
        ["ClinetGiveQuest", "UpdateAcceptedCompletedQuests"]
    );
    let index = s.calls::<pawn::ClinetGiveQuestParams>(mark)[0].index;
    assert_eq!(index, Some(1), "the place before it was taken out");
    let known = ro_db::QuestCount {
        quest: BEARS,
        count: 0,
    };
    assert_eq!(s.quest_jobs(), [QuestChange::Abandon(known)]);
    // The first place is 0, which the engine may leave out.
    let mark = s.mark();
    s.abandon(by_path(&path(WOLVES)));
    let index = s.calls::<pawn::ClinetGiveQuestParams>(mark)[0].index;
    assert_eq!(index.unwrap_or(0), 0);
}

#[tokio::test]
async fn abandoning_an_unknown_quest_does_nothing() {
    let mut s = stay().await;
    s.accept(&[WOLVES]);
    let mark = s.mark();
    // Not accepted; not a quest; a network id of something else; nothing.
    for quest in [
        by_path(&path(BEARS)),
        by_path("/Game/MMO/Quests/Test/Nothing.Nothing"),
        s.giver(),
        ObjectRef::new(0),
    ] {
        s.abandon(quest);
        assert_eq!(s.accepted(), [WOLVES]);
    }
    assert_eq!(s.told(mark), [] as [&str; 0]);
    assert_eq!(s.quest_jobs(), []);
}

/// A quest being turned in belongs to its transaction.
#[tokio::test]
async fn a_quest_being_turned_in_cannot_be_given_up() {
    let mut s = stay().await;
    s.accept(&[WOLVES]);
    let txn = ro_game::item::TxnId(9_000);
    s.player_mut().quests.begin_turn_in(WOLVES, txn).unwrap();
    s.abandon(by_path(&path(WOLVES)));
    assert_eq!(s.accepted(), [WOLVES]);
    assert_eq!(s.quest_jobs(), []);
}

/// K228 (1): giving a quest up that was finished before leaves it finished.
#[tokio::test]
async fn an_abandoned_repeat_goes_back_to_finished() {
    let mut s = stay().await;
    s.accept(&[DAILY_BREAD]);
    s.finish(DAILY_BREAD, None);
    s.accept(&[DAILY_BREAD]);
    s.abandon(by_path(&path(DAILY_BREAD)));
    let quest = s.quest(DAILY_BREAD);
    assert!(s.log().has_finished(&quest));
    let known = ro_db::QuestCount {
        quest: DAILY_BREAD,
        count: 1,
    };
    assert_eq!(s.quest_jobs(), [QuestChange::Abandon(known)]);
}
