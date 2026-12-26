//! The GM commands of the admin API (Phase 2 Task 29; spec 14, K113 Q11, plan T29-1/T29-3).
//!
//! The admin API and the in-game GM panel share one command path: [`ro_game::gm::GmCommand`],
//! carried out by [`ro_game::gm::execute`] through World to the target's instance. A command that
//! changes a player answers `{"accepted": true, "completed": false}`: the target's instance has
//! queued it, its client learns of it in that instance's next replicate phase.
//!
//! | Route | Arguments | GM command |
//! |---|---|---|
//! | `GET /cmd/players` | | the players in the game |
//! | `POST /cmd/teleport` | `<character> <x> <y> <z> [zone]` | `Teleport` (another zone needs Task 27); a dead character is refused ("move into zone N refused: the character is dead", final re-review N-1 and its follow-up) |
//! | `POST /cmd/notice` | `<text...>` | a global `Notice` (the clan-socket banner to every verified clan socket) |
//! | `POST /cmd/kick` | `<character>` | `Disconnect` (a leave with the final save) |
//! | `POST /cmd/channel` | `<character> <channel>` | `Channel`: the client's channel change path (Task 28), cooldown included; it answers with World's answer (accepted once World issued the change; a full channel, the cooldown or the instance's unknown and same channel are refusals, and so is a dead character: final re-review N-1) |
//! | `POST /cmd/authority` | `<login> <value>` | sets the account's authority, applied at its next login |
//! | `POST /cmd/summon` | `<character> <to-character>` | development only: `Summon`; between two channels of one zone the GM's channel move (no cooldown; a full channel is refused, Task 28 fix round 1); a dead character is refused, within its instance too |
//! | `POST /cmd/speed_limit_override` | `<character> <cm/s or off>` | development only: the speed check's limit |
//! | `POST /cmd/spawn` | `<character> <npc> [count] [x y z]` | Phase 3: `SpawnMonster` in the character's instance, where it stands or at the position; answers `{"spawned": n}` |
//! | `POST /cmd/kill` | `<character> [npc actor id]` | Phase 3: `KillPlayer`, or `KillNpc` of the spawned NPC of that actor id in the character's instance |
//! | `POST /cmd/level` | `<character> <level>` | Phase 3: `SetLevel` (1 to `LevelCap`) |
//! | `POST /cmd/class` | `<character> <class>` | Phase 3: `SetClass` (an `EPlayerClass` value) |
//! | `POST /cmd/give_item` | `<character> <item> [count]` | Phase 3: `GiveItem`, an Exchange of the character's instance; an offline character is refused ("log in first") |
//! | `POST /cmd/gold` | `<character> <amount>` | Phase 3: `GiveGold` (negative: taken), an Exchange of the character's instance; an offline character is refused ("log in first") |
//! | `POST /cmd/inspect` | `<character> [npc actor id]` | Phase 3: `InspectTarget`, the values of the character or of a spawned NPC in its instance |
//! | `POST /cmd/inventory` | `<character>` | Phase 3: `UserInventory`, the character's items and gold |
//! | `POST /cmd/premium_give` | `<character> <kind> <hours>` | Phase 4: `Premium`: so many more hours of a premium (`content.premium_type`: 1 Elite, 2 Royal, 3 Farm, 4 XP, 5 Battle, 6 Craft); an offline character is refused |
//! | `POST /cmd/premium_complete` | `<character> <hours>` | Phase 4: `Premium`: the three premiums of a "Complete" (Farm, XP, Battle) |
//! | `POST /cmd/premium_switch` | `<character> <kind>` | Phase 4: `Premium`: the owned premium becomes the active one, without the player's cooldown |
//! | `POST /cmd/premium_remove` | `<character> <kind>` | Phase 4: `Premium`: the premium is taken away |
//! | `POST /cmd/reloadlua` | | Phase 5: the quest scripts are read again and checked; every instance takes them over at the start of one of its next ticks. A broken file is named with its line, and nothing changes ([`crate::quest_scripts`]) |
//!
//! The event commands stand in [`events`], those of the rankings and the king's titles in [`ranking`], and the
//! one of the dungeon entries in [`dungeons`].
//!
//! **Loopback only (R-SEC-2).** The commands exist only when the admin API listens on loopback
//! ([`register_gm_commands`]); the development-only routes ([`DEVELOPMENT_ROUTES`]) only in
//! development, and their handlers refuse again in production at call time. Every call writes one
//! `admin:` audit line: done, refused, not confirmed, or cut off at the admin API's time limit.
//!
//! **The GM panel's other-instance calls** go to the task of [`spawn_gm_forward`], which carries
//! them out by the same path ([`ro_game::gm::execute_call`]) and writes one audit line with the
//! call's arguments.

pub mod dungeons;
pub mod events;
mod parse;
pub mod ranking;

pub use parse::{
    parse_channel, parse_class, parse_give_item, parse_gold, parse_inspect, parse_inventory,
    parse_kick, parse_kill, parse_level, parse_notice, parse_players, parse_premium_complete,
    parse_premium_give, parse_premium_remove, parse_premium_switch, parse_spawn,
    parse_speed_limit_override, parse_summon, parse_teleport,
};

use crate::logging::subsystem;
use ro_admin::{AdminError, CommandHandler, CommandRegistry, View};
use ro_db::AccountAuthority;
pub use ro_game::gm::MAX_NOTICE_CHARS;
use ro_game::gm::{GmCommand, GmContext, GmError, GmForward, GmOutcome, execute, execute_call};
use ro_game::world::PeerCharacter;
use ro_protocol::enums::AuthorityTypes as Authority;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::mpsc;

/// The routes only a development server has (R-SEC-2): `summon` (T29-3: E2E sessions put two
/// characters together) and `speed_limit_override` (Task 32's live correction check).
pub const DEVELOPMENT_ROUTES: [&str; 2] = ["summon", "speed_limit_override"];

/// The Phase 3 routes (plan Task 32) and their parsers: every one is a GM command of
/// [`ro_game::gm::GmCommand`], carried out by the same path as the GM panel's calls.
pub const PHASE3_ROUTES: [(&str, Parser); 8] = [
    ("spawn", parse_spawn),
    ("kill", parse_kill),
    ("level", parse_level),
    ("class", parse_class),
    ("give_item", parse_give_item),
    ("gold", parse_gold),
    ("inspect", parse_inspect),
    ("inventory", parse_inventory),
];

/// The Phase 4 routes: the premiums of a character's account (Task 14).
pub const PHASE4_ROUTES: [(&str, Parser); 4] = [
    ("premium_give", parse_premium_give),
    ("premium_complete", parse_premium_complete),
    ("premium_switch", parse_premium_switch),
    ("premium_remove", parse_premium_remove),
];

/// How many forwarded GM panel calls may wait for World at once; a fuller queue drops the call
/// (logged by the instance).
pub const GM_FORWARD_QUEUE: usize = 64;

/// Registers the GM commands when the admin API listens on loopback; the development-only ones
/// only for a development server (`gm.development`). Returns whether they were registered.
///
/// # Errors
/// A name or view that is already registered.
pub fn register_gm_commands<A>(
    registry: &mut CommandRegistry,
    gm: &GmContext,
    accounts: Arc<A>,
    admin_bind: SocketAddr,
) -> Result<bool, AdminError>
where
    A: AccountAuthority + 'static,
{
    if !admin_bind.ip().to_canonical().is_loopback() {
        return Ok(false);
    }
    registry.register_view(View::Players, gm_handler(gm, "players", parse_players))?;
    registry.register("teleport", gm_handler(gm, "teleport", parse_teleport))?;
    registry.register("notice", gm_handler(gm, "notice", parse_notice))?;
    registry.register("kick", gm_handler(gm, "kick", parse_kick))?;
    registry.register("channel", gm_handler(gm, "channel", parse_channel))?;
    registry.register("authority", authority_handler(accounts))?;
    for (name, parse) in PHASE3_ROUTES.into_iter().chain(PHASE4_ROUTES) {
        registry.register(name, gm_handler(gm, name, parse))?;
    }
    if gm.development {
        registry.register("summon", gm_handler(gm, "summon", parse_summon))?;
        registry.register(
            "speed_limit_override",
            gm_handler(gm, "speed_limit_override", parse_speed_limit_override),
        )?;
    }
    Ok(true)
}

/// Starts the task that carries out the GM panel's calls whose target is not in the GM's
/// instance; returns where the instances send them.
pub fn spawn_gm_forward(gm: GmContext) -> mpsc::Sender<GmForward> {
    let (tx, mut rx) = mpsc::channel::<GmForward>(GM_FORWARD_QUEUE);
    tokio::spawn(async move {
        while let Some(forward) = rx.recv().await {
            let gm_character = forward.gm.0;
            let rpc = forward.call.rpc();
            // Ids, kinds and counts only: never the name the GM typed, a notice's text or a player's
            // items (review m-1, K125, R-SEC-1); `ro-game` logs the resolved target's id.
            match execute_call(&gm, forward).await {
                Ok(outcome) => {
                    let (outcome, count) = outcome.summary();
                    tracing::info!(
                        target: subsystem::ADMIN,
                        gm_character_id = gm_character,
                        rpc,
                        outcome,
                        count,
                        "GM panel call carried out"
                    );
                }
                Err(why) => tracing::info!(
                    target: subsystem::ADMIN,
                    gm_character_id = gm_character,
                    rpc,
                    refused = why.kind(),
                    "GM panel call refused"
                ),
            }
        }
    });
    tx
}

/// The parser of a route's arguments: the GM command, or the usage text.
pub type Parser = fn(&[String]) -> Result<GmCommand, String>;

/// The handler of the GM route `name`: parses the arguments with `parse`, carries the command out
/// ([`execute`]) and writes one audit line. A development-only route ([`DEVELOPMENT_ROUTES`])
/// refuses at call time on a production server (R-SEC-2), whether or not it was registered.
pub fn gm_handler(gm: &GmContext, name: &'static str, parse: Parser) -> CommandHandler {
    let gm = gm.clone();
    Arc::new(move |args| {
        let gm = gm.clone();
        Box::pin(async move {
            let audit = AuditLine::new(name, &args);
            let outcome = if DEVELOPMENT_ROUTES.contains(&name) && !gm.development {
                Err(GmError::DevelopmentOnly.to_string())
            } else {
                match parse(&args) {
                    Ok(command) => execute(&gm, command)
                        .await
                        .map(|o| outcome_json(&o))
                        .map_err(|e: GmError| e.to_string()),
                    Err(usage) => Err(usage),
                }
            };
            audit.write(&outcome);
            outcome
        })
    })
}

/// The handler of `authority <login> <value>` ([`set_authority`]) with its audit line.
pub fn authority_handler<A>(accounts: Arc<A>) -> CommandHandler
where
    A: AccountAuthority + 'static,
{
    Arc::new(move |args| {
        let accounts = Arc::clone(&accounts);
        Box::pin(async move {
            let audit = AuditLine::new("authority", &args);
            let outcome = set_authority(accounts.as_ref(), &args).await;
            audit.write(&outcome);
            outcome
        })
    })
}

/// `authority <login> <value>`: the value must be one of the client's `AuthorityTypes`.
pub async fn set_authority<A: AccountAuthority>(
    accounts: &A,
    args: &[String],
) -> Result<Value, String> {
    let [login, value] = args else {
        return Err("usage: authority <login> <value>".to_owned());
    };
    let authority = value
        .parse::<u8>()
        .ok()
        .and_then(|v| Authority::try_from(v).ok())
        .ok_or_else(|| format!("`{value}` is no authority value (AuthorityTypes)"))?;
    let raw = i32::from(u8::from(authority));
    let account = accounts
        .set_authority(login, raw)
        .await
        .map_err(|e| format!("the database refused it: {e}"))?
        .ok_or_else(|| format!("no account `{login}`"))?;
    Ok(json!({
        "account_id": account.0,
        "authority": raw,
        "applies": "at the account's next login",
    }))
}

/// Why a command that changes the database did not answer with success.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CommandFailure {
    /// Nothing was changed; the text is the caller's.
    Refused(String),
    /// The change may stand: its commit was sent and not confirmed, or its task was lost.
    NotConfirmed(String),
}

impl From<String> for CommandFailure {
    fn from(text: String) -> Self {
        Self::Refused(text)
    }
}

impl CommandFailure {
    /// The text for the caller.
    pub(crate) fn into_text(self) -> String {
        match self {
            Self::Refused(text) | Self::NotConfirmed(text) => text,
        }
    }
}

/// The one audit line of a call: ids, kinds and counts only (final review B m-5; K125, R-SEC-1,
/// R-LOG-8). The arguments the route's parser reads as numbers (character ids, item ids, counts,
/// coordinates, an authority value; [`parse::reads_number`]) are written as typed; of every other
/// argument (a login, a notice's text) only its length in characters, whatever its shape (final
/// re-review N-3); done, the account id the answer names. A refusal's text is not written: it
/// quotes the arguments (`no account `<login>``); the caller has it.
///
/// Made before the work and dropped without [`AuditLine::write`], it writes that the outcome is not
/// known: the admin API drops a handler at its time limit, and the command may have been carried
/// out (area review M-3).
pub(crate) struct AuditLine {
    command: &'static str,
    numbers: String,
    text_chars: usize,
    written: bool,
}

impl AuditLine {
    /// The line of a call of `command` with `args`.
    pub(crate) fn new(command: &'static str, args: &[String]) -> Self {
        let (numbers, text_chars) = audit_arguments(command, args);
        Self {
            command,
            numbers,
            text_chars,
            written: false,
        }
    }

    /// Writes the line of a command whose failure tells a refusal from an unconfirmed change
    /// (re-review N-6); returns the outcome with the caller's text.
    pub(crate) fn settle(self, outcome: Result<Value, CommandFailure>) -> Result<Value, String> {
        if matches!(outcome, Err(CommandFailure::NotConfirmed(_))) {
            self.not_confirmed();
            return outcome.map_err(CommandFailure::into_text);
        }
        let outcome = outcome.map_err(CommandFailure::into_text);
        self.write(&outcome);
        outcome
    }

    fn not_confirmed(mut self) {
        self.written = true;
        tracing::warn!(
            target: subsystem::ADMIN,
            command = self.command,
            numbers = %self.numbers,
            text_chars = self.text_chars,
            "GM command not confirmed, it may have been carried out"
        );
    }

    /// Writes the line with the call's outcome.
    pub(crate) fn write(mut self, outcome: &Result<Value, String>) {
        self.written = true;
        match outcome {
            Ok(answer) => {
                let account_id = answer.get("account_id").and_then(Value::as_i64);
                tracing::info!(
                    target: subsystem::ADMIN,
                    command = self.command,
                    numbers = %self.numbers,
                    text_chars = self.text_chars,
                    account_id,
                    "GM command done"
                );
            }
            Err(_) => tracing::info!(
                target: subsystem::ADMIN,
                command = self.command,
                numbers = %self.numbers,
                text_chars = self.text_chars,
                "GM command refused"
            ),
        }
    }
}

impl Drop for AuditLine {
    fn drop(&mut self) {
        if !self.written {
            tracing::warn!(
                target: subsystem::ADMIN,
                command = self.command,
                numbers = %self.numbers,
                text_chars = self.text_chars,
                "GM command cut off, its outcome not known"
            );
        }
    }
}

/// The arguments of route `command` an audit line may carry: those its parser reads as numbers,
/// when they are numbers, as typed (joined by spaces), and the count of the characters of the
/// others.
fn audit_arguments(command: &str, args: &[String]) -> (String, usize) {
    let mut numbers = Vec::new();
    let mut text_chars = 0_usize;
    for (index, arg) in args.iter().enumerate() {
        if parse::reads_number(command, index) && arg.parse::<f64>().is_ok_and(f64::is_finite) {
            numbers.push(arg.as_str());
        } else {
            text_chars = text_chars.saturating_add(arg.chars().count());
        }
    }
    (numbers.join(" "), text_chars)
}

/// The JSON answer of an outcome.
pub fn outcome_json(outcome: &GmOutcome) -> Value {
    match outcome {
        GmOutcome::Players(players) => Value::Array(players.iter().map(player_json).collect()),
        GmOutcome::Accepted => json!({ "accepted": true, "completed": false }),
        GmOutcome::NoticeSent { players } => json!({ "players": players }),
        GmOutcome::UserInfo(player) => player_json(player),
        GmOutcome::Spawned { count } => json!({ "spawned": count }),
        GmOutcome::Inspected(report) => json!({
            "name": report.name,
            "actor_id": report.actor_id,
            "npc_id": report.npc.map(|n| n.0),
            "level": report.level,
            "health": report.health.0,
            "max_health": report.health.1,
            "mana": report.mana.0,
            "max_mana": report.mana.1,
            "alive": report.alive,
            "position": [report.position.x, report.position.y, report.position.z],
        }),
        GmOutcome::Inventory(view) => json!({
            "gold": view.gold.0,
            "items": view.items.iter().map(|held| json!({
                "container": held.container,
                "slot": held.slot,
                "item_id": held.item.0,
                "amount": held.amount,
            })).collect::<Vec<_>>(),
        }),
    }
}

fn player_json(p: &PeerCharacter) -> Value {
    json!({
        "character_id": p.character.0,
        "name": p.name,
        "account_id": p.account.0,
        "authority": p.authority,
        "nation": p.nation,
        "instance_id": p.instance.0,
        "zone": p.zone.0,
        "zone_number": p.zone_number,
    })
}
