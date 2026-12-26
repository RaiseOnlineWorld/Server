//! New content in the middle of a fight (Phase 8 Task 22, `instance/content.rs`).

use ro_content::{Content, ContentHandle};
use ro_game::unit::PlayerId;

use super::item_rows::{club, equip_at, instance};
use super::world::*;

const CLUB: i32 = 140_010_041;
const FULL: i32 = 200_000;

/// A monster of `max_health` HP and a club of `damage`.
fn rows(max_health: i32, damage: i32) -> ro_content::test_support::ContentBuilder {
    content(max_health).item_def(club(CLUB, damage, 100, 0))
}

/// The world whose player 1 holds the club of `damage`, and the handle its instance follows.
fn armed(damage: i32) -> (World, PlayerId, ContentHandle) {
    let mut w = World::new(rows(FULL, damage), 7);
    let p = w.add_player(1, 300.0);
    let content = rows(FULL, damage).build().unwrap();
    let player = w.instance.player_mut(p).unwrap();
    // The right hand.
    let hand = equip_at(6);
    let held = instance(1, &club(CLUB, damage, 100, 0), 10_000);
    player.inventory.place(hand, held, false).unwrap();
    player.refresh_stats(&content, 0).unwrap();
    let handle = ContentHandle::new(content);
    w.instance.follow_content(handle.clone());
    w.step();
    (w, p, handle)
}

/// The HP the monster loses to the next blow that lands.
fn next_blow(w: &mut World) -> i32 {
    let before = w.monster().unit.health;
    for _ in 0..10 {
        w.attack(1);
        w.step();
        let lost = before - w.monster().unit.health;
        if lost > 0 {
            return lost;
        }
        w.run(UNARMED);
    }
    panic!("no swing landed in 10");
}

/// The club becomes a hundred times as strong, the monster loses its HP row's value: what landed stays, the
/// body keeps its maximum, and the next blow counts with the new club.
#[test]
fn a_fight_goes_on_with_the_new_rows() {
    let (mut w, p, handle) = armed(20);
    let weak = next_blow(&mut w);
    let health = w.monster().unit.health;
    let max_hp = w.instance.player(p).unwrap().player.unit.max_health;
    let new: Content = rows(1_000, 2_000).build().unwrap();
    let mut expected = w.instance.player(p).unwrap().player.clone();
    expected.refresh_stats(&new, 0).unwrap();
    handle.replace(new).unwrap();
    w.run(UNARMED);

    let player = &w.instance.player(p).unwrap().player;
    assert_eq!(player.combat, expected.combat, "counted again");
    assert_eq!(
        player.unit.max_health, max_hp,
        "the club's HP did not change"
    );
    let monster = &w.monster().unit;
    assert_eq!((monster.health, monster.max_health), (health, FULL));

    let strong = next_blow(&mut w);
    assert!(strong > 10 * weak, "{weak} before, {strong} after");
}

/// A reload that changes no value changes nobody, and a refused one never reaches the instance.
#[test]
fn an_equal_or_refused_content_changes_nothing() {
    let (mut w, p, handle) = armed(20);
    let before = w.instance.player(p).unwrap().player.clone();
    handle.replace(rows(FULL, 20).build().unwrap()).unwrap();
    w.step();
    assert_eq!(w.instance.player(p).unwrap().player.combat, before.combat);
    let without_the_club = content(FULL).build().unwrap();
    assert!(handle.replace(without_the_club).is_err());
    w.step();
    assert!(
        w.instance
            .content()
            .items
            .get(ro_util::ItemId(CLUB))
            .is_some()
    );
    assert_eq!(w.instance.player(p).unwrap().player.combat, before.combat);
}
