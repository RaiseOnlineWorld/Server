//! What an event changes of the rules of the instance it runs in (Phase 7 Task 6): the zone rules it
//! overrides and what a death costs in its room (plan decision D8). Resolved as the zone's own rule first,
//! then every running event by ascending priority, so the highest one decides (K15).
//!
//! The table of the deaths is `guessed` but for K229 (2): a death in a war event costs nothing; and the death match,
//! whose kills pay battle points (official: the guide F 20151 and the GM list F 31238 of 24 Dec 2026), which go back to
//! the stored character with the stay's final write ([`crate::player::Player::take_stay_points`]).

use std::collections::BTreeMap;

use ro_content::ZoneDefinition;
use ro_content::event::definition::EventModuleKind;

use crate::combat::target::ZoneRules;

/// What a death costs and what may be used, in a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeathCost {
    /// The death takes experience.
    pub takes_experience: bool,
    /// Fights wear the equipment.
    pub wears_equipment: bool,
    /// A killed player pays battle points to the killer.
    pub pays_battle_points: bool,
}

impl DeathCost {
    /// Outside of every event.
    pub const OUTSIDE: Self = Self {
        takes_experience: true,
        wears_equipment: true,
        pays_battle_points: true,
    };

    /// In the rooms of `module`. The Snowball War is a deathmatch by its module (that its kills pay battle points
    /// like the death match's is `guessed`); in the race nobody can die, so nothing is taken there either.
    pub const fn in_room_of(module: EventModuleKind) -> Self {
        match module {
            // The Five Clan crystal like the castle war: a clan fight for a place (`guessed`, K394).
            EventModuleKind::TeamWar | EventModuleKind::CastleWar | EventModuleKind::FiveClan => {
                Self {
                    takes_experience: false,
                    wears_equipment: false,
                    pays_battle_points: true,
                }
            }
            // Official: battle-point gain is on in the death match (F 20151, GL 24 Dec 2026).
            EventModuleKind::Deathmatch => Self {
                takes_experience: false,
                wears_equipment: false,
                pays_battle_points: true,
            },
            EventModuleKind::MountRace => Self {
                takes_experience: false,
                wears_equipment: false,
                pays_battle_points: false,
            },
            // K354 (2), the user's official play in Land of Despair: a death inside a dungeon loses no experience
            // (guessed for the other dungeons); the equipment wears and the battle points stay as outside.
            EventModuleKind::Dungeon => Self {
                takes_experience: false,
                wears_equipment: true,
                pays_battle_points: true,
            },
            EventModuleKind::BossTime
            | EventModuleKind::BossHourWindow
            | EventModuleKind::LuckyDraw
            | EventModuleKind::Sevenfold
            | EventModuleKind::Seasonal
            | EventModuleKind::Bonus
            | EventModuleKind::HuntingRace
            | EventModuleKind::CollectionRace => Self::OUTSIDE,
        }
    }
}

/// What one running event overrides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overrides {
    /// `event_definition.priority`.
    pub priority: i16,
    /// `event_definition.rule_override`: column of `content.zone_definition` → on or off.
    pub zone_rules: BTreeMap<String, bool>,
    /// The room's rule; `None` = the event has no room and leaves deaths alone.
    pub death: Option<DeathCost>,
}

/// The rules that hold in an instance now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolved {
    /// Who may fight whom, by nation.
    pub zone: ZoneRules,
    /// What a death costs.
    pub death: DeathCost,
}

/// The rules of `zone` with `running` on top. Events of equal priority keep their order: the one that began
/// later decides.
pub fn resolve<'run>(
    zone: Option<&ZoneDefinition>,
    running: impl IntoIterator<Item = &'run Overrides>,
) -> Resolved {
    let mut rules = Resolved {
        zone: zone.map(ZoneRules::of).unwrap_or_default(),
        death: DeathCost::OUTSIDE,
    };
    let mut ordered: Vec<&Overrides> = running.into_iter().collect();
    ordered.sort_by_key(|overrides| overrides.priority);
    for overrides in ordered {
        let rule = |name: &str| overrides.zone_rules.get(name).copied();
        if let Some(on) = rule("is_attack_same_nation") {
            rules.zone.attack_same_nation = on;
        }
        if let Some(on) = rule("is_attack_other_nation") {
            rules.zone.attack_other_nation = on;
        }
        if let Some(death) = overrides.death {
            rules.death = death;
        }
    }
    rules
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(priority: i16, same: Option<bool>, death: Option<DeathCost>) -> Overrides {
        Overrides {
            priority,
            zone_rules: same
                .map(|on| ("is_attack_same_nation".to_owned(), on))
                .into_iter()
                .collect(),
            death,
        }
    }

    #[test]
    fn higher_priority_override_wins() {
        let (low, high) = (event(0, Some(true), None), event(5, Some(false), None));
        for running in [[&low, &high], [&high, &low]] {
            assert!(!resolve(None, running).zone.attack_same_nation);
        }
        assert!(resolve(None, [&low]).zone.attack_same_nation);
        // An event that says nothing about a rule leaves the one below it.
        let silent = event(9, None, None);
        assert!(resolve(None, [&low, &silent]).zone.attack_same_nation);
        assert!(!resolve(None, []).zone.attack_same_nation);
    }

    #[test]
    fn team_room_death_takes_no_experience_and_wears_nothing() {
        let cost = |module| {
            let death = Some(DeathCost::in_room_of(module));
            let cost = resolve(None, [&event(0, None, death)]).death;
            (
                cost.takes_experience,
                cost.wears_equipment,
                cost.pays_battle_points,
            )
        };
        assert_eq!(cost(EventModuleKind::TeamWar), (false, false, true));
        assert_eq!(cost(EventModuleKind::CastleWar), (false, false, true));
        assert_eq!(cost(EventModuleKind::FiveClan), (false, false, true));
        // Official: the death match pays battle points (F 20151); nobody dies in the race.
        assert_eq!(cost(EventModuleKind::Deathmatch), (false, false, true));
        assert_eq!(cost(EventModuleKind::MountRace), (false, false, false));
        // K354 (2): no experience is lost inside a dungeon.
        assert_eq!(cost(EventModuleKind::Dungeon), (false, true, true));
        assert_eq!(resolve(None, []).death, DeathCost::OUTSIDE);
    }
}
