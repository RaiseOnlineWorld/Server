//! The whole clan moves to the other nation (K391 (2), K384 (5); the official forum guide read for K391 (3)): the
//! leader asks, the clan pays from its donated Rise Cash ([`super::ClanRules::nation_cash`], guessed) unless it uses
//! the one free change of its running Clan Premium (PN 17.0.0, observed; later changes are paid), and every
//! account of its members, offline members included, goes through the character nation change without the scroll
//! ([`crate::character_service::plan::nation_counterparts`]). Nothing changes unless all of it does.
//!
//! Judged here, in memory: the leader (the rank that may end the clan, guessed), the price, no ally (an alliance
//! holds one nation, guessed) and no castle war (guessed, as the alliances). What needs the members' characters is
//! checked by the record's transaction (`ro_db::clan` nation): nobody wears anything, no alt is in another clan
//! (both official), no accepted quest (guessed); the member accounts cannot log in for
//! [`super::ClanRules::nation_pause`] (official). The skills unlocked in the old race have to be unlocked again;
//! those unlocked earlier in the other race stay, since the unlocks are kept by skill (official forum guide).
//! The server disconnects the online members after the commit (`ro-server` clans). The members' characters that stand
//! on a map of the nation left go to Dorion, as a paid change of one account puts them there (K423 (6), K411 (12)):
//! the record carries the exit ([`nation_map_exit`]), and the instance saves an online member there as it leaves.

use jiff::Timestamp;
use ro_content::Nation;
use ro_db::clan::{Balances, ClanChange, ClanNation};
use ro_util::CharacterId;

use super::premium::has_premium;
use super::rights::ClanRight;
use super::{Clans, Judged, alone};
use crate::character_service::plan::{nation_counterparts, nation_map_exit};
use crate::gm::character::is_playable;
use crate::social::SocialRefusal;

/// The nation of the stored number `nation`, and the other playable one.
pub(crate) fn other_nation(nation: i32) -> Option<(Nation, Nation)> {
    let from = Nation::try_from(u8::try_from(nation).ok()?).ok()?;
    let to = match from {
        Nation::Karus => Nation::Elmorad,
        Nation::Elmorad => Nation::Karus,
        _ => return None,
    };
    is_playable(to).then_some((from, to))
}

impl<R> Clans<R> {
    pub(super) fn change_nation(
        &self,
        by: CharacterId,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Disband)?;
        if self.castle_war {
            return Err(SocialRefusal::CastleWarRuns);
        }
        let id = state.clan.id;
        let is_allied = state.clan.alliance_parent.is_some()
            || self
                .clans
                .values()
                .any(|other| other.clan.alliance_parent == Some(id));
        if is_allied {
            return Err(SocialRefusal::HasAlly);
        }
        // PN 17.0.0 (observed): Clan Premium gives one free change; the next ones are paid.
        let free = has_premium(state, at) && !state.clan.is_premium_nation_change_used;
        let price = if free {
            Balances::default()
        } else {
            Balances {
                cash: self.rules.nation_cash,
                ..Balances::default()
            }
        };
        super::building::covers(state.clan.balances, price)?;
        let (from, to) = other_nation(state.clan.nation).ok_or(SocialRefusal::Invalid)?;
        let (races, trees) = nation_counterparts(&self.content, from, to);
        if races.is_empty() {
            return Err(SocialRefusal::NationNoCounterpart);
        }
        let Some(exit) = nation_map_exit(&self.content, from, to) else {
            tracing::error!(
                clan_id = id.0,
                "no town point of the new nation in Dorion: the clan nation change is refused"
            );
            return Err(SocialRefusal::Invalid);
        };
        let change = ClanChange::Nation(ClanNation {
            clan: id,
            by,
            from: i32::from(u8::from(from)),
            to: i32::from(u8::from(to)),
            races,
            trees,
            price,
            free,
            logins_paused_until: at
                .checked_add(self.rules.nation_pause)
                .map_err(|_| SocialRefusal::Invalid)?,
            exit,
        });
        Ok(alone(change, at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_playable_nation_has_the_other_as_counterpart() {
        assert_eq!(other_nation(1), Some((Nation::Karus, Nation::Elmorad)));
        assert_eq!(other_nation(2), Some((Nation::Elmorad, Nation::Karus)));
        assert_eq!(other_nation(0), None, "All is no nation of a clan");
        assert_eq!(other_nation(3), None);
        assert_eq!(other_nation(-1), None);
    }
}
