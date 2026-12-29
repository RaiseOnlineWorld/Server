//! Clan Premium (Phase 6 Task 12c, K227 (2), F 31205): the leader buys it with the Rise Cash the members
//! gave. While it runs every member has its bonuses, and with a clan of grade 3 the Clan Bank opens
//! ([`super::item_bank`]). Buying again while it runs moves its end (`guessed`).
//!
//! It is bought in the clan shop (PN 17.0.0), whose list the server fills. The one free race change (PN
//! 17.0.0) waits for what it moves (`clan.md`); the animated name needs the client build of 17.0.0.

use jiff::Timestamp;
use ro_db::clan::{Balances, ClanChange, ClanState};
use ro_util::{CharacterId, ClanId};

use super::rights::ClanRight;
use super::{ClanAnswer, ClanNote, Clans, Judged, alone, building::covers};
use crate::player::stats::{ClanBonuses, RunningBonus};
use crate::social::SocialRefusal;
use crate::social::actor::Step;

/// Whether the premium of `state` runs at `at`.
pub fn has_premium(state: &ClanState, at: Timestamp) -> bool {
    state.clan.premium_ends_at.is_some_and(|end| end > at)
}

/// After a start of the server the first look tells only of a Clan Premium that ended this long ago at most
/// (P9-417, `guessed`): one that ended earlier was told before the stop or is old news.
pub(super) const TOLD_AFTER_A_START: jiff::SignedDuration = jiff::SignedDuration::from_hours(24);

impl<R> Clans<R> {
    /// The clans whose Clan Premium ended since the last look, to be told to their members (P9-417). Nothing
    /// is written; a premium bought again later ends anew and is told anew.
    pub(super) fn end_premiums(&self, at: Timestamp) -> Judged {
        let since = at.checked_sub(TOLD_AFTER_A_START).unwrap_or(at);
        let ended: Vec<(ClanId, Timestamp)> = self
            .clans
            .values()
            .filter_map(|state| {
                let end = state.clan.premium_ends_at.filter(|end| *end <= at)?;
                let told = self.premium_ends_told.get(&state.clan.id);
                (told != Some(&end) && end > since).then_some((state.clan.id, end))
            })
            .collect();
        if ended.is_empty() {
            Step::Answer(ClanAnswer::Done)
        } else {
            Step::Remember {
                note: ClanNote::PremiumsEnded { ended },
            }
        }
    }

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
