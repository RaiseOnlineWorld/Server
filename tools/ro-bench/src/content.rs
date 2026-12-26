//! The content of the simulated zones, built in memory: one zone, one monster, one potion, three
//! skills and, for a town, the placed NPCs. **Every value here is made up for the measurement** and
//! none may be copied into game content. What matters for the cost is how many bodies, channels and
//! records there are, not what they are called.

use crate::scenario::{Place, ZonePlan, level_npc_position, monster_home};
use anyhow::{Context, Result, anyhow};
use glam::Vec3;
use ro_content::test_support::ContentBuilder;
use ro_content::{
    AggroTrigger, AiProfile, BehaviorSpeeds, BoxMode, CastRange, CharacterClass, ClassCoefficient,
    ClassStart, Content, DamagePercentSetting, DamageReaction, DropRate, DropReward, DropSlotDef,
    EnumBehaviorType, EnumIdleType, EnumScanType, GiveUp, GroupSetting, Item, ItemBase, ItemDef,
    LevelActor, LevelSelection, MagicBase, MagicEffect, MagicId, MagicServerSetting, MagicType1,
    MagicType3, Nation, NpcInitSeed, NpcStat, NpcTemplate, PerClass, Placement, PlayerClass, Race,
    RawAiDelay, RawAiSpeed, RawAreaRange, RawAttackDelay, RawBoxLife, RawCastTime, RawItemGroup,
    RawSuccessRate, Rotation, RuneLayout, SkillPointCategory, SkillWait, SpawnEntryDef,
    SpawnGroupRef, SpawnPointDef, SpawnPointId, SpawnerClass, Stat, TagTrigerGroup, ValueStatus,
    Wander, ZoneDefinition, ZoneLevel,
};
use ro_protocol::enums::{EMagicEtcTypes, RoomType, SkillMoral, ZoneAbilityType};
use ro_protocol::udp;
use ro_util::{ClientBuild, Exp, ItemId, NpcId, ZoneId};
use std::time::Duration;

/// The build the content names (the protocol crate's catalog build).
const BUILD: &str = "2026-12-04";
/// The one zone of every simulated instance.
pub const ZONE: ZoneId = ZoneId(7000);
/// Its level.
const LEVEL: &str = "/Game/Maps/Dorion/L_Dorion";
/// The level of every simulated character.
pub const CHARACTER_LEVEL: i32 = 60;
/// The highest level of the experience table.
const LEVELS: i32 = 85;
/// The monster.
const MONSTER: NpcId = NpcId(52_021);
/// The placed NPC of a town.
const TOWN_NPC: NpcId = NpcId(7114);
/// The potion a monster always drops, beside its gold.
const POTION: ItemId = ItemId(389_010_000);
/// The classes of the simulated characters: the warriors of the first and the second nation.
pub const CLASSES: [PlayerClass; 2] = [PlayerClass::Warlord, PlayerClass::ProteanKnight];
/// The step between the magic ids of two classes: a skill's id is its class number followed by six
/// digits of its own.
const CLASS_MAGIC_ID_STEP: i32 = 1_000_000;
/// The width of a skill page id: class number × 10 + category (`magic.md` 4.2).
const SKILL_PAGES_PER_CLASS: i32 = 10;
/// The cooldown of [`Skill::Bolt`] and [`Skill::StrongBolt`].
pub const BOLT_COOLDOWN: Duration = Duration::from_millis(1500);
/// The cooldown of [`Skill::Sweep`].
pub const SWEEP_COOLDOWN: Duration = Duration::from_secs(5);

/// One of the three skills of every simulated character. A player casts only the skills of its own
/// class (K221: the class skills a player has open; a skill without a class is an item's, a mount's
/// or a pet's, and no other is a player's), so every class has its own copy of each, a free skill of
/// the class's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skill {
    /// A single-target spell that hurts a player very little: a war lasts the whole run.
    Bolt,
    /// A single-target spell that kills a monster in two casts ([`MONSTER_HEALTH`]).
    StrongBolt,
    /// A melee skill that hits every enemy around its target.
    Sweep,
}

impl Skill {
    /// All three, in the order of the skill bar.
    pub const ALL: [Self; 3] = [Self::Bolt, Self::StrongBolt, Self::Sweep];

    /// Its number among the skills of one class.
    const fn number(self) -> i32 {
        match self {
            Self::Bolt => 1_001,
            Self::StrongBolt => 2_001,
            Self::Sweep => 3_001,
        }
    }

    /// Its magic id for `class`: 106_001_001 is the bolt of a warlord (class 106).
    pub fn id(self, class: PlayerClass) -> i32 {
        i32::from(u8::from(class))
            .saturating_mul(CLASS_MAGIC_ID_STEP)
            .saturating_add(self.number())
    }
}

/// The range of the bolts, in metres.
pub const BOLT_RANGE_M: f32 = 25.0;
/// The health of a monster: two strong bolts take it, with room for one regeneration step between them
/// (`MonsterRegenPercent`, 5 % of it). A class skill's damage is the server's magic damage F9 (the
/// `ro-game` `magic::type3::magic_damage`), not its row's amount: an unarmed warrior's attack (about 4)
/// adds nothing against the monster's defence, so every bolt hits for the constant part alone, the
/// caster's magic power 100 halved for a warrior, 50. A monster of 1,000 took twenty casts and none
/// died in a run (the `full` test `a_war_hurts_and_a_field_gives_loot`).
const MONSTER_HEALTH: i32 = 90;

fn guessed<T>(value: T) -> Option<Stat<T>> {
    Some(Stat {
        value,
        status: ValueStatus::Guessed,
    })
}

const NO_ROTATION: Rotation = Rotation {
    pitch_deg: 0.0,
    yaw_deg: 0.0,
    roll_deg: 0.0,
};

/// The content of one instance of `plan` with `players` players.
///
/// # Errors
/// Rows the loader's rules refuse.
pub fn content(plan: &ZonePlan, players: usize) -> Result<Content> {
    let build = ClientBuild::new(BUILD).map_err(|e| anyhow!("client build {BUILD}: {e}"))?;
    let mut b = ContentBuilder::new(build)
        .zone(zone_definition(plan))
        .zone_level(ZoneLevel {
            zone_id: ZONE,
            level_path: LEVEL.to_owned(),
            map_name: None,
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Guessed,
        })
        .class_coefficient(coefficient(PlayerClass::Warlord))
        .class_coefficient(coefficient(PlayerClass::ProteanKnight))
        .class_start(class_start(
            Race::OrcWarriorMale,
            Nation::Karus,
            PlayerClass::Warlord,
        ))
        .class_start(class_start(
            Race::HumanWarriorMale,
            Nation::Elmorad,
            PlayerClass::ProteanKnight,
        ))
        .item_base(ItemBase {
            item_base_id: POTION,
            extension_number: 0,
        })
        .item_def(potion())
        .npc(monster_template())
        .npc_stat(monster_stat())
        .ai_profile(MONSTER, monster_profile())
        .drop_link(MONSTER, MONSTER.0)
        .drop_slot(
            MONSTER.0,
            DropSlotDef {
                reward: DropReward::Item(POTION),
                rate: Some(DropRate(10_000)),
                rune_layout: RuneLayout::None,
            },
        )
        .level_actor(
            LEVEL,
            LevelActor {
                actor_name: "WorldSettings_1".to_owned(),
                actor_class: udp::WORLD_SETTINGS.name.to_owned(),
                npc_id: None,
                placement: None,
            },
        );
    for level in 1..=LEVELS {
        b = b.level(level, Exp(1_000_000_000));
    }
    for class in CLASSES {
        for skill in Skill::ALL {
            let (base, row) = magic(skill, class);
            b = b.magic_def(base, [row]);
        }
    }
    if plan.level_npcs > 0 {
        b = b.npc_init_seed(town_npc_seed());
    }
    for n in 0..plan.level_npcs {
        b = b.level_actor(
            LEVEL,
            LevelActor {
                actor_name: format!("BenchNpc{n:04}"),
                actor_class: udp::NPC_C.name.to_owned(),
                npc_id: Some(TOWN_NPC),
                placement: Some(Placement {
                    location_cm: level_npc_position(n, plan.level_npcs),
                    rotation: NO_ROTATION,
                }),
            },
        );
    }
    for n in 0..plan.monsters(players) {
        b = b.spawn_point(spawn_point(n, monster_home(plan, n, players)));
    }
    b.build().context("the content of the simulated zone")
}

fn zone_definition(plan: &ZonePlan) -> ZoneDefinition {
    ZoneDefinition {
        zone_id: ZONE,
        zone_name: "Bench".to_owned(),
        zone_packet_name: "Bench".to_owned(),
        room_type: RoomType::None,
        event_room_type: None,
        dungeon_type: None,
        zone_type: ZoneAbilityType::ZoneAbilityNeutral,
        zone_flags: 0,
        tariff: 10,
        minimum_level: 1,
        maximum_level: i16::try_from(LEVELS).unwrap_or(i16::MAX),
        general_chat_id: ZONE.0,
        trade_chat_id: ZONE.0,
        loyalty_source: 0,
        loyalty_target: 0,
        is_pvp_coin_drop: false,
        is_add_loyalty_monthly: false,
        is_trade_other_nation: false,
        is_trade_same_nation: true,
        trade_player_merchant: 1,
        is_talk_other_nation: false,
        is_talk_same_nation: true,
        is_attack_same_nation: false,
        is_attack_other_nation: plan.place == Place::War,
        is_war_zone: false,
        is_friendly_npc: false,
        is_clan_update: true,
        // No spawn protection: a player fights as soon as it is in.
        is_blink_enabled: false,
        is_player_kill_zone: false,
        is_player_kill_event_zone: false,
        is_event_zone: false,
        is_block_pawn: false,
        maximum_users: 1000,
        row_status: ValueStatus::Guessed,
    }
}

/// Health factor 0.1: at [`CHARACTER_LEVEL`] every character reaches the health cap.
fn coefficient(class: PlayerClass) -> ClassCoefficient {
    ClassCoefficient {
        class_code: i32::from(u8::from(class)),
        short_sword: 0.0,
        sword: 0.0,
        axe: 0.0,
        club: 0.0,
        spear: 0.0,
        pole: 0.0,
        staff: 0.0,
        bow: 0.0,
        jamadar: 0.0,
        health_factor: 0.1,
        intelligence_mana_factor: 0.0,
        stamina_mana_factor: 0.003,
        defense_factor: 1.0,
        hit_rate: 0.0,
        evasion_rate: 0.0,
    }
}

/// The start stats of the warriors: strength, stamina, dexterity, intelligence, charisma.
pub const STATS: [i32; 5] = [70, 70, 60, 50, 40];

fn class_start(race: Race, nation: Nation, class: PlayerClass) -> ClassStart {
    let [strength, stamina, dexterity, intelligence, charisma] = STATS;
    ClassStart {
        race,
        nation,
        character_class: CharacterClass::Warrior,
        class,
        strength,
        stamina,
        dexterity,
        intelligence,
        charisma,
        stat_points: 10,
        stat_status: ValueStatus::Guessed,
        maximum_health: 41,
        maximum_mana: 21,
        vital_status: ValueStatus::Guessed,
        zone_id: ZONE,
        location_cm: Vec3::ZERO,
        rotation_yaw_deg: 0.0,
        random_radius_cm: 0.0,
    }
}

fn potion() -> ItemDef {
    ItemDef::from_item(Item {
        item_id: POTION,
        extension_number: 0,
        name: String::new(),
        kind: 0,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 0,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 0,
        countable: 1,
    })
}

fn monster_template() -> NpcTemplate {
    NpcTemplate {
        npc_id: MONSTER,
        name: "Benchmonster".to_owned(),
        actor_class_path: "/Game/MMO/AI/AIBehaviorToolkit/Blueprints/BP_NPC_Base.BP_NPC_Base_C"
            .to_owned(),
        skeletal_mesh_path: String::new(),
        animation_instance_path: String::new(),
        capsule_height_cm: 90.0,
        capsule_radius_cm: 40.0,
        pawn_capsule_height_cm: 90.0,
        pawn_capsule_radius_cm: 40.0,
        scale_x: 1.0,
        scale_y: 1.0,
        scale_z: 1.0,
        family_type: 0,
        npc_title: 0,
        is_target_select_disabled: false,
        box_life: RawBoxLife(0.0),
    }
}

fn monster_stat() -> NpcStat {
    NpcStat {
        level: guessed(10),
        maximum_health: guessed(MONSTER_HEALTH),
        maximum_mana: guessed(0),
        damage: guessed(20),
        defense: guessed(15),
        hit_rate: guessed(10.0),
        evade_rate: guessed(10.0),
        attack_delay: guessed(RawAttackDelay(1500.0)),
        money: guessed(100.0),
        box_mode: guessed(BoxMode::Shared),
        ..NpcStat::empty(MONSTER)
    }
}

/// A monster that attacks a player within 5 m, fights back and wanders.
fn monster_profile() -> AiProfile {
    AiProfile {
        // A profile goes by its template id only when its row name is that id.
        row_name: MONSTER.0.to_string(),
        initial_behavior: EnumBehaviorType::Idle,
        aggro: Some(AggroTrigger {
            distance_cm: 500.0,
            actor_tag: "Player".to_owned(),
            scan_type: EnumScanType::Dusman,
            line_of_sight: false,
            to: EnumBehaviorType::AttackMelee,
        }),
        on_damage: DamageReaction::Attack,
        give_up: Some(GiveUp {
            distance_cm: 5000.0,
            to: EnumBehaviorType::Idle,
        }),
        ranged_switch: None,
        ranged_give_up: None,
        melee_distance_cm: 500.0,
        ranged_distance_cm: 1000.0,
        flee_distance_cm: 1000.0,
        speeds: BehaviorSpeeds {
            idle: Some(RawAiSpeed(300.0)),
            attack_melee: Some(RawAiSpeed(700.0)),
            attack_ranged: Some(RawAiSpeed(600.0)),
            flee: Some(RawAiSpeed(600.0)),
            ..BehaviorSpeeds::default()
        },
        leash_cm: Some(7000),
        wander: Wander {
            kind: EnumIdleType::Stationary,
            radius_cm: 1500.0,
            delay: RawAiDelay(5.0),
        },
        group: GroupSetting {
            kind: TagTrigerGroup::NoGroup,
            radius_cm: 2000.0,
        },
        consideration_radius_cm: 3500.0,
        attack_requires_line_of_sight: false,
        skill_wait: Some(SkillWait {
            melee_min: RawAiDelay(1.0),
            melee_max: RawAiDelay(20.0),
            ranged_min: RawAiDelay(1.0),
            ranged_max: RawAiDelay(20.0),
        }),
        turns: Vec::new(),
        casts: Vec::new(),
        melee_attack_montage_count: 2,
    }
}

fn spawn_point(n: usize, at: Vec3) -> SpawnPointDef {
    SpawnPointDef {
        id: SpawnPointId {
            level_path: LEVEL.to_owned(),
            slot_object_name: format!("BenchSlot{n:05}"),
        },
        class: SpawnerClass::FieldSlot,
        group: SpawnGroupRef {
            code: "L_Dorion/level".to_owned(),
            is_enabled: true,
            is_level_group: true,
        },
        placement: Placement {
            location_cm: at,
            rotation: NO_ROTATION,
        },
        radius_cm: 0.0,
        is_enabled: true,
        is_map_npc: true,
        is_dungeon: false,
        entries: vec![SpawnEntryDef {
            npc: MONSTER,
            count: 1,
            respawn_min_ms: 5_000,
            respawn_max_ms: 5_000,
            corpse_ms: 2_000,
        }],
        untimed_entries: Vec::new(),
        locations: Vec::new(),
    }
}

fn town_npc_seed() -> NpcInitSeed {
    NpcInitSeed {
        npc_id: TOWN_NPC,
        name: "Benchnpc".to_owned(),
        npc_type: 0,
        selling_group: 0,
        level: 70,
        title: 0,
        box_drop_type: 0,
        maximum_health: 100_000,
        maximum_mana: Some(2000),
        status: ValueStatus::Guessed,
    }
}

/// The base row and the effect row of `skill` for `class`.
fn magic(skill: Skill, class: PlayerClass) -> (MagicBase, MagicEffect) {
    let id = skill.id(class);
    match skill {
        Skill::Bolt => bolt(id, class, -1),
        Skill::StrongBolt => bolt(id, class, -600),
        Skill::Sweep => sweep(id, class),
    }
}

/// An instant free skill of `class` without cost or item, open from level 0 on.
fn skill(
    id: i32,
    class: PlayerClass,
    target: SkillMoral,
    range: CastRange,
    first: u8,
    cooldown: Duration,
) -> MagicBase {
    let free = SkillPointCategory::SkillPointFree;
    MagicBase {
        magic_id: MagicId(id),
        english_name: format!("Skill {id}"),
        // Class × 10 + the free category; its thousands digit is the class's nation, which the
        // caster's must be (gate 5 of the cast chain).
        skill_page_id: i32::from(u8::from(class))
            .saturating_mul(SKILL_PAGES_PER_CLASS)
            .saturating_add(i32::from(u8::from(free))),
        class: Some(class),
        category: Some(free),
        required_skill_points: 0,
        mana_cost: 0,
        required_item: None,
        needs_unlock: false,
        cast_time: RawCastTime(0.0),
        cooldown,
        cast_range: range,
        target,
        special_type: EMagicEtcTypes::None,
        first_effect_type: first,
        second_effect_type: 0,
        success_rate: RawSuccessRate(100),
        item_group: RawItemGroup(9),
        setting: MagicServerSetting::default(),
    }
}

fn bolt(id: i32, class: PlayerClass, damage: i32) -> (MagicBase, MagicEffect) {
    (
        skill(
            id,
            class,
            SkillMoral::MoralEnemy,
            CastRange::Metres(BOLT_RANGE_M),
            3,
            BOLT_COOLDOWN,
        ),
        MagicEffect::Vital(MagicType3 {
            magic_id: MagicId(id),
            direct_type: 1,
            first_damage: damage,
            damage_over_time: 0,
            radius_cm: 0,
            duration_seconds: 0,
            element: 4,
            end_damage: 0,
            setting: DamagePercentSetting::default(),
        }),
    )
}

fn sweep(id: i32, class: PlayerClass) -> (MagicBase, MagicEffect) {
    let one = PerClass {
        warriors: 1,
        rogues: 1,
        mages: 1,
        priests: 1,
        kurians: 1,
    };
    let none = PerClass {
        warriors: 0,
        rogues: 0,
        mages: 0,
        priests: 0,
        kurians: 0,
    };
    (
        skill(
            id,
            class,
            SkillMoral::MoralAreaEnemyTargetBased,
            CastRange::SelfOrWeapon,
            1,
            SWEEP_COOLDOWN,
        ),
        MagicEffect::Melee(MagicType1 {
            magic_id: MagicId(id),
            attack_type: 1,
            hit_rate: 100,
            hit_percent: 1,
            hit_against: one,
            hit_against_attacker_priests: 1,
            area_range: RawAreaRange(500),
            additional_damage: 0,
            additional_damage_against: none,
            additional_damage_against_attacker_priests: 0,
            combo_damage: 0,
            combo_type: 0,
            setting: DamagePercentSetting::default(),
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::warrior;
    use crate::scenario::Scenario;
    use ro_game::combat::stats::CombatFields;
    use ro_game::magic::settings::MagicSettings;
    use ro_game::magic::type3::magic_damage;
    use ro_game::random_stream::FRandomStream;
    use ro_game::regen::RegenSettings;
    use std::collections::HashSet;

    /// The nation digit of a skill page id: page / 1000 (gate 5 of the cast chain).
    const NATION_DIVISOR: i32 = 1000;
    /// The percent base of `MonsterRegenPercent`.
    const PERCENT: i32 = 100;
    /// The streams a strong bolt is tried with: its spread draws from the caster's stream A.
    const SEEDS: u32 = 64;

    /// K221: a player casts only the open skills of its own class, of its nation's page; a skill
    /// without a class is an item's, a mount's or a pet's. A war whose skills break that rule hurts
    /// nobody (the `full` test `a_war_hurts_and_a_field_gives_loot`).
    #[test]
    fn every_warrior_has_the_three_skills_of_its_own_class_and_nation() {
        let war = Scenario::named("combat").unwrap().zones[0];
        let content = content(&war, 2).unwrap();
        for second_nation in [false, true] {
            let (nation, _, class) = warrior(second_nation);
            for skill in Skill::ALL {
                let def = content.magic.get(MagicId(skill.id(class))).unwrap();
                let base = &def.base;
                assert_eq!(base.class, Some(class), "{skill:?}");
                assert_eq!(
                    base.category,
                    Some(SkillPointCategory::SkillPointFree),
                    "{skill:?}"
                );
                assert_eq!(base.required_skill_points, 0, "{skill:?}");
                assert!(!base.needs_unlock, "{skill:?}");
                assert_eq!(
                    base.skill_page_id / SKILL_PAGES_PER_CLASS,
                    i32::from(u8::from(class)),
                    "{skill:?}"
                );
                assert_eq!(
                    base.skill_page_id / NATION_DIVISOR,
                    i32::from(u8::from(nation)),
                    "{skill:?}"
                );
                assert!(def.first.is_some(), "{skill:?}");
            }
        }
        // Vacuum guard: two classes, six skills, no id shared.
        let ids: HashSet<i32> = CLASSES
            .iter()
            .flat_map(|&class| Skill::ALL.map(|skill| skill.id(class)))
            .collect();
        assert_eq!(ids.len(), 6);
        assert_eq!(Skill::Bolt.id(PlayerClass::Warlord), 106_001_001);
    }

    /// The field gives loot only from dead monsters: two strong bolts of a warrior kill a monster under
    /// the server's magic damage F9, with room for one regeneration step between them. A class skill
    /// deals F9, not its row's amount; with a monster of 1,000 none died in a run (the `full` test
    /// `a_war_hurts_and_a_field_gives_loot`). The caster here has no attack at all (`total_hit` 0), the
    /// least a warrior has: F9 only grows with the attack, so a simulated warrior hits at least as hard.
    #[test]
    fn two_strong_bolts_of_a_warrior_kill_a_monster() {
        let field = Scenario::named("spread").unwrap().zones[0];
        let content = content(&field, 1).unwrap();
        let stat = content.npc_stats.get(MONSTER).unwrap();
        let monster = CombatFields::monster(stat, MONSTER_HEALTH, MONSTER_HEALTH, 0, 0);
        let settings = MagicSettings::from_mechanics(&content.mechanics);
        let regen_percent = RegenSettings::new(&content.mechanics, false).monster_percent;
        let regen_step = MONSTER_HEALTH * regen_percent / PERCENT;
        // Vacuum guard: a monster regenerates, so the margin is real.
        assert!(regen_step > 0);
        let mut casts = 0;
        for class in CLASSES {
            let def = content
                .magic
                .get(MagicId(Skill::StrongBolt.id(class)))
                .unwrap();
            let Some(MagicEffect::Vital(row)) = &def.first else {
                panic!("{class:?}: the strong bolt has no type-3 row");
            };
            let caster = CombatFields {
                class_id: u8::from(class),
                hp: 1,
                max_hp: 1,
                ..CombatFields::default()
            };
            assert!(caster.is_player(), "{class:?}");
            for seed in 0..SEEDS {
                let mut stream = FRandomStream::with_seed(seed);
                let hit = magic_damage(
                    &caster,
                    &monster,
                    row.first_damage,
                    row.element,
                    &mut stream,
                    &settings.magic_damage,
                )
                .unwrap();
                assert!(
                    hit.saturating_mul(-2) >= MONSTER_HEALTH + regen_step,
                    "{class:?}: a strong bolt hits for {hit} of {MONSTER_HEALTH}"
                );
                casts += 1;
            }
        }
        // Vacuum guard: both classes, every seed.
        assert_eq!(casts, CLASSES.len() * usize::try_from(SEEDS).unwrap());
    }
}
