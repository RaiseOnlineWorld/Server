//! The rules of a channel change (Phase 2 Task 28; K113 Q2, K121 U-8, R-06).
//!
//! **The request.** The client asks with c2s TCP 0x05/0x04 `channel_change_request`, whose
//! argument is the wire zone number of the chosen channel: channel n of zone M is M + n − 1
//! (official session 2: 7001 for Dorion channel 2). The admin route `channel` asks for the same
//! change by channel number.
//!
//! **The checks (K121 U-8).** A change is refused when:
//! - the channel is unknown (not one of the zone's open channels);
//! - it is the player's own channel;
//! - it is full;
//! - it comes within [`CHANNEL_CHANGE_COOLDOWN`] of the character's previous change.
//!
//! A combat check follows in Phase 3. The player's instance refuses an unknown or same channel at
//! once: the client's own channel list offers neither, so such a request is one Low
//! `UnexpectedMessage`. Seats and the cooldown span instances (the change itself moves the player),
//! so World checks them when it handles the transfer (the strict-channel transfer of
//! `World::issue_channel_change`: the asked channel or nothing, never fill-first), and checks all
//! four again because the list may have changed meanwhile. The cooldown counts from World's issue
//! of the previous change and is kept with the account's login session, so it holds across the
//! change's own reconnect.
//!
//! **The handoff** is the zone transfer's (Task 27): `TeleportUserSucces` (as official session 2
//! frame 5314 carried it for Dorion 1 → 2: `ZoneID` and `ZonePort` 7001, `ZoneKanalID` 1), the
//! departure with the final save on the new channel at the player's own position, and the
//! client's reconnect to the new channel's endpoint with `LoginType=2`.
//!
//! **The refusal (guessed, registered).** No refused channel change was captured (official session
//! 2 did not trigger one) and no refusal message is known. So a refused change only writes a log
//! line, and the client stays where it is.

use super::channels::{ChannelKey, ChannelNo};
use ro_util::ZoneId;
use std::time::{Duration, Instant};

/// The shortest time between two channel changes of one character (K121 U-8: the user's value).
pub const CHANNEL_CHANGE_COOLDOWN: Duration = Duration::from_secs(30);

/// Why a channel change is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ChannelChangeRefusal {
    /// The destination is not one of the zone's open channels.
    #[error("the channel is not one of the zone's open channels")]
    UnknownChannel,
    /// The destination is the player's own channel.
    #[error("the player is already on that channel")]
    SameChannel,
    /// The destination channel has no free seat.
    #[error("the channel is full")]
    Full,
    /// The character changed channel less than [`CHANNEL_CHANGE_COOLDOWN`] ago.
    #[error("the previous channel change was {elapsed_ms} ms ago")]
    Cooldown {
        /// Milliseconds since the previous change.
        elapsed_ms: u64,
    },
    /// The player took or dealt damage within `ChannelChangeCombatWindowMs` (Phase 3 Task 26, K121
    /// U-8; the instance's own check).
    #[error("the player is in combat")]
    InCombat,
    /// The player is dead (final re-review N-1; guessed, registered: a dead player is not moved,
    /// as HDKO's warps and summons never move a dead target). The instance's own check, so a GM's
    /// channel change or channel move of a dead player is answered with it at once.
    #[error("the player is dead")]
    Dead,
    /// A stun or a freeze holds the player (G-P3-23, K183; guessed, registered: no official
    /// refusal was captured). The instance's own check of the player's own change.
    #[error("the player is stunned or frozen")]
    Frozen,
}

impl ChannelChangeRefusal {
    /// The refusal's name for logs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnknownChannel => "unknown_channel",
            Self::SameChannel => "same_channel",
            Self::Full => "full",
            Self::Cooldown { .. } => "cooldown",
            Self::InCombat => "in_combat",
            Self::Dead => "dead",
            Self::Frozen => "frozen",
        }
    }
}

/// The channel of zone `zone` whose wire zone number is `wire_zone` (the inverse of
/// [`super::wire_zone_number`]); `None` when the number names no channel of the zone.
pub fn channel_of_wire_zone(zone: ZoneId, wire_zone: u32) -> Option<ChannelNo> {
    let offset = i64::from(wire_zone).checked_sub(i64::from(zone.0))?;
    ChannelNo::new(u16::try_from(offset.checked_add(1)?).ok()?)
}

/// The checks the player's instance makes: `to` must be one of the zone's `open` channels
/// (the instance's own channel counts as open before World's first list arrives) and not `own`.
///
/// # Errors
/// [`ChannelChangeRefusal::UnknownChannel`] or [`ChannelChangeRefusal::SameChannel`].
pub fn check_destination(
    open: &[ChannelNo],
    own: ChannelKey,
    to: ChannelNo,
) -> Result<ChannelKey, ChannelChangeRefusal> {
    if to == own.channel {
        return Err(ChannelChangeRefusal::SameChannel);
    }
    if !open.contains(&to) {
        return Err(ChannelChangeRefusal::UnknownChannel);
    }
    Ok(ChannelKey::new(own.zone, to))
}

/// The checks only World can make, at the transfer: a free seat in the destination and the
/// cooldown since the character's `last_change` (none yet: no cooldown).
///
/// # Errors
/// [`ChannelChangeRefusal::Full`] or [`ChannelChangeRefusal::Cooldown`].
pub fn check_seat_and_cooldown(
    seat_free: bool,
    last_change: Option<Instant>,
    now: Instant,
) -> Result<(), ChannelChangeRefusal> {
    if let Some(last) = last_change {
        let elapsed = now.saturating_duration_since(last);
        if elapsed < CHANNEL_CHANGE_COOLDOWN {
            return Err(ChannelChangeRefusal::Cooldown {
                elapsed_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
            });
        }
    }
    if !seat_free {
        return Err(ChannelChangeRefusal::Full);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::wire_zone_number;

    const DORION: ZoneId = ZoneId(7000);

    fn ch(n: u16) -> ChannelNo {
        ChannelNo::new(n).expect("a channel number")
    }

    #[test]
    fn the_wire_zone_number_names_the_channel() {
        assert_eq!(channel_of_wire_zone(DORION, 7000), Some(ch(1)));
        assert_eq!(channel_of_wire_zone(DORION, 7001), Some(ch(2)));
        // below the zone, or far beyond any channel number
        assert_eq!(channel_of_wire_zone(DORION, 6999), None);
        assert_eq!(channel_of_wire_zone(DORION, u32::MAX), None);
        // the round trip
        for n in 1..=5 {
            let wire = wire_zone_number(DORION, ch(n)).expect("fits");
            assert_eq!(
                channel_of_wire_zone(DORION, u32::try_from(wire.0).expect("positive")),
                Some(ch(n))
            );
        }
    }

    #[test]
    fn an_unknown_or_the_same_channel_is_refused() {
        let own = ChannelKey::new(DORION, ch(1));
        let open = [ch(1), ch(2)];
        assert_eq!(
            check_destination(&open, own, ch(1)),
            Err(ChannelChangeRefusal::SameChannel)
        );
        assert_eq!(
            check_destination(&open, own, ch(3)),
            Err(ChannelChangeRefusal::UnknownChannel)
        );
        // vacuum guard: an open other channel passes
        assert_eq!(
            check_destination(&open, own, ch(2)),
            Ok(ChannelKey::new(DORION, ch(2)))
        );
    }

    #[test]
    fn a_full_channel_or_a_change_within_30_s_is_refused() {
        assert_eq!(CHANNEL_CHANGE_COOLDOWN, Duration::from_secs(30));
        let t0 = Instant::now();
        assert_eq!(
            check_seat_and_cooldown(false, None, t0),
            Err(ChannelChangeRefusal::Full)
        );
        let almost = t0 + CHANNEL_CHANGE_COOLDOWN - Duration::from_millis(1);
        assert_eq!(
            check_seat_and_cooldown(true, Some(t0), almost),
            Err(ChannelChangeRefusal::Cooldown { elapsed_ms: 29_999 })
        );
        // vacuum guards: no previous change, or one 30 s ago, with a seat
        assert_eq!(check_seat_and_cooldown(true, None, t0), Ok(()));
        assert_eq!(
            check_seat_and_cooldown(true, Some(t0), t0 + CHANNEL_CHANGE_COOLDOWN),
            Ok(())
        );
        // Review M-6: both failing, the cooldown is named first.
        assert_eq!(
            check_seat_and_cooldown(false, Some(t0), almost),
            Err(ChannelChangeRefusal::Cooldown { elapsed_ms: 29_999 })
        );
    }
}
