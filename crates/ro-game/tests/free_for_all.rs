//! The player that plays a prepared character (Phase 7 Task 17, `event::free_for_all::character_swap`):
//! everything of the player's own character is gone from it but who it is, and its items are new.
//! That nothing of the stay is saved is `save.rs` (`save/detached.rs`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;
#[path = "common/item_rows.rs"]
mod item_rows;
#[path = "common/prepared.rs"]
mod prepared;

use std::collections::BTreeSet;

use ro_content::deathmatch::PreparedCharacter;
use ro_content::{Content, MagicId, Nation, PlayerClass, Race};
use ro_game::event::free_for_all::character_swap::{Offer, Sex, SwapError, room_player};
use ro_game::item::{Container, CountingSerials, SlotRef};
use ro_game::player::{Player, SkillShortcut, Stats};
use ro_protocol::enums::ERuinType;
use ro_util::{Exp, Gold, ItemId};

use common::{MAGIC_IDS, SPRINT};

const SWORD: i32 = 110_010_041;
const POTION: i32 = 389_020_000;
/// A skill of the mage's class.
const MAGE_SKILL: i32 = 30_326_686;

fn content() -> Content {
    let (mut mage_base, mage_rows) = common::speed_buff(MAGE_SKILL, 10, 150);
    mage_base.class = Some(PlayerClass::Archmage);
    common::content_builder(common::dorion())
        .item(item_rows::plain_item(SWORD))
        .item(ro_content::Item {
            countable: 1,
            ..item_rows::plain_item(POTION)
        })
        .magic_def(mage_base, mage_rows)
        .deathmatch_character(prepared::warrior(
            SWORD,
            &[(POTION, 0, 500), (POTION, 3, 9999)],
            &[SPRINT, MAGE_SKILL, 1],
        ))
        .deathmatch_character(prepared::mage(&[SPRINT, MAGE_SKILL]))
        .build()
        .unwrap()
}

fn character(content: &Content, job: i32) -> &PreparedCharacter {
    Offer::deathmatch(85)
        .unwrap()
        .character(&content.deathmatch, job)
        .unwrap()
}

/// A character with something of its own in every purse and list.
fn own() -> Player {
    let mut own = common::player(&common::warrior_row(), 1);
    own.level = 82;
    own.exp = Exp(5_532_899_200);
    own.gold = Gold(1_000_000);
    own.bank_money = Gold(77);
    own.action_points = 900;
    own.loyalty = 12_000;
    own.stat_points = 3;
    own.channel = 4;
    own.unit.position.x += 0.5;
    own.skill_bar = vec![SkillShortcut {
        column: 2,
        slot: 2,
        fill: [0, 0],
        skill: MAGIC_IDS[0],
    }];
    own
}

#[test]
fn the_room_character_has_nothing_of_the_own_one() {
    let content = content();
    let own = own();
    let warrior = character(&content, prepared::WARRIOR);
    let mut serials = CountingSerials::starting_at(5000);
    let player = room_player(&own, warrior, Sex::Male, &mut serials, &content).unwrap();

    assert!(player.is_detached() && !own.is_detached());
    // The prepared one.
    assert_eq!((player.level, player.awake_level), (85, 10));
    assert_eq!(
        player.stats,
        Stats {
            strength: 255,
            stamina: 197,
            dexterity: 60,
            intelligence: 50,
            charisma: 40,
        }
    );
    assert_eq!(player.skill_points, [0, 0, 0, 0, 0, 85, 50, 0, 17, 0, 0]);
    assert_eq!((player.exp, player.stat_points), (Exp(0), 0));
    assert_eq!(player.unit.health, player.unit.max_health);
    assert!(player.unit.max_health > own.unit.max_health);
    // Nothing to spend.
    assert_eq!((player.gold, player.bank_money), (Gold(0), Gold(0)));
    assert_eq!(player.action_points, 0);
    // Who it is and where it stands.
    assert_eq!(
        (player.character, player.account),
        (own.character, own.account)
    );
    assert_eq!((&player.name, player.nation), (&own.name, own.nation));
    assert_eq!((player.actor_id, player.channel), (own.actor_id, 4));
    assert_eq!(player.unit.position, own.unit.position);
    assert_eq!(player.loyalty, 12_000);
}

#[test]
fn the_items_are_new_ones() {
    let content = content();
    let mut serials = CountingSerials::starting_at(5000);
    let warrior = character(&content, prepared::WARRIOR);
    let first = room_player(&own(), warrior, Sex::Male, &mut serials, &content).unwrap();
    // Chosen again, from the character it played: full stacks and again other serials.
    let second = room_player(&first, warrior, Sex::Male, &mut serials, &content).unwrap();
    let mut seen = BTreeSet::new();
    for player in [&first, &second] {
        let potions = player
            .inventory
            .get(SlotRef::new(Container::Inventory, 3).unwrap())
            .unwrap();
        assert_eq!((potions.item, potions.amount), (ItemId(POTION), 9999));
        let sword = player
            .inventory
            .get(SlotRef::new(Container::Equipment, 6).unwrap())
            .unwrap();
        assert_eq!(sword.item, ItemId(SWORD));
        assert_eq!(
            (sword.runes[0].kind, sword.runes[0].value),
            (ERuinType::Strstat, 4)
        );
        seen.extend(player.inventory.all().map(|entry| entry.item.serial.0));
    }
    assert_eq!(seen, (5000..5006).collect());
}

/// The client's rows hold bars of other classes: a skill the character cannot use gets no place, nor does
/// one no content knows (1). The tests' Sprint is a warrior's skill (`common::speed_buff`), so the mage's
/// bar keeps only its own skill.
#[test]
fn the_bar_keeps_what_the_class_can_use() {
    let content = content();
    let skills = |job| -> Vec<MagicId> {
        let mut serials = CountingSerials::default();
        let prepared = character(&content, job);
        room_player(&own(), prepared, Sex::Male, &mut serials, &content)
            .unwrap()
            .skill_bar
            .iter()
            .map(|place| MagicId(place.skill))
            .collect()
    };
    assert_eq!(skills(prepared::WARRIOR), [MagicId(SPRINT)]);
    assert_eq!(skills(prepared::MAGE), [MagicId(MAGE_SKILL)]);
}

#[test]
fn class_and_race_follow_the_choice() {
    let content = content();
    let mut serials = CountingSerials::default();
    let own = own();
    let mage = character(&content, prepared::MAGE);
    let player = room_player(&own, mage, Sex::Male, &mut serials, &content).unwrap();
    assert_eq!(
        (player.class, player.race, player.nation),
        (PlayerClass::Archmage, Race::OrcMageMale, Nation::Karus)
    );
    // The test content has no woman and only one nation.
    let refused = room_player(&own, mage, Sex::Female, &mut serials, &content);
    assert!(matches!(refused, Err(SwapError::NoIdentity { .. })));
    let mut other = own.clone();
    other.nation = Nation::Elmorad;
    let refused = room_player(&other, mage, Sex::Male, &mut serials, &content);
    assert!(matches!(refused, Err(SwapError::NoIdentity { .. })));
}

/// The load resets points that do not add up; a prepared character must not come out without them.
#[test]
fn points_that_do_not_add_up_are_refused() {
    let content = content();
    let mut broken = character(&content, prepared::WARRIOR).clone();
    broken.strength -= 1;
    let mut serials = CountingSerials::default();
    assert_eq!(
        room_player(&own(), &broken, Sex::Male, &mut serials, &content),
        Err(SwapError::Points)
    );
}

#[test]
fn each_room_offers_its_own_set() {
    let set = |level| Offer::deathmatch(level).map(|offer| offer.set);
    assert_eq!([set(85), set(65), set(70)], [Some(1), Some(2), None]);
    assert_eq!(Offer::snowball(), Offer { set: 3, level: 85 });
    let content = content();
    let jobs = |offer: Offer| {
        offer
            .character(&content.deathmatch, prepared::WARRIOR)
            .is_some()
    };
    assert!(jobs(Offer { set: 1, level: 85 }));
    assert!(!jobs(Offer { set: 2, level: 65 }));
    assert!(!jobs(Offer::snowball()));
}
