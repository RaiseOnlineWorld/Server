//! The AI profile of every NPC and monster template (study S4; `npcst` §1.3, §1.4, §2): one flat
//! profile per `MonsterInfoDb` row, built once at load from `content.npc_ai_setting`, the ten
//! behaviour configurations of `npc_ai_behavior` and their `npc_ai_trigger` lists (HDKO's
//! flattening, `MonsterConfig.h:34-87`), so that the per-tick AI reads fields and never walks trigger
//! lists.
//!
//! Every distance, speed and transition is Rise's. The reading of the trigger lists is ours until the
//! behaviour tree `BT_GenericAI` is decoded (G-P3-02, `npcst` O-5; one register line in
//! `docs/phase-3/guessed-values.md`):
//! - aggression is the Idle configuration's within-distance trigger to an attack behaviour (a row
//!   without one is passive); the agree modes are scripted boss turns, never the aggression switch;
//! - the reaction to a hit is the Idle configuration's `Damage` message trigger;
//! - the give-up distance is the nearest beyond-distance trigger of the AttackMelee configuration (to
//!   Idle, or to AttackRanged); the AttackRanged configuration has its own;
//! - `idle_maximum_slot_distance` is the leash from the spawn slot.
//!
//! Columns whose unit is open (`movement_speed`, `idle_random_location_delay`, the template's skill
//! waits) keep their table number in a raw type; their consumer (Task 21) reads them under a
//! registered guess.

use std::collections::BTreeMap;
use std::sync::Arc;

mod turn;

pub(crate) use turn::overfull_stage;
pub use turn::{AgreeNumbers, HealthWindow, HeldTurn, MAX_STAGE_CASTS, TurnAim, TurnCast};

pub use ro_protocol::enums::{
    AgreeTringerInfo, AiAgreeModeAtack, EnumBehaviorType, EnumIdleType, EnumMessageTag,
    EnumScanType, TagTrigerGroup,
};
use ro_util::NpcId;

use crate::magic::MagicId;

/// `npc_ai_behavior.movement_speed` as stored (UE units per second by convention; unit open,
/// `npcst` §3.4 M-1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawAiSpeed(pub f32);

/// A delay of the AI tables as stored (`idle_random_location_delay`, the template's skill waits);
/// unit open (`npcst` §3.4 M-7, O-4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawAiDelay(pub f32);

/// The Idle configuration's within-distance trigger to an attack behaviour: the aggro radius and
/// the class of target.
#[derive(Debug, Clone, PartialEq)]
pub struct AggroTrigger {
    /// `distance`, cm.
    pub distance_cm: f32,
    /// `actor_tag` (`Player`, `PawnAtack`).
    pub actor_tag: String,
    /// `scan_type`.
    pub scan_type: EnumScanType,
    /// `line_of_sight`.
    pub line_of_sight: bool,
    /// `behavior_to`: AttackMelee or AttackRanged.
    pub to: EnumBehaviorType,
}

/// What a hit does to a monster that is not fighting (the Idle configuration's `Damage` message
/// trigger).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageReaction {
    /// The trigger leads to an attack behaviour.
    Attack,
    /// The trigger leads to Flee.
    Flee,
    /// No `Damage` trigger, or one that leads elsewhere (Idle).
    None,
}

/// A beyond-distance trigger: the target farther than `distance_cm` ends the behaviour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GiveUp {
    /// `distance`, cm.
    pub distance_cm: f32,
    /// `behavior_to`: Idle, or AttackRanged.
    pub to: EnumBehaviorType,
}

/// `movement_speed` of each of the ten behaviour configurations, by configuration (not by the
/// configuration's own behaviour kind, which inactive configurations leave at Idle).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BehaviorSpeeds {
    /// `IdleSetting.IdleBehaviorConfig`.
    pub idle: Option<RawAiSpeed>,
    /// `AttackSetting.Melee.AttackMeleeBehaviorConfig`.
    pub attack_melee: Option<RawAiSpeed>,
    /// `AttackSetting.Ranged.AttackRangedBehaviorConfig`.
    pub attack_ranged: Option<RawAiSpeed>,
    /// `FleeSetting.FleeBehaviorConfig`.
    pub flee: Option<RawAiSpeed>,
    /// `FollowSetting.FollowBehaviorConfig`.
    pub follow: Option<RawAiSpeed>,
    /// `PatrolSetting.PatrolBehaviorConfig`.
    pub patrol: Option<RawAiSpeed>,
    /// `SeekSetting.SeekBehaviorConfig`.
    pub seek: Option<RawAiSpeed>,
    /// `DefendSetting.DefendBehaviorConfig`.
    pub defend: Option<RawAiSpeed>,
    /// `HitSetting.HitBehaviorConfig`.
    pub hit: Option<RawAiSpeed>,
    /// `Investigate.InvestigateBehaviorConfig`.
    pub investigate: Option<RawAiSpeed>,
}

/// The idle wander (`idle_type`, `idle_maximum_random_location_distance`,
/// `idle_random_location_delay`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wander {
    /// `idle_type`: only `RandomLocation` rows wander.
    pub kind: EnumIdleType,
    /// `idle_maximum_random_location_distance`, cm.
    pub radius_cm: f32,
    /// `idle_random_location_delay`, unit open.
    pub delay: RawAiDelay,
}

/// The assist group (`idle_group_type`, `idle_group_radius`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroupSetting {
    /// `idle_group_type`: `Family` rows assist each other.
    pub kind: TagTrigerGroup,
    /// `idle_group_radius`, cm.
    pub radius_cm: f32,
}

/// The random wait between skills (`npc_template` `MeleSkillWaitDelayMin/Max`,
/// `RangeSkillDelayMin/Max`); unit open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkillWait {
    /// `melee_skill_wait_delay_minimum`.
    pub melee_min: RawAiDelay,
    /// `melee_skill_wait_delay_maximum`.
    pub melee_max: RawAiDelay,
    /// `range_skill_delay_minimum`.
    pub ranged_min: RawAiDelay,
    /// `range_skill_delay_maximum`.
    pub ranged_max: RawAiDelay,
}

/// A monster of a scripted turn's summon list (`npc_agree_spawn`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgreeSpawn {
    /// `spawn_npc_id`.
    pub npc: NpcId,
    /// `spawn_monster_count`.
    pub count: i32,
}

/// One scripted boss turn (`npc_agree_mode` with its `npc_agree_spawn` list), never the aggression
/// switch. [`AgreeTurn::cast`] reads it as a cast (Phase 4 Task 38c); the summons, the flight and the
/// monuments are Phase 7's.
#[derive(Debug, Clone, PartialEq)]
pub struct AgreeTurn {
    /// `turn_index`.
    pub turn_index: i16,
    /// `mode_index`.
    pub mode_index: i16,
    /// `trigger_info`: what fires the mode (HP, time, random time).
    pub trigger: AgreeTringerInfo,
    /// `mode`: what the mode does.
    pub mode: AiAgreeModeAtack,
    /// `magic_id`; `None` for 0.
    pub magic: Option<MagicId>,
    /// `maximum_trigger_count`.
    pub maximum_trigger_count: i32,
    /// The summon list, in `spawn_index` order.
    pub spawns: Vec<AgreeSpawn>,
    /// `trigger_animation_path`: the montage the client plays with the skill (`package.object`).
    pub animation: Option<Arc<str>>,
    /// The mark on the ground the row names (`trigger_effect_path`, `trigger_niagara_path`).
    pub mark: GroundMark,
    /// The number columns a cast reads.
    pub numbers: AgreeNumbers,
}

/// The mark on the ground an area of a turn row shows before it lands: the client's assets
/// (`package.object`), a particle system (`trigger_effect_path`, `TringerNotityfFx`) or a Niagara
/// system (`trigger_niagara_path`, `TringerNotityfNiagra`). Never captured: the meaning is the columns'
/// and the calls' names (`docs/data/tables/npc_agree_mode.md`, guessed).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GroundMark {
    /// `trigger_effect_path`: shown by `NPC_C.MultiCastAlanEmiter`.
    pub particle: Option<Arc<str>>,
    /// `trigger_niagara_path`: shown by `NPC_C.MultiCastAlanNiagra`.
    pub niagara: Option<Arc<str>>,
}

impl GroundMark {
    /// Whether the row names a mark.
    pub fn is_some(&self) -> bool {
        self.particle.is_some() || self.niagara.is_some()
    }
}

/// The flat AI profile of one template row.
#[derive(Debug, Clone, PartialEq)]
pub struct AiProfile {
    /// `row_name` of the `MonsterInfoDb` row ("40021", "8325_0").
    pub row_name: String,
    /// `initial_behavior`.
    pub initial_behavior: EnumBehaviorType,
    /// The aggro trigger; `None` = passive.
    pub aggro: Option<AggroTrigger>,
    /// The reaction to a hit.
    pub on_damage: DamageReaction,
    /// The nearest beyond-distance trigger of the AttackMelee configuration.
    pub give_up: Option<GiveUp>,
    /// The AttackMelee beyond-distance trigger to AttackRanged, if the row has one.
    pub ranged_switch: Option<GiveUp>,
    /// The nearest beyond-distance trigger of the AttackRanged configuration.
    pub ranged_give_up: Option<GiveUp>,
    /// `attack_melee_distance`, cm.
    pub melee_distance_cm: f32,
    /// `attack_ranged_distance`, cm.
    pub ranged_distance_cm: f32,
    /// `flee_distance`, cm.
    pub flee_distance_cm: f32,
    /// The speed of each behaviour configuration.
    pub speeds: BehaviorSpeeds,
    /// `idle_maximum_slot_distance`: the leash from the spawn slot, cm; `None` where the row sets 0.
    pub leash_cm: Option<u32>,
    /// The idle wander.
    pub wander: Wander,
    /// The assist group.
    pub group: GroupSetting,
    /// `targets_consideration_radius`: bounds a target switch, cm.
    pub consideration_radius_cm: f32,
    /// `attack_require_line_of_sight`: judged by the level's navmesh where there is one (Phase 8
    /// Task 18, `ro_game::ai::AiView::sees`); without a navmesh always satisfied (D-5).
    pub attack_requires_line_of_sight: bool,
    /// The template's skill waits; `None` when the template row is missing.
    pub skill_wait: Option<SkillWait>,
    /// The scripted turns, in (turn, mode) order.
    pub turns: Vec<AgreeTurn>,
    /// The turns that cast a skill ([`AgreeTurn::cast`]), in the same order.
    pub casts: Vec<TurnCast>,
    /// The length of the AttackMelee configuration's montage list (`animation_count` of its
    /// `npc_ai_behavior` row; Rise `AttackMeleeBehaviorConfig.Animations`): the s2c 0x26 index of a
    /// basic swing selects into it (G-P3-70, `docs/phase-3/npc-attack-montage-count.md`). 0 = the row
    /// has no melee montage (town NPCs, ranged-only monsters), so its swing plays none. A row without
    /// an AttackMelee configuration is refused at load.
    pub melee_attack_montage_count: u8,
}

impl AiProfile {
    /// The montage of the turn row `cast` comes from.
    pub fn animation_of(&self, cast: &TurnCast) -> Option<Arc<str>> {
        self.turns
            .iter()
            .find(|t| t.turn_index == cast.stage && t.mode_index == cast.mode_index)
            .and_then(|t| t.animation.clone())
    }

    /// The mark on the ground of the turn row `cast` comes from (P9-457 A3); none without the row.
    pub fn mark_of(&self, cast: &TurnCast) -> GroundMark {
        self.turns
            .iter()
            .find(|t| t.turn_index == cast.stage && t.mode_index == cast.mode_index)
            .map(|t| t.mark.clone())
            .unwrap_or_default()
    }

    /// Whether the row switches from AttackMelee to AttackRanged beyond a distance.
    pub fn switches_to_ranged(&self) -> bool {
        self.ranged_switch.is_some()
    }

    /// HDKO's "aggro and instantly disengage" trap (`MonsterAggression.md` §6): the aggro distance
    /// exceeds the give-up distance.
    pub fn aggro_exceeds_give_up(&self) -> bool {
        matches!((&self.aggro, self.give_up), (Some(a), Some(g)) if a.distance_cm > g.distance_cm)
    }
}

/// The ten behaviour configurations (`npc_ai_behavior.behavior_configuration`).
pub(crate) mod config {
    pub(crate) const IDLE: &str = "IdleSetting.IdleBehaviorConfig";
    pub(crate) const ATTACK_MELEE: &str = "AttackSetting.Melee.AttackMeleeBehaviorConfig";
    pub(crate) const ATTACK_RANGED: &str = "AttackSetting.Ranged.AttackRangedBehaviorConfig";
    pub(crate) const FLEE: &str = "FleeSetting.FleeBehaviorConfig";
    pub(crate) const FOLLOW: &str = "FollowSetting.FollowBehaviorConfig";
    pub(crate) const PATROL: &str = "PatrolSetting.PatrolBehaviorConfig";
    pub(crate) const SEEK: &str = "SeekSetting.SeekBehaviorConfig";
    pub(crate) const DEFEND: &str = "DefendSetting.DefendBehaviorConfig";
    pub(crate) const HIT: &str = "HitSetting.HitBehaviorConfig";
    pub(crate) const INVESTIGATE: &str = "Investigate.InvestigateBehaviorConfig";
}

/// The `actor_tag` of an empty list element: the stored FName `None`. Such an element has every field
/// at its UE default (distance 0, to Idle) and is no trigger (`npc_ai_trigger.md` 2c).
pub(crate) const EMPTY_ACTOR_TAG: &str = "None";

/// The trigger lists (`npc_ai_trigger.trigger_list`).
pub(crate) mod list {
    pub(crate) const WITHIN: &str = "WithinDistanceTriggers";
    pub(crate) const BEYOND: &str = "BeyondDistanceTriggers";
    pub(crate) const MESSAGE: &str = "MessageTriggers";
}

/// The scalar settings of a row as the loader reads them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AiSettingRow {
    pub(crate) row_name: String,
    pub(crate) npc_id: NpcId,
    pub(crate) initial_behavior: EnumBehaviorType,
    pub(crate) melee_distance_cm: f32,
    pub(crate) ranged_distance_cm: f32,
    pub(crate) flee_distance_cm: f32,
    pub(crate) leash_cm: Option<u32>,
    pub(crate) wander: Wander,
    pub(crate) group: GroupSetting,
    pub(crate) consideration_radius_cm: f32,
    pub(crate) attack_requires_line_of_sight: bool,
}

/// One trigger as the loader reads it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AiTriggerRow {
    pub(crate) configuration: String,
    pub(crate) list: String,
    pub(crate) actor_tag: Option<String>,
    pub(crate) to: EnumBehaviorType,
    pub(crate) distance_cm: Option<f32>,
    pub(crate) line_of_sight: Option<bool>,
    pub(crate) scan_type: Option<EnumScanType>,
    pub(crate) message: Option<EnumMessageTag>,
}

/// The parts of one row, gathered by the loader.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AiRowParts {
    pub(crate) setting: AiSettingRow,
    /// `(behavior_configuration, movement_speed)`.
    pub(crate) speeds: Vec<(String, RawAiSpeed)>,
    /// In (configuration, list, index) order.
    pub(crate) triggers: Vec<AiTriggerRow>,
    pub(crate) skill_wait: Option<SkillWait>,
    pub(crate) turns: Vec<AgreeTurn>,
    /// `animation_count` of the AttackMelee configuration (a row without one is refused at load).
    pub(crate) melee_attack_montage_count: u8,
}

fn is_attack(to: EnumBehaviorType) -> bool {
    matches!(
        to,
        EnumBehaviorType::AttackMelee | EnumBehaviorType::AttackRanged
    )
}

/// The triggers of one list of one configuration, in list order, without the empty slots
/// (actor tag [`EMPTY_ACTOR_TAG`]). The loader has refused a distance trigger with a NULL field.
fn of<'rows>(
    triggers: &'rows [AiTriggerRow],
    configuration: &'static str,
    list: &'static str,
) -> impl Iterator<Item = &'rows AiTriggerRow> {
    triggers.iter().filter(move |t| {
        t.configuration == configuration
            && t.list == list
            && t.actor_tag.as_deref() != Some(EMPTY_ACTOR_TAG)
    })
}

/// Flattens the parts of one row into its profile (the reading of the module documentation).
pub(crate) fn flatten(parts: AiRowParts) -> AiProfile {
    let AiRowParts {
        setting,
        speeds: speed_rows,
        triggers,
        skill_wait,
        turns,
        melee_attack_montage_count,
    } = parts;
    let aggro = of(&triggers, config::IDLE, list::WITHIN)
        .find(|t| is_attack(t.to))
        .and_then(|t| {
            Some(AggroTrigger {
                distance_cm: t.distance_cm?,
                actor_tag: t.actor_tag.clone()?,
                scan_type: t.scan_type?,
                line_of_sight: t.line_of_sight?,
                to: t.to,
            })
        });
    let on_damage = of(&triggers, config::IDLE, list::MESSAGE)
        .find(|t| t.message == Some(EnumMessageTag::Damage))
        .map_or(DamageReaction::None, |t| match t.to {
            EnumBehaviorType::Flee => DamageReaction::Flee,
            to if is_attack(to) => DamageReaction::Attack,
            _ => DamageReaction::None,
        });
    let beyond = |configuration: &'static str| -> Vec<GiveUp> {
        of(&triggers, configuration, list::BEYOND)
            .filter_map(|t| {
                Some(GiveUp {
                    distance_cm: t.distance_cm?,
                    to: t.to,
                })
            })
            .collect()
    };
    let nearest = |triggers: &[GiveUp]| {
        triggers
            .iter()
            .copied()
            .reduce(|a, b| if b.distance_cm < a.distance_cm { b } else { a })
    };
    let melee = beyond(config::ATTACK_MELEE);
    let ranged = beyond(config::ATTACK_RANGED);
    let mut speeds = BehaviorSpeeds::default();
    for (configuration, speed) in speed_rows {
        let slot = match configuration.as_str() {
            config::IDLE => &mut speeds.idle,
            config::ATTACK_MELEE => &mut speeds.attack_melee,
            config::ATTACK_RANGED => &mut speeds.attack_ranged,
            config::FLEE => &mut speeds.flee,
            config::FOLLOW => &mut speeds.follow,
            config::PATROL => &mut speeds.patrol,
            config::SEEK => &mut speeds.seek,
            config::DEFEND => &mut speeds.defend,
            config::HIT => &mut speeds.hit,
            config::INVESTIGATE => &mut speeds.investigate,
            _ => continue,
        };
        *slot = Some(speed);
    }
    AiProfile {
        row_name: setting.row_name,
        initial_behavior: setting.initial_behavior,
        aggro,
        on_damage,
        give_up: nearest(&melee),
        ranged_switch: melee
            .iter()
            .copied()
            .find(|g| g.to == EnumBehaviorType::AttackRanged),
        ranged_give_up: nearest(&ranged),
        melee_distance_cm: setting.melee_distance_cm,
        ranged_distance_cm: setting.ranged_distance_cm,
        flee_distance_cm: setting.flee_distance_cm,
        speeds,
        leash_cm: setting.leash_cm,
        wander: setting.wander,
        group: setting.group,
        consideration_radius_cm: setting.consideration_radius_cm,
        attack_requires_line_of_sight: setting.attack_requires_line_of_sight,
        skill_wait,
        casts: turn::casts(&turns),
        turns,
        melee_attack_montage_count,
    }
}

/// The counts of the profiles, for the boot log and the comparison with `npcst` §1.3 and §2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AiCounts {
    /// Profiles (template rows and variants).
    pub profiles: usize,
    /// Rows with an aggro trigger.
    pub aggressive: usize,
    /// Rows that attack when hit.
    pub attack_on_damage: usize,
    /// Rows that flee when hit.
    pub flee_on_damage: usize,
    /// Rows without a reaction to a hit.
    pub no_reaction: usize,
    /// Family rows.
    pub family: usize,
    /// Rows that switch to AttackRanged.
    pub ranged_switch: usize,
    /// Rows whose aggro distance exceeds their give-up distance.
    pub aggro_beyond_give_up: usize,
    /// Rows with scripted turns.
    pub with_turns: usize,
    /// Rows without an AttackMelee give-up trigger (a report line: such a row never disengages by
    /// distance; its leash and its AttackRanged give-up govern).
    pub without_give_up: usize,
}

/// The AI profiles by template, and those of the variant rows (`npc_template_variant`) by row name.
#[derive(Debug, Clone, Default)]
pub struct AiProfileTable {
    profiles: BTreeMap<NpcId, AiProfile>,
    variants: BTreeMap<String, AiProfile>,
}

impl AiProfileTable {
    /// The table of `profiles`: a row whose name is its template id goes by id, a suffixed row
    /// ("8325_0") by name.
    pub fn new(profiles: impl IntoIterator<Item = (NpcId, AiProfile)>) -> Self {
        let mut table = Self::default();
        for (npc, profile) in profiles {
            if profile.row_name == npc.0.to_string() {
                table.profiles.insert(npc, profile);
            } else {
                table.variants.insert(profile.row_name.clone(), profile);
            }
        }
        table
    }

    /// The profile of template `npc`.
    pub fn get(&self, npc: NpcId) -> Option<&AiProfile> {
        self.profiles.get(&npc)
    }

    /// The profile of a variant row (`npc_template_variant.row_name`).
    pub fn variant(&self, row_name: &str) -> Option<&AiProfile> {
        self.variants.get(row_name)
    }

    /// Every profile, templates first.
    pub fn iter(&self) -> impl Iterator<Item = &AiProfile> {
        self.profiles.values().chain(self.variants.values())
    }

    /// Number of profiles, variants included.
    pub fn len(&self) -> usize {
        self.profiles.len() + self.variants.len()
    }

    /// `true` if no profile is loaded.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The rows whose `idle_group_type` is a scope no row of builds 2026-12-04 and 2026-12-17 uses
    /// (G-P4-81, `docs/phase-4/re-monster-aggro.md` §6): `AisID`, whose id the rows do not carry
    /// (`idle_group_family` is 0 in all of them), so such a monster is alone, and `OtherFamily`, read
    /// as "any other family". Neither rule is proven by a row, so the boot warns when a later build
    /// brings one ([`crate::Content::gaps`]). Row names in order.
    pub fn unproven_group_scopes(&self) -> Vec<&str> {
        let mut rows: Vec<&str> = self
            .iter()
            .filter(|p| {
                matches!(
                    p.group.kind,
                    TagTrigerGroup::AisId | TagTrigerGroup::OtherFamily
                )
            })
            .map(|p| p.row_name.as_str())
            .collect();
        rows.sort_unstable();
        rows
    }

    /// The counts over every profile.
    pub fn counts(&self) -> AiCounts {
        let mut c = AiCounts::default();
        for p in self.iter() {
            c.profiles += 1;
            c.aggressive += usize::from(p.aggro.is_some());
            match p.on_damage {
                DamageReaction::Attack => c.attack_on_damage += 1,
                DamageReaction::Flee => c.flee_on_damage += 1,
                DamageReaction::None => c.no_reaction += 1,
            }
            c.family += usize::from(p.group.kind == TagTrigerGroup::Family);
            c.ranged_switch += usize::from(p.switches_to_ranged());
            c.aggro_beyond_give_up += usize::from(p.aggro_exceeds_give_up());
            c.with_turns += usize::from(!p.turns.is_empty());
            c.without_give_up += usize::from(p.give_up.is_none());
        }
        c
    }
}

#[cfg(test)]
mod tests;
