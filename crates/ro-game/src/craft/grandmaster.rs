//! The grand master level (Phase 11 forum work package 4.1; forum F 20932, 2024-12-25, staff): one level shared by
//! the crafting professions, taken from the **lowest** of the ten, a grade for each ten levels.
//!
//! | Lowest crafting level | Grade |
//! |---|---|
//! | 1 to 9 | none (0) |
//! | 10 to 19 … 50 to 59 | GM1 … GM5 |
//! | 60 | GM6 (out of reach with the 17.0.1 curves, which end at 50) |
//!
//! The grade selects the title row of `content.specific_title_bonus` with `rank_type` 4 (`GrandmasterTitle`) and
//! `rank_index` = the grade, whose bonuses (gathering and crafting experience, speed, cost, cooldowns, doubles)
//! join the external bonuses in the recalc ([`crate::player::Player::refresh_stats`]); the client computes the
//! same title itself (`0x145778A90`: "the profession level / 10", `docs/phase-4/re-sets-runes.md`). A node that
//! asks for a grand master level (the Ancient nodes: 3) compares it ([`crate::gathering::rules::admitted`]).
//! Which profession level the client's body reads is an RE question (the forum's "lowest of the ten" is taken).

use ro_content::Content;
use ro_content::profession::level_of;
use ro_protocol::enums::CraftSytemType;

use super::Professions;
use crate::buff::profession::CRAFTING;

/// Crafting levels per grade (F 20932).
const LEVELS_PER_GRADE: i32 = 10;

/// The highest grade: GM6 (`specific_title_bonus` rank index 6, F 20932).
pub const HIGHEST_GRADE: i32 = 6;

/// The level of `professions` in the profession `kind`; 1 without a level list.
fn level(professions: &Professions, kind: CraftSytemType, content: &Content) -> i32 {
    let held = professions.get(kind).map_or(0, |row| row.experience);
    content
        .professions
        .levels_of(kind)
        .map_or(1, |levels| level_of(levels, held))
}

/// The grand master level of a character with `professions`: its lowest crafting level / 10, 0 to
/// [`HIGHEST_GRADE`].
pub fn grand_master_level(professions: &Professions, content: &Content) -> i32 {
    let lowest = CRAFTING
        .iter()
        .map(|kind| level(professions, *kind, content))
        .min()
        .unwrap_or(0);
    (lowest / LEVELS_PER_GRADE).clamp(0, HIGHEST_GRADE)
}

#[cfg(test)]
mod tests {
    use ro_content::profession::{MAXIMUM_PROFESSION_LEVEL, ProfessionLevel, ProfessionRows};
    use ro_content::test_support::ContentBuilder;
    use ro_util::ClientBuild;

    use super::*;

    fn builder() -> ContentBuilder {
        ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
    }

    /// Every profession with a curve of 50 levels, level `n` from `(n - 1) * 100` experience.
    fn content() -> Content {
        let mut rows = ProfessionRows::default();
        for kind in (1_u8..19).filter_map(|value| CraftSytemType::try_from(value).ok()) {
            let asset = format!("/Game/Test/Career/{kind:?}");
            rows.kinds.push((kind, asset.clone()));
            for level in 1..=MAXIMUM_PROFESSION_LEVEL {
                let minimum_experience = i64::from(level - 1) * 100;
                rows.levels.push((
                    asset.clone(),
                    ProfessionLevel {
                        level,
                        minimum_experience,
                        maximum_experience: minimum_experience + 99,
                    },
                ));
            }
        }
        builder().professions(rows).build().unwrap()
    }

    /// The ten crafting professions at `level`, `lowest` at the lowest level, and every gathering one at 50.
    fn professions(level: i32, lowest: (CraftSytemType, i32)) -> Professions {
        let mut professions = Professions::default();
        let at = |level: i32| i64::from(level - 1) * 100;
        for kind in (1_u8..19).filter_map(|value| CraftSytemType::try_from(value).ok()) {
            professions.set_experience(kind, at(MAXIMUM_PROFESSION_LEVEL));
        }
        for kind in CRAFTING {
            professions.set_experience(kind, at(level));
        }
        professions.set_experience(lowest.0, at(lowest.1));
        professions
    }

    /// F 20932: the lowest of the ten crafting professions decides, ten levels a grade; the gathering
    /// professions do not count.
    #[test]
    fn the_lowest_crafting_level_gives_the_grade() {
        let content = content();
        let grade = |level, lowest| grand_master_level(&professions(level, lowest), &content);
        assert_eq!(
            grand_master_level(&Professions::default(), &content),
            0,
            "vacuum guard: a new character has none"
        );
        assert_eq!(grade(50, (CraftSytemType::Cooking, 50)), 5);
        assert_eq!(grade(50, (CraftSytemType::Cooking, 9)), 0);
        assert_eq!(grade(50, (CraftSytemType::JewelCrafting, 10)), 1);
        assert_eq!(grade(45, (CraftSytemType::Blacksmithing, 39)), 3);
        assert_eq!(
            grade(60, (CraftSytemType::Alchemy, 60)),
            5,
            "the curves stop at 50: GM6 is out of reach"
        );
        assert_eq!(
            grade(30, (CraftSytemType::WoodCutter, 1)),
            3,
            "a gathering profession at 1 does not lower it"
        );
    }

    #[test]
    fn without_level_lists_every_profession_is_level_one() {
        let content = builder().build().unwrap();
        assert_eq!(
            grand_master_level(&professions(50, (CraftSytemType::Cooking, 50)), &content),
            0
        );
    }
}
