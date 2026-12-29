//! The friends and the party board ([`super::friend`], [`super::finder`]) together: how the instances reach
//! them, how they hear World ([`follow`]), and what a player's client says and hears beside the clan
//! socket.

use std::collections::HashSet;
use std::future::Future;

use ro_protocol::rpcs::social_system_component_c as component;
use ro_protocol::{FString, tcp};
use ro_util::CharacterId;
use tokio::sync::broadcast::error::RecvError;

use super::finder::FinderHandle;
use super::friend::FriendHandle;
use super::roster::{Card, Sighting};
use crate::party::{PartyMember, PartyView};
use crate::player::Player;
use crate::world::{WorldError, WorldHandle};

/// The id in `Client_CommandPm` for a player that does not play.
const NOT_ONLINE: i32 = -1;

/// The two services as an instance reaches them. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Companions {
    /// The friends.
    pub friends: FriendHandle,
    /// The party board.
    pub finder: FinderHandle,
}

impl Companions {
    /// Shows both a player's card, without waiting; `false` when one did not take it and it has to be
    /// shown again.
    #[must_use]
    pub fn card(&self, card: &Card) -> bool {
        // Both, also when the first one is full.
        let friends = self.friends.card(card.clone());
        let finder = self.finder.card(card.clone());
        friends && finder
    }
}

/// Passes World's words about who plays and about the parties on, in World's order, until World ends. It
/// listens from the call on, so call it before the first player can enter.
///
/// When it fell behind, it asks World for everything: what follows such a list in the channel is newer or
/// the same, so the end is right again.
pub fn follow(
    world: WorldHandle,
    companions: Companions,
) -> impl Future<Output = ()> + Send + 'static {
    let mut presence = world.subscribe_presence();
    let mut parties = world.subscribe_party();
    async move {
        loop {
            tokio::select! {
                update = presence.recv() => match update {
                    Ok(update) => {
                        let sighting = Sighting::from(&update);
                        companions.friends.sighting(sighting.clone()).await;
                        companions.finder.sighting(sighting).await;
                    }
                    Err(RecvError::Lagged(lost)) => {
                        tracing::warn!(lost, "presence updates lost: everybody is asked for");
                        let Ok(players) = world.players().await else {
                            break;
                        };
                        let sighting = Sighting::from(players.as_slice());
                        companions.friends.sighting(sighting.clone()).await;
                        companions.finder.sighting(sighting).await;
                    }
                    Err(RecvError::Closed) => break,
                },
                update = parties.recv() => match update {
                    Ok(update) => companions.finder.party(update).await,
                    Err(RecvError::Lagged(lost)) => {
                        tracing::warn!(lost, "party updates lost: every party is asked for");
                        let Ok(views) = every_party(&world).await else {
                            break;
                        };
                        companions.finder.all_parties(views).await;
                    }
                    Err(RecvError::Closed) => break,
                },
            }
        }
        tracing::info!("friends and party board follow World no longer");
    }
}

/// Every party with a member that plays, each once.
async fn every_party(world: &WorldHandle) -> Result<Vec<PartyView>, WorldError> {
    let mut seen: HashSet<CharacterId> = HashSet::new();
    let mut views = Vec::new();
    for player in world.players().await? {
        if seen.contains(&player.character) {
            continue;
        }
        if let Some(view) = world.party_of(player.character).await? {
            seen.extend(view.members.iter().map(|member| member.character));
            views.push(view);
        }
    }
    Ok(views)
}

/// Who a player wants to whisper to (`Server_isOnline`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhisperTo {
    /// The id its client knows.
    pub id: i32,
    /// The name it typed or clicked.
    pub name: String,
    /// The text after the name, which its client puts into the window.
    pub text: String,
}

/// What a client asks beside the clan socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompanionRpc {
    /// `Server_SeekPartyCanYouAddMeRequest`: the leader with this id is to be asked.
    AskLeader(i32),
    /// `ServerChangeSeekParty`: what the client thinks its state on the board is.
    Seeking(u8),
    /// `Server_SetStatus`: the player shows itself as away, or not any more.
    Away(bool),
    /// `Server_isOnline`: opens the window of a whisper, if that player plays.
    Whisper(Box<WhisperTo>),
}

/// What an instance writes on the player's `SocialSystemComponent`.
#[derive(Debug, Clone, PartialEq)]
pub enum CompanionCall {
    /// `Client_SeekPartyCanYouAddMeRequest`: a player wants to join.
    Asks(Box<component::ClientSeekPartyCanYouAddMeRequestParams>),
    /// The replicated `IsAway`, which the client reads back to switch it off.
    Away(bool),
    /// `Client_CommandPm`: opens the window of a whisper, or says that the player is not online.
    Whisper(Box<component::ClientCommandPmParams>),
}

impl CompanionCall {
    /// The answer to [`CompanionRpc::Whisper`]: the window of `card` with `text` in it. Without a card the
    /// client writes that the player `name` is not online (an id not above -1). The nation flag and the
    /// verify rank are what the official body always sends.
    pub(crate) fn whisper(card: Option<&Card>, name: &str, text: &str) -> Self {
        let known = card.and_then(|card| {
            let id = PartyMember::wire_id(card.character).ok()?;
            Some((id, card.name.as_str()))
        });
        let (id, name) = known.unwrap_or((NOT_ONLINE, name));
        Self::Whisper(Box::new(component::ClientCommandPmParams {
            id: Some(id),
            player_name: Some(FString::new(name)),
            is_nation: false,
            message: Some(FString::new(text)),
            verify_rank: Some(0),
        }))
    }

    /// The question of the player of `card`; `None` for a card no client could have shown.
    pub(crate) fn asks(card: &Card) -> Option<Self> {
        Some(Self::Asks(Box::new(
            component::ClientSeekPartyCanYouAddMeRequestParams {
                player_id: Some(PartyMember::wire_id(card.character).ok()?),
                player_name: Some(FString::new(&card.name)),
                player_clan_name: Some(FString::new(&card.clan_name)),
                player_level: Some(card.level),
                player_class: Some(card.class.try_into().ok()?),
                player_nation: Some(card.nation.try_into().ok()?),
            },
        )))
    }
}

impl Player {
    /// s2c 0x27/0x30: whether the player has an entry on the party board, for every client that knows its
    /// actor.
    pub fn party_seeking(&self) -> tcp::PartySeekingSet {
        tcp::PartySeekingSet {
            actor_id: self.actor_id.get(),
            is_party_seeking: u8::from(self.seeking),
        }
    }
}

/// `Client_GetServerList(serverList)`: the servers the player can go to, the answer of `Server_GetServerList`.
/// **Nothing sends it:** no Blueprint of the client calls the request or shows the answer, so the request is refused
/// by name (Phase 6 Task 18, `docs/phase-6/re-clan.md`, "`teleport-event`: the shared PvP server"); the gate asks
/// over the clan socket instead. A server that shares no PvP zones with others has none to list, as the clan socket's
/// `global-server` answer has none, so the list is empty and no address is written. An empty array goes on the wire as
/// an absent parameter (the engine leaves a default parameter out, so the client reads it back as `None`): the empty
/// list is `None` here.
pub fn server_list() -> component::ClientGetServerListParams {
    component::ClientGetServerListParams { server_list: None }
}
