//! The set of unlocked quest skills (Phase 5 Task 16, K232, `ro_game::quest::unlocks`): what a change of
//! class gives, and that no way round, there and back or with the scroll in between, makes one payment
//! worth two.

use ro_content::quest::{QuestCatalog, SkillQuest, SkillQuestCost};
use ro_content::{Content, MagicId, Nation, PlayerClass};
use ro_db::{SkillUnlock, SkillUnlockSource};
use ro_game::quest::unlocks::SkillUnlocks;
use ro_util::Gold;

use super::common;

const WARLORD: PlayerClass = PlayerClass::Warlord;
const MAGE: PlayerClass = PlayerClass::Archmage;

/// A skill quest of `class` for the skill `magic`, from `level` on.
fn skill(magic: i32, class: PlayerClass, level: i32) -> SkillQuest {
    let cost = || SkillQuestCost {
        gold: Gold(0),
        items: Vec::new(),
    };
    SkillQuest {
        magic: MagicId(magic),
        asset_path: format!("/Game/Test/Skill{magic}.Skill{magic}"),
        nation: Nation::Karus,
        class,
        minimum_level: level,
        primary: cost(),
        secondary: cost(),
    }
}

/// Four warlord skills and five mage skills; the numbers do not follow the levels.
fn content() -> Content {
    [
        skill(11, WARLORD, 80),
        skill(12, WARLORD, 60),
        skill(13, WARLORD, 70),
        skill(14, WARLORD, 60),
        skill(21, MAGE, 85),
        skill(22, MAGE, 72),
        skill(23, MAGE, 60),
        skill(24, MAGE, 60),
        skill(25, MAGE, 70),
    ]
    .into_iter()
    .fold(
        common::content_builder(common::dorion()),
        |builder, skill| builder.skill_quest(skill),
    )
    .build()
    .unwrap()
}

fn unlocks(paid: &[i32], free: &[i32]) -> SkillUnlocks {
    let rows = |skills: &[i32], source| -> Vec<SkillUnlock> {
        let row = |magic: &i32| SkillUnlock {
            magic: *magic,
            source,
        };
        skills.iter().map(row).collect()
    };
    let mut all = rows(paid, SkillUnlockSource::PrimaryCost);
    all.extend(rows(free, SkillUnlockSource::ClassChange));
    SkillUnlocks::from_stored(&all)
}

fn given(
    held: &SkillUnlocks,
    from: PlayerClass,
    to: PlayerClass,
    level: i32,
    quests: &QuestCatalog,
) -> Vec<i32> {
    let given = held.given_to_class(from, to, level, quests);
    given.into_iter().map(|magic| magic.0).collect()
}

#[test]
fn a_class_change_gives_as_many_skills_from_the_lowest_level_up() {
    let content = content();
    let quests = &content.quests;
    for (paid, skills) in [
        (&[][..], &[][..]),
        (&[11], &[23]),
        (&[11, 13], &[23, 24]),
        (&[11, 12, 13], &[23, 24, 25]),
        (&[11, 12, 13, 14], &[23, 24, 25, 22]),
    ] {
        assert_eq!(
            given(&unlocks(paid, &[]), WARLORD, MAGE, 85, quests),
            skills,
            "{paid:?}"
        );
    }
}

#[test]
fn a_skill_above_the_level_is_not_given() {
    let content = content();
    let held = unlocks(&[11, 12, 13, 14], &[]);
    assert_eq!(
        given(&held, WARLORD, MAGE, 71, &content.quests),
        [23, 24, 25]
    );
}

#[test]
fn what_the_new_class_has_counts() {
    let content = content();
    let quests = &content.quests;
    // Back in the class the free skills came from, and once more there.
    let held = unlocks(&[11, 13], &[23, 24]);
    assert_eq!(given(&held, MAGE, WARLORD, 85, quests), [0; 0]);
    assert_eq!(given(&held, WARLORD, MAGE, 85, quests), [0; 0]);
    // One more paid as a mage: one more as a warlord, and then no more.
    let held = unlocks(&[11, 13, 21], &[23, 24]);
    assert_eq!(given(&held, MAGE, WARLORD, 85, quests), [12]);
    let held = unlocks(&[11, 13, 21], &[12, 23, 24]);
    assert_eq!(given(&held, WARLORD, MAGE, 85, quests), [0; 0]);
}

#[test]
fn the_scroll_has_every_skill_of_the_nation_to_move() {
    let content = content();
    let held = unlocks(&[11, 13], &[23, 24]);
    let of = |nation| {
        let skills = held.of_nation(nation, &content.quests);
        skills.map(|magic| magic.0).collect::<Vec<_>>()
    };
    assert_eq!(of(Nation::Karus), [11, 13, 23, 24], "the free ones too");
    assert_eq!(of(Nation::Elmorad), [0; 0]);
}

/// A change of class from `from` to `to` at `level`, carried into the stored `rows` as the repository writes
/// its `Give` (the given skills become free rows); what it gave.
fn change(
    rows: &mut Vec<SkillUnlock>,
    from: PlayerClass,
    to: PlayerClass,
    level: i32,
    quests: &QuestCatalog,
) -> Vec<i32> {
    let given = given(&SkillUnlocks::from_stored(rows), from, to, level, quests);
    rows.extend(given.iter().map(|magic| SkillUnlock {
        magic: *magic,
        source: SkillUnlockSource::ClassChange,
    }));
    given
}

/// The unlocked skills of `class` in the stored `rows`.
fn open(rows: &[SkillUnlock], class: PlayerClass, quests: &QuestCatalog) -> Vec<i32> {
    let held = SkillUnlocks::from_stored(rows);
    held.of_class(class, quests).map(|magic| magic.0).collect()
}

fn paid_rows(skills: &[i32]) -> Vec<SkillUnlock> {
    let row = |magic: &i32| SkillUnlock {
        magic: *magic,
        source: SkillUnlockSource::PrimaryCost,
    };
    skills.iter().map(row).collect()
}

/// K230 (1): there and back, again and again, gives nothing after the first change; a level reached later
/// gives what the level held back, and no class ever has more open than the four that were paid.
#[test]
fn changing_back_and_forth_gains_nothing() {
    let content = content();
    let quests = &content.quests;
    let paid = [11, 12, 13, 14];
    let mut rows = paid_rows(&paid);
    // At level 71 the mage gets three: its fourth skill needs level 72.
    assert_eq!(change(&mut rows, WARLORD, MAGE, 71, quests), [23, 24, 25]);
    for round in 0..3 {
        assert_eq!(
            change(&mut rows, MAGE, WARLORD, 71, quests),
            [0; 0],
            "{round}"
        );
        assert_eq!(
            change(&mut rows, WARLORD, MAGE, 71, quests),
            [0; 0],
            "{round}"
        );
    }
    assert_eq!(change(&mut rows, WARLORD, MAGE, 85, quests), [22]);
    for round in 0..3 {
        assert_eq!(
            change(&mut rows, MAGE, WARLORD, 85, quests),
            [0; 0],
            "{round}"
        );
        assert_eq!(
            change(&mut rows, WARLORD, MAGE, 85, quests),
            [0; 0],
            "{round}"
        );
    }
    assert_eq!(open(&rows, WARLORD, quests), paid);
    assert_eq!(open(&rows, MAGE, quests), [22, 23, 24, 25]);
    assert_eq!(rows.len(), 8, "four paid, four given");
}

/// K230 (1): a mage with five paid skills becomes a warlord, whose class has four; back as a mage it has
/// all five again, still paid. The rows of a class are never deleted by a change.
#[test]
fn a_smaller_class_loses_no_paid_skill() {
    let content = content();
    let quests = &content.quests;
    let paid = [21, 22, 23, 24, 25];
    let mut rows = paid_rows(&paid);
    assert_eq!(
        change(&mut rows, MAGE, WARLORD, 85, quests),
        [12, 14, 13, 11],
        "every skill of the smaller class, from the lowest level up"
    );
    assert_eq!(change(&mut rows, WARLORD, MAGE, 85, quests), [0; 0]);
    assert_eq!(open(&rows, MAGE, quests), paid);
    let held = SkillUnlocks::from_stored(&rows);
    for magic in paid {
        assert_eq!(
            held.source(MagicId(magic)),
            Some(SkillUnlockSource::PrimaryCost),
            "{magic}"
        );
    }
}
