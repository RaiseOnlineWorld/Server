//! Bonus events in play (Phase 7 Task 24): more experience, gold or battle points for a time, in one
//! channel, one zone or on the whole server.
//!
//! **Who knows what.** The World side keeps the running ones ([`crate::world::event::bonus`]) and sends
//! every instance the whole list whenever it changes ([`BonusUpdate`]). An instance finds out by itself
//! when one ends: the list names the moment, so the last kill with a bonus does not depend on when a
//! message arrives. Before each tick is applied it writes the rates of its channel on its players
//! ([`AreaRates`]); [`crate::gain`] reads them there.
//!
//! **Two at once.** Different kinds stand side by side. Of two of the same kind (a weekend event of
//! the operator and one of a game master) the higher rate counts and they are never
//! added (guessed: `ServerBonusEventStatus` holds one rate for a kind); when it ends, the lower one goes on.
//!
//! **What the player sees** is a line in the log window when a bonus begins, changes or ends, and when the
//! player enters a channel where one runs. The text is ours: no record of the client that names a bonus event
//! is known.
//!
//! **The game master's page** (`WBP_RAP_ServerPage`, texts of the client): a list "Close All Bonus Events",
//! "Experience Event", "Coin Event", "Battle Point Event", "Gathering Exp Event", "Crafting Exp Event", the
//! fields "Rate" and "Duration", and the buttons "Start Current Event" for the current channel and "Start
//! Global Event" for the server. So the kind 0 closes, and `iMinuteDelay` is the length.

use std::time::{Duration, Instant};

use ro_content::{BONUS_PERCENT_MAXIMUM, BonusKind};
use ro_util::ZoneId;

use crate::gain::AreaRates;
use crate::world::event::director::RunScope;

const SECONDS_PER_MINUTE: u64 = 60;

/// The longest bonus event a game master may start, minutes: a day (guessed, our bound).
pub const BONUS_MINUTES_MAXIMUM: u16 = 1440;

/// A bonus event a game master asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BonusOrder {
    /// What is raised.
    pub kind: BonusKind,
    /// By how much, percent.
    pub percent: u16,
    /// For how long.
    pub minutes: u16,
}

/// What a game master asks of the bonus events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BonusCommand {
    /// Start one.
    Start(BonusOrder),
    /// Close all: in the game master's channel those that run in this channel only, from the global button
    /// every one on the server (guessed).
    CloseAll,
}

/// Why a bonus event is not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BonusRefusal {
    /// The rate.
    #[error("the rate must be 1 to {} percent", BONUS_PERCENT_MAXIMUM)]
    Percent,
    /// The length.
    #[error("the length must be 1 to {} minutes", BONUS_MINUTES_MAXIMUM)]
    Minutes,
}

impl BonusCommand {
    /// The command of the client's numbers. `kind` `None` = the first line of the list, which closes; the
    /// other two numbers then mean nothing.
    ///
    /// # Errors
    /// [`BonusRefusal`].
    pub fn read(kind: Option<BonusKind>, percent: i32, minutes: i32) -> Result<Self, BonusRefusal> {
        let within = |value: i32, highest: u16| {
            u16::try_from(value)
                .ok()
                .filter(|value| (1..=highest).contains(value))
        };
        let Some(kind) = kind else {
            return Ok(Self::CloseAll);
        };
        Ok(Self::Start(BonusOrder {
            kind,
            percent: within(percent, BONUS_PERCENT_MAXIMUM).ok_or(BonusRefusal::Percent)?,
            minutes: within(minutes, BONUS_MINUTES_MAXIMUM).ok_or(BonusRefusal::Minutes)?,
        }))
    }
}

impl BonusOrder {
    /// The length in seconds.
    pub fn seconds(&self) -> u32 {
        u32::from(self.minutes) * 60
    }
}

/// A bonus event that runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunningBonus {
    /// What is raised.
    pub kind: BonusKind,
    /// By how much, percent.
    pub percent: u16,
    /// Where.
    pub scope: RunScope,
    /// From this moment on it counts no more.
    pub ends: Instant,
}

/// Every bonus event that runs on the server, as World last knew it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BonusUpdate {
    /// Rises with every change: an instance ignores an older list.
    pub generation: u64,
    /// The running ones.
    pub running: Vec<RunningBonus>,
}

impl BonusUpdate {
    /// The bonus of `kind` that counts at `place` (zone and channel) at `now`: the highest rate, and of
    /// equal ones the one that lasts longest.
    pub fn strongest(
        &self,
        kind: BonusKind,
        (zone, channel): (ZoneId, u16),
        now: Instant,
    ) -> Option<&RunningBonus> {
        self.running
            .iter()
            .filter(|bonus| {
                bonus.kind == kind && bonus.ends > now && bonus.scope.holds(zone, channel)
            })
            .max_by_key(|bonus| (bonus.percent, bonus.ends))
    }

    /// The rates that count at `place` at `now`.
    pub fn rates(&self, place: (ZoneId, u16), now: Instant) -> AreaRates {
        let mut rates = AreaRates::default();
        for kind in BonusKind::ALL {
            if let Some(bonus) = self.strongest(kind, place, now) {
                *rate_mut(&mut rates, kind) = bonus.percent;
            }
        }
        rates
    }

    /// The lines for a player who was last told of `told` and now has `rates`, in the order of the kinds.
    pub fn lines(
        &self,
        place: (ZoneId, u16),
        now: Instant,
        mut told: AreaRates,
        mut rates: AreaRates,
    ) -> Vec<String> {
        BonusKind::ALL
            .into_iter()
            .filter_map(|kind| {
                let (before, after) = (*rate_mut(&mut told, kind), *rate_mut(&mut rates, kind));
                if before == after {
                    return None;
                }
                let what = name(kind);
                let Some(bonus) = self.strongest(kind, place, now) else {
                    return Some(format!("The {what} bonus event has ended."));
                };
                let minutes = minutes_left(bonus.ends.saturating_duration_since(now));
                Some(format!(
                    "Bonus event: +{after}% {what}, {minutes} min left."
                ))
            })
            .collect()
    }
}

/// The rate of `kind`.
pub(crate) fn rate_mut(rates: &mut AreaRates, kind: BonusKind) -> &mut u16 {
    match kind {
        BonusKind::Experience => &mut rates.experience,
        BonusKind::Gold => &mut rates.gold,
        BonusKind::BattlePoints => &mut rates.battle_points,
        BonusKind::GatheringExperience => &mut rates.gathering,
        BonusKind::CraftingExperience => &mut rates.crafting,
    }
}

pub(crate) const fn name(kind: BonusKind) -> &'static str {
    match kind {
        BonusKind::Experience => "experience",
        BonusKind::Gold => "gold",
        BonusKind::BattlePoints => "battle point",
        BonusKind::GatheringExperience => "gathering experience",
        BonusKind::CraftingExperience => "crafting experience",
    }
}

/// Whole minutes, a begun one counted.
pub(crate) fn minutes_left(left: Duration) -> u64 {
    left.as_secs()
        .saturating_add(u64::from(left.subsec_nanos() > 0))
        .div_ceil(SECONDS_PER_MINUTE)
}

#[cfg(test)]
mod tests;
