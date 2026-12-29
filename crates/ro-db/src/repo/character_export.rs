//! The transfer of a character to another account by the Export Character Scroll (K245 (1), Phase 8): our own
//! way, without a blockchain. Table: `game.character_export`.
//!
//! 1. **Given** ([`PgCharacterExport::give`]): the owner gets a single-use code. From then on the character is in no
//!    list and cannot be entered (`repo/character.rs` leaves out one with an open row), also after the code has
//!    expired, until it is taken by the other account or taken back.
//! 2. **Taken** ([`PgCharacterExport::take`]): everything is looked at again, because the last save of the character may
//!    have come after the first look; then the scroll goes and the character changes its account. **One
//!    transaction.**
//!
//! **Two at once.** The second one waits for the row of the transfer and then finds it closed: of two people with one
//! code, and of the owner who takes the character back while the code is used, exactly one succeeds. The locks are
//! taken in one order (transfer, accounts by number, character), and the character's is no stronger than needed, so
//! that a line of the history, which only refers to it, does not wait for it.
//!
//! **A punishment at the same instant** (P9-292 (a)). The accounts' rows are held `FOR NO KEY UPDATE` before the
//! punishments are read, until the commit. A writer of a punishment holds the player's account row `FOR SHARE`
//! first and only then looks on which account the character is (`jail::change`; Phase 6's `moderation::change_in`
//! must do the same at its join). So one waits for the other: a punishment written first is found here, and a
//! transfer committed first is seen by the writer, which then names the new account or nothing.
//!
//! The character keeps its name, level, skills, quests, worn items, bag and gold. The bank, the premium, Rise Cash and
//! the orders of the shop are the account's and stay.
//!
//! **The code** has 100 random bits, which the caller draws from a cryptographic generator, and is stored as its SHA-256 only. A slow
//! hash is for secrets a person chose; nobody can go through 2^100 codes.

use std::num::NonZeroI32;

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};

use super::account_event::{AccountEventKind, AccountEventSource};
use super::character::SLOT_COUNT;
use super::economy_log::{self, EconomyLogEntry, ReasonCode};
use super::item::Place;
use super::item_owner::Owners;
use super::item_pg::take_pieces;
use super::king_title::KING;
use super::timestamp;
use crate::DbError;

/// The Export Character Scroll (`content.item`, shop products 263 and 500).
pub const EXPORT_SCROLL: i32 = 810_412_000;

/// How long a code is worth something, in hours. Guessed: long enough for two people in different time zones.
pub const CODE_HOURS: i64 = 24;

/// The setting (`game.server_settings`) with the days between two transfers of one character (K251).
pub const WAIT_SETTING: &str = "character_transfer_wait_days";

/// The most days the setting takes: ten years.
pub const MOST_WAIT_DAYS: i64 = 3_650;

/// The most soulbound items that may go along (official patch note 2.0.7).
pub const MOST_SOULBOUND: i64 = 1;

/// The letters of a code: no I, L, O and U, which are misread.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// The letters of a code, 5 bits each.
pub const CODE_LETTERS: usize = 20;
/// Letters between two dashes.
const GROUP: usize = 5;

const ITEM_FLAG_RENTED: i16 = 1;
const ITEM_FLAG_SEALED: i16 = 3;
const ITEM_FLAG_SOULBOUND: i16 = 12;
const ITEM_FLAG_SOULBOUND_LOCK: i16 = 13;
/// `AuthorityTypes::AuthorityPlayer`.
const PLAYER: i32 = 1;
/// Exile Island.
const JAIL_ZONE: i32 = 5500;
/// The inventory and the bags in it (`inventory_slot.container`): where the scroll may lie.
const CARRIED: [i16; 2] = [2, 4];
/// One piece less.
const ONE_GONE: NonZeroI32 = match NonZeroI32::new(-1) {
    Some(one) => one,
    None => NonZeroI32::MIN,
};

/// A single-use code. It is written nowhere: [`std::fmt::Debug`] hides it.
#[derive(Clone, PartialEq, Eq)]
pub struct ExportCode([u8; CODE_LETTERS]);

impl std::fmt::Debug for ExportCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ExportCode(..)")
    }
}

impl ExportCode {
    /// The code of `bytes`, which come from a cryptographically secure generator and are used for nothing else.
    pub fn of_random(bytes: [u8; CODE_LETTERS]) -> Self {
        // 256 is a multiple of 32: every letter is as likely as the others.
        Self(bytes.map(|byte| letter(byte & 31)))
    }

    /// Reads what a person typed: small letters, blanks and dashes do not matter. `None` for anything that is no code.
    pub fn read(typed: &str) -> Option<Self> {
        let mut code = [0_u8; CODE_LETTERS];
        let mut places = code.iter_mut();
        for typed in typed.bytes().filter(|b| !matches!(b, b' ' | b'-')) {
            let found = typed.to_ascii_uppercase();
            *places.next()? = LETTERS.contains(&found).then_some(found)?;
        }
        places.next().is_none().then_some(Self(code))
    }

    /// The code as its owner sees it, once: `ABCDE-FGH12-…`.
    pub fn shown(&self) -> String {
        let groups: Vec<String> = self
            .0
            .chunks(GROUP)
            .map(|group| group.iter().copied().map(char::from).collect())
            .collect();
        groups.join("-")
    }

    fn hash(&self) -> [u8; 32] {
        Sha256::digest(self.0).into()
    }
}

/// The letter of a number below 32.
fn letter(number: u8) -> u8 {
    LETTERS.get(usize::from(number)).copied().unwrap_or(b'0')
}

/// Why a character is not given or not taken. Nothing was changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ExportRefusal {
    /// The account is closed, a GM's or a punished one's, or the character is not its own.
    #[error("the account cannot transfer this character")]
    NotYours,
    /// It is in the game.
    #[error("the character is in the game")]
    InTheGame,
    /// It is on its way already.
    #[error("the character is being transferred already")]
    UnderWay,
    /// Its bag has no Export Character Scroll.
    #[error("no Export Character Scroll in the bag")]
    NoScroll,
    /// It is in a clan.
    #[error("the character is in a clan")]
    InAClan,
    /// It has goods or money on the market.
    #[error("goods or money are on the market")]
    OnTheMarket,
    /// Rewards or gifts wait for it.
    #[error("rewards or gifts are waiting")]
    SomethingWaits,
    /// It holds a locked or a rented item.
    #[error("an item is locked or rented")]
    LockedItem,
    /// It holds more than [`MOST_SOULBOUND`] soulbound items.
    #[error("too many soulbound items")]
    TooManySoulbound,
    /// It or its account is punished, or it is on Exile Island.
    #[error("the character is punished")]
    Punished,
    /// It was transferred lately; from then on it can be again ([`WAIT_SETTING`]).
    #[error("the character was transferred lately")]
    TooSoon(Timestamp),
    /// It is a king or a candidate.
    #[error("the character is a king or a candidate")]
    King,
    /// There is no such code, or it is used, taken back or too old.
    #[error("the code is not valid")]
    NoSuchCode,
    /// It is the account that gave it.
    #[error("the account gave this character itself")]
    OwnAccount,
    /// The account has characters of the other nation, or none yet.
    #[error("the account is not of the character's nation")]
    OtherNation,
    /// The account has no free place.
    #[error("the account has no free place")]
    NoFreePlace,
}

/// Why the call failed.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    /// A rule.
    #[error(transparent)]
    Refused(#[from] ExportRefusal),
    /// The database.
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for ExportError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(DbError::from(error))
    }
}

/// A character the account may ask to transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnCharacter {
    /// Which.
    pub character: CharacterId,
    /// Its name.
    pub name: String,
    /// Its level.
    pub level: i32,
    /// From when on it can be transferred again; `None`: now.
    pub free_from: Option<Timestamp>,
}

/// A character on its way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenExport {
    /// Which.
    pub character: OwnCharacter,
    /// When its code is or was worth nothing any more.
    pub expires_at: Timestamp,
}

/// The transfers in Postgres.
#[derive(Debug, Clone)]
pub struct PgCharacterExport {
    pool: PgPool,
}

/// The scroll and where it lies.
struct Scroll {
    serial: i64,
    place: Place,
}

/// The days between two transfers. A value that is no number of days lets nobody through: guessing one would be
/// worse than a page that says it is not available.
async fn wait_days(conn: &mut PgConnection) -> Result<i64, DbError> {
    let value = sqlx::query_scalar!(
        "SELECT value FROM game.server_settings WHERE key = $1",
        WAIT_SETTING
    )
    .fetch_optional(&mut *conn)
    .await?;
    value
        .and_then(|value| value.trim().parse().ok())
        .filter(|days| (0..=MOST_WAIT_DAYS).contains(days))
        .ok_or(DbError::StoredValue(WAIT_SETTING))
}

/// From when on a character that was transferred at `last` can be again; `None` when that is not after `now`.
fn free_from(last: Option<i64>, days: i64, now: Timestamp) -> Result<Option<Timestamp>, DbError> {
    let Some(last) = last else {
        return Ok(None);
    };
    let free = timestamp("imported_at", last)?
        .checked_add(jiff::SignedDuration::from_hours(days.saturating_mul(24)))
        .map_err(|_| DbError::StoredValue(WAIT_SETTING))?;
    Ok((free > now).then_some(free))
}

/// Whether `character` of `account` may leave at `at`; both rows are locked by the caller. The scroll that is used
/// for it.
async fn may_leave(
    conn: &mut PgConnection,
    account: AccountId,
    character: CharacterId,
    at: Timestamp,
) -> Result<Scroll, ExportError> {
    let now = at.as_microsecond();
    let punished = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM game.character_punishment
               WHERE (character_id = $1 OR account_id = $2)
                 AND (ends_at IS NULL
                      OR ends_at > TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond'))
           OR EXISTS (SELECT 1 FROM game.character_punishment
                      WHERE character_id = $1 AND parameters = $5)
           OR EXISTS (SELECT 1 FROM game.character WHERE character_id = $1 AND zone_id = $4)
           AS "punished!""#,
        character.0,
        account.0,
        now,
        JAIL_ZONE,
        // Sent to Exile Island and not there yet, or not let out yet.
        super::jail::OPEN,
    )
    .fetch_one(&mut *conn)
    .await?;
    if punished {
        return Err(ExportRefusal::Punished.into());
    }
    let last = sqlx::query_scalar!(
        "SELECT (extract(epoch FROM max(imported_at)) * 1000000)::bigint
         FROM game.character_export WHERE character_id = $1",
        character.0
    )
    .fetch_one(&mut *conn)
    .await?;
    let days = wait_days(&mut *conn).await?;
    if let Some(free) = free_from(last, days, at)? {
        return Err(ExportRefusal::TooSoon(free).into());
    }
    // Phase 6's tables (G-P8-67): `game/0230_clan.sql` and `game/0233_market.sql`.
    let held = sqlx::query!(
        r#"SELECT
               -- A member, the leader among them (one clan per character: the key of `clan_member`), or the
               -- leader of a clan that is not disbanded, should its member row be missing (`repo/delete.rs`
               -- holds back the deletion of a clan's leader the same way).
               EXISTS (SELECT 1 FROM game.clan_member WHERE character_id = $1)
               OR EXISTS (SELECT 1 FROM game.clan
                          WHERE leader_character_id = $1 AND disbanded_at IS NULL) AS "in_a_clan!",
               -- A hired merchant in the world; goods for sale or a buy order with its gold, in a stall or on
               -- the marketplace; goods or gold in the My Orders box.
               EXISTS (SELECT 1 FROM game.market_stall WHERE character_id = $1)
               OR EXISTS (SELECT 1 FROM game.market_listing WHERE character_id = $1)
               OR EXISTS (SELECT 1 FROM game.market_claim WHERE character_id = $1) AS "on_the_market!""#,
        character.0,
    )
    .fetch_one(&mut *conn)
    .await?;
    if held.in_a_clan {
        return Err(ExportRefusal::InAClan.into());
    }
    if held.on_the_market {
        return Err(ExportRefusal::OnTheMarket.into());
    }
    // Phase 7's tables (G-P8-67): `game/0360_pending_reward.sql`, `game/0353_king_election.sql` and
    // `game/0380_king_title.sql`.
    let later = sqlx::query!(
        r#"SELECT
               -- A reward that was promised and not delivered, also one held back for a while (`held_until`).
               EXISTS (SELECT 1 FROM game.pending_reward
                       WHERE character_id = $1 AND delivered_at IS NULL) AS "reward_waits!",
               -- A candidate of an election that is not closed; elected, and the reign not over (also before
               -- it begins); crowned: the king's own title. The other titles of the court are the king's to
               -- give and stay with the character, whose nation does not change.
               EXISTS (SELECT 1 FROM game.king_candidate c
                       JOIN game.king_election e ON e.king_election_id = c.king_election_id
                       WHERE c.character_id = $1 AND e.closed_at IS NULL)
               OR EXISTS (SELECT 1 FROM game.king_election
                          WHERE elected_character_id = $1 AND closed_at IS NOT NULL
                            AND reign_ends_at > TIMESTAMPTZ 'epoch' + $2::bigint * INTERVAL '1 microsecond')
               OR EXISTS (SELECT 1 FROM game.king_title_holder
                          WHERE character_id = $1 AND title_id = $3) AS "king!""#,
        character.0,
        now,
        KING,
    )
    .fetch_one(&mut *conn)
    .await?;
    if later.reward_waits {
        return Err(ExportRefusal::SomethingWaits.into());
    }
    if later.king {
        return Err(ExportRefusal::King.into());
    }
    let gift_waits = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM game.cash_shop_order
               WHERE recipient_character_id = $1 AND delivered_at IS NULL AND refused_at IS NULL)
               AS "waits!""#,
        character.0,
    )
    .fetch_one(&mut *conn)
    .await?;
    if gift_waits {
        return Err(ExportRefusal::SomethingWaits.into());
    }
    let items = sqlx::query!(
        r#"SELECT count(*) FILTER (WHERE i.item_flag IN ($2, $3, $4)) AS "locked!",
                  count(*) FILTER (WHERE i.item_flag = $5) AS "soulbound!"
           FROM game.inventory_slot s JOIN game.item_instance i ON i.item_serial = s.item_serial
           WHERE s.character_id = $1"#,
        character.0,
        ITEM_FLAG_RENTED,
        ITEM_FLAG_SEALED,
        ITEM_FLAG_SOULBOUND_LOCK,
        ITEM_FLAG_SOULBOUND,
    )
    .fetch_one(&mut *conn)
    .await?;
    if items.locked > 0 {
        return Err(ExportRefusal::LockedItem.into());
    }
    if items.soulbound > MOST_SOULBOUND {
        return Err(ExportRefusal::TooManySoulbound.into());
    }
    let scroll = sqlx::query!(
        "SELECT s.item_serial, s.container, s.slot_number
         FROM game.inventory_slot s JOIN game.item_instance i ON i.item_serial = s.item_serial
         WHERE s.character_id = $1 AND s.container = ANY($2::int2[]) AND i.item_id = $3
         ORDER BY s.container, s.slot_number LIMIT 1",
        character.0,
        &CARRIED[..],
        EXPORT_SCROLL,
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(ExportRefusal::NoScroll)?;
    Ok(Scroll {
        serial: scroll.item_serial,
        place: Place {
            container: scroll.container,
            slot_number: scroll.slot_number,
        },
    })
}

/// Locks the two accounts, in one order; each has to be an active player's. The nation of `to`.
async fn lock_players(
    conn: &mut PgConnection,
    from: AccountId,
    to: AccountId,
) -> Result<Option<i32>, ExportError> {
    let rows = sqlx::query!(
        "SELECT account_id, nation FROM game.account
         WHERE account_id IN ($1, $2) AND status = 'active' AND authority = $3
         ORDER BY account_id FOR NO KEY UPDATE",
        from.0,
        to.0,
        PLAYER,
    )
    .fetch_all(&mut *conn)
    .await?;
    let has = |account: AccountId| rows.iter().find(|row| row.account_id == account.0);
    if has(from).is_none() {
        return Err(ExportRefusal::NotYours.into());
    }
    Ok(has(to).ok_or(ExportRefusal::NotYours)?.nation)
}

async fn note(
    conn: &mut PgConnection,
    account: AccountId,
    character: CharacterId,
    kind: AccountEventKind,
    at: Timestamp,
) -> Result<(), DbError> {
    sqlx::query!(
        "INSERT INTO game.account_event (occurred_at, account_id, character_id, kind, source)
         VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond', $2, $3, $4, $5)",
        at.as_microsecond(),
        account.0,
        character.0,
        kind.code(),
        AccountEventSource::Panel.code(),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

impl PgCharacterExport {
    /// A repository on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The characters of `account` that are not on their way, and those that are.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn of_account(
        &self,
        account: AccountId,
        now: Timestamp,
    ) -> Result<(Vec<OwnCharacter>, Vec<OpenExport>), DbError> {
        let mut conn = self.pool.acquire().await?;
        let days = wait_days(&mut conn).await?;
        let rows = sqlx::query!(
            r#"SELECT c.character_id, c.name, c.level,
                      (SELECT (extract(epoch FROM max(l.imported_at)) * 1000000)::bigint
                       FROM game.character_export l WHERE l.character_id = c.character_id) AS "last_us?",
                      (extract(epoch FROM e.expires_at) * 1000000)::bigint AS "expires_us?"
               FROM game.character c
               LEFT JOIN game.character_export e ON e.character_id = c.character_id
                    AND e.imported_at IS NULL AND e.cancelled_at IS NULL
               WHERE c.account_id = $1 AND c.deleted_at IS NULL ORDER BY c.slot"#,
            account.0,
        )
        .fetch_all(&mut *conn)
        .await?;
        let (mut own, mut open) = (Vec::new(), Vec::new());
        for row in rows {
            let character = OwnCharacter {
                character: CharacterId(row.character_id),
                name: row.name,
                level: row.level,
                free_from: free_from(row.last_us, days, now)?,
            };
            match row.expires_us {
                None => own.push(character),
                Some(expires) => open.push(OpenExport {
                    character,
                    expires_at: timestamp("expires_at", expires)?,
                }),
            }
        }
        Ok((own, open))
    }

    /// Gives `character` of `account` away under `code`. The caller has seen that it is not in the game, and ends the
    /// account's sessions right after: whoever came in between is out again, and cannot come back.
    ///
    /// # Errors
    /// [`ExportError`].
    pub async fn give(
        &self,
        account: AccountId,
        character: CharacterId,
        code: &ExportCode,
        at: Timestamp,
    ) -> Result<Timestamp, ExportError> {
        let expires = at
            .checked_add(jiff::SignedDuration::from_hours(CODE_HOURS))
            .map_err(|_| DbError::StoredValue("the end of a code"))?;
        let mut tx = self.pool.begin().await?;
        lock_players(&mut tx, account, account).await?;
        sqlx::query!(
            "SELECT character_id FROM game.character
             WHERE character_id = $1 AND account_id = $2 AND deleted_at IS NULL FOR NO KEY UPDATE",
            character.0,
            account.0,
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ExportRefusal::NotYours)?;
        may_leave(&mut tx, account, character, at).await?;
        let given = sqlx::query!(
            "INSERT INTO game.character_export
                 (character_id, from_account_id, code_hash, created_at, expires_at)
             VALUES ($1, $2, $3, TIMESTAMPTZ 'epoch' + $4::bigint * INTERVAL '1 microsecond',
                     TIMESTAMPTZ 'epoch' + $5::bigint * INTERVAL '1 microsecond')
             ON CONFLICT (character_id) WHERE imported_at IS NULL AND cancelled_at IS NULL DO NOTHING",
            character.0,
            account.0,
            &code.hash()[..],
            at.as_microsecond(),
            expires.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        if given.rows_affected() != 1 {
            return Err(ExportRefusal::UnderWay.into());
        }
        note(
            &mut tx,
            account,
            character,
            AccountEventKind::CharacterGiven,
            at,
        )
        .await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(expires)
    }

    /// Its owner takes `character` back; the code is worth nothing from then on.
    ///
    /// # Errors
    /// [`ExportError`]; [`ExportRefusal::NoSuchCode`] when it is not on its way;
    /// [`ExportRefusal::NotYours`] when the owner's account is closed or banned (P9-586: a panel session
    /// may outlive a ban).
    pub async fn take_back(
        &self,
        account: AccountId,
        character: CharacterId,
        at: Timestamp,
    ) -> Result<(), ExportError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query_scalar!(
            "SELECT account_id FROM game.account
             WHERE account_id = $1 AND status = 'active' FOR NO KEY UPDATE",
            account.0,
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ExportRefusal::NotYours)?;
        let taken = sqlx::query!(
            "UPDATE game.character_export
             SET cancelled_at = TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond'
             WHERE character_id = $1 AND from_account_id = $2
               AND imported_at IS NULL AND cancelled_at IS NULL",
            character.0,
            account.0,
            at.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        if taken.rows_affected() != 1 {
            return Err(ExportRefusal::NoSuchCode.into());
        }
        note(
            &mut tx,
            account,
            character,
            AccountEventKind::CharacterTakenBack,
            at,
        )
        .await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(())
    }

    /// The character under `code`, if the code is worth something at `at`: the caller asks World whether it is still in
    /// the game.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn under(
        &self,
        code: &ExportCode,
        at: Timestamp,
    ) -> Result<Option<CharacterId>, DbError> {
        let found = sqlx::query_scalar!(
            "SELECT character_id FROM game.character_export
             WHERE code_hash = $1 AND imported_at IS NULL AND cancelled_at IS NULL
               AND expires_at > TIMESTAMPTZ 'epoch' + $2::bigint * INTERVAL '1 microsecond'",
            &code.hash()[..],
            at.as_microsecond(),
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(found.map(CharacterId))
    }

    /// Moves the character under `code` to `account`; its name.
    ///
    /// # Errors
    /// [`ExportError`].
    pub async fn take(
        &self,
        account: AccountId,
        code: &ExportCode,
        at: Timestamp,
        reason: ReasonCode,
    ) -> Result<String, ExportError> {
        let mut tx = self.pool.begin().await?;
        let export = sqlx::query!(
            "SELECT character_export_id, character_id, from_account_id FROM game.character_export
             WHERE code_hash = $1 AND imported_at IS NULL AND cancelled_at IS NULL
               AND expires_at > TIMESTAMPTZ 'epoch' + $2::bigint * INTERVAL '1 microsecond'
             FOR UPDATE",
            &code.hash()[..],
            at.as_microsecond(),
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ExportRefusal::NoSuchCode)?;
        let (character, from) = (
            CharacterId(export.character_id),
            AccountId(export.from_account_id),
        );
        if from == account {
            return Err(ExportRefusal::OwnAccount.into());
        }
        let nation = lock_players(&mut tx, from, account).await?;
        let row = sqlx::query!(
            "SELECT name, nation FROM game.character
             WHERE character_id = $1 AND account_id = $2 AND deleted_at IS NULL FOR NO KEY UPDATE",
            character.0,
            from.0,
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ExportRefusal::NoSuchCode)?;
        // One nation for an account (K163); one without a character has none yet (official, forum 20775).
        if nation != Some(row.nation) {
            return Err(ExportRefusal::OtherNation.into());
        }
        let scroll = may_leave(&mut tx, from, character, at).await?;
        let slot = sqlx::query_scalar!(
            r#"SELECT place::smallint AS "place!" FROM generate_series(0, $2::integer - 1) AS place
               WHERE NOT EXISTS (SELECT 1 FROM game.character
                                 WHERE account_id = $1 AND slot = place AND deleted_at IS NULL)
               ORDER BY place LIMIT 1"#,
            account.0,
            i32::from(SLOT_COUNT),
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ExportRefusal::NoFreePlace)?;
        let owners = Owners::of_character(character.0);
        if !take_pieces(&mut tx, owners, scroll.place, scroll.serial, 1).await? {
            return Err(ExportRefusal::NoScroll.into());
        }
        let used = EconomyLogEntry::Item {
            serial: scroll.serial,
            item_id: EXPORT_SCROLL,
            amount: ONE_GONE,
            reason,
        };
        economy_log::insert(&mut tx, character, at, None, &used).await?;
        sqlx::query!(
            "UPDATE game.character SET account_id = $2, slot = $3 WHERE character_id = $1",
            character.0,
            account.0,
            slot,
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE game.player_event_timing SET account_id = $2
             WHERE character_id = $1 AND account_id IS NOT NULL",
            character.0,
            account.0,
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE game.character_export
             SET to_account_id = $2,
                 imported_at = TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond'
             WHERE character_export_id = $1",
            export.character_export_id,
            account.0,
            at.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        for (account, kind) in [
            (from, AccountEventKind::CharacterLeft),
            (account, AccountEventKind::CharacterCame),
        ] {
            note(&mut tx, account, character, kind, at).await?;
        }
        tx.commit().await.map_err(DbError::commit)?;
        Ok(row.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_reads_back_however_it_is_typed() {
        let code = ExportCode::of_random(std::array::from_fn(|i| u8::try_from(i * 13).unwrap()));
        let shown = code.shown();
        assert_eq!((shown.len(), shown.matches('-').count()), (23, 3));
        for typed in [
            shown.clone(),
            shown.to_lowercase(),
            shown.replace('-', ""),
            format!(" {} ", shown.replace('-', " ")),
        ] {
            assert_eq!(ExportCode::read(&typed), Some(code.clone()), "{typed}");
        }
        assert_ne!(ExportCode::of_random([0; CODE_LETTERS]), code);
        assert_eq!(format!("{code:?}"), "ExportCode(..)");
    }

    #[test]
    fn what_is_no_code_is_none() {
        for typed in [
            "",
            "ABCDE",
            "ABCDE-FGH12-ABCDE-FGH12-A",
            "ABCDE-FGH12-ABCDE-FGH1U",
            "ABCDE-FGH12-ABCDE-FGH1ş",
        ] {
            assert_eq!(ExportCode::read(typed), None, "{typed}");
        }
        assert!(ExportCode::read("ABCDE-FGH12-ABCDE-FGH12").is_some());
    }

    #[test]
    fn the_letters_are_32_different_ones() {
        let mut letters = LETTERS.to_vec();
        letters.sort_unstable();
        letters.dedup();
        assert_eq!(letters.len(), 32);
    }
}
