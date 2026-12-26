//! Alliances (Phase 6 Task 13): two clans of one nation, one ally each (PN 12.0.0). Both leaders agree; one
//! of them ends it, and then both clans wait 7 days (PN 12.0.1).
//!
//! The clan that asks leads the alliance. The question lives in memory, for the leader who was asked, for
//! [`super::ClanRules::invite_lifetime`]. What a client sends back with its answer is only where to look: the
//! ranks and both clans are judged again when it answers, and the database does it once more.
//!
//! While a castle war runs no alliance is formed, accepted or ended (Phase 6 T13, carried as B-2 to Phase 7 Task
//! 23a; the director says when, [`super::ClanCommand::CastleWar`]).

use std::sync::Arc;

use jiff::{SignedDuration, Timestamp};
use ro_db::clan::{ClanChange, ClanState};
use ro_util::{CharacterId, ClanId};

use super::rights::ClanRight;
use super::{ClanKey, ClanNote, Clans, Judged, alone, commit};
use crate::social::SocialRefusal;
use crate::social::actor::Step;

/// How long both clans wait after an alliance (PN 12.0.1).
const WAIT: SignedDuration = SignedDuration::from_hours(7 * 24);

/// An open question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllyRequest {
    /// The clan that asks, and would lead.
    pub parent: ClanId,
    /// The clan that is asked.
    pub child: ClanId,
    /// The leader who asks.
    pub by: CharacterId,
    /// The leader who is asked.
    pub to: CharacterId,
    pub(super) until: Timestamp,
}

impl<R> Clans<R> {
    /// The ally of `state`.
    pub(super) fn ally(&self, state: &ClanState) -> Option<&Arc<ClanState>> {
        match state.clan.alliance_parent {
            Some(parent) => self.clans.get(&parent),
            None => self
                .clans
                .values()
                .find(|other| other.clan.alliance_parent == Some(state.clan.id)),
        }
    }

    /// No alliance changes while a castle war runs.
    fn no_war(&self) -> Result<(), SocialRefusal> {
        if self.castle_war {
            Err(SocialRefusal::CastleWarRuns)
        } else {
            Ok(())
        }
    }

    /// Whether `state` may become an ally now.
    fn is_free(&self, state: &ClanState, at: Timestamp) -> Result<(), SocialRefusal> {
        if self.ally(state).is_some() {
            return Err(SocialRefusal::HasAlly);
        }
        let waits = state
            .clan
            .alliance_left_at
            .is_some_and(|left| left.checked_add(WAIT).is_ok_and(|free| free > at));
        if waits {
            Err(SocialRefusal::AllyWaits)
        } else {
            Ok(())
        }
    }

    /// The clans a request about an alliance touches.
    pub(super) fn ally_keys(
        &self,
        by: CharacterId,
        other: ClanId,
    ) -> Result<Vec<ClanKey>, SocialRefusal> {
        let own = self.own(by)?.clan.id;
        let mut keys = vec![ClanKey::Clan(own)];
        if other != own {
            keys.push(ClanKey::Clan(other));
        }
        Ok(keys)
    }

    /// The clan of the player `to`; asking somebody without one makes no sense.
    pub(super) fn clan_asked(&self, to: CharacterId) -> Result<ClanId, SocialRefusal> {
        let clan = self.clan_of.get(&to).copied();
        clan.ok_or(SocialRefusal::NotALeader)
    }

    pub(super) fn ask_ally(
        &self,
        by: CharacterId,
        to: CharacterId,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let own = self.with_right(by, ClanRight::Alliance)?;
        self.no_war()?;
        let other = self.own(to).map_err(|_| SocialRefusal::NotALeader)?;
        if other.clan.id == own.clan.id {
            return Err(SocialRefusal::Invalid);
        }
        if other.clan.leader != to {
            return Err(SocialRefusal::NotALeader);
        }
        if other.clan.nation != own.clan.nation {
            return Err(SocialRefusal::OtherNation);
        }
        self.is_free(own, at)?;
        self.is_free(other, at)?;
        let (parent, child) = (own.clan.id, other.clan.id);
        let open = self.ally_requests.get(&(child, parent));
        if open.is_some_and(|request| request.until > at) {
            return Err(SocialRefusal::AskedAlready);
        }
        let request = AllyRequest {
            parent,
            child,
            by,
            to,
            until: at
                .checked_add(self.rules.invite_lifetime)
                .map_err(|_| SocialRefusal::Invalid)?,
        };
        Ok(Step::Remember {
            note: ClanNote::AllyAsked { request, at },
        })
    }

    pub(super) fn answer_ally(
        &self,
        by: CharacterId,
        parent: ClanId,
        accept: bool,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let own = self.with_right(by, ClanRight::Alliance)?;
        let child = own.clan.id;
        let request = self
            .ally_requests
            .get(&(child, parent))
            .filter(|request| request.to == by && request.until > at)
            .ok_or(SocialRefusal::NoRequest)?;
        if !accept {
            return Ok(Step::Remember {
                note: ClanNote::AllyDenied { parent, child },
            });
        }
        self.no_war()?;
        let lead = self.clans.get(&parent).ok_or(SocialRefusal::NoSuchClan)?;
        // Who asked still speaks for its clan.
        if lead.clan.leader != request.by {
            return Err(SocialRefusal::NoRequest);
        }
        self.is_free(own, at)?;
        self.is_free(lead, at)?;
        let change = ClanChange::FormAlliance {
            parent,
            child,
            left_before: at.checked_sub(WAIT).map_err(|_| SocialRefusal::Invalid)?,
        };
        Ok(commit(change.clone(), ClanNote::Change { change, at }))
    }

    /// Ends the alliance of the own clan; `with`: the clan the leader means, when it names one.
    pub(super) fn end_ally(
        &self,
        by: CharacterId,
        with: Option<ClanId>,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let own = self.with_right(by, ClanRight::Alliance)?;
        self.no_war()?;
        let ally = self.ally(own).ok_or(SocialRefusal::NoAlly)?;
        let (own, other) = (own.clan.id, ally.clan.id);
        if with.is_some_and(|with| with != other) {
            return Err(SocialRefusal::NoAlly);
        }
        let (parent, child) = if ally.clan.alliance_parent == Some(own) {
            (own, other)
        } else {
            (other, own)
        };
        Ok(alone(ClanChange::EndAlliance { parent, child }, at))
    }

    /// Memory after an alliance began (`ended` is `None`) or ended; everybody of both clans.
    pub(super) fn follow_ally(
        &mut self,
        parent: ClanId,
        child: ClanId,
        ended: Option<Timestamp>,
    ) -> Option<Vec<CharacterId>> {
        self.state(child)?.clan.alliance_parent = ended.is_none().then_some(parent);
        self.ally_requests
            .retain(|(c, p), _| ![*c, *p].iter().any(|id| *id == parent || *id == child));
        let mut changed = Vec::new();
        for id in [parent, child] {
            let state = self.state(id)?;
            if ended.is_some() {
                state.clan.alliance_left_at = ended;
            }
            changed.extend(state.members.iter().map(|member| member.character));
        }
        Some(changed)
    }
}
