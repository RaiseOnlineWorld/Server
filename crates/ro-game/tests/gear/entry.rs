//! The recalc at the entry (Phase 4 Task 12, review I-3, M-3, M-4): it runs with the clock, gives the HP
//! of expired gear back with the saved buffs, and never refuses a login for an overflow.

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use ro_content::{Content, ItemDef};
use ro_db::{CharacterItem, ItemRune, SavedSkill, StartGrant, StartItem};
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::player::Player;
use ro_game::unit::ActorId;
use ro_protocol::enums::ERuinType;
use ro_util::Clock;

use crate::item_rows::armour;
use crate::zone_join::{login_stored, zone_with_player_using};
use crate::{Setup, common, rune, socketed};

const CAP: i32 = 1;
const VEST: i32 = 2;
/// 2026-12-20, in milliseconds.
const START_MS: i64 = 1_797_000_000_000;

fn item(id: i32, slot_code: i32, health: i32) -> ItemDef {
    let mut def = armour(id, slot_code, 0);
    def.item.maximum_health_bonus = health;
    def
}

fn content() -> Content {
    common::content_builder(common::dorion())
        .item_def(item(CAP, 7, 400))
        .item_def(item(VEST, 5, 70))
        .build()
        .unwrap()
}

/// A character that was away for three hours enters without the cap that ended after two, and knows
/// when its vest ends.
#[tokio::test]
async fn gear_that_expired_offline_gives_nothing_at_the_entry() {
    let shared = Arc::new(content());
    let (persist, mut jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let mut zone = zone_with_player_using(
        crate::remote::empty_setup(),
        4096,
        START_MS,
        None,
        move |deps| {
            deps.session.content = shared;
            deps.persist = persist;
        },
    )
    .await;
    let worn = |serial, item_id, slot_number, hours| StartItem {
        serial,
        item_id,
        container: 3,
        slot_number,
        amount: 1,
        duration: 100,
        item_flag: 0,
        expiration_hours: Some(hours),
    };
    let start = StartGrant {
        items: vec![worn(1, CAP, 1, 2), worn(2, VEST, 4, 5)],
        ..StartGrant::default()
    };
    let away = Duration::from_secs(3 * 3600);
    let character = login_stored(&mut zone, "returning", start, away)
        .await
        .character;
    let bare = common::player(&common::warrior_row(), 1).unit.max_health;
    let id = zone.instance.player_id(character).unwrap();
    let player = &zone.instance.player(id).unwrap().player;
    assert_eq!(player.inventory.len(), 2, "vacuum guard: both are worn");
    assert_eq!(player.unit.max_health, bare + 70);
    let start_s = START_MS / 1000;
    assert!(!player.gear_expired(start_s + 5 * 3600 - 1));
    assert!(player.gear_expired(start_s + 5 * 3600), "the vest's end");
    // Before the UDP join is written the client could not hear a removal (its pawn does not exist):
    // the cap stays, worth nothing, until the sweep after the join (K191).
    for _ in 0..5 {
        zone.clock.advance(Duration::from_secs(1));
        zone.instance.tick(zone.clock.now());
    }
    while let Ok(job) = jobs.try_recv() {
        assert!(
            !matches!(job, PersistJob::ItemTxn(_)),
            "no removal before the join"
        );
    }
}

/// M-4: a character with a saved buff whose HP counted on expired gear: the HP the entry takes off waits
/// with the buff, so a save before the replay writes the stored HP back.
#[test]
fn the_hp_of_expired_gear_waits_with_the_saved_buffs() {
    let now = START_MS / 1000;
    let at = |s: i64| Timestamp::from_second(s).unwrap();
    let mut row = common::warrior_row();
    let bare = common::player(&row, 1).unit.max_health;
    row.health = bare + 300;
    row.logged_out_at = Some(at(now - 100));
    let mut entry = common::entry(1, ActorId::new(9000).unwrap());
    entry.saved_skills = vec![SavedSkill {
        magic_id: 1,
        expires_at: at(now + 500),
    }];
    entry.items = vec![CharacterItem {
        serial: 1,
        item_id: CAP,
        container: 3,
        slot_number: 1,
        amount: 1,
        duration: 100,
        remaining_rental_time: 0,
        expires_at: Some(at(now - 50)),
        item_flag: 0,
        is_test_shop_item: false,
        runes: [ItemRune::default(); 4],
    }];
    let content = content();
    let mut player = Player::from_row(&row, entry, &content).unwrap();
    player.recalc_at_entry(&content, now).unwrap();
    assert!(!player.restore.is_empty(), "vacuum guard: a buff waits");
    assert_eq!((player.unit.max_health, player.unit.health), (bare, bare));
    assert_eq!(player.saved_health(), bare + 300);
}

/// RE-12: the cap of maximum HP follows the account's authority, at the load and at every later recalc.
#[test]
fn only_a_full_gm_has_more_than_sixteen_thousand_hp() {
    let mut bulk = item(CAP, 7, 20_000);
    bulk.item.maximum_health_bonus = 20_000;
    let content = common::content_builder(common::dorion())
        .item_def(bulk)
        .build()
        .unwrap();
    let row = common::warrior_row();
    let bare = common::player(&row, 1).unit.max_health;
    for (authority, expected) in [(0, bare + 20_000), (1, 16_000), (250, 16_000)] {
        let mut entry = common::entry(authority, ActorId::new(9000).unwrap());
        entry.items = vec![CharacterItem {
            serial: 1,
            item_id: CAP,
            container: 3,
            slot_number: 1,
            amount: 1,
            duration: 100,
            remaining_rental_time: 0,
            expires_at: None,
            item_flag: 0,
            is_test_shop_item: false,
            runes: [ItemRune::default(); 4],
        }];
        let mut player = Player::from_row(&row, entry, &content).unwrap();
        assert_eq!(player.unit.max_health, expected, "load, {authority}");
        player.refresh_stats(&content, 0).unwrap();
        assert_eq!(player.unit.max_health, expected, "recalc, {authority}");
    }
}

/// M-3: sums outside 32 bits stop at the bound instead of refusing the recalc, which names the first.
#[test]
fn an_overflow_saturates_and_is_reported() {
    let setup = Setup::new();
    let cap = armour(CAP, 7, 5);
    let huge = rune(ERuinType::Hpbonus, i32::MAX);
    let d = setup.derive(&[(1, &cap, socketed(&cap, &[huge, huge]))]);
    assert_eq!((d.item_max_health, d.max_health), (i32::MAX, 16_000));
    assert_eq!(d.item_ac, 5, "the other totals are untouched");
    assert_eq!(d.saturated, Some("rune_bonus"));
    let lost = rune(ERuinType::Strstat, i32::MIN);
    let d = setup.derive(&[(1, &cap, socketed(&cap, &[lost, lost]))]);
    assert_eq!(d.item_stats.strength, i32::MIN);
    let fine = setup.derive(&[(1, &cap, socketed(&cap, &[]))]);
    assert_eq!(fine.saturated, None);
}

/// M-3 on the wire: a character that wears damaged items still enters; its login burst is written.
#[tokio::test]
async fn damaged_items_do_not_refuse_the_login() {
    let damaged = |id, slot_code| {
        let mut def = item(id, slot_code, i32::MAX);
        def.item.strength_bonus = i32::MIN;
        def.item.maximum_mana_bonus = i32::MIN;
        def.item.defense = i32::MAX;
        def
    };
    let content = common::content_builder(common::dorion())
        .item_def(damaged(CAP, 7))
        .item_def(damaged(VEST, 5))
        .build()
        .unwrap();
    let shared = Arc::new(content);
    let mut zone = zone_with_player_using(
        crate::remote::empty_setup(),
        4096,
        START_MS,
        None,
        move |deps| deps.session.content = shared,
    )
    .await;
    let worn = |serial, item_id, slot_number| StartItem {
        serial,
        item_id,
        container: 3,
        slot_number,
        amount: 1,
        duration: 100,
        item_flag: 0,
        expiration_hours: None,
    };
    let start = StartGrant {
        items: vec![worn(1, CAP, 1), worn(2, VEST, 4)],
        ..StartGrant::default()
    };
    // The helper asserts that the player is in and reads the whole burst.
    let character = login_stored(&mut zone, "damaged", start, Duration::ZERO)
        .await
        .character;
    let id = zone.instance.player_id(character).unwrap();
    let player = &zone.instance.player(id).unwrap().player;
    assert_eq!(player.derived.saturated, Some("item_max_hp"));
    assert_eq!(player.unit.max_health, 16_000, "the cap of the body");
    assert_eq!((player.unit.max_mana, player.weight.maximum), (0, 0));
}
