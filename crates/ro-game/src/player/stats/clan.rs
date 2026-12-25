//! What a player's clan gives it (Phase 6 Tasks 12b and 12c): the client's `ClanBuffBonuses` in the values
//! our clans have.
//!
//! | Bonus | Read by |
//! |---|---|
//! | strength, dexterity, defence, resistance | the recalc (`fad` §1.5, §1.6) |
//! | maximum HP and MP | the recalc's flat terms (`+0x1E88`, `+0x1E80`) |
//! | attack against monsters | the damage body (`fad` §2) |
//! | defence against monsters | the damage against a monster's hit; no read body has it (`guessed`) |
//! | experience, gold, battle points | a kill's reward and a box, beside the premium's |
//! | discount | repair, upgrade, gate and craft, added to the premium's percent (`re-premium.md`) |
//! | magic | nothing: no read body uses `MPStatBonusValue`; the client only shows it |

use ro_protocol::enums::EExternalBonusTypes;

/// The bonuses of a clan's buildings and of its Clan Premium, summed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClanBonuses {
    /// `STRStatBonusValue`.
    pub strength: i32,
    /// `DEXStatBonusValue`.
    pub dexterity: i32,
    /// `MPStatBonusValue`: the stat the client calls Magic.
    pub magic: i32,
    /// `PhysicalDefBonusValue`.
    pub physical_defence: i32,
    /// `PhysicalDefBonusPercent`.
    pub physical_defence_percent: i32,
    /// `ResistBonusValue`.
    pub resistance: i32,
    /// `MaxHPBonusValue`.
    pub max_health: i32,
    /// `MaxManaBonusValue`.
    pub max_mana: i32,
    /// `MonsterAPBonusPercent`.
    pub monster_attack_percent: i32,
    /// `MonsterDefBonusPercent`.
    pub monster_defence_percent: i32,
    /// `BattlePointBonusValue`: points for a rewarded kill.
    pub battle_points: i32,
    /// `XPBonusPercent`.
    pub experience_percent: u16,
    /// `GoldBonusPercent`.
    pub gold_percent: u16,
    /// `MarketDiscountBonusPercent`: "repair/upgrade/travelling/crafting costs" (client text).
    pub discount_percent: u16,
}

impl ClanBonuses {
    /// The bonus `kind` of a building with `value`; `None` for a kind no building of ours has, and for the
    /// places of the Warehouse, which are no bonus of a member.
    pub fn of(kind: EExternalBonusTypes, value: i32) -> Option<Self> {
        let none = Self::default();
        let percent = || u16::try_from(value).ok();
        Some(match kind {
            EExternalBonusTypes::StrStat => Self {
                strength: value,
                ..none
            },
            EExternalBonusTypes::DexStat => Self {
                dexterity: value,
                ..none
            },
            EExternalBonusTypes::MpStat => Self {
                magic: value,
                ..none
            },
            EExternalBonusTypes::MaxHpBonus => Self {
                max_health: value,
                ..none
            },
            EExternalBonusTypes::MaxMpBonus => Self {
                max_mana: value,
                ..none
            },
            EExternalBonusTypes::PhysicalDef => Self {
                physical_defence: value,
                ..none
            },
            // The client has one field for the three resistances the Magic Tower raises alike.
            EExternalBonusTypes::FireResistance => Self {
                resistance: value,
                ..none
            },
            EExternalBonusTypes::IceResistance | EExternalBonusTypes::LightResistance => none,
            EExternalBonusTypes::BattlePoint => Self {
                battle_points: value,
                ..none
            },
            EExternalBonusTypes::EarnedDropGold => Self {
                gold_percent: percent()?,
                ..none
            },
            EExternalBonusTypes::MonsterXp => Self {
                experience_percent: percent()?,
                ..none
            },
            EExternalBonusTypes::PhysicalAttackAgainstMonster => Self {
                monster_attack_percent: value,
                ..none
            },
            EExternalBonusTypes::PhysicalDefenseAgainstMonster => Self {
                monster_defence_percent: value,
                ..none
            },
            EExternalBonusTypes::DiscountMarketplace => Self {
                discount_percent: percent()?,
                ..none
            },
            _ => return None,
        })
    }

    /// Both together.
    #[must_use]
    pub fn plus(self, other: Self) -> Self {
        let add = i32::saturating_add;
        let percent = u16::saturating_add;
        Self {
            strength: add(self.strength, other.strength),
            dexterity: add(self.dexterity, other.dexterity),
            magic: add(self.magic, other.magic),
            physical_defence: add(self.physical_defence, other.physical_defence),
            physical_defence_percent: add(
                self.physical_defence_percent,
                other.physical_defence_percent,
            ),
            resistance: add(self.resistance, other.resistance),
            max_health: add(self.max_health, other.max_health),
            max_mana: add(self.max_mana, other.max_mana),
            monster_attack_percent: add(self.monster_attack_percent, other.monster_attack_percent),
            monster_defence_percent: add(
                self.monster_defence_percent,
                other.monster_defence_percent,
            ),
            battle_points: add(self.battle_points, other.battle_points),
            experience_percent: percent(self.experience_percent, other.experience_percent),
            gold_percent: percent(self.gold_percent, other.gold_percent),
            discount_percent: percent(self.discount_percent, other.discount_percent),
        }
    }
}

/// Bonuses that are on now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunningBonus {
    /// What they give.
    pub bonuses: ClanBonuses,
    /// The Unix second they end at; `None`: a building that never pauses.
    pub ends_at: Option<i64>,
}

/// What of `running` counts at `now_unix_s`, and when the next of them ends.
pub(crate) fn running_at(running: &[RunningBonus], now_unix_s: i64) -> (ClanBonuses, Option<i64>) {
    let on = running
        .iter()
        .filter(|bonus| bonus.ends_at.is_none_or(|end| end > now_unix_s));
    let sum = on
        .clone()
        .fold(ClanBonuses::default(), |sum, bonus| sum.plus(bonus.bonuses));
    (sum, on.filter_map(|bonus| bonus.ends_at).min())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bonus_counts_up_to_its_last_second() {
        let of = |kind, value, ends_at| RunningBonus {
            bonuses: ClanBonuses::of(kind, value).unwrap(),
            ends_at,
        };
        let running = [
            of(EExternalBonusTypes::StrStat, 24, Some(100)),
            of(EExternalBonusTypes::MonsterXp, 18, Some(200)),
            of(EExternalBonusTypes::MonsterXp, 20, Some(300)),
            of(EExternalBonusTypes::DiscountMarketplace, 14, None),
        ];
        let at = |now| {
            let (sum, next) = running_at(&running, now);
            let seen = (sum.strength, sum.experience_percent, sum.discount_percent);
            (seen, next)
        };
        assert_eq!(at(99), ((24, 38, 14), Some(100)));
        assert_eq!(at(100), ((0, 38, 14), Some(200)));
        assert_eq!(at(200), ((0, 20, 14), Some(300)));
        assert_eq!(at(300), ((0, 0, 14), None));
        assert_eq!(running_at(&[], 1), (ClanBonuses::default(), None));
    }

    /// The Magic Tower raises three resistances by one number; the client adds one number to all.
    #[test]
    fn the_resistances_are_not_counted_three_times() {
        let kinds = [
            EExternalBonusTypes::FireResistance,
            EExternalBonusTypes::IceResistance,
            EExternalBonusTypes::LightResistance,
        ];
        let sum = kinds.iter().fold(ClanBonuses::default(), |sum, kind| {
            sum.plus(ClanBonuses::of(*kind, 24).unwrap())
        });
        assert_eq!(sum.resistance, 24);
        let places = ClanBonuses::of(EExternalBonusTypes::ClanBuildingItemSlot, 26);
        assert_eq!(places, None);
        let negative = ClanBonuses::of(EExternalBonusTypes::EarnedDropGold, -1);
        assert_eq!(negative, None);
    }
}
