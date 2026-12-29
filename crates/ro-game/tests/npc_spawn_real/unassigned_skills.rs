//! K390 (1), P9-551: the skills of the `MAGIC_TYPE18` actions 254 and 255 (new in 17.0.1) follow the build: a
//! skill stays unassigned until a build gives it a caster.
//!
//! - **Provoke** (action 254, 30318808 to 30318810): build 2026-12-23 gives it none. It is on no class's
//!   skill-tree page, in no skill quest and in no monster's turn; its action is not carried out (gate 0,
//!   `Unbuilt::OpenAction`). A build that gives it a caster fails this test, naming where.
//! - **Mark the Weakling** (action 255, 30161359 and 30326639, the two nations' copies): build 2026-12-23 gives
//!   it to the Rogue, on the skill-tree pages 1088 and 2088 and through the Rogue skill quests of Lunaskar and
//!   Protean. The server carries out its action (K344, `ro_game::magic::type18`), so nothing refuses it
//!   before the unlock (`skill_quests.rs` casts every quest skill).

use std::collections::{BTreeMap, BTreeSet};

use ro_content::{MagicEffect, MagicId, load_content};
use ro_game::magic::cast::never_cast;

use super::imported;

/// The type-18 action of Provoke (K390 (1)).
const ACTION_PROVOKE: i32 = 254;
/// The type-18 action of Mark the Weakling (K344, `ro_game::magic::type18::ACTION_MARK`).
const ACTION_MARK: i32 = ro_game::magic::type18::ACTION_MARK;
/// Provoke's skills in build 2026-12-23.
const PROVOKE: [i32; 3] = [30_318_808, 30_318_809, 30_318_810];
/// Mark the Weakling's skills in build 2026-12-23 with the skill-tree page that lists each and the asset of
/// the skill quest that opens it.
const MARK: [(i32, i32, &str); 2] = [
    (
        30_161_359,
        1088,
        "/Game/MMO/Quests/PlayerSkillQuest/LunaskarRogue/MarktheWeakling.MarktheWeakling",
    ),
    (
        30_326_639,
        2088,
        "/Game/MMO/Quests/PlayerSkillQuest/ProteanRogue/MarktheWeakling.MarktheWeakling",
    ),
];
/// Above every `skill_page_id` (class number × 10 + category; the classes are three digits).
const PAGE_IDS: i32 = 10_000;

/// Where each skill of `skills` is used: skill-tree pages, skill quests, monster turns.
fn uses(
    content: &ro_content::Content,
    skills: &BTreeSet<MagicId>,
) -> BTreeMap<MagicId, Vec<String>> {
    let mut used: BTreeMap<MagicId, Vec<String>> = BTreeMap::new();
    let mut pages = 0;
    for page_id in 0..PAGE_IDS {
        let page = content.skill_tree.page(page_id);
        pages += usize::from(!page.is_empty());
        for magic in page.iter().filter(|magic| skills.contains(*magic)) {
            used.entry(*magic)
                .or_default()
                .push(format!("skill-tree page {page_id}"));
        }
    }
    assert_eq!(
        pages,
        content.skill_tree.page_count(),
        "vacuum guard: every page was read"
    );
    assert!(pages > 0, "vacuum guard: the build has pages");
    assert!(
        content.quests.skill_quests().count() > 0,
        "vacuum guard: the build has skill quests"
    );
    for quest in content.quests.skill_quests() {
        if skills.contains(&quest.magic) {
            used.entry(quest.magic)
                .or_default()
                .push(format!("skill quest {}", quest.asset_path));
        }
    }
    let mut turns = 0;
    for profile in content.ai.iter() {
        let magics = profile
            .turns
            .iter()
            .filter_map(|turn| turn.magic)
            .chain(profile.casts.iter().map(|cast| cast.magic));
        for magic in magics {
            turns += 1;
            if skills.contains(&magic) {
                used.entry(magic)
                    .or_default()
                    .push(format!("monster {}", profile.row_name));
            }
        }
    }
    assert!(turns > 0, "vacuum guard: the build's monsters cast skills");
    used
}

#[tokio::test]
async fn provoke_has_no_caster_and_mark_the_weakling_is_the_rogues() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let of_action = |action: i32| -> BTreeSet<MagicId> {
        content
            .magic
            .defs()
            .filter(|def| {
                [&def.first, &def.second].into_iter().any(
                    |effect| matches!(effect, Some(MagicEffect::Actor(row)) if row.action_type == action),
                )
            })
            .map(|def| def.base.magic_id)
            .collect()
    };
    let provoke = of_action(ACTION_PROVOKE);
    let mark = of_action(ACTION_MARK);
    assert_eq!(
        provoke,
        PROVOKE.into_iter().map(MagicId).collect(),
        "vacuum guard: the skills of action 254"
    );
    assert_eq!(
        mark,
        MARK.iter().map(|(id, _, _)| MagicId(*id)).collect(),
        "vacuum guard: the skills of action 255"
    );
    // Provoke: no caster in this build.
    assert_eq!(
        uses(&content, &provoke),
        BTreeMap::new(),
        "a caster for Provoke (K390 (1))"
    );
    // Mark the Weakling: the Rogue's, on its page and through its quest, and carried out.
    let used = uses(&content, &mark);
    for (id, page, quest) in MARK {
        let magic = MagicId(id);
        assert_eq!(
            used.get(&magic).cloned().unwrap_or_default(),
            vec![
                format!("skill-tree page {page}"),
                format!("skill quest {quest}"),
            ],
            "{id}"
        );
        let def = content.magic.get(magic).unwrap();
        assert_eq!(never_cast(def, &content.magic), None, "{id}: carried out");
    }
}
