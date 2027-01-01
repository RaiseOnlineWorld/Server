//! What the chat service asks of the game ([`ro_social::ChatDirectory`]): who plays behind a socket's
//! address, who sees a speaker, who is in its party, clan and alliance (Phase 2 Task 18, Phase 6 Task 5).
//! Every answer comes from World, an instance or the clans' owner at the moment it is asked for; nothing is
//! kept here.
//!
//! **Without [`PeerChatDirectory::with_groups`]** no clans' owner runs: nobody is in a group, and every
//! player counts as without a clan.

use std::collections::BTreeSet;

use futures::future::BoxFuture;
use ro_game::instance::{InstanceInput, ObserversOf};
use ro_game::moderation::punishment::Forbidden;
use ro_game::social::{GroupScope, GroupSource, Groups, SocialInput};
use ro_game::world::{PeerCharacter, WorldHandle};
use ro_protocol::facts;
use ro_social::{ChatDirectory, ChatGroup, ChatHandshake, ChatIdentity, ChatScope, IdentityKey};
use ro_util::{CharacterId, ClanId};
use tokio::sync::{oneshot, watch};

use crate::logging::subsystem;

/// The chat's view of the game.
#[derive(Debug, Clone)]
pub struct PeerChatDirectory {
    world: WorldHandle,
    groups: Option<Groups>,
    identity_key: Option<IdentityKey>,
    /// The instances whose lines of the place go without a name (P11-100: the castle war's room,
    /// [`crate::nameless_chat`]).
    nameless: watch::Receiver<BTreeSet<u32>>,
}

impl PeerChatDirectory {
    /// A directory over `world`. With `identity_key` a socket is bound by the client's identity token, else
    /// by its address (K128).
    pub fn new(world: WorldHandle, identity_key: Option<IdentityKey>) -> Self {
        Self {
            world,
            groups: None,
            identity_key,
            // Nobody sends: no instance is nameless.
            nameless: watch::channel(BTreeSet::new()).1,
        }
    }

    /// The same with the nameless instances `nameless` keeps (P11-100, [`crate::nameless_chat`]).
    #[must_use]
    pub fn with_nameless(self, nameless: watch::Receiver<BTreeSet<u32>>) -> Self {
        Self { nameless, ..self }
    }

    /// The same with the parties, clans and alliances.
    #[must_use]
    pub fn with_groups(self, groups: Groups) -> Self {
        Self {
            groups: Some(groups),
            ..self
        }
    }
}

/// The chat identity of a player World found. `isGM` is the full GM authority
/// (`tcp.authority.client_gm_value`, R-08); a player without a clan has the id `tcp.player.id_none`.
pub fn chat_identity(player: &PeerCharacter, clan: Option<ClanId>) -> ChatIdentity {
    ChatIdentity {
        account: player.account.0,
        character: player.character.0,
        name: player.name.clone(),
        nation: player.nation,
        is_gm: i64::from(player.authority) == facts::TCP_AUTHORITY_CLIENT_GM_VALUE,
        zone_number: player.zone_number,
        instance: player.instance.0,
        clan_id: clan.map_or(facts::TCP_PLAYER_ID_NONE, |clan| i64::from(clan.0)),
        // World has no record of a zone or channel change that has started and is not completed.
        transfer_to: None,
    }
}

/// `player` with its clan. A player whose clan is not known now is no candidate: with a wrong clan it could
/// make a housemate the only one left.
async fn identity_of(groups: Option<&Groups>, player: &PeerCharacter) -> Option<ChatIdentity> {
    let clan = match groups {
        None => None,
        Some(groups) => groups
            .clan_of(player.character)
            .await
            .inspect_err(|error| {
                tracing::warn!(
                    target: subsystem::SOCIAL,
                    character_id = player.character.0,
                    %error,
                    "clan of a chat identity not known"
                );
            })
            .ok()?,
    };
    Some(chat_identity(player, clan))
}

impl ChatDirectory for PeerChatDirectory {
    fn candidates(
        &self,
        handshake: &ChatHandshake,
    ) -> BoxFuture<'static, Option<Vec<ChatIdentity>>> {
        let Self { world, groups, .. } = self.clone();
        let peer = handshake.peer().ip();
        Box::pin(async move {
            let players = match world.peer_characters(peer).await {
                Ok(players) => players,
                Err(error) => {
                    tracing::warn!(target: subsystem::SOCIAL, %error, "chat identity lookup failed");
                    return None;
                }
            };
            let mut found = Vec::with_capacity(players.len());
            for player in &players {
                // One unknown clan leaves the whole question open.
                found.push(identity_of(groups.as_ref(), player).await?);
            }
            Some(found)
        })
    }

    fn character_identity(&self, character: i64) -> BoxFuture<'static, Option<ChatIdentity>> {
        let Self { world, groups, .. } = self.clone();
        Box::pin(async move {
            match world.playing_character(CharacterId(character)).await {
                Ok(player) => identity_of(groups.as_ref(), &player?).await,
                Err(error) => {
                    tracing::warn!(target: subsystem::SOCIAL, %error, "chat identity lookup failed");
                    None
                }
            }
        })
    }

    fn in_range(&self, character: i64) -> BoxFuture<'static, Option<Vec<i64>>> {
        let world = self.world.clone();
        Box::pin(async move {
            // The character's instance answers from its observer index in its apply phase; the
            // chat task bounds the whole ask with its timeout.
            let handle = world
                .instance_of(CharacterId(character))
                .await
                .ok()
                .flatten()?;
            let (reply, answer) = oneshot::channel();
            let ask = ObserversOf {
                character: CharacterId(character),
                reply,
            };
            handle
                .tx
                .send(InstanceInput::ObserversOf(Box::new(ask)))
                .await
                .ok()?;
            let seen_by = answer.await.ok()??;
            Some(seen_by.into_iter().map(|c| c.0).collect())
        })
    }

    fn group(&self, character: i64, scope: ChatScope) -> BoxFuture<'static, Option<ChatGroup>> {
        let Some(groups) = &self.groups else {
            return Box::pin(std::future::ready(None));
        };
        let scope = match scope {
            ChatScope::Party => GroupScope::Party,
            ChatScope::Clan => GroupScope::Clan,
            ChatScope::Alliance => GroupScope::Alliance,
        };
        let ask = groups.group(CharacterId(character), scope);
        Box::pin(async move {
            let group = ask.await?;
            Some(ChatGroup {
                id: i64::from(group.id),
                members: group.members.iter().map(|member| member.0).collect(),
            })
        })
    }

    fn tell_not_online(&self, character: i64) {
        self.world
            .try_social(CharacterId(character), None, SocialInput::NotOnline);
    }

    fn tell_muted(&self, character: i64, is_whisper: bool) {
        let what = if is_whisper {
            Forbidden::Whisper
        } else {
            Forbidden::Speech
        };
        self.world
            .try_social(CharacterId(character), None, SocialInput::Forbidden(what));
    }

    fn identity_key(&self) -> Option<&IdentityKey> {
        self.identity_key.as_ref()
    }

    fn is_nameless(&self, instance: u32) -> bool {
        self.nameless.borrow().contains(&instance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_game::instance::InstanceId;
    use ro_util::{AccountId, ZoneId};

    #[test]
    fn the_chat_identity_takes_worlds_view_of_the_player() {
        // Phase 2 Task 18: isGM is the full GM authority 0, the clan id is the "none" id -1 without a
        // clan, the zone number is the channel's wire zone number.
        let player = PeerCharacter {
            account: AccountId(3),
            authority: 0,
            character: CharacterId(7),
            name: "Dabrin".to_owned(),
            nation: 2,
            instance: InstanceId(4),
            zone: ZoneId(7000),
            zone_number: 7001,
        };
        let expected = ChatIdentity {
            account: 3,
            character: 7,
            name: "Dabrin".to_owned(),
            nation: 2,
            is_gm: true,
            zone_number: 7001,
            instance: 4,
            clan_id: -1,
            transfer_to: None,
        };
        assert_eq!(chat_identity(&player, None), expected);
        let in_clan = ChatIdentity {
            clan_id: 12,
            ..expected
        };
        assert_eq!(chat_identity(&player, Some(ClanId(12))), in_clan);
        let player = PeerCharacter {
            authority: 1,
            ..player
        };
        assert!(!chat_identity(&player, None).is_gm);
    }
}
