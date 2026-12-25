//! The GM panel's calls World carries out (Phase 2 Task 29, plan Task 32): a call whose target is
//! named (not an actor the GM sees) is handed to World by the GM's instance
//! (`Instance::set_gm_forward`) and becomes the same [`GmCommand`] the admin API builds, carried
//! out by [`super::execute`] (one path for both carriers). The answer the GM's client hears is
//! sent to the GM's instance as a [`GmAction::Tell`].

use super::command::check_position;
use super::execute::{move_into, order, playing};
use super::{GmAction, GmClientCall, GmCommand, GmContext, GmError, GmOutcome, execute};
use ro_util::CharacterId;

/// A GM panel call whose target is not in the GM's instance: the instance hands it to World
/// (`Instance::set_gm_forward`), where [`execute_call`] carries it out by name.
#[derive(Debug, Clone, PartialEq)]
pub struct GmForward {
    /// The GM who sent it.
    pub gm: CharacterId,
    /// The call.
    pub call: super::GmCall,
}

/// Carries out a forwarded GM panel call ([`GmForward`]) through World: its target is named, so
/// World resolves the name first. A call the instance serves itself (the GM mode, a notice to its
/// own instance, the user info, an unserved call) changes nothing here.
///
/// - `Server_GmTeleport`: `isSummon` brings the named player to the GM, otherwise the GM goes to
///   it (guessed from the name, registered); between two zones it goes to the transfer seam,
///   between two channels of one zone it is the GM's channel move (Task 28 fix round 1).
/// - `Server_GmUpdateUserPositionByValue`: the position is read in the **GM's** zone and channel
///   (guessed, registered): a target in another zone goes to the transfer seam, one on another
///   channel of the GM's zone to the GM's channel move, never to those coordinates of its own
///   instance (review M-2).
/// - `Server_GmNoticeGlobal`: written as from the server (no sender, registered), as the admin
///   API's notice: the GM's actor is known only in its own instance.
/// - Phase 3 (plan Task 32): `Server_GmKillPlayer`, `Server_GmChangeLevel`, `…Class`, `…Nation`,
///   `…Race`, `Server_GmResetPlayerStatSkill`, `Server_UpdateForceDamageGMEvent`,
///   `Server_GmGiveRewardItem` and `Server_GmGetUserInventory` become the admin API's commands of
///   the same name; the GM's client then hears `Client_GMForceDamageEvent` or
///   `Client_OutputInventoryDetails` ([`GmAction::Tell`]). The spawns and the kills of an actor
///   the GM sees are its own instance's (nothing here).
///
/// - Phase 5 Task 17: `Server_GmQuestOperation` becomes [`GmCommand::Quests`].
///
/// # Errors
/// As [`execute`]; [`GmError::UnknownName`] when no player of that name plays.
pub async fn execute_call(ctx: &GmContext, forward: GmForward) -> Result<GmOutcome, GmError> {
    use super::GmCall;
    forward.call.check()?;
    let named = |name: String| async move {
        ctx.world
            .playing_by_name(&name)
            .await?
            .map(|p| p.character)
            .ok_or(GmError::UnknownName(name))
    };
    let command = match forward.call {
        GmCall::Teleport { name, summon } => {
            let other = named(name).await?;
            if summon {
                GmCommand::Summon {
                    character: other,
                    to: forward.gm,
                }
            } else {
                GmCommand::Summon {
                    character: forward.gm,
                    to: other,
                }
            }
        }
        GmCall::UpdatePosition { name, position } => {
            check_position(position)?;
            let character = named(name).await?;
            let gm = playing(ctx, forward.gm).await?;
            let target = playing(ctx, character).await?;
            // The position is read in the GM's zone and channel (guessed, registered): the target
            // moves into the GM's instance (fix round 1).
            return move_into(ctx, &target, &gm, position).await;
        }
        GmCall::Disconnect { name } => GmCommand::Disconnect {
            character: named(name).await?,
        },
        GmCall::Notice { text, global, top } => GmCommand::Notice {
            text,
            global,
            scope: Some(forward.gm),
            top,
        },
        GmCall::KillPlayer { name } => GmCommand::KillPlayer {
            character: named(name).await?,
        },
        GmCall::ChangeLevel { name, level } => GmCommand::SetLevel {
            character: named(name).await?,
            level: i32::from(level),
        },
        GmCall::ChangeClass { name, class } => GmCommand::SetClass {
            class: super::character::class(class)?,
            character: named(name).await?,
        },
        GmCall::ChangeNation { name, nation } => GmCommand::SetNation {
            character: named(name).await?,
            nation,
        },
        GmCall::ChangeRace { name, race } => GmCommand::SetRace {
            race: super::character::race(race)?,
            character: named(name).await?,
        },
        GmCall::ResetStatSkill { name, stats } => GmCommand::ResetStatSkill {
            character: named(name).await?,
            stats,
        },
        GmCall::GiveItem {
            name, item, count, ..
        } => GmCommand::GiveItem {
            count: u32::try_from(count).map_err(|_| GmError::OutOfRange("count"))?,
            item: ro_util::ItemId(item),
            character: named(name).await?,
        },
        GmCall::QuestOperation { name, operation } => GmCommand::Quests {
            order: super::QuestOrder::of(operation)?,
            character: named(name).await?,
        },
        GmCall::ForceDamage { name, damage } => {
            let command = GmCommand::ForceDamage {
                character: named(name.clone()).await?,
                damage,
            };
            resolved(forward.gm, &command);
            let outcome = execute(ctx, command).await?;
            let call =
                GmClientCall::ForceDamage(super::character::force_damage_event(&name, damage));
            tell(ctx, forward.gm, call).await;
            return Ok(outcome);
        }
        GmCall::GetUserInventory { name } => {
            let command = GmCommand::UserInventory {
                character: named(name).await?,
            };
            resolved(forward.gm, &command);
            let outcome = execute(ctx, command).await?;
            if let GmOutcome::Inventory(view) = &outcome {
                let call = GmClientCall::InventoryDetails(Box::new(view.details.clone()));
                tell(ctx, forward.gm, call).await;
            }
            return Ok(outcome);
        }
        GmCall::GetUserInfo { .. }
        | GmCall::ChangeGmMode(_)
        | GmCall::Unserved(_)
        | GmCall::SpawnMonster { .. }
        | GmCall::KillTarget { .. }
        | GmCall::CommandNpcKill { .. } => {
            return Ok(GmOutcome::Accepted);
        }
    };
    resolved(forward.gm, &command);
    execute(ctx, command).await
}

/// The line of a forwarded call once its target was resolved: ids only, never the name the GM
/// typed (review m-1, K125, R-SEC-1).
fn resolved(gm: CharacterId, command: &GmCommand) {
    tracing::info!(
        gm_character_id = gm.0,
        command = command.name(),
        target_character_id = command.target().map(|c| c.0),
        "GM: panel call resolved"
    );
}

/// Sends the answer `call` to the GM `gm`'s client through its instance; a GM that left gets
/// nothing (logged).
async fn tell(ctx: &GmContext, gm: CharacterId, call: GmClientCall) {
    let rpc = call.name();
    let action = GmAction::Tell {
        character: gm,
        call,
    };
    if let Err(why) = order(ctx, gm, action).await {
        tracing::info!(
            gm_character_id = gm.0,
            rpc,
            %why,
            "GM: the answer did not reach the GM"
        );
    }
}
