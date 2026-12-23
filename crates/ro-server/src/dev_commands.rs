//! Development-only admin commands (plan Phase 2 Task 37).
//!
//! `POST /cmd/dev_send_position <character> <candidate> <x> <y> <z> <selector>` sends a correction
//! candidate (R-04) to the client of a character in the game, so the live test can see which
//! message moves the owning client's pawn (`docs/phase-2/correction-test.md`). The player entity
//! writes the message from the catalog codecs (R-PROTO-6,
//! [`ro_game::player::correction`]); a candidate that moves the pawn also places the server's
//! unit at the target and re-seeds its speed anchor (K94 P7). It works on any account: neither the
//! account's authority nor its GM mode plays a part (the speed check exempts a full GM's own moves,
//! K131).
//!
//! - `x`, `y`, `z`: finite and within ±[`MAX_COORDINATE_CM`] (guessed world bound).
//! - `candidate`: an offered name of [`ro_game::player::correction::lookup`]
//!   (`transform_0x05`); a known candidate that is not offered yet (`facing_0x02_01`,
//!   `client_adjust_position`, `multicast_reset_location`, `client_set_location`) is refused with
//!   the reason, any other name as unknown.
//! - `selector`: the 0x05 selector byte (the official server sends 1 or 3; 2 and 3 play the
//!   teleport FX). Always given: the command chooses no value of its own.
//!
//! **Development only (R-SEC-2).** The command exists only in a development server whose admin API
//! listens on loopback ([`register_dev_commands`]); its handler refuses again in production at call
//! time. Every call writes one `admin:` audit line, success or refusal.

use crate::config::Mode;
use crate::logging::subsystem;
use glam::Vec3;
use ro_admin::{AdminError, CommandHandler, CommandRegistry};
use ro_game::instance::{DevSendOutcome, DevSendPosition, InstanceInput};
use ro_game::player::correction::{CandidateLookup, CorrectionCandidate, lookup};
use ro_game::world::WorldHandle;
use ro_util::CharacterId;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::oneshot;

/// The command's name (`POST /cmd/dev_send_position`).
pub const DEV_SEND_POSITION: &str = "dev_send_position";

/// The largest absolute coordinate the command accepts, in cm: the world bound the GM commands
/// share ([`ro_game::gm::MAX_COORDINATE_CM`], guessed; Task 29 review M-1 moved it there).
pub use ro_game::gm::MAX_COORDINATE_CM;

/// The usage text of a malformed call.
const USAGE: &str = "usage: dev_send_position <character> <candidate> <x> <y> <z> <selector>";

/// Registers the development commands when this server may have them: development mode and an
/// admin API on loopback. Returns whether they were registered.
///
/// # Errors
/// A name that is already registered.
pub fn register_dev_commands(
    registry: &mut CommandRegistry,
    world: &WorldHandle,
    mode: Mode,
    admin_bind: SocketAddr,
) -> Result<bool, AdminError> {
    if mode == Mode::Production || !admin_bind.ip().to_canonical().is_loopback() {
        return Ok(false);
    }
    registry.register(DEV_SEND_POSITION, dev_send_position(world.clone(), mode))?;
    Ok(true)
}

/// A parsed `dev_send_position` call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DevPositionCall {
    /// The character whose client gets the candidate.
    pub character: CharacterId,
    /// The candidate.
    pub candidate: CorrectionCandidate,
    /// Where it points (UE units, cm).
    pub target: Vec3,
    /// The 0x05 selector byte.
    pub selector: u8,
}

/// Parses the arguments of `dev_send_position`.
///
/// # Errors
/// The refusal text: a wrong argument count, a malformed number, a coordinate that is not finite
/// or beyond ±[`MAX_COORDINATE_CM`], an unknown candidate or one that is not offered (with the
/// reason).
pub fn parse_dev_send_position(args: &[String]) -> Result<DevPositionCall, String> {
    let [character, candidate, x, y, z, selector] = args else {
        return Err(USAGE.to_owned());
    };
    let character = character
        .parse::<i64>()
        .map(CharacterId)
        .map_err(|_| format!("character `{character}` is not a character id"))?;
    let candidate = match lookup(candidate) {
        CandidateLookup::Offered(c) => c,
        CandidateLookup::NotOffered(why) => {
            return Err(format!("candidate `{candidate}` is not offered: {why}"));
        }
        CandidateLookup::Unknown => return Err(format!("unknown candidate `{candidate}`")),
    };
    let coordinate = |text: &String, axis: &str| {
        text.parse::<f32>()
            .ok()
            .filter(|v| v.is_finite() && v.abs() <= MAX_COORDINATE_CM)
            .ok_or_else(|| {
                format!("{axis} `{text}` is not a number within ±{MAX_COORDINATE_CM} cm")
            })
    };
    let target = Vec3::new(
        coordinate(x, "x")?,
        coordinate(y, "y")?,
        coordinate(z, "z")?,
    );
    let selector = selector
        .parse::<u8>()
        .map_err(|_| format!("selector `{selector}` is not a byte"))?;
    Ok(DevPositionCall {
        character,
        candidate,
        target,
        selector,
    })
}

/// The handler of `dev_send_position` for a server in `mode` (refuses in production).
pub fn dev_send_position(world: WorldHandle, mode: Mode) -> CommandHandler {
    Arc::new(move |args| {
        let world = world.clone();
        Box::pin(async move {
            let outcome = run(&world, mode, &args).await;
            audit(&args, &outcome);
            outcome
        })
    })
}

async fn run(world: &WorldHandle, mode: Mode, args: &[String]) -> Result<Value, String> {
    if mode == Mode::Production {
        return Err("development command refused in production".to_owned());
    }
    let call = parse_dev_send_position(args)?;
    let handle = world
        .instance_of(call.character)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("character {} is not in the game", call.character.0))?;
    let (reply, answer) = oneshot::channel();
    handle
        .tx
        .send(InstanceInput::DevSendPosition(Box::new(DevSendPosition {
            character: call.character,
            candidate: call.candidate,
            selector: call.selector,
            target: call.target,
            reply,
        })))
        .await
        .map_err(|_| "the character's instance has ended".to_owned())?;
    let actor_id = match answer
        .await
        .map_err(|_| "the character's instance has ended".to_owned())?
    {
        DevSendOutcome::Sent { actor_id } => actor_id,
        DevSendOutcome::NoConnection => {
            return Err(format!(
                "character {} has no zone TCP connection: nothing sent, server position unchanged",
                call.character.0
            ));
        }
        DevSendOutcome::NotHere => {
            return Err(format!("character {} left the instance", call.character.0));
        }
    };
    Ok(json!({
        "sent": call.candidate.name(),
        "character_id": call.character.0,
        "actor_id": actor_id,
        "selector": call.selector,
        "target": [call.target.x, call.target.y, call.target.z],
        "server_position_set": call.candidate.moves(),
    }))
}

/// The one audit line of a call.
fn audit(args: &[String], outcome: &Result<Value, String>) {
    let args = args.join(" ");
    match outcome {
        Ok(_) => tracing::info!(
            target: subsystem::ADMIN,
            command = DEV_SEND_POSITION,
            args = %args,
            "development correction candidate sent"
        ),
        Err(why) => tracing::info!(
            target: subsystem::ADMIN,
            command = DEV_SEND_POSITION,
            args = %args,
            refused = %why,
            "development correction candidate refused"
        ),
    }
}
