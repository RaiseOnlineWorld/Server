//! The admin commands of the characters held back because they broke their instance twice
//! (Phase 8 Task 11, `ro_game::world::HELD_AFTER_PANICS`): `held_characters` lists them,
//! `release_character <character>` lets one play again. Registered with the GM commands, so only on a
//! loopback admin API (R-SEC-2).

use ro_admin::{AdminError, CommandRegistry};
use ro_game::world::WorldHandle;
use ro_util::CharacterId;
use serde_json::json;
use std::sync::Arc;

use crate::logging::subsystem;

/// Lists the characters held back.
pub const HELD_CHARACTERS: &str = "held_characters";
/// Lets one of them play again.
pub const RELEASE_CHARACTER: &str = "release_character";

/// Registers both commands.
///
/// # Errors
/// A name that is already registered.
pub fn register_held_back(
    registry: &mut CommandRegistry,
    world: &WorldHandle,
) -> Result<(), AdminError> {
    let list = world.clone();
    registry.register(
        HELD_CHARACTERS,
        Arc::new(move |_: Vec<String>| {
            let world = list.clone();
            Box::pin(async move {
                let held = world.held_characters().await.map_err(|e| e.to_string())?;
                let ids: Vec<i64> = held.iter().map(|character| character.0).collect();
                Ok(json!({ "held": ids }))
            })
        }),
    )?;
    let release = world.clone();
    registry.register(
        RELEASE_CHARACTER,
        Arc::new(move |args: Vec<String>| {
            let world = release.clone();
            Box::pin(async move {
                let [character] = args.as_slice() else {
                    return Err(format!("usage: {RELEASE_CHARACTER} <character>"));
                };
                let character = character
                    .parse::<i64>()
                    .map(CharacterId)
                    .map_err(|_| format!("character `{character}` is not a character id"))?;
                let released = world
                    .release_character(character)
                    .await
                    .map_err(|e| e.to_string())?;
                tracing::info!(
                    target: subsystem::ADMIN,
                    command = RELEASE_CHARACTER,
                    character_id = character.0,
                    released,
                    "held-back character released"
                );
                Ok(json!({ "released": released }))
            })
        }),
    )
}
