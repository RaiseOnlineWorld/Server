//! The event commands of the admin API (Phase 7 Task 5): on the same loopback listener and with the same audit
//! line as the GM commands. They speak to the event service ([`EventDirectorHandle`]); nothing here pays,
//! and a stopped event pays nobody.
//!
//! | Route | Arguments | What it does |
//! |---|---|---|
//! | `POST /cmd/event_list` | | the events that are announced or run, with their row and room numbers |
//! | `POST /cmd/event_start` | `<code or id>` | starts an event; one with a registration after its usual lead |
//! | `POST /cmd/event_stop` | `<run>` or `<code>` | stops the run with this row number, or calls off an announced event |
//! | `POST /cmd/event_time` | `<run or room run> <minutes>` | the time it has left from now on |
//! | `POST /cmd/event_score` | `<room run> <team 1> <team 2>` | the scores of a room; the winning score ends it |
//! | `POST /cmd/event_register` | `<character id> <code or id>` | registers an online character for the event's open registration, as its client would (K399 (1)) |
//! | `POST /cmd/event_reload` | | the event scripts are read again and checked ([`crate::event_scripts`]) |

use std::sync::Arc;

use futures::future::BoxFuture;
use ro_admin::{AdminError, CommandHandler, CommandRegistry};
use ro_game::world::event::service::{EventCommandError, EventDirectorHandle, EventLine, Stopped};
use ro_util::CharacterId;
use serde_json::{Value, json};

use super::AuditLine;

/// Who the admin API is in `event_run.triggered_by`: it knows no users of its own.
const OPERATOR: &str = "admin_api";
/// The longest time an operator may give, minutes: a day (guessed, our bound).
const LONGEST_MINUTES: u32 = 1440;

/// The routes that take an event command.
pub const EVENT_ROUTES: [&str; 6] = [
    "event_list",
    "event_start",
    "event_stop",
    "event_time",
    "event_score",
    "event_register",
];

/// Registers [`EVENT_ROUTES`]. Called only where the GM commands are registered: a loopback admin API.
///
/// # Errors
/// A name that is already registered.
pub fn register_event_commands(
    registry: &mut CommandRegistry,
    events: &EventDirectorHandle,
) -> Result<(), AdminError> {
    for name in EVENT_ROUTES {
        registry.register(name, event_handler(name, events))?;
    }
    Ok(())
}

/// The handler of the route `name`, with its audit line.
pub fn event_handler(name: &'static str, events: &EventDirectorHandle) -> CommandHandler {
    let events = events.clone();
    Arc::new(move |args| {
        let events = events.clone();
        Box::pin(async move {
            let audit = AuditLine::new(name, &args);
            let outcome = carry_out(name, &args, &events).await;
            audit.write(&outcome);
            outcome
        })
    })
}

fn carry_out<'a>(
    name: &'static str,
    args: &'a [String],
    events: &'a EventDirectorHandle,
) -> BoxFuture<'a, Result<Value, String>> {
    let text = |error: EventCommandError| error.to_string();
    Box::pin(async move {
        match (name, args) {
            ("event_list", []) => events
                .list()
                .await
                .map(|lines| Value::Array(lines.iter().map(line_json).collect()))
                .map_err(text),
            ("event_list", _) => Err("usage: event_list".to_owned()),
            ("event_start", [event]) => events
                .start(event, OPERATOR)
                .await
                .map(|()| json!({ "accepted": true }))
                .map_err(text),
            ("event_start", _) => Err("usage: event_start <code or id>".to_owned()),
            ("event_stop", [what]) => events
                .stop(what)
                .await
                .map(|stopped| {
                    json!({ "stopped": match stopped {
                        Stopped::Run => "run",
                        Stopped::Announced => "announced",
                    }})
                })
                .map_err(text),
            ("event_stop", _) => Err("usage: event_stop <run or code>".to_owned()),
            ("event_time", [run, minutes]) => {
                let run = number::<i64>(run, "run")?;
                let minutes = number::<u32>(minutes, "minutes")?;
                if minutes > LONGEST_MINUTES {
                    return Err(format!("minutes must be 0 to {LONGEST_MINUTES}"));
                }
                events
                    .set_minutes_left(run, minutes)
                    .await
                    .map(|()| json!({ "accepted": true }))
                    .map_err(text)
            }
            ("event_time", _) => Err("usage: event_time <run> <minutes>".to_owned()),
            ("event_score", [room, one, two]) => {
                let room = number::<i64>(room, "room run")?;
                let scores = [number(one, "score")?, number(two, "score")?];
                events
                    .set_scores(room, scores)
                    .await
                    .map(|()| json!({ "accepted": true }))
                    .map_err(text)
            }
            ("event_score", _) => Err("usage: event_score <room run> <team 1> <team 2>".to_owned()),
            ("event_register", [character, event]) => {
                let character = CharacterId(number::<i64>(character, "character id")?);
                events
                    .register(character, event)
                    .await
                    .map(|()| json!({ "accepted": true }))
                    .map_err(text)
            }
            _ => Err("usage: event_register <character id> <code or id>".to_owned()),
        }
    })
}

fn number<T: std::str::FromStr>(text: &str, what: &str) -> Result<T, String> {
    text.parse()
        .map_err(|_| format!("`{text}` is no valid {what}"))
}

fn line_json(line: &EventLine) -> Value {
    json!({
        "event_id": line.event.0,
        "code": line.code,
        "run": line.run,
        "zone": line.zone.map(|zone| zone.0),
        "registered": line.registered,
        "rooms": line.rooms,
        "seconds_left": line.seconds_left,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn refused(name: &'static str, args: &[&str]) -> String {
        // Nobody reads the commands: whatever passes the arguments is answered with `Gone`.
        let (events, inbox) = EventDirectorHandle::channel();
        drop(inbox);
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        carry_out(name, &args, &events).await.unwrap_err()
    }

    #[tokio::test]
    async fn wrong_arguments_never_reach_the_events() {
        let gone = EventCommandError::Gone.to_string();
        for (name, args) in [
            ("event_list", vec!["x"]),
            ("event_start", vec![]),
            ("event_stop", vec![]),
            ("event_time", vec!["7"]),
            ("event_time", vec!["x", "5"]),
            ("event_time", vec!["7", "1441"]),
            ("event_score", vec!["7", "1"]),
            ("event_score", vec!["7", "1", "-1"]),
            ("event_register", vec!["7"]),
            ("event_register", vec!["x", "castle_defence_war"]),
        ] {
            let text = refused(name, &args).await;
            assert_ne!(text, gone, "{name} {args:?}");
        }
        assert_eq!(refused("event_time", &["7", "5"]).await, gone);
        // K399 (1): the operator's registration reaches the events.
        assert_eq!(
            refused("event_register", &["7", "castle_defence_war"]).await,
            gone
        );
    }
}
