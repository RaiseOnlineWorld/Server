//! The parties of World ([`crate::party`]) for the dungeon desk: who is in one, the invite of a member that
//! came back, and every change of one.

use ro_util::CharacterId;
use tokio::sync::broadcast::error::RecvError;

use super::group::{Group, GroupChange, GroupFuture, Groups};
use super::port::{DungeonDesk, DungeonRequest};
use crate::party::{PartyCause, PartyCommand, PartyEnd, PartyId, PartyUpdate};
use crate::world::WorldHandle;

/// [`Groups`] over World.
#[derive(Debug, Clone)]
pub struct WorldParties(pub WorldHandle);

impl Groups for WorldParties {
    fn of(&self, character: CharacterId) -> GroupFuture<'_, Option<Group>> {
        Box::pin(async move {
            // World is gone: the server stops.
            let view = self.0.party_of(character).await.ok()??;
            Some(Group {
                id: view.id.0,
                leader: view.leader,
                members: view.members.iter().map(|m| m.character).collect(),
            })
        })
    }

    fn invite(&self, group: i32, character: CharacterId) -> GroupFuture<'_, bool> {
        Box::pin(async move {
            let Ok(Some(view)) = self.0.party(PartyId(group)).await else {
                return false;
            };
            let Some(leader) = view.member(view.leader).cloned() else {
                return false;
            };
            let invite = PartyCommand::Invite {
                to: character,
                mixed_nations: false,
            };
            matches!(self.0.party_command(leader, invite).await, Ok(Ok(())))
        })
    }
}

/// The change of a party as the desk sees it; `None` for one no dungeon cares about.
pub fn change_of(update: &PartyUpdate) -> Option<GroupChange> {
    match update {
        PartyUpdate::Changed { view, cause, who } => {
            let (group, who) = (view.id.0, *who);
            match cause {
                PartyCause::Joined => Some(GroupChange::Joined { group, who }),
                PartyCause::Left | PartyCause::Kicked => Some(GroupChange::Left { group, who }),
                PartyCause::Lost => Some(GroupChange::Lost { group, who }),
                PartyCause::Promoted | PartyCause::Refreshed | PartyCause::Moved => None,
            }
        }
        PartyUpdate::Ended {
            id,
            members,
            end: PartyEnd::Disbanded,
        } => Some(GroupChange::Disbanded {
            group: id.0,
            members: members.clone(),
        }),
        // Who left was reported by the change just before; who is left stays inside.
        PartyUpdate::Ended {
            end: PartyEnd::TooFew,
            ..
        }
        | PartyUpdate::Invited { .. }
        | PartyUpdate::Declined { .. } => None,
    }
}

/// Tells the desk every change of a party until World or the desk is gone.
pub fn spawn_party_watch(world: &WorldHandle, desk: DungeonDesk) -> tokio::task::JoinHandle<()> {
    let mut updates = world.subscribe_party();
    tokio::spawn(async move {
        loop {
            let update = match updates.recv().await {
                Ok(update) => update,
                Err(RecvError::Lagged(lost)) => {
                    tracing::warn!(
                        lost,
                        "dungeon desk missed party changes: who left a party may stay in its dungeon"
                    );
                    continue;
                }
                Err(RecvError::Closed) => return,
            };
            if let Some(change) = change_of(&update)
                && desk.send(DungeonRequest::Group(change)).await.is_err()
            {
                return;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::party::PartyView;

    #[test]
    fn a_dungeon_hears_of_who_comes_and_goes_only() {
        let (group, who) = (4, CharacterId(9));
        let changed = |cause| {
            change_of(&PartyUpdate::Changed {
                view: PartyView {
                    id: PartyId(group),
                    leader: CharacterId(1),
                    members: Vec::new(),
                    version: 1,
                },
                cause,
                who,
            })
        };
        assert_eq!(
            changed(PartyCause::Joined),
            Some(GroupChange::Joined { group, who })
        );
        for cause in [PartyCause::Left, PartyCause::Kicked] {
            assert_eq!(changed(cause), Some(GroupChange::Left { group, who }));
        }
        assert_eq!(
            changed(PartyCause::Lost),
            Some(GroupChange::Lost { group, who })
        );
        for cause in [
            PartyCause::Promoted,
            PartyCause::Refreshed,
            PartyCause::Moved,
        ] {
            assert_eq!(changed(cause), None);
        }
        let ended = |end| {
            change_of(&PartyUpdate::Ended {
                id: PartyId(group),
                members: vec![who],
                end,
            })
        };
        assert_eq!(ended(PartyEnd::TooFew), None);
        assert_eq!(
            ended(PartyEnd::Disbanded),
            Some(GroupChange::Disbanded {
                group,
                members: vec![who]
            })
        );
    }
}
