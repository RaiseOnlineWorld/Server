//! Membership (Phase 6 Task 10): founding, invitations, applications, ranks, the ends of a membership.
//!
//! **Two requests about one member at once** never pass each other: every change of a clan holds the clan,
//! and every way into a clan holds the character too ([`super::ClanKey`]), so the second one is judged on
//! what the first one left. A member that leaves before its kick runs is no member any more; an assistant
//! that was made the leader cannot be removed; a character that two clans accept joins the first.
//!
//! **An invitation** lives in memory only: it is for one player, from one leader, once, and it ends after
//! [`super::ClanRules::invite_lifetime`], with the clan, and with the rank of who gave it. What a client
//! names when it accepts is looked up here, never believed.

use jiff::Timestamp;
use ro_db::clan::{
    Balances, ClanAuthority, ClanChange, ClanMemberRow, ClanRow, ClanState, Founding, Recruitment,
    RefundRule,
};
use ro_util::{CharacterId, ClanId};

use super::name::{check_name, check_text, folded};
use super::rights::{ClanRight, may};
use super::{
    ClanAnswer, ClanDraft, ClanNote, Clans, Invitation, Judged, MemberRef, Newcomer, alone, commit,
    member_of,
};
use crate::item::{Counterpart, EconomyReason};
use crate::social::actor::Step;
use crate::social::{CharacterSide, Handing, SocialRefusal};
use ro_protocol::enums::{EGoldLossType, EItemDeleteOperationType};
use ro_protocol::facts;

impl<R> Clans<R> {
    pub(super) fn draft(
        &self,
        by: CharacterId,
        draft: ClanDraft,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        if self.clan_of.contains_key(&by) {
            return Err(SocialRefusal::HasClan);
        }
        // No level is asked of a founder (K401 (2), P9-267): the client, the official clan guide (forum
        // F 16730) and the guide copy name none.
        let rules = &self.rules;
        check_name(rules, &draft.name)?;
        check_recruitment(rules, &draft.recruitment)?;
        self.name_is_free(&draft.name, None)?;
        let side = CharacterSide::pays(
            rules.create_cost,
            EconomyReason::Gold(EGoldLossType::Clan),
            Counterpart::Clan(None),
        )
        .ok_or(SocialRefusal::Invalid)?;
        let change = ClanChange::Found(Founding {
            name: draft.name,
            leader: by,
            type_flag: rules.start_flag,
            grade: rules.start_grade,
            symbol: draft.symbol,
            recruitment: draft.recruitment,
        });
        Ok(Step::Pay {
            side,
            change: crate::social::SocialChange::Clan(change.clone()),
            note: ClanNote::Change { change, at },
        })
    }

    /// Whether no other living clan has `name`. Two at once are told apart by the database's unique name.
    fn name_is_free(&self, name: &str, but: Option<ClanId>) -> Result<(), SocialRefusal> {
        let name = folded(name);
        // A bought name that does not show yet is taken too (K392).
        let is_taken = self.clans.values().any(|state| {
            let row = &state.clan;
            Some(row.id) != but
                && (folded(&row.name) == name
                    || row
                        .pending_name
                        .as_deref()
                        .is_some_and(|p| folded(p) == name))
        });
        if is_taken {
            Err(SocialRefusal::NameTaken)
        } else {
            Ok(())
        }
    }

    /// The clan of `by`, who must have `right` there.
    pub(super) fn with_right(
        &self,
        by: CharacterId,
        right: ClanRight,
    ) -> Result<&ClanState, SocialRefusal> {
        let state = self.own(by)?;
        let rank = member_of(state, by).ok_or(SocialRefusal::NoClan)?.authority;
        if may(rank, right) {
            Ok(state)
        } else {
            Err(SocialRefusal::NotAllowed)
        }
    }

    pub(super) fn invite(
        &self,
        by: CharacterId,
        to: Newcomer,
        by_socket: bool,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Invite)?;
        if self.clan_of.contains_key(&to.character) {
            return Err(SocialRefusal::TargetHasClan);
        }
        if to.nation != state.clan.nation {
            return Err(SocialRefusal::OtherNation);
        }
        self.has_place(state)?;
        if self.invitation(to.character, by, at).is_some() {
            return Err(SocialRefusal::AskedAlready);
        }
        let until = at
            .checked_add(self.rules.invite_lifetime)
            .map_err(|_| SocialRefusal::Invalid)?;
        Ok(Step::Remember {
            note: ClanNote::Invited {
                invitation: Invitation {
                    clan: state.clan.id,
                    by,
                    to,
                    until,
                },
                by_socket,
                at,
            },
        })
    }

    /// The open invitation `by` gave `to`.
    pub(super) fn invitation(
        &self,
        to: CharacterId,
        by: CharacterId,
        at: Timestamp,
    ) -> Option<&Invitation> {
        self.invitations
            .get(&(to, by))
            .filter(|invitation| invitation.until > at)
    }

    pub(super) fn accept_invite(
        &self,
        by: CharacterId,
        from: CharacterId,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let invitation = self
            .invitation(by, from, at)
            .ok_or(SocialRefusal::NoRequest)?;
        let clan = invitation.clan;
        // It ends with the clan and with the rank of who gave it.
        let state = self
            .with_right(from, ClanRight::Invite)
            .ok()
            .filter(|state| state.clan.id == clan)
            .ok_or(SocialRefusal::NoRequest)?;
        if self.clan_of.contains_key(&by) {
            return Err(SocialRefusal::HasClan);
        }
        self.join(state, by, Some(invitation.to.clone()), Some(from), at)
    }

    pub(super) fn decline_invite(
        &self,
        by: CharacterId,
        from: CharacterId,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        self.invitation(by, from, at)
            .ok_or(SocialRefusal::NoRequest)?;
        Ok(Step::Remember {
            note: ClanNote::Declined { by, from },
        })
    }

    fn join(
        &self,
        state: &ClanState,
        who: CharacterId,
        newcomer: Option<Newcomer>,
        invited_by: Option<CharacterId>,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        self.has_place(state)?;
        let change = ClanChange::Join {
            clan: state.clan.id,
            character: who,
            member_limit: self.member_limit(state),
        };
        Ok(commit(
            change.clone(),
            ClanNote::Joined {
                clan: state.clan.id,
                who,
                newcomer,
                invited_by,
                at,
            },
        ))
    }

    fn has_place(&self, state: &ClanState) -> Result<(), SocialRefusal> {
        let members = i64::try_from(state.members.len()).unwrap_or(i64::MAX);
        if members < self.member_limit(state) {
            Ok(())
        } else {
            Err(SocialRefusal::ClanFull)
        }
    }

    /// An application, judged by the clan's join rule (RE-2.2, official guide F 16730): Request queues it for the
    /// leader, Join lets an applicant who meets the level and the battle points in at once, Decline refuses it.
    pub(super) fn apply(
        &self,
        by: CharacterId,
        clan: ClanId,
        applicant: Newcomer,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        if applicant.character != by {
            return Err(SocialRefusal::Invalid);
        }
        if self.clan_of.contains_key(&by) {
            return Err(SocialRefusal::HasClan);
        }
        let state = self.clans.get(&clan).ok_or(SocialRefusal::NoSuchClan)?;
        if applicant.nation != state.clan.nation {
            return Err(SocialRefusal::OtherNation);
        }
        let asks = &state.clan.recruitment;
        let rule = JoinRule::of(asks.application_type);
        if rule == JoinRule::Decline {
            return Err(SocialRefusal::ClanClosed);
        }
        if applicant.level < asks.minimum_level || applicant.battle_points < asks.minimum_points {
            return Err(SocialRefusal::BelowRequirements);
        }
        if state.applications.iter().any(|a| a.character == by) {
            return Err(SocialRefusal::AppliedAlready);
        }
        if rule == JoinRule::Join {
            return self.join(state, by, Some(applicant), None, at);
        }
        // K357 (7), P9-426: a full list drops its oldest application for the new one; the clan is not
        // reported full while it has places.
        let replaces = if state.applications.len() >= self.rules.application_limit {
            let oldest = state
                .applications
                .iter()
                .min_by_key(|a| (a.created_at, a.id))
                .map(|a| a.character);
            Some(oldest.ok_or(SocialRefusal::ClanFull)?)
        } else {
            None
        };
        Ok(commit(
            ClanChange::Apply {
                clan,
                character: by,
                replaces,
            },
            ClanNote::Applied {
                clan,
                applicant,
                at,
                replaces,
            },
        ))
    }

    pub(super) fn answer_application(
        &self,
        by: CharacterId,
        who: CharacterId,
        accept: bool,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Applications)?;
        if !state.applications.iter().any(|a| a.character == who) {
            return Err(SocialRefusal::NoRequest);
        }
        if !accept {
            let change = ClanChange::DropApplication {
                clan: state.clan.id,
                character: who,
            };
            return Ok(alone(change, at));
        }
        if self.clan_of.contains_key(&who) {
            return Err(SocialRefusal::TargetHasClan);
        }
        self.join(state, who, self.applicants.get(&who).cloned(), None, at)
    }

    pub(super) fn cancel_application(
        &self,
        by: CharacterId,
        clan: ClanId,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.clans.get(&clan).ok_or(SocialRefusal::NoSuchClan)?;
        if !state.applications.iter().any(|a| a.character == by) {
            return Err(SocialRefusal::NoRequest);
        }
        let change = ClanChange::DropApplication {
            clan,
            character: by,
        };
        Ok(alone(change, at))
    }

    pub(super) fn leave(&self, by: CharacterId, at: Timestamp) -> Result<Judged, SocialRefusal> {
        let clan = &self.own(by)?.clan;
        if clan.leader == by {
            return Err(SocialRefusal::LeaderStays);
        }
        Ok(alone(
            ClanChange::Leave {
                clan: clan.id,
                member: by,
            },
            at,
        ))
    }

    /// The server says that `by` left `clan` with a GM's nation change of its account, which the database wrote
    /// in the change's own transaction as a leave (K306 (4); `ro_db` identity): memory follows it, and players
    /// hear it as a leave (guessed, registered in `docs/phase-3/guessed-values.md`). Memory that does not hold
    /// `by` as a member of `clan` below its leader reads the clan again instead.
    pub(super) fn left_with_nation(&self, by: CharacterId, clan: ClanId, at: Timestamp) -> Judged {
        let member = self.clans.get(&clan).and_then(|state| member_of(state, by));
        match member {
            Some(member) if member.authority != ClanAuthority::Leader => Step::Remember {
                note: ClanNote::Change {
                    change: ClanChange::Leave { clan, member: by },
                    at,
                },
            },
            _ => Step::Reread(ClanAnswer::Done),
        }
    }

    pub(super) fn kick(
        &self,
        by: CharacterId,
        who: &MemberRef,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Kick)?;
        let member = named(state, who)?;
        if member.authority == ClanAuthority::Leader {
            return Err(SocialRefusal::LeaderStays);
        }
        // K411 (9): the clan must hold as much as the member gave; the transaction checks it again.
        if !RefundRule::covers(member.donated, state.clan.balances) {
            return Err(SocialRefusal::KickUncovered);
        }
        Ok(alone(
            ClanChange::Kick {
                clan: state.clan.id,
                member: member.character,
                refund: self.refund_rule(state.clan.id, at)?,
            },
            at,
        ))
    }

    pub(super) fn set_leader(
        &self,
        by: CharacterId,
        who: &MemberRef,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Roles)?;
        let member = named(state, who)?;
        if member.character == by {
            return Err(SocialRefusal::Invalid);
        }
        Ok(alone(
            ClanChange::Leader {
                clan: state.clan.id,
                from: by,
                to: member.character,
            },
            at,
        ))
    }

    pub(super) fn set_assistant(
        &self,
        by: CharacterId,
        who: &MemberRef,
        on: bool,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Roles)?;
        let member = named(state, who)?;
        let wanted = if on {
            ClanAuthority::Member
        } else {
            ClanAuthority::Assistant
        };
        if member.authority != wanted {
            return Err(SocialRefusal::Invalid);
        }
        let assistants = state
            .members
            .iter()
            .filter(|m| m.authority == ClanAuthority::Assistant)
            .count();
        let limit = self.rules.assistant_limit;
        if on && i64::try_from(assistants).unwrap_or(i64::MAX) >= limit {
            return Err(SocialRefusal::AssistantsFull);
        }
        Ok(alone(
            ClanChange::Assistant {
                clan: state.clan.id,
                member: member.character,
                appoint: on,
                limit,
            },
            at,
        ))
    }

    pub(super) fn notice(
        &self,
        by: CharacterId,
        notice: String,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let row = &self.with_right(by, ClanRight::Notice)?.clan;
        check_text(&self.rules, &notice)?;
        // The client has its own refusal for it (`Client_UpdateClanNoticeError` 3, matrix-86 #71).
        if row.notice == notice {
            return Err(SocialRefusal::SameNotice);
        }
        let clan = row.id;
        Ok(alone(ClanChange::Notice { clan, notice }, at))
    }

    pub(super) fn recruit(
        &self,
        by: CharacterId,
        recruitment: Recruitment,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let clan = self.with_right(by, ClanRight::Notice)?.clan.id;
        check_recruitment(&self.rules, &recruitment)?;
        Ok(alone(ClanChange::Recruit { clan, recruitment }, at))
    }

    /// Another name for the clan's Rise Cash (2,750, official forum guide, K392): it is reserved and paid at once
    /// and shows after [`super::ClanRules::rename_delay`] ([`Self::show_name`]).
    pub(super) fn rename(
        &self,
        by: CharacterId,
        to: String,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let clan = &self.with_right(by, ClanRight::Look)?.clan;
        self.check_rename(clan, &to)?;
        let price = Balances {
            cash: self.rules.rename_cash,
            ..Balances::default()
        };
        super::building::covers(clan.balances, price)?;
        let change = ClanChange::Rename {
            clan: clan.id,
            from: clan.name.clone(),
            to,
            by,
            price,
            shows_at: self.name_shows_at(at)?,
        };
        Ok(alone(change, at))
    }

    /// Whether `clan` may take `to` as its next name.
    fn check_rename(&self, clan: &ClanRow, to: &str) -> Result<(), SocialRefusal> {
        // One bought name waits at a time (guessed).
        if clan.pending_name.is_some() {
            return Err(SocialRefusal::NameWaits);
        }
        check_name(&self.rules, to)?;
        if to == clan.name {
            return Err(SocialRefusal::NameTaken);
        }
        self.name_is_free(to, Some(clan.id))
    }

    /// When a name bought at `at` shows.
    fn name_shows_at(&self, at: Timestamp) -> Result<Timestamp, SocialRefusal> {
        at.checked_add(self.rules.rename_delay)
            .map_err(|_| SocialRefusal::Invalid)
    }

    /// The clans whose bought name is due at `at`.
    pub(super) fn names_due(&self, at: Timestamp) -> Vec<ClanId> {
        let is_due = |row: &ClanRow| row.pending_name_at.is_some_and(|due| due <= at);
        self.clans
            .values()
            .filter(|state| is_due(&state.clan))
            .map(|state| state.clan.id)
            .collect()
    }

    /// The server shows the bought name of `clan`.
    pub(super) fn show_name(&self, clan: ClanId, at: Timestamp) -> Result<Judged, SocialRefusal> {
        let row = &self.clans.get(&clan).ok_or(SocialRefusal::NoSuchClan)?.clan;
        let to = row
            .pending_name
            .clone()
            .filter(|_| row.pending_name_at.is_some_and(|due| due <= at))
            .ok_or(SocialRefusal::Invalid)?;
        let change = ClanChange::ShowName {
            clan,
            from: row.name.clone(),
            to,
        };
        Ok(alone(change, at))
    }

    /// Another name, for one item of the kind that allows it: both go in one record; it shows after the delay of
    /// a bought name (guessed).
    pub(super) fn rename_with_item(
        &self,
        by: CharacterId,
        to: String,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let clan = &self.with_right(by, ClanRight::Look)?.clan;
        let item = self.rules.rename_item.ok_or(SocialRefusal::NotYet)?;
        self.check_rename(clan, &to)?;
        let change = ClanChange::Rename {
            clan: clan.id,
            from: clan.name.clone(),
            to,
            by,
            price: Balances::default(),
            shows_at: self.name_shows_at(at)?,
        };
        Ok(Step::Pay {
            side: CharacterSide {
                gold_delta: 0,
                give: Handing::UsedUp { item, count: 1 },
                receive: Vec::new(),
                reason: EconomyReason::ItemRemoval(
                    EItemDeleteOperationType::DeleteOperationItemExchange,
                ),
                counterpart: Counterpart::Clan(Some(clan.id)),
            },
            change: crate::social::SocialChange::Clan(change.clone()),
            note: ClanNote::Change { change, at },
        })
    }

    pub(super) fn disband(&self, by: CharacterId, at: Timestamp) -> Result<Judged, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Disband)?;
        let id = state.clan.id;
        let is_allied = state.clan.alliance_parent.is_some()
            || self
                .clans
                .values()
                .any(|other| other.clan.alliance_parent == Some(id));
        if is_allied {
            return Err(SocialRefusal::HasAlly);
        }
        if !state.bank.is_empty() || state.clan.balances.bank_gold != 0 {
            return Err(SocialRefusal::BankNotEmpty);
        }
        // K273 (4), U10: no gold is lost with a clan. Nobody can take it out (P6-R2): it is spent first.
        if state.clan.balances.gold != 0 {
            return Err(SocialRefusal::TreasuryNotEmpty);
        }
        Ok(alone(
            ClanChange::Disband {
                clan: id,
                leader: by,
            },
            at,
        ))
    }
}

/// The member of `state` that `who` names.
fn named<'a>(state: &'a ClanState, who: &MemberRef) -> Result<&'a ClanMemberRow, SocialRefusal> {
    let found = match who {
        MemberRef::Id(character) => member_of(state, *character),
        MemberRef::Name(name) => {
            let name = folded(name);
            state.members.iter().find(|m| folded(&m.name) == name)
        }
    };
    found.ok_or(SocialRefusal::NoMember)
}

/// A clan's join rule: the selected index of the client's combo box (RE-2.2; catalog facts
/// `socketio.clan.application_type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JoinRule {
    /// An applicant who meets the level and the battle points joins at once.
    Join,
    /// The leader or an assistant accepts or refuses each application (the window's default).
    Request,
    /// No applications.
    Decline,
}

impl JoinRule {
    /// The rule of a value the client sent; `None` for any other.
    fn named(value: i16) -> Option<Self> {
        let value = i64::from(value);
        if value == facts::SOCKETIO_CLAN_APPLICATION_TYPE_JOIN {
            Some(Self::Join)
        } else if value == facts::SOCKETIO_CLAN_APPLICATION_TYPE_REQUEST {
            Some(Self::Request)
        } else if value == facts::SOCKETIO_CLAN_APPLICATION_TYPE_DECLINE {
            Some(Self::Decline)
        } else {
            None
        }
    }

    /// The rule of a stored clan. A value no window sends (stored before the rules were known) asks the leader, as
    /// the window's default does.
    fn of(stored: i16) -> Self {
        Self::named(stored).unwrap_or(Self::Request)
    }
}

fn check_recruitment(
    rules: &super::ClanRules,
    recruitment: &Recruitment,
) -> Result<(), SocialRefusal> {
    check_text(rules, &recruitment.description)?;
    if recruitment.minimum_level < 0
        || recruitment.minimum_points < 0
        || JoinRule::named(recruitment.application_type).is_none()
    {
        return Err(SocialRefusal::Invalid);
    }
    Ok(())
}
