//! Punishments on the server (Phase 6 Task 19): **the one way** a GM gives and lifts one ([`Moderation::change`]),
//! and the mutes of the chat ([`ChatPresence`]).
//!
//! Every GM function that punishes goes through [`Moderation::change`], whatever carries it: the admin API
//! here, the GM's typed commands (`/Mute`, `/DisableAttack`, `/Banned` and their `Un…`, [`Moderation::typed`],
//! G-P8-56) and the jail (`ro_db::jail`, which calls Phase 6's entry point in its own transaction). It verifies the caller at every call from the row of its account, in the
//! transaction of the change (K240 (5)), writes one line of the audit log for every order, refused ones
//! included, and then tells World, which gives the punishment to the player that is in the game.
//!
//! | Route (loopback only, as every GM command) | Arguments |
//! |---|---|
//! | `POST /cmd/punish` | `<gm login> <account or character> <id> <kind> <minutes or forever> [machine]`; `machine` (an account's only) sets `AffectHardware`: the punishment holds for every account that played on one of the account's machines (Q6, Phase 8 Task 20); the kinds are those of `EPunishmentTypes`: 1 login, 2 chat, 3 whispers, 4 chat but whispers, 6 trade and merchant, 7 trade, 8 merchant, 21 party, 24 everything but the login |
//! | `POST /cmd/pardon` | `<gm login> <punishment id>` |
//!
//! A GM's event ban counted in events (K413 (3)) has its own route: [`event_ban`].

pub mod event_ban;

use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};
use ro_admin::CommandHandler;
use ro_db::moderation::{
    PgModeration, PunishmentChange, PunishmentChanged, PunishmentOrder, PunishmentOwner,
    PunishmentRefusal,
};
use ro_db::{AccountRepo, DbError};
use ro_game::gm::{BanNotice, GmError, GmOutcome, Sanction, SanctionOrder};
use ro_game::moderation::punishment::{Forbidden, Punishments, known_kind};
use ro_game::world::WorldHandle;
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_social::{Mute, MuteSink, MutedLines};
use ro_util::{AccountId, CharacterId, Clock};
use serde_json::{Value, json};

use crate::admin_commands::{AuditLine, CommandFailure};
use crate::logging::subsystem;
use crate::wiring::PresenceTarget;

/// Why an order was not carried out.
#[derive(Debug, thiserror::Error)]
pub enum ModerationError {
    /// Refused; nothing changed.
    #[error(transparent)]
    Refused(#[from] PunishmentRefusal),
    /// The kind is no punishment.
    #[error("there is no such kind of punishment")]
    Kind,
    /// The database failed before the commit; nothing changed.
    #[error("the database failed: {0}")]
    Db(DbError),
    /// The commit was sent and not confirmed: the order may stand (P9-446).
    #[error("the commit was not confirmed, the order may stand: {0}")]
    NotConfirmed(DbError),
}

impl ModerationError {
    /// The error of a failed database call: an unconfirmed commit is told apart (P9-446).
    pub fn of_db(error: DbError) -> Self {
        match error {
            DbError::CommitUnknown(_) => Self::NotConfirmed(error),
            other => Self::Db(other),
        }
    }
}

/// What the admin route answers for `error`: an order that may stand is not confirmed, every other a
/// refusal (P9-446, as the other GM commands, re-review N-6).
pub(crate) fn command_failure(error: &ModerationError) -> CommandFailure {
    match error {
        ModerationError::NotConfirmed(_) => CommandFailure::NotConfirmed(error.to_string()),
        _ => CommandFailure::Refused(error.to_string()),
    }
}

/// Gives and lifts punishments (module documentation).
#[derive(Clone)]
pub struct Moderation {
    rows: PgModeration,
    world: WorldHandle,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for Moderation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Moderation").finish_non_exhaustive()
    }
}

impl Moderation {
    /// Over the punishments `rows` and `world`.
    pub fn new(rows: PgModeration, world: WorldHandle, clock: Arc<dyn Clock>) -> Self {
        Self { rows, world, clock }
    }

    /// The time of an order given now.
    pub fn now(&self) -> Timestamp {
        Timestamp::from_millisecond(self.clock.unix_millis()).unwrap_or(Timestamp::UNIX_EPOCH)
    }

    /// Carries out `order` of the account `gm`, which must be a full GM's.
    ///
    /// # Errors
    /// [`ModerationError`].
    pub async fn change(
        &self,
        gm: AccountId,
        order: PunishmentOrder,
    ) -> Result<PunishmentChanged, ModerationError> {
        let result = self.carry_out(gm, order).await;
        let (what, kind) = match order {
            PunishmentOrder::Give { kind, .. } => ("give", Some(kind)),
            PunishmentOrder::Lift { .. } => ("lift", None),
        };
        let gm_account_id = gm.0;
        match &result {
            Ok(changed) => tracing::info!(
                target: subsystem::ADMIN,
                gm_account_id,
                what,
                kind,
                punishment_id = changed.id,
                account_id = changed.account.0,
                character_id = changed.character.map(|character| character.0),
                "punishment changed"
            ),
            Err(error @ ModerationError::NotConfirmed(_)) => tracing::error!(
                target: subsystem::ADMIN,
                gm_account_id,
                what,
                kind,
                %error,
                "punishment change not confirmed, it may stand"
            ),
            Err(error) => tracing::warn!(
                target: subsystem::ADMIN,
                gm_account_id,
                what,
                kind,
                %error,
                "punishment not changed"
            ),
        }
        result
    }

    async fn carry_out(
        &self,
        gm: AccountId,
        order: PunishmentOrder,
    ) -> Result<PunishmentChanged, ModerationError> {
        if let PunishmentOrder::Give { kind, .. } = order
            && known_kind(kind).is_none()
        {
            return Err(ModerationError::Kind);
        }
        let change = PunishmentChange {
            gm,
            order,
            at: self.now(),
        };
        let changed = self
            .rows
            .change(&change)
            .await
            .map_err(ModerationError::of_db)??;
        // It stands in the database whatever World answers, and World logs what it could not do.
        if let Err(error) = self.world.punishments_changed(changed.account).await {
            tracing::error!(
                target: subsystem::ADMIN,
                account_id = changed.account.0,
                %error,
                "the punishment counts from the player's next entry on"
            );
        }
        Ok(changed)
    }
}

impl Moderation {
    /// A punishment command the full GM `gm` typed (G-P8-56, K293 (1)): `/Mute`, `/DisableAttack` and `/Banned`
    /// give one of the one store without an end, their `Un…` lift every open one of that owner and kind. The player
    /// is found by name in the database, in the game or not; whom it was about is noted in `whom` for the audit.
    /// The caller is verified at the change itself ([`Self::change`]). A second give while one is open writes
    /// nothing (ours). The answer is a line for the GM (guessed: the official one is not known). A ban given or
    /// lifted is also told to every player in the game with the character's stored name (K377 (2),
    /// `announce`); a refused command and a second `/Banned` tell nobody.
    ///
    /// # Errors
    /// [`GmError`].
    pub async fn typed(
        &self,
        gm: AccountId,
        order: &SanctionOrder,
        whom: &mut Option<(AccountId, CharacterId)>,
    ) -> Result<GmOutcome, GmError> {
        let name = &order.player;
        let Some(found) = self.rows.find_player(name).await.map_err(db)? else {
            return Err(GmError::UnknownName(name.clone()));
        };
        let (account, character) = (found.account, found.character);
        *whom = Some((account, character));
        let owner = if order.sanction.is_of_the_account() {
            PunishmentOwner::Account(account)
        } else {
            PunishmentOwner::Character(character)
        };
        let kind = i16::from(u8::from(order.sanction.kind()));
        let open = self
            .rows
            .open_of(owner, kind, self.now())
            .await
            .map_err(db)?;
        let (what, undo) = match order.sanction {
            Sanction::Mute => ("no chat", "UnMute"),
            Sanction::DisableAttack => ("no attack and no skill", "UnDisableAttack"),
            Sanction::Ban => ("no login of the account", "UnBanned"),
        };
        if order.give {
            if !open.is_empty() {
                return Ok(GmOutcome::Text(format!("{name}: {what} already.")));
            }
            let give = PunishmentOrder::Give {
                owner,
                kind,
                starts_at: self.now(),
                ends_at: None,
                machine: false,
            };
            self.change(gm, give).await.map_err(refused)?;
            self.announce(order.sanction, &found.name, true).await;
            return Ok(GmOutcome::Text(format!(
                "{name}: {what} from now on, until /{undo} {name}."
            )));
        }
        if open.is_empty() {
            return Err(GmError::Punishment(PunishmentRefusal::NotOpen));
        }
        for id in open {
            self.change(gm, PunishmentOrder::Lift { id })
                .await
                .map_err(refused)?;
        }
        self.announce(order.sanction, &found.name, false).await;
        Ok(GmOutcome::Text(format!("{name}: {what} no more.")))
    }

    /// K377 (2): a ban given (`is_banned`) or lifted goes to every player in the game, as `Client_CommandBan` or
    /// `Client_CommandUnBan` with the character's stored `name`, through World; the other punishments are told
    /// to nobody. It stands in the database whatever World answers.
    async fn announce(&self, sanction: Sanction, name: &str, is_banned: bool) {
        if !matches!(sanction, Sanction::Ban) {
            return;
        }
        let notice = BanNotice {
            name: name.to_owned(),
            is_banned,
        };
        match self.world.announce_ban(notice).await {
            Ok(instances) => tracing::info!(
                target: subsystem::ADMIN,
                is_banned,
                instances,
                "ban notice sent to every instance"
            ),
            Err(error) => tracing::error!(
                target: subsystem::ADMIN,
                is_banned,
                %error,
                "the ban notice reached no instance"
            ),
        }
    }
}

fn db(error: DbError) -> GmError {
    tracing::error!(target: subsystem::ADMIN, %error, "punishment: the database gives no answer");
    GmError::Unavailable("the database gives no answer".to_owned())
}

fn refused(error: ModerationError) -> GmError {
    match error {
        ModerationError::Refused(PunishmentRefusal::NotAGm) => GmError::NotAGm,
        ModerationError::Refused(refusal) => GmError::Punishment(refusal),
        ModerationError::Kind => GmError::OutOfRange("kind"),
        ModerationError::Db(error) => db(error),
        // The order may stand (P9-446): the GM looks before giving it again.
        ModerationError::NotConfirmed(error) => {
            tracing::error!(target: subsystem::ADMIN, %error, "punishment: the commit was not confirmed");
            GmError::Unavailable("the database did not confirm the order: it may stand".to_owned())
        }
    }
}

const PUNISH_USAGE: &str =
    "usage: punish <gm login> <account|character> <id> <kind> <minutes|forever> [machine]";
/// The last word of `punish` that sets `AffectHardware`.
const MACHINE_WORD: &str = "machine";
const PARDON_USAGE: &str = "usage: pardon <gm login> <punishment id>";

/// The order of `punish` (its arguments after the GM), given at `now`.
///
/// # Errors
/// The usage.
pub fn parse_punish(args: &[String], now: Timestamp) -> Result<PunishmentOrder, String> {
    let usage = || PUNISH_USAGE.to_owned();
    let (whose, id, kind, lasts, machine) = match args {
        [whose, id, kind, lasts] => (whose, id, kind, lasts, false),
        [whose, id, kind, lasts, word] if word == MACHINE_WORD && whose == "account" => {
            (whose, id, kind, lasts, true)
        }
        _ => return Err(usage()),
    };
    let id = id.parse::<i64>().ok().filter(|id| *id > 0);
    let id = id.ok_or_else(usage)?;
    let owner = match whose.as_str() {
        "account" => PunishmentOwner::Account(AccountId(id)),
        "character" => PunishmentOwner::Character(CharacterId(id)),
        _ => return Err(usage()),
    };
    let ends_at = if lasts == "forever" {
        None
    } else {
        let minutes = lasts.parse::<i64>().ok().filter(|minutes| *minutes > 0);
        let end = minutes
            .and_then(|minutes| minutes.checked_mul(60))
            .and_then(|seconds| now.checked_add(SignedDuration::from_secs(seconds)).ok());
        Some(end.ok_or_else(usage)?)
    };
    Ok(PunishmentOrder::Give {
        owner,
        kind: kind.parse().map_err(|_| usage())?,
        starts_at: now,
        ends_at,
        machine,
    })
}

fn parse_pardon(args: &[String]) -> Result<PunishmentOrder, String> {
    match args {
        [id] => id
            .parse()
            .map(|id| PunishmentOrder::Lift { id })
            .map_err(|_| PARDON_USAGE.to_owned()),
        _ => Err(PARDON_USAGE.to_owned()),
    }
}

/// The handler of `punish` or `pardon`.
pub(crate) fn handler<A: AccountRepo + 'static>(
    name: &'static str,
    moderation: Moderation,
    accounts: Arc<A>,
) -> CommandHandler {
    Arc::new(move |args| {
        let moderation = moderation.clone();
        let accounts = Arc::clone(&accounts);
        Box::pin(async move {
            let audit = AuditLine::new(name, &args);
            let outcome = carry_out(name, &moderation, accounts.as_ref(), &args).await;
            // An unconfirmed commit is written as such, not as a refusal (P9-446).
            audit.settle(outcome)
        })
    })
}

async fn carry_out<A: AccountRepo>(
    name: &str,
    moderation: &Moderation,
    accounts: &A,
    args: &[String],
) -> Result<Value, CommandFailure> {
    let is_punish = name == PUNISH_COMMAND;
    let usage = if is_punish {
        PUNISH_USAGE
    } else {
        PARDON_USAGE
    };
    let (login, rest) = args.split_first().ok_or_else(|| usage.to_owned())?;
    let order = if is_punish {
        parse_punish(rest, moderation.now())?
    } else {
        parse_pardon(rest)?
    };
    let gm = accounts
        .find_by_login(login)
        .await
        .map_err(|error| format!("the database failed: {error}"))?
        // Who is nobody is no GM.
        .ok_or_else(|| PunishmentRefusal::NotAGm.to_string())?;
    let changed = moderation
        .change(gm.id, order)
        .await
        .map_err(|error| command_failure(&error))?;
    Ok(json!({
        "punishment_id": changed.id,
        "account_id": changed.account.0,
        "character_id": changed.character.map(|character| character.0),
    }))
}

/// The admin command that gives a punishment.
pub const PUNISH_COMMAND: &str = "punish";
/// The admin command that lifts one.
pub const PARDON_COMMAND: &str = "pardon";

/// The mutes `punishments` hold for the chat, whose clock reads `instant` when the wall clock reads `now`.
/// Ended ones are left out.
pub fn mutes_of(punishments: &Punishments, now: Timestamp, instant: Instant) -> Vec<Mute> {
    let at = |time: Timestamp| {
        let ahead = Duration::try_from(time.duration_since(now)).ok();
        // Before now, or further away than the clock counts.
        ahead.and_then(|ahead| instant.checked_add(ahead))
    };
    punishments
        .mutes()
        .filter(|row| row.ends_at.is_none_or(|end| end > now))
        .map(|row| Mute {
            lines: match row.kind {
                Kind::ChatWhisperPunishment => MutedLines::Whispers,
                Kind::ChatWithoutWhisperPunishment => MutedLines::AllButWhispers,
                _ => MutedLines::All,
            },
            from: at(row.starts_at),
            until: row.ends_at.and_then(at),
        })
        .collect()
}

/// Who receives the mutes of the players: the chat task, a recorder in the tests.
pub trait MuteTarget: Send + Sync {
    /// `mutes` are all mutes of `character` from now on.
    fn set(&self, character: i64, mutes: Vec<Mute>) -> impl Future<Output = ()> + Send;
}

impl MuteTarget for MuteSink {
    fn set(&self, character: i64, mutes: Vec<Mute>) -> impl Future<Output = ()> + Send {
        MuteSink::set(self, character, mutes)
    }
}

/// World's presence updates on their way to the chat task: the mutes of a player go first, so its first line
/// is judged with them. World answers from memory. An update comes at every entry and after every change of the
/// punishments.
#[derive(Clone)]
pub struct ChatPresence<P, M> {
    world: WorldHandle,
    presence: P,
    mutes: M,
    clock: Arc<dyn Clock>,
}

impl<P, M: MuteTarget> ChatPresence<P, M> {
    /// To the chat task behind the two sinks.
    pub fn new(world: WorldHandle, presence: P, mutes: M, clock: Arc<dyn Clock>) -> Self {
        Self {
            world,
            presence,
            mutes,
            clock,
        }
    }

    async fn mute(&self, character: i64) {
        match self.world.punishments_of(CharacterId(character)).await {
            Ok(Some(punishments)) => {
                let now = Timestamp::from_millisecond(self.clock.unix_millis())
                    .unwrap_or(Timestamp::UNIX_EPOCH);
                let mutes = mutes_of(&punishments, now, Instant::now());
                self.mutes.set(character, mutes).await;
            }
            // Gone again: its next entry says it anew.
            Ok(None) => {}
            Err(error) => {
                tracing::debug!(target: subsystem::SOCIAL, %error, "mutes not asked: world is closed");
            }
        }
    }
}

impl<P: PresenceTarget + Send + Sync, M: MuteTarget> PresenceTarget for ChatPresence<P, M> {
    async fn update(&self, update: ro_social::PresenceUpdate) {
        if matches!(update.presence, ro_social::Presence::Online { .. }) {
            self.mute(update.character).await;
        }
        self.presence.update(update).await;
    }

    async fn resync(&self) {
        // The lost updates may have carried mutes.
        for player in self.world.players().await.unwrap_or_default() {
            self.mute(player.character.0).await;
        }
        self.presence.resync().await;
    }
}

/// Whether a player in the game may not do `what` now; the player is told by the game then. For the requests
/// that come over the clan socket. Who is not in the game is not judged here: the services ask for that
/// themselves.
pub async fn is_refused(
    world: &WorldHandle,
    clock: &dyn Clock,
    character: CharacterId,
    what: Forbidden,
) -> bool {
    let now = Timestamp::from_millisecond(clock.unix_millis()).unwrap_or(Timestamp::UNIX_EPOCH);
    let found = world.punishments_of(character).await.ok().flatten();
    let is_refused = found.is_some_and(|punishments| punishments.forbids(what, now));
    if is_refused {
        let word = ro_game::social::SocialInput::Forbidden(what);
        world.try_social(character, None, word);
    }
    is_refused
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;
    use ro_db::moderation::PunishmentRow;

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + second).unwrap()
    }

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    /// P9-446: an order whose commit was not confirmed is told as one that may stand (written through the
    /// audit line's `settle`), never as refused; a database failure before the commit is a refusal.
    #[test]
    fn an_unconfirmed_commit_is_no_refusal() {
        let unknown = DbError::CommitUnknown(sqlx::Error::PoolClosed);
        assert!(matches!(
            ModerationError::of_db(unknown),
            ModerationError::NotConfirmed(_)
        ));
        let before = DbError::Query(sqlx::Error::RowNotFound);
        assert!(matches!(
            ModerationError::of_db(before),
            ModerationError::Db(_)
        ));
        let failure = |error: ModerationError| command_failure(&error);
        assert!(matches!(
            failure(ModerationError::of_db(DbError::CommitUnknown(
                sqlx::Error::PoolClosed
            ))),
            CommandFailure::NotConfirmed(_)
        ));
        assert!(matches!(
            failure(ModerationError::Kind),
            CommandFailure::Refused(_)
        ));
    }

    #[test]
    fn an_order_names_whom_what_and_how_long() {
        let order = |owner, kind, ends_at, machine| PunishmentOrder::Give {
            owner,
            kind,
            starts_at: at(0),
            ends_at,
            machine,
        };
        let give = |owner, kind, ends_at| order(owner, kind, ends_at, false);
        let account = PunishmentOwner::Account(AccountId(7));
        let character = PunishmentOwner::Character(CharacterId(70));
        for (line, expected) in [
            ("account 7 1 forever", give(account, 1, None)),
            ("character 70 2 10", give(character, 2, Some(at(600)))),
            ("account 7 1 forever machine", order(account, 1, None, true)),
        ] {
            assert_eq!(parse_punish(&words(line), at(0)), Ok(expected), "{line}");
        }
        for line in [
            "",
            "account 7 1",
            "guild 7 1 10",
            "account 0 1 10",
            "account x 1 10",
            "account 7 chat 10",
            "account 7 1 0",
            "account 7 1 -5",
            "account 7 1 9223372036854775807",
            "account 7 1 10 more",
            "character 70 1 forever machine",
            "account 7 1 forever machines",
        ] {
            assert!(parse_punish(&words(line), at(0)).is_err(), "{line}");
        }
        assert_eq!(
            parse_pardon(&words("12")),
            Ok(PunishmentOrder::Lift { id: 12 })
        );
        assert!(parse_pardon(&words("")).is_err() && parse_pardon(&words("x")).is_err());
    }

    #[test]
    fn mutes_keep_their_times_on_the_clock_of_the_chat() {
        let row = |kind: Kind, from, until: Option<i64>| PunishmentRow {
            affect_ip: false,
            affect_hardware: false,
            id: 1,
            owner: PunishmentOwner::Character(CharacterId(70)),
            kind: i16::from(u8::from(kind)),
            starts_at: at(from),
            ends_at: until.map(at),
        };
        let punishments = Punishments::from_rows(&[
            row(Kind::ChatPunishment, -50, Some(10)),
            row(Kind::ChatWhisperPunishment, 20, None),
            row(Kind::ChatWithoutWhisperPunishment, -9, Some(0)),
            row(Kind::TradePunishment, 0, None),
        ]);
        let instant = Instant::now();
        let mute = |lines, from: Option<u64>, until: Option<u64>| Mute {
            lines,
            from: from.map(|s| instant + Duration::from_secs(s)),
            until: until.map(|s| instant + Duration::from_secs(s)),
        };
        assert_eq!(
            mutes_of(&punishments, at(0), instant),
            [
                mute(MutedLines::All, None, Some(10)),
                mute(MutedLines::Whispers, Some(20), None),
            ]
        );
    }
}
