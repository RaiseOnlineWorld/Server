//! Which skills a player may cast (K221): the active ones, whether they are on the skill bar or not.
//! Active is the client's own rule (`IsOpenSkill`, `0x145799DB0`): the class, the points of the skill's
//! tree or the level, the awakening level, and the unlock of a quest skill. A skill without a class is
//! an item's, a registered mount's or pet's, or none of a player's.

use std::time::Duration;

use ro_content::{MagicBase, MagicEffect, PlayerClass, SkillPointCategory};
use ro_game::effect::Effect;
use ro_game::player::{Authority, SkillShortcut};
use ro_protocol::enums::{EMagicEtcTypes, SkillFailedType, SkillMoral};

use crate::arrows::{CAST_TIME, archer, open_and_release, release_msg};
use crate::harness::{CASTER, CASTING, Cast, has_violation, on_self, result_of, targeted};
use crate::rows::{self, ARROW_ITEM, HEALTH_POTION_ITEM, PALADIN_PAGE, buff};

const ID: i32 = 30_900_071;
const REFUSED: Option<Option<SkillFailedType>> = Some(Some(SkillFailedType::UnknowFailed));
const LANDS: Option<Option<SkillFailedType>> = Some(None);

/// An instant self buff on `page` that needs `points` and uses `item` (0: none).
fn skill(page: i32, points: i32, item: i32) -> (MagicBase, Vec<MagicEffect>) {
    let base = rows::base(
        ID,
        page,
        points,
        0,
        item,
        0.0,
        0.0,
        0.0,
        SkillMoral::MoralSelf,
        (4, 0),
        100,
        9,
    );
    (base, vec![buff(ID, 6, 100, 10)])
}

/// The caster (a Paladin of level 82) of `skill`, its bar empty.
fn off_bar(skill: (MagicBase, Vec<MagicEffect>)) -> Cast {
    let mut c = Cast::new(vec![skill], 20_000);
    c.player_mut().skill_bar.clear();
    c
}

/// The answer to a cast of [`ID`] and whether it is a violation; the same with the skill on the bar.
fn verdict(c: &mut Cast) -> (Option<Option<SkillFailedType>>, bool) {
    let judge = |c: &Cast| {
        let effects = c.judge(&on_self(CASTING, ID));
        (result_of(&effects), has_violation(&effects))
    };
    let off = judge(c);
    c.player_mut().skill_bar = vec![SkillShortcut {
        column: 0,
        slot: 0,
        fill: [0, 0],
        skill: ID,
    }];
    let on = judge(c);
    c.player_mut().skill_bar.clear();
    assert_eq!(off, on, "the bar plays no part");
    off
}

#[test]
fn a_learned_skill_off_the_bar_lands() {
    let mut c = off_bar(skill(1125, 50, 0));
    c.send(on_self(CASTING, ID));
    assert_eq!(c.unit().buffs.len(), 1, "the buff runs");
    assert_eq!(verdict(&mut off_bar(skill(1125, 50, 0))), (LANDS, false));
}

/// The case of K221: an arrow skill that stands in the assistant's list only.
#[test]
fn an_arrow_skill_off_the_bar_opens_and_is_released() {
    let mut c = archer(ID, 3, 100, 1_000_000);
    c.player_mut().skill_bar.clear();
    let monster = c.w.monster_actor();
    open_and_release(&mut c, ID, Some(monster));
    assert_eq!(c.count(ARROW_ITEM), 7, "released and paid");
    c.w.step();
    assert!(c.monster_hp() < 1_000_000, "the arrows land");
}

/// `Rapid Arrow` (30160184) as character 3 holds it: the free page of class 108, 5 "points", which a free
/// skill reads as the level.
#[test]
fn a_free_skill_needs_its_level_only() {
    let (mut base, effects) = rows::rapid_arrow();
    base.skill_page_id = 1080;
    base.class = Some(PlayerClass::BountyHunter);
    base.item_group = ro_content::RawItemGroup(9);
    let magic = base.magic_id.0;
    let mut c = off_bar((base, effects));
    c.give(0, ARROW_ITEM, 10, 9_000_002);
    c.player_mut().class = PlayerClass::BountyHunter;
    c.player_mut().skill_points = [0; 11];
    let monster = c.w.monster_actor();
    let opens = |c: &Cast| {
        let effects = c.judge(&targeted(CASTING, magic, monster));
        let opened = effects.iter().any(|e| matches!(e, Effect::OpenCast { .. }));
        (opened, has_violation(&effects))
    };
    c.player_mut().level = 5;
    assert_eq!(opens(&c), (true, false));
    c.player_mut().level = 4;
    assert_eq!(opens(&c), (false, false), "too low is no violation");
}

#[test]
fn a_tree_skill_needs_its_class_nation_and_points() {
    assert_eq!(verdict(&mut off_bar(skill(1125, 51, 0))), (REFUSED, true));
    assert_eq!(verdict(&mut off_bar(skill(1065, 1, 0))), (REFUSED, true));
    let protean = PlayerClass::ProteanPaladin;
    let mut c = off_bar(skill(2125, 1, 0));
    c.player_mut().class = protean;
    assert_eq!(verdict(&mut c), (REFUSED, true), "the other nation");
    // Category 9 (`whipping`, page 1069): no point goes there.
    assert_eq!(verdict(&mut off_bar(skill(1129, 1, 0))), (REFUSED, true));
}

/// `TargetAction` 1: closed until its skill quest unlocks it.
#[test]
fn a_quest_skill_needs_its_unlock() {
    let quest = || {
        let (mut base, effects) = skill(1125, 50, 0);
        base.needs_unlock = true;
        (base, effects)
    };
    let mut c = off_bar(quest());
    assert_eq!(verdict(&mut c), (REFUSED, false), "refused, no violation");
    c.player_mut().unlocked_skills = vec![ro_content::MagicId(ID + 1)];
    assert_eq!(verdict(&mut c), (REFUSED, false), "another skill's unlock");
    c.player_mut().unlocked_skills = vec![ro_content::MagicId(ID)];
    assert_eq!(verdict(&mut c), (LANDS, false));
}

/// Phase 5 Task 16 (K232): the unlock of a quest skill stays with a change of class, but the skill is the
/// old class's: refused, even while the list of the unlocked skills still names it. The same skill lands
/// for its class (Warlord, page 1065: the same category as the Paladin's 1125).
#[test]
fn a_skill_of_the_former_class_is_refused() {
    let (mut base, effects) = skill(1065, 50, 0);
    base.needs_unlock = true;
    assert_eq!(base.class, Some(PlayerClass::Warlord));
    let mut c = off_bar((base, effects));
    c.player_mut().class = PlayerClass::Warlord;
    c.player_mut().unlocked_skills = vec![ro_content::MagicId(ID)];
    assert_eq!(verdict(&mut c).0, LANDS, "vacuum guard: its class casts it");
    c.player_mut().class = PlayerClass::Paladin;
    assert_eq!(verdict(&mut c).0, REFUSED, "the former class's skill");
}

/// `Etc` 106: the awakening level counts, not the points or the level (`Last Bastion`, page 1068, 10).
#[test]
fn an_awakening_skill_needs_the_awakening_level() {
    let (mut base, effects) = skill(1128, 10, 0);
    assert_eq!(base.category, Some(SkillPointCategory::SkillPointMaster));
    base.special_type = EMagicEtcTypes::AwakeningLevelSkill;
    let mut c = off_bar((base, effects));
    c.player_mut().awake_level = 9;
    assert_eq!(verdict(&mut c), (REFUSED, false));
    c.player_mut().awake_level = 10;
    c.player_mut().skill_points = [0; 11];
    assert_eq!(verdict(&mut c), (LANDS, false));
}

/// A skill without a class: a potion or scroll needs its item; the skills of monsters, towers, weapon
/// procs and events are never a player's.
#[test]
fn a_skill_without_a_class_is_an_items_or_no_players() {
    let mut c = off_bar(skill(0, 0, HEALTH_POTION_ITEM));
    assert_eq!(verdict(&mut c), (REFUSED, false), "the item is missing");
    c.give(0, HEALTH_POTION_ITEM, 2, 9_000_001);
    assert_eq!(verdict(&mut c), (LANDS, false));
    c.send(on_self(CASTING, ID));
    assert_eq!(c.count(HEALTH_POTION_ITEM), 1, "used up");
    for page in [0, 1, 10] {
        assert_eq!(
            verdict(&mut off_bar(skill(page, 0, 0))),
            (REFUSED, true),
            "{page}"
        );
    }
    // A monster's skill stays one, whatever item it names.
    let mut c = off_bar(skill(1, 0, HEALTH_POTION_ITEM));
    c.give(0, HEALTH_POTION_ITEM, 2, 9_000_001);
    assert_eq!(verdict(&mut c), (REFUSED, true));
}

#[test]
fn an_operator_skill_is_a_game_masters() {
    let (mut base, effects) = skill(PALADIN_PAGE, 0, 0);
    base.setting.is_operator_skill = Some(true);
    let mut c = off_bar((base, effects));
    assert_eq!(verdict(&mut c), (REFUSED, true));
    c.player_mut().authority = Authority::AuthorityGameMaster;
    assert_eq!(verdict(&mut c), (LANDS, false));
}

/// The release judges the skill itself too: an open cast of a skill that closed meanwhile, a skill that
/// is no player's, and an unknown one.
#[test]
fn a_release_needs_the_active_skill() {
    let mut c = archer(ID, 1, 100, 1_000_000);
    c.player_mut().skill_bar.clear();
    let monster = c.w.monster_actor();
    c.send(targeted(CASTING, ID, monster));
    c.wait(CAST_TIME);
    c.player_mut().skill_points = [0; 11];
    c.w.send(CASTER, release_msg(ID, Some(monster)));
    c.w.step();
    c.wait(Duration::from_millis(200));
    assert_eq!(c.count(ARROW_ITEM), 10, "nothing paid");
    assert_eq!(c.monster_hp(), 1_000_000);
}

/// K390 (3): a skill of an event level's fixed bar (`content.event_default_skill`, the mount race's Blink) has no
/// class and no item, so it is no player's anywhere else; the riders of a room of that event cast it.
#[test]
fn an_event_levels_bar_skill_is_cast_inside_its_room_only() {
    use ro_content::event::definition::EventDefinitionRow;
    use ro_content::event::{EventRows, EventSkillRow};
    use ro_content::{MagicId, ValueStatus};
    use ro_game::world::{HomePlace, RoomKey, RoomPlace, RoomSeat};
    use ro_util::{EventId, ZoneId};
    const RACE: EventId = EventId(-8);
    let (mut base, effects) = skill(1125, 0, 0);
    // A page of no class and no item: what a race skill is.
    base.skill_page_id = 7;
    base.class = None;
    base.category = None;
    let event = EventDefinitionRow {
        event: RACE,
        code: "race".to_owned(),
        name: "Race".to_owned(),
        module: "seasonal".to_owned(),
        room_type: None,
        zone: Some(crate::common::dorion().zone_id),
        run_mode: "attach".to_owned(),
        minimum_level: None,
        maximum_level: None,
        minimum_battle_point: None,
        duration_minutes: None,
        preparation_minutes: None,
        pause_minutes: None,
        winning_score: None,
        priority: 0,
        exclusive_group: None,
        rule_override: "{}".to_owned(),
        configuration: "{}".to_owned(),
        configuration_version: 1,
        is_enabled: true,
        row_status: ValueStatus::Guessed,
    };
    let bar = EventSkillRow {
        level_name: "L_Dorion".to_owned(),
        position: 0,
        magic: MagicId(ID),
    };
    let mut c = Cast::with_content(vec![(base, effects)], 20_000, |builder| {
        builder.events(EventRows {
            definitions: vec![event],
            default_skills: vec![bar],
            ..EventRows::default()
        })
    });
    c.player_mut().skill_bar.clear();
    assert_eq!(
        verdict(&mut c),
        (REFUSED, true),
        "no player's outside the room"
    );
    let zone = ZoneId(crate::common::DORION);
    c.player_mut().room = Some(RoomSeat {
        run: ro_db::EventRoomRunId(1),
        key: RoomKey { zone, room: 1 },
        event: RACE,
        room_type: ro_protocol::enums::RoomType::Event,
        team: None,
        home: HomePlace {
            zone,
            channel: None,
            place: RoomPlace {
                position: glam::Vec3::ZERO,
                rotation_yaw: 0.0,
            },
        },
    });
    assert_eq!(verdict(&mut c), (LANDS, false), "a rider casts it");
}
