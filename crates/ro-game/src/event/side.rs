//! Who fights whom in the room of an event (Phase 7 Task 6, `can_attack` of the plan's event module): the
//! side a player stands on is written to its unit in the apply phase, and the one target rule of the
//! server reads it ([`crate::combat::target::validate`]). Without a side the zone's rule decides.

/// The side of a player in a running event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventSide {
    /// Fights nobody now: the preparation, a pause, the time after the end, no character chosen yet.
    Peace,
    /// Fights the players of the other teams, whatever their nation.
    Team(u8),
    /// Fights everybody else.
    Free,
}

/// Whether two players of these sides may fight; `None` = no event decides, the zone does. A player without
/// a side beside one with a side (a GM who looks on) fights nobody.
pub const fn may_fight(attacker: Option<EventSide>, target: Option<EventSide>) -> Option<bool> {
    match (attacker, target) {
        (None, None) => None,
        (Some(EventSide::Free), Some(EventSide::Free)) => Some(true),
        (Some(EventSide::Team(one)), Some(EventSide::Team(two))) => Some(one != two),
        _ => Some(false),
    }
}

/// Whether a player may help another one, as far as an event has a say.
pub const fn may_help_in_event(helper: Option<EventSide>, helped: Option<EventSide>) -> bool {
    match (helper, helped) {
        (Some(EventSide::Team(one)), Some(EventSide::Team(two))) => one == two,
        (Some(EventSide::Free), _) | (_, Some(EventSide::Free)) => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::EventSide::{Free, Peace, Team};
    use super::*;

    #[test]
    fn help_stays_in_the_team() {
        for (helper, helped, expected) in [
            (None, None, true),
            (Some(Team(1)), Some(Team(1)), true),
            (Some(Team(1)), Some(Team(2)), false),
            (Some(Free), Some(Free), false),
            (Some(Free), Some(Peace), false),
            (Some(Peace), Some(Peace), true),
        ] {
            assert_eq!(
                may_help_in_event(helper, helped),
                expected,
                "{helper:?} {helped:?}"
            );
        }
    }

    #[test]
    fn teams_fight_each_other_and_nobody_fights_in_peace() {
        for (attacker, target, expected) in [
            (None, None, None),
            (Some(Team(1)), Some(Team(2)), Some(true)),
            (Some(Team(1)), Some(Team(1)), Some(false)),
            (Some(Free), Some(Free), Some(true)),
            (Some(Free), Some(Peace), Some(false)),
            (Some(Peace), Some(Team(1)), Some(false)),
            (None, Some(Free), Some(false)),
            (Some(Team(2)), None, Some(false)),
        ] {
            assert_eq!(
                may_fight(attacker, target),
                expected,
                "{attacker:?} {target:?}"
            );
        }
    }
}
