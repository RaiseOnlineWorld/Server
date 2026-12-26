//! The fields the client's damage bodies read, under their reflected names (plan Phase 3 Task 24;
//! `formulas-attack-defence.md` (`fad`) §0.3, `formulas-skill-damage.md` (`fsd`) §2).
//!
//! [`CombatFields`] is one unit's side of a hit: the attacker's or the target's. Every field the
//! specifications mark **OPEN** (no reflected name, writer not read; `fad` §0.3 second table,
//! `fsd` O-7) is a named input with its neutral value (K141 porting rule 7): 0, or 100 for a
//! percent; no behaviour hangs on it until its writer is read. Task 28's buffs write the inputs whose
//! writer it names ([`crate::buff::fields`]): a player's through the recalc and the resistances and
//! weapon-kind percents here, a monster's (which has no recalc) here.
//!
//! A monster's fields are what `InitMonsterInfo` (`0x145797A70`) copies from its stat row (`fpl`
//! §9.2): `m_sTotalHit` ← `damage`, `m_sTotalAc` ← `defense`, the two rates as `f32`, the six
//! resistances, the weapon-kind row, the family type (`+0xF14`) and the rank (`+0xF18`). A player's
//! come from the stat recalc of Task 22 (`Player::derived`, [`player_fields`]).

use std::time::Instant;

use ro_content::{ItemTable, NpcStat};
use ro_db::SKILL_POINT_COLUMNS;
use ro_protocol::enums::{SkillPointCategory, UnitType};

pub use super::parts::{
    BaseStats, ClassCategory, DrainChances, Equipment, ExternalBonuses, ExtraBonus, SLOT_FAIRY,
    SLOT_FOOT_BANGLE, SLOT_WEAPON_LEFT, SLOT_WEAPON_RIGHT, TypeBonus, WeaponColumn, WeaponDefence,
    WornItem, WornRow,
};
use crate::item::{Container, SlotRef};
use crate::player::Player;
use crate::player::stats::SlotBonus;

/// The neutral value of a percent input (`fad` §0.3: "neutral 100").
pub const NEUTRAL_PERCENT: i32 = 100;
/// The neutral value of a percent byte input.
pub const NEUTRAL_PERCENT_BYTE: u8 = 100;

/// The inputs of a player's HP change (`fsd` §7.4) besides HP and mana. Each OPEN one is 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HpInputs {
    /// OPEN(`+0x183C`): a fixed amount that replaces any incoming amount; 0 = none.
    pub fixed_override: i32,
    /// `m_bMirrorDamage`.
    pub mirror_damage: bool,
    /// `m_byMirrorAmount`.
    pub mirror_amount: i32,
    /// `PartID`: the party; −1 = none (parties are Phase 6).
    pub party_id: i32,
    /// OPEN(`+0x15D1`): damage is paid from MP first.
    pub mana_first: bool,
    /// `m_bManaAbsorb`.
    pub mana_absorb: i32,
    /// `m_bManaAbsorbtime`.
    pub mana_absorb_time: i32,
    /// OPEN(`+0x15CC`): the damage reduction percent.
    pub reduction_percent: i16,
    /// OPEN(`+0x15CE`): the chance of the reduction out of 100.
    pub reduction_chance: i16,
    /// `+0x30E3` = `GetSkillPoint(7)` (`0x1455386D0`: `pawn[0x30DC + index]`; G-P3-73): the points of the
    /// third tree (`SkillPointCategory::SkillPointCat3`), the counter of the rogue passive.
    pub rogue_passive_points: u8,
    /// `+0x30E4` = `GetSkillPoint(8)`: the points of the master tree
    /// (`SkillPointCategory::SkillPointMaster`), the counter of the 85 % and 90 % passives.
    pub defence_passive_points: u8,
    /// `UserEventDamage`: replaces a damaging amount when not 0.
    pub user_event_damage: i32,
    /// `m_bIsUndead`: healing hurts.
    pub is_undead: bool,
    /// `m_bResHpType` (`PlayerResHpType`): 1 sitting, 2 dead.
    pub res_hp_type: u8,
    /// OPEN(`+0xAF8 == source`): the pointer field `+0xAF8` names the source of the hit, so a lethal
    /// hit leaves 101 HP (`fsd` §7.4 step 9; its writer was not read, O-7). Neutral false.
    pub keeps_alive_against_source: bool,
}

impl HpInputs {
    /// The neutral inputs with the counters of the class passives a character with the skill points
    /// `points` has. The skill matrix probes the passives with it ([`crate::audit`], K224).
    pub fn with_points(points: &[i32; SKILL_POINT_COLUMNS]) -> Self {
        Self {
            rogue_passive_points: skill_point(points, SkillPointCategory::SkillPointCat3),
            defence_passive_points: skill_point(points, SkillPointCategory::SkillPointMaster),
            ..Self::default()
        }
    }
}

/// `PartID` of a unit without a party.
pub const NO_PARTY: i32 = -1;

impl Default for HpInputs {
    fn default() -> Self {
        Self {
            fixed_override: 0,
            mirror_damage: false,
            mirror_amount: 0,
            party_id: NO_PARTY,
            mana_first: false,
            mana_absorb: 0,
            mana_absorb_time: 0,
            reduction_percent: 0,
            reduction_chance: 0,
            rogue_passive_points: 0,
            defence_passive_points: 0,
            user_event_damage: 0,
            is_undead: false,
            res_hp_type: 0,
            keeps_alive_against_source: false,
        }
    }
}

/// One unit's side of a hit (module documentation). [`Default`] is a level-0 player with every
/// input at its neutral value.
#[derive(Debug, Clone, PartialEq)]
pub struct CombatFields {
    /// `m_unitType` (`+0xF00`).
    pub unit_type: UnitType,
    /// `PlayerClass` (`+0x1296`, one byte).
    pub class_id: u8,
    /// `m_bLevel`.
    pub level: u8,
    /// `m_bAuthority` (`AuthorityTypes`): 0 game master, 1 player, 250 limited game master.
    pub authority: u8,
    /// `hp`.
    pub hp: i32,
    /// `MaxHp`.
    pub max_hp: i32,
    /// `mana`.
    pub mana: i32,
    /// `MaxMana`.
    pub max_mana: i32,
    /// The base stats.
    pub base: BaseStats,
    /// `m_sTotalHit`: the displayed attack.
    pub total_hit: i32,
    /// `m_sTotalAc`: the displayed defence.
    pub total_ac: i32,
    /// `m_fTotalHitrate`.
    pub hit_rate: f32,
    /// `m_fTotalEvasionrate`.
    pub evasion_rate: f32,
    /// `m_HandAttack`.
    pub hand_attack: i32,
    /// `m_bAttackAmount` (percent, neutral 100).
    pub attack_amount: u8,
    /// `m_bPlayerAttackAmount` (percent, neutral 100).
    pub player_attack_amount: u8,
    /// `m_bAttackPassive{Warrior,Rogue,Mage,Priest}Amount` (`+0x1509` …), neutral 0.
    pub attack_passive: [u8; 4],
    /// `m_sACAmount`, neutral 0.
    pub ac_amount: i32,
    /// `m_sACPercent`, neutral 100.
    pub ac_percent: i32,
    /// `m_sSpecialPassiveACPercent`, pivot 100.
    pub special_passive_ac_percent: i32,
    /// `+0x29B2 + t`: attack bonus percent by target type.
    pub attack_bonus_by_type: TypeBonus,
    /// `+0x2AB1 + t`: defence bonus percent by attacker type.
    pub defence_bonus_by_type: TypeBonus,
    /// The external title bonuses (`ext`).
    pub external: ExternalBonuses,
    /// `ClanBonuses.MonsterAPBonusValue`.
    pub clan_monster_ap_value: i32,
    /// `ClanBonuses.MonsterAPBonusPercent`.
    pub clan_monster_ap_percent: i32,
    /// `ClanBonuses.MonsterDefBonusPercent`.
    pub clan_monster_ac_percent: i32,
    /// The 3 × 7 weapon-kind block.
    pub weapon_defence: WeaponDefence,
    /// The defence against a staff: no client field (the block has no staff column), written by the staff
    /// defence scrolls (`BuffType` 233 and 234) and read by
    /// [`super::mitigation::staff_defence_damage`] (`guessed`).
    pub staff_defence: i32,
    /// `m_byDaggerRAmount` (percent, neutral 100).
    pub dagger_r_amount: i32,
    /// `m_byBowRAmount` (percent, neutral 100).
    pub bow_r_amount: i32,
    /// `m_sFireR`, `m_sColdR`, `m_sLightningR`, `m_sMagicR`, `m_sDiseaseR`, `m_sPoisonR`.
    pub resistances: [i32; 6],
    /// `m_bResistanceBonus`.
    pub resistance_bonus: u8,
    /// OPEN(`+0x2BB1` … `+0x2BB6`): flat adds to the six resistances, neutral 0.
    pub resistance_add: [u8; 6],
    /// OPEN(`+0x2BB7` … `+0x2BBC`): percent scales of the six resistances, neutral 100.
    pub resistance_scale: [u8; 6],
    /// `+0x30CA + k × 2`: the item bonus totals over all slots; index 8 is the mirror total the
    /// reflect reads (`fsd` §4.4; written by the recalc, `0x1457BF640`).
    pub bonus_totals: [i16; 9],
    /// `+0x30C2`, `+0x30C4`, `+0x30C6`: the HP leech, MP burn and MP leech percents of worn sets.
    pub extra_drains: [i16; 3],
    /// `m_byRogueDamageToxicBoost`, neutral 0.
    pub rogue_toxic_boost: i32,
    /// `m_iAffectDamagePct`, neutral 100.
    pub affect_damage_pct: i32,
    /// OPEN(`+0x1840`): a flat damage added after the halving against a player, neutral 0.
    pub flat_add_against_player: i32,
    /// OPEN(`+0x168`): an engine actor byte the dungeon bonus compares with 3, neutral 0.
    pub engine_kind: u8,
    /// `CurrentRomType` (`RoomType`; 4 = dungeon).
    pub room_type: u8,
    /// `m_IncreaseDungeonMonsterDamageRate`, neutral 0.
    pub dungeon_monster_damage_rate: i32,
    /// `m_IncreaseDamageSuccessRate`, neutral 0.
    pub damage_bonus_chance: i32,
    /// `m_IncreaseDamageRate`, neutral 0.
    pub damage_bonus_rate: i32,
    /// OPEN(`+0x14EC`): the HP-percent threshold of a damage scale, neutral 0.
    pub damage_scale_threshold: i32,
    /// OPEN(`+0x14F0`): the percent of that scale, neutral 0.
    pub damage_scale_percent: i32,
    /// `+0xB90`: the rune critical chance (percent; rune `BOOSTCRITICALDAMAGE`).
    pub rune_critical_chance: i32,
    /// OPEN(`+0x1BF8`): when the rune critical is ready again.
    pub rune_critical_ready_at: Option<Instant>,
    /// `+0xB98`: the flat damage added after every multiplier (rune `BOOSTEVERYDAMAGE`).
    pub flat_add: i32,
    /// OPEN(`+0x14E4`): the one-shot percent of the damage burned from the target's MP.
    pub mana_burn_percent: i32,
    /// The magic power of the guessed magic damage (HDKO's `sMagicAmount`; percent, neutral 100).
    pub magic_power: i32,
    /// `m_bBlockPhysical`.
    pub block_physical: bool,
    /// `m_bBlockMagic`.
    pub block_magic: bool,
    /// OPEN(`+0x14D4`): 1 or 3 on the target refuses a basic attack, 2 or 3 on the attacker.
    pub basic_attack_block: i32,
    /// OPEN(`+0x14D8`): the hits a defensive skill still absorbs.
    pub absorb_count: i32,
    /// `m_bWeaponsDisabled`.
    pub weapons_disabled: bool,
    /// `+0xF14`: a non-player's family type (`m_byFamilyType`, `fpl` §9.2).
    pub family_type: i32,
    /// `+0xF18`: a non-player's rank (`m_byRank`, `fpl` §9.2); `0xFF` = "special monster".
    pub rank: i32,
    /// The weapons and the two other slots `GetMagicDamage` reads.
    pub equipment: Equipment,
    /// `m_fRAttackSpeedMult`: an input of value 1.0 until Task 28 names its writer.
    pub attack_speed_mult: f32,
    /// A player's HP-change inputs.
    pub hp_inputs: HpInputs,
}

impl Default for CombatFields {
    fn default() -> Self {
        Self {
            unit_type: UnitType::UnitPlayer,
            class_id: 0,
            level: 0,
            authority: AUTHORITY_PLAYER,
            hp: 0,
            max_hp: 0,
            mana: 0,
            max_mana: 0,
            base: BaseStats::default(),
            total_hit: 0,
            total_ac: 0,
            hit_rate: 0.0,
            evasion_rate: 0.0,
            hand_attack: 0,
            attack_amount: NEUTRAL_PERCENT_BYTE,
            player_attack_amount: NEUTRAL_PERCENT_BYTE,
            attack_passive: [0; 4],
            ac_amount: 0,
            ac_percent: NEUTRAL_PERCENT,
            special_passive_ac_percent: NEUTRAL_PERCENT,
            attack_bonus_by_type: TypeBonus::default(),
            defence_bonus_by_type: TypeBonus::default(),
            external: ExternalBonuses::default(),
            clan_monster_ap_value: 0,
            clan_monster_ap_percent: 0,
            clan_monster_ac_percent: 0,
            weapon_defence: WeaponDefence::default(),
            staff_defence: 0,
            dagger_r_amount: NEUTRAL_PERCENT,
            bow_r_amount: NEUTRAL_PERCENT,
            resistances: [0; 6],
            resistance_bonus: 0,
            resistance_add: [0; 6],
            resistance_scale: [NEUTRAL_PERCENT_BYTE; 6],
            bonus_totals: [0; 9],
            extra_drains: [0; 3],
            rogue_toxic_boost: 0,
            affect_damage_pct: NEUTRAL_PERCENT,
            flat_add_against_player: 0,
            engine_kind: 0,
            room_type: 0,
            dungeon_monster_damage_rate: 0,
            damage_bonus_chance: 0,
            damage_bonus_rate: 0,
            damage_scale_threshold: 0,
            damage_scale_percent: 0,
            rune_critical_chance: 0,
            rune_critical_ready_at: None,
            flat_add: 0,
            mana_burn_percent: 0,
            magic_power: NEUTRAL_PERCENT,
            block_physical: false,
            block_magic: false,
            basic_attack_block: 0,
            absorb_count: 0,
            weapons_disabled: false,
            family_type: 0,
            rank: 0,
            equipment: Equipment::default(),
            attack_speed_mult: 1.0,
            hp_inputs: HpInputs::default(),
        }
    }
}

/// `AuthorityTypes::AUTHORITY_PLAYER`.
const AUTHORITY_PLAYER: u8 = 1;

impl CombatFields {
    /// Whether the unit is a player (`m_unitType == UnitPlayer`).
    pub fn is_player(&self) -> bool {
        self.unit_type == UnitType::UnitPlayer
    }

    /// `isDead` (`fpl` §0.3: the virtual at `+0x1060` = `0x14558B650` = `GetHealth() <= 0`).
    pub fn is_dead(&self) -> bool {
        self.hp <= 0
    }

    /// The class category.
    pub fn category(&self) -> ClassCategory {
        ClassCategory::of(self.class_id)
    }

    /// A monster's fields as `InitMonsterInfo` fills them from `stat` (`fpl` §9.2), with its
    /// current vitals. A NULL column is 0 (a row without a value is not combat ready and never
    /// spawns, Task 14).
    pub fn monster(stat: &NpcStat, hp: i32, max_hp: i32, mana: i32, max_mana: i32) -> Self {
        let value = |v: Option<ro_content::Stat<i32>>| v.map_or(0, |s| s.value);
        let rate = |v: Option<ro_content::Stat<f32>>| v.map_or(0.0, |s| s.value);
        let r = &stat.resistances;
        let w = &stat.weapon_resistances;
        Self {
            unit_type: UnitType::UnitMonster,
            level: u8::try_from(value(stat.level)).unwrap_or(u8::MAX),
            hp,
            max_hp,
            mana,
            max_mana,
            total_hit: value(stat.damage),
            total_ac: value(stat.defense),
            hit_rate: rate(stat.hit_rate),
            evasion_rate: rate(stat.evade_rate),
            resistances: [
                value(r.fire),
                value(r.cold),
                value(r.lightning),
                value(r.magic),
                value(r.disease),
                value(r.poison),
            ],
            weapon_defence: WeaponDefence {
                rows: [
                    [
                        value(w.dagger),
                        value(w.sword),
                        value(w.axe),
                        value(w.mace),
                        value(w.spear),
                        value(w.bow),
                        value(w.jamadar),
                    ],
                    [0; 7],
                    [0; 7],
                ],
            },
            family_type: value(stat.family_type),
            rank: value(stat.rank),
            ..Self::default()
        }
    }
}

/// The worn item of `slot` of `player` with its content row; an empty slot or an item the content
/// does not hold is an empty [`WornItem`].
pub fn worn(player: &Player, items: &ItemTable, slot: u16) -> WornItem {
    let Some(at) = SlotRef::new(Container::Equipment, slot) else {
        return WornItem::default();
    };
    let Some(item) = player.inventory.get(at) else {
        return WornItem::default();
    };
    items
        .get(item.item)
        .map_or_else(WornItem::default, |def| WornItem::of(def, item.duration))
}

/// `Kind / 10` of a bow and a crossbow.
const BOW_KIND_GROUP: u8 = 7;

/// Whether `player` holds a bow in either hand.
pub fn wields_bow(player: &Player, items: &ItemTable) -> bool {
    [SLOT_WEAPON_RIGHT, SLOT_WEAPON_LEFT]
        .into_iter()
        .any(|slot| {
            let held = worn(player, items, slot);
            held.item_num != 0 && held.row.kind_group() == BOW_KIND_GROUP
        })
}

/// A player's fields: the values of Task 22's stat recalc (`Player::derived`, `fad` §1; G-P3-62):
/// `m_sTotalHit`, `m_sTotalAc`, the two rates, `m_HandAttack`, the six resistances, row 0 of the
/// weapon-kind block and `m_bResistanceBonus`; `m_sACAmount` from the player's combat values; the
/// worn items as the bodies read them; the runes', sets' and titles' bonuses of the recalc (Phase 4
/// Task 12); the HP change's skill-point counters (G-P3-73) and posture
/// (`m_bResHpType`, the player's `activity.posture`). The buffs' inputs that the recalc does not
/// take are written last (Task 28, [`crate::buff::fields::write_player_fields`]).
pub fn player_fields(player: &Player, items: &ItemTable) -> CombatFields {
    let stats = &player.stats;
    let byte = |v: i32| u8::try_from(v.clamp(0, i32::from(u8::MAX))).unwrap_or(u8::MAX);
    let derived = &player.derived;
    let r = &derived.resistances;
    let w = &derived.weapon_defense;
    let gear = &derived.gear;
    let [right, left, foot_bangle, fairy] = gear.slots;
    // The slots' elemental and drain amounts are those the recalc wrote: an item that does not count
    // has none, and an item's own set row adds its drains.
    let with = |slot, bonus: SlotBonus| {
        let mut item = worn(player, items, slot);
        item.row.bonus = bonus.amounts;
        item.drains = bonus.drains;
        item
    };
    let equipment = Equipment {
        right: with(SLOT_WEAPON_RIGHT, right),
        left: with(SLOT_WEAPON_LEFT, left),
        foot_bangle: with(SLOT_FOOT_BANGLE, foot_bangle),
        fairy: with(SLOT_FAIRY, fairy),
    };
    let mut fields = CombatFields {
        unit_type: UnitType::UnitPlayer,
        class_id: player.class as u8,
        level: byte(player.level),
        authority: player.authority as u8,
        hp: player.unit.health,
        max_hp: player.unit.max_health,
        mana: player.unit.mana,
        max_mana: player.unit.max_mana,
        base: BaseStats {
            strength: byte(stats.strength),
            stamina: byte(stats.stamina),
            dexterity: byte(stats.dexterity),
            intelligence: byte(stats.intelligence),
            charisma: byte(stats.charisma),
        },
        // Phase 8 Task 22c: the attack a GM added (0 unless one did; guessed from the name).
        total_hit: derived.total_hit.saturating_add(player.gm_added_attack),
        total_ac: derived.total_ac,
        hit_rate: derived.hit_rate,
        evasion_rate: derived.evasion_rate,
        hand_attack: derived.hand_attack,
        ac_amount: player.combat.ac_amount,
        resistances: [r.fire, r.cold, r.lightning, r.magic, r.disease, r.poison],
        resistance_bonus: derived.resistance_bonus,
        weapon_defence: WeaponDefence {
            rows: [
                [w.dagger, w.sword, w.axe, w.mace, w.spear, w.bow, w.jamadar],
                [0; 7],
                [0; 7],
            ],
        },
        attack_bonus_by_type: gear.attack_by_type,
        defence_bonus_by_type: gear.defence_by_type,
        external: player.external.clone(),
        clan_monster_ap_percent: player.clan_bonuses.monster_attack_percent,
        clan_monster_ac_percent: player.clan_bonuses.monster_defence_percent,
        bonus_totals: gear.totals,
        extra_drains: gear.set_drains,
        dungeon_monster_damage_rate: gear.set.dungeon_monster_damage_rate,
        damage_bonus_chance: gear.set.damage_success_rate,
        damage_bonus_rate: gear.set.damage_rate,
        rune_critical_chance: gear.rune.critical_damage,
        flat_add: gear.rune.every_damage,
        equipment,
        hp_inputs: HpInputs {
            res_hp_type: u8::from(player.activity.posture),
            mana_first: player
                .unit
                .buffs
                .get(crate::buff::BuffType::MANA_FIRST)
                .is_some(),
            ..HpInputs::with_points(&player.skill_points)
        },
        ..CombatFields::default()
    };
    if !player.unit.buffs.is_empty() {
        let inputs = crate::buff::fields::field_inputs(&player.unit.buffs.terms());
        crate::buff::fields::write_player_fields(&inputs, &mut fields);
    }
    fields
}

/// `GetSkillPoint(index)` (`0x1455386D0`: the byte `pawn[0x30DC + index]`, `index < 11`; G-P3-73):
/// the character's `skill_point{index}`, whose columns follow the client's array 0-based (index 0 the
/// unspent points, 5 … 8 the categories of `SkillPointCategory`; the golden
/// `captured_skill_point_columns_follow_the_clients_array`), clamped to the byte's `0 ..= 255`.
fn skill_point(points: &[i32; SKILL_POINT_COLUMNS], category: SkillPointCategory) -> u8 {
    let points = points
        .get(usize::from(u8::from(category)))
        .copied()
        .unwrap_or(0);
    u8::try_from(points.clamp(0, i32::from(u8::MAX))).unwrap_or(u8::MAX)
}
