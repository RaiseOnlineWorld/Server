//! The announcement of a high upgrade to every player (K301 (2), K309 (5), K310, K324; Phase 8 Task 27):
//! a successful upgrade that raises the major grade to +9 or higher, or to +7 or higher for an Epic or
//! Unique item, goes to every clan socket as the top banner, the carrier and the placement of the
//! rare-drop announcement ([`crate::loot::announce`]).
//!
//! **Which upgrade.** Any upgradable item (K309 (5) names no item kind or quality): the anvil's grade,
//! refinement and refined grade, the accessories and the relics, whenever the attempt succeeded and its
//! result's major grade is higher than the item's before it and +9 or more ([`ANNOUNCED_FROM_GRADE`]).
//! An Epic or Unique result ([`EPIC_AND_UNIQUE`], by its `item_class`) is announced from +7
//! ([`EPIC_AND_UNIQUE_FROM_GRADE`]; K324, patch note 4.1.0 "a notification will be passed on successful
//! upgrades of Epic and Unique quality items to +7 level and higher"). It adds to K310's +9 rule for the
//! other items, Legendary, Mythic and Ancient included, instead of replacing it (decided by K328). An
//! enchant or a restoration keeps or lowers the grade and an accessory's degrade lowers it, so none of
//! them is announced; a failure (the item destroyed, or a relic's fail item) is never announced.
//!
//! **The grade** is held in the item's name, as the client reads it and as the upgrade tables find the
//! next item (`docs/phase-4/upgrade-tables.md`): "(+9)", or "(+9.3)" on the refined ladder (+7.1 to
//! +7.4, +8.1 to +8.6, +9.1 to +9.10, then +10). [`grade_of`] reads the major and the minor number; a
//! name without one is grade 0. Only a rise of the major grade is announced (K310: the user's answer,
//! so that an item on its way to +10 is not announced eleven times): +8 to +9, +9.10 to +10, +10 to
//! +11; the refined steps +9 to +9.1 to +9.10 are not. A rise from +8.6 into +9.1 raises the major
//! grade and is announced. The text and the placement stay guessed: the official announcement was
//! never seen.
//!
//! **When.** After the commit of the attempt's Exchange (`instance/upgrade.rs`), once per attempt;
//! never for a refused or failed attempt, and never before the commit.

use ro_content::ItemDef;
use ro_protocol::enums::EItemClassQuality;

use crate::gm::{GmNotice, GmNoticeScope};
use crate::loot::announce::AT_TOP;

/// The lowest grade whose reaching is announced (K309 (5): "an upgrade to +9 or higher").
pub const ANNOUNCED_FROM_GRADE: i32 = 9;

/// The lowest grade whose reaching is announced for an Epic or Unique item (K324, patch note 4.1.0).
pub const EPIC_AND_UNIQUE_FROM_GRADE: i32 = 7;

/// The Epic and Unique qualities of `item_class` (`EItemClassQuality`): the plain and the refined
/// ("regenerated") Epic armour and weapons (3, 5) and the three Unique ones (33, 34, 35). The legendary,
/// mythic and ancient qualities are not named by patch note 4.1.0 and keep the +9 rule (K328).
pub const EPIC_AND_UNIQUE: [EItemClassQuality; 5] = [
    EItemClassQuality::EpicArmorWeapon,
    EItemClassQuality::EpicRegeneratedArmorWeapon,
    EItemClassQuality::UniqueArmorWeapon,
    EItemClassQuality::UniqueJewelries,
    EItemClassQuality::UniqueRegeneratedArmorWeapon,
];

/// The grade an item's name carries, as (major, minor): "Sunshard (+9)" is (9, 0), "Sunshard (+9.3)"
/// is (9, 3); a name without "(+" (an accessory before its first grade, "Nyra (Lv5)") is (0, 0), and a
/// part that is no number reads 0.
pub fn grade_of(name: &str) -> (i32, i32) {
    let Some((_, rest)) = name.split_once("(+") else {
        return (0, 0);
    };
    let Some((level, _)) = rest.split_once(')') else {
        return (0, 0);
    };
    let (major, minor) = level.split_once('.').unwrap_or((level, "0"));
    (number(major), number(minor))
}

/// `text` as a number, 0 when it is none.
fn number(text: &str) -> i32 {
    text.trim().parse().unwrap_or(0)
}

/// The lowest announced grade of `item`: +7 for an Epic or Unique item (K324), else +9 (K309 (5)).
fn announced_from(item: &ItemDef) -> i32 {
    let epic_or_unique = EPIC_AND_UNIQUE
        .iter()
        .any(|quality| i32::from(u8::from(*quality)) == item.gear.quality);
    if epic_or_unique {
        EPIC_AND_UNIQUE_FROM_GRADE
    } else {
        ANNOUNCED_FROM_GRADE
    }
}

/// Whether the success of an upgrade that turned `from` into `to` is announced: the major grade of
/// `to` is higher than the major grade of `from` (K310: never a refined step) and at least +9, or +7
/// when `to` is an Epic or Unique item (K324).
pub fn is_announced(from: &ItemDef, to: &ItemDef) -> bool {
    let (before, after) = (grade_of(&from.item.name).0, grade_of(&to.item.name).0);
    after >= announced_from(to) && after > before
}

/// The grade as the text shows it: "+9", "+9.3".
fn grade_text((major, minor): (i32, i32)) -> String {
    if minor == 0 {
        format!("+{major}")
    } else {
        format!("+{major}.{minor}")
    }
}

/// The text of the announcement that `character` upgraded an item to `item` (its name with its grade,
/// e.g. "Sunshard (+9)"): Turkish, then English (guessed, K300 (1)).
pub fn upgrade_text(character: &str, item: &str, grade: (i32, i32)) -> String {
    let grade = grade_text(grade);
    format!(
        "{character} bir eşyayı {grade} seviyesine yükseltti: {item} / {character} upgraded an item \
         to {grade}: {item}"
    )
}

/// The banner for every clan socket that `character` upgraded `from` into `to`; `None` when the
/// upgrade is not announced ([`is_announced`]).
pub fn upgrade_notice(character: &str, from: &ItemDef, to: &ItemDef) -> Option<GmNotice> {
    is_announced(from, to).then(|| GmNotice {
        to: GmNoticeScope::Everyone,
        text: upgrade_text(character, &to.item.name, grade_of(&to.item.name)),
        top: AT_TOP,
        shout: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_content::Item;
    use ro_util::ItemId;

    fn def(name: &str) -> ItemDef {
        of_quality(name, 0)
    }

    /// An item named `name` of the `item_class` `quality`.
    fn of_quality(name: &str, quality: u8) -> ItemDef {
        let mut def = ItemDef::from_item(Item {
            item_id: ItemId(205_001_009),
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
        def.gear.quality = i32::from(quality);
        def
    }

    #[test]
    fn the_grade_is_read_from_the_name() {
        let read: Vec<(i32, i32)> = [
            "Warrior Leather Bracers (+9)",
            "Sunshard (+9.3)",
            "Sunshard (+9.10)",
            "Dark Mamba (+10)",
            "Mystic Earring",
            "Nyra (Lv7)",
            "Odd (+)",
            "Odd (+x.2)",
            "Odd (+9",
        ]
        .into_iter()
        .map(grade_of)
        .collect();
        assert_eq!(
            read,
            [
                (9, 0),
                (9, 3),
                (9, 10),
                (10, 0),
                (0, 0),
                (0, 0),
                (0, 0),
                (0, 2),
                (0, 0)
            ]
        );
    }

    /// The rises of the major grade to +9 and above are announced (K310); a refined step, a rise below
    /// +9, an enchant or a restoration (the same or a lower grade) and a degrade are not.
    #[test]
    fn a_rise_of_the_major_grade_to_nine_or_more_is_announced() {
        let cases = [
            ("X (+8)", "X (+9)", true),
            ("X (+9)", "X (+10)", true),
            ("X (+10)", "X (+11)", true),
            ("X (+8.6)", "X (+9.1)", true),
            ("X (+9.10)", "X (+10)", true),
            ("X (+9.1)", "X (+9.2)", false),
            ("X (+9)", "X (+9.1)", false),
            ("X (+9.9)", "X (+9.10)", false),
            ("X (+7)", "X (+8)", false),
            ("X (+7.4)", "X (+8.1)", false),
            ("X (+9)", "Y (+9)", false),
            ("X (+9.1)", "X (+9)", false),
            ("X (+10)", "X (+9)", false),
            ("X (+10)", "X (+10)", false),
            ("Mystic Earring", "Mystic Earring (+1)", false),
        ];
        let wrong: Vec<_> = cases
            .iter()
            .filter(|(from, to, announced)| is_announced(&def(from), &def(to)) != *announced)
            .collect();
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!(cases.len(), 15, "vacuum guard: every case was checked");
    }

    /// K324: an Epic or Unique item is announced from +7 on, any other item still from +9 (K310 kept);
    /// a refined step is never announced.
    #[test]
    fn an_epic_or_unique_item_is_announced_from_seven() {
        use EItemClassQuality as Q;
        let [epic, epic_refined, unique, unique_jewel, unique_refined] =
            EPIC_AND_UNIQUE.map(u8::from);
        let (common, rare, legendary, ancient) = (
            u8::from(Q::CommonArmorWeapon),
            u8::from(Q::RareArmorWeapon),
            u8::from(Q::LegendaryArmorWeapon),
            u8::from(Q::AncientArmorWeapon),
        );
        assert_eq!(
            [epic, epic_refined, unique, unique_jewel, unique_refined],
            [3, 5, 33, 34, 35]
        );
        let cases = [
            ("X (+6)", "X (+7)", unique, true),
            ("X (+6)", "X (+7)", unique_jewel, true),
            ("X (+6)", "X (+7)", epic, true),
            ("X (+7.4)", "X (+8.1)", epic_refined, true),
            ("X (+7.4)", "X (+8.1)", unique_refined, true),
            ("X (+7)", "X (+8)", unique, true),
            ("X (+8)", "X (+9)", epic, true),
            ("X (+6)", "X (+7)", common, false),
            ("X (+6)", "X (+7)", rare, false),
            ("X (+6)", "X (+7)", legendary, false),
            ("X (+6)", "X (+7)", ancient, false),
            ("X (+6)", "X (+7)", 0, false),
            ("X (+7.1)", "X (+7.2)", epic_refined, false),
            ("X (+7)", "X (+7.1)", epic_refined, false),
            ("X (+5)", "X (+6)", unique, false),
            ("X (+7)", "X (+7)", unique, false),
            ("X (+8)", "X (+9)", common, true),
            ("X (+8)", "X (+9)", 0, true),
            ("X (+7)", "X (+8)", common, false),
        ];
        let wrong: Vec<_> = cases
            .iter()
            .filter(|(from, to, quality, announced)| {
                is_announced(&of_quality(from, *quality), &of_quality(to, *quality)) != *announced
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!(cases.len(), 19, "vacuum guard: every case was checked");
    }

    #[test]
    fn a_unique_rise_to_seven_gives_the_banner() {
        assert_eq!(
            upgrade_notice(
                "Aras",
                &of_quality("Dark Mamba (+6)", 33),
                &of_quality("Dark Mamba (+7)", 33)
            ),
            Some(GmNotice {
                to: GmNoticeScope::Everyone,
                text:
                    "Aras bir eşyayı +7 seviyesine yükseltti: Dark Mamba (+7) / Aras upgraded an \
                       item to +7: Dark Mamba (+7)"
                        .to_owned(),
                top: true,
                shout: None,
            })
        );
        assert_eq!(
            upgrade_notice(
                "Aras",
                &of_quality("Sunshard (+6)", 1),
                &of_quality("Sunshard (+7)", 1)
            ),
            None
        );
    }

    #[test]
    fn the_text_names_the_character_the_item_and_the_grade_in_both_languages() {
        assert_eq!(
            upgrade_text("Aras", "Warrior Leather Bracers (+9)", (9, 0)),
            "Aras bir eşyayı +9 seviyesine yükseltti: Warrior Leather Bracers (+9) / Aras upgraded \
             an item to +9: Warrior Leather Bracers (+9)"
        );
        assert_eq!(
            upgrade_text("Aras", "Sunshard (+9.3)", (9, 3)),
            "Aras bir eşyayı +9.3 seviyesine yükseltti: Sunshard (+9.3) / Aras upgraded an item to \
             +9.3: Sunshard (+9.3)"
        );
    }

    #[test]
    fn a_rise_to_nine_gives_the_top_banner_for_everyone() {
        assert_eq!(
            upgrade_notice("Aras", &def("Sunshard (+8)"), &def("Sunshard (+9)")),
            Some(GmNotice {
                to: GmNoticeScope::Everyone,
                text: "Aras bir eşyayı +9 seviyesine yükseltti: Sunshard (+9) / Aras upgraded an \
                       item to +9: Sunshard (+9)"
                    .to_owned(),
                top: true,
                shout: None,
            })
        );
        assert_eq!(
            upgrade_notice("Aras", &def("Sunshard (+7)"), &def("Sunshard (+8)")),
            None
        );
    }
}
