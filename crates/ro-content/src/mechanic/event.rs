//! The server's own numbers of the events and duels (Phase 7): further rows of `content.mechanic_setting`
//! under the same checks as [`super::MechanicKey`], in a list of their own, because no combat rule reads
//! them. Every key starts with `Event` or `Duel`; [`SETTINGS`] holds each with its unit, its range and the
//! value the migration seeds.
//!
//! What one event decides for itself stays in `event_definition.configuration` ([`crate::event::config`]).

use std::time::Duration;

use super::{MechanicProblem, MechanicRow, MechanicUnit, parse_whole};

const MS_PER_MINUTE: i64 = 60_000;
const HOUR_MS: i64 = 60 * MS_PER_MINUTE;
const LAST_MINUTE_OF_DAY: i64 = 1_439;
/// The largest item number (`content.item.item_id` is an `integer`).
const ITEM_MAXIMUM: i64 = 2_147_483_647;

macro_rules! event_settings {
    ($($(#[$doc:meta])+ $key:ident: $unit:ident, $minimum:expr, $maximum:expr, $start:expr;)+) => {
        /// A key of an event or duel setting (`setting_key` equals the variant name).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum EventSettingKey {
            $($(#[$doc])+ $key,)+
        }

        /// Every key with its unit, its range and the value of the seed, in declaration order.
        const SETTINGS: &[Definition] = &[
            $(Definition {
                key: EventSettingKey::$key,
                name: stringify!($key),
                unit: MechanicUnit::$unit,
                minimum: $minimum,
                maximum: $maximum,
                start: $start,
            },)+
        ];
    };
}

struct Definition {
    key: EventSettingKey,
    name: &'static str,
    unit: MechanicUnit,
    minimum: i64,
    maximum: i64,
    start: i64,
}

event_settings! {
    /// Rooms open at once on this server (`guessed`).
    EventMaximumOpenRooms: Count, 1, 1_000, 100;
    /// How long a room stays open with nobody inside (`guessed`).
    EventEmptyRoomGraceMs: Milliseconds, 1_000, HOUR_MS, 120_000;
    /// How long a closing room waits for its players to go home (`guessed`).
    EventRoomCloseForceMs: Milliseconds, 1_000, HOUR_MS, 30_000;
    /// How long a member of a war event may be away after a lost connection (K223 (3), K226 (3)).
    EventAwayMs: Milliseconds, 0, HOUR_MS, 60_000;
    /// How long a room waits for its last player before the preparation begins (`guessed`: the life of the
    /// credential a player enters with).
    EventRoomStartWaitMs: Milliseconds, 0, HOUR_MS, 60_000;
    /// How long the result stands before a room sends its players home (`guessed`).
    EventResultMs: Milliseconds, 0, HOUR_MS, 10_000;
    /// The countdown before a paused fight goes on (`guessed`).
    EventResumeCountdownMs: Milliseconds, 0, MS_PER_MINUTE, 5_000;
    /// The points of a killed player in a team war (`guessed`).
    EventPlayerKillPoints: Count, 0, 1_000, 1;
    /// How long the corpse of an event's boss lies that has no time of its own (`guessed`).
    EventBossCorpseMs: Milliseconds, 0, HOUR_MS, 60_000;
    /// The registration of an event with rooms opens so long before its start (K409 (10): 4 minutes, `guessed`: no
    /// official text names one).
    EventRegistrationLeadMinutes: Count, 0, 1_440, 4;
    /// The most players of a team where the event names no number (`guessed`).
    EventTeamSize: Count, 1, 255, 8;
    /// The fewest players of a team where the event names no number (`guessed`; the user keeps 2, K303 (3)).
    EventMinimumTeamSize: Count, 1, 255, 2;
    /// The most players of a room of everybody against everybody where the event names no number (`guessed`).
    EventFreeForAllPlayers: Count, 2, 500, 50;
    /// A start noticed no later than this is on time (`guessed`).
    EventStartOnTimeMs: Milliseconds, 1_000, HOUR_MS, 60_000;
    /// A start waits so long for the run before it to be closed (`guessed`).
    EventCloseWaitMs: Milliseconds, 0, HOUR_MS, 60_000;
    /// The dungeon entries renew at this minute of the day in UTC: 12:00 Turkish time (K226 (1)).
    EventDungeonResetMinuteUtc: Count, 0, LAST_MINUTE_OF_DAY, 540;
    /// 1 = a dungeon entry needs an active premium (official).
    EventDungeonEntryNeedsPremium: Count, 0, 1, 1;
    /// How long the players stay in a finished dungeon before they go to town: 30 s (official guide F 16764,
    /// 2023-02-03; K411). The room waits longer for a player without a connection (`LATE_GRACE`).
    EventDungeonLingerMs: Milliseconds, 0, HOUR_MS, 30_000;
    /// The first vote to give up comes so long after the start of the fight (`guessed`).
    EventSurrenderEarliestMs: Milliseconds, 0, HOUR_MS, 300_000;
    /// How long a vote to give up is open (`guessed`).
    EventSurrenderVoteMs: Milliseconds, 1_000, HOUR_MS, 30_000;
    /// The next vote to give up comes so long after a lost one (`guessed`).
    EventSurrenderAgainMs: Milliseconds, 0, HOUR_MS, 180_000;
    /// A player without input for so long may be voted out (`guessed`).
    EventInactiveAfterMs: Milliseconds, 1_000, HOUR_MS, 60_000;
    /// How long a vote against an inactive player is open (`guessed`).
    EventInactiveVoteMs: Milliseconds, 1_000, HOUR_MS, 30_000;
    /// No new vote against the same player for so long (`guessed`).
    EventInactiveAgainMs: Milliseconds, 0, HOUR_MS, 180_000;
    /// The Kill Coin of the lucky draw (PN 10.0.6, 17 May 2025): the item a kill of the enemy nation gives while a
    /// draw sells tickets; 0 = none. The number is the client's item "Kill coin" (`ITEMEXT_22` 508210007).
    EventKillCoinItem: Count, 0, ITEM_MAXIMUM, 508_210_007;
    /// The zone whose kills give the Kill Coin: Death Valley (PN 10.0.6).
    EventKillCoinZone: Count, 1, 65_535, 6_000;
    /// Kill Coins of one kill for each taker (PN 10.0.6: "each kill drops 1").
    EventKillCoinsPerKill: Count, 0, 1_000, 1;
    /// Sevenfold: a monster stops taking damage when living players of both nations stand in its slot for longer
    /// than this (official, F 22130, 2025-12-04).
    EventSevenfoldContestMs: Milliseconds, 0, HOUR_MS, 60_000;
    /// The HP each side of a duel needs ("You need to have at least 100 hp to duel.", client text).
    DuelMinimumHealth: Count, 1, 1_000_000, 100;
    /// The radius of the ring of a duel, as the client draws it.
    DuelRingRadiusCm: Centimetres, 100, 100_000, 2_600;
    /// How far apart the two may stand until the duel starts (`guessed`: as a trade).
    DuelAskRangeCm: Centimetres, 100, 100_000, 1_000;
    /// How long a challenge waits for its answer (`guessed`).
    DuelQuestionMs: Milliseconds, 1_000, HOUR_MS, 30_000;
    /// The time between two challenges of one player (`guessed`).
    DuelAskCooldownMs: Milliseconds, 0, HOUR_MS, 3_000;
    /// How long a player must have been out of any fight before a duel (`guessed`).
    DuelCalmMs: Milliseconds, 0, HOUR_MS, 10_000;
    /// The time between the start of a duel and the first hit that counts (`guessed`).
    DuelCountdownMs: Milliseconds, 0, MS_PER_MINUTE, 3_000;
    /// How long a duellist may stay outside the ring (`guessed`).
    DuelOutsideMs: Milliseconds, 0, MS_PER_MINUTE, 5_000;
    /// The longest duel (`guessed`).
    DuelMaximumMs: Milliseconds, 1_000, HOUR_MS, 300_000;
    /// How long the two cannot harm each other after a duel (`guessed`).
    DuelTruceMs: Milliseconds, 0, MS_PER_MINUTE, 10_000;
}

impl EventSettingKey {
    /// Every key, in declaration order.
    pub fn all() -> impl Iterator<Item = Self> {
        SETTINGS.iter().map(|setting| setting.key)
    }

    /// The `setting_key` text.
    pub fn name(self) -> &'static str {
        SETTINGS
            .get(self.index())
            .map_or("", |setting| setting.name)
    }

    /// The value the migration seeds.
    pub fn start(self) -> i64 {
        SETTINGS
            .get(self.index())
            .map_or(0, |setting| setting.start)
    }

    /// The unit the value is stored in.
    pub fn unit(self) -> MechanicUnit {
        SETTINGS
            .get(self.index())
            .map_or(MechanicUnit::Count, |setting| setting.unit)
    }

    /// The key of a `setting_key` text, if it is one of these.
    pub fn parse(text: &str) -> Option<Self> {
        SETTINGS
            .iter()
            .find(|setting| setting.name == text)
            .map(|setting| setting.key)
    }

    /// The declaration order is the order of [`SETTINGS`]: both come from one list.
    const fn index(self) -> usize {
        self as usize
    }
}

/// The value of every [`EventSettingKey`], all present and valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSettings {
    values: Vec<i64>,
}

impl EventSettings {
    /// The values of the seed: what a database without a change of the operator holds.
    pub fn seeded() -> Self {
        Self {
            values: SETTINGS.iter().map(|setting| setting.start).collect(),
        }
    }

    /// Checks the rows of these keys and builds the settings: the first problem, with its key, is the error.
    ///
    /// # Errors
    /// [`MechanicProblem`].
    pub fn from_rows(rows: &[MechanicRow]) -> Result<Self, (String, MechanicProblem)> {
        let mut found: Vec<Option<i64>> = vec![None; SETTINGS.len()];
        for row in rows {
            let setting = SETTINGS
                .iter()
                .find(|setting| setting.name == row.key)
                .ok_or_else(|| (row.key.clone(), MechanicProblem::Unknown))?;
            let value = parse_whole(row, setting.unit, setting.minimum, setting.maximum)
                .map_err(|problem| (row.key.clone(), problem))?;
            if let Some(slot) = found.get_mut(setting.key.index()) {
                *slot = Some(value);
            }
        }
        let values = SETTINGS
            .iter()
            .zip(found)
            .map(|(setting, value)| {
                value.ok_or_else(|| (setting.name.to_owned(), MechanicProblem::Missing))
            })
            .collect::<Result<Vec<i64>, _>>()?;
        Ok(Self { values })
    }

    /// These settings with another value of `key`, for tests.
    #[must_use]
    pub fn with(mut self, key: EventSettingKey, value: i64) -> Self {
        if let Some(slot) = self.values.get_mut(key.index()) {
            *slot = value;
        }
        self
    }

    /// The whole number of `key`.
    pub fn count(&self, key: EventSettingKey) -> i64 {
        self.values
            .get(key.index())
            .copied()
            .unwrap_or_else(|| key.start())
    }

    /// The duration of a key in milliseconds.
    pub fn duration(&self, key: EventSettingKey) -> Duration {
        // The range check of the load keeps every duration at 0 or above.
        Duration::from_millis(u64::try_from(self.count(key)).unwrap_or(0))
    }

    /// The number of settings.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Always `false`: the settings hold every key.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    fn row(key: EventSettingKey, value: &str) -> MechanicRow {
        let unit = match key.unit() {
            MechanicUnit::Milliseconds => Some("ms"),
            MechanicUnit::Centimetres => Some("cm"),
            _ => Some("count"),
        };
        MechanicRow {
            key: key.name().to_owned(),
            value: value.to_owned(),
            unit: unit.map(str::to_owned),
            status: "guessed".to_owned(),
        }
    }

    fn seeded() -> Vec<MechanicRow> {
        EventSettingKey::all()
            .map(|key| row(key, &key.start().to_string()))
            .collect()
    }

    #[test]
    fn every_key_is_read_back_by_its_name_and_starts_inside_its_range() {
        assert_eq!(SETTINGS.len(), 38, "vacuum guard");
        for (place, setting) in SETTINGS.iter().enumerate() {
            assert_eq!(setting.key.index(), place, "{}", setting.name);
            assert_eq!(EventSettingKey::parse(setting.name), Some(setting.key));
            assert!(
                (setting.minimum..=setting.maximum).contains(&setting.start),
                "{}",
                setting.name
            );
            assert!(
                setting.name.starts_with("Event") || setting.name.starts_with("Duel"),
                "{}",
                setting.name
            );
        }
        assert_eq!(
            EventSettings::from_rows(&seeded()),
            Ok(EventSettings::seeded())
        );
    }

    /// K409 (10): rooms take registrations 4 minutes before the start; PN 10.0.6: one Kill Coin per kill in Death
    /// Valley (zone 6000), the client's item 508210007.
    #[test]
    fn the_seed_holds_the_four_minute_registration_and_the_kill_coin() {
        let seeded = EventSettings::seeded();
        assert_eq!(
            seeded.count(EventSettingKey::EventRegistrationLeadMinutes),
            4
        );
        assert_eq!(
            seeded.count(EventSettingKey::EventKillCoinItem),
            508_210_007
        );
        assert_eq!(seeded.count(EventSettingKey::EventKillCoinZone), 6_000);
        assert_eq!(seeded.count(EventSettingKey::EventKillCoinsPerKill), 1);
    }

    #[test]
    fn a_missing_a_foreign_and_a_wrong_row_are_refused() {
        let mut rows = seeded();
        let gone = rows.remove(0);
        assert_eq!(
            EventSettings::from_rows(&rows),
            Err((gone.key, MechanicProblem::Missing))
        );
        let mut rows = seeded();
        rows.push(MechanicRow {
            key: "EventSomething".to_owned(),
            ..row(EventSettingKey::EventAwayMs, "1")
        });
        assert_eq!(
            EventSettings::from_rows(&rows),
            Err(("EventSomething".to_owned(), MechanicProblem::Unknown))
        );
        for (value, problem) in [
            (
                "-1",
                MechanicProblem::OutOfRange {
                    value: -1.0,
                    minimum: 0.0,
                    maximum: 3_600_000.0,
                },
            ),
            (
                "0.5",
                MechanicProblem::NotANumber {
                    value: "0.5".to_owned(),
                },
            ),
        ] {
            assert_eq!(
                EventSettings::from_rows(&[row(EventSettingKey::EventAwayMs, value)]),
                Err(("EventAwayMs".to_owned(), problem))
            );
        }
    }
}
