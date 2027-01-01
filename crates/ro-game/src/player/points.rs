//! The battle points and action points of a player between two writes (Phase 6 Tasks 12 and 18).
//!
//! **Everything is a difference.** The fields [`Player::loyalty`], [`Player::loyalty_monthly`] and
//! [`Player::action_points`] hold what the player has now. This ledger holds what of the battle points the
//! database has, or will have once the jobs in the character's queue ran: what lies between is the unsaved
//! difference. Of the action points it holds the difference itself, as their month can end. A save takes
//! it ([`Player::take_points`]) and adds it to the stored value, as it takes the uses kept in memory ([`crate::item::consumed`]). So a donation, a refund and a save never overwrite
//! each other, in whatever order they reach the database.
//!
//! | Who changes the points | Memory | The difference |
//! |---|---|---|
//! | a kill, or whatever else happens in the world | [`Player::change_loyalty`], [`Player::earn_action_points`] | grows by it |
//! | the action points of a month end with it | [`Player::enter_point_month`] | what was earned in it is dropped; the next write ends the stored ones too |
//! | another transaction that wrote them already: a purchase, a refund, what a quest owed | [`Player::credit_battle_points`] | stays |
//! | a price: a donation | [`Player::hold_points`]: gone at once, so nothing can spend or lose them twice | the payment writes it before the price |
//! | the price was refused | [`Player::settle_points`]: they come back | comes back too |
//! | nobody knows whether the price was paid | nothing: the player is disconnected (K145) | is not written again: at most the points since the last write are lost, never doubled |
//!
//! An item transaction that changes action points (the web shop, an awakening, a waiting reward) changes the
//! stored value. Whatever is not written yet goes before it as a save ([`Player::owes_action_points`]).
//!
//! **A price of an item transaction** (the anvil's paid chance, a wheel; P9-481, [`ro_db::PricePoints`]): its
//! battle points are held like a donation's. Its experience is not: every save writes the experience as a
//! number, so memory keeps it until the commit ([`Player::hold_experience`]), the saves leave level and
//! experience out meanwhile and after an unknown outcome ([`Player::writes_level_and_experience`], plan Phase 7
//! rule 4), and the commit takes it from memory too.

use jiff::civil::Date;
use jiff::{Timestamp, ToSpan};
use ro_db::{PointChange, PointDelta, PointPeriod, PricePoints};
use ro_protocol::enums::EExpChangeProcessTye;

use ro_content::{CountKey, MechanicSettings};

use super::Player;
use crate::game_day::{DAILY_RESET_MINUTE_UTC, game_day};
use crate::item::{Settled, TxnId};
use crate::server_zone::ServerZone;

/// Seconds of a day.
const DAY_S: i64 = 86_400;
/// The first day of a month of points until a setting says otherwise (PN 11.0.3).
const FIRST_DAY: i8 = 1;

/// When a game day and a month of points begin (P9-442): the game day is [`crate::game_day`]'s, its date the
/// one it starts on in the server's zone ([`ServerZone`]), and the month starts on the setting
/// `SeasonResetDayOfMonth`. The moment, the daily reset of that day (22:00 Turkish time), is U13
/// (`docs/phase-3/guessed-values.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointCalendar {
    /// The minute of the UTC day a game day starts at ([`DAILY_RESET_MINUTE_UTC`], K219 (5)).
    pub reset_minute_utc: u16,
    /// The server's zone: a game day has the local date it starts on.
    pub zone: ServerZone,
    /// The day of the month a month of points starts on, 1 to 28 (`SeasonResetDayOfMonth`).
    pub reset_day_of_month: i8,
}

impl Default for PointCalendar {
    fn default() -> Self {
        Self {
            reset_minute_utc: DAILY_RESET_MINUTE_UTC,
            zone: ServerZone::default(),
            reset_day_of_month: FIRST_DAY,
        }
    }
}

impl PointCalendar {
    /// The calendar of the settings `mechanics` in the server's zone `zone`.
    pub fn from_mechanics(mechanics: &MechanicSettings, zone: ServerZone) -> Self {
        let day = mechanics.count(CountKey::SeasonResetDayOfMonth);
        Self {
            zone,
            reset_day_of_month: i8::try_from(day).unwrap_or(FIRST_DAY),
            ..Self::default()
        }
    }

    /// The month of points at `at`. A game day has the date it starts on in the server's zone. `None` for a
    /// moment no calendar holds.
    pub fn period(self, at: Timestamp) -> Option<PointPeriod> {
        let starts_at = game_day(at, self.reset_minute_utc).starts_at(self.reset_minute_utc);
        let started = self.zone.wire_s(starts_at.as_second());
        let day = Date::constant(1970, 1, 1)
            .checked_add(started.div_euclid(DAY_S).days())
            .ok()?;
        let of_month = |date: Date| Date::new(date.year(), date.month(), self.reset_day_of_month);
        let this = of_month(day).ok()?;
        let starts = if this <= day {
            this
        } else {
            this.checked_sub(1.month()).ok()?
        };
        PointPeriod::new(day, starts, starts.checked_add(1.month()).ok()?)
    }
}

/// What a price of points pays for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceKind {
    /// A gift to the clan (Phase 6 Task 12).
    ClanGift,
    /// The price of an item transaction (P9-481).
    Item,
}

/// A price on its way to the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Held {
    txn: TxnId,
    price: PointChange,
    carried: PointDelta,
    kind: PriceKind,
}

/// Experience an item transaction takes, on its way to the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HeldExperience {
    txn: TxnId,
    amount: i64,
    reason: EExpChangeProcessTye,
}

/// What the database holds of a player's battle points (module documentation).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PointLedger {
    battle_points: i64,
    battle_points_monthly: i64,
    /// Action points earned in `month` and not written yet.
    action_points: i32,
    /// The month the action points in memory belong to; `None` before the player entered the world.
    month: Option<PointPeriod>,
    /// The stored action points are of an earlier month, or of none.
    is_month_unsaved: bool,
    held: Vec<Held>,
    /// Experience prices waiting for their commit (P9-481).
    experience_held: Vec<HeldExperience>,
    /// The outcome of an experience price was unknown: no save of this stay writes level and experience.
    is_experience_in_doubt: bool,
}

impl PointLedger {
    /// The ledger of a character loaded with these stored values.
    pub(super) fn stored(battle_points: i64, battle_points_monthly: i64) -> Self {
        Self {
            battle_points,
            battle_points_monthly,
            ..Self::default()
        }
    }

    /// A stay detached from the stored character begins ([`Player::detach`]): its battle points count from these
    /// values on and its action points from 0, whatever memory held unsaved before (nothing of that is written by a
    /// detached stay).
    pub(super) fn begin_stay(&mut self, battle_points: i64, battle_points_monthly: i64) {
        self.battle_points = battle_points;
        self.battle_points_monthly = battle_points_monthly;
        self.action_points = 0;
    }

    fn raise(&mut self, battle_points: i64, battle_points_monthly: i64) {
        self.battle_points = self.battle_points.saturating_add(battle_points);
        self.battle_points_monthly = self
            .battle_points_monthly
            .saturating_add(battle_points_monthly);
    }

    fn lower(&mut self, battle_points: i64, battle_points_monthly: i64) {
        self.battle_points = self.battle_points.saturating_sub(battle_points);
        self.battle_points_monthly = self
            .battle_points_monthly
            .saturating_sub(battle_points_monthly);
    }
}

impl Player {
    /// The battle points and the monthly ones earned or lost since the last write.
    pub fn unsaved_points(&self) -> (i64, i64) {
        (
            self.loyalty.saturating_sub(self.points.battle_points),
            self.loyalty_monthly
                .saturating_sub(self.points.battle_points_monthly),
        )
    }

    /// The player is in the month `period` now, and its action points of an earlier one end when `has_ended`;
    /// `has_ended`.
    fn end_point_month(&mut self, period: PointPeriod, has_ended: bool) -> bool {
        if has_ended {
            self.action_points = 0;
            self.points.action_points = 0;
            self.points.is_month_unsaved = true;
        }
        self.points.month = Some(period);
        has_ended
    }

    /// The player entered the world in the month `period`; its stored action points belong to
    /// `stored_day`. Without a day they are of this month, which the next write says.
    pub(crate) fn load_point_month(&mut self, period: PointPeriod, stored_day: Option<Date>) {
        self.points.is_month_unsaved = stored_day.is_none() && self.action_points != 0;
        self.end_point_month(period, stored_day.is_some_and(|day| day < period.starts));
    }

    /// The month is `period` now: action points of an earlier one end. Whether they did.
    pub(crate) fn enter_point_month(&mut self, period: PointPeriod) -> bool {
        let ended = self
            .points
            .month
            .is_some_and(|month| month.starts < period.starts);
        // A clock that steps back brings no month back.
        let is_older = self
            .points
            .month
            .is_some_and(|month| month.starts > period.starts);
        !is_older && self.end_point_month(period, ended)
    }

    /// Action points from the world (apply phase).
    pub fn earn_action_points(&mut self, points: i32) {
        self.action_points = self.action_points.saturating_add(points);
        self.points.action_points = self.points.action_points.saturating_add(points);
    }

    /// Whether the stored action points are not what the player has, apart from payments under way.
    pub(crate) fn owes_action_points(&self) -> bool {
        self.points.action_points != 0 || self.points.is_month_unsaved
    }

    /// Takes the unsaved difference for a job that writes it.
    pub(crate) fn take_points(&mut self, period: PointPeriod) -> PointDelta {
        let (battle_points, battle_points_monthly) = self.unsaved_points();
        self.points.raise(battle_points, battle_points_monthly);
        PointDelta {
            battle_points,
            battle_points_monthly,
            action_points: std::mem::take(&mut self.points.action_points),
            // Their own month, also when the clock is a moment ahead of the pass that ends it.
            period: self.points.month.unwrap_or(period),
            brings_month: std::mem::take(&mut self.points.is_month_unsaved),
            season: self.loyalty_period.map(|season| season.0),
        }
    }

    /// The job that took `delta` was never queued.
    pub(crate) fn give_points_back(&mut self, delta: &PointDelta) {
        // The points of a season that ended meanwhile are gone.
        let monthly = if self.is_season_of(delta) {
            delta.battle_points_monthly
        } else {
            0
        };
        self.points.lower(delta.battle_points, monthly);
        if self.is_point_month(&delta.period) {
            self.points.action_points = self
                .points
                .action_points
                .saturating_add(delta.action_points);
        }
        self.points.is_month_unsaved |= delta.brings_month;
    }

    /// Whether the monthly battle points of `delta` belong to the season the player is in.
    fn is_season_of(&self, delta: &PointDelta) -> bool {
        delta.season.is_none() || delta.season == self.loyalty_period.map(|season| season.0)
    }

    /// The database holds no battle point of the month any more: its season ended.
    pub(super) fn month_is_written_off(&mut self) {
        self.points.battle_points_monthly = 0;
    }

    /// Whether the action points in memory are of the month `period`.
    fn is_point_month(&self, period: &PointPeriod) -> bool {
        self.points
            .month
            .is_none_or(|month| month.starts == period.starts)
    }

    /// Battle points another transaction wrote, or a quest's row still pays (`ro_db::QuestSave::owed`):
    /// memory follows, and no save writes them.
    pub(crate) fn credit_battle_points(&mut self, battle_points: i64, battle_points_monthly: i64) {
        self.loyalty = self.loyalty.saturating_add(battle_points);
        self.loyalty_monthly = self.loyalty_monthly.saturating_add(battle_points_monthly);
        self.points.raise(battle_points, battle_points_monthly);
    }

    /// Whether the player has what `price` takes (each value 0 or below). The Rise Cash is the account's:
    /// only the database knows it.
    pub fn covers_points(&self, price: &PointChange) -> bool {
        let covers = |held: i64, paid: i64| paid <= 0 && held.checked_add(paid) >= Some(0);
        covers(self.loyalty, price.loyalty)
            && covers(self.loyalty_monthly, price.loyalty_monthly)
            && covers(
                i64::from(self.action_points),
                i64::from(price.action_points),
            )
    }

    /// Takes `price`, which the player has ([`Self::covers_points`]), for the payment `txn`; the unsaved
    /// difference that goes to the database before it.
    pub(crate) fn hold_points(
        &mut self,
        txn: TxnId,
        price: PointChange,
        period: PointPeriod,
        kind: PriceKind,
    ) -> PointDelta {
        let carried = self.take_points(period);
        self.pay_points(price);
        self.points.held.push(Held {
            txn,
            price,
            carried,
            kind,
        });
        carried
    }

    /// The payment `txn` ended; its price and what it paid for, `None` when it had none.
    pub(crate) fn settle_points(
        &mut self,
        txn: TxnId,
        settled: Settled,
    ) -> Option<(PointChange, PriceKind)> {
        let index = self.points.held.iter().position(|held| held.txn == txn)?;
        let Held {
            price,
            carried,
            kind,
            ..
        } = self.points.held.remove(index);
        if settled == Settled::NotWritten {
            // A month that ended meanwhile took the action points with it.
            let action_points = if self.is_point_month(&carried.period) {
                price.action_points.saturating_neg()
            } else {
                0
            };
            let loyalty_monthly = if self.is_season_of(&carried) {
                price.loyalty_monthly.saturating_neg()
            } else {
                0
            };
            self.pay_points(PointChange {
                loyalty: price.loyalty.saturating_neg(),
                loyalty_monthly,
                action_points,
                cash: 0,
            });
            self.give_points_back(&carried);
        }
        Some((price, kind))
    }

    /// Whether the player has what the price of an item transaction takes (P9-481): the battle points, and the
    /// experience within its level while no other experience price waits and none was in doubt.
    pub fn covers_price(&self, price: &PricePoints) -> bool {
        let battle_points = price.battle_points >= 0 && self.loyalty >= price.battle_points;
        let experience = match price.experience {
            0 => true,
            amount => amount > 0 && self.writes_level_and_experience() && self.exp.0 >= amount,
        };
        battle_points && experience
    }

    /// The item transaction `txn` takes `amount` of experience (above 0): memory keeps it until the commit.
    pub(crate) fn hold_experience(
        &mut self,
        txn: TxnId,
        amount: i64,
        reason: EExpChangeProcessTye,
    ) {
        if amount > 0 {
            self.points.experience_held.push(HeldExperience {
                txn,
                amount,
                reason,
            });
        }
    }

    /// The item transaction `txn` ended: the experience it took, with its reason, when it committed. After an
    /// unknown outcome no save of this stay writes level and experience any more.
    pub(crate) fn settle_experience(
        &mut self,
        txn: TxnId,
        settled: Settled,
    ) -> Option<(i64, EExpChangeProcessTye)> {
        let held = &mut self.points.experience_held;
        let index = held.iter().position(|held| held.txn == txn)?;
        let HeldExperience { amount, reason, .. } = held.remove(index);
        match settled {
            Settled::Committed => Some((amount, reason)),
            Settled::NotWritten => None,
            Settled::Unknown => {
                self.points.is_experience_in_doubt = true;
                None
            }
        }
    }

    /// Whether a save writes level and experience (plan Phase 7 rule 4, P9-481): not while an experience price
    /// waits for its commit, nor after the outcome of one was unknown.
    pub fn writes_level_and_experience(&self) -> bool {
        self.points.experience_held.is_empty() && !self.points.is_experience_in_doubt
    }

    /// Memory and what the database will hold change together.
    fn pay_points(&mut self, change: PointChange) {
        self.credit_battle_points(change.loyalty, change.loyalty_monthly);
        self.action_points = self.action_points.saturating_add(change.action_points);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn period(at: &str) -> PointPeriod {
        PointCalendar::default()
            .period(at.parse().unwrap())
            .unwrap()
    }

    /// 22:00 in Turkey is 19:00 UTC: the game day that starts then has the date of that evening.
    #[test]
    fn a_month_of_points_starts_in_the_evening_of_its_first_day() {
        let december = (date(2026, 12, 1), date(2027, 1, 1));
        let before = period("2026-12-01T18:59:59Z");
        assert_eq!(
            (before.day, before.starts, before.ends),
            (date(2026, 11, 30), date(2026, 11, 1), december.0)
        );
        let first = period("2026-12-01T19:00:00Z");
        assert_eq!(
            (first.day, (first.starts, first.ends)),
            (december.0, december)
        );
        let last = period("2027-01-01T18:59:59Z");
        assert_eq!(
            (last.day, (last.starts, last.ends)),
            (date(2026, 12, 31), december)
        );
    }

    #[test]
    fn a_reset_on_another_day_moves_the_month() {
        let calendar = PointCalendar {
            reset_day_of_month: 15,
            ..PointCalendar::default()
        };
        let at = "2026-12-10T12:00:00Z".parse().unwrap();
        let period = calendar.period(at).unwrap();
        assert_eq!(
            (period.day, period.starts, period.ends),
            (date(2026, 12, 9), date(2026, 11, 15), date(2026, 12, 15))
        );
        // A game day that starts after midnight in Turkey has the later date.
        let night = PointCalendar {
            reset_minute_utc: 22 * 60,
            ..PointCalendar::default()
        };
        let at = "2026-12-09T22:00:00Z".parse().unwrap();
        assert_eq!(night.period(at).unwrap().day, date(2026, 12, 10));
    }
}
