//! The channel a player enters (K298 (3), P9-197; Phase 6 Task 4, plan question U7; closes the placement
//! part of G-P6-09).
//!
//! At a login and at a zone transfer the player goes beside a member of its party, else beside a member of
//! its clan, else by the rule that held before: at a login the channel it was last on (K127), then
//! fill-first (K34). A channel without a free seat is skipped. A channel the player names itself (a
//! channel change, a GM's move into a channel) is never overruled. Among several channels of the same
//! kind the lowest channel number comes first (`guessed`, `docs/phase-3/guessed-values.md`).
//!
//! World knows the parties itself. Of the clans it knows only who is in which, and never asks the clans'
//! owner for it (no circle): the owner sends its roster once when it has loaded
//! ([`super::WorldHandle::clan_roster`]), and every later change passes World anyway, as the clan
//! projection of each member it is about ([`SocialUpdate::Clan`]), whether the member plays or not.

use std::collections::BTreeSet;

use ro_db::CharacterRepo;
use ro_util::{CharacterId, ClanId, ZoneId};

use super::World;
use super::channels::ChannelNo;
use crate::instance::InstanceId;
use crate::social::{SocialInput, SocialUpdate};

impl<C: CharacterRepo + 'static> World<C> {
    /// The channels of `zone` where the companions of `character` play, best first: those of its party's
    /// members, then those of its clan's members, each in channel-number order. Whether a channel has a
    /// free seat is the pick's question ([`super::routing::Registry::pick`]).
    pub(super) fn companion_channels(
        &self,
        character: CharacterId,
        zone: ZoneId,
    ) -> Vec<ChannelNo> {
        let party: BTreeSet<ChannelNo> = self
            .parties
            .party_of(character)
            .into_iter()
            .flat_map(|party| &party.members)
            .filter(|member| member.character != character)
            .filter_map(|member| self.channel_in(member.character, zone))
            .collect();
        let clan: BTreeSet<ChannelNo> = match self.clan_hints.get(&character) {
            Some(clan) => self
                .in_game
                .values()
                .filter(|player| player.character != character)
                .filter(|player| self.clan_hints.get(&player.character) == Some(clan))
                .filter_map(|player| self.channel_of_instance(player.instance, zone))
                .collect(),
            None => BTreeSet::new(),
        };
        party.into_iter().chain(clan).collect()
    }

    /// The channel of `zone` where `character` plays; `None` when it plays elsewhere or not at all.
    fn channel_in(&self, character: CharacterId, zone: ZoneId) -> Option<ChannelNo> {
        let player = self
            .in_game
            .values()
            .find(|player| player.character == character)?;
        self.channel_of_instance(player.instance, zone)
    }

    /// The channel `instance` serves when it is one of `zone`.
    fn channel_of_instance(&self, instance: InstanceId, zone: ZoneId) -> Option<ChannelNo> {
        let key = self.registry.get(instance)?.key();
        (key.zone == zone).then_some(key.channel)
    }

    /// The clans' owner's roster when it has loaded: who is in which clan. It replaces what World knew.
    pub(super) fn set_clan_roster(&mut self, members: Vec<(CharacterId, ClanId)>) {
        tracing::info!(
            members = members.len(),
            "clan roster for the channel placement"
        );
        self.clan_hints = members.into_iter().collect();
    }

    /// Notes the clan that `input`, on its way to `to`, shows. The owner sends the projections of one task in
    /// order and World passes them in order, so the last one noted is the newest.
    pub(super) fn note_clan(&mut self, to: CharacterId, input: &SocialInput) {
        let SocialInput::Update(projection) = input else {
            return;
        };
        let SocialUpdate::Clan(tag) = projection.update() else {
            return;
        };
        match tag {
            Some(tag) => {
                self.clan_hints.insert(to, tag.id);
            }
            None => {
                self.clan_hints.remove(&to);
            }
        }
    }
}
