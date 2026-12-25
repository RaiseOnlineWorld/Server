//! Who is in the party, the clan or the alliance of a player **now** (Phase 6 Task 5): asked of the owners
//! for each chat line and each shown item, never kept. World owns the parties, the clans' owner the clans
//! and alliances; both answer from memory. Whoever was removed before the answer is not in it.

use std::fmt::Debug;
use std::future::Future;
use std::pin::Pin;

use ro_util::{CharacterId, ClanId};

use super::{ClanAnswer, ClanCommand, ClanHandle, SocialRefusal};
use crate::world::WorldHandle;

/// The groups a line goes to, wherever the members play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupScope {
    /// The party.
    Party,
    /// The clan.
    Clan,
    /// The clan and its ally.
    Alliance,
}

/// A group with its members.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// The id of the party, of the clan, or of the clan that leads the alliance.
    pub id: i32,
    /// The members, who asked among them.
    pub members: Vec<CharacterId>,
}

/// An answer under way.
pub type Asking<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// Knows the groups.
pub trait GroupSource: Send + Sync + Debug {
    /// The group of `member`; `None` when it is in none, or the owner does not answer.
    fn group(&self, member: CharacterId, scope: GroupScope) -> Asking<Option<Group>>;
}

/// The groups as World and the clans' owner know them.
#[derive(Debug, Clone)]
pub struct Groups {
    world: WorldHandle,
    clans: ClanHandle,
}

impl Groups {
    /// The parties of `world` and the clans of `clans`.
    pub fn new(world: WorldHandle, clans: ClanHandle) -> Self {
        Self { world, clans }
    }

    /// The clan of `member`; `None` without one.
    ///
    /// # Errors
    /// The clans' owner does not answer: whether it has a clan is not known.
    pub async fn clan_of(&self, member: CharacterId) -> Result<Option<ClanId>, SocialRefusal> {
        let clan = hearers(&self.clans, member, false).await?;
        Ok(clan.map(|group| ClanId(group.id)))
    }
}

async fn hearers(
    clans: &ClanHandle,
    member: CharacterId,
    with_ally: bool,
) -> Result<Option<Group>, SocialRefusal> {
    match clans
        .ask(member, ClanCommand::Hearers { with_ally })
        .await?
    {
        ClanAnswer::Hearers(group) => Ok(group),
        other => {
            tracing::error!(?other, "the clans' owner answered another question");
            Err(SocialRefusal::Invalid)
        }
    }
}

impl GroupSource for Groups {
    fn group(&self, member: CharacterId, scope: GroupScope) -> Asking<Option<Group>> {
        let Self { world, clans } = self.clone();
        Box::pin(async move {
            let with_ally = match scope {
                GroupScope::Party => {
                    let party = world.party_of(member).await;
                    return party
                        .inspect_err(|error| tracing::warn!(%error, "party lookup failed"))
                        .ok()
                        .flatten()
                        .map(|party| Group {
                            id: party.id.0,
                            members: party.members.iter().map(|m| m.character).collect(),
                        });
                }
                GroupScope::Clan => false,
                GroupScope::Alliance => true,
            };
            hearers(&clans, member, with_ally)
                .await
                .inspect_err(|error| tracing::warn!(%error, "clan lookup failed"))
                .ok()
                .flatten()
        })
    }
}
