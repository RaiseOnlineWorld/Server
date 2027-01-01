//! A GM's event ban counted in events (K413 (3); official punishment ladder F 19955, rules L and P: barred from the
//! next 3 or 5 events): the admin route `event_ban`. The repository verifies the GM from its account's row in the
//! transaction of the ban (K240 (5)); every occurrence that ends counts the ban down (`ro_db::EventRunRepo::close`),
//! and every event registration refuses the character while events are left.
//!
//! | Route (loopback only, as every GM command) | Arguments |
//! |---|---|
//! | `POST /cmd/event_ban` | `<gm login> <character id> <events 1..255> <reason...>` |
//!
//! The answer names the character and the events left as stored: a ban that stands already with more events left
//! keeps them (`ro_db::EventBanRepo::ban_by_count`).

use std::num::NonZeroU8;
use std::sync::Arc;

use ro_admin::CommandHandler;
use ro_db::moderation::PunishmentRefusal;
use ro_db::{AccountRepo, EventBanRepo};
use ro_util::{CharacterId, Clock};
use serde_json::{Value, json};

use super::{ModerationError, command_failure};
use crate::admin_commands::{AuditLine, CommandFailure};

/// The admin command that bars a character from the next events.
pub const EVENT_BAN_COMMAND: &str = "event_ban";

const USAGE: &str = "usage: event_ban <gm login> <character id> <events 1..255> <reason...>";

/// The order of `event_ban`, its arguments after the GM's login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventBanOrder {
    /// Who is barred.
    pub character: CharacterId,
    /// From how many of the next events.
    pub events: NonZeroU8,
    /// The GM's reason, never empty.
    pub reason: String,
}

/// Reads `<character id> <events> <reason...>`.
///
/// # Errors
/// The usage.
pub fn parse_event_ban(args: &[String]) -> Result<EventBanOrder, String> {
    let usage = || USAGE.to_owned();
    let [character, events, reason @ ..] = args else {
        return Err(usage());
    };
    let character = character
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .map(CharacterId)
        .ok_or_else(usage)?;
    let events = events.parse::<NonZeroU8>().map_err(|_| usage())?;
    let reason = reason.join(" ").trim().to_owned();
    if reason.is_empty() {
        return Err(usage());
    }
    Ok(EventBanOrder {
        character,
        events,
        reason,
    })
}

/// The handler of `event_ban`.
pub(crate) fn handler<A: AccountRepo + 'static>(
    bans: EventBanRepo,
    accounts: Arc<A>,
    clock: Arc<dyn Clock>,
) -> CommandHandler {
    Arc::new(move |args| {
        let (bans, accounts, clock) = (bans.clone(), Arc::clone(&accounts), Arc::clone(&clock));
        Box::pin(async move {
            let audit = AuditLine::new(EVENT_BAN_COMMAND, &args);
            let outcome = carry_out(&bans, accounts.as_ref(), clock.as_ref(), &args).await;
            audit.settle(outcome)
        })
    })
}

async fn carry_out<A: AccountRepo>(
    bans: &EventBanRepo,
    accounts: &A,
    clock: &dyn Clock,
    args: &[String],
) -> Result<Value, CommandFailure> {
    let (login, rest) = args.split_first().ok_or_else(|| USAGE.to_owned())?;
    let order = parse_event_ban(rest)?;
    let gm = accounts
        .find_by_login(login)
        .await
        .map_err(|error| format!("the database failed: {error}"))?
        // Who is nobody is no GM.
        .ok_or_else(|| PunishmentRefusal::NotAGm.to_string())?;
    let at = jiff::Timestamp::from_millisecond(clock.unix_millis())
        .map_err(|_| "the clock is out of range".to_owned())?;
    // The events left as stored: a standing larger ban keeps its number (review auth-web-3).
    let left = bans
        .ban_by_count(gm.id, order.character, order.events, &order.reason, at)
        .await
        .map_err(|error| command_failure(&ModerationError::of_db(error)))?
        .map_err(|refusal| command_failure(&ModerationError::Refused(refusal)))?;
    Ok(json!({
        "character_id": order.character.0,
        "events_left": left,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn the_order_names_a_character_a_count_and_a_reason() {
        assert_eq!(
            parse_event_ban(&args(&["42", "3", "sabotaged", "the", "war"])),
            Ok(EventBanOrder {
                character: CharacterId(42),
                events: NonZeroU8::new(3).unwrap(),
                reason: "sabotaged the war".to_owned(),
            })
        );
        for wrong in [
            &["42", "3"][..],
            &["42", "0", "why"],
            &["42", "256", "why"],
            &["0", "3", "why"],
            &["Ali", "3", "why"],
            &["42", "3", " "],
            &[],
        ] {
            assert_eq!(
                parse_event_ban(&args(wrong)),
                Err(USAGE.to_owned()),
                "{wrong:?}"
            );
        }
    }
}
