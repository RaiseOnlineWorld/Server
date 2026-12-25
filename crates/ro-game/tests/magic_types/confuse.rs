//! K318 group 2, `Confuse` (`BuffType` 215): "Confuses the enemy. Shuffles the target's skillbar for 2s."
//! The shuffle is the client's own on the buff record s2c 0x23 (`docs/phase-4/re-sk-native-impls.md`,
//! SK-4: not a server body), so what the server does is land the entry on the enemy for the row's two
//! seconds and charge the cast (`guessed` that nothing more is the server's). The row is that of build
//! 2026-12-04 (30161350: `Duration` 2, `AC` 100, `MaxMPPct` 100, `AvoidRate` 35; `Msp` 150, `Moral` 7,
//! `SuccessRate` 0); the class, the item (`Phantom Elixir`) and the cooldown are not the point and are
//! taken off.

use std::time::Duration;

use ro_game::buff::BuffType;
use ro_game::unit::UnitRef;
use ro_protocol::enums::SkillMoral;

use crate::class_buffs::cast_at;
use crate::harness::Types;
use crate::mage_priest::{buff_row, free};
use crate::rows::Skill;

const CONFUSE: i32 = 30_161_350;
const KIND: BuffType = BuffType(215);

fn confuse() -> Skill {
    (
        free(CONFUSE, 150, SkillMoral::MoralEnemy, (4, 0), 0),
        vec![buff_row(CONFUSE, 215, |r| {
            r.duration_seconds = 2;
            r.defense = 100;
        })],
    )
}

/// The entry lands on the enemy as a debuff for two seconds, the caster pays its 150 MP, and the entry ends
/// after the two seconds.
// covers-skill: buff-215
#[test]
fn confuse_lands_on_an_enemy_player_for_two_seconds() {
    let mut t = Types::new(vec![confuse()], None);
    let enemy = t.enemy(9, 400.0);
    let target = UnitRef::Player(enemy);
    let mana = t.me().mana;
    cast_at(&mut t, CONFUSE, enemy);
    let held = *t
        .unit(target)
        .buffs
        .get(KIND)
        .expect("the confusion runs on the enemy");
    assert!(held.debuff, "a debuff");
    assert_eq!(held.ends_at - t.now(), Duration::from_secs(2));
    assert_eq!(t.me().mana, mana - 150, "the cast is charged");
    t.w.run(Duration::from_millis(2100));
    assert!(t.unit(target).buffs.get(KIND).is_none(), "over after 2 s");
}
