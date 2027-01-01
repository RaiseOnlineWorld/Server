//! The action points of an upgrade (Phase 11 forum work package 4.7; official announcement F 31048, 2026-10-25,
//! staff): an anvil attempt on an Epic or Unique item from +7, +8 or +9 to the next grade pays action points,
//! success or failure.
//!
//! | Quality | +7 to +8 fail / success | +8 to +9 | +9 to +10 |
//! |---|---|---|---|
//! | Epic | 5 / 10 | 15 / 30 | 100 / 200 |
//! | Unique | 8 / 16 | 30 / 60 | 150 / 300 |
//!
//! **Which attempt** (`guessed` beyond the grades the announcement names): an attempt of the anvil window whose
//! success raises the item's whole grade ([`grade_of`], the name's "(+7)" or "(+7.4)") from 7, 8 or 9 by one, on
//! an Epic or Unique armour or weapon, plain or refined (`EItemClassQuality` 3 and 5, 33 and 35). So a plain
//! +8 to +9 pays, a refinement (+7 to +7.1) and the refined minor steps (+7.1 to +7.2) do not, and the refined
//! step into the next whole grade does. The accessories and the relics have windows of their own and pay
//! nothing. The points are paid after the attempt's commit, then `SendClientActionPointsChange`
//! ([`crate::instance`]).

use ro_content::ItemDef;
use ro_protocol::enums::EItemClassQuality;

use super::announce::grade_of;

/// The points of an Epic item's attempt from +7, +8, +9: (failure, success) (F 31048).
const EPIC_POINTS: [(i32, i32); 3] = [(5, 10), (15, 30), (100, 200)];

/// The points of a Unique item's attempt from +7, +8, +9: (failure, success) (F 31048).
const UNIQUE_POINTS: [(i32, i32); 3] = [(8, 16), (30, 60), (150, 300)];

/// The Epic qualities: plain and refined armour and weapons.
const EPIC: [EItemClassQuality; 2] = [
    EItemClassQuality::EpicArmorWeapon,
    EItemClassQuality::EpicRegeneratedArmorWeapon,
];

/// The Unique qualities: plain and refined armour and weapons (the jewellery has its own window).
const UNIQUE: [EItemClassQuality; 2] = [
    EItemClassQuality::UniqueArmorWeapon,
    EItemClassQuality::UniqueRegeneratedArmorWeapon,
];

/// The lowest whole grade whose attempt pays (+7 to +8).
const FIRST_PAID_GRADE: i32 = 7;

fn is_of(item: &ItemDef, qualities: &[EItemClassQuality]) -> bool {
    qualities
        .iter()
        .any(|quality| i32::from(u8::from(*quality)) == item.gear.quality)
}

/// The action points an anvil attempt on `from` (the item before it) pays, whose success would give
/// `success`, after it `succeeded` or not; `None` for an attempt that pays none.
pub fn upgrade_action_points(
    from: &ItemDef,
    success: Option<&ItemDef>,
    succeeded: bool,
) -> Option<i32> {
    let table = if is_of(from, &EPIC) {
        EPIC_POINTS
    } else if is_of(from, &UNIQUE) {
        UNIQUE_POINTS
    } else {
        return None;
    };
    let (major, _) = grade_of(&from.item.name);
    let (next, _) = grade_of(&success?.item.name);
    if major.checked_add(1) != Some(next) {
        return None;
    }
    let step = usize::try_from(major.checked_sub(FIRST_PAID_GRADE)?).ok()?;
    let (failure, success) = *table.get(step)?;
    Some(if succeeded { success } else { failure })
}

#[cfg(test)]
mod tests {
    use ro_content::Item;
    use ro_util::ItemId;

    use super::*;

    fn of_quality(name: &str, quality: EItemClassQuality) -> ItemDef {
        let mut def = ItemDef::from_item(Item {
            item_id: ItemId(205_001_007),
            extension_number: 0,
            name: name.to_owned(),
            kind: 210,
            slot: 0,
            race_code: 0,
            class_code: 0,
            required_level: 0,
            weight: 20,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 18_000,
            countable: 0,
        });
        def.gear.quality = i32::from(u8::from(quality));
        def
    }

    fn paid(from: (&str, EItemClassQuality), to: &str, succeeded: bool) -> Option<i32> {
        let success = of_quality(to, from.1);
        upgrade_action_points(&of_quality(from.0, from.1), Some(&success), succeeded)
    }

    /// F 31048: Epic fail 5/15/100, success 10/30/200; Unique fail 8/30/150, success 16/60/300.
    #[test]
    fn an_epic_or_unique_attempt_from_seven_to_nine_pays_the_official_points() {
        let epic = EItemClassQuality::EpicArmorWeapon;
        let unique = EItemClassQuality::UniqueArmorWeapon;
        assert_eq!(
            paid(("Sword (+6)", epic), "Sword (+7)", true),
            None,
            "vacuum guard: below +7"
        );
        for (quality, from, to, failure, success) in [
            (epic, "Sword (+7)", "Sword (+8)", 5, 10),
            (epic, "Sword (+8)", "Sword (+9)", 15, 30),
            (epic, "Sword (+9)", "Sword (+10)", 100, 200),
            (unique, "Sword (+7)", "Sword (+8)", 8, 16),
            (unique, "Sword (+8)", "Sword (+9)", 30, 60),
            (unique, "Sword (+9)", "Sword (+10)", 150, 300),
        ] {
            assert_eq!(paid((from, quality), to, false), Some(failure), "{from}");
            assert_eq!(paid((from, quality), to, true), Some(success), "{from}");
        }
        assert_eq!(
            paid(("Sword (+10)", unique), "Sword (+11)", true),
            None,
            "beyond +10"
        );
    }

    /// The refined ladder pays only for its step into the next whole grade; a refinement, a minor step, another
    /// quality and an attempt without a success item pay nothing.
    #[test]
    fn only_a_rise_of_the_whole_grade_of_an_epic_or_unique_item_pays() {
        let refined = EItemClassQuality::EpicRegeneratedArmorWeapon;
        let epic = EItemClassQuality::EpicArmorWeapon;
        assert_eq!(
            paid(("Sword (+7.4)", refined), "Sword (+8)", true),
            Some(10)
        );
        assert_eq!(paid(("Sword (+7.1)", refined), "Sword (+7.2)", true), None);
        assert_eq!(paid(("Sword (+7)", epic), "Sword (+7.1)", true), None);
        assert_eq!(
            paid(
                ("Sword (+8)", EItemClassQuality::RareArmorWeapon),
                "Sword (+9)",
                true
            ),
            None
        );
        assert_eq!(
            paid(
                ("Sword (+8)", EItemClassQuality::LegendaryArmorWeapon),
                "Sword (+9)",
                true
            ),
            None
        );
        let from = of_quality("Sword (+8)", epic);
        assert_eq!(upgrade_action_points(&from, None, false), None);
    }
}
