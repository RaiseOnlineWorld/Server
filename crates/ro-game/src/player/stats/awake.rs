//! Step 8 of the recalc: the awake-level bonuses (`0x145777DA0`, `fad` §1.1;
//! `formulas-progression-loot.md`, "Awake-level bonuses 0x145777DA0"; Phase 4 Task 27).
//!
//! The row of the character's awake level counts when it is active and its `BonusData` is not empty
//! (`0x1455C5AF0`, [`ro_content::AwakeTable::bonus_row`]) and the character's level is the row's
//! `MainCharacterLevel`. Each entry of `BonusData`, then of the class list of the base class index
//! (`0x1457C6940`: warrior, rogue, mage, priest), goes through the rune-line adder (`0x1457BD490`,
//! [`super::runes::rune_line`]). Only the current level's row counts: the rows do not add up. The
//! limits (`0x145779770`, step 9) come after.

use ro_content::AwakeBonusList;

use super::arith::Bounds;
use super::items::{Sums, base_class};
use super::terms::RecalcInput;
use super::{class_category, runes};

/// Adds the awake bonuses of `input` to `sums` (module documentation).
pub(super) fn lines(bounds: &Bounds, input: &RecalcInput<'_>, sums: &mut Sums) {
    let Some(row) = input.awake else {
        return;
    };
    if row.main_character_level != input.level {
        return;
    }
    let own =
        base_class(class_category(u8::from(input.class))).and_then(AwakeBonusList::of_base_class);
    for list in std::iter::once(AwakeBonusList::Every).chain(own) {
        for bonus in row.bonuses(list) {
            runes::rune_line(bounds, sums, bonus.kind, bonus.value);
        }
    }
}
