//! The GM panel's calls World carries out (Phase 2 Task 29, plan Task 32): a call whose target is
//! named (not an actor the GM sees) is handed to World by the GM's instance
//! (`Instance::set_gm_forward`) and becomes the same [`GmCommand`] the admin API builds, carried
//! out by [`super::execute`] (one path for both carriers). The answer the GM's client hears is
//! sent to the GM's instance as a [`GmAction::Tell`].

use super::command::check_position;
use super::execute::{move_into, order, playing};
use super::server_command::{self, Typed};
use super::{
    GmAction, GmClientCall, GmCommand, GmContext, GmError, GmOutcome, GmRefusal, GmReply, execute,
    info,
};
use crate::event::bonus::{BonusCommand, BonusRefusal};
use crate::world::PeerCharacter;
use crate::world::event::director::RunScope;
use crate::world::event::service::EventCommandError;
use ro_util::CharacterId;

/// What `/whisper` answers about a player that does not play: the text the client's own whisper body
/// writes then (`docs/phase-4/RE-live-queue-status.md` F1).
const NOT_ONLINE: &str = "Player is not online";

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
/// own instance, an unserved call) changes nothing here.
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
///   the same name (P11-024: `Server_GmGiveRewardEx` becomes the `gold` command or [`GmCommand::GiveReward`],
///   [`super::reward`]); the GM's client then hears `Client_GMForceDamageEvent` or
///   `Client_OutputInventoryDetails` ([`GmAction::Tell`]). Phase 8 Task 22c:
///   `Server_UpdateForceAttackDamageGMEvent` becomes [`GmCommand::AddAttackDamage`], answered with
///   `Client_GMAddAttackDamageEvent`; the values of one target are the GM's own instance's. The spawns and the kills of an actor
///   the GM sees are its own instance's (nothing here).
///
/// - Phase 5 Task 17: `Server_GmQuestOperation` becomes [`GmCommand::Quests`].
/// - Phase 9 (K383): `Server_GmSummonParty` is the typed `/PartyTeleport` (`summon_party`).
///
/// # Errors
/// As [`execute`]; [`GmError::UnknownName`] when no player of that name plays.
pub async fn execute_call(ctx: &GmContext, forward: GmForward) -> Result<GmOutcome, GmError> {
    carry_out(ctx, forward, &mut None).await
}

/// The player in the game named `name`, noted in `target`.
async fn named(
    ctx: &GmContext,
    name: String,
    target: &mut Option<PeerCharacter>,
) -> Result<CharacterId, GmError> {
    let Some(player) = ctx.world.playing_by_name(&name).await? else {
        return Err(GmError::UnknownName(name));
    };
    let character = player.character;
    *target = Some(player);
    Ok(character)
}

/// [`execute_call`] that notes whom the call was about in `target`, also when it is refused, for the audit.
///
/// Phase 8 (Task 21) adds the user info, the zone list, the time and the map count, the typed commands
/// and the bag expansion. A change of an authority is not carried out here: it is a change of the
/// database, `ro-server`'s (`gm_panel.rs`), and so is an edit of the content (`gm_window.rs`).
///
/// # Errors
/// As [`execute_call`].
pub async fn carry_out(
    ctx: &GmContext,
    forward: GmForward,
    target: &mut Option<PeerCharacter>,
) -> Result<GmOutcome, GmError> {
    use super::GmCall;
    forward.call.check()?;
    let command = match forward.call {
        GmCall::Teleport { name, summon } => {
            let other = named(ctx, name, target).await?;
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
            let character = named(ctx, name, target).await?;
            let gm = playing(ctx, forward.gm).await?;
            let target = playing(ctx, character).await?;
            // The position is read in the GM's zone and channel (guessed, registered): the target
            // moves into the GM's instance (fix round 1).
            return move_into(ctx, &target, &gm, position).await;
        }
        GmCall::Disconnect { name } => GmCommand::Disconnect {
            character: named(ctx, name, target).await?,
        },
        GmCall::Notice { text, global, top } => GmCommand::Notice {
            text,
            global,
            scope: Some(forward.gm),
            top,
        },
        GmCall::KillPlayer { name } => GmCommand::KillPlayer {
            character: named(ctx, name, target).await?,
        },
        GmCall::ChangeLevel { name, level } => GmCommand::SetLevel {
            character: named(ctx, name, target).await?,
            level: i32::from(level),
        },
        GmCall::ChangeClass { name, class } => GmCommand::SetClass {
            class: super::character::class(class)?,
            character: named(ctx, name, target).await?,
        },
        GmCall::ChangeNation { name, nation } => GmCommand::SetNation {
            character: named(ctx, name, target).await?,
            nation,
        },
        GmCall::ChangeRace { name, race } => GmCommand::SetRace {
            race: super::character::race(race)?,
            character: named(ctx, name, target).await?,
        },
        GmCall::ResetStatSkill { name, stats } => GmCommand::ResetStatSkill {
            character: named(ctx, name, target).await?,
            stats,
        },
        GmCall::GiveItem {
            name, item, count, ..
        } => GmCommand::GiveItem {
            count: u32::try_from(count).map_err(|_| GmError::OutOfRange("count"))?,
            item: ro_util::ItemId(item),
            character: named(ctx, name, target).await?,
        },
        GmCall::GiveReward { name, kind, amount } => {
            super::reward::command(named(ctx, name, target).await?, kind, amount)?
        }
        // The panel's call is the typed `/PartyTeleport` (K383): one path, one answer.
        GmCall::SummonParty { name } => {
            let member = named(ctx, name, target).await?;
            return summon_party(ctx, forward.gm, member).await;
        }
        GmCall::QuestOperation { name, operation } => GmCommand::Quests {
            order: super::QuestOrder::of(operation)?,
            character: named(ctx, name, target).await?,
        },
        GmCall::ForceDamage { name, damage } => {
            let command = GmCommand::ForceDamage {
                character: named(ctx, name.clone(), target).await?,
                damage,
            };
            resolved(forward.gm, &command);
            let outcome = execute(ctx, command).await?;
            let call =
                GmClientCall::ForceDamage(super::character::force_damage_event(&name, damage));
            tell(ctx, forward.gm, call).await;
            return Ok(outcome);
        }
        GmCall::AddAttackDamage { name, damage } => {
            let command = GmCommand::AddAttackDamage {
                character: named(ctx, name.clone(), target).await?,
                damage,
            };
            resolved(forward.gm, &command);
            let outcome = execute(ctx, command).await?;
            let call =
                GmClientCall::AddAttackDamage(super::target::added_attack_event(&name, damage));
            tell(ctx, forward.gm, call).await;
            return Ok(outcome);
        }
        GmCall::GetUserInventory { name } => {
            let command = GmCommand::UserInventory {
                character: named(ctx, name, target).await?,
            };
            resolved(forward.gm, &command);
            let outcome = execute(ctx, command).await?;
            if let GmOutcome::Inventory(view) = &outcome {
                let call = GmClientCall::InventoryDetails(Box::new(view.details.clone()));
                tell(ctx, forward.gm, call).await;
            }
            return Ok(outcome);
        }
        GmCall::GetUserInfo { name } => {
            let character = named(ctx, name, target).await?;
            let GmReply::Card(card) = order(ctx, character, GmAction::Card { character }).await?
            else {
                return Err(GmError::Left(character.0));
            };
            tell(ctx, forward.gm, GmClientCall::UserInfo(*card)).await;
            return Ok(GmOutcome::Accepted);
        }
        GmCall::ActiveZones { process_index } => {
            let list = info::zone_list(&ctx.world.channel_loads().await?, process_index);
            tell(ctx, forward.gm, GmClientCall::ZoneList(Box::new(list))).await;
            return Ok(GmOutcome::Accepted);
        }
        GmCall::GameTime => return Ok(GmOutcome::Text(info::time_line(ctx.unix_millis()))),
        GmCall::MapCount => {
            let channels = ctx.world.channel_loads().await?;
            return Ok(GmOutcome::Text(info::map_count(&channels, "")));
        }
        GmCall::Command { name, message } => {
            match server_command::read(forward.gm, &name, &message)? {
                Typed::Time => {
                    return Ok(GmOutcome::Text(info::time_line(ctx.unix_millis())));
                }
                Typed::MapCount(map) => {
                    let channels = ctx.world.channel_loads().await?;
                    return Ok(GmOutcome::Text(info::map_count(&channels, &map)));
                }
                Typed::Where(player) => {
                    named(ctx, player, target).await?;
                    let zone = target.as_ref().map_or(0, |p| p.zone_number);
                    let channels = ctx.world.channel_loads().await?;
                    let map = channels
                        .iter()
                        .find(|c| c.entry.wire_zone.0 == zone)
                        .map_or("a map that is closing", |c| c.entry.name.as_str());
                    return Ok(GmOutcome::Text(format!("In {map} (zone {zone})")));
                }
                Typed::Online(player) => {
                    // The offline line is the client's own text of a whisper to nobody (F1, BP body of the
                    // PM); the online one is ours (guessed).
                    let line = match ctx.world.playing_by_name(&player).await? {
                        Some(found) => {
                            *target = Some(found);
                            format!("{player} is online.")
                        }
                        None => NOT_ONLINE.to_owned(),
                    };
                    return Ok(GmOutcome::Text(line));
                }
                Typed::GoTo(player) => GmCommand::Summon {
                    character: forward.gm,
                    to: named(ctx, player, target).await?,
                },
                // `/ch` (P11-024, guessed): the panel's summon.
                Typed::Bring(player) => GmCommand::Summon {
                    character: named(ctx, player, target).await?,
                    to: forward.gm,
                },
                Typed::Disconnect(player) => GmCommand::Disconnect {
                    character: named(ctx, player, target).await?,
                },
                // The server wiring reads the tables again before the call reaches here (K371).
                Typed::ReloadMagic => {
                    return Err(GmError::NotServed(
                        "the skill tables are read again by the server",
                    ));
                }
                Typed::Spy(player) => GmCommand::Spy {
                    character: named(ctx, player, target).await?,
                    gm: forward.gm,
                },
                Typed::Hide { player, hide } => GmCommand::Hide {
                    character: named(ctx, player, target).await?,
                    hide,
                },
                Typed::Jail(_) => {
                    return Err(GmError::NotServed("the jail is the server's to change"));
                }
                Typed::Sanction(_) => {
                    return Err(GmError::NotServed("punishments are the server's to change"));
                }
                Typed::PartyTeleport(player) => {
                    let member = named(ctx, player, target).await?;
                    return summon_party(ctx, forward.gm, member).await;
                }
                // The GM's instance holds the room and carries it out itself (`instance/event/gm.rs`).
                Typed::Event(_) => {
                    return Err(GmError::NotServed(
                        "an event command is carried out by the instance of the GM's own room",
                    ));
                }
                Typed::Command(command) => {
                    *target = Some(playing(ctx, forward.gm).await?);
                    command
                }
            }
        }
        GmCall::BagExpansion { .. } => {
            *target = Some(playing(ctx, forward.gm).await?);
            // Which of the two slots it opens is decided when the GM wears it, as for a player.
            GmCommand::GiveItem {
                character: forward.gm,
                item: crate::item::bag::EXPANSION,
                count: 1,
            }
        }
        GmCall::Window(_) => {
            return Err(GmError::NotServed("the content is the server's to change"));
        }
        GmCall::UpdateAuthority { .. } => {
            return Err(GmError::NotServed(
                "the authority is the server's to change",
            ));
        }
        GmCall::BonusEvent {
            kind,
            percent,
            minutes,
            global,
        } => return bonus_event(ctx, forward.gm, (kind, percent, minutes), global).await,
        GmCall::ChangeGmMode(_)
        | GmCall::Unserved(_)
        | GmCall::NotOffered(_)
        | GmCall::SpawnMonster { .. }
        | GmCall::KillTarget { .. }
        | GmCall::CommandNpcKill { .. }
        | GmCall::Target(_) => {
            return Ok(GmOutcome::Accepted);
        }
    };
    resolved(forward.gm, &command);
    execute(ctx, command).await
}

/// `/PartyTeleport <name>` (G-P8-56): every member of the party of `member` that plays comes to the GM `gm`, each as
/// by the GM's summon, with its checks. The GM itself stays where it is, and so does a member on Exile Island. A member that cannot be moved now (dead,
/// on its way, gone) is left and counted; the answer is a line with the count (guessed: the official answer is not
/// known).
///
/// # Errors
/// [`GmError::NotServed`] when the player is in no party; as [`execute`] for World.
async fn summon_party(
    ctx: &GmContext,
    gm: CharacterId,
    member: CharacterId,
) -> Result<GmOutcome, GmError> {
    let Some(party) = ctx.world.party_of(member).await? else {
        return Err(GmError::NotServed("the player is in no party"));
    };
    let playing: Vec<CharacterId> = party
        .members
        .iter()
        // A prisoner of Exile Island stays there: only a sentence's own order lets it out (jail.md).
        .filter(|m| {
            m.character != gm
                && m.channel
                    .is_some_and(|channel| channel.zone != crate::jail::JAIL_ZONE)
        })
        .map(|m| m.character)
        .collect();
    let mut came = 0_usize;
    for character in &playing {
        let command = GmCommand::Summon {
            character: *character,
            to: gm,
        };
        resolved(gm, &command);
        match execute(ctx, command).await {
            Ok(_) => came = came.saturating_add(1),
            Err(why) => tracing::info!(
                gm_character_id = gm.0,
                character_id = character.0,
                refused = why.kind(),
                "GM: a member of the party was not summoned"
            ),
        }
    }
    Ok(GmOutcome::Text(format!(
        "{came} of {} members of the party come.",
        playing.len()
    )))
}

/// The bonus events of the server page: on the whole server, or in the channel the game master stands in.
async fn bonus_event(
    ctx: &GmContext,
    gm: CharacterId,
    (kind, percent, minutes): (Option<ro_content::BonusKind>, i32, i32),
    global: bool,
) -> Result<GmOutcome, GmError> {
    let Some(events) = &ctx.events else {
        return Err(GmError::NotServed("a bonus event (no event director runs)"));
    };
    let command = BonusCommand::read(kind, percent, minutes).map_err(|refusal| match refusal {
        BonusRefusal::Percent => GmError::OutOfRange("rate"),
        BonusRefusal::Minutes => GmError::OutOfRange("minutes"),
    })?;
    let scope = if global {
        RunScope::SERVER
    } else {
        let here = playing(ctx, gm).await?.instance;
        let places = ctx.world.places().await?;
        let place = places
            .iter()
            .find(|place| place.handle.id == here && place.room.is_none())
            .ok_or(GmError::NoScope)?;
        RunScope::channel(place.zone, place.channel)
    };
    events
        .bonus(command, scope, &format!("character:{}", gm.0))
        .await
        .map_err(|error| match error {
            EventCommandError::Gone => GmError::Unavailable(error.to_string()),
            EventCommandError::Refused(why) => GmError::Refused(GmRefusal::BonusEvent(why)),
            _ => GmError::Refused(GmRefusal::NoBonusEvent),
        })?;
    Ok(GmOutcome::Accepted)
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
