//! The checks of a premium switch (`Server_SwitchPremiumType(PremiumIndex)`). The server's body is
//! stripped from the client (`0x1412B41B0`), so what each code of `ESwitchPremiumResultCode` stands
//! for is read from the text the client shows for it, and their order is ours: the codes' own order
//! (guessed, registered).

use std::time::{Duration, Instant};

use ro_protocol::enums::ESwitchPremiumResultCode as Code;

use super::{PremiumEntry, Premiums};

/// What a switch is checked against besides the premiums.
#[derive(Debug, Clone, Copy)]
pub struct SwitchCheck {
    /// The wall clock, Unix seconds.
    pub now_s: i64,
    /// The tick's time.
    pub now: Instant,
    /// When the account last switched in its login session.
    pub last_switch_at: Option<Instant>,
    /// How long the account waits between two switches (`PremiumSwitchCooldownMs`). The client only
    /// says "Please wait for a while and try again": the length is ours (guessed, registered). It
    /// holds across a zone and a channel change: World keeps the last switch with the login session.
    pub cooldown: Duration,
    /// The player is dead, has a stall open, gathers or waits for an exchange.
    pub busy: bool,
}

/// Whether `entry`, one of `premiums`, can be the active premium at `now_s` (Unix seconds).
///
/// # Errors
/// `InvalidServer` for a premium of another server, `PremiumHasExpired` for an ended one.
pub fn usable(premiums: &Premiums, entry: PremiumEntry, now_s: i64) -> Result<(), Code> {
    if !premiums.works_here(&entry) {
        return Err(Code::InvalidServer);
    }
    if entry.has_ended(now_s) {
        return Err(Code::PremiumHasExpired);
    }
    Ok(())
}

/// The entry the switch to position `index` of the list makes active, or the first refusal:
/// no such entry, an entry of another server, an ended one, too soon after the last switch, the
/// active one, a busy player.
///
/// # Errors
/// The `ESwitchPremiumResultCode` the client is answered with.
pub fn check(premiums: &Premiums, index: u8, check: SwitchCheck) -> Result<PremiumEntry, Code> {
    let entry = premiums
        .entries()
        .get(usize::from(index))
        .copied()
        .ok_or(Code::InvalidPremiumType)?;
    usable(premiums, entry, check.now_s)?;
    let cooling = check
        .last_switch_at
        .is_some_and(|at| check.now.saturating_duration_since(at) < check.cooldown);
    if cooling {
        return Err(Code::CooldownNotCompleted);
    }
    if premiums.active() == Some(entry) {
        return Err(Code::AlreadySameSelected);
    }
    if check.busy {
        return Err(Code::CharacterIsBusy);
    }
    Ok(entry)
}
