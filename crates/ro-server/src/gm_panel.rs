//! The calls of the GM panel that need more than the GM's own instance (Phase 2 Task 29, Phase 8 Task 21):
//! one task takes them from the instances and carries them out one after the other. For each call it
//!
//! 1. asks World whether the caller is still in the game **as a full GM**: the instance looked when the
//!    call arrived, and the account may have lost its rights since;
//! 2. books what it gives against the GM's hour ([`GivenItems`]);
//! 3. carries it out ([`carry_out`]), or changes the authority of an account, which is the database's, as are a
//!    sentence of Exile Island (`jail.rs`) and a typed punishment (`moderation.rs`, G-P8-56);
//! 4. tells the GM a line when it was refused or when the answer is a line;
//! 5. writes one log line and one row of the target's history ([`crate::gm_audit`]).
//!
//! The log carries ids, kinds and counts only, never the name the GM typed, a notice's text or a player's
//! items (review m-1, K125, R-SEC-1); `ro-game` logs the resolved target's id.

use std::sync::Arc;

use ro_db::{AuthorityChange, GmAuthority};
use ro_game::gm::{
    GivenItems, GmAction, GmAudit, GmCall, GmClientCall, GmContext, GmError, GmForward, GmOrder,
    GmOutcome, carry_out, is_full_gm,
};
use ro_game::instance::InstanceInput;
use ro_game::teleport::gate::TRANSFER_LEAVE_DELAY;
use ro_game::world::PeerCharacter;
use ro_protocol::enums::AuthorityTypes as Authority;
use ro_util::CharacterId;
use tokio::sync::{mpsc, oneshot};

use crate::content_editor::ContentDesk;
use crate::jail::Jail;
use crate::logging::subsystem;
use crate::moderation::Moderation;

/// How many forwarded GM panel calls may wait at once; a fuller queue drops the call (logged by the
/// instance).
pub const GM_FORWARD_QUEUE: usize = 64;

/// What the calls change besides the running game.
#[derive(Debug, Clone, Default)]
pub struct Desks {
    /// The content, for the item, set, drop and skill pages (`gm_window.rs`).
    pub content: Option<ContentDesk>,
    /// Exile Island (`jail.rs`).
    pub jail: Option<Jail>,
    /// The punishments of the typed commands (`moderation.rs`, G-P8-56).
    pub moderation: Option<Moderation>,
}

/// Starts the task; returns where the instances send the calls.
///
/// `desks`: what else the calls change; a missing one answers its calls with a refusal.
pub fn spawn_gm_forward<A>(gm: GmContext, accounts: Arc<A>, desks: Desks) -> mpsc::Sender<GmForward>
where
    A: GmAuthority + 'static,
{
    let (tx, mut rx) = mpsc::channel::<GmForward>(GM_FORWARD_QUEUE);
    tokio::spawn(async move {
        let mut given = GivenItems::default();
        let Desks {
            content,
            jail,
            moderation,
        } = desks;
        let reload_desk = content.clone();
        let window = content.map(|desk| crate::gm_window::spawn(gm.clone(), desk));
        while let Some(forward) = rx.recv().await {
            // K371: `/ReLoadMagic` and the panel's reload read the skill tables again, off this task.
            if ro_game::gm::reload_magic_asked(forward.gm, &forward.call) {
                tokio::spawn(reload_magic(gm.clone(), reload_desk.clone(), forward));
                continue;
            }
            // An edit loads the whole content; the other calls do not wait for it.
            if matches!(forward.call, GmCall::Window(_))
                && let Some(window) = &window
            {
                let caller = forward.gm;
                if window.try_send(forward).is_err() {
                    tracing::warn!(target: subsystem::ADMIN, gm_character_id = caller.0, "GM window call dropped: too many wait");
                    let busy = "Not done: too many calls wait. Try again in a moment.";
                    tell(&gm, caller, busy.to_owned()).await;
                }
                continue;
            }
            let desks = (jail.as_ref(), moderation.as_ref());
            handle(&gm, accounts.as_ref(), desks, &mut given, forward).await;
        }
    });
    tx
}

/// `/ReLoadMagic` and `Server_SocialCommand_ReloadMagic` (K371): for a full GM, checked now, the content is read
/// again from the database ([`crate::content_reload::reload`]); every instance takes it at its next tick and
/// tells its clients `ReloadMagicClinet`. The GM reads the outcome.
async fn reload_magic(ctx: GmContext, desk: Option<ContentDesk>, forward: GmForward) {
    let (gm, rpc, what) = (forward.gm, forward.call.rpc(), forward.call.audit_text());
    let caller = match caller(&ctx, gm).await {
        Ok(caller) => caller,
        Err(why) => {
            tracing::warn!(target: subsystem::ADMIN, gm_character_id = gm.0, rpc, refused = why.kind(), "GM reload refused");
            return;
        }
    };
    let result = match desk {
        Some(desk) => crate::content_reload::reload(&desk).await,
        None => Err("this server has no content desk".to_owned()),
    };
    let (line, came_to) = match &result {
        Ok(_) => ("Done: the skill tables are read again.".to_owned(), "done"),
        Err(why) => (format!("Not done: {why}."), "refused"),
    };
    tracing::info!(target: subsystem::ADMIN, gm_character_id = gm.0, rpc, outcome = came_to, "GM reload of the skill tables");
    ctx.note(GmAudit::new(Some(caller.account), None, &what, came_to))
        .await;
    tell(&ctx, gm, line).await;
}

async fn handle<A: GmAuthority>(
    ctx: &GmContext,
    accounts: &A,
    (jail, moderation): (Option<&Jail>, Option<&Moderation>),
    given: &mut GivenItems,
    forward: GmForward,
) {
    let (gm, rpc, what) = (forward.gm, forward.call.rpc(), forward.call.audit_text());
    let caller = match caller(ctx, gm).await {
        Ok(caller) => caller,
        Err(why) => {
            tracing::warn!(
                target: subsystem::ADMIN,
                gm_character_id = gm.0,
                rpc,
                refused = why.kind(),
                "GM panel call refused"
            );
            return;
        }
    };
    let mut target = None;
    // Whom a typed punishment was about, also when the player is not in the game.
    let mut found = None;
    let jailed = forward.call.jail_order(gm).zip(jail);
    let sanctioned = forward.call.sanction_order(gm).zip(moderation);
    let result = if let Some((order, jail)) = jailed {
        jail.carry_out(ctx, &caller, order, &mut target).await
    } else if let Some((order, moderation)) = sanctioned {
        moderation.typed(caller.account, &order, &mut found).await
    } else {
        serve(ctx, accounts, given, &caller, forward, &mut target).await
    };
    let line = match &result {
        Ok(outcome) => {
            let (outcome, count) = outcome.summary();
            tracing::info!(
                target: subsystem::ADMIN,
                gm_character_id = gm.0,
                rpc,
                outcome,
                count,
                "GM panel call carried out"
            );
            None
        }
        Err(why) => {
            tracing::info!(
                target: subsystem::ADMIN,
                gm_character_id = gm.0,
                rpc,
                refused = why.kind(),
                "GM panel call refused"
            );
            Some(format!("Not done: {why}."))
        }
    };
    let came_to = match &result {
        Ok(_) => "done",
        Err(why) => why.kind(),
    };
    let whom = target
        .map(|t: PeerCharacter| (t.account, t.character))
        .or(found);
    ctx.note(GmAudit::new(Some(caller.account), whom, &what, came_to))
        .await;
    if let Ok(GmOutcome::Text(text)) = result {
        tell(ctx, gm, text).await;
    } else if let Some(line) = line {
        tell(ctx, gm, line).await;
    }
}

/// The caller, if it plays as a full GM now.
pub(crate) async fn caller(ctx: &GmContext, gm: CharacterId) -> Result<PeerCharacter, GmError> {
    let caller = ctx
        .world
        .playing_character(gm)
        .await?
        .ok_or(GmError::NotInGame(gm.0))?;
    let authority = u8::try_from(caller.authority)
        .ok()
        .and_then(|value| Authority::try_from(value).ok());
    if authority.is_some_and(is_full_gm) {
        Ok(caller)
    } else {
        Err(GmError::NotAGm)
    }
}

async fn serve<A: GmAuthority>(
    ctx: &GmContext,
    accounts: &A,
    given: &mut GivenItems,
    caller: &PeerCharacter,
    forward: GmForward,
    target: &mut Option<PeerCharacter>,
) -> Result<GmOutcome, GmError> {
    if let GmCall::UpdateAuthority { name, authority } = forward.call {
        return change_authority(ctx, accounts, caller, name, authority, target).await;
    }
    let pieces = forward.call.pieces_given();
    given.book(caller.account, pieces, ctx.clock.now())?;
    let result = carry_out(ctx, forward, target).await;
    if result.is_err() && pieces > 0 {
        given.take_back(caller.account);
    }
    result
}

/// `Server_GmUpdatePlayerAuthority`: the database first ([`ro_db::AuthorityRefusal`] holds the rules), then
/// the player's rights in the game, at once, and a moment later its session: the client closes itself when
/// its authority changes, and the next login brings the new one.
async fn change_authority<A: GmAuthority>(
    ctx: &GmContext,
    accounts: &A,
    caller: &PeerCharacter,
    name: String,
    authority: Authority,
    target: &mut Option<PeerCharacter>,
) -> Result<GmOutcome, GmError> {
    let Some(player) = ctx.world.playing_by_name(&name).await? else {
        return Err(GmError::UnknownName(name));
    };
    let (account, character) = (player.account, player.character);
    *target = Some(player);
    let change = AuthorityChange {
        actor: caller.account,
        target: account,
        authority: i32::from(u8::from(authority)),
        at: jiff::Timestamp::from_millisecond(ctx.clock.unix_millis())
            .map_err(|_| GmError::Unavailable("the clock is out of range".to_owned()))?,
    };
    let old = accounts
        .change_authority(change)
        .await
        .map_err(|error| {
            tracing::error!(target: subsystem::ADMIN, account_id = account.0, %error, "authority not changed");
            GmError::Unavailable("the database refused it".to_owned())
        })?
        .map_err(GmError::Authority)?;
    tracing::warn!(
        target: subsystem::ADMIN,
        gm_account_id = caller.account.0,
        account_id = account.0,
        old,
        new = change.authority,
        "a GM changed the authority of an account"
    );
    // It may have left meanwhile; its session ends all the same.
    order(
        ctx,
        character,
        GmAction::Tell {
            character,
            call: GmClientCall::AuthorityChanged(authority),
        },
    )
    .await;
    let world = ctx.world.clone();
    tokio::spawn(async move {
        // The message needs the moment a zone change gives it as well.
        tokio::time::sleep(TRANSFER_LEAVE_DELAY).await;
        if let Err(error) = world.end_account(account).await {
            tracing::error!(target: subsystem::ADMIN, account_id = account.0, %error, "the session of a changed account is not ended");
        }
    });
    Ok(GmOutcome::Accepted)
}

/// A line in the chat of the GM `gm`; one that left hears nothing.
pub(crate) async fn tell(ctx: &GmContext, gm: CharacterId, text: String) {
    order(
        ctx,
        gm,
        GmAction::Line {
            character: gm,
            text,
        },
    )
    .await;
}

/// Sends `action` to the instance of `character`, if it still has one, and does not wait for the answer.
pub(crate) async fn order(ctx: &GmContext, character: CharacterId, action: GmAction) {
    if let Ok(Some(instance)) = ctx.world.instance_of(character).await {
        let (reply, _answer) = oneshot::channel();
        let order = InstanceInput::Gm(Box::new(GmOrder { action, reply }));
        // A closed queue: the instance has ended, and the player with it.
        let _ = instance.tx.send(order).await;
    }
}
