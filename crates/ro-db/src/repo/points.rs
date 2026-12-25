//! Battle points, action points and Rise Cash as differences (Phase 6 Task 3, used by Tasks 12 and 18;
//! `docs/data/tables/character.md`, `account.md`).
//!
//! **Every writer is relative**, so the order of the writers does not matter: a donation, a refund and a
//! save ([`super::character::CharacterSnapshot::points`]) each add their own difference and none writes
//! back a value it read before. The purchase of battle points by a character that has none
//! ([`super::ServiceChange::BattlePoints`]) is no exception: from 0 its number is a difference.
//!
//! **The monthly reset of the action points** needs no job: the stored points belong to the stored game
//! day (`action_points_reset_day`). A delta of a later period replaces them, a delta of the same period
//! adds, a delta of an earlier period is dropped, so a late save cannot bring last month back. A delta
//! without action points leaves them and their day alone, unless it says that the month began
//! ([`PointDelta::brings_month`]): then what is stored of an earlier month ends with it.

use jiff::civil::Date;
use ro_util::CharacterId;

use super::social::{SocialRepoError, one_row};
use crate::DbError;

/// The month of action points a game day belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointPeriod {
    /// The game day (the Turkish calendar date it starts on), inside `starts .. ends`.
    pub day: Date,
    /// The first game day of the period.
    pub starts: Date,
    /// The first game day of the next period.
    pub ends: Date,
}

impl PointPeriod {
    /// The period, `None` when `day` lies outside `starts .. ends`.
    pub fn new(day: Date, starts: Date, ends: Date) -> Option<Self> {
        (starts <= day && day < ends).then_some(Self { day, starts, ends })
    }
}

/// What a character earned or lost since its last write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointDelta {
    /// Signed change of `loyalty`; the stored value stops at 0.
    pub battle_points: i64,
    /// Signed change of `loyalty_monthly`; the stored value stops at 0.
    pub battle_points_monthly: i64,
    /// Signed change of `action_points`; the stored value stops at 0.
    pub action_points: i32,
    /// The period the action points were earned in.
    pub period: PointPeriod,
    /// The stored action points are brought into `period` even when none were earned.
    pub brings_month: bool,
}

impl PointDelta {
    /// Nothing earned in `period`.
    pub fn none(period: PointPeriod) -> Self {
        Self {
            battle_points: 0,
            battle_points_monthly: 0,
            action_points: 0,
            period,
            brings_month: false,
        }
    }

    /// Whether it changes nothing.
    pub fn is_empty(&self) -> bool {
        self.battle_points == 0 && self.battle_points_monthly == 0 && !self.in_month()
    }

    /// Whether the stored action points are brought into the month of this delta.
    pub(super) fn in_month(&self) -> bool {
        self.brings_month || self.action_points != 0
    }

    /// This delta and the `newer` one of the same character in one. Action points of an earlier month are
    /// gone by then.
    #[must_use]
    pub fn then(self, newer: Self) -> Self {
        let same_month = self.period.starts == newer.period.starts;
        let action_points = if same_month { self.action_points } else { 0 };
        Self {
            battle_points: self.battle_points.saturating_add(newer.battle_points),
            battle_points_monthly: self
                .battle_points_monthly
                .saturating_add(newer.battle_points_monthly),
            action_points: action_points.saturating_add(newer.action_points),
            period: newer.period,
            brings_month: self.brings_month || newer.brings_month,
        }
    }

    /// The stored action points and their day after this delta: the rule of [`add`] for the memory
    /// repository.
    pub(super) fn action_points_after(&self, stored: i32, day: Option<Date>) -> (i32, Date) {
        match day {
            Some(day) if day >= self.period.ends => (stored, day),
            Some(day) if day < self.period.starts => (self.action_points.max(0), self.period.day),
            _ => (
                stored.saturating_add(self.action_points).max(0),
                day.map_or(self.period.day, |day| day.max(self.period.day)),
            ),
        }
    }
}

/// Points paid (negative) or given (positive): refused when a value would fall below 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PointChange {
    /// Signed change of `loyalty`.
    pub loyalty: i64,
    /// Signed change of `loyalty_monthly`.
    pub loyalty_monthly: i64,
    /// Signed change of `action_points`.
    pub action_points: i32,
    /// Signed change of the account's Rise Cash.
    pub cash: i64,
}

/// The conflict of a price the points do not cover.
pub const POINTS_REFUSED: &str = "the points would fall below 0";
/// The conflict of a price the account's Rise Cash does not cover.
pub const CASH_REFUSED: &str = "the account's Rise Cash would fall below 0";
/// The conflict of points for a character that is not there or deleted.
pub(crate) const NO_POINT_OWNER: &str = "no such character";

/// Adds `delta` to the living character `character` (module documentation).
pub(super) async fn add(
    tx: &mut sqlx::PgConnection,
    character: CharacterId,
    delta: &PointDelta,
) -> Result<(), SocialRepoError> {
    let done = write(tx, character, delta, delta.in_month()).await?;
    one_row(&done, NO_POINT_OWNER)
}

/// [`add`] for a character save.
pub(super) async fn save(
    tx: &mut sqlx::PgConnection,
    character: CharacterId,
    delta: &PointDelta,
) -> Result<(), DbError> {
    if delta.is_empty() {
        return Ok(());
    }
    let done = write(tx, character, delta, delta.in_month()).await?;
    if done.rows_affected() == 1 {
        Ok(())
    } else {
        Err(DbError::NoSuchRow("character"))
    }
}

/// `in_month`: the action points are brought into the month of `delta` too.
async fn write(
    tx: &mut sqlx::PgConnection,
    character: CharacterId,
    delta: &PointDelta,
    in_month: bool,
) -> Result<sqlx::postgres::PgQueryResult, sqlx::Error> {
    sqlx::query!(
        "UPDATE game.character SET
             loyalty = GREATEST(loyalty + $2::int8, 0),
             loyalty_monthly = GREATEST(loyalty_monthly + $3::int8, 0),
             action_points = CASE
                 WHEN NOT $8::bool THEN action_points
                 WHEN action_points_reset_day >= $7::text::date THEN action_points
                 WHEN action_points_reset_day < $6::text::date THEN GREATEST($4::int4, 0)
                 ELSE LEAST(GREATEST(action_points::int8 + $4::int4, 0), 2147483647)::int4 END,
             action_points_reset_day = CASE
                 WHEN NOT $8::bool THEN action_points_reset_day
                 ELSE GREATEST(COALESCE(action_points_reset_day, $5::text::date), $5::text::date) END
         WHERE character_id = $1 AND deleted_at IS NULL",
        character.0,
        delta.battle_points,
        delta.battle_points_monthly,
        delta.action_points,
        delta.period.day.to_string(),
        delta.period.starts.to_string(),
        delta.period.ends.to_string(),
        in_month,
    )
    .execute(tx)
    .await
}

/// Pays or gives `change`: the account's Rise Cash first (the lock order account, character), then the
/// character's points, each only when nothing falls below 0. The unsaved delta of the character goes
/// before it ([`add`]).
pub(super) async fn take(
    tx: &mut sqlx::PgConnection,
    character: CharacterId,
    carried: &PointDelta,
    change: &PointChange,
) -> Result<(), SocialRepoError> {
    if change.cash != 0 {
        let done = sqlx::query!(
            "UPDATE game.account SET cash = cash + $2
             WHERE account_id = (SELECT account_id FROM game.character
                                 WHERE character_id = $1 AND deleted_at IS NULL)
               AND cash + $2 >= 0",
            character.0,
            change.cash,
        )
        .execute(&mut *tx)
        .await?;
        one_row(&done, CASH_REFUSED)?;
    }
    let in_month = carried.in_month() || change.action_points != 0;
    let done = write(&mut *tx, character, carried, in_month).await?;
    one_row(&done, NO_POINT_OWNER)?;
    let done = sqlx::query!(
        "UPDATE game.character SET
             loyalty = loyalty + $2, loyalty_monthly = loyalty_monthly + $3,
             action_points = action_points + $4
         WHERE character_id = $1 AND deleted_at IS NULL
           AND loyalty + $2 >= 0 AND loyalty_monthly + $3 >= 0 AND action_points + $4 >= 0",
        character.0,
        change.loyalty,
        change.loyalty_monthly,
        change.action_points,
    )
    .execute(&mut *tx)
    .await?;
    one_row(&done, POINTS_REFUSED)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn december(day: i8) -> PointPeriod {
        PointPeriod::new(date(2026, 12, day), date(2026, 12, 1), date(2027, 1, 1)).unwrap()
    }

    #[test]
    fn a_day_outside_its_period_is_no_period() {
        let (starts, ends) = (date(2026, 12, 1), date(2027, 1, 1));
        assert!(PointPeriod::new(date(2026, 11, 30), starts, ends).is_none());
        assert!(PointPeriod::new(starts, starts, ends).is_some());
        assert!(PointPeriod::new(ends, starts, ends).is_none());
    }

    #[test]
    fn two_deltas_become_one_and_last_months_action_points_do_not_count() {
        let older = PointDelta {
            battle_points: 50,
            battle_points_monthly: 20,
            action_points: 8,
            period: december(30),
            brings_month: false,
        };
        let newer = PointDelta {
            battle_points: -30,
            action_points: 4,
            ..PointDelta::none(december(31))
        };
        let both = PointDelta {
            battle_points: 20,
            battle_points_monthly: 20,
            action_points: 12,
            period: december(31),
            brings_month: false,
        };
        assert_eq!(older.then(newer), both);
        let (starts, ends) = (date(2027, 1, 1), date(2027, 2, 1));
        let january = PointPeriod::new(starts, starts, ends).unwrap();
        let next_month = older.then(PointDelta {
            period: january,
            ..newer
        });
        assert_eq!(
            (next_month.battle_points, next_month.action_points),
            (20, 4)
        );
        assert!(!both.is_empty() && PointDelta::none(january).is_empty());
        let began = PointDelta {
            brings_month: true,
            ..PointDelta::none(january)
        };
        assert!(!began.is_empty() && began.then(PointDelta::none(january)).brings_month);
    }

    #[test]
    fn action_points_follow_the_day_they_were_earned_on() {
        let delta = PointDelta {
            action_points: 8,
            ..PointDelta::none(december(10))
        };
        // The same month adds; an older day never moves the stored day back.
        assert_eq!(
            delta.action_points_after(100, Some(date(2026, 12, 3))),
            (108, date(2026, 12, 10))
        );
        assert_eq!(
            delta.action_points_after(100, Some(date(2026, 12, 20))),
            (108, date(2026, 12, 20))
        );
        // Last month's points are gone.
        assert_eq!(
            delta.action_points_after(100, Some(date(2026, 11, 30))),
            (8, date(2026, 12, 10))
        );
        // A late save of December does not reach January's points.
        assert_eq!(
            delta.action_points_after(5, Some(date(2027, 1, 1))),
            (5, date(2027, 1, 1))
        );
        // A character without a day keeps what it has.
        assert_eq!(
            delta.action_points_after(100, None),
            (108, date(2026, 12, 10))
        );
        // A loss stops at 0.
        let loss = PointDelta {
            action_points: -8,
            ..delta
        };
        assert_eq!(loss.action_points_after(5, None).0, 0);
    }
}
