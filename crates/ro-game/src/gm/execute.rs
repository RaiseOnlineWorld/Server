//! Carrying a GM command out (spec 14, plan Task 29): [`execute`] goes through World to the
//! instance of the command's target ([`super::GmOrder`]) and maps its answer. A move into another
//! zone goes to the [`super::ZoneTransfer`] seam; a move into another channel of the same zone is
//! the GM's channel move ([`GmAction::ChannelMove`]): the channel change's transfer into the
//! destination's channel, arriving at the destination position, without the 30 s cooldown (the
//! GM's action, not the player's); it still needs a seat there ([`GmError::ChannelFull`]). Channel
//! changes and moves answer once World has answered them. The Phase 3 commands (plan Task 32) go
//! to their modules ([`super::spawn`], [`super::character`], [`super::items`]).

use super::{GmAction, GmCommand, GmError, GmOrder, GmOutcome, GmReply, ZoneTransfer};
use crate::instance::{InstanceHandle, InstanceInput};
use crate::world::channel_change::{ChannelChangeRefusal, channel_of_wire_zone};
use crate::world::{ChannelNo, PeerCharacter, WorldHandle};
use glam::Vec3;
use ro_util::{CharacterId, Clock, ZoneId};
use std::sync::Arc;
use tokio::sync::oneshot;

/// What [`execute`] needs: World, the zone transfer and whether development commands run.
#[derive(Clone)]
pub struct GmContext {
    /// World.
    pub world: WorldHandle,
    /// The zone transfer of a cross-zone teleport.
    pub transfer: Arc<dyn ZoneTransfer>,
    /// A development server: the development-only commands run.
    pub development: bool,
    /// Where World hands the banner of a global notice (every verified clan socket, the players
    /// in no instance included); `None` sends no banner (tests without side services).
    pub notices: Option<tokio::sync::mpsc::Sender<super::GmNotice>>,
    /// The server's clock.
    pub clock: Arc<dyn Clock>,
    /// Where each thing a GM did is written down (`ro-server`, `gm_audit.rs`); `None` writes nothing
    /// (tests of other things).
    pub audit: Option<tokio::sync::mpsc::Sender<super::GmAudit>>,
    /// The event service, for the bonus events of the panel (Phase 7 Task 5); `None` serves none (tests
    /// without events).
    pub events: Option<crate::world::event::service::EventDirectorHandle>,
}

impl GmContext {
    pub(super) fn unix_millis(&self) -> i64 {
        self.clock.unix_millis()
    }

    /// Hands `row` over to be written down; waits for room, never for the database.
    pub async fn note(&self, row: super::GmAudit) {
        let Some(audit) = self.audit.as_ref().filter(|_| row.account().is_some()) else {
            return;
        };
        if audit.send(row).await.is_err() {
            tracing::error!("GM: the audit is closed; an action is only in the log");
        }
    }
}

impl std::fmt::Debug for GmContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GmContext")
            .field("development", &self.development)
            .finish_non_exhaustive()
    }
}

/// Carries out `command` (spec 14): through World to the target's instance.
///
/// # Errors
/// [`GmError`]: a development command in production, a position or notice out of its bounds, the
/// target is not in the game or left, a move into another zone the zone transfer refuses, a channel
/// change or GM channel move World or the instance refuses ([`GmError::ChannelFull`],
/// [`GmError::ChannelChange`], [`GmError::TransferUnderWay`]), World or the instance gone.
pub async fn execute(ctx: &GmContext, command: GmCommand) -> Result<GmOutcome, GmError> {
    if command.development_only() && !ctx.development {
        return Err(GmError::DevelopmentOnly);
    }
    command.check()?;
    match command {
        GmCommand::Players => Ok(GmOutcome::Players(ctx.world.players().await?)),
        GmCommand::UserInfo { character } => ctx
            .world
            .playing_character(character)
            .await?
            .map(GmOutcome::UserInfo)
            .ok_or(GmError::NotInGame(character.0)),
        GmCommand::MoveToPosition {
            character,
            position,
        } => {
            let here = playing(ctx, character).await?;
            place(ctx, character, here.zone, position).await
        }
        GmCommand::Teleport {
            character,
            zone,
            position,
        } => {
            let here = playing(ctx, character).await?;
            match zone {
                Some(zone) if zone != here.zone => {
                    ctx.transfer.transfer(character, zone, position).await?;
                    Ok(GmOutcome::Accepted)
                }
                _ => {
                    let position = position.ok_or(GmError::NoPosition)?;
                    place(ctx, character, here.zone, position).await
                }
            }
        }
        GmCommand::Summon { character, to } => {
            let target = playing(ctx, to).await?;
            let mover = playing(ctx, character).await?;
            let GmReply::Located { position, .. } =
                order(ctx, to, GmAction::Locate { character: to }).await?
            else {
                return Err(GmError::Left(to.0));
            };
            move_into(ctx, &mover, &target, position).await
        }
        GmCommand::Notice {
            text,
            global,
            scope,
            top,
        } => {
            let instances = if global {
                ctx.world.instances().await?
            } else {
                let scope = scope.ok_or(GmError::NoScope)?;
                vec![
                    ctx.world
                        .instance_of(scope)
                        .await?
                        .ok_or(GmError::NotInGame(scope.0))?,
                ]
            };
            if global {
                // One banner for every verified clan socket, not the union of the instances'
                // players: a player in no instance gets it too.
                if let Some(tx) = &ctx.notices {
                    let banner = super::GmNotice {
                        to: super::GmNoticeScope::Everyone,
                        text: text.clone(),
                        top,
                        shout: None,
                    };
                    if tx.try_send(banner).is_err() {
                        tracing::warn!(
                            "GM: the notice queue is full or closed; the global banner is dropped"
                        );
                    }
                }
            }
            let mut players = 0;
            for handle in instances {
                // An instance that ended meanwhile has nobody to tell.
                if let Ok(GmReply::NoticeSent { players: n }) = send(
                    &handle,
                    GmAction::Notice {
                        text: text.clone(),
                        top,
                        banner: !global,
                    },
                )
                .await
                {
                    players += n;
                }
            }
            Ok(GmOutcome::NoticeSent { players })
        }
        GmCommand::Disconnect { character } => {
            order(ctx, character, GmAction::Disconnect { character })
                .await
                .map(|_| GmOutcome::Accepted)
        }
        GmCommand::Channel { character, channel } => {
            let zone = playing(ctx, character).await?.zone;
            let reply = order(
                ctx,
                character,
                GmAction::ChangeChannel { character, channel },
            )
            .await?;
            channel_outcome(reply, character, zone, channel)
        }
        GmCommand::SpeedLimitOverride {
            character,
            run_cm_s,
        } => order(
            ctx,
            character,
            GmAction::SpeedLimitOverride {
                character,
                run_cm_s,
            },
        )
        .await
        .map(|_| GmOutcome::Accepted),
        command => phase3(ctx, &command).await,
    }
}

/// Carries out a Phase 3 command (plan Task 32): its order goes to the instance of the character
/// it names. An item or gold change of a character that is not in the game is refused with
/// [`GmError::LogInFirst`]: only the instance of an online character changes items and gold.
async fn phase3(ctx: &GmContext, command: &GmCommand) -> Result<GmOutcome, GmError> {
    let Some((character, action)) = command.phase3_order() else {
        return Err(GmError::NotServed("this command has no instance order"));
    };
    let grant = matches!(action, GmAction::Grant { .. });
    let reply = match order(ctx, character, action).await {
        Err(GmError::NotInGame(id)) if grant => return Err(GmError::LogInFirst(id)),
        other => other?,
    };
    if let GmReply::IdentityPlan(plan) = reply {
        return identity(ctx, character, *plan).await;
    }
    phase3_outcome(reply, character)
}

/// The rest of a class, nation or race change (K163) once the character's instance planned it:
/// the database is written first, in one transaction (World's character repository); then the
/// instance applies the committed identity. A character that left meanwhile loads the new identity
/// from the database at its next entry: World orders the write with the account's zone admissions
/// (`world::identity`, re-review m-A), so an admission never plays the identity the write replaced;
/// a character between instances is therefore accepted.
async fn identity(
    ctx: &GmContext,
    character: CharacterId,
    plan: ro_db::IdentityChange,
) -> Result<GmOutcome, GmError> {
    let changed = ctx
        .world
        .change_identity(plan)
        .await?
        .map_err(|error| match error {
            ro_db::IdentityError::NoCounterpart(id) => {
                GmError::Refused(super::GmRefusal::NoCounterpart(id.0))
            }
            ro_db::IdentityError::LeadsAClan(id) => {
                GmError::Refused(super::GmRefusal::LeadsAClan(id.0))
            }
            ro_db::IdentityError::NotCreatable => GmError::Refused(super::GmRefusal::NotCreatable),
            ro_db::IdentityError::Db(error) => GmError::Unavailable(error.to_string()),
        })?;
    // The memberships ended in the change's transaction (K306 (4)): the clans' owner tells them as leaves.
    for left in &changed {
        if let Some(clan) = left.left_clan
            && !ctx.transfer.left_clan(left.character, clan)
        {
            tracing::warn!(
                character_id = left.character.0,
                clan_id = clan.0,
                "the clans were not told of a member that left with its nation; they keep it until their next start"
            );
        }
    }
    let Some(written) = changed.iter().find(|c| c.character == character) else {
        return Err(GmError::Unavailable(
            "the database did not change the character".to_owned(),
        ));
    };
    let identity = identity_of(written).ok_or_else(|| {
        GmError::Unavailable("the database holds an identity outside the enums".to_owned())
    })?;
    match order(
        ctx,
        character,
        GmAction::ApplyIdentity {
            character,
            identity,
        },
    )
    .await
    {
        Ok(_) | Err(GmError::NotInGame(_) | GmError::Left(_) | GmError::NoConnection(_)) => {
            Ok(GmOutcome::Accepted)
        }
        Err(other) => Err(other),
    }
}

/// The identity of a row the database wrote, in the catalog enums.
fn identity_of(written: &ro_db::CharacterIdentity) -> Option<super::Identity> {
    let byte = |v: i32| u8::try_from(v).ok();
    Some(super::Identity {
        nation: byte(written.nation).and_then(|v| ro_content::Nation::try_from(v).ok())?,
        race: byte(written.race).and_then(|v| ro_content::Race::try_from(v).ok())?,
        class: byte(written.class).and_then(|v| ro_content::PlayerClass::try_from(v).ok())?,
    })
}

/// The outcome of a Phase 3 order from the instance's answer.
fn phase3_outcome(reply: GmReply, character: CharacterId) -> Result<GmOutcome, GmError> {
    match reply {
        GmReply::Done => Ok(GmOutcome::Accepted),
        GmReply::Spawned { count } => Ok(GmOutcome::Spawned { count }),
        GmReply::Inspected(report) => Ok(GmOutcome::Inspected(report)),
        GmReply::Inventory(view) => Ok(GmOutcome::Inventory(view)),
        GmReply::Card(_) => Err(GmError::Unavailable("a card nobody asked for".to_owned())),
        GmReply::Refused(refusal) => Err(GmError::Refused(refusal)),
        GmReply::IdentityPlan(_) => Err(GmError::Unavailable(
            "an identity plan outside an identity change".to_owned(),
        )),
        GmReply::TransferUnderWay => Err(GmError::TransferUnderWay(character.0)),
        GmReply::NoConnection => Err(GmError::NoConnection(character.0)),
        GmReply::NotHere
        | GmReply::Located { .. }
        | GmReply::NoticeSent { .. }
        | GmReply::ChannelChangeRefused(_)
        | GmReply::TransferRefused { .. } => Err(GmError::Left(character.0)),
    }
}

/// Moves `mover` to `position` in the instance of `destination`: placed when it is the same
/// instance; the GM's channel move ([`GmAction::ChannelMove`], Task 28 fix round 1) into the
/// destination's channel when it is another channel of the same zone; the [`ZoneTransfer`] seam
/// when it is another zone.
pub(super) async fn move_into(
    ctx: &GmContext,
    mover: &PeerCharacter,
    destination: &PeerCharacter,
    position: Vec3,
) -> Result<GmOutcome, GmError> {
    let character = mover.character;
    if mover.instance == destination.instance {
        return place(ctx, character, mover.zone, position).await;
    }
    if mover.zone != destination.zone {
        ctx.transfer
            .transfer(character, destination.zone, Some(position))
            .await?;
        return Ok(GmOutcome::Accepted);
    }
    let channel = u32::try_from(destination.zone_number)
        .ok()
        .and_then(|wire| channel_of_wire_zone(destination.zone, wire))
        .ok_or(GmError::ChannelChange(ChannelChangeRefusal::UnknownChannel))?;
    let reply = order(
        ctx,
        character,
        GmAction::ChannelMove {
            character,
            channel,
            position,
        },
    )
    .await?;
    channel_outcome(reply, character, destination.zone, channel)
}

/// The outcome of a channel change or a GM channel move from the instance's answer, which comes
/// once World has answered the change.
pub(super) fn channel_outcome(
    reply: GmReply,
    character: CharacterId,
    zone: ZoneId,
    channel: ChannelNo,
) -> Result<GmOutcome, GmError> {
    match reply {
        GmReply::Done => Ok(GmOutcome::Accepted),
        GmReply::ChannelChangeRefused(ChannelChangeRefusal::Full) => Err(GmError::ChannelFull {
            zone: zone.0,
            channel: channel.get(),
        }),
        GmReply::ChannelChangeRefused(refusal) => Err(GmError::ChannelChange(refusal)),
        GmReply::TransferUnderWay => Err(GmError::TransferUnderWay(character.0)),
        GmReply::TransferRefused { reason } => Err(GmError::CrossZone {
            zone: zone.0,
            reason: reason.to_owned(),
        }),
        GmReply::NotHere
        | GmReply::NoConnection
        | GmReply::Located { .. }
        | GmReply::NoticeSent { .. }
        | GmReply::Spawned { .. }
        | GmReply::Inspected(_)
        | GmReply::Inventory(_)
        | GmReply::Card(_)
        | GmReply::Refused(_)
        | GmReply::IdentityPlan(_) => Err(GmError::Left(character.0)),
    }
}

/// The character's World view, or [`GmError::NotInGame`].
pub(super) async fn playing(
    ctx: &GmContext,
    character: CharacterId,
) -> Result<PeerCharacter, GmError> {
    ctx.world
        .playing_character(character)
        .await?
        .ok_or(GmError::NotInGame(character.0))
}

/// Places `character` at `position` in its own instance, in `zone`, the zone it plays in. The
/// instance refuses a dead character with the zone transfer's refusal (final re-review N-1
/// follow-up; guessed, registered: a GM does not move a dead player): "move into zone N refused:
/// the character is dead".
async fn place(
    ctx: &GmContext,
    character: CharacterId,
    zone: ZoneId,
    position: Vec3,
) -> Result<GmOutcome, GmError> {
    let reply = order(
        ctx,
        character,
        GmAction::Place {
            character,
            position,
        },
    )
    .await?;
    match reply {
        GmReply::Done => Ok(GmOutcome::Accepted),
        GmReply::TransferRefused { reason } => Err(GmError::CrossZone {
            zone: zone.0,
            reason: reason.to_owned(),
        }),
        GmReply::NotHere
        | GmReply::NoConnection
        | GmReply::Located { .. }
        | GmReply::NoticeSent { .. }
        | GmReply::ChannelChangeRefused(_)
        | GmReply::TransferUnderWay
        | GmReply::Spawned { .. }
        | GmReply::Inspected(_)
        | GmReply::Inventory(_)
        | GmReply::Card(_)
        | GmReply::Refused(_)
        | GmReply::IdentityPlan(_) => Err(GmError::Left(character.0)),
    }
}

/// Sends `action` to the instance of `character` and maps its answer.
pub(super) async fn order(
    ctx: &GmContext,
    character: CharacterId,
    action: GmAction,
) -> Result<GmReply, GmError> {
    let handle = ctx
        .world
        .instance_of(character)
        .await?
        .ok_or(GmError::NotInGame(character.0))?;
    match send(&handle, action).await? {
        GmReply::NotHere => Err(GmError::Left(character.0)),
        GmReply::NoConnection => Err(GmError::NoConnection(character.0)),
        reply => Ok(reply),
    }
}

pub(super) async fn send(handle: &InstanceHandle, action: GmAction) -> Result<GmReply, GmError> {
    let (reply, answer) = oneshot::channel();
    handle
        .tx
        .send(InstanceInput::Gm(Box::new(GmOrder { action, reply })))
        .await
        .map_err(|_| GmError::Unavailable("the instance has ended".to_owned()))?;
    answer
        .await
        .map_err(|_| GmError::Unavailable("the instance has ended".to_owned()))
}
