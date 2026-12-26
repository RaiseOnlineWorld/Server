//! The dungeon command of the admin API (Phase 7 Task 10): on the same loopback listener and with the same audit
//! line as the GM commands.
//!
//! | Route | Arguments | What it does |
//! |---|---|---|
//! | `POST /cmd/dungeon_entry_back` | `<character id> <zone>` | the account of the character, online or not, has used one entry of the dungeon less; the next request at the desk counts with it |

use std::sync::Arc;

use ro_admin::{AdminError, CommandRegistry};
use ro_db::DungeonEntryRepo;
use ro_util::{CharacterId, ZoneId};
use serde_json::{Value, json};

use super::AuditLine;

/// The route.
pub const DUNGEON_ENTRY_BACK: &str = "dungeon_entry_back";

/// Registers [`DUNGEON_ENTRY_BACK`]. Called only where the GM commands are registered: a loopback admin API.
///
/// # Errors
/// A name that is already registered.
pub fn register_dungeon_commands(
    registry: &mut CommandRegistry,
    entries: &DungeonEntryRepo,
) -> Result<(), AdminError> {
    let entries = entries.clone();
    registry.register(
        DUNGEON_ENTRY_BACK,
        Arc::new(move |args| {
            let entries = entries.clone();
            Box::pin(async move {
                let audit = AuditLine::new(DUNGEON_ENTRY_BACK, &args);
                let outcome = give_back(&args, &entries).await;
                audit.write(&outcome);
                outcome
            })
        }),
    )
}

fn parse(args: &[String]) -> Result<(CharacterId, ZoneId), String> {
    let usage = || format!("usage: {DUNGEON_ENTRY_BACK} <character id> <zone>");
    let [character, zone] = args else {
        return Err(usage());
    };
    Ok((
        CharacterId(character.parse().map_err(|_| usage())?),
        ZoneId(zone.parse().map_err(|_| usage())?),
    ))
}

async fn give_back(args: &[String], entries: &DungeonEntryRepo) -> Result<Value, String> {
    let (character, zone) = parse(args)?;
    match entries.give_one(character, zone).await {
        Ok(Some(used)) => Ok(json!({ "used": used })),
        Ok(None) => Err(format!(
            "character {} has used no entry of dungeon {}",
            character.0, zone.0
        )),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arguments_are_a_character_and_a_zone() {
        let parsed = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
            parse(&args).ok()
        };
        assert_eq!(
            parsed(&["12", "17000"]),
            Some((CharacterId(12), ZoneId(17_000)))
        );
        for wrong in [
            &[][..],
            &["12"],
            &["Hero", "17000"],
            &["12", "x"],
            &["1", "2", "3"],
        ] {
            assert_eq!(parsed(wrong), None, "{wrong:?}");
        }
    }
}
