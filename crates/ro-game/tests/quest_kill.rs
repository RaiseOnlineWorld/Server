//! What a kill counts for the quests (Phase 5 Task 10). `quest_kill/rules.rs` asks the rules directly; here the
//! kills happen in an instance: the ledger of a real monster, the parties as World tells them, the records as
//! the simulated engine client gets them. The viewer is a player joined over UDP, the others are players
//! without a connection. None of the records was ever captured with a quest in it, so there is no byte
//! golden.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "quest_kill/basic_only.rs"]
mod basic_only;
mod common;
#[path = "common/remote.rs"]
mod remote;
#[path = "quest_kill/rules.rs"]
mod rules;
#[path = "quest_kill/scripts.rs"]
mod scripts;
#[path = "common/ue_client.rs"]
mod ue_client;
#[allow(
    dead_code,
    reason = "the combat tests' world; these tests use its content only"
)]
#[path = "combat/world.rs"]
mod world;
#[path = "common/zone_join.rs"]
mod zone_join;

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use jiff::Timestamp;
use remote::{Harness, VIEWER, tuning};
use ro_content::quest::{KillTarget, KillTask, QuestTasks};
use ro_content::test_support::{ContentBuilder, kill_quest};
use ro_content::{Nation, NpcStat, NpcTemplate, Quest, Stat, ValueStatus};
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::instance::{ActorIdRange, InstanceInput, LeaveReason};
use ro_game::npc::{NpcConfig, NpcKey};
use ro_game::party::{
    PartyCause, PartyEnd, PartyId, PartyInput, PartyMember, PartyUpdate, PartyView,
};
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::player::AbnormalType;
use ro_game::progression::action_points::ListedBoss;
use ro_game::quest::rules::expires_at;
use ro_game::unit::{PlayerId, UnitRef};
use ro_game::zone::world_actors::ZoneSetup;
use ro_protocol::enums::{EDungeonDifficulty, EQuestTaskUpValueTypes};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::udp;
use ro_util::{CharacterId, Clock, NpcId, QuestId, ZoneId};
use tokio::sync::mpsc;

/// The monster that stands 3 m from the viewer, with this many HP.
pub const WOLF: NpcId = world::MONSTER;
const HP: i32 = 1_500;
/// The same kind at another level: a template of its own that stands nowhere.
pub const STRONGER_WOLF: NpcId = NpcId(52_121);

/// Two wolves.
pub const WOLVES: QuestId = QuestId(1);
/// Two tasks that both name the wolf: three and five.
pub const TWICE: QuestId = QuestId(2);
/// One task that names the wolf by its two levels: two.
pub const ANY_LEVEL: QuestId = QuestId(3);
/// Two Protean players, and four.
pub const PROTEANS: QuestId = QuestId(4);
pub const MORE_PROTEANS: QuestId = QuestId(5);
/// Two wolves within a minute.
pub const HURRY: QuestId = QuestId(6);

pub fn task(targets: &[KillTarget], kills: i32) -> KillTask {
    KillTask {
        targets: targets.to_vec(),
        kills,
        hours: None,
        slot_names: Vec::new(),
    }
}

pub fn quest(id: QuestId, tasks: Vec<KillTask>) -> Quest {
    let mut quest = kill_quest(id.0, &format!("Test/Quest{}", id.0), WOLF, 2);
    quest.tasks = QuestTasks::Kill(tasks);
    quest
}

fn quests() -> Vec<Quest> {
    let wolf = KillTarget::Monster(WOLF);
    let protean = KillTarget::ProteanPlayer;
    let mut hurry = quest(HURRY, vec![task(&[wolf], 2)]);
    hurry.expiration_minutes = Some(1);
    vec![
        quest(WOLVES, vec![task(&[wolf], 2)]),
        quest(TWICE, vec![task(&[wolf], 3), task(&[wolf], 5)]),
        quest(
            ANY_LEVEL,
            vec![task(&[KillTarget::Monster(STRONGER_WOLF), wolf], 2)],
        ),
        quest(PROTEANS, vec![task(&[protean], 2)]),
        quest(MORE_PROTEANS, vec![task(&[protean], 4)]),
        hurry,
    ]
}

fn content() -> ContentBuilder {
    let mut builder = world::content_at(HP, VIEWER + Vec3::X * 300.0).npc(NpcTemplate {
        npc_id: STRONGER_WOLF,
        ..world::template()
    });
    for quest in quests() {
        builder = builder.quest(quest);
    }
    builder
}

struct Hunt {
    h: Harness,
    wolf: NpcKey,
    jobs: mpsc::Receiver<PersistJob>,
    parties: u64,
}

async fn hunt() -> Hunt {
    hunt_in(content()).await
}

async fn hunt_in(content: ContentBuilder) -> Hunt {
    let content = Arc::new(content.build().unwrap());
    let setup = ZoneSetup::from_content(
        &content,
        ZoneId(common::DORION),
        1,
        None,
        ActorIdRange {
            first: 257,
            last: 1_023,
        },
        ActorIdRange {
            first: 1_024,
            last: 4_095,
        },
    )
    .unwrap();
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let mut h = Harness::new_using(setup, &tuning(128, 0), None, move |deps| {
        deps.session.content = content;
        deps.persist = persist;
    })
    .await;
    h.instance.populate_zone_npcs(NpcConfig {
        max_per_instance: NonZeroU32::new(100).unwrap(),
    });
    h.clock.advance(world::FIRST_DELAY);
    h.update();
    let viewer = h.viewer;
    h.instance.player_mut(viewer).unwrap().abnormal_type = AbnormalType::Normal;
    let wolf = h.instance.npcs().iter().next().map(|(key, _)| key).unwrap();
    Hunt {
        h,
        wolf,
        jobs,
        parties: 0,
    }
}

impl Hunt {
    fn viewer(&self) -> PlayerId {
        self.h.viewer
    }

    /// A player `metres` north of the wolf.
    fn player(&mut self, metres: f32) -> PlayerId {
        let wolf = self.h.instance.npc(self.wolf).unwrap().unit.position;
        let (id, _) = self.h.subject(wolf + Vec3::Y * metres * 100.0);
        let player = self.h.instance.player_mut(id).unwrap();
        player.abnormal_type = AbnormalType::Normal;
        id
    }

    fn accept(&mut self, player: PlayerId, quests: &[QuestId]) {
        let now = Timestamp::from_millisecond(self.h.clock.unix_millis()).unwrap();
        for id in quests {
            let quest = self.h.instance.content().quests.quest(*id).unwrap().clone();
            let log = &mut self.h.instance.player_mut(player).unwrap().quests;
            log.accept(&quest, now, expires_at(&quest, now)).unwrap();
        }
    }

    /// The first two counters of the accepted quest.
    fn count(&self, player: PlayerId, quest: QuestId) -> [i32; 2] {
        let log = &self.h.instance.player(player).unwrap().player.quests;
        let [first, second, ..] = log.get(quest).unwrap().tasks;
        [first, second]
    }

    fn member(&self, id: PlayerId) -> PartyMember {
        PartyMember::of(&self.h.instance.player(id).unwrap().player).unwrap()
    }

    /// World says that `members` are the party 77 now.
    fn party(&mut self, members: Vec<PartyMember>) {
        self.parties += 1;
        let who = members.last().unwrap().character;
        let view = PartyView {
            id: PartyId(77),
            leader: members[0].character,
            members,
            version: self.parties,
        };
        let cause = PartyCause::Joined;
        let update = PartyUpdate::Changed { view, cause, who };
        self.h
            .input(InstanceInput::Party(PartyInput::Update(update)));
    }

    fn party_of(&mut self, members: &[PlayerId]) {
        let members = members.iter().map(|id| self.member(*id)).collect();
        self.party(members);
    }

    /// Acknowledged ticks, one second apart.
    fn seconds(&mut self, seconds: u64) {
        for _ in 0..seconds {
            self.h.clock.advance(Duration::from_secs(1));
            self.h.ack();
        }
    }

    /// The wolf stands again (corpse and respawn take 25 seconds), takes `hits` and dies of the last one.
    fn kill(&mut self, hits: &[(PlayerId, i32)]) {
        if !self.h.instance.npc(self.wolf).unwrap().is_alive() {
            self.seconds(26);
        }
        assert!(self.h.instance.npc(self.wolf).unwrap().is_alive());
        let to = UnitRef::Npc(self.wolf);
        let mut effects = hits
            .iter()
            .map(|(from, amount)| hit(UnitRef::Player(*from), to, *amount))
            .collect();
        self.h.instance.apply(&mut effects);
        assert!(!self.h.instance.npc(self.wolf).unwrap().is_alive());
        self.h.ack();
    }

    fn kill_player(&mut self, attacker: PlayerId, victim: PlayerId) {
        let hp = self.h.instance.player(victim).unwrap().player.unit.health;
        let blow = hit(UnitRef::Player(attacker), UnitRef::Player(victim), hp);
        self.h.instance.apply(&mut vec![blow]);
        assert!(self.h.instance.player(victim).unwrap().player.is_dead());
        self.h.ack();
    }

    /// The names of the quest records on the viewer's pawn since `mark`, in order.
    fn told(&self, mark: usize) -> Vec<&'static str> {
        let channel = self.h.pawn_channel();
        self.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MODULAR_PLAYER_CHARACTER_C))
            .filter_map(|item| match item {
                ue_client::Item::Rpc(name, _) if name.contains("Quest") => Some(name),
                _ => None,
            })
            .collect()
    }

    fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }
}

fn hit(from: UnitRef, to: UnitRef, amount: i32) -> Effect {
    Effect::Damage {
        from,
        to,
        amount,
        kind: DamageKind::Basic,
        magic: None,
    }
}

#[tokio::test]
async fn the_top_damager_counts_not_the_last_hitter() {
    let mut s = hunt().await;
    let (viewer, other) = (s.viewer(), s.player(2.0));
    for id in [viewer, other] {
        s.accept(id, &[WOLVES]);
    }
    s.kill(&[(other, 1_000), (viewer, 500)]);
    assert_eq!(s.count(other, WOLVES), [1, 0]);
    assert_eq!(s.count(viewer, WOLVES), [0, 0], "the last hit alone");
}

// covers: rpc:ModularPlayerCharacter_C.SendClinetUpdateQuestTask
#[tokio::test]
async fn the_index_is_the_place_in_the_accepted_list() {
    let mut s = hunt().await;
    let viewer = s.viewer();
    s.accept(viewer, &[PROTEANS, TWICE, ANY_LEVEL]);
    let mark = s.mark();
    s.kill(&[(viewer, HP)]);
    let told: Vec<_> =
        s.h.calls_since::<pawn::SendClinetUpdateQuestTaskParams>(mark, s.h.pawn_channel())
            .into_iter()
            .map(|p| {
                let state = p.updste_quests.unwrap().task_progress;
                (p.index, state.quest_hash, state.task1, state.task2)
            })
            .collect();
    // One record per quest, though two tasks of the first one counted.
    assert_eq!(
        told,
        [(Some(1), TWICE.0, 1, 1), (Some(2), ANY_LEVEL.0, 1, 0)]
    );
}

/// A full counter stays, tells nothing and asks for no save; the other task of the quest goes on.
#[tokio::test]
async fn the_counter_stops_at_the_target() {
    let mut s = hunt().await;
    let viewer = s.viewer();
    s.accept(viewer, &[WOLVES, TWICE]);
    for _ in 0..4 {
        s.kill(&[(viewer, HP)]);
    }
    assert_eq!(s.count(viewer, WOLVES), [2, 0]);
    assert_eq!(s.count(viewer, TWICE), [3, 4]);
    s.kill(&[(viewer, HP)]);
    let mark = s.mark();
    let before = s.h.instance.player(viewer).unwrap().player.quests.clone();
    s.kill(&[(viewer, HP)]);
    assert_eq!(s.count(viewer, TWICE), [3, 5]);
    assert_eq!(s.told(mark), [] as [&str; 0]);
    assert_eq!(s.h.instance.player(viewer).unwrap().player.quests, before);
}

/// K171: a kill changes memory. What a later save carries is the quest with its last counters, once.
#[tokio::test]
async fn a_kill_writes_nothing() {
    let mut s = hunt().await;
    let viewer = s.viewer();
    s.accept(viewer, &[TWICE]);
    while s.jobs.try_recv().is_ok() {}
    s.kill(&[(viewer, HP)]);
    let job = s.jobs.try_recv();
    assert!(job.is_err(), "{job:?}");
    s.kill(&[(viewer, HP)]);
    let save = s.h.instance.player(viewer).unwrap().player.quests.save();
    assert_eq!(save.rows.len(), 1);
    assert_eq!(save.rows[0].tasks, [2, 2, 0, 0, 0]);
}

/// Two members with the same quest, and one with another that counts the same monster.
#[tokio::test]
async fn a_member_in_range_counts() {
    let mut s = hunt().await;
    let (viewer, near, other) = (s.viewer(), s.player(59.0), s.player(10.0));
    s.party_of(&[viewer, near, other]);
    s.accept(viewer, &[WOLVES]);
    s.accept(near, &[WOLVES]);
    s.accept(other, &[TWICE]);
    s.kill(&[(viewer, HP)]);
    for id in [viewer, near] {
        assert_eq!(s.count(id, WOLVES), [1, 0]);
    }
    assert_eq!(s.count(other, TWICE), [1, 1]);
}

/// The member holds the quest, the killer does not.
#[tokio::test]
async fn a_kill_counts_for_a_member_when_the_killer_has_no_quest() {
    let mut s = hunt().await;
    let (viewer, killer) = (s.viewer(), s.player(5.0));
    s.party_of(&[killer, viewer]);
    s.accept(viewer, &[WOLVES]);
    let mark = s.mark();
    s.kill(&[(killer, HP)]);
    assert_eq!(s.count(viewer, WOLVES), [1, 0]);
    assert_eq!(s.told(mark), ["SendClinetUpdateQuestTask"]);
}

#[tokio::test]
async fn a_member_out_of_range_dead_or_elsewhere_does_not() {
    let mut s = hunt().await;
    let viewer = s.viewer();
    let (far, dead, stranger) = (s.player(61.0), s.player(3.0), s.player(3.0));
    // A member in another channel or zone, or in its 60 seconds after a lost connection, is a name in the
    // party and no player here.
    let mut away = s.member(far);
    away.character = CharacterId(away.character.0 + 500);
    let members = [viewer, far, dead].map(|id| s.member(id));
    s.party(members.into_iter().chain([away]).collect());
    for id in [viewer, far, dead, stranger] {
        s.accept(id, &[WOLVES]);
    }
    s.kill_player(stranger, dead);
    s.kill(&[(viewer, HP)]);
    assert_eq!(s.count(viewer, WOLVES), [1, 0]);
    for id in [far, dead, stranger] {
        assert_eq!(s.count(id, WOLVES), [0, 0]);
    }
    let party = s.h.instance.party_of(s.h.character).unwrap();
    assert_eq!(party.members.len(), 4, "vacuum guard: all are members");
}

/// The border is inside. It is measured from the monster: the far member stands 60 m from it and over
/// 80 m from the killer.
#[tokio::test]
async fn sixty_metres_is_inside_and_beyond_is_not() {
    let mut s = hunt().await;
    let killer = s.player(-25.0);
    let (at, beyond) = (s.player(59.99), s.player(60.05));
    s.party_of(&[killer, at, beyond]);
    for id in [at, beyond] {
        s.accept(id, &[WOLVES]);
    }
    s.kill(&[(killer, HP)]);
    assert_eq!(s.count(at, WOLVES), [1, 0]);
    assert_eq!(s.count(beyond, WOLVES), [0, 0]);
}

/// The damage of a party is added up; its member with the most owns the kill.
#[tokio::test]
async fn a_party_beats_a_stronger_single_player() {
    let mut s = hunt().await;
    let (viewer, mate, lone) = (s.viewer(), s.player(5.0), s.player(5.0));
    s.party_of(&[viewer, mate]);
    for id in [viewer, mate, lone] {
        s.accept(id, &[WOLVES]);
    }
    s.kill(&[(lone, 600), (viewer, 400), (mate, 500)]);
    let owner = s.h.instance.npc(s.wolf).unwrap().credited.unwrap().owner;
    assert_eq!(owner, Some(mate));
    assert_eq!(s.count(viewer, WOLVES), [1, 0]);
    assert_eq!(s.count(mate, WOLVES), [1, 0]);
    assert_eq!(s.count(lone, WOLVES), [0, 0]);
}

/// The party of the moment of the death: a member who was put out before it gets nothing, one who joined
/// after the first hit does.
#[tokio::test]
async fn membership_at_the_death_decides() {
    let mut s = hunt().await;
    let (viewer, gone, new) = (s.viewer(), s.player(5.0), s.player(5.0));
    for id in [gone, new] {
        s.accept(id, &[WOLVES]);
    }
    s.party_of(&[viewer, gone]);
    let wolf = UnitRef::Npc(s.wolf);
    let mut first = vec![hit(UnitRef::Player(viewer), wolf, 100)];
    s.h.instance.apply(&mut first);
    s.party_of(&[viewer, new]);
    s.kill(&[(viewer, HP - 100)]);
    assert_eq!(s.count(gone, WOLVES), [0, 0]);
    assert_eq!(s.count(new, WOLVES), [1, 0]);
    // The party ends; the next kill is the viewer's alone.
    let ended = PartyUpdate::Ended {
        id: PartyId(77),
        members: Vec::new(),
        end: PartyEnd::Disbanded,
    };
    s.h.input(InstanceInput::Party(PartyInput::Update(ended)));
    s.kill(&[(viewer, HP)]);
    assert_eq!(s.count(new, WOLVES), [1, 0]);
}

/// The one who did the most damage left before the death: the kill is nobody else's loss.
#[tokio::test]
async fn a_damager_that_left_takes_no_kill_along() {
    let mut s = hunt().await;
    let (viewer, leaver) = (s.viewer(), s.player(5.0));
    s.accept(viewer, &[WOLVES]);
    let wolf = UnitRef::Npc(s.wolf);
    let mut first = vec![hit(UnitRef::Player(leaver), wolf, 1_000)];
    s.h.instance.apply(&mut first);
    let placed = s.h.instance.player(leaver).unwrap();
    let leave = Effect::Leave {
        character: placed.player.character,
        admission: placed.admission,
        reason: LeaveReason::Disconnected,
    };
    s.h.instance.apply(&mut vec![leave]);
    assert!(s.h.instance.player(leaver).is_none());
    s.kill(&[(viewer, 500)]);
    assert_eq!(s.count(viewer, WOLVES), [1, 0]);
}

/// `EveryDamagedUser`: one hit is enough, and the party of each damager counts; nobody counts twice.
#[tokio::test]
async fn every_damager_counts_for_type_one() {
    let everyone = NpcStat {
        quest_task_up_type: Some(Stat {
            value: EQuestTaskUpValueTypes::EveryDamagedUser,
            status: ValueStatus::Guessed,
        }),
        ..world::stat(HP)
    };
    let mut s = hunt_in(content().npc_stat(everyone)).await;
    let (viewer, one, mate, idle) = (s.viewer(), s.player(5.0), s.player(5.0), s.player(5.0));
    s.party_of(&[one, mate]);
    for id in [viewer, one, mate, idle] {
        s.accept(id, &[WOLVES]);
    }
    s.kill(&[(viewer, 1), (mate, 1), (one, HP - 2)]);
    for id in [viewer, one, mate] {
        assert_eq!(s.count(id, WOLVES), [1, 0]);
    }
    assert_eq!(s.count(idle, WOLVES), [0, 0]);
}

/// A second credit of the same body counts nothing.
#[tokio::test]
async fn one_death_credits_once() {
    let mut s = hunt().await;
    let viewer = s.viewer();
    s.accept(viewer, &[WOLVES]);
    s.kill(&[(viewer, HP)]);
    let again = Effect::KillCredit {
        npc: s.wolf,
        template: WOLF,
        owner: Some(viewer),
    };
    s.h.instance.apply(&mut vec![again]);
    assert_eq!(s.count(viewer, WOLVES), [1, 0]);
}

/// The caster of an over-time effect died before its monster: the ledger still names it.
#[tokio::test]
async fn an_over_time_kill_of_a_dead_caster_counts() {
    let mut s = hunt().await;
    let (viewer, caster) = (s.viewer(), s.player(5.0));
    s.accept(caster, &[WOLVES]);
    s.kill_player(viewer, caster);
    let tick = Effect::Damage {
        from: UnitRef::Player(caster),
        to: UnitRef::Npc(s.wolf),
        amount: HP,
        kind: DamageKind::OverTime,
        magic: None,
    };
    s.h.instance.apply(&mut vec![tick]);
    assert!(!s.h.instance.npc(s.wolf).unwrap().is_alive());
    assert_eq!(s.count(caster, WOLVES), [1, 0]);
}

/// The time limit holds between two looks at the clock as well: the quest is still in the list.
#[tokio::test]
async fn a_kill_after_expiry_does_not_count() {
    let mut s = hunt().await;
    let viewer = s.viewer();
    s.accept(viewer, &[HURRY]);
    s.kill(&[(viewer, HP)]);
    assert_eq!(s.count(viewer, HURRY), [1, 0], "vacuum guard");
    // The wolf stands again, then the limit passes without a tick.
    s.seconds(26);
    s.h.clock.advance(Duration::from_secs(60));
    let wolf = UnitRef::Npc(s.wolf);
    let mut blow = vec![hit(UnitRef::Player(viewer), wolf, HP)];
    s.h.instance.apply(&mut blow);
    assert!(!s.h.instance.npc(s.wolf).unwrap().is_alive());
    assert_eq!(s.count(viewer, HURRY), [1, 0]);
}

fn protean(s: &mut Hunt, metres: f32) -> PlayerId {
    let id = s.player(metres);
    let player = s.h.instance.player_mut(id).unwrap();
    player.nation = Nation::Elmorad;
    player.unit.faction = ro_game::unit::Faction(Nation::Elmorad);
    id
}

/// A player's death counts for the attacker and its party, by the nation of the victim, and for one quest
/// of each: the first that is not full.
#[tokio::test]
async fn a_killed_player_counts_for_one_quest_of_the_attacker_and_its_party() {
    let mut s = hunt().await;
    let (viewer, mate) = (s.viewer(), s.player(5.0));
    let victims = [3.0, 4.0, 5.0].map(|metres| protean(&mut s, metres));
    s.party_of(&[viewer, mate]);
    s.accept(viewer, &[WOLVES, PROTEANS, MORE_PROTEANS]);
    s.accept(mate, &[MORE_PROTEANS]);
    for victim in victims {
        s.kill_player(viewer, victim);
    }
    assert_eq!(s.count(viewer, WOLVES), [0, 0]);
    assert_eq!(s.count(viewer, PROTEANS), [2, 0]);
    assert_eq!(s.count(viewer, MORE_PROTEANS), [1, 0], "after the first");
    assert_eq!(s.count(mate, MORE_PROTEANS), [3, 0]);
}

/// The limit of the reward (`SameVictimKillLimit`, 50) is the limit of the quest.
#[tokio::test]
async fn the_fifty_first_kill_of_one_victim_does_not_count() {
    let mut s = hunt().await;
    let viewer = s.viewer();
    let (victim, other) = (protean(&mut s, 3.0), protean(&mut s, 4.0));
    s.accept(viewer, &[MORE_PROTEANS]);
    let kill = |s: &mut Hunt, victim: PlayerId| {
        s.kill_player(viewer, victim);
        let at = s.h.clock.now();
        let mut revive = vec![Effect::Revive { player: victim, at }];
        s.h.instance.apply(&mut revive);
        let player = s.h.instance.player_mut(victim).unwrap();
        player.abnormal_type = AbnormalType::Normal;
    };
    for _ in 0..50 {
        kill(&mut s, victim);
    }
    assert_eq!(s.count(viewer, MORE_PROTEANS), [4, 0], "vacuum guard");
    // A fresh quest, so that the counter has room again.
    let log = &mut s.h.instance.player_mut(viewer).unwrap().quests;
    log.abandon(MORE_PROTEANS).unwrap();
    s.accept(viewer, &[MORE_PROTEANS]);
    kill(&mut s, victim);
    assert_eq!(s.count(viewer, MORE_PROTEANS), [0, 0], "the 51st");
    kill(&mut s, other);
    assert_eq!(s.count(viewer, MORE_PROTEANS), [1, 0], "another victim");
}

/// `the_party_divides_the_points` (Phase 6 Task 18), K324: an ordinary monster gives no action points, whatever
/// its row says; a group dungeon's boss gives its difficulty's, shared by the party: who is dead or more than
/// 50 m away has no part, and what the division leaves is dropped.
#[tokio::test]
async fn a_party_shares_the_action_points_of_a_listed_boss() {
    let mut stat = world::stat(HP);
    stat.action_point = Some(Stat {
        value: 7,
        status: ValueStatus::Guessed,
    });
    let mut s = hunt_in(content().npc_stat(stat)).await;
    let viewer = s.viewer();
    let (near, far, loner) = (s.player(4.0), s.player(60.0), s.player(5.0));
    let points = |s: &Hunt| {
        [viewer, near, far, loner].map(|id| s.h.instance.player(id).unwrap().player.action_points)
    };
    s.kill(&[(viewer, HP)]);
    assert_eq!(points(&s), [0, 0, 0, 0], "an ordinary monster");
    let boss = ListedBoss::GroupDungeon(EDungeonDifficulty::Hard);
    s.h.instance.npc_mut(s.wolf).unwrap().listed_boss = Some(boss);
    s.kill(&[(viewer, HP)]);
    assert_eq!(points(&s), [96, 0, 0, 0], "alone");
    s.party_of(&[viewer, near, far]);
    s.kill(&[(viewer, HP)]);
    assert_eq!(points(&s), [144, 48, 0, 0]);
    let victim = protean(&mut s, 3.0);
    s.kill_player(viewer, victim);
    assert_eq!(points(&s), [148, 52, 0, 0]);
}

/// K324, PN 14.0.0: Thalgor gives 250 action points to every living player within 50 m, party or not.
#[tokio::test]
async fn thalgor_gives_every_player_in_range_its_points() {
    let mut s = hunt().await;
    let viewer = s.viewer();
    let (near, far, loner) = (s.player(4.0), s.player(60.0), s.player(5.0));
    s.party_of(&[viewer, near, far]);
    s.h.instance.npc_mut(s.wolf).unwrap().listed_boss = Some(ListedBoss::Thalgor);
    s.kill(&[(viewer, HP)]);
    let points =
        [viewer, near, far, loner].map(|id| s.h.instance.player(id).unwrap().player.action_points);
    assert_eq!(points, [250, 250, 0, 250]);
}
