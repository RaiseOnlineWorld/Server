//! A GM's orders on the premiums of a character (plan Phase 4 Task 14, [`crate::premium`]): give one,
//! give the three of a "Complete" premium, switch to one, take one away. The admin API builds them
//! (`POST /cmd/premium_give`, `premium_complete`, `premium_switch`, `premium_remove`); the
//! character's instance carries them out in its apply phase. The client's own GM call
//! `Server_ReloadPremiumFromDB` is served by the instance (Phase 4 Task 34).

use ro_content::{PremiumKind, PremiumTable};
use ro_protocol::enums::ESwitchPremiumResultCode as Code;

use super::{GmError, GmRefusal};
use crate::premium::{COMPLETE, PremiumEntry, Premiums, usable};

/// Seconds in an hour.
const SECONDS_PER_HOUR: i64 = 3600;

/// What a GM does with the premiums of a character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PremiumOrder {
    /// `hours` more of the premium `kind` ([`Premiums::give`]).
    Give {
        /// The kind (`content.premium_type`).
        kind: PremiumKind,
        /// How much longer it lasts.
        hours: u32,
    },
    /// `hours` more of each premium of a "Complete" ([`COMPLETE`]).
    GiveComplete {
        /// How much longer each lasts.
        hours: u32,
    },
    /// The premium `kind` becomes the active one.
    Switch {
        /// The kind.
        kind: PremiumKind,
    },
    /// The premium `kind` is taken away.
    Remove {
        /// The kind.
        kind: PremiumKind,
    },
}

impl PremiumOrder {
    /// The order's name, for the logs.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Give { .. } => "premium_give",
            Self::GiveComplete { .. } => "premium_complete",
            Self::Switch { .. } => "premium_switch",
            Self::Remove { .. } => "premium_remove",
        }
    }

    /// The bounds both carriers share: a duration of at least one hour. Whether the kind exists is
    /// the instance's content.
    ///
    /// # Errors
    /// [`GmError::OutOfRange`].
    pub const fn check(self) -> Result<(), GmError> {
        match self {
            Self::Give { hours: 0, .. } | Self::GiveComplete { hours: 0 } => {
                Err(GmError::OutOfRange("hours"))
            }
            _ => Ok(()),
        }
    }

    /// Carries the order out on `premiums` at `now_s` (Unix seconds). After a refusal `premiums` may
    /// be changed in part: the caller works on a copy.
    ///
    /// # Errors
    /// [`GmRefusal`].
    pub(crate) fn carry_out(
        self,
        premiums: &mut Premiums,
        now_s: i64,
        table: &PremiumTable,
    ) -> Result<(), GmRefusal> {
        let mut give = |kind: PremiumKind, hours: u32| {
            premiums
                .give(
                    kind,
                    i64::from(hours).saturating_mul(SECONDS_PER_HOUR),
                    now_s,
                    table,
                )
                .map_err(GmRefusal::PremiumNotGiven)
        };
        match self {
            Self::Give { kind, hours } => give(kind, hours),
            Self::GiveComplete { hours } => {
                COMPLETE.into_iter().try_for_each(|kind| give(kind, hours))
            }
            Self::Switch { kind } => {
                let held = |e: &&PremiumEntry| e.kind == kind;
                let entry = premiums
                    .entries()
                    .iter()
                    .filter(held)
                    .find(|e| premiums.works_here(e))
                    .or_else(|| premiums.entries().iter().find(held))
                    .copied()
                    .ok_or(Code::InvalidPremiumType)?;
                usable(premiums, entry, now_s)?;
                if premiums.active() == Some(entry) {
                    return Err(Code::AlreadySameSelected.into());
                }
                premiums.activate(entry);
                Ok(())
            }
            Self::Remove { kind } => {
                if premiums.remove(kind, now_s) {
                    Ok(())
                } else {
                    Err(GmRefusal::NoSuchPremium(kind.0))
                }
            }
        }
    }
}
