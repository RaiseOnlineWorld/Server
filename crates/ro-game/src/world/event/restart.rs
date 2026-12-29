//! What a stop of the server means for an event that was running (plan decision D7): one rule per module,
//! in code. The orderly shutdown and the boot after a crash follow the same table.
//!
//! | Module | Rule | Why |
//! |---|---|---|
//! | team war, deathmatch, mount race, dungeon, castle war | [`RestartRule::Close`] | its players stood in rooms, and rooms do not outlive the process; the castle keeps its owner |
//! | Sevenfold, hour-window bosses, seasonal events | [`RestartRule::Resume`] | attached to a zone, its state is stored |
//! | lucky draw | [`RestartRule::ResumeOrDraw`] | the tickets are paid; a draw whose time has come is held first |
//! | hunting race | [`RestartRule::ResumeOrDraw`] | its scores are stored; a race whose week is over is paid first |
//! | time boss | [`RestartRule::Resume`] | an open run means that nobody killed the boss |
//! | bonus | [`RestartRule::Resume`] | its rate and its end are stored |

use ro_content::event::definition::EventModuleKind;

/// What a stop of the server does to a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartRule {
    /// The run is closed (`server_stop`); nothing is paid.
    Close,
    /// The run goes on when its end lies ahead, else it is closed.
    Resume,
    /// As [`Self::Resume`], but a run whose end has passed settles its round before it is closed.
    ResumeOrDraw,
}

impl RestartRule {
    /// The rule of a module.
    pub fn of(module: EventModuleKind) -> Self {
        match module {
            EventModuleKind::TeamWar
            | EventModuleKind::Deathmatch
            | EventModuleKind::MountRace
            | EventModuleKind::Dungeon
            | EventModuleKind::CastleWar
            // A stop ends the Five Clan crystal like the castle war: its bases and losses are in memory only.
            | EventModuleKind::FiveClan => Self::Close,
            EventModuleKind::Sevenfold
            | EventModuleKind::BossTime
            | EventModuleKind::BossHourWindow
            | EventModuleKind::Seasonal
            | EventModuleKind::Bonus
            | EventModuleKind::CollectionRace => Self::Resume,
            EventModuleKind::LuckyDraw | EventModuleKind::HuntingRace => Self::ResumeOrDraw,
        }
    }
}

/// What the boot does with a run it finds open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootStep {
    /// The row stays open, the module is attached again.
    Resume {
        /// The seconds that are left; `None` = the event has no fixed length.
        seconds_left: Option<i64>,
    },
    /// The row is closed.
    Close {
        /// The round is drawn and paid first (lucky draw only).
        draw_first: bool,
    },
}

/// The step for an open run. `ends_at` is its planned end; `still_due` answers for a run without one:
/// whether the start would still be made up for now, had it not happened (`schedule::late_run`). That is
/// the only bound such a run has: a boss of 17:00 stands again after a restart at 17:20, not at 22:00.
///
/// A run that ends at this very moment is over.
pub fn boot_step(rule: RestartRule, ends_at: Option<i64>, still_due: bool, now: i64) -> BootStep {
    let seconds_left = ends_at.map(|end| end.saturating_sub(now));
    let goes_on = seconds_left.map_or(still_due, |left| left > 0);
    match rule {
        RestartRule::Resume | RestartRule::ResumeOrDraw if goes_on => {
            BootStep::Resume { seconds_left }
        }
        RestartRule::ResumeOrDraw => BootStep::Close { draw_first: true },
        RestartRule::Close | RestartRule::Resume => BootStep::Close { draw_first: false },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_797_937_200;

    #[test]
    fn boot_closes_room_runs() {
        let rooms = [
            EventModuleKind::TeamWar,
            EventModuleKind::Deathmatch,
            EventModuleKind::MountRace,
            EventModuleKind::Dungeon,
            EventModuleKind::CastleWar,
            EventModuleKind::FiveClan,
        ];
        for module in rooms {
            assert_eq!(
                boot_step(RestartRule::of(module), Some(NOW + 600), true, NOW),
                BootStep::Close { draw_first: false },
                "{module:?}"
            );
        }
    }

    #[test]
    fn attached_run_survives_a_restart() {
        for module in [
            EventModuleKind::Sevenfold,
            EventModuleKind::BossHourWindow,
            EventModuleKind::LuckyDraw,
            EventModuleKind::Seasonal,
            EventModuleKind::Bonus,
            EventModuleKind::HuntingRace,
            EventModuleKind::CollectionRace,
        ] {
            assert_eq!(
                boot_step(RestartRule::of(module), Some(NOW + 600), false, NOW),
                BootStep::Resume {
                    seconds_left: Some(600)
                },
                "{module:?}"
            );
        }
    }

    #[test]
    fn attached_run_past_its_end_is_closed() {
        let sevenfold = RestartRule::of(EventModuleKind::Sevenfold);
        for ends_at in [NOW, NOW - 1] {
            assert_eq!(
                boot_step(sevenfold, Some(ends_at), true, NOW),
                BootStep::Close { draw_first: false }
            );
        }
    }

    #[test]
    fn a_draw_whose_time_has_come_is_held_before_the_close() {
        let draw = RestartRule::of(EventModuleKind::LuckyDraw);
        assert_eq!(
            boot_step(draw, Some(NOW), false, NOW),
            BootStep::Close { draw_first: true }
        );
    }

    #[test]
    fn a_boss_stands_again_only_while_its_start_would_be_made_up_for() {
        let boss = RestartRule::of(EventModuleKind::BossTime);
        assert_eq!(
            boot_step(boss, None, true, NOW),
            BootStep::Resume { seconds_left: None }
        );
        assert_eq!(
            boot_step(boss, None, false, NOW),
            BootStep::Close { draw_first: false }
        );
    }
}
