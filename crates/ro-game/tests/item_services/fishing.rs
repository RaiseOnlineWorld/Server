//! Fishing (Phase 4 Task 32): the slot request with every refusal, the bite, the pull, and what ends it.

use std::time::Duration;

use glam::Vec3;
use ro_content::fishing::{Fish, FishingArea, FishingRod, FishingTable, SplinePoint};
use ro_content::profession::{ProfessionLevel, ProfessionRows};
use ro_content::swept_area::SweptArea;
use ro_content::test_support::ContentBuilder;
use ro_content::{BonusKind, ChannelRule, Item, ItemBase, ItemDef, Rotation};
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::persist::PersistJob;
use ro_protocol::FString;
use ro_protocol::enums::{CraftSytemType, MmoFishingState, PlayerResHpType};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_util::ItemId;

use crate::{Services, common, held, inv, rows, services_with};

pub const ROD: ItemId = ItemId(390_110_000);
pub const HIGH_ROD: ItemId = ItemId(390_120_000);
pub const BAIT: ItemId = ItemId(650_004_160);
pub const HERRING: ItemId = ItemId(651_001_000);
const EEL: ItemId = ItemId(651_002_000);
/// A rod for fishing level 1 whose item asks for level 2.
const STRICT_ROD: ItemId = ItemId(390_130_000);

/// Worn in the left hand.
pub const SHIELD: ItemId = ItemId(170_110_000);

pub const ROD_DURATION: i32 = 500;

const LEVELS: &str = "/Game/Test/Fish/FishCrafting.FishCrafting";
const HERRING_ASSET: &str = "/Game/Test/Fish/Herring.Herring";
const EEL_ASSET: &str = "/Game/Test/Fish/Eel.Eel";
/// Where the area lies: the viewer is set beside it.
const SHORE: Vec3 = Vec3::new(-90_000.0, -4_000.0, -300.0);
/// An area whose fish is always caught, one whose fish always escapes, a full one.
pub const CATCH: &str = "FishArea1";
const ESCAPE: &str = "FishArea2";
const FULL: &str = "FishArea3";
/// An area with its volume (P9-087), see [`volume`].
const BOXED: &str = "FishArea4";
/// `DeleteOperation…` of a used up bait is no economy row; `EGiveItemType::ObjectDrop` is 7.
pub const GIVE: i16 = 7;

pub fn fishing_rows(
    mut builder: ContentBuilder,
    professions: &mut ProfessionRows,
) -> ContentBuilder {
    for (id, kind, countable, level) in [
        // The kind of the "Legendary Fishing Rod"; the wear skips the rods of kind 66 as shields.
        (ROD, 153, 0, 1),
        (SHIELD, 60, 0, 0),
        (HIGH_ROD, 153, 0, 1),
        (STRICT_ROD, 153, 0, 2),
        (BAIT, 99, 1, 0),
        (HERRING, 99, 1, 0),
        (EEL, 99, 1, 0),
    ] {
        builder = builder
            .item_base(ItemBase {
                item_base_id: ItemId(id.0 / 1000 * 1000),
                extension_number: 0,
            })
            .item_def(ItemDef::from_item(Item {
                required_level: level,
                // Two-handed, right hand: the code of every rod of the game. The shield's is 2.
                slot: if id == SHIELD { 2 } else { 3 },
                defense: if id == SHIELD { 40 } else { 0 },
                ..crate::item(id, kind, countable, 1, 0)
            }));
    }
    professions
        .kinds
        .push((CraftSytemType::FishCraft, LEVELS.to_owned()));
    professions.levels.push((
        LEVELS.to_owned(),
        ProfessionLevel {
            level: 1,
            minimum_experience: 0,
            maximum_experience: 1_000,
        },
    ));
    let fish = |asset: &str, item, catch_percent| Fish {
        asset: asset.to_owned(),
        item,
        weight: 5,
        pull_seconds: 5.0,
        catch_percent,
        experience: 100.0,
    };
    let rod = |asset: &str, item, level| FishingRod {
        asset: asset.to_owned(),
        item,
        level,
        minimum_wait_s: 10.0,
        maximum_wait_s: 10.0,
        speed_percent: 25.0,
        catch_percent: 0.0,
        experience_percent: 10.0,
    };
    let area = |name: &str, fish: &str, maximum_players| {
        let area = FishingArea {
            actor_name: name.to_owned(),
            bait: Some(BAIT),
            maximum_players,
            line: vec![SHORE, SHORE + Vec3::new(2_000.0, 0.0, 0.0)],
            volume: None,
            rods: vec![
                "Rod".to_owned(),
                "HighRod".to_owned(),
                "StrictRod".to_owned(),
            ],
            fish: [
                vec![(fish.to_owned(), 5)],
                vec![],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
        };
        (common::DORION_LEVEL.to_owned(), area)
    };
    builder.fishing(FishingTable::new(
        [
            fish(HERRING_ASSET, HERRING, 100.0),
            fish(EEL_ASSET, EEL, -1.0),
        ],
        [
            rod("Rod", ROD, 1),
            rod("HighRod", HIGH_ROD, 2),
            rod("StrictRod", STRICT_ROD, 1),
        ],
        [
            area(CATCH, HERRING_ASSET, 100),
            area(ESCAPE, EEL_ASSET, 100),
            area(FULL, EEL_ASSET, 0),
            (
                common::DORION_LEVEL.to_owned(),
                FishingArea {
                    volume: Some(volume()),
                    ..area(BOXED, HERRING_ASSET, 100).1
                },
            ),
        ],
    ))
}

/// The swept box of [`BOXED`]: 2,000 along X from the shore, 400 to each side (the mesh's 50 times 8), 500 up
/// and down.
fn volume() -> SweptArea {
    let point = |x: f32| SplinePoint {
        position: Vec3::X * x,
        arrive: Vec3::X * 100.0,
        leave: Vec3::X * 100.0,
    };
    let level = Rotation {
        pitch_deg: 0.0,
        yaw_deg: 0.0,
        roll_deg: 0.0,
    };
    SweptArea::new(
        (SHORE, level, Vec3::new(20.0, 8.0, 10.0)),
        &[point(0.0), point(100.0)],
        &[],
    )
}

pub fn hand() -> SlotRef {
    SlotRef::new(Container::Equipment, 6).unwrap()
}

/// The reference of a level actor as the client writes it.
pub fn actor(name: &str) -> ObjectRef {
    let (package, world) = (
        common::DORION_LEVEL,
        common::DORION_LEVEL.rsplit('/').next().unwrap(),
    );
    [package, world, "PersistentLevel", name]
        .iter()
        .fold(ObjectRef::new(0), |outer, name| ObjectRef {
            net_guid: ObjectRef::DEFAULT_GUID,
            export: Some(Box::new(ObjectExport {
                flags: ObjectRef::HAS_PATH,
                path: Some(ObjectPath {
                    outer,
                    name: FString::new(name),
                    network_checksum: None,
                }),
            })),
        })
}

pub fn ask(name: &str) -> social::ServerPossesFishSlotParams {
    social::ServerPossesFishSlotParams {
        posses_object: Some(actor(name)),
    }
}

/// A rod in the hand and three baits, 3 m from the area.
pub async fn at_the_shore() -> Services {
    at_the_shore_with(ChannelRule::default()).await
}

pub async fn at_the_shore_with(rule: ChannelRule) -> Services {
    let mut s = services_with(rule).await;
    let rod = ItemInstance {
        duration: ROD_DURATION,
        ..held(1, ROD, 1)
    };
    s.set_items(&[(hand(), rod), (inv(0), bait(3))]);
    s.player_mut().unit.position = SHORE + Vec3::new(500.0, 300.0, 0.0);
    s
}

pub fn bait(amount: u32) -> ItemInstance {
    held(2, BAIT, amount)
}

pub fn messages(s: &Services, mark: usize) -> Vec<String> {
    s.controller_calls::<social::ClientPossesFishMessageParams>(mark)
        .into_iter()
        .map(|call| call.message_fish.unwrap().to_text().unwrap())
        .collect()
}

pub fn watched(s: &Services, mark: usize) -> Vec<MmoFishingState> {
    s.controller_calls::<social::ClientWacthFishParams>(mark)
        .into_iter()
        .map(|call| {
            assert!(
                call.fish_wacth.is_some_and(|fish| fish.net_guid != 0),
                "the fish is named"
            );
            // The engine does not send a zero parameter.
            call.fish_state.unwrap_or(MmoFishingState::FishWatch)
        })
        .collect()
}

pub fn wait(s: &mut Services, seconds: u64) {
    s.h.clock.advance(Duration::from_secs(seconds));
    s.h.tick();
}

fn baits(s: &Services) -> u32 {
    s.item(inv(0)).map_or(0, |item| item.amount)
}

pub fn posture(s: &Services) -> PlayerResHpType {
    s.player().activity.posture
}

// covers: rpc:SocialSystemComponent_C.Server_PossesFishSlot rpc:SocialSystemComponent_C.Client_PossesFishMessage
// covers: rpc:SocialSystemComponent_C.Client_WacthFish
#[tokio::test]
async fn a_bite_uses_a_bait_and_the_pull_gives_the_fish_and_experience() {
    let mut s = at_the_shore().await;
    let mark = s.mark();
    s.social_rpc(&ask(CATCH));
    assert_eq!(messages(&s, mark), ["Start Fishing Mode"]);
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserIsFish);
    wait(&mut s, 9);
    assert_eq!(watched(&s, mark), [], "the rod's 10 seconds are not over");
    assert_eq!(baits(&s), 3);
    wait(&mut s, 2);
    assert_eq!(watched(&s, mark), [MmoFishingState::FishWatch]);
    assert_eq!(baits(&s), 2, "the bite takes one bait");
    s.no_job();
    wait(&mut s, 6);
    assert_eq!(
        watched(&s, mark),
        [MmoFishingState::FishWatch, MmoFishingState::FishPull]
    );
    let record = loop {
        let job = s.next_job();
        let record = job.record.clone();
        job.done.send(Ok(())).unwrap();
        if !rows(&record).0.is_empty() {
            break record;
        }
    };
    s.h.tick();
    let given = rows(&record).0;
    assert!(
        matches!(given[..], [(item, 1 | 2, GIVE)] if item == HERRING.0),
        "{given:?}"
    );
    let caught = s
        .items()
        .iter()
        .find(|(_, item)| item.item == HERRING)
        .map(|(_, item)| item.amount);
    assert_eq!(caught.map(i64::from), Some(i64::from(given[0].1)));
    // 100 and the rod's 10 %, or twice that on the one roll in 10,001.
    let experience = s.controller_calls::<social::ClientCraftSytemXpParams>(mark);
    assert_eq!(experience.len(), 1);
    let gained = experience[0].new_xp.unwrap();
    assert!(gained == 110 || gained == 220, "{gained}");
    let fishing = CraftSytemType::FishCraft;
    assert_eq!(
        s.player().professions.get(fishing).unwrap().experience,
        gained
    );
    // trunc(sqrt(800 ..= 1000 × 0.05)) = 6 or 7.
    let worn = ROD_DURATION - s.item(hand()).unwrap().duration;
    assert!((6..=7).contains(&worn), "the catch wears the rod by {worn}");
    // It goes on by itself: the next wait is 10 s / 1.25 = 8 s.
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserIsFish);
}

#[tokio::test]
async fn a_fish_that_escapes_gives_nothing_and_the_next_wait_is_shorter() {
    let mut s = at_the_shore().await;
    let mark = s.mark();
    s.social_rpc(&ask(ESCAPE));
    wait(&mut s, 11);
    wait(&mut s, 6);
    use MmoFishingState::{FishEscape, FishWatch};
    assert_eq!(watched(&s, mark), [FishWatch, FishEscape]);
    wait(&mut s, 7);
    assert_eq!(watched(&s, mark).len(), 2, "8 seconds are not over");
    wait(&mut s, 2);
    assert_eq!(watched(&s, mark), [FishWatch, FishEscape, FishWatch]);
    assert_eq!(baits(&s), 1);
    let fishing = CraftSytemType::FishCraft;
    assert_eq!(s.player().professions.get(fishing).unwrap().experience, 0);
    // The last bait, then none: the fishing ends.
    wait(&mut s, 6);
    wait(&mut s, 9);
    wait(&mut s, 6);
    assert_eq!(baits(&s), 0);
    wait(&mut s, 9);
    assert_eq!(messages(&s, mark), ["Start Fishing Mode", "Bait Not found"]);
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding);
}

#[tokio::test]
async fn an_angler_that_walks_away_or_leaves_the_stance_catches_nothing() {
    let walk: fn(&mut Services) = |s| s.player_mut().unit.position.x += 100.0;
    let die: fn(&mut Services) =
        |s| s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
    for (what, change) in [("walk", walk), ("die", die)] {
        let mut s = at_the_shore().await;
        let mark = s.mark();
        s.social_rpc(&ask(CATCH));
        assert_eq!(posture(&s), PlayerResHpType::PlayerUserIsFish, "{what}");
        change(&mut s);
        wait(&mut s, 11);
        wait(&mut s, 6);
        assert_eq!(watched(&s, mark), [], "{what}");
        assert_ne!(posture(&s), PlayerResHpType::PlayerUserIsFish, "{what}");
        assert_eq!(baits(&s), 3, "{what}");
    }
}

/// What is tried, the area, the items, a change of the player, and the text.
type RefusalCase = (
    &'static str,
    &'static str,
    Vec<(SlotRef, ItemInstance)>,
    fn(&mut Services),
    &'static str,
);

#[tokio::test]
async fn a_slot_is_refused_with_the_text_of_the_first_check_that_fails() {
    let same: fn(&mut Services) = |_| {};
    let with = |rod: ItemInstance| [(hand(), rod), (inv(0), bait(3))];
    let rod = held(1, ROD, 1);
    let mut broken = rod;
    broken.duration = 0;
    let bare = vec![(inv(0), bait(3))];
    let cases: Vec<RefusalCase> = vec![
        (
            "no such area",
            "FishArea9",
            with(rod).to_vec(),
            same,
            "Error Fishing",
        ),
        ("full", FULL, with(rod).to_vec(), same, "MAX PLAYER SLOT"),
        (
            "mounted",
            CATCH,
            with(rod).to_vec(),
            |s| s.player_mut().activity.mount_item = 7,
            "Player State Failed",
        ),
        (
            "mining",
            CATCH,
            with(rod).to_vec(),
            |s| s.player_mut().activity.posture = PlayerResHpType::PlayerUserIsMining,
            "Player State Not Run",
        ),
        (
            "dead",
            CATCH,
            with(rod).to_vec(),
            |s| s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead,
            "Your character is busy or dead right now. You can't start fishing!",
        ),
        ("no rod", CATCH, bare, same, "Equipment Error"),
        (
            "broken rod",
            CATCH,
            with(broken).to_vec(),
            same,
            "Equipment Error",
        ),
        (
            "rod level",
            CATCH,
            with(held(1, HIGH_ROD, 1)).to_vec(),
            same,
            "Equipment Level Error",
        ),
        (
            "rod item level",
            CATCH,
            with(held(1, STRICT_ROD, 1)).to_vec(),
            same,
            "You can't use your equipment.",
        ),
        (
            "no bait",
            CATCH,
            vec![(hand(), rod)],
            same,
            "Bait not found.",
        ),
        (
            "too far",
            CATCH,
            with(rod).to_vec(),
            |s| s.player_mut().unit.position.y += 800.0,
            "Player FisihingSlot Far",
        ),
    ];
    for (what, area, items, change, text) in cases {
        let mut s = at_the_shore().await;
        s.set_items(&items);
        change(&mut s);
        let mark = s.mark();
        s.social_rpc(&ask(area));
        assert_eq!(messages(&s, mark), [text], "{what}");
        assert_ne!(posture(&s), PlayerResHpType::PlayerUserIsFish, "{what}");
        let is_malformed = what == "no such area";
        assert_eq!(
            s.violations("malformed_packet"),
            f64::from(u8::from(is_malformed)),
            "{what}"
        );
    }
    let mut s = at_the_shore().await;
    let mark = s.mark();
    s.social_rpc(&ask(CATCH));
    s.social_rpc(&ask(CATCH));
    assert_eq!(
        messages(&s, mark),
        ["Start Fishing Mode", "Your progress already activated!"]
    );
}

/// P9-087: an area with its volume (the swept `FishAreaSplineBox`) gives a slot to a player inside it, or whose
/// body touches it (`BODY_MARGIN_CM`, 50 cm), and to nobody further out.
#[tokio::test]
async fn an_area_with_its_volume_takes_the_players_inside_it() {
    for (what, across, text) in [
        ("inside", 300.0, "Start Fishing Mode"),
        ("its body touches it", 440.0, "Start Fishing Mode"),
        ("outside", 470.0, "Player FisihingSlot Far"),
    ] {
        let mut s = at_the_shore().await;
        s.player_mut().unit.position = SHORE + Vec3::new(500.0, across, 0.0);
        let mark = s.mark();
        s.social_rpc(&ask(BOXED));
        assert_eq!(messages(&s, mark), [text], "{what}");
    }
}

/// A player that logs out while its catch waits for the commit stops fishing: no further bait is used.
#[tokio::test]
async fn an_angler_on_its_way_out_stops() {
    let mut s = at_the_shore().await;
    s.social_rpc(&ask(CATCH));
    wait(&mut s, 11);
    wait(&mut s, 6);
    assert!(s.player().has_pending_txn(), "the catch waits");
    let used = 3 - baits(&s);
    assert_eq!(used, 1);
    s.leave(ro_game::instance::LeaveReason::Logout);
    s.h.tick();
    s.h.tick();
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding);
    wait(&mut s, 11);
    assert_eq!(baits(&s), 2, "no bite after the leave");
}

/// While a catch waits for its commit the next pull waits with it.
#[tokio::test]
async fn a_pull_waits_for_the_catch_before_it() {
    let mut s = at_the_shore().await;
    let mark = s.mark();
    s.social_rpc(&ask(CATCH));
    wait(&mut s, 11);
    wait(&mut s, 6);
    assert!(s.player().has_pending_txn(), "the first catch waits");
    wait(&mut s, 9);
    wait(&mut s, 6);
    use MmoFishingState::{FishPull, FishWatch};
    assert_eq!(watched(&s, mark), [FishWatch, FishPull, FishWatch]);
    assert_eq!(s.player().pending_txns().len(), 1);
    loop {
        let job = s.next_job();
        let gives = !rows(&job.record).0.is_empty();
        job.done.send(Ok(())).unwrap();
        if gives {
            break;
        }
    }
    s.h.tick();
    s.h.tick();
    assert_eq!(
        watched(&s, mark),
        [FishWatch, FishPull, FishWatch, FishPull]
    );
}

/// A bonus event for gathering raises the experience of a catch, also beyond the 100 % that end the body's
/// own shares (Phase 7 Task 24).
#[tokio::test]
async fn a_bonus_event_raises_the_experience_of_a_catch() {
    let mut s = at_the_shore().await;
    s.start_bonus(BonusKind::GatheringExperience, 150);
    s.social_rpc(&ask(CATCH));
    wait(&mut s, 11);
    wait(&mut s, 6);
    while let Ok(job) = s.jobs.try_recv() {
        if let PersistJob::ItemTxn(job) = job {
            job.done.send(Ok(())).unwrap();
        }
    }
    s.h.tick();
    let gained = s
        .player()
        .professions
        .get(CraftSytemType::FishCraft)
        .unwrap()
        .experience;
    // 100, the rod's 10 % and the event's 150 %, or twice that on the one roll in 10,001.
    assert!(gained == 260 || gained == 520, "{gained}");
}

/// The rod of [`fishing_rows`]: a wait of 10 s, 25 % speed, 10 % experience, no catch bonus.
fn test_rod() -> FishingRod {
    FishingRod {
        asset: "Rod".to_owned(),
        item: ROD,
        level: 1,
        minimum_wait_s: 10.0,
        maximum_wait_s: 10.0,
        speed_percent: 25.0,
        catch_percent: 0.0,
        experience_percent: 10.0,
    }
}

/// A fish of `catch_percent` that teaches 100.
fn test_fish(catch_percent: f32) -> Fish {
    Fish {
        asset: HERRING_ASSET.to_owned(),
        item: HERRING,
        weight: 5,
        pull_seconds: 5.0,
        catch_percent,
        experience: 100.0,
    }
}

/// The seeds of [`measured`].
const SEEDS: std::ops::Range<u32> = 0..1_000;

/// What the fishing of `s` gives with [`test_rod`] on the stream of each seed: the next wait (seed 7), the
/// experience of a fish that is always caught, and how many seeds catch a fish of 40 %.
fn measured(s: &Services) -> (f64, Vec<i64>, usize) {
    use ro_game::craft::fishing::{catch_experience, is_caught, next_wait_s};
    use ro_game::random_stream::FRandomStream as Stream;
    let (player, content, rod) = (s.player(), s.h.instance.content(), test_rod());
    let wait_s = next_wait_s(player, &rod, content, &mut Stream::with_seed(7));
    let fish = test_fish(100.0);
    let taught = SEEDS
        .map(|seed| {
            catch_experience(player, &rod, &fish, content, &mut Stream::with_seed(seed)).unwrap()
        })
        .collect();
    let rare = test_fish(40.0);
    let caught = SEEDS
        .filter(|seed| is_caught(player, &rod, &rare, content, &mut Stream::with_seed(*seed)))
        .count();
    (wait_s, taught, caught)
}

// covers-skill: buff-194 buff-195 buff-196 buff-206
/// The three fishing foods (Phase 5, after Task 15b): the speed food joins the speed percents (10 s /
/// (1 + 25 % + 75 %) = 5 s), the experience food adds its percent of the fish's (100 + 10 + 50), and the
/// success food adds its percent of the fish's rate (40 + 20 %), each beside what was there. A gathering
/// speed scroll leaves fishing alone.
// covers-skill: buff-194 buff-195 buff-196
#[tokio::test]
async fn the_fishing_foods_speed_up_teach_more_and_catch_more() {
    use ro_game::buff::BuffType;
    use ro_game::random_stream::FRandomStream;

    let mut s = at_the_shore().await;
    let (wait_s, taught, caught) = measured(&s);
    assert_eq!(wait_s, 8.0, "vacuum guard: the rod's 25 %");
    crate::gathering::fed(&mut s, BuffType::GATHERING_SPEED, 100);
    assert_eq!(measured(&s).0, 8.0, "not for fishing");
    crate::gathering::fed(&mut s, BuffType::FISHING_SPEED, 75);
    crate::gathering::fed(&mut s, BuffType::FISHING_EXPERIENCE, 50);
    crate::gathering::fed(&mut s, BuffType::FISHING_SUCCESS, 50);
    let (fed_wait_s, fed_taught, fed_caught) = measured(&s);
    assert_eq!(fed_wait_s, 5.0);
    // The same roll for the double on both sides: 110 or 220 before, 160 or 320 now.
    for ((seed, before), now) in SEEDS.zip(taught).zip(fed_taught) {
        assert!(matches!(before, 110 | 220), "seed {seed}: {before}");
        assert_eq!(now * 110, before * 160, "seed {seed}");
    }
    // The roll of `RandRange(0, 100)` catches at 40 or less before, at 60 or less with the food.
    let between = SEEDS
        .filter(|seed| (41..=60).contains(&FRandomStream::with_seed(*seed).rand_range(0, 100)))
        .count();
    assert!(between > 0 && caught > 0, "vacuum guard");
    assert_eq!(fed_caught, caught + between);
}
