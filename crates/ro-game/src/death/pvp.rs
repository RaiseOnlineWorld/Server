//! The reward of a player's kill by another player (plan Phase 3 Task 26, Q1).
//!
//! **The client's gates** (`OnDeathNative_Implementation` 0x1457A2840, `formulas-progression-loot.md`
//! §2, verified): the attacker keeps the last victim's player id (`+0x1DE8`) and the count of
//! consecutive kills of that same victim (`+0x1DEC`, 1 on a new victim). When the setting
//! 0x14BEEB754 (`SameVictimKillLimit`, 50, K151) is not 0 and the count exceeds it, the attacker gets
//! the text "You didn't get any kill rewards, you just reached the limit of killing the same enemy
//! periodically." and no reward. The record that carries that text to the client is not known
//! (R-PROTO-1): the refusal is logged, nothing is sent (gap G-P3-93). The attacker's party members
//! (60 m of the victim, 100 m in a dungeon room) are Phase 6; the four kill counters the body raises
//! have no reflected name and are not built.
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
