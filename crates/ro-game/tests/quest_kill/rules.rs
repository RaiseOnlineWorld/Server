//! The rules of [`ro_game::quest::progress`], asked directly: which of the accepted quests of the credited
//! players a kill raises, and what stops it.

use ro_content::quest::{QuestCatalog, RawHourWindow, TaskIndex};
use ro_content::{Content, QuestArea, Rotation};
use ro_game::item::TxnId;
use ro_game::quest::log::QuestLog;
use ro_game::quest::progress::{
    CreditPlace, CreditReason, Progress, QuestCredit, QuestLogs, Victim, add_credit, credit,
};
use ro_protocol::enums::{EQuestAreaType, EQuestSystemType};
use slotmap::SlotMap;

use super::*;

const ZONE: ZoneId = ZoneId(6_000);
const HERE: Vec3 = Vec3::new(500.0, 0.0, 0.0);

fn now() -> Timestamp {
    "2026-12-22T03:30:00+03:00".parse().unwrap()
}

/// The log of each player, by the order of their numbers.
struct Logs {
    ids: Vec<PlayerId>,
    logs: Vec<QuestLog>,
}

impl QuestLogs for Logs {
    fn log(&self, player: PlayerId) -> Option<&QuestLog> {
        let at = self.ids.iter().position(|id| *id == player)?;
        self.logs.get(at)
    }
}

/// One wolf quest with number 1, changed by `change`.
fn one(change: impl Fn(&mut Quest)) -> Content {
    let mut quest = quest(WOLVES, vec![task(&[KillTarget::Monster(WOLF)], 3)]);
    change(&mut quest);
    with(vec![quest])
}

fn with(quests: Vec<Quest>) -> Content {
    let mut builder = common::content_builder(common::dorion());
    for npc in [WOLF, STRONGER_WOLF, NpcId(20_112), NpcId(30_009)] {
        builder = builder.npc(NpcTemplate {
            npc_id: npc,
            ..world::template()
        });
    }
    for quest in quests {
        builder = builder.quest(quest);
    }
    builder.build().unwrap()
}

/// `count` players who accepted every quest of the content.
fn players(content: &Content, count: usize) -> Logs {
    let mut keys: SlotMap<PlayerId, ()> = SlotMap::with_key();
    let log = || {
        let mut log = QuestLog::default();
        for quest in content.quests.iter() {
            log.accept(quest, now(), expires_at(quest, now())).unwrap();
        }
        log
    };
    Logs {
        ids: (0..count).map(|_| keys.insert(())).collect(),
        logs: (0..count).map(|_| log()).collect(),
    }
}

fn by(player: PlayerId, by: CreditReason) -> QuestCredit {
    QuestCredit {
        player,
        by,
        position: HERE,
        in_party: false,
    }
}

fn place(areas: &[QuestArea]) -> CreditPlace<'_> {
    CreditPlace {
        zone: ZONE,
        areas,
        now: now(),
        hour: 3,
    }
}

fn wolf(place: &CreditPlace<'_>, who: &[QuestCredit], catalog: &QuestCatalog, l: &Logs) -> usize {
    credit(Victim::Monster(WOLF), place, who, catalog, l).len()
}

/// Whether the wolf quest changed by `change` counts a kill at `place` credited by `reason`.
fn counts(change: impl Fn(&mut Quest), place: &CreditPlace<'_>, who: (CreditReason, bool)) -> bool {
    let content = one(change);
    let logs = players(&content, 1);
    let credited = QuestCredit {
        in_party: who.1,
        ..by(logs.ids[0], who.0)
    };
    wolf(place, &[credited], &content.quests, &logs) == 1
}

const ALONE: (CreditReason, bool) = (CreditReason::TopDamager, false);
const IN_PARTY: (CreditReason, bool) = (CreditReason::TopDamager, true);
const MATE: (CreditReason, bool) = (CreditReason::PartyMember, true);

#[test]
fn any_of_the_alternative_targets_counts() {
    let levels = [WOLF, STRONGER_WOLF].map(KillTarget::Monster);
    let content = with(vec![quest(ANY_LEVEL, vec![task(&levels, 2)])]);
    let logs = players(&content, 1);
    let who = [by(logs.ids[0], CreditReason::TopDamager)];
    for npc in [WOLF, STRONGER_WOLF] {
        let expected = Progress {
            player: logs.ids[0],
            quest: ANY_LEVEL,
            task: TaskIndex(0),
            new_value: 1,
        };
        let victim = Victim::Monster(npc);
        let got = credit(victim, &place(&[]), &who, &content.quests, &logs);
        assert_eq!(got, [expected]);
    }
    let other = Victim::Monster(NpcId(20_112));
    assert_eq!(credit(other, &place(&[]), &who, &content.quests, &logs), []);
}

/// Frost Fist: the quest names 20112, the level places 30009.
#[test]
fn the_placed_template_of_a_monster_counts() {
    let named = KillTarget::Monster(NpcId(20_112));
    let content = with(vec![quest(WOLVES, vec![task(&[named], 2)])]);
    let logs = players(&content, 1);
    let who = [by(logs.ids[0], CreditReason::TopDamager)];
    for npc in [30_009, 20_112] {
        let victim = Victim::Monster(NpcId(npc));
        let got = credit(victim, &place(&[]), &who, &content.quests, &logs);
        assert_eq!(got.len(), 1, "{npc}: once, not once per name");
    }
}

#[test]
fn a_target_of_two_tasks_and_two_quests_counts_for_each() {
    let target = [KillTarget::Monster(WOLF)];
    let content = with(vec![
        quest(TWICE, vec![task(&target, 1), task(&target, 5)]),
        quest(WOLVES, vec![task(&target, 2)]),
    ]);
    let mut logs = players(&content, 1);
    let who = [by(logs.ids[0], CreditReason::TopDamager)];
    let raised = |logs: &Logs| -> Vec<(QuestId, u8, i32)> {
        let victim = Victim::Monster(WOLF);
        credit(victim, &place(&[]), &who, &content.quests, logs)
            .iter()
            .map(|p| (p.quest, p.task.0, p.new_value))
            .collect()
    };
    assert_eq!(
        raised(&logs),
        [(WOLVES, 0, 1), (TWICE, 0, 1), (TWICE, 1, 1)]
    );
    // The first task of the second quest is full now.
    logs.logs[0].raise(TWICE, TaskIndex(0), 1, 1);
    assert_eq!(raised(&logs), [(WOLVES, 0, 1), (TWICE, 1, 1)]);
}

/// The killer is a member of a damager's party and the other way round: once, and as the one who earned it.
#[test]
fn killer_and_member_at_once_count_once() {
    let mut keys: SlotMap<PlayerId, ()> = SlotMap::with_key();
    let (a, b) = (keys.insert(()), keys.insert(()));
    let mut credits = Vec::new();
    for (player, reason) in [
        (a, CreditReason::Damager),
        (b, CreditReason::PartyMember),
        (b, CreditReason::Damager),
        (a, CreditReason::PartyMember),
    ] {
        add_credit(&mut credits, by(player, reason));
    }
    let listed: Vec<_> = credits.iter().map(|c| (c.player, c.by)).collect();
    assert_eq!(
        listed,
        [(a, CreditReason::Damager), (b, CreditReason::Damager)]
    );
}

fn wheel(quest: &mut Quest) {
    quest.system = EQuestSystemType::DynamicWheelQuest;
}

#[test]
fn a_solo_quest_ignores_the_party() {
    let solo = |quest: &mut Quest| {
        wheel(quest);
        quest.is_only_solo = true;
    };
    for (who, expected) in [(ALONE, true), (IN_PARTY, true), (MATE, false)] {
        assert_eq!(counts(solo, &place(&[]), who), expected, "{who:?}");
    }
}

#[test]
fn a_party_quest_ignores_a_lone_player() {
    let party = |quest: &mut Quest| {
        wheel(quest);
        quest.is_party = true;
    };
    for (who, expected) in [(ALONE, false), (IN_PARTY, true), (MATE, true)] {
        assert_eq!(counts(party, &place(&[]), who), expected, "{who:?}");
    }
}

/// The class default of `IsParty` is true, so two ordinary quests carry it.
#[test]
fn an_npc_quest_ignores_the_party_flag() {
    let flags = |quest: &mut Quest| {
        quest.is_party = true;
        quest.is_only_solo = true;
    };
    for who in [ALONE, IN_PARTY, MATE] {
        assert!(counts(flags, &place(&[]), who), "{who:?}");
    }
}

#[test]
fn a_kill_outside_the_required_zone_does_not_count() {
    for (zones, expected) in [
        (vec![], true),
        (vec![ZONE], true),
        (vec![ZoneId(5_000), ZONE], true),
        (vec![ZoneId(5_000)], false),
    ] {
        let bound = |quest: &mut Quest| quest.conditions.zones.clone_from(&zones);
        assert_eq!(counts(bound, &place(&[]), ALONE), expected, "{zones:?}");
    }
}

/// An area of 1,000 cm around the origin.
fn area(kind: EQuestAreaType) -> QuestArea {
    let point = |x: f32| ro_content::fishing::SplinePoint {
        position: Vec3::X * x,
        arrive: Vec3::X * 2_000.0,
        leave: Vec3::X * 2_000.0,
    };
    let level = Rotation {
        pitch_deg: 0.0,
        yaw_deg: 0.0,
        roll_deg: 0.0,
    };
    let place = (Vec3::ZERO, level, Vec3::ONE);
    let path = [point(-1_000.0), point(1_000.0)];
    QuestArea::new("Area".to_owned(), kind, place, &path, &[])
}

/// The player stands at 500 cm. It is its own place that counts, not the victim's.
#[test]
fn a_kill_outside_the_region_does_not_count() {
    let bound = |quest: &mut Quest| quest.conditions.area = EQuestAreaType::EnemyPlayerKillArea;
    let right = area(EQuestAreaType::EnemyPlayerKillArea);
    let wrong = area(EQuestAreaType::BossKillArea);
    assert!(!counts(bound, &place(&[]), ALONE), "a level without one");
    assert!(!counts(bound, &place(std::slice::from_ref(&wrong)), ALONE));
    assert!(counts(bound, &place(&[wrong, right.clone()]), ALONE));
    let content = one(bound);
    let logs = players(&content, 1);
    let outside = QuestCredit {
        position: Vec3::X * 1_010.0,
        ..by(logs.ids[0], CreditReason::TopDamager)
    };
    let areas = [right];
    assert_eq!(wolf(&place(&areas), &[outside], &content.quests, &logs), 0);
}

#[test]
fn the_hour_window_includes_both_ends() {
    let night = |quest: &mut Quest| {
        let QuestTasks::Kill(tasks) = &mut quest.tasks else {
            panic!("a kill quest");
        };
        tasks[0].hours = Some(RawHourWindow {
            minimum: 1,
            maximum: 6,
        });
    };
    let counted: Vec<u8> = (0..24)
        .filter(|hour| {
            let place = CreditPlace {
                hour: *hour,
                ..place(&[])
            };
            counts(night, &place, ALONE)
        })
        .collect();
    assert_eq!(counted, [1, 2, 3, 4, 5, 6]);
}

/// At its very end a quest can still be turned in, so a kill still counts.
#[test]
fn a_quest_that_ran_out_or_is_being_turned_in_counts_nothing() {
    let content = one(|quest| quest.expiration_minutes = Some(10));
    let mut logs = players(&content, 1);
    let who = [by(logs.ids[0], CreditReason::TopDamager)];
    let later = |ms: i64| CreditPlace {
        now: now() + jiff::SignedDuration::from_millis(ms),
        ..place(&[])
    };
    for (ms, expected) in [(0, 1), (600_000, 1), (600_001, 0)] {
        let got = wolf(&later(ms), &who, &content.quests, &logs);
        assert_eq!(got, expected, "{ms}");
    }
    logs.logs[0].begin_turn_in(WOLVES, TxnId(7)).unwrap();
    assert_eq!(wolf(&place(&[]), &who, &content.quests, &logs), 0);
}

/// Player kills raise one quest at a time: the first in the list that is not full.
#[test]
fn a_player_kill_counts_for_one_quest_only() {
    let target = [KillTarget::ProteanPlayer];
    let content = with(vec![
        quest(PROTEANS, vec![task(&target, 1), task(&target, 1)]),
        quest(MORE_PROTEANS, vec![task(&target, 4)]),
    ]);
    let mut logs = players(&content, 1);
    let who = [by(logs.ids[0], CreditReason::Attacker)];
    let raised = |logs: &Logs, nation: Nation| -> Vec<(QuestId, u8)> {
        let victim = Victim::Player(nation);
        credit(victim, &place(&[]), &who, &content.quests, logs)
            .iter()
            .map(|p| (p.quest, p.task.0))
            .collect()
    };
    let protean = Nation::Elmorad;
    assert_eq!(raised(&logs, protean), [(PROTEANS, 0), (PROTEANS, 1)]);
    assert_eq!(raised(&logs, Nation::Karus), []);
    assert_eq!(raised(&logs, Nation::None), []);
    for task in [0, 1] {
        logs.logs[0].raise(PROTEANS, TaskIndex(task), 1, 1);
    }
    assert_eq!(raised(&logs, protean), [(MORE_PROTEANS, 0)]);
}

#[test]
fn a_player_without_a_log_is_left_out() {
    let content = one(|_| {});
    let mut logs = players(&content, 2);
    let who = [logs.ids[0], logs.ids[1]].map(|id| by(id, CreditReason::Damager));
    assert_eq!(wolf(&place(&[]), &who, &content.quests, &logs), 2);
    logs.ids.remove(0);
    logs.logs.remove(0);
    assert_eq!(wolf(&place(&[]), &who, &content.quests, &logs), 1);
}

/// Patch notes 10.0.0 (official): "in Death Valley one hit before the monster dies is enough for quest
/// credit" (P9-353). Death Valley's monsters credit every damager as `EveryDamagedUser` does, whatever their
/// row says; elsewhere the row decides.
#[test]
fn in_death_valley_one_hit_is_enough() {
    use ro_game::quest::progress::{DEATH_VALLEY, credits_every_damager};

    let (default, everyone) = (
        EQuestTaskUpValueTypes::DefaultTaskUp,
        EQuestTaskUpValueTypes::EveryDamagedUser,
    );
    assert_eq!(DEATH_VALLEY, ZONE, "zone 6000, `L_IsleOfConquest_Revize`");
    assert!(credits_every_damager(DEATH_VALLEY, default));
    assert!(credits_every_damager(DEATH_VALLEY, everyone));
    let dorion = ZoneId(common::DORION);
    assert!(!credits_every_damager(dorion, default), "vacuum guard");
    assert!(credits_every_damager(dorion, everyone));
}
