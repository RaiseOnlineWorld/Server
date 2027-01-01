//! `game.account_event`: what happened to an account (`docs/data/tables/account_event.md`, Phase 8
//! Task 12). Append-only: this module inserts and reads, it has no update and no delete.
//!
//! The rows are rare and durable (K171): a login, a changed password, a decision about the account. No
//! password, address or hardware id is ever written ([`NewAccountEvent`] has no place for one).

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId};
use sqlx::PgPool;

use super::timestamp;
use crate::DbError;

mod kicks;

pub use kicks::{KickEntry, KickToClear};

/// `account_event.kind`. A new kind is added here and in the table document; a number is never given
/// out twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i16)]
pub enum AccountEventKind {
    /// The player was disconnected.
    Kick = 1,
    /// A punishment began.
    PunishmentGiven = 2,
    /// A punishment was lifted.
    PunishmentLifted = 3,
    /// The account's authority changed.
    AuthorityChanged = 4,
    /// A captcha was solved.
    CaptchaPassed = 5,
    /// A captcha was not solved.
    CaptchaFailed = 6,
    /// Another player reported the account.
    PlayerReport = 7,
    /// The item protection password was changed with the old one.
    SealPasswordChanged = 8,
    /// The account password was changed.
    PasswordChanged = 9,
    /// A GM command changed the account or its characters.
    GmCommand = 10,
    /// The account (a GM's) edited content.
    ContentEdited = 11,
    /// A login of the game.
    GameLogin = 12,
    /// A login of the web panel.
    PanelLogin = 13,
    /// The reset of a forgotten protection password was asked for (K233 (3)).
    SealResetRequested = 14,
    /// That reset was stopped.
    SealResetStopped = 15,
    /// That reset ended with a new protection password.
    SealResetDone = 16,
    /// A gift of the web shop was refused (K223 (2)).
    GiftRefused = 17,
    /// A character was given away under a code (K245 (1)).
    CharacterGiven = 18,
    /// It was taken back.
    CharacterTakenBack = 19,
    /// It went to another account.
    CharacterLeft = 20,
    /// It came from another account.
    CharacterCame = 21,
    /// A GM found the account's kicks up to this time to be our fault (G-P8-53): they no longer count, neither
    /// on the GMs' list nor after a restart.
    KicksCleared = 22,
    /// A setup of the two-factor authentication began in the panel: a new secret waits for its first code
    /// (K412 (2)).
    TwoFactorSetupStarted = 23,
    /// The two-factor authentication was switched on: the item lock asks its code from now on.
    TwoFactorEnabled = 24,
    /// It was switched off.
    TwoFactorDisabled = 25,
}

impl AccountEventKind {
    /// Every kind.
    pub const ALL: [Self; 25] = [
        Self::Kick,
        Self::PunishmentGiven,
        Self::PunishmentLifted,
        Self::AuthorityChanged,
        Self::CaptchaPassed,
        Self::CaptchaFailed,
        Self::PlayerReport,
        Self::SealPasswordChanged,
        Self::PasswordChanged,
        Self::GmCommand,
        Self::ContentEdited,
        Self::GameLogin,
        Self::PanelLogin,
        Self::SealResetRequested,
        Self::SealResetStopped,
        Self::SealResetDone,
        Self::GiftRefused,
        Self::CharacterGiven,
        Self::CharacterTakenBack,
        Self::CharacterLeft,
        Self::CharacterCame,
        Self::KicksCleared,
        Self::TwoFactorSetupStarted,
        Self::TwoFactorEnabled,
        Self::TwoFactorDisabled,
    ];

    /// The kinds the owner of the account may read: its logins and what was done with its passwords and
    /// gifts. A report by another player, for example, is not among them.
    pub const FOR_OWNER: [Self; 15] = [
        Self::GameLogin,
        Self::PanelLogin,
        Self::PasswordChanged,
        Self::SealPasswordChanged,
        Self::SealResetRequested,
        Self::SealResetStopped,
        Self::SealResetDone,
        Self::GiftRefused,
        Self::CharacterGiven,
        Self::CharacterTakenBack,
        Self::CharacterLeft,
        Self::CharacterCame,
        Self::TwoFactorSetupStarted,
        Self::TwoFactorEnabled,
        Self::TwoFactorDisabled,
    ];

    /// The stored number.
    pub const fn code(self) -> i16 {
        self as i16
    }

    /// The kind with this number.
    pub fn from_code(code: i16) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }
}

/// `account_event.source`: where the event came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i16)]
pub enum AccountEventSource {
    /// A rule of the server.
    Policy = 1,
    /// A GM in the game.
    Gm = 2,
    /// The account web panel.
    Panel = 3,
    /// The admin API.
    Admin = 4,
    /// The game client.
    Game = 5,
}

impl AccountEventSource {
    /// The stored number.
    pub const fn code(self) -> i16 {
        self as i16
    }
}

/// An event of the account itself or of the server's rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewAccountEvent {
    /// The account it happened to.
    pub account: AccountId,
    /// What happened.
    pub kind: AccountEventKind,
    /// Where it came from.
    pub source: AccountEventSource,
    /// Server time (injected clock).
    pub at: Timestamp,
}

/// A kick that a rule of the server gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewKick {
    /// The kicked account.
    pub account: AccountId,
    /// The character it played.
    pub character: CharacterId,
    /// The violation behind it (enum `AccountViolationKind`).
    pub violation_kind: i16,
    /// How many violations filled the rule; at least 1.
    pub count: i32,
    /// The rule's reason, 1 to 200 characters.
    pub detail: String,
    /// Server time (injected clock).
    pub at: Timestamp,
}

/// Something a GM did ([`AccountEventKind::GmCommand`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewGmEvent {
    /// The account it was done to, or the GM's own.
    pub account: AccountId,
    /// The character it was done to.
    pub character: Option<CharacterId>,
    /// [`AccountEventSource::Gm`] or [`AccountEventSource::Admin`].
    pub source: AccountEventSource,
    /// The GM's account; `None` for the admin API.
    pub actor: Option<AccountId>,
    /// What and with what result, 1 to 200 characters; no name and no text of a player.
    pub detail: String,
    /// Server time (injected clock).
    pub at: Timestamp,
}

/// Something that happened to a player in the game: a report of another player, a captcha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPlayEvent {
    /// The account it happened to.
    pub account: AccountId,
    /// Its character.
    pub character: CharacterId,
    /// What.
    pub kind: AccountEventKind,
    /// The account of the player who reported.
    pub actor: Option<AccountId>,
    /// 1 to 200 characters; no name and no text of a player.
    pub detail: Option<String>,
    /// Server time (injected clock).
    pub at: Timestamp,
}

/// A stored kick of a rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KickRow {
    /// The kicked account.
    pub account: AccountId,
    /// The violation behind it.
    pub violation_kind: i16,
    /// When.
    pub at: Timestamp,
}

/// An event as its account's owner reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountEventRow {
    /// What happened.
    pub kind: AccountEventKind,
    /// When.
    pub at: Timestamp,
    /// A login's shortened address (K300 (3)); `None` for every other event and for a login written before.
    pub from: Option<AddressPrefix>,
}

/// How many days the rows of the logins are kept (K300 (3)).
pub const LOGIN_KEEP_DAYS: u16 = 90;

/// The first two parts of a login's address, all the account's history shows of it (K300 (3)): enough for
/// the owner to tell a strange network, not the address of a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressPrefix {
    /// The first two numbers of an IPv4 address.
    V4([u8; 2]),
    /// The first two groups of an IPv6 address.
    V6([u16; 2]),
}

impl AddressPrefix {
    /// The prefix of `address`; an IPv4 address carried in IPv6 is the IPv4 one.
    pub fn of(address: std::net::IpAddr) -> Self {
        match address.to_canonical() {
            std::net::IpAddr::V4(v4) => {
                let [a, b, _, _] = v4.octets();
                Self::V4([a, b])
            }
            std::net::IpAddr::V6(v6) => {
                let [a, b, ..] = v6.segments();
                Self::V6([a, b])
            }
        }
    }

    /// The text kept in `account_event.detail`: `192.168` or `2001:db8`.
    pub fn stored(self) -> String {
        match self {
            Self::V4([a, b]) => format!("{a}.{b}"),
            Self::V6([a, b]) => format!("{a:x}:{b:x}"),
        }
    }

    /// The prefix a stored text names; `None` for any other text.
    pub fn parse(text: &str) -> Option<Self> {
        if let Some((a, b)) = text.split_once('.') {
            return Some(Self::V4([a.parse().ok()?, b.parse().ok()?]));
        }
        let (a, b) = text.split_once(':')?;
        Some(Self::V6([
            u16::from_str_radix(a, 16).ok()?,
            u16::from_str_radix(b, 16).ok()?,
        ]))
    }
}

impl std::fmt::Display for AddressPrefix {
    /// `192.168.*.*` or `2001:db8:*`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::V4([a, b]) => write!(f, "{a}.{b}.*.*"),
            Self::V6([a, b]) => write!(f, "{a:x}:{b:x}:*"),
        }
    }
}

/// Writes `event` on the caller's connection or transaction.
pub(crate) async fn insert(
    tx: &mut sqlx::PgConnection,
    event: &NewAccountEvent,
) -> Result<(), DbError> {
    sqlx::query!(
        "INSERT INTO game.account_event (occurred_at, account_id, kind, source)
         VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond', $2, $3, $4)",
        event.at.as_microsecond(),
        event.account.0,
        event.kind.code(),
        event.source.code(),
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// The events of accounts on Postgres.
#[derive(Debug, Clone)]
pub struct PgAccountEvents {
    pool: PgPool,
}

impl PgAccountEvents {
    /// The events on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Writes an event that belongs to no other change.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn record(&self, event: &NewAccountEvent) -> Result<(), DbError> {
        let mut conn = self.pool.acquire().await?;
        insert(&mut conn, event).await
    }

    /// Writes a login (`GameLogin`, `PanelLogin`) with the shortened address it came from (K300 (3)); the
    /// whole address is never stored.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn record_login(
        &self,
        event: &NewAccountEvent,
        from: std::net::IpAddr,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO game.account_event (occurred_at, account_id, kind, source, detail)
             VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond', $2, $3, $4, $5)",
        )
        .bind(event.at.as_microsecond())
        .bind(event.account.0)
        .bind(event.kind.code())
        .bind(event.source.code())
        .bind(AddressPrefix::of(from).stored())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Removes the logins older than `keep_days` days, batch after batch, and returns how many went
    /// (K300 (3); through `game.purge_login_events`: the table is append-only for the server role).
    ///
    /// # Errors
    /// [`DbError`]; `keep_days` 0 is refused by the database.
    pub async fn purge_logins(&self, keep_days: u16) -> Result<u64, DbError> {
        let batch = super::economy_log::PURGE_BATCH;
        let batch_rows = i32::try_from(batch).unwrap_or(i32::MAX);
        let mut removed: u64 = 0;
        loop {
            let gone: i64 = sqlx::query_scalar("SELECT game.purge_login_events($1, $2)")
                .bind(i32::from(keep_days))
                .bind(batch_rows)
                .fetch_one(&self.pool)
                .await?;
            let gone = u64::try_from(gone).unwrap_or(0);
            removed = removed.saturating_add(gone);
            if gone < u64::from(batch) {
                return Ok(removed);
            }
        }
    }

    /// Writes a kick ([`AccountEventKind::Kick`], [`AccountEventSource::Policy`]).
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn record_kick(&self, kick: &NewKick) -> Result<(), DbError> {
        sqlx::query!(
            "INSERT INTO game.account_event
                 (occurred_at, account_id, character_id, kind, source, violation_kind, count, detail)
             VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond',
                     $2, $3, $4, $5, $6, $7, $8)",
            kick.at.as_microsecond(),
            kick.account.0,
            kick.character.0,
            AccountEventKind::Kick.code(),
            AccountEventSource::Policy.code(),
            kick.violation_kind,
            kick.count,
            kick.detail,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Writes what happened to a player in the game.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn record_play(&self, event: &NewPlayEvent) -> Result<(), DbError> {
        sqlx::query!(
            "INSERT INTO game.account_event
                 (occurred_at, account_id, character_id, kind, source, actor_account_id, detail)
             VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond',
                     $2, $3, $4, $5, $6, $7)",
            event.at.as_microsecond(),
            event.account.0,
            event.character.0,
            event.kind.code(),
            AccountEventSource::Game.code(),
            event.actor.map(|actor| actor.0),
            event.detail,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Writes what a GM did.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn record_gm(&self, event: &NewGmEvent) -> Result<(), DbError> {
        sqlx::query!(
            "INSERT INTO game.account_event
                 (occurred_at, account_id, character_id, kind, source, actor_account_id, detail)
             VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond',
                     $2, $3, $4, $5, $6, $7)",
            event.at.as_microsecond(),
            event.account.0,
            event.character.map(|c| c.0),
            AccountEventKind::GmCommand.code(),
            event.source.code(),
            event.actor.map(|a| a.0),
            event.detail,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The kicks the rules gave since `since`, the oldest first, without those a GM cleared later
    /// ([`AccountEventKind::KicksCleared`], G-P8-53). Read once at the server's start, through the partial
    /// index `account_event_kick_occurred_at_idx` (K302 (1)); a clearing is found through the account's index.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn kicks_since(&self, since: Timestamp) -> Result<Vec<KickRow>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT account_id, violation_kind AS "violation_kind!",
                      (extract(epoch FROM occurred_at) * 1000000)::bigint AS "at_micros!"
               FROM game.account_event kick
               WHERE kind = $1 AND source = $2 AND violation_kind IS NOT NULL
                 AND occurred_at >= TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond'
                 AND NOT EXISTS (
                     SELECT 1 FROM game.account_event cleared
                     WHERE cleared.account_id = kick.account_id AND cleared.kind = $4
                       AND cleared.occurred_at >= kick.occurred_at)
               ORDER BY occurred_at, account_event_id"#,
            AccountEventKind::Kick.code(),
            AccountEventSource::Policy.code(),
            since.as_microsecond(),
            AccountEventKind::KicksCleared.code(),
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(KickRow {
                    account: AccountId(r.account_id),
                    violation_kind: r.violation_kind,
                    at: timestamp("occurred_at", r.at_micros)?,
                })
            })
            .collect()
    }

    /// The newest `limit` events of `account` its owner may read ([`AccountEventKind::FOR_OWNER`]).
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn for_owner(
        &self,
        account: AccountId,
        limit: i64,
    ) -> Result<Vec<AccountEventRow>, DbError> {
        let kinds = AccountEventKind::FOR_OWNER.map(AccountEventKind::code);
        let logins = [AccountEventKind::GameLogin, AccountEventKind::PanelLogin];
        let rows: Vec<(i16, i64, Option<String>)> = sqlx::query_as(
            "SELECT kind, (extract(epoch FROM occurred_at) * 1000000)::bigint, detail
             FROM game.account_event
             WHERE account_id = $1 AND kind = ANY($2::int2[])
             ORDER BY occurred_at DESC, account_event_id DESC LIMIT $3",
        )
        .bind(account.0)
        .bind(&kinds[..])
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(kind, at_micros, detail)| {
                let kind = AccountEventKind::from_code(kind)
                    .ok_or(DbError::StoredValue("account_event.kind"))?;
                Ok(AccountEventRow {
                    kind,
                    at: timestamp("occurred_at", at_micros)?,
                    // Only a login's detail is its address.
                    from: detail
                        .filter(|_| logins.contains(&kind))
                        .and_then(|text| AddressPrefix::parse(&text)),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_keeps_the_first_two_parts_of_its_address() {
        let of = |text: &str| AddressPrefix::of(text.parse().unwrap());
        assert_eq!(of("192.168.7.9"), AddressPrefix::V4([192, 168]));
        assert_eq!(
            of("::ffff:10.1.2.3"),
            AddressPrefix::V4([10, 1]),
            "IPv4 carried in IPv6"
        );
        assert_eq!(of("2001:db8:aa::1"), AddressPrefix::V6([0x2001, 0xdb8]));
        for prefix in [of("192.168.7.9"), of("2001:db8:aa::1")] {
            assert_eq!(AddressPrefix::parse(&prefix.stored()), Some(prefix));
        }
        assert_eq!(of("192.168.7.9").to_string(), "192.168.*.*");
        assert_eq!(of("2001:db8:aa::1").to_string(), "2001:db8:*");
        assert_eq!(of("192.168.7.9").stored(), "192.168");
        for other in ["", "abc", "1.2.3", "300.1", "g:1"] {
            assert_eq!(AddressPrefix::parse(other), None, "{other}");
        }
    }

    #[test]
    fn every_kind_has_a_number_of_its_own() {
        let mut codes: Vec<i16> = AccountEventKind::ALL.iter().map(|k| k.code()).collect();
        assert_eq!(codes, (1..=25).collect::<Vec<i16>>(), "the table document");
        codes.dedup();
        assert_eq!(codes.len(), 25);
        for kind in AccountEventKind::ALL {
            assert_eq!(AccountEventKind::from_code(kind.code()), Some(kind));
        }
        assert_eq!(AccountEventKind::from_code(0), None);
        assert_eq!(AccountEventKind::from_code(26), None);
    }

    #[test]
    fn the_owner_is_not_told_who_reported_or_watched_the_account() {
        for kind in [
            AccountEventKind::PlayerReport,
            AccountEventKind::CaptchaFailed,
            AccountEventKind::GmCommand,
            AccountEventKind::KicksCleared,
        ] {
            assert!(!AccountEventKind::FOR_OWNER.contains(&kind), "{kind:?}");
        }
    }

    /// K412 (2): the owner sees every change of the account's two-factor authentication.
    #[test]
    fn the_owner_reads_the_changes_of_the_two_factor_authentication() {
        for kind in [
            AccountEventKind::TwoFactorSetupStarted,
            AccountEventKind::TwoFactorEnabled,
            AccountEventKind::TwoFactorDisabled,
        ] {
            assert!(AccountEventKind::FOR_OWNER.contains(&kind), "{kind:?}");
        }
    }
}
