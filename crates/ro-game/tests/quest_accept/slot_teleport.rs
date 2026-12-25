//! "Teleport (Item)" of the quest window (Phase 5 Task 18, `ro_game::quest::slot_teleport`): one scroll, the
//! nearest slot of the task, thirty seconds until the next one. The request comes from the simulated client;
//! the persistence jobs are answered by the test.

use std::time::Duration;

use ro_content::quest::{BringTask, SlotTeleport};
use ro_content::{Item, ItemBase};
use ro_game::item::{Container, ItemInstance, ItemTxnFailure, SlotRef};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{ELogWindowTypeGroup, PlayerResHpType};
use ro_util::{Gold, ItemId, ItemSerial};

use super::*;

const SCROLL: ItemId = ItemId(910_352_000);
const HERB: ItemId = ItemId(608_700_000);
const DEER: NpcId = NpcId(70_034);
/// Asks for herbs and costs a scroll; costs coins; costs nothing; has no button; its slot is elsewhere; names its
/// slot in other letters.
const HERBS: QuestId = QuestId(11);
const COINS: QuestId = QuestId(12);
const FREE: QuestId = QuestId(13);
const NO_BUTTON: QuestId = QuestId(14);
const ELSEWHERE: QuestId = QuestId(15);
const OTHER_CASE: QuestId = QuestId(16);
const PRICE: i64 = 700;
const COOLDOWN: Duration = Duration::from_secs(30);
/// 5 cm (official recording of 2026-12-22: 2.8 to 4.8 cm).
const SPREAD: f32 = 5.0;
/// The player's location above the ground.
const STANDING: f32 = 100.0;

fn near() -> Vec3 {
    VIEWER + Vec3::new(20_000.0, 0.0, 300.0)
}

fn far() -> Vec3 {
    VIEWER - Vec3::new(30_000.0, 0.0, 0.0)
}

fn herb_field() -> Vec3 {
    VIEWER + Vec3::Y * 40_000.0
}

fn button(price: i64, item: Option<ItemId>) -> Option<SlotTeleport> {
    Some(SlotTeleport {
        price: Gold(price),
        item,
        cooldown_seconds: 30,
    })
}

/// `hunt` whose first task has its wolves at `slots`; the second task has no slot.
fn trip(id: QuestId, slots: &[&str], button: Option<SlotTeleport>) -> Quest {
    let mut quest = hunt(id);
    if let QuestTasks::Kill(tasks) = &mut quest.tasks {
        tasks[0].slot_names = slots.iter().map(|name| (*name).to_owned()).collect();
    }
    quest.slot_teleport = button;
    quest
}

fn trips() -> Content {
    let item = |item_id| Item {
        item_id,
        extension_number: 0,
        name: String::new(),
        kind: 95,
        slot: 15,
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
    };
    let wolves = ["Wolf_far", "Wolf_near"];
    let mut herbs = trip(HERBS, &[], button(0, Some(SCROLL)));
    herbs.tasks = QuestTasks::Bring(vec![BringTask {
        item: HERB,
        amount: 3,
        slot_names: vec!["Herbs".to_owned()],
    }]);
    let quests = vec![
        trip(WOLVES, &wolves, button(0, Some(SCROLL))),
        herbs,
        trip(COINS, &wolves, button(PRICE, None)),
        trip(FREE, &wolves, button(0, None)),
        trip(NO_BUTTON, &wolves, None),
        trip(ELSEWHERE, &["Wolf_there"], button(0, Some(SCROLL))),
        trip(OTHER_CASE, &["wolf_near"], button(0, Some(SCROLL))),
    ];
    let level = common::DORION_LEVEL;
    let mut builder = world(quests)
        .npc(template(DEER))
        .named_slot(level, "Wolf_far", far())
        .named_slot(level, "Wolf_near", near())
        .named_slot(level, "Herbs", herb_field())
        // Next to the player, but no slot of any quest; and a slot of another level.
        .named_slot(level, "Deer", VIEWER)
        .named_slot("/Game/Maps/Test/L_Other", "Wolf_there", VIEWER);
    for id in [SCROLL, HERB] {
        builder = builder.item(item(id)).item_base(ItemBase {
            item_base_id: id,
            extension_number: 0,
        });
    }
    builder.build().unwrap()
}

fn bag(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

/// A player who holds `scrolls` scrolls and accepted `quests`.
async fn traveller(scrolls: u32, quests: &[QuestId]) -> Stay {
    let mut s = stay_with(trips).await;
    if scrolls > 0 {
        let stack = ItemInstance::plain(ItemSerial(1), SCROLL, scrolls, 1);
        s.player_mut().inventory.place(bag(0), stack, true).unwrap();
    }
    s.player_mut().gold = Gold(1_000);
    s.accept(quests);
    assert_eq!(s.accepted(), quests, "vacuum guard");
    let _ = lines(&mut s).await;
    s
}

fn ask(quest: QuestId, task: i32, monster: i32) -> ro_bitstream::BitWriter {
    let params = pawn::ServerTeleportQuestSlotParams {
        quest_data: Some(by_path(&path(quest))),
        quest_index: Some(task),
        monster_id: Some(monster),
    };
    call(&params, &udp::MODULAR_PLAYER_CHARACTER_C)
}

/// The item transactions queued since the last look, each answered with `answer`; then a tick.
fn answer(s: &mut Stay, answer: Result<(), ItemTxnFailure>) -> usize {
    let mut answered = 0;
    while let Ok(job) = s.jobs.try_recv() {
        match job {
            PersistJob::ItemTxn(job) => {
                job.done.send(answer).unwrap();
                answered += 1;
            }
            other => s.held.push(other),
        }
    }
    s.h.tick();
    answered
}

fn scrolls(s: &mut Stay) -> u32 {
    let held = s.player_mut().inventory.get(bag(0));
    held.map_or(0, |held| held.amount)
}

/// Whether the player stands within the spread of `slot`, on its ground.
fn stands_at(s: &mut Stay, slot: Vec3) -> bool {
    let at = s.player_mut().unit.position;
    // One f32 rounding of each coordinate sum, as in the test of `random_point_within`.
    let rounding = 2.0 * slot.abs().max_element() * f32::EPSILON;
    let away = at.truncate().distance(slot.truncate());
    away <= SPREAD + rounding && at.z == slot.z + STANDING
}

/// The status lines since the last look, with their window group.
async fn lines(s: &mut Stay) -> Vec<(String, u8)> {
    s.h.tcp
        .drain()
        .await
        .into_iter()
        .filter_map(|msg| match msg {
            TcpMessage::WriteLogFromServer(line) => Some((
                line.log_text.to_str().unwrap().to_owned(),
                line.log_window_type_group,
            )),
            _ => None,
        })
        .collect()
}

// covers: rpc:ModularPlayerCharacter_C.Server_TeleportQuestSlot
#[tokio::test]
async fn the_scroll_is_used_and_the_player_stands_at_the_nearest_slot() {
    let mut s = traveller(2, &[WOLVES]).await;
    let before = s.player_mut().unit.position;
    let mark = s.mark();
    s.send(&[ask(WOLVES, 0, WOLF.0)]);
    assert_eq!(
        s.player_mut().unit.position,
        before,
        "not before it is paid"
    );
    assert_eq!(answer(&mut s, Ok(())), 1);
    assert_eq!(scrolls(&mut s), 1);
    // The official server tells the scroll with this record alone (session of 2026-12-22).
    let mut told = s.names(mark);
    told.retain(|name| name.contains("Inventory"));
    assert_eq!(told, ["UpdateInventoryNativeRobItemClinet"]);
    assert!(stands_at(&mut s, near()), "200 m away, not 300");
    assert_eq!(lines(&mut s).await, []);
}

/// The landing is one plain transform (selector 1), and the player faces a new way in whole degrees.
#[tokio::test]
async fn the_landing_is_told_once_with_a_new_way_to_face() {
    let mut s = traveller(8, &[WOLVES]).await;
    let mut ways = std::collections::BTreeSet::new();
    for _ in 0..8 {
        s.send(&[ask(WOLVES, 0, WOLF.0)]);
        assert_eq!(answer(&mut s, Ok(())), 1);
        let told = s.h.tcp.drain().await;
        let told: Vec<_> = told
            .iter()
            .filter_map(|msg| match msg {
                TcpMessage::ActorInitTransform(landing) => Some(landing),
                _ => None,
            })
            .collect();
        let [landing] = told.as_slice() else {
            panic!("{told:?}");
        };
        assert_eq!(landing.actor_kind, 1);
        let unit = &s.player_mut().unit;
        let (at, yaw) = (unit.position, unit.yaw_deg);
        assert_eq!(
            (landing.location_x, landing.location_y),
            (at.x.into(), at.y.into())
        );
        assert_eq!(yaw.fract(), 0.0);
        assert!((-179.0..=180.0).contains(&yaw), "{yaw}");
        let half = f64::from(yaw).to_radians() / 2.0;
        assert_eq!(
            (landing.rotation_z, landing.rotation_w),
            (half.sin(), half.cos())
        );
        ways.insert(landing.rotation_z.to_bits());
        s.h.clock.advance(COOLDOWN);
    }
    assert!(ways.len() > 1, "it faces the same way each time");
}

/// `MonsterId` 0: the index means the bring tasks.
#[tokio::test]
async fn a_bring_task_has_its_slots_too() {
    let mut s = traveller(1, &[HERBS]).await;
    s.send(&[ask(HERBS, 0, 0)]);
    assert_eq!(answer(&mut s, Ok(())), 1);
    assert!(stands_at(&mut s, herb_field()));
    assert_eq!(scrolls(&mut s), 0);
}

#[tokio::test]
async fn the_cooldown_is_thirty_seconds() {
    let mut s = traveller(3, &[WOLVES]).await;
    s.send(&[ask(WOLVES, 0, WOLF.0)]);
    answer(&mut s, Ok(()));
    let there = s.player_mut().unit.position;
    let _ = lines(&mut s).await;
    // The whole seconds left are cut, not rounded.
    let nearly = COOLDOWN - Duration::from_secs(2) - Duration::from_millis(1);
    for (wait, left) in [
        (Duration::ZERO, 30),
        (Duration::from_secs(1), 29),
        (nearly, 1),
    ] {
        s.h.clock.advance(wait);
        s.send(&[ask(WOLVES, 0, WOLF.0)]);
        assert_eq!(answer(&mut s, Ok(())), 0);
        assert_eq!((scrolls(&mut s), s.player_mut().unit.position), (2, there));
        let text =
            format!("You have teleported to different area recently. Please wait for {left} sec.");
        let group = u8::from(ELogWindowTypeGroup::None);
        assert_eq!(lines(&mut s).await, [(text, group)]);
    }
    s.h.clock.advance(Duration::from_millis(1_001));
    s.send(&[ask(WOLVES, 0, WOLF.0)]);
    assert_eq!(answer(&mut s, Ok(())), 1, "after exactly thirty seconds");
    assert_eq!(scrolls(&mut s), 1);
}

#[tokio::test]
async fn two_requests_in_one_tick_use_one_scroll() {
    let mut s = traveller(3, &[WOLVES]).await;
    s.send(&[ask(WOLVES, 0, WOLF.0), ask(WOLVES, 0, WOLF.0)]);
    assert_eq!(answer(&mut s, Ok(())), 1);
    assert_eq!(answer(&mut s, Ok(())), 0);
    assert_eq!(scrolls(&mut s), 2);
}

/// What it costs: coins alone, or nothing.
#[tokio::test]
async fn coins_are_taken_where_the_quest_asks_for_them() {
    let mut s = traveller(1, &[COINS, FREE]).await;
    s.send(&[ask(COINS, 0, WOLF.0)]);
    assert_eq!(answer(&mut s, Ok(())), 1);
    assert_eq!(s.player_mut().gold, Gold(1_000 - PRICE));
    assert!(stands_at(&mut s, near()));
    s.h.clock.advance(COOLDOWN);
    s.player_mut().unit.position = VIEWER;
    s.send(&[ask(COINS, 0, WOLF.0)]);
    assert_eq!(answer(&mut s, Ok(())), 0, "300 coins are not enough");
    s.h.clock.advance(Duration::from_secs(1));
    s.send(&[ask(FREE, 0, WOLF.0)]);
    assert_eq!(answer(&mut s, Ok(())), 0, "nothing to pay");
    assert!(stands_at(&mut s, near()));
    assert_eq!((scrolls(&mut s), s.player_mut().gold), (1, Gold(300)));
}

/// Each of these takes nothing and moves nobody; a line says why.
#[tokio::test]
async fn a_refused_request_takes_nothing_and_moves_nobody() {
    type Change = fn(&mut Stay);
    let nothing: Change = |_| {};
    let wolf = WOLF.0;
    let cases: [(&str, QuestId, i32, i32, Change); 14] = [
        ("another quest's monster", WOLVES, 0, DEER.0, nothing),
        ("an index out of range", WOLVES, 2, wolf, nothing),
        ("a negative index", WOLVES, -1, wolf, nothing),
        ("no monster at a hunt", WOLVES, 0, 0, nothing),
        ("a negative monster", WOLVES, 0, -1, nothing),
        ("a bring index out of range", HERBS, 1, 0, nothing),
        ("a task without a slot", WOLVES, 1, wolf, nothing),
        ("a slot in another level", ELSEWHERE, 0, wolf, nothing),
        ("a name in other letters", OTHER_CASE, 0, wolf, nothing),
        ("a quest without the button", NO_BUTTON, 0, wolf, nothing),
        ("a quest that is not accepted", FREE, 0, wolf, nothing),
        ("no scroll", WOLVES, 0, wolf, |s| {
            let stack = s.player_mut().inventory.get(bag(0)).copied().unwrap();
            let kept = ItemInstance {
                is_test_shop_item: true,
                ..stack
            };
            let player = s.player_mut();
            player.inventory = ro_game::item::Inventory::new();
            player.inventory.place(bag(0), kept, true).unwrap();
        }),
        ("dead", WOLVES, 0, wolf, |s| {
            s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
        }),
        ("mining", WOLVES, 0, wolf, |s| {
            s.player_mut().activity.posture = PlayerResHpType::PlayerUserIsMining;
        }),
    ];
    for (what, quest, task, monster, change) in cases {
        let accepted = [WOLVES, HERBS, NO_BUTTON, ELSEWHERE, OTHER_CASE];
        let mut s = traveller(1, &accepted).await;
        change(&mut s);
        let before = s.player_mut().unit.position;
        s.send(&[ask(quest, task, monster)]);
        assert_eq!(answer(&mut s, Ok(())), 0, "{what}");
        assert_eq!(scrolls(&mut s), 1, "{what}");
        assert_eq!(s.player_mut().unit.position, before, "{what}");
        assert_eq!(lines(&mut s).await.len(), 1, "{what}");
    }
}

/// A refused payment moves nobody and starts no cooldown.
#[tokio::test]
async fn a_payment_that_is_not_written_moves_nobody() {
    let mut s = traveller(1, &[WOLVES]).await;
    let before = s.player_mut().unit.position;
    s.send(&[ask(WOLVES, 0, WOLF.0)]);
    assert_eq!(answer(&mut s, Err(ItemTxnFailure::Conflict)), 1);
    assert_eq!((scrolls(&mut s), s.player_mut().unit.position), (1, before));
    s.h.clock.advance(Duration::from_secs(1));
    s.send(&[ask(WOLVES, 0, WOLF.0)]);
    assert_eq!(answer(&mut s, Ok(())), 1);
    assert!(stands_at(&mut s, near()));
}

#[tokio::test]
async fn an_unknown_outcome_moves_nobody_and_uses_one_scroll_at_most() {
    let mut s = traveller(2, &[WOLVES]).await;
    s.send(&[ask(WOLVES, 0, WOLF.0)]);
    assert_eq!(answer(&mut s, Err(ItemTxnFailure::OutcomeUnknown)), 1);
    assert!(s.h.instance.player(s.h.viewer).is_none(), "K145");
}

/// The player dies between the payment and its commit: the dead stay where they fell.
#[tokio::test]
async fn a_player_who_died_meanwhile_is_not_moved() {
    let mut s = traveller(1, &[WOLVES]).await;
    s.send(&[ask(WOLVES, 0, WOLF.0)]);
    let before = s.player_mut().unit.position;
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
    assert_eq!(answer(&mut s, Ok(())), 1);
    assert_eq!(s.player_mut().unit.position, before);
}
