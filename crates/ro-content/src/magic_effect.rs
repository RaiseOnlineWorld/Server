//! The effect rows of a skill (`content.magic_type_1` … `magic_type_9`, `magic_type_18`), each with
//! its operator settings (`magic_type_*_server_setting`, K52), as typed structs.
//!
//! Only columns with a resolved meaning are loaded (R-PROTO-1): the table document's verified columns
//! and those the client's damage core reads (`fsd` §2, §6.2, §6.3, §9). Radius columns are
//! centimetres (`blk3` R3-06 as corrected in ee0f7661: "10 meter radius" = 1000); a column whose unit
//! is open keeps its table number in a raw type.

use crate::magic::MagicId;

/// One value per target class, in the column order of the type tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerClass {
    /// Against Warriors.
    pub warriors: i32,
    /// Against Rogues.
    pub rogues: i32,
    /// Against Mages.
    pub mages: i32,
    /// Against Priests.
    pub priests: i32,
    /// Against Kurians; the damage core also takes it for every non-player target (`fsd` §6.3).
    pub kurians: i32,
}

/// The operator's damage multipliers of a type-1, -2 or -3 row (`magic_type_N_server_setting`);
/// `None` = Rise behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DamagePercentSetting {
    /// `player_damage_percent`.
    pub player_damage_percent: Option<i32>,
    /// `monster_damage_percent`.
    pub monster_damage_percent: Option<i32>,
}

/// `MAGIC_TYPE1`: a weapon skill (`fsd` §6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicType1 {
    /// `magic_id`.
    pub magic_id: MagicId,
    /// `attack_type` (`Type`, u8): 0 = relative hit roll, else a fixed roll; 2 = the alternate base
    /// value (`fsd` §6.2). The meaning of 10, 11, 12 is in the stripped apply.
    pub attack_type: u8,
    /// `hit_rate` (`Hitrate`).
    pub hit_rate: i32,
    /// `hit`: percent of the base value against a non-player target.
    pub hit_percent: i32,
    /// `hit_against_<class>` (`sHitFor…`): the percent against a player of each class.
    pub hit_against: PerClass,
    /// `hit_against_attacker_priests` (`sHitForPriestAttacker`).
    pub hit_against_attacker_priests: i32,
    /// `area_range` (`Range`) as stored: the area around the target of the eight `Moral` 35 strikes
    /// (500), else 0. The meaning is the descriptions' ("around the target"), the unit is open
    /// (`magic_type_1.md` 2a): only Task 25b's type-1 area reads it, as centimetres (registered
    /// guess, the radius rule of the type-3 and type-4 rows). The client's damage core never reads it.
    pub area_range: RawAreaRange,
    /// `additional_damage` (`AddDamage`): flat damage against a target that is no player. The damage core
    /// never reads it; that the stripped apply adds it is guessed (`ro_game::magic::type1`).
    pub additional_damage: i32,
    /// `additional_damage_against_<class>` (`sAddFor…`): the same against a player of each class.
    pub additional_damage_against: PerClass,
    /// `additional_damage_against_attacker_priests` (`sAddForPriestAttacker`).
    pub additional_damage_against_attacker_priests: i32,
    /// `combo_damage` (`ComboDamage`): with `attack_type` 10 and 12 the percent of the damage that comes
    /// back as HP, with 11 the percent of its HP under which the target takes `combo_type` percent.
    pub combo_damage: i32,
    /// `combo_type` (`ComboType`): 150 on the low-HP skills, 5 on the area strikes, else 0.
    pub combo_type: i32,
    /// The operator settings.
    pub setting: DamagePercentSetting,
}

/// `MAGIC_TYPE1.area_range` (`Range`) as stored: 0 = a single target; the unit of 500 is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RawAreaRange(pub i32);

/// `MAGIC_TYPE2`: an arrow or thrown weapon (`fsd` §6.3, §9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicType2 {
    /// `magic_id`.
    pub magic_id: MagicId,
    /// `hit_type` (`HitType`): 1 and 2 roll a fixed chance, 0 and 4 the relative one.
    pub hit_type: i32,
    /// `hit_rate` (`Hitrate`).
    pub hit_rate: i32,
    /// `additional_range` (`AddRange`), added in metres by `isInAttackRange`.
    pub additional_range: i32,
    /// `required_arrow_count` (`NeedArrow`).
    pub required_arrow_count: i32,
    /// `additional_damage_against_<class>` (`sAddDamage…`); `kurians` for every non-player target.
    pub additional_damage_against: PerClass,
    /// The operator settings.
    pub setting: DamagePercentSetting,
}

/// `MAGIC_TYPE3`: HP or MP at once and over time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicType3 {
    /// `magic_id`.
    pub magic_id: MagicId,
    /// `direct_type`: what is changed and how (`magic_type_3.md` 4.2).
    pub direct_type: i32,
    /// `first_damage`: applied at once (negative = damage).
    pub first_damage: i32,
    /// `damage_over_time`: the total over the duration.
    pub damage_over_time: i32,
    /// `radius`, cm; 0 = single target.
    pub radius_cm: u32,
    /// `duration_seconds`: the over-time part; 0 = instant only.
    pub duration_seconds: u32,
    /// `element` (`Attribute`, `MAGIC_TYPE3+0x28`): 0 none, 1 fire, 2 ice, 3 lightning, 4 magic, 5
    /// disease (by the column order only), 6 poison. The values are exact; the meaning is a guess
    /// (`magic_type_3.md` 2a): only the guessed magic damage of Task 25 reads it, to pick the
    /// target's resistance.
    pub element: i32,
    /// `end_damage` (`EndDamage`) as stored: 50 on `Blood Sacrifice` ("heals the selected party
    /// member with the half of it"), 255 on the repair items, -3000 and -5000 on monster skills, else
    /// 0. The values are exact; the meaning is the description's (`magic_type_3.md` 2a): only Task
    /// 25b's sacrifice (direct type 115) reads it, as the percent of the sacrificed HP healed.
    pub end_damage: i32,
    /// The operator settings.
    pub setting: DamagePercentSetting,
}

/// The six resistances of a buff row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuffResistances {
    /// `fire_resistance`.
    pub fire: i32,
    /// `cold_resistance`.
    pub cold: i32,
    /// `lightning_resistance`.
    pub lightning: i32,
    /// `magic_resistance`.
    pub magic: i32,
    /// `disease_resistance`.
    pub disease: i32,
    /// `poison_resistance`.
    pub poison: i32,
}

/// `MAGIC_TYPE4`: a buff or debuff (the verified columns of `magic_type_4.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicType4 {
    /// `magic_id`.
    pub magic_id: MagicId,
    /// `buff_type`: the kind of buff, also the byte of s2c 0x23.
    pub buff_type: i32,
    /// `radius`, cm; 0 = single target.
    pub radius_cm: u32,
    /// `duration_seconds`.
    pub duration_seconds: u32,
    /// `attack_speed_percent`: 100 = unchanged; with the professions' speed kinds (183 … 206, 225) their
    /// speed, read by `ro_game::buff::profession`.
    pub attack_speed_percent: i32,
    /// `movement_speed_percent`: 100 = unchanged.
    pub movement_speed_percent: i32,
    /// `defense`: flat.
    pub defense: i32,
    /// `defense_percent`: 100 = unchanged.
    pub defense_percent: i32,
    /// `maximum_health`: flat.
    pub maximum_health: i32,
    /// `maximum_health_percent`: 100 = unchanged.
    pub maximum_health_percent: i32,
    /// `maximum_mana`: flat (the mana regeneration percent with `buff_type` 172).
    pub maximum_mana: i32,
    /// `maximum_mana_percent`: 100 = unchanged by its name, but 672 of 740 rows hold 0, so 0 is read as
    /// unchanged too (guessed, `magic_type_4.md` question 1). Read for `buff_type` 217 only.
    pub maximum_mana_percent: i32,
    /// `strength` points added.
    pub strength: i32,
    /// `stamina` points added.
    pub stamina: i32,
    /// `dexterity` points added.
    pub dexterity: i32,
    /// `intelligence` points added.
    pub intelligence: i32,
    /// `charisma` points added.
    pub charisma: i32,
    /// The resistances added.
    pub resistances: BuffResistances,
    /// `attack` (`Attack`): the physical attack in percent (100 = unchanged) for most buff types, a
    /// flat amount with `buff_type` 13. The values are exact, the unit per buff type is a guess
    /// (`magic_type_4.md` 2a); the table of the buff kinds reads it (`ro_game::buff::columns`).
    pub attack: i32,
    /// `magic_attack` (`MagicAttack`): the magic attack in percent (100 = unchanged); exact values,
    /// guessed unit (`magic_type_4.md` 2a). Read for `buff_type` 10 and 244 (Phase 4 Task 38c).
    pub magic_attack: i32,
    /// `special_amount` (`SpecialAmount`): a number whose meaning depends on `buff_type`; exact
    /// values, guessed meaning (`magic_type_4.md` 2a). Read for `buff_type` 45 (Task 28) and for 55, the
    /// battle points added to a kill (4 of 4 descriptions name the number; Phase 4 Task 37), and for the kinds
    /// 18, 223, 224, 226 to 232, 234 and 252 (Phase 4 Task 38c).
    pub special_amount: i32,
    /// `hit_rate` (`HitRate`): with the critical kinds 177 and 178 the percent a critical hit deals (150,
    /// 200; guessed from the texts), with kind 196 100 + the fishing success bonus, else 100.
    pub hit_rate: i32,
    /// `avoid_rate` (`AvoidRate`): with kinds 177 and 178 the chance of a critical hit in percent ("by
    /// 5%", "%20 crit rate"); its meaning is its kind's.
    pub avoid_rate: i32,
    /// `experience_percent` (`ExpPct`): with `buff_type` 11 the experience bonus itself, 20 = +20 % (7 of
    /// 7 descriptions), as with 16 and 213; the professions' experience kinds hold 100 + bonus (115 =
    /// +15 %), read by `ro_game::buff::profession` (Phase 4 Tasks 37 and 38c, Phase 5).
    pub experience_percent: i32,
    /// `magic_type_4_server_setting.is_passive_ability`; `None` = Rise behaviour.
    pub is_passive_ability: Option<bool>,
}

impl MagicType4 {
    /// The row of `magic_id` that only names its `buff_type`: every column at the value that changes nothing.
    pub fn neutral(magic_id: MagicId, buff_type: i32) -> Self {
        /// "Unchanged" of a percent column.
        const UNCHANGED: i32 = 100;
        Self {
            magic_id,
            buff_type,
            radius_cm: 0,
            duration_seconds: 0,
            attack_speed_percent: UNCHANGED,
            movement_speed_percent: UNCHANGED,
            defense: 0,
            defense_percent: UNCHANGED,
            maximum_health: 0,
            maximum_health_percent: UNCHANGED,
            maximum_mana: 0,
            maximum_mana_percent: UNCHANGED,
            strength: 0,
            stamina: 0,
            dexterity: 0,
            intelligence: 0,
            charisma: 0,
            resistances: BuffResistances {
                fire: 0,
                cold: 0,
                lightning: 0,
                magic: 0,
                disease: 0,
                poison: 0,
            },
            attack: UNCHANGED,
            magic_attack: UNCHANGED,
            special_amount: 0,
            hit_rate: UNCHANGED,
            avoid_rate: 0,
            experience_percent: 0,
            is_passive_ability: None,
        }
    }
}

/// `MAGIC_TYPE5`: cure and resurrection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicType5 {
    /// `magic_id`.
    pub magic_id: MagicId,
    /// `recover_type`: 3 resurrect another player, 4 resurrection scroll, 7 remove negative effects.
    pub recover_type: i32,
    /// `experience_recovery_percent`: percent of the lost experience given back.
    pub experience_recovery_percent: i32,
    /// `required_stone_count` (`NeedStone`): the pieces of the skill's `UseItem` (379006000
    /// `Resurrection Cube`) the dead player's accept of a revive offer uses up; the client's
    /// `RegeneWaitAcceptSkill` reads it and robs the stones (`RobItemItemID`, `LocalUseItemCount`;
    /// peer RE `docs/phase-3/task-31-skill-revive.md`, follow-up 1). Task 31 fix round 2.
    pub required_stone_count: i32,
}

/// `MAGIC_TYPE6`: a transformation into a monster (one row, no skill names it). The units of three columns are
/// resolved (P9-464, `docs/phase-9/re-p9-464-server-updateskilltype6-transform-table.md`); the GM window edits
/// them (K371 (2)). No skill runs a transformation yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagicType6 {
    /// `magic_id`.
    pub magic_id: MagicId,
    /// `name` of the form.
    pub name: String,
    /// `size`: the form's model scale, percent (100 = unchanged).
    pub size_percent: i32,
    /// `duration`: how long the form lasts, seconds.
    pub duration_seconds: i32,
    /// `skill_success_rate`: the chance of the skill, percent.
    pub skill_success_rate_percent: i32,
}

/// `MAGIC_TYPE7`: taunt and sleep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicType7 {
    /// `magic_id`.
    pub magic_id: MagicId,
    /// `target_change`: 1 the monster attacks the caster, 2 the monster sleeps.
    pub target_change: i32,
    /// `radius`, cm; 0 = single target.
    pub radius_cm: u32,
    /// `duration_seconds`: how long the monster is controlled.
    pub duration_seconds: u32,
}

/// `MAGIC_TYPE8.radius` as stored: the distance of a warp, metres for Blink by its description;
/// 10000 and 50008 on the "any distance" skills (unit open).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawWarpDistance(pub i32);

/// `MAGIC_TYPE8`: a teleport skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicType8 {
    /// `magic_id`.
    pub magic_id: MagicId,
    /// `warp_type`: the kind of warp (`magic_type_8.md` 4.2).
    pub warp_type: i32,
    /// `radius`: the warp distance as stored.
    pub distance: RawWarpDistance,
}

/// `MAGIC_TYPE9`: stealth and detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicType9 {
    /// `magic_id`.
    pub magic_id: MagicId,
    /// `state_change`: 1 invisible until moving, 2 invisible until attacking, 4 the party sees
    /// the invisible.
    pub state_change: i32,
    /// `radius` as stored.
    pub radius: RawDetectionRadius,
    /// `vision` (`Vision`): 125 on `Camouflage`, else 100: the percent of the hit that ends the stealth
    /// (guessed; the official patch notes call the factor 1.25).
    pub vision: i32,
    /// `duration_seconds`.
    pub duration_seconds: u32,
}

/// `MAGIC_TYPE9.radius` as stored: 25 on `Sharp Eye` (metres by the official patch note 3.1.2), 2500 on
/// `Invisible Curtain`, else 0; the two rows use different units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RawDetectionRadius(pub i32);

/// `MAGIC_TYPE18.lifetime` as stored (seconds by 7 of 19 texts; unit open).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawActorLifetime(pub f32);

/// `MAGIC_TYPE18.radius` as stored (`radious`): 0, 1.0 or 2.0, the radius or the scale of a placed
/// actor; unit open (`magic_type_18.md` §2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawActorRadius(pub f32);

/// `MAGIC_TYPE18`: a placed actor, mount, pet, emote, dash or summon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagicType18 {
    /// `magic_id`.
    pub magic_id: MagicId,
    /// `action_id`: what is started, in plain numbers.
    pub action_id: i32,
    /// `action_type`: 1 placed actor, 2 mount, 3 pet, 4 emote, 5 dash, 10 summon, 255 open.
    pub action_type: i32,
    /// `lifetime` as stored.
    pub lifetime: RawActorLifetime,
    /// `radius` as stored.
    pub radius: RawActorRadius,
}

impl MagicType18 {
    /// `action_type` 1: a placed actor (`magic_type_18.md` §4.2).
    pub const ACTION_PLACED_ACTOR: i32 = 1;
}

/// A `content.skill_actor` row (`DT_SkillActorInfo`): the actor a placed skill spawns, keyed by the
/// `action_id` of its type-18 row. Its blueprint's class path is read for the blueprint's collision only
/// ([`crate::blueprint_shape`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkillActorDef {
    /// `action_id`: the row key, a `magic_type_18.action_id` of action type 1.
    pub action_id: i32,
    /// `actor_type`: 0 for the traps, auras and fields, 1 for the gates and the whirlwinds (the
    /// blueprint names, `docs/phase-4/re-sk1-skill-actors.md`; status `guessed`, `skill_actor.md`).
    pub actor_type: i32,
    /// The collision of its blueprint (`actor_class`); `None` for a blueprint without one (a visual
    /// effect) or one not read.
    pub shape: Option<crate::ActorShape>,
}

impl SkillActorDef {
    /// `actor_type` 1: a gate, a teleport or a whirlwind (`re-sk1-skill-actors.md`).
    pub const ACTOR_TYPE_GATE: i32 = 1;
}

/// The effect a skill names in `first_effect_type` or `second_effect_type`.
#[derive(Debug, Clone, PartialEq)]
pub enum MagicEffect {
    /// Type 1.
    Melee(MagicType1),
    /// Type 2.
    Arrow(MagicType2),
    /// Type 3.
    Vital(MagicType3),
    /// Type 4.
    Buff(MagicType4),
    /// Type 5.
    Cure(MagicType5),
    /// Type 6.
    Transform(MagicType6),
    /// Type 7.
    Control(MagicType7),
    /// Type 8.
    Warp(MagicType8),
    /// Type 9.
    Stealth(MagicType9),
    /// Type 18.
    Actor(MagicType18),
}

impl MagicEffect {
    /// The effect-table number n of `MAGIC_TYPEn`.
    pub fn type_number(&self) -> u8 {
        match self {
            Self::Melee(_) => effect_type::MELEE,
            Self::Arrow(_) => effect_type::ARROW,
            Self::Vital(_) => effect_type::VITAL,
            Self::Buff(_) => effect_type::BUFF,
            Self::Cure(_) => effect_type::CURE,
            Self::Transform(_) => effect_type::TRANSFORM,
            Self::Control(_) => effect_type::CONTROL,
            Self::Warp(_) => effect_type::WARP,
            Self::Stealth(_) => effect_type::STEALTH,
            Self::Actor(_) => effect_type::ACTOR,
        }
    }
}

/// The numbers n of the effect tables `MAGIC_TYPEn` that `Type1` and `Type2` name (`magic.md` 4.3;
/// no client enum). 25 is named by two skills and has no table.
pub(crate) mod effect_type {
    pub(crate) const MELEE: u8 = 1;
    pub(crate) const ARROW: u8 = 2;
    pub(crate) const VITAL: u8 = 3;
    pub(crate) const BUFF: u8 = 4;
    pub(crate) const CURE: u8 = 5;
    pub(crate) const TRANSFORM: u8 = 6;
    pub(crate) const CONTROL: u8 = 7;
    pub(crate) const WARP: u8 = 8;
    pub(crate) const STEALTH: u8 = 9;
    pub(crate) const ACTOR: u8 = 18;
}

/// Every effect row of the build, by table, as the loader reads them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct EffectRows {
    pub(crate) melee: Vec<MagicType1>,
    pub(crate) arrow: Vec<MagicType2>,
    pub(crate) vital: Vec<MagicType3>,
    pub(crate) buff: Vec<MagicType4>,
    pub(crate) cure: Vec<MagicType5>,
    pub(crate) transform: Vec<MagicType6>,
    pub(crate) control: Vec<MagicType7>,
    pub(crate) warp: Vec<MagicType8>,
    pub(crate) stealth: Vec<MagicType9>,
    pub(crate) actor: Vec<MagicType18>,
    /// `content.skill_actor`: not an effect table, read with them because only the placed skills
    /// (type 18 action 1) name its rows.
    pub(crate) skill_actor: Vec<SkillActorDef>,
}

impl EffectRows {
    /// Adds `row` to its table (test content).
    #[cfg(feature = "test-support")]
    pub(crate) fn push(&mut self, row: MagicEffect) {
        match row {
            MagicEffect::Melee(r) => self.melee.push(r),
            MagicEffect::Arrow(r) => self.arrow.push(r),
            MagicEffect::Vital(r) => self.vital.push(r),
            MagicEffect::Buff(r) => self.buff.push(r),
            MagicEffect::Cure(r) => self.cure.push(r),
            MagicEffect::Transform(r) => self.transform.push(r),
            MagicEffect::Control(r) => self.control.push(r),
            MagicEffect::Warp(r) => self.warp.push(r),
            MagicEffect::Stealth(r) => self.stealth.push(r),
            MagicEffect::Actor(r) => self.actor.push(r),
        }
    }

    /// The row of table `type_number` for `magic_id`, as an effect; `None` when the table has no
    /// such row or no table has that number (25).
    pub(crate) fn find(&self, type_number: u8, magic_id: MagicId) -> Option<MagicEffect> {
        fn pick<T: Clone>(rows: &[T], id: impl Fn(&T) -> MagicId, magic_id: MagicId) -> Option<T> {
            rows.iter().find(|r| id(r) == magic_id).cloned()
        }
        match type_number {
            effect_type::MELEE => {
                pick(&self.melee, |r| r.magic_id, magic_id).map(MagicEffect::Melee)
            }
            effect_type::ARROW => {
                pick(&self.arrow, |r| r.magic_id, magic_id).map(MagicEffect::Arrow)
            }
            effect_type::VITAL => {
                pick(&self.vital, |r| r.magic_id, magic_id).map(MagicEffect::Vital)
            }
            effect_type::BUFF => pick(&self.buff, |r| r.magic_id, magic_id).map(MagicEffect::Buff),
            effect_type::CURE => pick(&self.cure, |r| r.magic_id, magic_id).map(MagicEffect::Cure),
            effect_type::TRANSFORM => {
                pick(&self.transform, |r| r.magic_id, magic_id).map(MagicEffect::Transform)
            }
            effect_type::CONTROL => {
                pick(&self.control, |r| r.magic_id, magic_id).map(MagicEffect::Control)
            }
            effect_type::WARP => pick(&self.warp, |r| r.magic_id, magic_id).map(MagicEffect::Warp),
            effect_type::STEALTH => {
                pick(&self.stealth, |r| r.magic_id, magic_id).map(MagicEffect::Stealth)
            }
            effect_type::ACTOR => {
                pick(&self.actor, |r| r.magic_id, magic_id).map(MagicEffect::Actor)
            }
            _ => None,
        }
    }
}
