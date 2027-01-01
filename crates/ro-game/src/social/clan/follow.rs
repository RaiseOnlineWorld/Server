//! Memory follows a committed change of a clan, and players hear of it.

use std::sync::Arc;

use jiff::Timestamp;
use ro_db::clan::{
    Balances, ClanApplicationRow, ClanAuthority, ClanChange, ClanCommitted, ClanMemberRow,
    ClanState,
};
use ro_protocol::enums::EClanBankaCloseReason as CloseReason;
use ro_protocol::enums::EPlayerStateMessageType as LineKind;
use ro_util::{CharacterId, ClanId};

use super::bank_lock::Session;
use super::{ClanEvent, ClanNews, ClanNote, Clans, NewsKind, member_of};

impl<R> Clans<R> {
    /// Does in memory what the step with `note` did; the characters whose projection changed. `None`: it is
    /// not followed here (a new clan, whose row only the database knows, a newcomer nobody described, the
    /// changes of later tasks), and the clan is read again.
    pub(super) fn follow(
        &mut self,
        note: ClanNote,
        made: ClanCommitted,
    ) -> Option<Vec<CharacterId>> {
        match note {
            ClanNote::Change { change, at } => self.follow_change(change, made, at),
            ClanNote::Joined {
                clan,
                who,
                newcomer,
                at,
                ..
            } => {
                self.forget_requests(who);
                let newcomer = newcomer?;
                let state = self.state(clan)?;
                state.members.push(ClanMemberRow {
                    character: who,
                    authority: ClanAuthority::Member,
                    joined_at: at,
                    donated: Balances::default(),
                    name: newcomer.name,
                    class: newcomer.class,
                    level: newcomer.level,
                    awake_level: newcomer.awake_level,
                    logged_out_at: None,
                });
                state.members.sort_by_key(|member| member.character);
                self.clan_of.insert(who, clan);
                self.welcome(who);
                Some(vec![who])
            }
            ClanNote::Applied {
                clan,
                applicant,
                at,
                replaces,
            } => {
                let character = applicant.character;
                self.applicants.insert(character, applicant);
                let id = made.application?;
                let applications = &mut self.state(clan)?.applications;
                // K357 (7), P9-426: the oldest went in the same commit.
                if let Some(oldest) = replaces {
                    applications.retain(|a| a.character != oldest);
                }
                applications.push(ClanApplicationRow {
                    id,
                    character,
                    created_at: at,
                });
                if replaces.is_some() {
                    self.forget_strangers();
                }
                Some(Vec::new())
            }
            ClanNote::Banked { clan, item } => {
                let bank = &mut self.state(clan)?.bank;
                // It joined a stack, or it is new there.
                bank.retain(|held| held.serial != item.serial);
                bank.push(*item);
                bank.sort_by_key(|held| held.slot_number);
                Some(Vec::new())
            }
            ClanNote::BankOpened {
                clan,
                holder,
                until,
                had_premium,
                ..
            } => {
                let session = Session {
                    holder,
                    until,
                    had_premium,
                };
                self.bank_lock.open(clan, session);
                Some(Vec::new())
            }
            ClanNote::BankClosed { holder } => {
                self.bank_lock.release(holder);
                Some(Vec::new())
            }
            ClanNote::PremiumsEnded { ended } => {
                self.premium_ends_told.extend(ended);
                Some(Vec::new())
            }
            ClanNote::BankEnded { ended } => {
                for (to, _) in ended {
                    self.bank_lock.release(to);
                    let kind = NewsKind::BankClosed;
                    let _ = self.news.send(ClanNews { to, kind });
                }
                Some(Vec::new())
            }
            ClanNote::AllyAsked { request, at } => {
                self.ally_requests.retain(|_, open| open.until > at);
                let key = (request.child, request.parent);
                self.ally_requests.insert(key, request);
                Some(Vec::new())
            }
            ClanNote::AllyDenied { parent, child } => {
                self.ally_requests.remove(&(child, parent));
                Some(Vec::new())
            }
            ClanNote::Invited { invitation, at, .. } => {
                self.invitations.retain(|_, open| open.until > at);
                self.invitations
                    .insert((invitation.to.character, invitation.by), invitation);
                Some(Vec::new())
            }
            ClanNote::Seen {
                who,
                class,
                level,
                awake_level,
            } => {
                self.playing.insert(who);
                if let Some(row) = self.row_of(who) {
                    row.class = class;
                    row.level = level;
                    row.awake_level = awake_level;
                }
                Some(Vec::new())
            }
            ClanNote::Gone { who, at } => {
                self.playing.remove(&who);
                self.bank_lock.release(who);
                if let Some(row) = self.row_of(who) {
                    row.logged_out_at = Some(at);
                }
                Some(Vec::new())
            }
            ClanNote::Declined { by, from } => {
                self.invitations.remove(&(by, from));
                Some(Vec::new())
            }
            ClanNote::CastleWar { running } => {
                self.castle_war = running;
                Some(Vec::new())
            }
        }
    }

    fn follow_change(
        &mut self,
        change: ClanChange,
        made: ClanCommitted,
        at: Timestamp,
    ) -> Option<Vec<CharacterId>> {
        match change {
            ClanChange::Donate {
                clan,
                member,
                currency,
                amount,
                ..
            } => {
                let state = self.state(clan)?;
                let held = state.clan.balances;
                let after = held.get(currency).checked_add(amount)?;
                let giver = state.members.iter_mut().find(|m| m.character == member)?;
                let given = giver.donated.get(currency).checked_add(amount)?;
                giver.donated = giver.donated.with(currency, given);
                state.clan.balances = held.with(currency, after);
                // An instance does not see the balances.
                Some(Vec::new())
            }
            ClanChange::Leave { clan, member } => {
                self.drop_member(clan, member)?;
                Some(vec![member])
            }
            ClanChange::Kick { clan, member, .. } => {
                let paid = made.refund?.paid;
                self.drop_member(clan, member)?;
                let row = &mut self.state(clan)?.clan;
                let mut left = row.balances;
                for currency in ro_db::clan::ClanCurrency::ALL {
                    let after = left.get(currency).checked_sub(paid.get(currency))?;
                    left = left.with(currency, after);
                }
                row.balances = left;
                Some(vec![member])
            }
            ClanChange::Assistant {
                clan,
                member,
                appoint,
                ..
            } => {
                let rank = if appoint {
                    ClanAuthority::Assistant
                } else {
                    ClanAuthority::Member
                };
                self.member(clan, member)?.authority = rank;
                Some(vec![member])
            }
            ClanChange::Leader { clan, from, to } => {
                let rank = self.member(clan, to)?.authority;
                self.member(clan, from)?.authority = rank;
                self.member(clan, to)?.authority = ClanAuthority::Leader;
                self.state(clan)?.clan.leader = to;
                Some(vec![from, to])
            }
            ClanChange::Notice { clan, notice } => {
                self.state(clan)?.clan.notice = notice;
                Some(Vec::new())
            }
            ClanChange::Recruit { clan, recruitment } => {
                self.state(clan)?.clan.recruitment = recruitment;
                Some(Vec::new())
            }
            // K392: the name waits; nobody sees it before it shows.
            ClanChange::Rename {
                clan,
                to,
                price,
                shows_at,
                ..
            } => {
                let state = self.state(clan)?;
                super::building::pay(state, price)?;
                state.clan.pending_name = Some(to);
                state.clan.pending_name_at = Some(shows_at);
                Some(Vec::new())
            }
            ClanChange::ShowName { clan, to, .. } => {
                let state = self.state(clan)?;
                state.clan.name = to;
                state.clan.pending_name = None;
                state.clan.pending_name_at = None;
                state.clan.name_changed_at = Some(at);
                Some(state.members.iter().map(|m| m.character).collect())
            }
            // The characters are the database's; the members are disconnected by the server (`ro-server` clans)
            // and load the new nation at their next entry.
            ClanChange::Nation(change) => {
                let state = self.state(change.clan)?;
                super::building::pay(state, change.price)?;
                state.clan.nation = change.to;
                state.clan.is_premium_nation_change_used |= change.free;
                Some(state.members.iter().map(|m| m.character).collect())
            }
            ClanChange::DropApplication { clan, character } => {
                let applications = &mut self.state(clan)?.applications;
                applications.retain(|a| a.character != character);
                self.forget_strangers();
                Some(Vec::new())
            }
            ClanChange::Disband { clan, .. } => {
                self.ally_requests
                    .retain(|(child, parent), _| *child != clan && *parent != clan);
                self.bank_lock.forget(clan);
                let members = self.remove(clan);
                self.forget_strangers();
                self.tell_disbanded(clan);
                Some(members)
            }
            ClanChange::Cape {
                clan, to, price, ..
            } => {
                let state = self.state(clan)?;
                super::building::pay(state, price)?;
                state.clan.cape_id = Some(to);
                Some(state.members.iter().map(|m| m.character).collect())
            }
            ClanChange::FormAlliance { parent, child, .. } => self.follow_ally(parent, child, None),
            ClanChange::EndAlliance { parent, child } => self.follow_ally(parent, child, Some(at)),
            ClanChange::DonateMaterial { .. }
            | ClanChange::BuyMaterial { .. }
            | ClanChange::DestroyMaterial { .. }
            | ClanChange::SpeedUp { .. }
            | ClanChange::StartUpgrade { .. }
            | ClanChange::FinishUpgrade { .. }
            | ClanChange::ActivateBonus { .. }
            | ClanChange::Repair { .. }
            | ClanChange::Premium { .. } => self.follow_building(change, at),
            ClanChange::BankWithdraw { clan, item, .. } => {
                let bank = &mut self.state(clan)?.bank;
                let index = bank.iter().position(|held| held.serial == item.serial)?;
                let row = bank.get_mut(index)?;
                row.amount = row.amount.checked_sub(item.amount)?;
                if row.amount == 0 {
                    bank.remove(index);
                }
                Some(Vec::new())
            }
            ClanChange::BankMove {
                clan,
                item,
                to,
                other,
                ..
            } => {
                let bank = &mut self.state(clan)?.bank;
                for held in bank.iter_mut() {
                    if held.serial == item.serial {
                        held.slot_number = to;
                    } else if Some(held.serial) == other {
                        held.slot_number = item.slot;
                    }
                }
                bank.sort_by_key(|held| held.slot_number);
                Some(Vec::new())
            }
            ClanChange::BankCoins { clan, delta, .. } => {
                let balances = &mut self.state(clan)?.clan.balances;
                balances.bank_gold = balances.bank_gold.checked_add(delta)?;
                Some(Vec::new())
            }
            // Its note is [`ClanNote::Banked`], which knows the item.
            ClanChange::BankDeposit { .. } => None,
            // Theirs are [`ClanNote::Applied`] and [`ClanNote::Joined`].
            ClanChange::Apply { .. } | ClanChange::Join { .. } => None,
            ClanChange::Found(founding) => {
                self.forget_requests(founding.leader);
                None
            }
        }
    }

    /// Tells the clan socket of `who` that it is in its clan from now on.
    pub(super) fn welcome(&self, who: CharacterId) {
        if let Ok(state) = self.own(who) {
            let kind = NewsKind::Joined(Arc::clone(state));
            let _ = self.news.send(ClanNews { to: who, kind });
        }
    }

    /// Forgets the descriptions of those who ask no clan any more.
    fn forget_strangers(&mut self) {
        let asks: std::collections::HashSet<CharacterId> = self
            .clans
            .values()
            .flat_map(|state| &state.applications)
            .map(|application| application.character)
            .collect();
        self.applicants.retain(|who, _| asks.contains(who));
    }

    /// The row of `who` in its clan.
    fn row_of(&mut self, who: CharacterId) -> Option<&mut ClanMemberRow> {
        let clan = *self.clan_of.get(&who)?;
        self.member(clan, who)
    }

    /// `who` is in a clan now: the database ended its applications everywhere.
    fn forget_requests(&mut self, who: CharacterId) {
        self.applicants.remove(&who);
        self.invitations.retain(|(to, _), _| *to != who);
        for state in self.clans.values_mut() {
            if state.applications.iter().any(|a| a.character == who) {
                Arc::make_mut(state)
                    .applications
                    .retain(|a| a.character != who);
            }
        }
    }

    fn drop_member(&mut self, clan: ClanId, member: CharacterId) -> Option<()> {
        let state = self.state(clan)?;
        state.members.retain(|m| m.character != member);
        self.clan_of.remove(&member);
        // Its open invitations end with its rank.
        self.invitations.retain(|(_, by), _| *by != member);
        self.bank_lock.release(member);
        Some(())
    }

    pub(super) fn state(&mut self, clan: ClanId) -> Option<&mut ClanState> {
        self.clans.get_mut(&clan).map(Arc::make_mut)
    }

    fn member(&mut self, clan: ClanId, member: CharacterId) -> Option<&mut ClanMemberRow> {
        self.state(clan)?
            .members
            .iter_mut()
            .find(|m| m.character == member)
    }

    /// What players hear of the step with `note`, judged on the state before it.
    pub(super) fn events(
        &self,
        note: &ClanNote,
        made: ClanCommitted,
    ) -> Vec<(CharacterId, ClanEvent)> {
        match note {
            ClanNote::Invited {
                invitation,
                by_socket: false,
                ..
            } => {
                let by_name = self
                    .own(invitation.by)
                    .ok()
                    .and_then(|state| member_of(state, invitation.by))
                    .map(|member| member.name.clone());
                let Some(by_name) = by_name else {
                    return Vec::new();
                };
                let event = ClanEvent::Invited {
                    by: invitation.by,
                    by_name,
                };
                vec![(invitation.to.character, event)]
            }
            ClanNote::Declined { by, from } => {
                let mut told = vec![(
                    *from,
                    ClanEvent::Answered {
                        who: *by,
                        accepted: false,
                    },
                )];
                if let Some(invitation) = self.invitations.get(&(*by, *from)) {
                    told.push((
                        *from,
                        ClanEvent::Line {
                            kind: LineKind::ClanDecline,
                            name: invitation.to.name.clone(),
                        },
                    ));
                }
                told
            }
            ClanNote::Joined {
                clan,
                who,
                newcomer,
                invited_by,
                ..
            } => {
                let mut told = Vec::new();
                if let Some(inviter) = invited_by {
                    let answered = ClanEvent::Answered {
                        who: *who,
                        accepted: true,
                    };
                    told.push((*inviter, answered));
                }
                if let Some(newcomer) = newcomer {
                    told.extend(self.lines(*clan, LineKind::ClanJoin, &newcomer.name));
                }
                told
            }
            ClanNote::Change { change, .. } => {
                let mut told = self.change_events(change, made);
                told.extend(self.bank_left(change));
                told
            }
            ClanNote::BankEnded { ended } => ended
                .iter()
                .map(|(holder, reason)| (*holder, ClanEvent::BankClosed(*reason)))
                .collect(),
            // P9-417: our text (`guessed`, registered).
            ClanNote::PremiumsEnded { ended } => ended
                .iter()
                .flat_map(|(clan, _)| {
                    self.each(*clan, || {
                        ClanEvent::Word("The Clan Premium of your clan has ended.")
                    })
                })
                .collect(),
            ClanNote::AllyDenied { parent, .. } => {
                let asked = self.clans.get(parent).map(|state| state.clan.leader);
                let no = ClanEvent::Word("The other clan does not want an alliance.");
                asked.map(|leader| (leader, no)).into_iter().collect()
            }
            ClanNote::Applied { .. }
            | ClanNote::Banked { .. }
            | ClanNote::BankOpened { .. }
            | ClanNote::BankClosed { .. }
            | ClanNote::AllyAsked { .. }
            | ClanNote::Seen { .. }
            | ClanNote::Gone { .. }
            | ClanNote::CastleWar { .. }
            | ClanNote::Invited { .. } => Vec::new(),
        }
    }

    /// The member who has the bank open and loses it with its membership by `change`.
    fn bank_left(&self, change: &ClanChange) -> Option<(CharacterId, ClanEvent)> {
        let (clan, who) = match change {
            ClanChange::Leave { clan, member } | ClanChange::Kick { clan, member, .. } => {
                (*clan, Some(*member))
            }
            ClanChange::Disband { clan, .. } => (*clan, None),
            _ => return None,
        };
        let holder = self.bank_lock.of(clan)?.holder;
        who.is_none_or(|who| who == holder)
            .then_some((holder, ClanEvent::BankClosed(CloseReason::LeftClan)))
    }

    fn change_events(
        &self,
        change: &ClanChange,
        made: ClanCommitted,
    ) -> Vec<(CharacterId, ClanEvent)> {
        let about = |clan: ClanId, who: CharacterId, kind: LineKind| {
            let member = self.clans.get(&clan).and_then(|s| member_of(s, who));
            member.map_or_else(Vec::new, |member| self.lines(clan, kind, &member.name))
        };
        match change {
            ClanChange::Leave { clan, member } => about(*clan, *member, LineKind::ClanLeft),
            ClanChange::Kick { clan, member, .. } => {
                let mut told = about(*clan, *member, LineKind::ClanKick);
                if let Some(refund) = made.refund
                    && (refund.paid.battle_points, refund.paid.action_points) != (0, 0)
                {
                    let credited = ClanEvent::Credited {
                        battle_points: refund.paid.battle_points,
                        action_points: i32::try_from(refund.paid.action_points).unwrap_or(i32::MAX),
                    };
                    told.push((*member, credited));
                }
                told
            }
            ClanChange::Assistant {
                clan,
                member,
                appoint: true,
                ..
            } => about(*clan, *member, LineKind::ClanAssistAdd),
            ClanChange::Assistant {
                clan,
                member,
                appoint: false,
                ..
            } => about(*clan, *member, LineKind::ClanAssistRemove),
            ClanChange::Notice { clan, notice } => {
                self.each(*clan, || ClanEvent::Notice(notice.clone()))
            }
            // K392: our words (guessed); the name itself is told when it shows.
            ClanChange::Rename { clan, .. } => self.each(*clan, || {
                ClanEvent::Word("Your clan has a new name. It will show in a few minutes.")
            }),
            ClanChange::ShowName { clan, to, .. } => {
                self.each(*clan, || ClanEvent::Renamed(to.clone()))
            }
            // K391 (2): our words (guessed); the server disconnects the members after them.
            ClanChange::Nation(change) => self.each(change.clan, || {
                ClanEvent::Word(
                    "Your clan has moved to the other nation. You will be disconnected; log in again in 10 minutes.",
                )
            }),
            ClanChange::FinishUpgrade { clan, .. } => self.each(*clan, || {
                ClanEvent::Word("A building of your clan is finished.")
            }),
            // P9-425: the works and purchases of a clan have no line of the client; ours (`guessed`).
            ClanChange::BuyMaterial { clan, .. } => self.each(*clan, || {
                ClanEvent::Word("Your clan bought in the clan shop.")
            }),
            ClanChange::DonateMaterial { clan, .. } => self.each(*clan, || {
                ClanEvent::Word("A member donated materials to your clan.")
            }),
            ClanChange::DestroyMaterial { clan, .. } => self.each(*clan, || {
                ClanEvent::Word("A material of your clan's Warehouse was destroyed.")
            }),
            ClanChange::Cape { clan, .. } => {
                self.each(*clan, || ClanEvent::Word("Your clan has a new cape."))
            }
            ClanChange::StartUpgrade { clan, .. } => self.each(*clan, || {
                ClanEvent::Word("A building of your clan is being built.")
            }),
            ClanChange::SpeedUp { clan, .. } => self.each(*clan, || {
                ClanEvent::Word("The construction of your clan was sped up.")
            }),
            ClanChange::Repair { clan, .. } => self.each(*clan, || {
                ClanEvent::Word("A building of your clan was repaired.")
            }),
            ClanChange::ActivateBonus { clan, .. } => self.each(*clan, || {
                ClanEvent::Word("A bonus of your clan was activated.")
            }),
            ClanChange::Premium { clan, .. } => {
                self.each(*clan, || ClanEvent::Word("Your clan has Clan Premium."))
            }
            ClanChange::FormAlliance { parent, child, .. } => {
                let began = || ClanEvent::Word("Your clan has an ally.");
                [self.each(*parent, began), self.each(*child, began)].concat()
            }
            ClanChange::EndAlliance { parent, child } => {
                let ended = || ClanEvent::Word("The alliance of your clan has ended.");
                [self.each(*parent, ended), self.each(*child, ended)].concat()
            }
            // The client has no line for a new leader or the end of a clan: the ranks and tags show it.
            _ => Vec::new(),
        }
    }

    fn each(&self, clan: ClanId, event: impl Fn() -> ClanEvent) -> Vec<(CharacterId, ClanEvent)> {
        let members = self.clans.get(&clan).map(|state| &state.members);
        let members = members.into_iter().flatten();
        members.map(|m| (m.character, event())).collect()
    }

    fn lines(&self, clan: ClanId, kind: LineKind, name: &str) -> Vec<(CharacterId, ClanEvent)> {
        self.each(clan, || ClanEvent::Line {
            kind,
            name: name.to_owned(),
        })
    }

    /// Tells the clan sockets what the recorded official sockets were told; nobody may listen.
    pub(super) fn publish(&self, note: &ClanNote) {
        let send = |to: CharacterId, kind: NewsKind| {
            let _ = self.news.send(ClanNews { to, kind });
        };
        let change = match note {
            ClanNote::Change { change, .. } => change,
            ClanNote::Invited {
                invitation,
                by_socket: true,
                ..
            } => {
                let clan = self.clans.get(&invitation.clan);
                let by = clan.and_then(|clan| Some((clan, member_of(clan, invitation.by)?)));
                if let Some((clan, member)) = by {
                    let kind = NewsKind::Invited {
                        by: invitation.by,
                        by_name: member.name.clone(),
                        clan: clan.clan.name.clone(),
                    };
                    send(invitation.to.character, kind);
                }
                return;
            }
            ClanNote::AllyAsked { request, .. } => {
                if let Some(clan) = self.clans.get(&request.parent) {
                    let kind = NewsKind::AllyAsked {
                        request: request.clone(),
                        clan: clan.clan.name.clone(),
                    };
                    send(request.to, kind);
                }
                return;
            }
            _ => return,
        };
        match change {
            ClanChange::Leave { clan, member } => {
                if let Some(state) = self.clans.get(clan) {
                    send(*member, NewsKind::Left(Arc::clone(state)));
                }
            }
            ClanChange::Disband { clan, .. } => {
                if let Some(state) = self.clans.get(clan) {
                    for member in &state.members {
                        send(member.character, NewsKind::Left(Arc::clone(state)));
                    }
                }
            }
            ClanChange::Recruit { clan, recruitment } => {
                if let Some(state) = self.clans.get(clan) {
                    let mut new = ClanState::clone(state);
                    new.clan.recruitment = recruitment.clone();
                    let new = Arc::new(new);
                    for member in &new.members {
                        send(member.character, NewsKind::Described(Arc::clone(&new)));
                    }
                }
            }
            ClanChange::Kick { clan, member, .. } => {
                if let Some(state) = self.clans.get(clan) {
                    send(*member, NewsKind::Kicked(Arc::clone(state)));
                }
            }
            ClanChange::Assistant {
                member, appoint, ..
            } => {
                let rank = if *appoint {
                    ClanAuthority::Assistant
                } else {
                    ClanAuthority::Member
                };
                send(*member, NewsKind::RankChanged(rank));
            }
            ClanChange::Leader { clan, from, to } => {
                let rank = self.clans.get(clan).and_then(|s| member_of(s, *to));
                if let Some(member) = rank {
                    send(*from, NewsKind::RankChanged(member.authority));
                }
                send(*to, NewsKind::RankChanged(ClanAuthority::Leader));
            }
            _ => {}
        }
    }
}
