//! The reset of a forgotten item protection password (K233 (3)): asked for in the web panel, open after
//! a wait of 72 hours.
//!
//! **State.** There is no column for it: the newest event of the account that starts or ends a reset
//! ([`DECIDING`]) is the state ([`SealReset::of`]). So the history the owner reads and the rule can never
//! disagree, and a restart loses nothing.
//!
//! **Against somebody who took the account over.** Such a person knows the account password and nothing
//! else of the owner's:
//! - every login of the game and of the panel tells of the reset, and one click stops it;
//! - a changed account password ends it, and none can be asked for within
//!   [`AFTER_PASSWORD_CHANGE`]: who locks the owner out by a new password waits longer, not shorter,
//!   and the owner has that time to reach a GM;
//! - the new protection password is chosen at the end and not at the request, so a request alone,
//!   finished by nobody, changes nothing; after [`OPEN_FOR`] it lapses.

use jiff::{SignedDuration, Timestamp};

use super::account_event::AccountEventKind;

/// The wait between the request and the new password: 72 hours (K233 (3)).
pub const WAIT: SignedDuration = SignedDuration::from_hours(72);
/// How long the reset stays open after the wait: seven days, guessed.
pub const OPEN_FOR: SignedDuration = SignedDuration::from_hours(7 * 24);
/// No reset is asked for this long after a change of the account password: seven days, guessed.
pub const AFTER_PASSWORD_CHANGE: SignedDuration = SignedDuration::from_hours(7 * 24);

/// The kinds of which the newest decides ([`SealReset::of`]).
pub(crate) const DECIDING: [AccountEventKind; 5] = [
    AccountEventKind::SealResetRequested,
    AccountEventKind::SealResetStopped,
    AccountEventKind::SealResetDone,
    AccountEventKind::SealPasswordChanged,
    AccountEventKind::PasswordChanged,
];

/// Where the reset of an account stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SealReset {
    /// None runs.
    None,
    /// None runs, and none can be asked for before this time: the account password was changed.
    Barred(Timestamp),
    /// Asked for; the new password can be set from this time on.
    Waits(Timestamp),
    /// The new password can be set until this time.
    Open(Timestamp),
}

impl SealReset {
    /// The state at `now` when `newest` is the newest event of [`DECIDING`]. An end outside the clock's
    /// range never comes: the reset then stays shut.
    pub fn of(newest: Option<(AccountEventKind, Timestamp)>, now: Timestamp) -> Self {
        let after =
            |at: Timestamp, wait: SignedDuration| at.checked_add(wait).unwrap_or(Timestamp::MAX);
        match newest {
            Some((AccountEventKind::SealResetRequested, at)) => {
                let opens = after(at, WAIT);
                let ends = after(opens, OPEN_FOR);
                if now < opens {
                    Self::Waits(opens)
                } else if now < ends {
                    Self::Open(ends)
                } else {
                    Self::None
                }
            }
            Some((AccountEventKind::PasswordChanged, at)) => {
                let until = after(at, AFTER_PASSWORD_CHANGE);
                if now < until {
                    Self::Barred(until)
                } else {
                    Self::None
                }
            }
            _ => Self::None,
        }
    }

    /// A reset runs: the owner is told, and can stop it.
    pub const fn is_running(self) -> bool {
        matches!(self, Self::Waits(_) | Self::Open(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3_600;

    fn at(hours: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + hours * HOUR).unwrap()
    }

    #[test]
    fn a_reset_opens_after_72_hours_and_lapses_a_week_later() {
        let asked = Some((AccountEventKind::SealResetRequested, at(0)));
        assert_eq!(SealReset::of(asked, at(0)), SealReset::Waits(at(72)));
        let last_wait = Timestamp::from_second(at(72).as_second() - 1).unwrap();
        assert_eq!(SealReset::of(asked, last_wait), SealReset::Waits(at(72)));
        assert_eq!(SealReset::of(asked, at(72)), SealReset::Open(at(240)));
        assert_eq!(SealReset::of(asked, at(239)), SealReset::Open(at(240)));
        assert_eq!(SealReset::of(asked, at(240)), SealReset::None);
        // A clock that went back does not open it.
        assert_eq!(SealReset::of(asked, at(-5)), SealReset::Waits(at(72)));
    }

    #[test]
    fn whatever_ends_a_reset_leaves_none() {
        for kind in [
            AccountEventKind::SealResetStopped,
            AccountEventKind::SealResetDone,
            AccountEventKind::SealPasswordChanged,
        ] {
            assert_eq!(SealReset::of(Some((kind, at(0))), at(100)), SealReset::None);
        }
        assert_eq!(SealReset::of(None, at(0)), SealReset::None);
    }

    /// Who takes an account over by a new password waits ten days, not three.
    #[test]
    fn a_changed_account_password_bars_a_reset_for_a_week() {
        let changed = Some((AccountEventKind::PasswordChanged, at(0)));
        assert_eq!(SealReset::of(changed, at(1)), SealReset::Barred(at(168)));
        assert_eq!(SealReset::of(changed, at(167)), SealReset::Barred(at(168)));
        assert_eq!(SealReset::of(changed, at(168)), SealReset::None);
        assert!(!SealReset::of(changed, at(1)).is_running());
    }

    #[test]
    fn an_end_beyond_the_clock_never_comes() {
        let late = Some((AccountEventKind::SealResetRequested, Timestamp::MAX));
        assert_eq!(SealReset::of(late, at(0)), SealReset::Waits(Timestamp::MAX));
    }
}
