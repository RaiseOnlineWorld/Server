//! [`PartyBook`]: every party of the server and the rules of joining and leaving one. World owns the
//! only one (R-ARCH-3) and tells the book what it knows of the players: who entered a channel
//! ([`PartyBook::entered`]), who left the game ([`PartyBook::left`]) and what time it is.
//!
//! **Before the first accept.** An invite of a player without a party gives out the id the party will
//! have (the client echoes it, `InvitePartID`), but no party exists yet: the inviter is *forming*. Every
//! invite it sends meanwhile carries the same id, so whoever accepts first makes the party and the
//! others join it. A forming inviter that joins another party takes its invites with it.
//!
//! **Absence.** A member that leaves its channel, for a zone change as for a lost connection, stays a
//! member with `channel: None` and has [`PartyRules::absence_grace`] to come back. World cannot tell the
//! two apart when the leave is reported, and does not need to: a zone change is over long before.
//! A leader keeps the lead while it is away.
//!
//! The caller runs [`PartyBook::sweep`] before every command, so a command never meets a member or an
//! invite whose time is over.
//!
//! **Room parties** (Crystal Fortress War; RE E3, `docs/phase-11/re-p11-e3-cfw-server-formed-party.md` on
//! phase-4-item; WP-A 10): the server forms the party of each team of a room. Party membership is wholly the server's
//! (the client only shows what `MMOPlayerState` replicates), so a room party needs no invite. A member that enters
//! the room leaves its own party and joins its team's ([`PartyBook::join_room_party`]): the first one waits, the
//! second makes the party with the first as its leader, the next ones join while there is room. The nations are not
//! asked (PN 9.2.0: a room party may mix them; `chat_party_message` names each member's nation). A member that comes
//! back from the room into a channel leaves the room party. A room party that falls below two leaves its one member
//! waiting for the next of its team, if that member is in the room (review game-rest-2); a waiting member that leaves
//! the game waits no more and is asked again at its next entry (review game-rest-1). Who leads (the first in), that a
//! member's party of before is not given back, that a member who left the room party joins it again at its next entry
//! and that the one member a room party keeps waits again are `guessed` (official texts name none of it).

use super::{
    PartyCause, PartyCommand, PartyEnd, PartyId, PartyInvite, PartyMember, PartyRefusal,
    PartyRules, PartyState, PartyUpdate, PartyView, PartyVitals,
};
use crate::instance::InstanceId;
use crate::world::ChannelKey;
use ro_util::CharacterId;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

/// A party and the members that are not in the game.
#[derive(Debug)]
struct Party {
    view: PartyView,
    /// Since when a member has been away.
    absent: BTreeMap<CharacterId, Instant>,
}

/// A player without a party that has invited someone.
#[derive(Debug)]
struct Forming {
    party: PartyId,
    inviter: PartyMember,
    absent_since: Option<Instant>,
}

/// One team of one room: the place of a room party.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RoomTeam {
    /// The room's instance.
    pub instance: InstanceId,
    /// The team (1 or 2).
    pub team: u8,
}

/// The party of a room's team: its first member waits for the second, or the party stands.
#[derive(Debug, Clone)]
enum RoomParty {
    Waiting(PartyMember),
    Formed(PartyId),
}

/// An invite that was neither accepted nor declined.
#[derive(Debug)]
struct OpenInvite {
    party: PartyId,
    inviter: CharacterId,
    leader_name: String,
    sent_at: Instant,
}

/// Every party of the server (see the module documentation). Ordered maps, so that what a sweep does
/// is the same every time (R-ARCH-8).
#[derive(Debug, Default)]
pub struct PartyBook {
    rules: PartyRules,
    /// The last id given out; the first is 1, because the engine does not send a zero parameter.
    last_id: i32,
    parties: BTreeMap<PartyId, Party>,
    /// The party of each member.
    party_of: BTreeMap<CharacterId, PartyId>,
    forming: BTreeMap<CharacterId, Forming>,
    /// The open invites by invited character: at most one each.
    invites: BTreeMap<CharacterId, OpenInvite>,
    /// The channel a member left last ([`Self::left`]): coming back into another one takes it out of its party
    /// (K357).
    last_channel: BTreeMap<CharacterId, ChannelKey>,
    /// The members in a room of an event or a dungeon ([`Self::entered_room`]): a room is no change of channel.
    in_room: BTreeSet<CharacterId>,
    /// The parties the server forms for the teams of rooms ([`Self::join_room_party`]).
    room_parties: BTreeMap<RoomTeam, RoomParty>,
}

impl PartyBook {
    /// An empty book with `rules`.
    pub fn new(rules: PartyRules) -> Self {
        Self {
            rules,
            ..Self::default()
        }
    }

    /// The party of `character`.
    pub fn party_of(&self, character: CharacterId) -> Option<&PartyView> {
        let id = self.party_of.get(&character)?;
        self.parties.get(id).map(|party| &party.view)
    }

    /// The party `id`.
    pub fn party(&self, id: PartyId) -> Option<&PartyView> {
        self.parties.get(&id).map(|party| &party.view)
    }

    /// Everything the book knows of `character` at `now`.
    pub fn state_of(&self, character: CharacterId, now: Instant) -> PartyState {
        PartyState {
            character,
            party: self.party_of(character).cloned(),
            invite: self
                .invites
                .get(&character)
                .filter(|invite| self.is_open(invite, now))
                .map(|invite| PartyInvite {
                    party: invite.party,
                    leader_name: invite.leader_name.clone(),
                }),
        }
    }

    /// Whether time alone can change the book: an invite is open or a member is away.
    pub fn is_waiting(&self) -> bool {
        !self.invites.is_empty()
            || !self.forming.is_empty()
            || self.parties.values().any(|party| !party.absent.is_empty())
    }

    /// Carries out `command` of `by` at `now`. Whether an invited player is in the game and of which
    /// nation it is, only World knows: it judges that before the call.
    ///
    /// # Errors
    /// [`PartyRefusal`]; the book is unchanged then.
    pub fn apply(
        &mut self,
        by: &PartyMember,
        command: PartyCommand,
        now: Instant,
    ) -> Result<Vec<PartyUpdate>, PartyRefusal> {
        let me = by.character;
        match command {
            PartyCommand::Invite { to, .. } => self.invite(by, to, now),
            PartyCommand::Accept(party) => self.accept(by, party, now),
            PartyCommand::Decline(party) => self.decline(by, party, now),
            PartyCommand::Leave => {
                let party = *self.party_of.get(&me).ok_or(PartyRefusal::NotInParty)?;
                Ok(self.remove(party, me, PartyCause::Left))
            }
            PartyCommand::Kick(who) => {
                let party = self.led_by(me)?;
                self.other_member(party, me, who)?;
                Ok(self.remove(party, who, PartyCause::Kicked))
            }
            PartyCommand::Promote(who) => {
                let party = self.led_by(me)?;
                self.other_member(party, me, who)?;
                Ok(self
                    .change(party, PartyCause::Promoted, who, |view| view.leader = who)
                    .into_iter()
                    .collect())
            }
            PartyCommand::Disband => {
                let party = self.led_by(me)?;
                Ok(self.end(party, PartyEnd::Disbanded).into_iter().collect())
            }
            PartyCommand::Refresh => Ok(self.refresh(by)),
            PartyCommand::Vitals(vitals) => {
                self.set_vitals(me, vitals);
                Ok(Vec::new())
            }
            // World carries it out with the room it knows ([`Self::join_room_party`]).
            PartyCommand::Resync | PartyCommand::JoinRoomParty { .. } => Ok(Vec::new()),
        }
    }

    /// Drops what `now` has ended: invites, members that did not come back, inviters that did not.
    pub fn sweep(&mut self, now: Instant) -> Vec<PartyUpdate> {
        let rules = self.rules;
        self.invites.retain(|_, invite| {
            now.saturating_duration_since(invite.sent_at) < rules.invite_lifetime
        });
        let gone = |since: Instant| now.saturating_duration_since(since) >= rules.absence_grace;
        let given_up: Vec<CharacterId> = self
            .forming
            .iter()
            .filter(|(_, forming)| forming.absent_since.is_some_and(gone))
            .map(|(inviter, _)| *inviter)
            .collect();
        for inviter in given_up {
            self.stop_forming(inviter);
        }
        self.drop_idle_forming();
        let lost: Vec<(PartyId, CharacterId)> = self
            .parties
            .iter()
            .flat_map(|(id, party)| {
                let id = *id;
                party
                    .absent
                    .iter()
                    .filter(move |(_, since)| gone(**since))
                    .map(move |(who, _)| (id, *who))
            })
            .collect();
        let mut updates = Vec::new();
        for (party, who) in lost {
            // The party may have ended with an earlier one of them.
            if self.party_of.get(&who) == Some(&party) {
                updates.extend(self.remove(party, who, PartyCause::Lost));
            }
        }
        updates
    }

    /// `character` entered `channel`. All members of a party play in one zone and channel (K357, the user's
    /// official play): a member that comes into another zone or channel than the one it left is no member any
    /// more (cause [`PartyCause::Left`]); one that comes back into the same channel (a new login, a room's way
    /// home) keeps its place.
    pub fn entered(&mut self, character: CharacterId, channel: ChannelKey) -> Vec<PartyUpdate> {
        self.in_room.remove(&character);
        let came_from = self.last_channel.remove(&character);
        self.stop_waiting(character);
        if let Some(id) = self.party_of.get(&character).copied()
            && (came_from.is_some_and(|from| from != channel) || self.is_room_party(id))
        {
            // Out of the room, a room party is left (module documentation).
            return self.remove(id, character, PartyCause::Left);
        }
        self.enter(character, channel)
    }

    /// Whether `party` is one the server formed for a room's team.
    fn is_room_party(&self, party: PartyId) -> bool {
        self.room_parties
            .values()
            .any(|room| matches!(room, RoomParty::Formed(id) if *id == party))
    }

    /// `by`, which entered the room of `room` (World checked it is a room and gave `by` its channel), joins the party
    /// of its team there (module documentation): it leaves its own party and stops forming one; the first of a team
    /// waits, the second makes the party with the first as its leader, the next ones join while the party has room. A
    /// member of the team's party already changes nothing.
    pub fn join_room_party(&mut self, room: RoomTeam, by: &PartyMember) -> Vec<PartyUpdate> {
        let me = by.character;
        let standing = match self.room_parties.get(&room) {
            Some(RoomParty::Formed(id)) if self.parties.contains_key(id) => Some(*id),
            _ => None,
        };
        if standing.is_some() && self.party_of.get(&me).copied() == standing {
            return Vec::new();
        }
        let mut updates = Vec::new();
        if let Some(own) = self.party_of.get(&me).copied() {
            updates.extend(self.remove(own, me, PartyCause::Left));
        }
        self.stop_forming(me);
        self.invites.remove(&me);
        self.drop_idle_forming();
        if let Some(party) = standing {
            let is_full = self
                .parties
                .get(&party)
                .is_some_and(|p| p.view.members.len() >= self.rules.maximum_members);
            if !is_full {
                self.party_of.insert(me, party);
                updates.extend(self.change(party, PartyCause::Joined, me, |view| {
                    view.members.push(by.clone());
                }));
            }
            return updates;
        }
        let first = match self.room_parties.get(&room) {
            Some(RoomParty::Waiting(first))
                if first.character != me && !self.party_of.contains_key(&first.character) =>
            {
                Some(first.clone())
            }
            _ => None,
        };
        let Some(first) = first else {
            self.room_parties
                .insert(room, RoomParty::Waiting(by.clone()));
            return updates;
        };
        let Some(id) = self.last_id.checked_add(1) else {
            return updates;
        };
        self.last_id = id;
        let party = PartyId(id);
        let leader = first.character;
        self.parties.insert(
            party,
            Party {
                view: PartyView {
                    id: party,
                    leader,
                    members: vec![first],
                    version: 0,
                },
                absent: BTreeMap::new(),
            },
        );
        self.party_of.insert(leader, party);
        self.party_of.insert(me, party);
        self.room_parties.insert(room, RoomParty::Formed(party));
        updates.extend(self.change(party, PartyCause::Joined, me, |view| {
            view.members.push(by.clone());
        }));
        updates
    }

    /// `character` entered a room of an event or a dungeon (Phase 7 Task 4a) at `channel`: the party goes in with
    /// it, so it keeps its place, and its way home is judged against the channel it left for the room.
    pub fn entered_room(
        &mut self,
        character: CharacterId,
        channel: ChannelKey,
    ) -> Vec<PartyUpdate> {
        self.in_room.insert(character);
        self.enter(character, channel)
    }

    fn enter(&mut self, character: CharacterId, channel: ChannelKey) -> Vec<PartyUpdate> {
        if let Some(forming) = self.forming.get_mut(&character) {
            forming.absent_since = None;
            forming.inviter.channel = Some(channel);
        }
        let Some(id) = self.party_of.get(&character).copied() else {
            return Vec::new();
        };
        if let Some(party) = self.parties.get_mut(&id) {
            party.absent.remove(&character);
        }
        self.change(id, PartyCause::Moved, character, |view| {
            if let Some(member) = view.member_mut(character) {
                member.channel = Some(channel);
            }
        })
        .into_iter()
        .collect()
    }

    /// `character` left its channel at `now` and keeps its place for the grace.
    pub fn left(&mut self, character: CharacterId, now: Instant) -> Vec<PartyUpdate> {
        // A member that waits for its room team's party waits no more: its next entry into the room asks again, and
        // the next of its team does not make a party led by who is gone (review game-rest-1).
        self.stop_waiting(character);
        // The channel it left, unless that was a room: where it comes back decides whether it stays (K357).
        if !self.in_room.contains(&character)
            && let Some(channel) = self
                .party_of(character)
                .and_then(|view| view.member(character))
                .and_then(|member| member.channel)
        {
            self.last_channel.insert(character, channel);
        }
        if let Some(forming) = self.forming.get_mut(&character) {
            forming.absent_since = Some(now);
            forming.inviter.channel = None;
        }
        let Some(id) = self.party_of.get(&character).copied() else {
            return Vec::new();
        };
        if let Some(party) = self.parties.get_mut(&id) {
            party.absent.insert(character, now);
        }
        self.change(id, PartyCause::Moved, character, |view| {
            if let Some(member) = view.member_mut(character) {
                member.channel = None;
            }
        })
        .into_iter()
        .collect()
    }

    /// `character` is being admitted right now: its absence counts from `now`, so a slow load of the
    /// character does not cost it the place.
    pub fn keep_place(&mut self, character: CharacterId, now: Instant) {
        if let Some(since) = self
            .forming
            .get_mut(&character)
            .and_then(|forming| forming.absent_since.as_mut())
        {
            *since = now;
        }
        if let Some(since) = self
            .party_of
            .get(&character)
            .and_then(|id| self.parties.get_mut(id))
            .and_then(|party| party.absent.get_mut(&character))
        {
            *since = now;
        }
    }

    /// `character` changed its nation: it leaves its party, and the invites it sent or holds end
    /// (`guessed`; a party holds one nation).
    pub fn changed_nation(&mut self, character: CharacterId) -> Vec<PartyUpdate> {
        self.stop_forming(character);
        self.invites.remove(&character);
        self.drop_idle_forming();
        match self.party_of.get(&character).copied() {
            Some(party) => self.remove(party, character, PartyCause::Left),
            None => Vec::new(),
        }
    }

    /// Keeps the health and mana of a member; its party when they are new.
    pub fn set_vitals(
        &mut self,
        character: CharacterId,
        vitals: PartyVitals,
    ) -> Option<&PartyView> {
        if let Some(forming) = self.forming.get_mut(&character) {
            forming.inviter.vitals = vitals;
        }
        let id = self.party_of.get(&character)?;
        let view = &mut self.parties.get_mut(id)?.view;
        let member = view.member_mut(character)?;
        if member.vitals == vitals {
            return None;
        }
        member.vitals = vitals;
        Some(view)
    }

    fn is_open(&self, invite: &OpenInvite, now: Instant) -> bool {
        now.saturating_duration_since(invite.sent_at) < self.rules.invite_lifetime
    }

    fn invite(
        &mut self,
        by: &PartyMember,
        to: CharacterId,
        now: Instant,
    ) -> Result<Vec<PartyUpdate>, PartyRefusal> {
        let me = by.character;
        if me == to {
            return Err(PartyRefusal::Yourself);
        }
        // The sender's right first: who may not invite learns nothing about the other player.
        let existing = match self.party_of.get(&me) {
            Some(_) => Some(self.led_by(me)?),
            None => self.forming.get(&me).map(|forming| forming.party),
        };
        if self.party_of.contains_key(&to) {
            return Err(PartyRefusal::TargetInParty);
        }
        if self
            .invites
            .get(&to)
            .is_some_and(|open| self.is_open(open, now))
        {
            return Err(PartyRefusal::TargetInvited);
        }
        let members = self.party_of(me).map_or(1, |view| view.members.len());
        let invited = self
            .invites
            .values()
            .filter(|open| Some(open.party) == existing && self.is_open(open, now))
            .count();
        if members.saturating_add(invited) >= self.rules.maximum_members {
            return Err(PartyRefusal::PartyFull);
        }
        let party = match existing {
            Some(party) => party,
            None => {
                let id = self.last_id.checked_add(1).ok_or(PartyRefusal::NoIdLeft)?;
                self.last_id = id;
                let party = PartyId(id);
                self.forming.insert(
                    me,
                    Forming {
                        party,
                        inviter: by.clone(),
                        absent_since: None,
                    },
                );
                party
            }
        };
        self.invites.insert(
            to,
            OpenInvite {
                party,
                inviter: me,
                leader_name: by.name.clone(),
                sent_at: now,
            },
        );
        Ok(vec![PartyUpdate::Invited {
            invite: PartyInvite {
                party,
                leader_name: by.name.clone(),
            },
            to,
        }])
    }

    /// The open invite of `character` for `party`; an id the client made up finds none.
    fn open_invite(
        &self,
        character: CharacterId,
        party: PartyId,
        now: Instant,
    ) -> Result<&OpenInvite, PartyRefusal> {
        self.invites
            .get(&character)
            .filter(|open| open.party == party && self.is_open(open, now))
            .ok_or(PartyRefusal::NoInvite)
    }

    fn accept(
        &mut self,
        by: &PartyMember,
        party: PartyId,
        now: Instant,
    ) -> Result<Vec<PartyUpdate>, PartyRefusal> {
        let me = by.character;
        if self.party_of.contains_key(&me) {
            return Err(PartyRefusal::AlreadyInParty);
        }
        let inviter = self.open_invite(me, party, now)?.inviter;
        // A party plays in one zone and channel (K357 (4)): the invitee may have moved since the invite.
        let party_channel = match self.parties.get(&party) {
            Some(existing) => existing
                .view
                .member(existing.view.leader)
                .and_then(|leader| leader.channel),
            None => self
                .forming
                .get(&inviter)
                .and_then(|forming| forming.inviter.channel),
        };
        if let (Some(theirs), Some(mine)) = (party_channel, by.channel)
            && theirs != mine
        {
            return Err(PartyRefusal::OtherChannel);
        }
        if let Some(existing) = self.parties.get(&party) {
            if existing.view.members.len() >= self.rules.maximum_members {
                return Err(PartyRefusal::PartyFull);
            }
        } else {
            // The first accept forms the party. An invite never outlives its forming inviter.
            let Forming {
                inviter: leader,
                absent_since,
                ..
            } = self
                .forming
                .remove(&inviter)
                .ok_or(PartyRefusal::NoInvite)?;
            let leader_id = leader.character;
            self.party_of.insert(leader_id, party);
            self.parties.insert(
                party,
                Party {
                    view: PartyView {
                        id: party,
                        leader: leader_id,
                        members: vec![leader],
                        version: 0,
                    },
                    absent: absent_since.map(|at| (leader_id, at)).into_iter().collect(),
                },
            );
            // Whoever invited the new leader meanwhile is too late.
            self.invites.remove(&leader_id);
        }
        self.invites.remove(&me);
        // The new member was forming a party of its own: that ends with its invites.
        self.stop_forming(me);
        self.drop_idle_forming();
        self.party_of.insert(me, party);
        Ok(self
            .change(party, PartyCause::Joined, me, |view| {
                view.members.push(by.clone());
            })
            .into_iter()
            .collect())
    }

    fn decline(
        &mut self,
        by: &PartyMember,
        party: PartyId,
        now: Instant,
    ) -> Result<Vec<PartyUpdate>, PartyRefusal> {
        let to = self.open_invite(by.character, party, now)?.inviter;
        self.invites.remove(&by.character);
        self.drop_idle_forming();
        Ok(vec![PartyUpdate::Declined {
            by: by.character,
            name: by.name.clone(),
            to,
        }])
    }

    /// The party `character` leads.
    fn led_by(&self, character: CharacterId) -> Result<PartyId, PartyRefusal> {
        let view = self.party_of(character).ok_or(PartyRefusal::NotInParty)?;
        if view.leader == character {
            Ok(view.id)
        } else {
            Err(PartyRefusal::NotLeader)
        }
    }

    /// Checks that `who` is a member of `party` other than `me`.
    fn other_member(
        &self,
        party: PartyId,
        me: CharacterId,
        who: CharacterId,
    ) -> Result<(), PartyRefusal> {
        if who == me {
            return Err(PartyRefusal::Yourself);
        }
        if self.party_of.get(&who) == Some(&party) {
            Ok(())
        } else {
            Err(PartyRefusal::NotAMember)
        }
    }

    /// Changes `party` with `change`; the update to publish.
    fn change(
        &mut self,
        party: PartyId,
        cause: PartyCause,
        who: CharacterId,
        change: impl FnOnce(&mut PartyView),
    ) -> Option<PartyUpdate> {
        let view = &mut self.parties.get_mut(&party)?.view;
        change(view);
        view.version = view.version.saturating_add(1);
        Some(PartyUpdate::Changed {
            view: view.clone(),
            cause,
            who,
        })
    }

    /// Takes `who` out of `party`. A leader is followed by the longest-standing member that is in the
    /// game, by the longest-standing one when nobody is. The party ends when one member is left.
    fn remove(&mut self, party: PartyId, who: CharacterId, cause: PartyCause) -> Vec<PartyUpdate> {
        self.party_of.remove(&who);
        self.last_channel.remove(&who);
        self.in_room.remove(&who);
        if let Some(party) = self.parties.get_mut(&party) {
            party.absent.remove(&who);
        }
        let mut updates: Vec<PartyUpdate> = self
            .change(party, cause, who, |view| {
                view.members.retain(|member| member.character != who);
                if view.leader == who
                    && let Some(next) = view
                        .members
                        .iter()
                        .find(|member| member.channel.is_some())
                        .or(view.members.first())
                {
                    view.leader = next.character;
                }
            })
            .into_iter()
            .collect();
        if self
            .parties
            .get(&party)
            .is_some_and(|party| party.view.members.len() < 2)
        {
            updates.extend(self.end(party, PartyEnd::TooFew));
        }
        updates
    }

    /// Ends `party` with its open invites. The one member a room party keeps when it falls below two waits for the
    /// next of its team while it is in the room, as the first one in does (review game-rest-2; `guessed`, module
    /// documentation).
    fn end(&mut self, party: PartyId, end: PartyEnd) -> Option<PartyUpdate> {
        let ended = self.parties.remove(&party)?;
        let room = self.room_parties.iter().find_map(|(room, held)| {
            matches!(held, RoomParty::Formed(id) if *id == party).then_some(*room)
        });
        if let Some(room) = room {
            self.room_parties.remove(&room);
        }
        let members: Vec<CharacterId> = ended.view.members.iter().map(|m| m.character).collect();
        for member in &members {
            self.party_of.remove(member);
        }
        self.invites.retain(|_, open| open.party != party);
        if let (Some(room), PartyEnd::TooFew, [last]) = (room, end, ended.view.members.as_slice())
            && last.channel.is_some()
            && !ended.absent.contains_key(&last.character)
        {
            self.room_parties
                .insert(room, RoomParty::Waiting(last.clone()));
        }
        Some(PartyUpdate::Ended {
            id: party,
            members,
            end,
        })
    }

    /// `character` waits for no room team's party any more.
    fn stop_waiting(&mut self, character: CharacterId) {
        self.room_parties.retain(
            |_, party| !matches!(party, RoomParty::Waiting(first) if first.character == character),
        );
    }

    /// Ends the party `character` was forming, with the invites to it.
    fn stop_forming(&mut self, character: CharacterId) {
        if let Some(forming) = self.forming.remove(&character) {
            self.invites.retain(|_, open| open.party != forming.party);
        }
    }

    /// Forgets the inviters whose invites are all gone.
    fn drop_idle_forming(&mut self) {
        let invites = &self.invites;
        self.forming
            .retain(|_, forming| invites.values().any(|open| open.party == forming.party));
    }

    fn refresh(&mut self, by: &PartyMember) -> Vec<PartyUpdate> {
        let me = by.character;
        let renew = |member: &mut PartyMember| {
            let changed = !member.same_facts(by);
            *member = PartyMember {
                channel: member.channel,
                ..by.clone()
            };
            changed
        };
        if let Some(forming) = self.forming.get_mut(&me) {
            renew(&mut forming.inviter);
        }
        let Some(id) = self.party_of.get(&me).copied() else {
            return Vec::new();
        };
        let changed = self
            .parties
            .get_mut(&id)
            .and_then(|party| party.view.member_mut(me))
            .is_some_and(renew);
        if !changed {
            return Vec::new();
        }
        self.change(id, PartyCause::Refreshed, me, |_| {})
            .into_iter()
            .collect()
    }
}
