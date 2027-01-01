//! The server values of NPCs and monsters (`content.npc_stat`, Rise `NpcTable`; npc_stat.md), each
//! with the status of its `content.npc_stat_value_status` row (R-PROTO-10).
//!
//! The fields follow the client's own copy of a row into a monster's combat fields (`InitMonsterInfo`
//! 0x145797A70 and `SetNpcTable` 0x1457BEE90, `fpl` §9.2; formula amendment F4): the attack term of
//! the damage formulas is `damage` (`m_sDamage` → `m_sTotalHit`), the defence is `defense`
//! (→ `m_sTotalAc`), the two rates become `f32`. `attack` (`m_sAttack`) is not copied by the client and
//! no formula reads it.
//!
//! Not loaded, because their meaning is unresolved (npc_stat.md 2a, R-PROTO-1): `picture_id`, `size`,
//! `weapon_1`, `weapon_2`, `npc_group`, `act_type`, `bulk`, `direct_attack`, `magic_attack`,
//! `group_special`, `summoned`; `stand_time` (unit open, not needed). The AI
//! never reads `search_range` or `tracing_range` (their values are absent and the AI triggers take
//! their place, `npcst` §2 rows 1 and 11).

use std::collections::BTreeMap;

use ro_protocol::enums::EQuestTaskUpValueTypes;
use ro_util::NpcId;

use crate::ValueStatus;
use crate::drop::BoxMode;
use crate::magic::MagicId;

/// One value of `content.npc_stat` and the status of its `npc_stat_value_status` row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stat<T> {
    /// The stored value, in its loaded type.
    pub value: T,
    /// `value_status` of the value's status row.
    pub status: ValueStatus,
}

/// `attack_delay` (`m_sAttackDelay`) as stored: its unit is unresolved, so nothing reads it until
/// it is observed (npc_stat.md; `npcst` §4.2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawAttackDelay(pub f32);

/// `speed`, `speed_1` … `speed_3` (`m_sSpeed`, `m_bySpeed_1..3`) as stored; unit unresolved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawNpcSpeed(pub f32);

/// `maximum_gold_drop_level` / `maximum_experience_drop_level` (`m_sMaxGoldDropLevel`,
/// `m_sMaxXPDropLevel`): the highest player level that still gets the reward. A stored value below 1
/// means no limit (`RecvUserExpServer` 0x1457ABA90, `fpl` §1.2; verified in meaning). The values per
/// monster are not in the client (Task 35).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropLevelLimit {
    /// Below 1: every level gets the reward.
    Unlimited,
    /// Players up to this level get the reward.
    UpTo(i32),
}

impl DropLevelLimit {
    /// Reads the stored number.
    pub fn from_stored(value: i32) -> Self {
        if value < 1 {
            Self::Unlimited
        } else {
            Self::UpTo(value)
        }
    }

    /// Whether a player of `level` gets the reward.
    pub fn allows(self, level: i32) -> bool {
        match self {
            Self::Unlimited => true,
            Self::UpTo(highest) => level <= highest,
        }
    }
}

/// The six resistances (`m_byFireR` … `m_byPoisonR`, copied to `m_sFireR` … `m_sPoisonR`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NpcResistances {
    /// `fire_resistance`.
    pub fire: Option<Stat<i32>>,
    /// `cold_resistance`.
    pub cold: Option<Stat<i32>>,
    /// `lightning_resistance`.
    pub lightning: Option<Stat<i32>>,
    /// `magic_resistance`.
    pub magic: Option<Stat<i32>>,
    /// `disease_resistance`.
    pub disease: Option<Stat<i32>>,
    /// `poison_resistance`.
    pub poison: Option<Stat<i32>>,
}

/// The weapon-kind resistances (`m_sDaggerR` … `m_sJamadarR`) and `m_sMageMagicR`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NpcWeaponResistances {
    /// `dagger_resistance`.
    pub dagger: Option<Stat<i32>>,
    /// `sword_resistance`.
    pub sword: Option<Stat<i32>>,
    /// `axe_resistance`.
    pub axe: Option<Stat<i32>>,
    /// `mace_resistance`.
    pub mace: Option<Stat<i32>>,
    /// `spear_resistance`.
    pub spear: Option<Stat<i32>>,
    /// `bow_resistance`.
    pub bow: Option<Stat<i32>>,
    /// `jamadar_resistance`.
    pub jamadar: Option<Stat<i32>>,
    /// `mage_magic_resistance`.
    pub mage_magic: Option<Stat<i32>>,
}

/// The loaded values of one `content.npc_stat` row; `None` where the column is NULL (not observed).
#[derive(Debug, Clone, PartialEq)]
pub struct NpcStat {
    /// `npc_id` (`m_sSid`).
    pub npc_id: NpcId,
    /// `name` (`m_strName`): the name as the server sends it; where set, a monster's entry sends it instead of the
    /// template's (K420: the guard tower 100000 is `Tower`, the client's template `Oracle`).
    pub name: Option<Stat<String>>,
    /// `npc_type` (`m_tNpcType`): the NPC function type.
    pub npc_type: Option<Stat<u8>>,
    /// `family_type` (`m_byFamilyType`): the monster kind code; 180, 181 and 252 never drop a box
    /// (`fpl` §5.1).
    pub family_type: Option<Stat<i32>>,
    /// `npc_rank` (`m_byRank`).
    pub rank: Option<Stat<i32>>,
    /// `title` (`m_byTitle`): the input of the box-type roll (`fpl` §5.2, Task 30).
    pub title: Option<Stat<i32>>,
    /// `selling_group` (`m_iSellingGroup`).
    pub selling_group: Option<Stat<i32>>,
    /// `level` (`m_sLevel`).
    pub level: Option<Stat<i32>>,
    /// `experience` (`m_iExp`, a float in Rise, N-16); how it becomes an integer amount is Task 27's
    /// registered guess.
    pub experience: Option<Stat<f32>>,
    /// `loyalty` (`m_iLoyalty`, a float in Rise).
    pub loyalty: Option<Stat<f32>>,
    /// `maximum_health` (`m_iMaxHP`).
    pub maximum_health: Option<Stat<i32>>,
    /// `maximum_mana` (`m_sMaxMP`).
    pub maximum_mana: Option<Stat<i32>>,
    /// `attack` (`m_sAttack`): loaded, read by no formula (the client does not copy it).
    pub attack: Option<Stat<i32>>,
    /// `defense` (`m_sDefense` → `m_sTotalAc`).
    pub defense: Option<Stat<i32>>,
    /// `hit_rate` (`m_sHitRate` → `m_fTotalHitrate`, as `f32`).
    pub hit_rate: Option<Stat<f32>>,
    /// `evade_rate` (`m_sEvadeRate` → `m_fTotalEvasionrate`, as `f32`).
    pub evade_rate: Option<Stat<f32>>,
    /// `damage` (`m_sDamage` → `m_sTotalHit`): the attack term of the damage formulas.
    pub damage: Option<Stat<i32>>,
    /// `attack_delay`, unit open.
    pub attack_delay: Option<Stat<RawAttackDelay>>,
    /// `speed`, `speed_1`, `speed_2`, `speed_3`, unit open.
    pub speeds: [Option<Stat<RawNpcSpeed>>; 4],
    /// `magic_1_id` … `magic_3_id` (`m_iMagic1..3`).
    pub magic: [Option<Stat<MagicId>>; 3],
    /// The six resistances: row 0 of their block.
    pub resistances: NpcResistances,
    /// The seven weapon-kind resistances and the mage magic resistance.
    pub weapon_resistances: NpcWeaponResistances,
    /// `search_range` (cm): loaded, never read by the AI.
    pub search_range_cm: Option<Stat<f32>>,
    /// `attack_range` (cm).
    pub attack_range_cm: Option<Stat<f32>>,
    /// `tracing_range` (cm): loaded, never read by the AI.
    pub tracing_range_cm: Option<Stat<f32>>,
    /// `money` (`m_iMoney`, a float in Rise).
    pub money: Option<Stat<f32>>,
    /// `item` (`m_iItem`): the box mode of the monster's death.
    pub box_mode: Option<Stat<BoxMode>>,
    /// `maximum_gold_drop_level` (`m_sMaxGoldDropLevel`).
    pub maximum_gold_drop_level: Option<Stat<DropLevelLimit>>,
    /// `maximum_experience_drop_level` (`m_sMaxXPDropLevel`).
    pub maximum_experience_drop_level: Option<Stat<DropLevelLimit>>,
    /// `action_point` (`m_sActionPoint`, the actor's `LootActionPoints`).
    pub action_point: Option<Stat<i32>>,
    /// `box_drop_type` (`m_BoxDropType`, plain u8; derived from `title` at spawn, `fpl` §5.2).
    pub box_drop_type: Option<Stat<u8>>,
    /// `quest_task_up_type` (`m_sQuestTaskupType`): whom a kill counts for in a quest. NULL in every
    /// row, and no source of the client has a value (`re-quests.md` R9): read it through
    /// [`NpcStat::quest_task_up`].
    pub quest_task_up_type: Option<Stat<EQuestTaskUpValueTypes>>,
}

impl NpcStat {
    /// A row of `npc_id` with every value NULL.
    pub fn empty(npc_id: NpcId) -> Self {
        Self {
            npc_id,
            name: None,
            npc_type: None,
            family_type: None,
            rank: None,
            title: None,
            selling_group: None,
            level: None,
            experience: None,
            loyalty: None,
            maximum_health: None,
            maximum_mana: None,
            attack: None,
            defense: None,
            hit_rate: None,
            evade_rate: None,
            damage: None,
            attack_delay: None,
            speeds: [None; 4],
            magic: [None; 3],
            resistances: NpcResistances::default(),
            weapon_resistances: NpcWeaponResistances::default(),
            search_range_cm: None,
            attack_range_cm: None,
            tracing_range_cm: None,
            money: None,
            box_mode: None,
            maximum_gold_drop_level: None,
            maximum_experience_drop_level: None,
            action_point: None,
            box_drop_type: None,
            quest_task_up_type: None,
        }
    }

    /// Whether the row can fight: level, maximum HP, `damage` and `defense` are present (the values
    /// the client's `InitMonsterInfo` gives the combat fields; `npcst` §10 "the brain gate").
    pub fn is_combat_ready(&self) -> bool {
        self.level.is_some()
            && self.maximum_health.is_some()
            && self.damage.is_some()
            && self.defense.is_some()
    }

    /// Whom a kill of this monster counts for in a quest. A NULL is 0, `DefaultTaskUp`: the top
    /// damager and the party (`guessed`; the field's zero value).
    pub fn quest_task_up(&self) -> EQuestTaskUpValueTypes {
        self.quest_task_up_type
            .map_or(EQuestTaskUpValueTypes::DefaultTaskUp, |stat| stat.value)
    }

    /// The attack term of the damage formulas: `damage` (`m_sDamage` → `m_sTotalHit`, `fpl` §9.2),
    /// never `attack`.
    pub fn attack_term(&self) -> Option<Stat<i32>> {
        self.damage
    }

    /// The integer amount of `money`: the float truncated toward zero, as the client's
    /// `InitMonsterInfo` does (`+0xF28 ← (i32) m_iMoney`, `fpl` §9.2, verified); `None` when the
    /// column is NULL or the float is not a number in the `i32` range.
    pub fn money_amount(&self) -> Option<i32> {
        truncate_to_i32(self.money?.value)
    }
}

/// `trunc_i32` of a float: toward zero; `None` outside the `i32` range or for NaN.
fn truncate_to_i32(value: f32) -> Option<i32> {
    let truncated = f64::from(value).trunc();
    if !truncated.is_finite() || truncated < f64::from(i32::MIN) || truncated > f64::from(i32::MAX)
    {
        return None;
    }
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the value is whole and inside the i32 range (checked above)"
    )]
    Some(truncated as i32)
}

/// Every `content.npc_stat` row by NPC id.
#[derive(Debug, Clone, Default)]
pub struct NpcStatTable {
    stats: BTreeMap<NpcId, NpcStat>,
}

impl NpcStatTable {
    /// The table of `stats` (a later row of the same NPC replaces an earlier one).
    pub fn new(stats: impl IntoIterator<Item = NpcStat>) -> Self {
        Self {
            stats: stats.into_iter().map(|s| (s.npc_id, s)).collect(),
        }
    }

    /// The NPCs with a row, ascending.
    pub fn ids(&self) -> impl Iterator<Item = NpcId> {
        self.stats.keys().copied()
    }

    /// The values of `npc`, if it has a row.
    pub fn get(&self, npc: NpcId) -> Option<&NpcStat> {
        self.stats.get(&npc)
    }

    /// Whether `npc` has a combat-ready row ([`NpcStat::is_combat_ready`]).
    pub fn is_combat_ready(&self, npc: NpcId) -> bool {
        self.get(npc).is_some_and(NpcStat::is_combat_ready)
    }

    /// Number of rows.
    pub fn len(&self) -> usize {
        self.stats.len()
    }

    /// `true` if no row is loaded.
    pub fn is_empty(&self) -> bool {
        self.stats.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stat<T>(value: T) -> Option<Stat<T>> {
        Some(Stat {
            value,
            status: ValueStatus::Guessed,
        })
    }

    #[test]
    fn combat_ready_needs_level_health_damage_and_defense() {
        let mut row = NpcStat {
            level: stat(10),
            maximum_health: stat(100),
            damage: stat(20),
            ..NpcStat::empty(NpcId(1))
        };
        assert!(!row.is_combat_ready(), "no defense");
        row.defense = stat(5);
        assert!(row.is_combat_ready());
        row.attack = None;
        assert!(row.is_combat_ready(), "attack is no input");
        assert_eq!(row.attack_term().map(|s| s.value), Some(20));
    }

    #[test]
    fn a_missing_task_up_type_is_the_default() {
        let mut row = NpcStat::empty(NpcId(1));
        assert_eq!(row.quest_task_up(), EQuestTaskUpValueTypes::DefaultTaskUp);
        row.quest_task_up_type = stat(EQuestTaskUpValueTypes::EveryDamagedUser);
        assert_eq!(
            row.quest_task_up(),
            EQuestTaskUpValueTypes::EveryDamagedUser
        );
    }

    #[test]
    fn money_truncates_toward_zero() {
        for (stored, amount) in [
            (12.9_f32, Some(12)),
            (0.99, Some(0)),
            (-3.7, Some(-3)),
            (3e9, None),
            (f32::NAN, None),
        ] {
            let row = NpcStat {
                money: stat(stored),
                ..NpcStat::empty(NpcId(1))
            };
            assert_eq!(row.money_amount(), amount, "{stored}");
        }
        assert_eq!(NpcStat::empty(NpcId(1)).money_amount(), None);
    }

    #[test]
    fn a_drop_level_below_one_is_no_limit() {
        assert_eq!(DropLevelLimit::from_stored(0), DropLevelLimit::Unlimited);
        assert_eq!(DropLevelLimit::from_stored(-1), DropLevelLimit::Unlimited);
        assert_eq!(DropLevelLimit::from_stored(56), DropLevelLimit::UpTo(56));
        assert!(DropLevelLimit::UpTo(56).allows(56));
        assert!(!DropLevelLimit::UpTo(56).allows(57));
        assert!(DropLevelLimit::Unlimited.allows(85));
    }
}
