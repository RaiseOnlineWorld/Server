//! The reward of a player's kill by another player (plan Phase 3 Task 26, Q1).
//!
//! **The client's gates** (`OnDeathNative_Implementation` 0x1457A2840, `formulas-progression-loot.md`
//! §2, verified): the attacker keeps the last victim's player id (`+0x1DE8`) and the count of
//! consecutive kills of that same victim (`+0x1DEC`, 1 on a new victim). When the setting
//! 0x14BEEB754 (`SameVictimKillLimit`, 50, K151) is not 0 and the count exceeds it, the attacker gets
//! the text "You didn't get any kill rewards, you just reached the limit of killing the same enemy
//! periodically." and no reward. The record that carries that text to the client is not known
//! (R-PROTO-1): the refusal is logged, nothing is sent (gap G-P3-93). The attacker's whole party shares the
//! kill, whatever the distance ([`party_share`], WP-5.5; the user's decision K413 (6), over the 100 m of F 22130
//! and the body's 60 m of the victim). `guessed` and open to the user (review r2-decisions-3): only the living members
//! in the killer's own instance share it and count for the divisor; a member in another channel or zone, or a dead
//! one, gets nothing (`Instance::kill_sharers`, `docs/phase-11/guessed-values-forum-world.md`). The four kill
//! counters the body raises have no reflected name and are not built.
//!
//! **The reward** (the body is stripped): the zone's PvP columns of Rise's data
//! (`content.zone_definition`, verified meanings): the killer gains `loyalty_source`, the victim's
//! loyalty changes by `loyalty_target` (−50 in Dorion), both also on the monthly loyalty when
//! `is_add_loyalty_monthly`; each side is told with `SendClinetLoyaltyChange`. `guessed`: that these
//! columns are the whole reward, that a loyalty never falls below 0 (KO 2369 `SendLoyaltyChange`'s
//! clamp), that a refused reward changes neither side, and that the streak lives with the attacker's
//! entry in the instance (a zone change starts it again).

use ro_content::ZoneDefinition;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::CharacterId;

use crate::player::Player;

/// The attacker's run of consecutive kills of one victim (`+0x1DE8`, `+0x1DEC`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KillStreak {
    /// The last victim.
    pub victim: CharacterId,
    /// How many times in a row the attacker killed it (1 on a new victim).
    pub count: u32,
}

impl KillStreak {
    /// The streak after a kill of `victim`, the attacker's streak before it being `before`.
    pub fn after(before: Option<Self>, victim: CharacterId) -> Self {
        match before {
            Some(streak) if streak.victim == victim => Self {
                victim,
                count: streak.count.saturating_add(1),
            },
            _ => Self { victim, count: 1 },
        }
    }

    /// Whether the kill of this streak is rewarded under `limit` (`SameVictimKillLimit`; 0 = no
    /// limit): not when the count exceeds the limit.
    pub fn rewarded(self, limit: i64) -> bool {
        limit == 0 || i64::from(self.count) <= limit
    }
}

/// The loyalty a PvP kill moves in `zone`: what the killer gains and how the victim's changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PvpLoyalty {
    /// `loyalty_source`: added to the killer's loyalty.
    pub killer: i64,
    /// `loyalty_target`: added to the victim's loyalty (negative: a loss).
    pub victim: i64,
    /// `is_add_loyalty_monthly`: both also change the monthly loyalty.
    pub monthly: bool,
}

impl PvpLoyalty {
    /// The PvP columns of `zone`.
    pub fn of(zone: &ZoneDefinition) -> Self {
        Self {
            killer: zone.loyalty_source,
            victim: zone.loyalty_target,
            monthly: zone.is_add_loyalty_monthly,
        }
    }
}

/// The places of a full party (official: 8).
const FULL_PARTY: i64 = 8;

/// What each of the `members` that share a kill gains of `zone_points` (the zone's `loyalty_source`): three kills'
/// worth spread over a full party, plus 2 for every empty place, less 1; never below 0. The share of KO 2369's
/// `GetLoyaltyDivideSource` (HDKO `LoyaltySystem::DivideSource`): no Rise source names the formula (guessed, K40).
pub fn party_share(zone_points: i64, members: usize) -> i64 {
    if zone_points <= 0 {
        return zone_points;
    }
    let members = i64::try_from(members).unwrap_or(FULL_PARTY).min(FULL_PARTY);
    let mut share = zone_points.saturating_mul(3).saturating_sub(2) / FULL_PARTY;
    if share > 0 {
        share = share.saturating_add(FULL_PARTY.saturating_sub(members).saturating_mul(2));
    }
    share.saturating_sub(1).max(0)
}

/// `value` changed by `delta`, never below 0 (saturating; a loyalty is a non-negative `bigint`,
/// `character.md` checks).
pub fn changed(value: i64, delta: i64) -> i64 {
    value.saturating_add(delta).max(0)
}

impl Player {
    /// Changes the player's loyalty by `delta` (and the monthly loyalty when `monthly`), never
    /// below 0 (apply phase); whether anything changed.
    pub fn change_loyalty(&mut self, delta: i64, monthly: bool) -> bool {
        let before = (self.loyalty, self.loyalty_monthly);
        self.loyalty = changed(self.loyalty, delta);
        if monthly {
            self.loyalty_monthly = changed(self.loyalty_monthly, delta);
        }
        before != (self.loyalty, self.loyalty_monthly)
    }

    /// `SendClinetLoyaltyChange(NewLoyalty, NewiLoyaltyMonthly, NewClanLoyaltyAmount)`: the player's
    /// loyalty after a change, its monthly loyalty, and its clan's loyalty amount (no clan in Phase
    /// 3: 0, not sent; catalog values `guessed`).
    pub fn loyalty_change(&self) -> pawn::SendClinetLoyaltyChangeParams {
        pawn::SendClinetLoyaltyChangeParams {
            new_loyalty: Some(u64::try_from(self.loyalty).unwrap_or(0)),
            newi_loyalty_monthly: Some(i32::try_from(self.loyalty_monthly).unwrap_or(i32::MAX)),
            new_clan_loyalty_amount: Some(0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// KO's division: a kill worth 50 gives each of a full party 17 (148 / 8 - 1), of two 29, and nothing changes
    /// for a kill worth nothing or a loss.
    #[test]
    fn a_party_shares_a_kill_with_more_for_a_small_party() {
        assert_eq!(party_share(50, 8), 17);
        assert_eq!(party_share(50, 2), 29);
        assert_eq!(
            party_share(50, 20),
            17,
            "never more places than a full party"
        );
        assert_eq!(
            party_share(1, 8),
            0,
            "three points less two spread over eight: nothing"
        );
        assert_eq!(party_share(0, 3), 0);
        assert_eq!(party_share(-50, 3), -50);
        assert_eq!(party_share(i64::MAX, 2), i64::MAX / FULL_PARTY + 11);
    }
}
