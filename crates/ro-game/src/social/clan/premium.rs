//! Clan Premium (Phase 6 Task 12c, K227 (2), F 31205): the leader buys it with the Rise Cash the members
//! gave. While it runs every member has its bonuses, and with a clan of grade 3 the Clan Bank opens
//! ([`super::item_bank`]). Buying again while it runs moves its end (`guessed`).
//!
//! It is bought in the clan shop (PN 17.0.0), whose list the server fills. The one free race change (PN
//! 17.0.0) waits for what it moves (`clan.md`); the animated name needs the client build of 17.0.0.

use jiff::Timestamp;
use ro_db::clan::{Balances, ClanChange, ClanState};
use ro_util::CharacterId;

use super::rights::ClanRight;
use super::{Clans, Judged, alone, building::covers};
use crate::player::stats::{ClanBonuses, RunningBonus};
use crate::social::SocialRefusal;

/// Whether the premium of `state` runs at `at`.
pub fn has_premium(state: &ClanState, at: Timestamp) -> bool {
    state.clan.premium_ends_at.is_some_and(|end| end > at)
}

impl<R> Clans<R> {
    pub(super) fn buy_premium(
        &self,
        by: CharacterId,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Shop)?;
        let price = Balances {
            cash: self.rules.premium.cash,
            ..Balances::default()
        };
        covers(state.clan.balances, price)?;
        let from = state.clan.premium_ends_at;
        let starts = from.filter(|end| *end > at).unwrap_or(at);
        let change = ClanChange::Premium {
            clan: state.clan.id,
            by,
            from,
            until: starts
                .checked_add(self.rules.premium.time)
                .map_err(|_| SocialRefusal::Invalid)?,
            price,
        };
        Ok(alone(change, at))
    }

    /// What the premium gives every member, up to its end.
    pub(super) fn premium_bonus(&self, state: &ClanState) -> Option<RunningBonus> {
        let premium = &self.rules.premium;
        Some(RunningBonus {
            ends_at: Some(state.clan.premium_ends_at?.as_second()),
            bonuses: ClanBonuses {
                experience_percent: premium.experience_percent,
                gold_percent: premium.gold_percent,
                battle_points: premium.battle_points,
                ..ClanBonuses::default()
            },
        })
    }
}
