//! The 140 skill quests of build 2026-12-04 against the cast chain (Phase 5 Task 16, K221, K228): each
//! skill, cast by a player of its class and nation who meets its level and points, is refused for the unlock
//! alone while it is closed, and passes every gate of an active skill once it is open. The skills' real rows
//! (`content.magic` and its effect rows) are copied into the test world, as `ground.rs` copies the spawns.
//!
//! "Passes" means the chain gets past the class-skill gate (`magic::active`) and the nation: a later gate
//! (the weapon, the target, the mana) depends on what the caster holds and whom it aims at, not on the unlock.
//! A skill whose effect this server does not carry out yet is refused by gate 0 before the unlock is asked
//! (`magic::cast::never_cast`, "never cast" in the skill matrix): for it the test shows that the unlock
//! changes nothing, and prints its name.

use ro_content::quest::SkillQuest;
use ro_content::{MagicDef, MagicId, load_content};
use ro_game::magic::active::required_level;
use ro_game::magic::cast::never_cast;
use ro_game::magic::{CastRefusal, CastStage, CastTarget, Caster, validate};
use ro_game::unit::{PlayerId, UnitRef};
use ro_util::Clock;

use super::imported;
use super::world::{self, World};

/// The skill quests of the build: 22 for each mage master class, 20 priest, 16 rogue, 12 warrior, in both
/// nations (`content.skill_quest`, Phase 5 Task 2).
const SKILL_QUESTS: usize = 140;
/// Points in every entry of the caster's skill tree: more than any skill asks.
const POINTS: i32 = 255;

/// The verdict of the cast chain on `magic`, cast by player `p` on itself (the open of a cast).
fn verdict(w: &World, p: PlayerId, magic: MagicId) -> Result<(), CastRefusal> {
    let view = w.instance.view();
    let player = &w.instance.player(p).unwrap().player;
    let content = view.content();
    let fields = ro_game::combat::stats::player_fields(player, &content.items);
    let caster = Caster {
        who: UnitRef::Player(p),
        unit: &player.unit,
        owner: Some(player),
        fields: &fields,
    };
    let def = content.magic.get(magic).unwrap();
    validate(
        &caster,
        def,
        CastTarget::Caster,
        CastStage::Open,
        &view,
        w.clock.now(),
    )
    .map(|_| ())
}

/// Makes player `p` one who meets everything of `quest`'s skill `def` but the unlock: its class and nation,
/// the level it needs (the higher of the skill's and the quest's), the awakening level, the points.
fn meets(w: &mut World, p: PlayerId, quest: &SkillQuest, def: &MagicDef) {
    let player = w.instance.player_mut(p).unwrap();
    player.class = quest.class;
    player.nation = quest.nation;
    player.level = required_level(&def.base).max(quest.minimum_level);
    player.awake_level = def.base.required_skill_points;
    player.skill_points = [POINTS; 11];
    player.unlocked_skills.clear();
}

/// Whether `refusal` is one of the gates the unlock belongs to: the class skill's (`magic::active`) and the
/// nation's.
fn refused_as_inactive(refusal: CastRefusal) -> bool {
    matches!(
        refusal,
        CastRefusal::OtherClass
            | CastRefusal::LevelTooLow
            | CastRefusal::AwakeningTooLow
            | CastRefusal::NotLearned
            | CastRefusal::NotUnlocked
            | CastRefusal::OtherNation
    )
}

#[tokio::test]
async fn an_opened_skill_can_be_cast_and_a_closed_one_not() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let quests: Vec<SkillQuest> = content.quests.skill_quests().cloned().collect();
    assert_eq!(
        quests.len(),
        SKILL_QUESTS,
        "vacuum guard: every skill quest"
    );
    let mut builder = world::content(Vec::new(), Vec::new());
    for quest in &quests {
        let def = content.magic.get(quest.magic).unwrap();
        assert!(
            def.base.needs_unlock,
            "{}: TargetAction 1",
            quest.asset_path
        );
        assert_eq!(def.base.class, Some(quest.class), "{}", quest.asset_path);
        let rows = def.first.iter().chain(def.second.iter()).cloned();
        builder = builder.magic_def(def.base.clone(), rows);
    }
    let mut w = World::new(builder, 21);
    let p = w.add_player(1, world::position(0));
    // Gate 0 refuses a skill whose effect this server does not carry out yet, unlocked or not: the
    // skill matrix (K224) lists them as never cast. Their unlock changes nothing, so it is all they show.
    let mut unbuilt = Vec::new();
    let mut gated = 0;
    for quest in &quests {
        let def = content.magic.get(quest.magic).unwrap();
        let name = format!("{} {}", quest.magic.0, def.base.english_name);
        meets(&mut w, p, quest, def);
        let closed = verdict(&w, p, quest.magic);
        w.instance
            .player_mut(p)
            .unwrap()
            .unlocked_skills
            .push(quest.magic);
        let open = verdict(&w, p, quest.magic);
        let world_def = w.instance.view().content().magic.get(quest.magic);
        let never = world_def.and_then(|d| never_cast(d, &w.instance.view().content().magic));
        if let Some(refusal) = never {
            assert_eq!((closed, open), (Err(refusal), Err(refusal)), "{name}");
            unbuilt.push(name);
            continue;
        }
        assert_eq!(closed, Err(CastRefusal::NotUnlocked), "{name}: closed");
        assert!(
            !open.is_err_and(refused_as_inactive),
            "{name}: open, refused {open:?}"
        );
        // Another skill's unlock opens nothing.
        let player = w.instance.player_mut(p).unwrap();
        player.unlocked_skills = vec![MagicId(quest.magic.0 + 1)];
        assert_eq!(
            verdict(&w, p, quest.magic),
            Err(CastRefusal::NotUnlocked),
            "{name}: another skill's unlock"
        );
        gated += 1;
    }
    for name in &unbuilt {
        eprintln!("never cast yet: {name}");
    }
    assert_eq!(gated + unbuilt.len(), SKILL_QUESTS);
    assert!(gated > 0, "vacuum guard: skills that reach the unlock gate");
}
