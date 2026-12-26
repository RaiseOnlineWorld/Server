//! The rules of an accept, asked directly: one test per refusal, their official order, and the ways around
//! "a finished quest is not done again" (K228 (1)) that lead through an accept.

use jiff::{SignedDuration, Timestamp};
use ro_content::quest::{EquipmentRequirement, Limits};
use ro_content::{Content, Nation, Quest};
use ro_db::{AccountPremium, OwedPoints, QuestRow};
use ro_game::item::{Container, Inventory, ItemInstance, SlotRef, TxnId};
use ro_game::player::Player;
use ro_game::premium::Premiums;
use ro_game::quest::log::QuestLog;
use ro_game::quest::rules::{
    AcceptPlace, AcceptRefusal, QuestSettings, can_accept, eligible, expires_at,
};
use ro_protocol::enums::EPremiumType;
use ro_util::{ItemId, ItemSerial, QuestHash, QuestId, ZoneId};

use super::*;

const PLACE: AcceptPlace = AcceptPlace {
    npc: GIVER,
    zone: ZoneId(common::DORION),
};
const NOW_S: i64 = 1_796_000_000;

fn now() -> Timestamp {
    Timestamp::from_second(NOW_S).unwrap()
}

fn player() -> Player {
    common::player(&common::warrior_row(), 1)
}

fn ask(player: &Player, quest: QuestId, content: &Content) -> Result<(), AcceptRefusal> {
    ask_at(player, quest, content, now())
}

fn ask_at(
    player: &Player,
    quest: QuestId,
    content: &Content,
    at: Timestamp,
) -> Result<(), AcceptRefusal> {
    let quest = content.quests.quest(quest).unwrap();
    let settings = QuestSettings::default();
    can_accept(player, quest, &PLACE, &content.quests, &settings, at)
}

/// The stored row of a quest finished a minute ago.
fn finished(quest: QuestId, hash: i32, repeatable_at: Option<Timestamp>) -> QuestRow {
    let ago = |minutes| now() - SignedDuration::from_mins(minutes);
    QuestRow {
        quest,
        hash: QuestHash(hash),
        completed: true,
        tasks: [0; 5],
        accepted_at: ago(2),
        completed_at: Some(ago(1)),
        count: 1,
        repeatable_at,
        expires_at: None,
        owed: OwedPoints::default(),
    }
}

/// A player with these rows, as the entry loads them: also what is left after a relog.
fn with_rows(rows: &[QuestRow], content: &Content) -> Player {
    let mut player = player();
    player.quests = QuestLog::from_stored(player.character, rows, &content.quests);
    player
}

/// `change` makes [`WOLVES`] ask for more than the player has.
fn asking(change: impl Fn(&mut Quest)) -> Content {
    let mut quest = hunt(WOLVES);
    change(&mut quest);
    world(vec![quest]).build().unwrap()
}

#[test]
fn a_plain_quest_is_accepted() {
    let content = content();
    for quest in [WOLVES, BEARS, DAILY_BREAD, HOURLY, HURRY, DELIVERY] {
        assert_eq!(ask(&player(), quest, &content), Ok(()), "{quest:?}");
    }
}

#[test]
fn accept_refuses_not_offered() {
    let content = content();
    let refused = Err(AcceptRefusal::NotOffered);
    assert_eq!(ask(&player(), OFF, &content), refused);
    let quest = content.quests.quest(WOLVES).unwrap();
    let settings = QuestSettings::default();
    for place in [
        AcceptPlace {
            npc: OTHER,
            ..PLACE
        },
        AcceptPlace {
            zone: ZoneId(6000),
            ..PLACE
        },
    ] {
        let asked = can_accept(&player(), quest, &place, &content.quests, &settings, now());
        assert_eq!(asked, refused, "{place:?}");
    }
    // A channel of the zone is the zone.
    let channel = AcceptPlace {
        zone: ZoneId(common::DORION + 1),
        ..PLACE
    };
    let asked = can_accept(
        &player(),
        quest,
        &channel,
        &content.quests,
        &settings,
        now(),
    );
    assert_eq!(asked, Ok(()));
}

/// K219 (3): a row of the server's own table takes the offer away, whatever the registration says.
#[test]
fn a_switched_off_quest_is_refused() {
    let content = world(vec![hunt(WOLVES), hunt(BEARS)])
        .quest_switch(ro_content::quest::QuestSwitch {
            quest: WOLVES,
            kind: RegistrationType::Start,
            npc: Some(GIVER),
            zone: ZoneBase(common::DORION),
            is_offered: false,
        })
        .build()
        .unwrap();
    assert_eq!(
        ask(&player(), WOLVES, &content),
        Err(AcceptRefusal::NotOffered)
    );
    assert_eq!(ask(&player(), BEARS, &content), Ok(()));
}

#[test]
fn accept_refuses_nation() {
    let of = |nation| asking(move |quest| quest.nation = nation);
    let player = player();
    assert_eq!(player.nation, Nation::Karus);
    assert_eq!(
        ask(&player, WOLVES, &of(Nation::Elmorad)),
        Err(AcceptRefusal::Nation)
    );
    assert_eq!(ask(&player, WOLVES, &of(Nation::Karus)), Ok(()));
}

/// Both ends of each range are inside it, 0 is no limit.
#[test]
fn accept_refuses_what_lies_outside_the_limits() {
    let mut player = player();
    player.level = 40;
    player.derived.gear.gear_score = 40;
    player.action_points = 40;
    player.loyalty_monthly = 40;
    for (minimum, maximum, fits) in [
        (40, 40, true),
        (0, 0, true),
        (0, 40, true),
        (41, 0, false),
        (0, 39, false),
    ] {
        let limits = Limits::from_stored(minimum, maximum);
        let monthly = Limits::from_stored(i64::from(minimum), i64::from(maximum));
        let cases: [(Content, AcceptRefusal); 4] = [
            (
                asking(|quest| quest.conditions.level = limits),
                AcceptRefusal::Level,
            ),
            (
                asking(|quest| quest.conditions.gear_score = limits),
                AcceptRefusal::GearScore,
            ),
            (
                asking(|quest| quest.conditions.action_points = limits),
                AcceptRefusal::ActionPoints,
            ),
            (
                asking(|quest| quest.conditions.monthly_battle_points = monthly),
                AcceptRefusal::MonthlyBattlePoints,
            ),
        ];
        for (content, refusal) in cases {
            let expected = if fits { Ok(()) } else { Err(refusal) };
            assert_eq!(
                ask(&player, WOLVES, &content),
                expected,
                "{minimum} to {maximum}"
            );
        }
    }
}

/// Any one of the premiums is enough, and it has to be the active one.
#[test]
fn accept_refuses_premium() {
    let content = asking(|quest| {
        quest.conditions.premiums = vec![EPremiumType::FarmPremium, EPremiumType::XpPremium];
    });
    let premium = |kind: EPremiumType, is_active| AccountPremium {
        premium_type: i16::from(u8::from(kind)),
        active_server: 0,
        expires_at: now() + SignedDuration::from_hours(24),
        is_active,
    };
    let mut player = player();
    assert_eq!(
        ask(&player, WOLVES, &content),
        Err(AcceptRefusal::Premium),
        "none at all"
    );
    for (rows, fits) in [
        (vec![premium(EPremiumType::XpPremium, true)], true),
        (vec![premium(EPremiumType::ElitePremium, true)], false),
        (
            vec![
                premium(EPremiumType::ElitePremium, true),
                premium(EPremiumType::XpPremium, false),
            ],
            false,
        ),
    ] {
        player.premiums = Premiums::from_stored(
            &rows,
            NOW_S,
            ro_game::server_number::ServerNumber::DEVELOPMENT,
        );
        assert_eq!(ask(&player, WOLVES, &content).is_ok(), fits, "{rows:?}");
    }
}

/// Every requirement must be met, each by any of its pieces, worn in the slot it names.
#[test]
fn accept_refuses_equipment() {
    const SLOT: u8 = 21;
    let (hat, mask, ring) = (
        ItemId(620_012_034),
        ItemId(620_012_035),
        ItemId(620_012_036),
    );
    let quest = hunt(WOLVES);
    let quest = Quest {
        conditions: ro_content::quest::QuestConditions {
            equipment: vec![
                EquipmentRequirement {
                    any_of: vec![(SLOT, hat), (SLOT, mask)],
                },
                EquipmentRequirement {
                    any_of: vec![(SLOT + 1, ring)],
                },
            ],
            ..quest.conditions.clone()
        },
        ..quest
    };
    let worn = |items: &[(Container, u8, ItemId)]| {
        let mut inventory = Inventory::new();
        for (serial, (container, slot, item)) in (1..).zip(items) {
            let at = SlotRef::new(*container, u16::from(*slot)).unwrap();
            let held = ItemInstance::plain(ItemSerial(serial), *item, 1, 7);
            inventory.place(at, held, false).unwrap();
        }
        let mut player = player();
        player.inventory = inventory;
        eligible(&player, &quest)
    };
    let gear = Container::Equipment;
    let refused = Err(AcceptRefusal::Equipment);
    assert_eq!(worn(&[(gear, SLOT, mask), (gear, SLOT + 1, ring)]), Ok(()));
    assert_eq!(worn(&[(gear, SLOT, mask)]), refused, "one of two");
    assert_eq!(worn(&[(gear, SLOT + 1, hat), (gear, SLOT, ring)]), refused);
    let carried = [(Container::Inventory, SLOT, mask), (gear, SLOT + 1, ring)];
    assert_eq!(worn(&carried), refused, "carried is not worn");
}

#[test]
fn accept_refuses_already_accepted() {
    let content = content();
    let of = |id| content.quests.quest(id).unwrap();
    let refused = Err(AcceptRefusal::AlreadyAccepted);
    let mut player = player();
    player.quests.accept(of(WOLVES), now(), None).unwrap();
    // The quest itself, and the one of the same name.
    assert_eq!(ask(&player, WOLVES, &content), refused);
    assert_eq!(ask(&player, WOLVES_AGAIN, &content), refused);
    // The friend hash, and an accept that waits for its commit (Task 9b).
    player.quests.hold_accept(of(BEARS), TxnId(5)).unwrap();
    assert_eq!(ask(&player, BEARS, &content), refused);
    assert_eq!(ask(&player, BEARS_OF_THE_OTHERS, &content), refused);
    assert_eq!(ask(&player, HURRY, &content), Ok(()), "vacuum guard");
}

/// The lock looks for the hash of the previous quest and ignores its repeat time.
#[test]
fn accept_refuses_previous_not_finished() {
    let content = content();
    let refused = Err(AcceptRefusal::PreviousNotFinished);
    let mut player = player();
    assert_eq!(ask(&player, NEXT, &content), refused);
    let wolves = content.quests.quest(WOLVES).unwrap();
    player.quests.accept(wolves, now(), None).unwrap();
    assert_eq!(ask(&player, NEXT, &content), refused, "accepted only");
    // The copy with the same hash counts, one with another hash does not.
    for (row, expected) in [
        (finished(WOLVES, 1, None), Ok(())),
        (finished(WOLVES_AGAIN, 1, None), Ok(())),
        (finished(BEARS, 2, None), refused),
    ] {
        assert_eq!(ask(&with_rows(&[row], &content), NEXT, &content), expected);
    }
    // A previous quest that never was an asset: nobody can have finished it.
    let unknown = asking(|quest| {
        quest.previous = Some(ro_content::quest::PreviousQuest {
            quest: BEARS,
            hash: None,
        });
    });
    assert_eq!(ask(&self::player(), WOLVES, &unknown), refused);
}

/// K228 (1): every quest whose data does not let it come again stays finished, by its number and after a
/// relog, however long ago it was.
#[test]
fn a_finished_quest_cannot_be_taken_again() {
    let content = content();
    let much_later = now() + SignedDuration::from_hours(24 * 365);
    let mut checked = 0;
    for quest in content.quests.iter() {
        let once = !quest.is_repeatable && quest.repeat_hours.is_none();
        if !once || quest.previous.is_some() || quest.ends_at_other_npc || quest.id == OFF {
            continue;
        }
        let player = with_rows(&[finished(quest.id, quest.hash.0, None)], &content);
        for at in [now(), much_later] {
            let asked = ask_at(&player, quest.id, &content, at);
            assert_eq!(asked, Err(AcceptRefusal::Finished), "{:?}", quest.id);
        }
        checked += 1;
    }
    assert_eq!(checked, 5, "vacuum guard");
}

/// A quest finished under the name or the friend hash of another one blocks that one too.
#[test]
fn a_finished_quest_of_the_same_hash_blocks() {
    let content = content();
    let refused = Err(AcceptRefusal::Finished);
    let wolves = with_rows(&[finished(WOLVES_AGAIN, 1, None)], &content);
    assert_eq!(ask(&wolves, WOLVES, &content), refused);
    assert_eq!(ask(&wolves, BEARS, &content), Ok(()), "vacuum guard");
    // A quest this build does not have any more counts by its stored hash.
    let removed = with_rows(&[finished(QuestId(99), 1, None)], &content);
    assert_eq!(ask(&removed, WOLVES, &content), refused);
}

/// The copy of the other nation has the same hash, or names it as its friend.
#[test]
fn the_other_nations_copy_counts_as_finished() {
    let content = content();
    let player = with_rows(&[finished(BEARS, 2, None)], &content);
    assert_eq!(
        ask(&player, BEARS_OF_THE_OTHERS, &content),
        Err(AcceptRefusal::Finished)
    );
}

/// A patch gave the quest another hash: the stored one and today's both count.
#[test]
fn a_changed_hash_keeps_the_quest_finished() {
    let content = content();
    let player = with_rows(&[finished(WOLVES, 77, None)], &content);
    for quest in [WOLVES, WOLVES_AGAIN] {
        assert_eq!(
            ask(&player, quest, &content),
            Err(AcceptRefusal::Finished),
            "{quest:?}"
        );
    }
}

/// `repeat_hours`: from the stored moment on, not a second earlier. Without a stored moment waiting does
/// not help, and a repeatable quest does not wait.
#[test]
fn a_quest_with_a_repeat_time_comes_again_when_it_has_passed() {
    let content = content();
    let due = now() + SignedDuration::from_hours(i64::from(HOURS));
    let player = with_rows(&[finished(HOURLY, 5, Some(due))], &content);
    let refused = Err(AcceptRefusal::Finished);
    assert_eq!(ask(&player, HOURLY, &content), refused);
    let just_before = due - SignedDuration::from_secs(1);
    assert_eq!(ask_at(&player, HOURLY, &content, just_before), refused);
    assert_eq!(ask_at(&player, HOURLY, &content, due), Ok(()));
    let undated = with_rows(&[finished(HOURLY, 5, None)], &content);
    assert_eq!(ask_at(&undated, HOURLY, &content, due), refused);
    let bread = with_rows(&[finished(DAILY_BREAD, 4, None)], &content);
    assert_eq!(ask(&bread, DAILY_BREAD, &content), Ok(()));
    // The time in the row of a quest whose data has no repetition opens nothing.
    let once = with_rows(&[finished(WOLVES, 1, Some(now()))], &content);
    assert_eq!(ask_at(&once, WOLVES, &content, due), refused);
}

/// Accepts that wait for their commit take a place too.
#[test]
fn the_limit_setting_holds() {
    let content = content();
    let of = |id| content.quests.quest(id).unwrap();
    let mut player = player();
    player.quests.accept(of(WOLVES), now(), None).unwrap();
    player.quests.hold_accept(of(BEARS), TxnId(5)).unwrap();
    for (maximum_accepted, expected) in [(2, Err(AcceptRefusal::ListFull)), (3, Ok(()))] {
        let settings = QuestSettings {
            maximum_accepted,
            ..QuestSettings::default()
        };
        let asked = can_accept(
            &player,
            of(HURRY),
            &PLACE,
            &content.quests,
            &settings,
            now(),
        );
        assert_eq!(asked, expected, "{maximum_accepted}");
    }
    assert_eq!(QuestSettings::default().maximum_accepted, 5);
}

#[test]
fn accept_refuses_disabled() {
    let content = world(vec![hunt(WOLVES), hunt(BEARS)])
        .quest_disabled_hash(QuestHash(WOLVES.0))
        .build()
        .unwrap();
    assert_eq!(
        ask(&player(), WOLVES, &content),
        Err(AcceptRefusal::Disabled)
    );
    assert_eq!(ask(&player(), BEARS, &content), Ok(()));
}

/// One quest against which everything speaks: each refusal is taken away in turn, and the next one shows.
#[test]
fn the_order_of_the_checks_is_the_official_one() {
    let build = |fixed: usize| {
        let mut quest = hunt(BEARS);
        if fixed < 2 {
            quest.nation = Nation::Elmorad;
        }
        if fixed < 3 {
            quest.conditions.level = Limits::from_stored(80, 0);
        }
        if fixed < 5 {
            quest.previous = Some(ro_content::quest::PreviousQuest {
                quest: WOLVES,
                hash: Some(QuestHash(WOLVES.0)),
            });
        }
        world(vec![hunt(WOLVES), quest])
            .quest_disabled_hash(QuestHash(BEARS.0))
            .build()
            .unwrap()
    };
    let expected = [
        AcceptRefusal::NotOffered,
        AcceptRefusal::Nation,
        AcceptRefusal::Level,
        AcceptRefusal::AlreadyAccepted,
        AcceptRefusal::PreviousNotFinished,
        AcceptRefusal::Finished,
        AcceptRefusal::ListFull,
        AcceptRefusal::Disabled,
    ];
    for (fixed, refusal) in expected.into_iter().enumerate() {
        let content = build(fixed);
        let quest = content.quests.quest(BEARS).unwrap();
        let mut player = player();
        player.level = 40;
        if fixed < 6 {
            player = with_rows(&[finished(BEARS, 2, None)], &content);
            player.level = 40;
        }
        if fixed < 4 {
            player.quests.accept(quest, now(), None).unwrap();
        }
        let settings = QuestSettings {
            maximum_accepted: if fixed < 7 { 0 } else { 5 },
            ..QuestSettings::default()
        };
        let place = AcceptPlace {
            npc: if fixed < 1 { OTHER } else { GIVER },
            ..PLACE
        };
        let asked = can_accept(&player, quest, &place, &content.quests, &settings, now());
        assert_eq!(asked, Err(refusal), "step {fixed}");
    }
}

#[test]
fn a_time_limit_beyond_the_calendar_is_its_end() {
    let mut quest = hunt(HURRY);
    assert_eq!(expires_at(&quest, now()), None);
    quest.expiration_minutes = Some(MINUTES);
    let limit = SignedDuration::from_hours(4);
    assert_eq!(expires_at(&quest, now()), Some(now() + limit));
    quest.expiration_minutes = Some(u32::MAX);
    assert_eq!(expires_at(&quest, now()), Some(Timestamp::MAX));
}
