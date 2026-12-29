//! The quest catalog on content built in memory (`ContentBuilder`, Phase 5 Task 2): which NPC starts
//! and ends which quest, the switches of the server, the lookups, the chains of previous quests, what
//! stops the boot, and the report of what stands in a quest's way.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use glam::Vec3;
use ro_content::quest::{
    KillTarget, PreviousQuest, QuestNotice, QuestOverride, QuestProblem, QuestRegistration,
    QuestSwitch, QuestTasks, QuestZone, RawHourWindow, RegistrationType, RewardClass, RewardItem,
    TaskIndex, ZoneBase,
};
use ro_content::test_support::{ContentBuilder, bring_quest, kill_quest};
use ro_content::{
    Content, ContentError, Expiration, Item, LevelActor, LevelSelection, Nation, NpcStat,
    NpcTemplate, Placement, Quest, RawBoxLife, Rotation, SpawnEntryDef, SpawnGroupRef,
    SpawnPointDef, SpawnPointId, SpawnerClass, Stat, ValueStatus, ZoneDefinition, ZoneLevel,
};
use ro_protocol::enums::{ItemFlag, RoomType, ZoneAbilityType};
use ro_util::{ClientBuild, ItemId, NpcId, QuestHash, QuestId, ZoneId};

const DORION: ZoneId = ZoneId(7000);
const DORION_LEVEL: &str = "/Game/Maps/Dorion/L_Dorion";
const DEATH_VALLEY: ZoneId = ZoneId(6000);
const POTION: ItemId = ItemId(389_020_000);
const BAEL: NpcId = NpcId(70033);
/// The giver of most tests, its neighbour, and an NPC that stands nowhere.
const GIVER: NpcId = NpcId(7114);
const OTHER: NpcId = NpcId(7102);
const NOWHERE: NpcId = NpcId(8100);

fn template(npc_id: NpcId) -> NpcTemplate {
    NpcTemplate {
        npc_id,
        name: format!("NPC {}", npc_id.0),
        actor_class_path: String::new(),
        skeletal_mesh_path: String::new(),
        animation_instance_path: String::new(),
        capsule_height_cm: 88.0,
        capsule_radius_cm: 34.0,
        pawn_capsule_height_cm: 88.0,
        pawn_capsule_radius_cm: 34.0,
        scale_x: 1.0,
        scale_y: 1.0,
        scale_z: 1.0,
        family_type: 0,
        npc_title: 0,
        is_target_select_disabled: false,
        box_life: RawBoxLife(0.0),
    }
}

fn dorion() -> ZoneDefinition {
    ZoneDefinition {
        zone_id: DORION,
        zone_name: "Dorion".to_owned(),
        zone_packet_name: "New_Dorion".to_owned(),
        room_type: RoomType::None,
        event_room_type: None,
        dungeon_type: None,
        zone_type: ZoneAbilityType::ZoneAbilityNeutral,
        zone_flags: 0,
        tariff: 10,
        minimum_level: 1,
        maximum_level: 85,
        general_chat_id: 7000,
        trade_chat_id: 7000,
        loyalty_source: 50,
        loyalty_target: -50,
        is_pvp_coin_drop: false,
        is_add_loyalty_monthly: false,
        is_trade_other_nation: false,
        is_trade_same_nation: true,
        trade_player_merchant: 1,
        is_talk_other_nation: false,
        is_talk_same_nation: false,
        is_attack_same_nation: false,
        is_attack_other_nation: false,
        is_war_zone: false,
        is_friendly_npc: false,
        is_clan_update: false,
        is_blink_enabled: true,
        is_player_kill_zone: false,
        is_player_kill_event_zone: false,
        is_event_zone: false,
        is_block_pawn: false,
        maximum_users: 1000,
        row_status: ValueStatus::Observed,
    }
}

const ORIGIN: Placement = Placement {
    location_cm: Vec3::ZERO,
    rotation: Rotation {
        pitch_deg: 0.0,
        yaw_deg: 0.0,
        roll_deg: 0.0,
    },
};

fn actor(npc: NpcId) -> LevelActor {
    LevelActor {
        actor_name: format!("Actor{}", npc.0),
        actor_class: "NPC_C".to_owned(),
        npc_id: Some(npc),
        placement: Some(ORIGIN),
    }
}

fn spawn(npc: NpcId, group_enabled: bool) -> SpawnPointDef {
    SpawnPointDef {
        id: SpawnPointId {
            level_path: DORION_LEVEL.to_owned(),
            slot_object_name: format!("Slot{}", npc.0),
        },
        class: SpawnerClass::FieldSlot,
        group: SpawnGroupRef {
            code: "L_Dorion/level".to_owned(),
            is_enabled: group_enabled,
            is_level_group: true,
        },
        placement: ORIGIN,
        radius_cm: 0.0,
        is_enabled: true,
        is_map_npc: true,
        is_dungeon: false,
        entries: vec![SpawnEntryDef {
            npc,
            count: 1,
            respawn_min_ms: 20_000,
            respawn_max_ms: 0,
            corpse_ms: 5_000,
        }],
        untimed_entries: Vec::new(),
        locations: Vec::new(),
    }
}

fn fighter(npc: NpcId) -> NpcStat {
    let stat = |value: i32| {
        Some(Stat {
            value,
            status: ValueStatus::Guessed,
        })
    };
    NpcStat {
        level: stat(74),
        maximum_health: stat(100),
        damage: stat(20),
        defense: stat(5),
        ..NpcStat::empty(npc)
    }
}

fn potion() -> Item {
    Item {
        item_id: POTION,
        extension_number: 0,
        name: String::new(),
        kind: 0,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 0,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 1,
        countable: 1,
    }
}

/// Dorion with the giver and its neighbour, a Bael that spawns and can fight, and a potion.
fn world() -> ContentBuilder {
    let mut builder = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(dorion())
        .zone_level(ZoneLevel {
            zone_id: DORION,
            level_path: DORION_LEVEL.to_owned(),
            map_name: None,
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Observed,
        })
        .level_actor(DORION_LEVEL, actor(GIVER))
        .level_actor(DORION_LEVEL, actor(OTHER))
        .spawn_point(spawn(BAEL, true))
        .npc_stat(fighter(BAEL))
        .item(potion());
    for npc in [GIVER, OTHER, NOWHERE, BAEL] {
        builder = builder.npc(template(npc));
    }
    builder
}

/// A registration that holds on every server; `npc` 0 is the wheel.
fn registration(
    id: i32,
    quest: i32,
    kind: RegistrationType,
    npc: NpcId,
    is_enabled: bool,
) -> QuestRegistration {
    let on_wheel = matches!(
        kind,
        RegistrationType::WheelSolo | RegistrationType::WheelParty
    );
    QuestRegistration {
        id,
        quest: QuestId(quest),
        kind,
        npc: (!on_wheel).then_some(npc),
        zone: ZoneBase(if on_wheel { 0 } else { 7000 }),
        is_every_server: true,
        is_enabled,
    }
}

fn start(id: i32, quest: i32, npc: NpcId) -> QuestRegistration {
    registration(id, quest, RegistrationType::Start, npc, true)
}

fn switch(quest: i32, npc: NpcId, is_offered: bool) -> QuestSwitch {
    QuestSwitch {
        quest: QuestId(quest),
        kind: RegistrationType::Start,
        npc: Some(npc),
        zone: ZoneBase(7000),
        is_offered,
    }
}

fn end_switch(quest: i32, npc: NpcId, is_offered: bool) -> QuestSwitch {
    QuestSwitch {
        kind: RegistrationType::End,
        ..switch(quest, npc, is_offered)
    }
}

fn hunt(id: i32) -> Quest {
    kill_quest(id, &format!("Dorion/Hunt{id}"), BAEL, 5)
}

/// `quest` waits for a quest with the hash of `previous`.
fn after(mut quest: Quest, previous: i32) -> Quest {
    quest.previous = Some(PreviousQuest {
        quest: QuestId(previous),
        hash: Some(QuestHash(previous)),
    });
    quest
}

fn ids(list: &[QuestId]) -> Vec<i32> {
    list.iter().map(|quest| quest.0).collect()
}

/// The broken quests of a refused build: number and reason.
fn refused(builder: ContentBuilder) -> Vec<(i32, QuestProblem)> {
    match builder.build() {
        Err(ContentError::Quests(broken)) => broken
            .0
            .into_iter()
            .map(|b| (b.quest.0, b.problem))
            .collect(),
        Err(other) => panic!("{other}"),
        Ok(_) => panic!("the content was built"),
    }
}

/// The notices of quest `id` in the report.
fn notices(content: &Content, id: i32) -> Vec<QuestNotice> {
    content
        .quest_report()
        .findings()
        .find(|finding| finding.quest == QuestId(id))
        .map(|finding| finding.notices.clone())
        .unwrap_or_default()
}

#[test]
fn a_quest_is_found_by_path_key_hash_and_target() {
    let mut twin = hunt(2);
    twin.hash = QuestHash(1);
    let c = world()
        .quest(hunt(1))
        .quest(twin)
        .quest(bring_quest(3, "Dorion/Potions", POTION, 3))
        .build()
        .unwrap();
    let q = &c.quests;
    assert_eq!((q.len(), c.counts().quests), (3, 3));
    assert_eq!(
        q.by_path("/Game/MMO/Quests/Dorion/Hunt1.Hunt1"),
        Some(QuestId(1))
    );
    // The client's engine keeps the spelling of a name it met first.
    assert_eq!(
        q.by_path("/Game/MMO/quests/Dorion/hunt1.HUNT1"),
        Some(QuestId(1))
    );
    assert_eq!(q.by_path("/Game/MMO/Quests/Dorion/Hunt1"), None);
    assert_eq!(q.by_key("Dorion/Potions"), Some(QuestId(3)));
    assert_eq!(q.by_key("Dorion/potions"), None);
    assert_eq!(ids(q.by_hash(QuestHash(1))), [1, 2]);
    assert_eq!(ids(q.by_hash(QuestHash(9))), [0; 0]);
    assert_eq!(
        q.killed_by_template(BAEL),
        [(QuestId(1), TaskIndex(0)), (QuestId(2), TaskIndex(0))]
    );
    assert_eq!(q.killed_by_template(GIVER), []);
    assert_eq!(q.ids().collect::<Vec<_>>(), [1, 2, 3].map(QuestId));
}

#[test]
fn a_kill_of_a_player_counts_for_the_nation() {
    let mut quest = hunt(1);
    if let QuestTasks::Kill(tasks) = &mut quest.tasks {
        tasks[0].targets = vec![KillTarget::ProteanPlayer];
    }
    let c = world().quest(quest).build().unwrap();
    let killed = |nation| {
        KillTarget::player_of(nation)
            .map(|target| c.quests.killed(target).len())
            .unwrap()
    };
    assert_eq!(killed(Nation::Elmorad), 1);
    assert_eq!(killed(Nation::Karus), 0);
}

#[test]
fn former_paths_resolve_to_the_same_quest() {
    let old = "/Game/MMO/Quests/Old/Hunt1.Hunt1";
    let taken_over = "/Game/MMO/Quests/Dorion/Hunt2.Hunt2";
    let c = world()
        .quest(hunt(1))
        .quest(hunt(2))
        .quest_former_path(old, QuestId(1))
        // Quest 1 once stood where quest 2 stands now: the current owner wins.
        .quest_former_path(taken_over, QuestId(1))
        // A quest that a patch removed.
        .quest_former_path("/Game/MMO/Quests/Old/Gone.Gone", QuestId(99))
        .build()
        .unwrap();
    assert_eq!(c.quests.by_path(old), Some(QuestId(1)));
    assert_eq!(c.quests.by_path(taken_over), Some(QuestId(2)));
    assert_eq!(c.quests.by_path("/Game/MMO/Quests/Old/Gone.Gone"), None);
    assert_eq!(
        c.quests.by_key("Old/Hunt1"),
        None,
        "a former path has no key"
    );
}

#[test]
fn a_zone_channel_matches_its_base_zone() {
    let mut everywhere = start(2, 2, GIVER);
    everywhere.zone = ZoneBase::EVERY_ZONE;
    let mut only_everywhere = start(3, 3, OTHER);
    only_everywhere.zone = ZoneBase::EVERY_ZONE;
    let c = world()
        .quest(hunt(1))
        .quest(hunt(2))
        .quest(hunt(3))
        .quest_registration(start(1, 1, GIVER))
        .quest_registration(everywhere)
        .quest_registration(only_everywhere)
        .build()
        .unwrap();
    let q = &c.quests;
    for zone in [7000, 7001, 7999] {
        assert_eq!(ids(q.offered_by(GIVER, ZoneId(zone))), [1, 2], "{zone}");
        assert!(q.ends_at(QuestId(1), GIVER, ZoneId(zone)), "{zone}");
    }
    assert_eq!(ids(q.offered_by(GIVER, DEATH_VALLEY)), [2]);
    assert!(!q.ends_at(QuestId(1), GIVER, DEATH_VALLEY));
    assert!(q.ends_at(QuestId(2), GIVER, DEATH_VALLEY));
    assert_eq!(ids(q.offered_by(OTHER, DORION)), [3]);
    assert_eq!(ids(q.offered_by(NOWHERE, DORION)), [0; 0]);
    assert_eq!(ZoneBase::of(ZoneId(7500)), ZoneBase(7000));
}

#[test]
fn an_ordinary_quest_ends_at_its_starting_npc() {
    let c = world()
        .quest(hunt(1))
        .quest_registration(start(1, 1, GIVER))
        // An end row of an ordinary quest means nothing.
        .quest_registration(registration(2, 1, RegistrationType::End, OTHER, true))
        .build()
        .unwrap();
    assert!(c.quests.ends_at(QuestId(1), GIVER, DORION));
    assert!(!c.quests.ends_at(QuestId(1), OTHER, DORION));
}

#[test]
fn a_delivery_quest_ends_only_at_the_other_npc() {
    let mut delivery = bring_quest(1, "Dorion/Letter", POTION, 1);
    delivery.ends_at_other_npc = true;
    let c = world()
        .quest(delivery)
        .quest_registration(start(1, 1, GIVER))
        .quest_registration(registration(2, 1, RegistrationType::End, OTHER, true))
        .build()
        .unwrap();
    assert_eq!(ids(c.quests.offered_by(GIVER, DORION)), [1]);
    assert_eq!(ids(c.quests.offered_by(OTHER, DORION)), [0; 0]);
    assert!(!c.quests.ends_at(QuestId(1), GIVER, DORION));
    assert!(c.quests.ends_at(QuestId(1), OTHER, DORION));
}

#[test]
fn either_of_two_starting_npcs_ends_the_quest() {
    let c = world()
        .quest(hunt(1))
        .quest_registration(start(1, 1, GIVER))
        .quest_registration(start(2, 1, OTHER))
        .build()
        .unwrap();
    for npc in [GIVER, OTHER] {
        assert_eq!(ids(c.quests.offered_by(npc, DORION)), [1]);
        assert!(c.quests.ends_at(QuestId(1), npc, DORION));
    }
    assert_eq!(c.quests.offered_count(), 1);
}

#[test]
fn a_disabled_registration_offers_nothing() {
    let mut other_server = start(2, 2, GIVER);
    other_server.is_every_server = false;
    let c = world()
        .quest(hunt(1))
        .quest(hunt(2))
        .quest_registration(registration(1, 1, RegistrationType::Start, GIVER, false))
        .quest_registration(other_server)
        .build()
        .unwrap();
    assert_eq!(ids(c.quests.offered_by(GIVER, DORION)), [0; 0]);
    for quest in [1, 2] {
        assert!(!c.quests.is_offered(QuestId(quest)));
        // Loaded all the same (K214 (2), K219 (3)).
        assert!(c.quests.quest(QuestId(quest)).is_some());
    }
    // K330 (2): a quest switched off after it was accepted can still be turned in at its NPC; a row of
    // single servers is none of ours.
    assert!(c.quests.ends_at(QuestId(1), GIVER, DORION));
    assert!(!c.quests.ends_at(QuestId(2), GIVER, DORION));
}

#[test]
fn the_wheel_has_its_own_lists() {
    let c = world()
        .quest(hunt(1))
        .quest(hunt(2))
        .quest(hunt(3))
        .quest_registration(registration(
            1,
            2,
            RegistrationType::WheelSolo,
            NpcId(0),
            true,
        ))
        .quest_registration(registration(
            2,
            1,
            RegistrationType::WheelParty,
            NpcId(0),
            true,
        ))
        .quest_registration(registration(
            3,
            3,
            RegistrationType::WheelSolo,
            NpcId(0),
            false,
        ))
        .build()
        .unwrap();
    assert_eq!(ids(c.quests.wheel(false)), [2]);
    assert_eq!(ids(c.quests.wheel(true)), [1]);
    assert_eq!(c.quests.offered_count(), 2);
    assert!(c.quests.is_offered(QuestId(1)));
    assert_eq!(notices(&c, 1), [], "a wheel quest needs no NPC");
}

/// Frost Fist: the template the quests name stands nowhere, the placed one has another number (R20).
/// The rule belongs to the monster, so it holds for every quest that names it.
#[test]
fn a_monster_placed_under_another_number_counts() {
    let (named, placed) = (NpcId(20112), NpcId(30009));
    let build = |has_placed: bool| {
        let mut builder = world()
            .npc(template(named))
            .quest(kill_quest(1, "Dorion/One", named, 1))
            .quest(kill_quest(2, "Dorion/Two", named, 3))
            .quest(kill_quest(3, "Dorion/Placed", placed, 1))
            .quest(hunt(4));
        if has_placed {
            builder = builder.npc(template(placed));
        }
        builder.build()
    };
    let c = build(true).unwrap();
    let task = TaskIndex(0);
    let quests = |npc| c.quests.killed_by_template(npc).to_vec();
    assert_eq!(quests(named), [(QuestId(1), task), (QuestId(2), task)]);
    assert_eq!(quests(placed), [1, 2, 3].map(|id| (QuestId(id), task)));
    // The other way round it does not hold, and a quest without them is as it was.
    assert_eq!(c.quests.killed_by_template(BAEL), [(QuestId(4), task)]);
    // Without the placed template nothing is added; quest 3 names it itself and stops the boot.
    assert!(build(false).is_err());
}

/// The wheel gives only what can be done in the served zones; a player is a target everywhere.
#[test]
fn the_wheel_leaves_out_what_no_served_zone_has() {
    let c = wheel_world(false);
    assert_eq!(ids(c.quests.wheel(false)), [1, 2, 3, 4], "vacuum guard");
    assert_eq!(ids(&c.wheel_quests(false, |zone| zone == DORION)), [1, 3]);
    assert_eq!(ids(&c.wheel_quests(false, |_| false)), [3]);
    assert_eq!(ids(&c.wheel_quests(true, |_| true)), [] as [i32; 0]);
    // Phase 5 Task 5b: a closed zone is served but only a GM goes in, so the wheel leaves out its monsters
    let closed = wheel_world(true);
    assert!(closed.zones.is_entry_closed(DORION));
    assert_eq!(ids(&closed.wheel_quests(false, |zone| zone == DORION)), [3]);
}

/// The world of [`the_wheel_leaves_out_what_no_served_zone_has`]; `closed` closes Dorion's entry.
fn wheel_world(closed: bool) -> Content {
    let lost = NpcId(20112);
    let mut mixed = kill_quest(3, "Dorion/Mixed", lost, 1);
    if let QuestTasks::Kill(tasks) = &mut mixed.tasks {
        tasks[0].targets.push(KillTarget::LunaskarPlayer);
    }
    let mut two_tasks = hunt(4);
    if let (QuestTasks::Kill(tasks), QuestTasks::Kill(more)) = (
        &mut two_tasks.tasks,
        kill_quest(9, "Dorion/Nine", lost, 1).tasks,
    ) {
        tasks.extend(more);
    }
    let mut builder = world()
        .npc(template(lost))
        .quest(hunt(1))
        .quest(kill_quest(2, "Dorion/Lost", lost, 1))
        .quest(mixed)
        .quest(two_tasks)
        .quest(hunt(5));
    for quest in 1..=4 {
        builder = builder.quest_registration(registration(
            quest,
            quest,
            RegistrationType::WheelSolo,
            NpcId(0),
            true,
        ));
    }
    if closed {
        builder = builder.closed_zone(DORION, "Phase 7 Task 11a");
    }
    builder.build().unwrap()
}

/// K219 (3): a switch row changes one start, whatever the registration says.
#[test]
fn a_switch_row_offers_the_quest_at_its_npc() {
    let mut delivery = bring_quest(4, "Dorion/Letter", POTION, 1);
    delivery.ends_at_other_npc = true;
    let c = world()
        .quest(hunt(1))
        .quest(hunt(2))
        .quest(hunt(3))
        .quest(delivery)
        // 1: disabled; 2: no registration; 3: active; 4: a delivery with both rows disabled.
        .quest_registration(registration(1, 1, RegistrationType::Start, GIVER, false))
        .quest_registration(start(3, 3, GIVER))
        .quest_registration(registration(4, 4, RegistrationType::Start, GIVER, false))
        .quest_registration(registration(5, 4, RegistrationType::End, OTHER, false))
        .quest_switch(switch(1, GIVER, true))
        .quest_switch(switch(2, OTHER, true))
        .quest_switch(switch(3, GIVER, false))
        .quest_switch(switch(4, GIVER, true))
        .build()
        .unwrap();
    let q = &c.quests;
    assert_eq!(ids(q.offered_by(GIVER, DORION)), [1, 4]);
    assert_eq!(ids(q.offered_by(OTHER, DORION)), [2]);
    assert_eq!(
        [1, 2, 3, 4].map(|quest| q.is_offered(QuestId(quest))),
        [true, true, false, true]
    );
    assert!(q.ends_at(QuestId(2), OTHER, DORION));
    // K330 (2): switched off, it is offered no more, but one accepted before is still turned in at its NPC.
    assert!(q.ends_at(QuestId(3), GIVER, DORION));
    assert!(q.ends_at(QuestId(4), OTHER, DORION));
    assert!(!q.ends_at(QuestId(4), GIVER, DORION));
    assert_eq!(q.notices().count(), 0);
}

/// A delivery without any end registration (`VisitThroktheMiner`) needs an end row of its own; an end
/// row can also take an end away.
#[test]
fn a_switched_on_delivery_quest_can_be_ended() {
    let delivery = |id: i32| {
        let mut quest = bring_quest(id, &format!("Dorion/Letter{id}"), POTION, 1);
        quest.ends_at_other_npc = true;
        quest
    };
    let build = |ends: &[QuestSwitch]| {
        let mut builder = world()
            .quest(delivery(1))
            .quest(delivery(2))
            .quest(delivery(3))
            .quest(hunt(4))
            // 1 has a disabled end, 2 none; 3 is active with both; 4 is no delivery.
            .quest_registration(registration(1, 1, RegistrationType::End, OTHER, false))
            .quest_registration(start(2, 3, GIVER))
            .quest_registration(registration(3, 3, RegistrationType::End, OTHER, true))
            .quest_registration(start(4, 4, GIVER))
            .quest_switch(switch(1, GIVER, true))
            .quest_switch(switch(2, GIVER, true));
        for row in ends {
            builder = builder.quest_switch(*row);
        }
        builder.build().unwrap()
    };
    let ends =
        |c: &Content| [1, 2, 3, 4].map(|quest| c.quests.ends_at(QuestId(quest), OTHER, DORION));
    let c = build(&[]);
    assert_eq!(ends(&c), [true, false, true, false]);
    assert_eq!(notices(&c, 2), [QuestNotice::NoEndNpc]);
    let c = build(&[
        end_switch(2, OTHER, true),
        end_switch(3, OTHER, false),
        end_switch(4, OTHER, true),
    ]);
    assert_eq!(ends(&c), [true, true, false, false]);
    assert_eq!(
        c.quests.notices().collect::<Vec<_>>(),
        [(QuestId(4), &QuestNotice::SwitchWithoutEffect)]
    );
}

#[test]
fn a_switch_row_takes_a_quest_off_the_wheel() {
    let on_wheel = |quest: i32, kind: RegistrationType, is_offered: bool| QuestSwitch {
        quest: QuestId(quest),
        kind,
        npc: None,
        zone: ZoneBase::EVERY_ZONE,
        is_offered,
    };
    let none = NpcId(0);
    let c = world()
        .quest(hunt(1))
        .quest(hunt(2))
        .quest(hunt(3))
        .quest_registration(registration(1, 1, RegistrationType::WheelSolo, none, true))
        .quest_registration(registration(2, 2, RegistrationType::WheelSolo, none, true))
        .quest_registration(registration(3, 3, RegistrationType::WheelParty, none, true))
        .quest_switch(on_wheel(1, RegistrationType::WheelSolo, false))
        // The solo switch of a party quest takes nothing away.
        .quest_switch(on_wheel(3, RegistrationType::WheelSolo, false))
        .build()
        .unwrap();
    assert_eq!(ids(c.quests.wheel(false)), [2]);
    assert_eq!(ids(c.quests.wheel(true)), [3]);
    assert!(!c.quests.is_offered(QuestId(1)));
    assert_eq!(c.quests.offered_count(), 2);
}

#[test]
fn an_override_replaces_the_repeat_hours() {
    let hourly = |id: i32| {
        let mut quest = hunt(id);
        quest.repeat_hours = Some(1);
        quest
    };
    let row = |quest: i32, repeat_hours: Option<u32>| QuestOverride {
        quest: QuestId(quest),
        repeat_hours,
    };
    let c = world()
        .quest(hourly(1))
        .quest(hourly(2))
        .quest(hunt(3))
        .quest(hourly(4))
        .quest_override(row(1, Some(168)))
        .quest_override(row(2, None))
        .quest_override(row(3, Some(24)))
        .quest_override(row(99, Some(24)))
        .build()
        .unwrap();
    let hours = [1, 2, 3, 4].map(|quest| c.quests.quest(QuestId(quest)).unwrap().repeat_hours);
    assert_eq!(hours, [Some(168), Some(1), Some(24), Some(1)]);
    assert_eq!(
        c.quests.notices().collect::<Vec<_>>(),
        [(QuestId(99), &QuestNotice::OverrideWithoutQuest)]
    );
}

#[test]
fn an_unknown_item_or_monster_stops_the_boot_with_every_quest() {
    let mut rewarded = hunt(2);
    rewarded.rewards.items = vec![RewardItem {
        item: ItemId(5),
        amount: 1,
        duration: None,
        class: RewardClass::All,
        flag: ItemFlag::ItemFlagNone,
        expiration: Expiration::Never,
    }];
    let builder = world()
        .quest(bring_quest(3, "Dorion/Unknown", ItemId(6), 1))
        .quest(rewarded)
        .quest(kill_quest(1, "Dorion/Ghost", NpcId(900_554), 1));
    assert_eq!(
        refused(builder),
        [
            (
                1,
                QuestProblem::UnknownMonster {
                    task: 0,
                    npc: NpcId(900_554)
                }
            ),
            (
                2,
                QuestProblem::UnknownRewardItem {
                    reward: 0,
                    item: ItemId(5)
                }
            ),
            (
                3,
                QuestProblem::UnknownBringItem {
                    task: 0,
                    item: ItemId(6)
                }
            ),
        ]
    );
}

#[test]
fn an_active_registration_without_a_quest_stops_the_boot() {
    assert_eq!(
        refused(world().quest_registration(start(392, 524, GIVER))),
        [(524, QuestProblem::RegistrationWithoutQuest(392))]
    );
    // Disabled, as in the official data, it is only named.
    let row = registration(392, 524, RegistrationType::Start, GIVER, false);
    let c = world().quest_registration(row).build().unwrap();
    assert_eq!(
        c.quests.notices().collect::<Vec<_>>(),
        [(QuestId(524), &QuestNotice::RegistrationWithoutQuest(392))]
    );
}

#[test]
fn a_circle_of_previous_quests_stops_the_boot() {
    let builder = world()
        .quest(after(hunt(1), 3))
        .quest(after(hunt(2), 1))
        .quest(after(hunt(3), 2))
        // Behind the circle, not in it.
        .quest(after(hunt(4), 3))
        .quest(after(hunt(5), 5))
        .quest(hunt(6));
    let circle =
        |quests: &[i32]| QuestProblem::Circle(quests.iter().map(|quest| QuestId(*quest)).collect());
    assert_eq!(
        refused(builder),
        [
            (1, circle(&[1, 3, 2, 1])),
            (2, circle(&[2, 1, 3, 2])),
            (3, circle(&[3, 2, 1, 3])),
            (4, circle(&[3, 2, 1, 3])),
            (5, circle(&[5, 5])),
        ]
    );
}

/// The client compares hashes, so a quest may name the other nation's copy of the quest before it.
#[test]
fn a_chain_is_followed_by_hash_and_nation() {
    let of = |id: i32, nation: Nation, hash: i32, previous: Option<(i32, Option<i32>)>| {
        let mut quest = hunt(id);
        quest.nation = nation;
        quest.hash = QuestHash(hash);
        quest.previous = previous.map(|(quest, hash)| PreviousQuest {
            quest: QuestId(quest),
            hash: hash.map(QuestHash),
        });
        quest
    };
    let c = world()
        .quest(of(1, Nation::Karus, 100, None))
        .quest(of(2, Nation::Elmorad, 100, None))
        // Lunaskar's quest names Protean's copy, whose hash Lunaskar's own copy shares: fine.
        .quest(of(3, Nation::Karus, 101, Some((2, Some(100)))))
        // Only Protean has a quest with the hash 200.
        .quest(of(4, Nation::Elmorad, 200, None))
        .quest(of(5, Nation::Karus, 201, Some((4, Some(200)))))
        // The quest before it was never an asset.
        .quest(of(6, Nation::Karus, 202, Some((77, None))))
        .build()
        .unwrap();
    let no_previous = |previous: i32| QuestNotice::NoPrevious {
        previous: QuestId(previous),
        nation: Nation::Karus,
    };
    assert_eq!(
        c.quests.notices().collect::<Vec<_>>(),
        [
            (QuestId(5), &no_previous(4)),
            (QuestId(6), &no_previous(77))
        ]
    );
}

#[test]
fn a_quest_behind_one_that_is_not_offered_is_named() {
    let c = world()
        .quest(hunt(1))
        .quest(after(hunt(2), 1))
        .quest(after(hunt(3), 1))
        .quest_registration(start(2, 2, GIVER))
        .build()
        .unwrap();
    let expected = [Nation::Karus, Nation::Elmorad].map(|nation| QuestNotice::PreviousNotOffered {
        previous: QuestId(1),
        nation,
    });
    assert_eq!(notices(&c, 2), expected);
    // Quest 3 is not offered itself: that is what its line says.
    assert_eq!(notices(&c, 3), [QuestNotice::NotRegistered]);
}

/// The two known mistakes of build 2026-12-04 (G-P5-07), each with its own treatment.
#[test]
fn the_known_mistakes_of_the_data_are_treated_and_named() {
    let weapon = ItemId(120_110_001);
    let mut medusas = kill_quest(
        499,
        "Haggard/85Quest/Kesme/SweepingMythicalCreatures",
        BAEL,
        1,
    );
    let ghost = KillTarget::Monster(NpcId(900_554));
    if let QuestTasks::Kill(tasks) = &mut medusas.tasks {
        tasks[0].targets.push(ghost);
    }
    let c = world()
        .quest(bring_quest(
            281,
            "DorionQuest/Toplama/Buy_a_weapon",
            weapon,
            1,
        ))
        .quest(medusas.clone())
        .quest_registration(start(1, 499, GIVER))
        .quest_registration(start(2, 281, GIVER))
        .quest_switch(switch(281, OTHER, true))
        .build()
        .unwrap();
    // The weapon does not exist: loaded, but offered nowhere, whatever a row says.
    assert!(c.quests.quest(QuestId(281)).is_some());
    assert!(!c.quests.is_offered(QuestId(281)));
    assert_eq!(ids(c.quests.offered_by(OTHER, DORION)), [0; 0]);
    // The fourth Medusa is left out, the task counts the others.
    assert_eq!(ids(c.quests.offered_by(GIVER, DORION)), [499]);
    let quest = c.quests.quest(QuestId(499)).unwrap();
    let (_, task) = quest.tasks.kill_tasks().next().unwrap();
    assert_eq!(task.targets, [KillTarget::Monster(BAEL)]);
    assert_eq!(c.quests.killed(ghost), []);
    assert_eq!(
        c.quests.notices().collect::<Vec<_>>(),
        [
            (
                QuestId(281),
                &QuestNotice::KnownError(QuestProblem::UnknownBringItem {
                    task: 0,
                    item: weapon
                })
            ),
            (QuestId(281), &QuestNotice::SwitchWithoutEffect),
            (
                QuestId(499),
                &QuestNotice::KnownError(QuestProblem::UnknownMonster {
                    task: 0,
                    npc: NpcId(900_554)
                })
            ),
        ]
    );
    // The boot log names both by key.
    let gaps = c.gaps();
    let known = gaps
        .iter()
        .find(|gap| gap.problem.contains("G-P5-07"))
        .unwrap();
    assert_eq!(known.table, "quest");
    assert_eq!(
        known.rows,
        [
            "DorionQuest/Toplama/Buy_a_weapon",
            "Haggard/85Quest/Kesme/SweepingMythicalCreatures"
        ]
    );

    // Nothing would be left to kill: the same mistake is not harmless any more.
    if let QuestTasks::Kill(tasks) = &mut medusas.tasks {
        tasks[0].targets = vec![ghost];
    }
    assert_eq!(
        refused(world().quest(medusas)),
        [(
            499,
            QuestProblem::UnknownMonster {
                task: 0,
                npc: NpcId(900_554)
            }
        )]
    );
}

#[test]
fn the_report_names_what_a_quest_needs() {
    let lost = NpcId(20112);
    let weak = NpcId(30001);
    let off = NpcId(60004);
    let mut hours = hunt(5);
    if let QuestTasks::Kill(tasks) = &mut hours.tasks {
        tasks[0].hours = Some(RawHourWindow {
            minimum: 1,
            maximum: 6,
        });
    }
    let mut mixed = kill_quest(6, "Dorion/Mixed", lost, 1);
    if let QuestTasks::Kill(tasks) = &mut mixed.tasks {
        tasks[0].targets.push(KillTarget::LunaskarPlayer);
    }
    let mut delivery = bring_quest(7, "Dorion/Letter", POTION, 1);
    delivery.ends_at_other_npc = true;
    let mut lost_delivery = bring_quest(8, "Dorion/Parcel", POTION, 1);
    lost_delivery.ends_at_other_npc = true;
    let mut builder = world()
        .spawn_point(spawn(weak, true))
        .spawn_point(spawn(off, false))
        .npc_stat(fighter(off))
        .quest(hunt(1))
        .quest(kill_quest(2, "Dorion/Lost", lost, 1))
        .quest(kill_quest(3, "Dorion/Weak", weak, 1))
        .quest(kill_quest(4, "Dorion/Off", off, 1))
        .quest(hours)
        .quest(mixed)
        .quest(delivery)
        .quest(lost_delivery)
        .quest(hunt(9))
        .quest(hunt(10))
        .quest(hunt(11));
    for npc in [lost, weak, off] {
        builder = builder.npc(template(npc));
    }
    for quest in 1..=8 {
        builder = builder.quest_registration(start(quest, quest, GIVER));
    }
    let c = builder
        .quest_registration(registration(20, 8, RegistrationType::End, NOWHERE, true))
        .quest_registration(start(21, 9, NOWHERE))
        // One of two start NPCs stands: that is enough.
        .quest_registration(start(22, 10, NOWHERE))
        .quest_registration(start(23, 10, OTHER))
        .build()
        .unwrap();
    assert_eq!(notices(&c, 1), []);
    let task = TaskIndex(0);
    let missing = |npc| QuestNotice::MonstersMissing {
        task,
        monsters: vec![npc],
    };
    assert_eq!(notices(&c, 2), [missing(lost)]);
    assert_eq!(
        notices(&c, 3),
        [QuestNotice::MonstersWithoutStats {
            task,
            monsters: vec![weak]
        }]
    );
    assert_eq!(notices(&c, 4), [missing(off)], "its spawn group is off");
    assert_eq!(notices(&c, 5), [QuestNotice::HourWindow { task }]);
    assert_eq!(notices(&c, 6), [], "a player is a target as well");
    assert_eq!(notices(&c, 7), [QuestNotice::NoEndNpc]);
    assert_eq!(notices(&c, 8), [QuestNotice::EndNpcMissing(vec![NOWHERE])]);
    assert_eq!(
        notices(&c, 9),
        [QuestNotice::StartNpcMissing(vec![NOWHERE])]
    );
    assert_eq!(notices(&c, 10), []);
    assert_eq!(notices(&c, 11), [QuestNotice::NotRegistered]);

    let report = c.quest_report();
    let dorion = &report.zones[&QuestZone::Zone(ZoneBase(7000))];
    assert_eq!(
        (dorion.quests, dorion.offered, dorion.clean),
        (10, 10, 3),
        "quests 1, 6 and 10 are clean"
    );
    assert_eq!(dorion.findings.len(), 7);
    let unregistered = &report.zones[&QuestZone::Unregistered];
    assert_eq!((unregistered.quests, unregistered.offered), (1, 0));
    assert_eq!(report.zones.len(), 2);
    assert_eq!(report.findings().count(), 8);
    // The boot log leaves out quest 11: nobody can take it.
    assert!(c.gaps().iter().all(|gap| gap.rows != ["Dorion/Hunt11"]));
}

/// P9-008: a skill the client's table names (`GetOppositeQuestedSkillBySkillNum`) has the table's counterpart, both
/// ways, whatever the asset names say; a counterpart that is no skill quest here is none.
#[test]
fn the_clients_table_names_the_counterpart_of_a_quest_skill() {
    use ro_content::quest::{SkillQuest, SkillQuestCost};
    use ro_content::{MagicId, PlayerClass};

    let cost = || SkillQuestCost {
        gold: ro_util::Gold(0),
        items: Vec::new(),
    };
    let skill = |magic, name: &str, nation, class| SkillQuest {
        magic: MagicId(magic),
        asset_path: format!("/Game/MMO/Quests/PlayerSkillQuest/N{magic}/{name}.{name}"),
        nation,
        class,
        minimum_level: 70,
        primary: cost(),
        secondary: cost(),
    };
    let content = [
        // A pair of the client's table under names that do not pair.
        skill(30_154_808, "Smite", Nation::Karus, PlayerClass::Warlord),
        skill(
            30_320_472,
            "Other",
            Nation::Elmorad,
            PlayerClass::ProteanKnight,
        ),
        // The second skill of the table, whose counterpart 30320473 is no skill quest here; and a name-alike.
        skill(30_154_809, "Slide", Nation::Karus, PlayerClass::Warlord),
        skill(
            30_320_999,
            "Slide",
            Nation::Elmorad,
            PlayerClass::ProteanKnight,
        ),
    ]
    .into_iter()
    .fold(
        ContentBuilder::new(ClientBuild::new(ro_protocol::CLIENT_BUILD).unwrap()),
        ContentBuilder::skill_quest,
    )
    .build()
    .unwrap();
    let other = |magic| {
        content
            .quests
            .skill_of_other_nation(MagicId(magic))
            .map(|m| m.0)
    };
    assert_eq!(other(30_154_808), Some(30_320_472));
    assert_eq!(other(30_320_472), Some(30_154_808));
    assert_eq!(other(30_154_809), None, "the table wins over the name");
}

/// The skill of the other nation: the same asset name, job and level; two that fit are none.
#[test]
fn a_skill_quest_has_one_counterpart_in_the_other_nation() {
    use ro_content::quest::{SkillQuest, SkillQuestCost};
    use ro_content::{MagicId, PlayerClass};

    let cost = || SkillQuestCost {
        gold: ro_util::Gold(0),
        items: Vec::new(),
    };
    let skill = |magic, name: &str, nation, class, minimum_level| SkillQuest {
        magic: MagicId(magic),
        asset_path: format!("/Game/MMO/Quests/PlayerSkillQuest/N{magic}/{name}.{name}"),
        nation,
        class,
        minimum_level,
        primary: cost(),
        secondary: cost(),
    };
    let (karus, elmorad) = (Nation::Karus, Nation::Elmorad);
    let (warlord, knight) = (PlayerClass::Warlord, PlayerClass::ProteanKnight);
    let content = [
        skill(1, "Smite", karus, warlord, 70),
        skill(2, "smite", elmorad, knight, 70),
        // Another job, another level, another name, the same nation.
        skill(3, "Smite", elmorad, PlayerClass::ProteanPaladin, 70),
        skill(4, "Smite", elmorad, knight, 66),
        skill(5, "Rampage", elmorad, knight, 70),
        skill(6, "Rampage", karus, warlord, 75),
        // Two that fit.
        skill(7, "Slide", karus, warlord, 60),
        skill(8, "Slide", elmorad, knight, 60),
        skill(9, "Slide", elmorad, knight, 60),
    ]
    .into_iter()
    .fold(
        ContentBuilder::new(ClientBuild::new(ro_protocol::CLIENT_BUILD).unwrap()),
        ContentBuilder::skill_quest,
    )
    .build()
    .unwrap();
    let other = |magic| {
        let found = content.quests.skill_of_other_nation(MagicId(magic));
        found.map(|magic| magic.0)
    };
    assert_eq!((other(1), other(2)), (Some(2), Some(1)));
    for alone in 3..=7 {
        assert_eq!(other(alone), None, "{alone}");
    }
    assert_eq!((other(8), other(9)), (Some(7), Some(7)));
    assert_eq!(other(99), None);
}
