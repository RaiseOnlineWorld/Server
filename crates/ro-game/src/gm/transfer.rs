//! The zone transfer a GM's move into another zone needs (Phase 2 Task 29's seam, Task 27): the
//! server's is World's zone transfer ([`WorldTransfers`], the one a gate into another zone starts);
//! [`NoZoneTransfer`] refuses every such move (test support). A move into another channel of the
//! same zone (a summon, a go-to, a position update; Task 28 fix round 1, guessed and registered)
//! is the GM's channel move ([`GmAction::ChannelMove`]), not this seam.

use super::execute::send;
use super::{GmAction, GmError, GmReply};
use crate::social::ClanCommand;
use crate::world::{TransferPort, WorldTransfers};
use glam::Vec3;
use ro_util::{CharacterId, ClanId, ZoneId};
use std::future::Future;
use std::pin::Pin;

/// The transfer a move into another zone needs (Task 27, [`WorldTransfers`]). Another channel of
/// the same zone is the GM's channel move ([`GmAction::ChannelMove`], Task 28 fix round 1), not
/// this seam.
pub trait ZoneTransfer: Send + Sync {
    /// Moves `character` into `zone` at `position` (a spot drawn among the zone's town points of the
    /// character's nation when `None`, K122 G2).
    fn transfer(
        &self,
        character: CharacterId,
        zone: ZoneId,
        position: Option<Vec3>,
    ) -> Pin<Box<dyn Future<Output = Result<(), GmError>> + Send>>;

    /// The clans' owner hears that `character` left `clan` with a GM's nation change the database already wrote
    /// (K306 (4)). `false`: it was not told (no clans run here, or their queue is full or closed).
    fn left_clan(&self, character: CharacterId, clan: ClanId) -> bool {
        let _ = (character, clan);
        false
    }
}

/// A [`ZoneTransfer`] that refuses every move into another instance (tests and tools without World's
/// transfers).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoZoneTransfer;

impl ZoneTransfer for NoZoneTransfer {
    fn transfer(
        &self,
        _character: CharacterId,
        zone: ZoneId,
        _position: Option<Vec3>,
    ) -> Pin<Box<dyn Future<Output = Result<(), GmError>> + Send>> {
        Box::pin(async move {
            Err(GmError::CrossZone {
                zone: zone.0,
                reason: "this server has no zone transfer (test support)".to_owned(),
            })
        })
    }
}

/// The server's [`ZoneTransfer`] (Task 29's seam, Task 27 fix round 2): World's zone transfer, the
/// one a gate into another zone starts.
///
/// A zone this server does not serve is refused at once. Otherwise World names the character's
/// instance, which is ordered ([`GmAction::Transfer`]) to start the transfer, arriving at `position`
/// or at a spot among the zone's town points of the character's nation; the answer is `Ok` once the
/// instance has queued it. The instance refuses this instance's own zone (another channel of it is
/// Task 28's channel change), a transfer already under way and a zone without a town point of the
/// nation. World's own checks (an open channel with a seat, a live session, an address) come with
/// its answer to the instance, as for a gate: a refusal reaches the player as s2c 0x38 Err-11, and
/// the GM's command stays accepted, not completed (plan T29-3).
impl ZoneTransfer for WorldTransfers {
    fn transfer(
        &self,
        character: CharacterId,
        zone: ZoneId,
        position: Option<Vec3>,
    ) -> Pin<Box<dyn Future<Output = Result<(), GmError>> + Send>> {
        let served = self.serves(zone);
        let world = self.world().clone();
        Box::pin(async move {
            if !served {
                return Err(GmError::CrossZone {
                    zone: zone.0,
                    reason: "the zone is not served here".to_owned(),
                });
            }
            let handle = world
                .instance_of(character)
                .await?
                .ok_or(GmError::NotInGame(character.0))?;
            let action = GmAction::Transfer {
                character,
                zone,
                position,
            };
            match send(&handle, action).await? {
                GmReply::Done => Ok(()),
                GmReply::NoConnection => Err(GmError::NoConnection(character.0)),
                GmReply::TransferRefused { reason } => Err(GmError::CrossZone {
                    zone: zone.0,
                    reason: reason.to_owned(),
                }),
                GmReply::TransferUnderWay => Err(GmError::TransferUnderWay(character.0)),
                GmReply::NotHere
                | GmReply::Located { .. }
                | GmReply::NoticeSent { .. }
                | GmReply::ChannelChangeRefused(_)
                | GmReply::Spawned { .. }
                | GmReply::Inspected(_)
                | GmReply::Inventory(_)
                | GmReply::Refused(_)
                | GmReply::IdentityPlan(_)
                | GmReply::Card(_) => Err(GmError::Left(character.0)),
            }
        })
    }

    fn left_clan(&self, character: CharacterId, clan: ClanId) -> bool {
        self.social().is_some_and(|ports| {
            ports
                .clan
                .send_unheard(character, ClanCommand::LeftWithNation(clan))
        })
    }
}
