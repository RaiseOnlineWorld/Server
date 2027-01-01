//! A GM's change of a character's identity (plan Phase 3 Task 32 fix round 1; K163): the race and
//! class of one character, or the nation of an account with every one of its characters.
//!
//! The database keeps the rule creation keeps (`docs/data/tables/class_start.md` §3): every
//! character's `(race, nation, class)` is a `content.class_start` row
//! (`character_race_nation_class_fkey`) and every character has its account's nation
//! (`character_account_id_nation_fkey`). Both foreign keys are `DEFERRABLE`, so a nation change
//! defers them, moves the account and all of its characters (deleted ones included: the keys bind
//! them too) and checks them again before its commit. The caller maps each race of the old nation to
//! its counterpart in the new one (`content.class_start`); a character whose race has no counterpart
//! refuses the whole change, and nothing changes.
//!
//! With the class goes what belongs to it (K208, Phase 4 Task 20): the skill bar in every case, the points
//! when the nation stays.
//!
//! A clan holds one nation: a GM's nation change ends the clan memberships of the account's characters in its
//! transaction, as a leave does, and is refused while one of them leads a clan (K306 (4), which supersedes
//! K257 (2)). The player's own nation change by a scroll is refused while one of them is in a clan
//! ([`super::service`]).

use std::future::Future;

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId, ClanId};
use sqlx::PgPool;

use super::clan::{ClanAuthority, ClanError};
use super::violated_constraint;
use crate::DbError;

/// Defers the two foreign keys a nation change moves past (transaction control, R-DATA-3).
const DEFER_KEYS: &str = "SET CONSTRAINTS game.character_account_id_nation_fkey, game.character_race_nation_class_fkey DEFERRED";

/// Checks the two deferred foreign keys now, inside the change's transaction.
const CHECK_KEYS: &str = "SET CONSTRAINTS game.character_account_id_nation_fkey, game.character_race_nation_class_fkey IMMEDIATE";

/// The foreign key of the creatable combinations.
const CLASS_START_KEY: &str = "character_race_nation_class_fkey";

/// The foreign key of the account's nation.
const ACCOUNT_NATION_KEY: &str = "character_account_id_nation_fkey";

/// The base stats and the points a class change inside the nation leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResetPoints {
    /// Strength, stamina, dexterity, intelligence, charisma.
    pub stats: [i32; 5],
    /// The free stat points.
    pub stat_points: i32,
    /// `skill_point0` (unspent); the other entries become 0.
    pub skill_points: i32,
}

/// A change of the identity of characters. A character that leaves its class loses its skill bar with it, in
/// the same transaction; the saved buffs stay, since none is a class skill's (K158).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityChange {
    /// One living character's race and class; its nation stays.
    Character {
        /// The character.
        character: CharacterId,
        /// Its new race (catalog enum `ClassRace`).
        race: i32,
        /// Its new class (catalog enum `EPlayerClass`).
        class: i32,
        /// Its stats and points in the new class; `None` when it keeps its class, and then its skill bar.
        points: Option<Box<ResetPoints>>,
    },
    /// The account's nation and every character of the account (K163): each character's race is
    /// mapped through `races`.
    Nation {
        /// The account.
        account: AccountId,
        /// Its new nation (catalog enum `Nation`).
        nation: i32,
        /// The counterpart of each race of the old nation.
        races: Vec<RaceMapping>,
        /// The old classes whose skill tree the counterpart class has too: the skill bars of their
        /// characters are translated, every other one is emptied. The points stay.
        trees: Vec<SkillTreeMapping>,
    },
}

/// The skills of a class with their counterparts in another nation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillTreeMapping {
    /// The class in the old nation.
    pub class: i32,
    /// Each skill of the class (`content.magic.magic_id`) and its counterpart.
    pub skills: Vec<(i32, i32)>,
}

impl SkillTreeMapping {
    /// The counterpart of `skill`; a skill that is not the class's stays what it is.
    pub fn counterpart(&self, skill: i32) -> i32 {
        self.skills
            .iter()
            .find(|(from, _)| *from == skill)
            .map_or(skill, |(_, to)| *to)
    }
}

/// The counterpart of a race in another nation: its race and class there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaceMapping {
    /// The race in the old nation.
    pub from: i32,
    /// The counterpart race.
    pub race: i32,
    /// The counterpart's class.
    pub class: i32,
}

/// A character's identity after a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharacterIdentity {
    /// The character.
    pub character: CharacterId,
    /// Its nation.
    pub nation: i32,
    /// Its race.
    pub race: i32,
    /// Its class.
    pub class: i32,
    /// The clan it left with a GM's nation change (K306 (4)); its owner in memory is told after the commit.
    pub left_clan: Option<ClanId>,
}

/// Why an identity change was refused; nothing changed.
#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    /// A character of the account has a race without a counterpart in the new nation.
    #[error("character {} has no counterpart in the new nation", .0.0)]
    NoCounterpart(CharacterId),
    /// The result is not a `content.class_start` row, or a character would not have its
    /// account's nation (the foreign keys refused it).
    #[error("the race, nation and class do not form a creatable combination")]
    NotCreatable,
    /// This character of the account leads a clan: it hands the leadership over before a GM changes the
    /// account's nation (K306 (4)).
    #[error("character {} leads a clan: the leadership is handed over first", .0.0)]
    LeadsAClan(CharacterId),
    /// The database failed, or the character or account does not exist.
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for IdentityError {
    fn from(error: sqlx::Error) -> Self {
        match violated_constraint(&error) {
            Some(CLASS_START_KEY | ACCOUNT_NATION_KEY) => Self::NotCreatable,
            _ => Self::Db(DbError::Query(error)),
        }
    }
}

/// [`IdentityChange`] of a GM in Postgres, one transaction; `at` is the time of its clan diary rows.
pub(super) fn change_pg(
    pool: &PgPool,
    change: &IdentityChange,
    at: Timestamp,
) -> impl Future<Output = Result<Vec<CharacterIdentity>, IdentityError>> + Send {
    let pool = pool.clone();
    let change = change.clone();
    async move {
        let mut tx = pool.begin().await?;
        let mut left = Vec::new();
        if let IdentityChange::Nation { account, .. } = &change {
            lock_account(&mut tx, *account).await?;
            left = leave_clans(&mut tx, *account, at).await?;
        }
        let mut changed = change_in(&mut tx, &change, at).await?;
        for identity in &mut changed {
            identity.left_clan = left
                .iter()
                .find(|(who, _)| *who == identity.character)
                .map(|(_, clan)| *clan);
        }
        tx.commit().await?;
        Ok(changed)
    }
}

/// Locks the row of `account` until the caller's transaction ends.
pub(super) async fn lock_account(
    tx: &mut sqlx::PgConnection,
    account: AccountId,
) -> Result<(), IdentityError> {
    sqlx::query_scalar!(
        r#"SELECT account_id AS "account_id!" FROM game.account
           WHERE account_id = $1 FOR UPDATE"#,
        account.0
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(DbError::NoSuchRow("account"))?;
    Ok(())
}

/// Locks the living characters of `account` until the caller's transaction ends. The caller holds the account's
/// row.
async fn lock_characters(
    tx: &mut sqlx::PgConnection,
    account: AccountId,
) -> Result<(), IdentityError> {
    sqlx::query_scalar!(
        "SELECT character_id FROM game.character
         WHERE account_id = $1 AND deleted_at IS NULL
         ORDER BY character_id FOR UPDATE",
        account.0,
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(())
}

/// Locks the living characters of `account` until the caller's transaction ends; the first one that is in a clan.
/// The caller holds the account's row.
///
/// A join holds the character's row, so the locks wait for it. The clans are looked at in a statement of its own:
/// one that waited for a lock still sees the memberships of its own beginning, and would miss the join it waited
/// for.
pub(super) async fn lock_out_of_clans(
    tx: &mut sqlx::PgConnection,
    account: AccountId,
) -> Result<Option<CharacterId>, IdentityError> {
    lock_characters(tx, account).await?;
    let member = sqlx::query_scalar!(
        "SELECT m.character_id FROM game.clan_member AS m
         JOIN game.character AS c ON c.character_id = m.character_id
         WHERE c.account_id = $1 AND c.deleted_at IS NULL
         ORDER BY m.character_id LIMIT 1",
        account.0,
    )
    .fetch_optional(&mut *tx)
    .await?;
    Ok(member.map(CharacterId))
}

/// Ends the clan memberships of the living characters of `account` for a GM's nation change, each as a leave
/// ends it (K306 (4)): its row and its donated totals go, the clan keeps what was given (F 17977: who leaves by
/// itself gets nothing back; guessed for this removal) and its diary has a `Left` row. Who left which clan;
/// [`IdentityError::LeadsAClan`] for a leader, and then nothing changed. The caller holds the account's row.
///
/// The lock order of a clan's record: the account, the characters, then the clans. The memberships are read
/// once more after the clans' locks, so that a leave, a kick or a new leader that committed meanwhile counts.
async fn leave_clans(
    tx: &mut sqlx::PgConnection,
    account: AccountId,
    at: Timestamp,
) -> Result<Vec<(CharacterId, ClanId)>, IdentityError> {
    lock_characters(tx, account).await?;
    let clans = sqlx::query_scalar!(
        r#"SELECT DISTINCT m.clan_id AS "clan_id!" FROM game.clan_member AS m
         JOIN game.character AS c ON c.character_id = m.character_id
         WHERE c.account_id = $1 AND c.deleted_at IS NULL
         ORDER BY 1"#,
        account.0,
    )
    .fetch_all(&mut *tx)
    .await?;
    if clans.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_scalar!(
        "SELECT clan_id FROM game.clan WHERE clan_id = ANY($1::int4[])
         ORDER BY clan_id FOR NO KEY UPDATE",
        &clans[..],
    )
    .fetch_all(&mut *tx)
    .await?;
    let members = sqlx::query!(
        "SELECT m.character_id, m.clan_id, m.authority FROM game.clan_member AS m
         JOIN game.character AS c ON c.character_id = m.character_id
         WHERE c.account_id = $1 AND c.deleted_at IS NULL
         ORDER BY m.character_id",
        account.0,
    )
    .fetch_all(&mut *tx)
    .await?;
    if let Some(leader) = members
        .iter()
        .find(|m| m.authority == ClanAuthority::Leader.code())
    {
        return Err(IdentityError::LeadsAClan(CharacterId(leader.character_id)));
    }
    let mut left = Vec::with_capacity(members.len());
    for member in members {
        let (who, clan) = (CharacterId(member.character_id), ClanId(member.clan_id));
        super::clan::leave(tx, clan, who, at)
            .await
            .map_err(clan_refused)?;
        left.push((who, clan));
    }
    Ok(left)
}

/// A clan's refusal inside an identity change: the clans are locked, so it is the database's failure.
fn clan_refused(error: ClanError) -> IdentityError {
    match error {
        ClanError::Db(error) | ClanError::OutcomeUnknown(error) => IdentityError::Db(error),
        ClanError::Conflict(what) => IdentityError::Db(DbError::NoSuchRow(what)),
        ClanError::NameTaken | ClanError::SerialTaken(_) => {
            IdentityError::Db(DbError::NoSuchRow("clan member"))
        }
    }
}

/// Writes the stats and points a class change leaves `character`.
async fn write_points(
    tx: &mut sqlx::PgConnection,
    character: CharacterId,
    points: &ResetPoints,
) -> Result<(), IdentityError> {
    let [strength, stamina, dexterity, intelligence, charisma] = points.stats;
    sqlx::query!(
        "UPDATE game.character SET
             strength = $2, stamina = $3, dexterity = $4, intelligence = $5,
             charisma = $6, stat_points = $7, skill_point0 = $8,
             skill_point1 = 0, skill_point2 = 0, skill_point3 = 0, skill_point4 = 0,
             skill_point5 = 0, skill_point6 = 0, skill_point7 = 0, skill_point8 = 0,
             skill_point9 = 0, skill_point10 = 0
         WHERE character_id = $1",
        character.0,
        strength,
        stamina,
        dexterity,
        intelligence,
        charisma,
        points.stat_points,
        points.skill_points,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Turns the skill bar of `character` into the counterpart skills of `tree`, or empties it without one. The saved
/// profiles 1# to 4# of the Save/Load window follow the live bar (K424 (6)).
async fn leave_skill_tree(
    tx: &mut sqlx::PgConnection,
    character: CharacterId,
    tree: Option<&SkillTreeMapping>,
) -> Result<(), IdentityError> {
    let Some(tree) = tree else {
        sqlx::query!(
            "DELETE FROM game.character_skillbar WHERE character_id = $1",
            character.0
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "DELETE FROM game.character_skillbar_profile WHERE character_id = $1",
            character.0
        )
        .execute(&mut *tx)
        .await?;
        return Ok(());
    };
    let (from, to): (Vec<i32>, Vec<i32>) = tree.skills.iter().copied().unzip();
    sqlx::query!(
        "UPDATE game.character_skillbar AS b SET magic_id = t.counterpart
         FROM unnest($2::int4[], $3::int4[]) AS t(skill, counterpart)
         WHERE b.character_id = $1 AND b.magic_id = t.skill",
        character.0,
        &from[..],
        &to[..],
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE game.character_skillbar_profile AS p SET magic_id = t.counterpart
         FROM unnest($2::int4[], $3::int4[]) AS t(skill, counterpart)
         WHERE p.character_id = $1 AND p.magic_id = t.skill",
        character.0,
        &from[..],
        &to[..],
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// [`IdentityChange`] in the caller's transaction (a GM's own one, or the item transaction of a paid
/// change, Phase 4 Task 34); `at` is the change's time, which a nation change stamps on the account.
pub(super) async fn change_in(
    tx: &mut sqlx::PgConnection,
    change: &IdentityChange,
    at: Timestamp,
) -> Result<Vec<CharacterIdentity>, IdentityError> {
    Ok(match change {
        IdentityChange::Character {
            character,
            race,
            class,
            points,
        } => {
            let nation = sqlx::query_scalar!(
                "UPDATE game.character SET race = $2, class = $3
                 WHERE character_id = $1 AND deleted_at IS NULL
                 RETURNING nation",
                character.0,
                race,
                class
            )
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(DbError::NoSuchRow("character"))?;
            if let Some(points) = points {
                write_points(tx, *character, points).await?;
                leave_skill_tree(tx, *character, None).await?;
            }
            vec![CharacterIdentity {
                character: *character,
                nation,
                race: *race,
                class: *class,
                left_clan: None,
            }]
        }
        IdentityChange::Nation {
            account,
            nation,
            races,
            trees,
        } => {
            // The account row first: creation locks it too, so a character created meanwhile
            // waits for this change.
            lock_account(tx, *account).await?;
            sqlx::query(DEFER_KEYS).execute(&mut *tx).await?;
            let characters = sqlx::query!(
                "SELECT character_id, race, class FROM game.character
                 WHERE account_id = $1 ORDER BY character_id FOR UPDATE",
                account.0
            )
            .fetch_all(&mut *tx)
            .await?;
            let mut changed = Vec::with_capacity(characters.len());
            for row in characters {
                let id = CharacterId(row.character_id);
                let to = races
                    .iter()
                    .find(|m| m.from == row.race)
                    .ok_or(IdentityError::NoCounterpart(id))?;
                sqlx::query!(
                    "UPDATE game.character SET nation = $2, race = $3, class = $4
                     WHERE character_id = $1",
                    row.character_id,
                    nation,
                    to.race,
                    to.class
                )
                .execute(&mut *tx)
                .await?;
                let tree = trees.iter().find(|tree| tree.class == row.class);
                leave_skill_tree(tx, id, tree).await?;
                changed.push(CharacterIdentity {
                    character: id,
                    nation: *nation,
                    race: to.race,
                    class: to.class,
                    left_clan: None,
                });
            }
            sqlx::query!(
                "UPDATE game.account SET nation = $2 WHERE account_id = $1",
                account.0,
                nation
            )
            .execute(&mut *tx)
            .await?;
            // The 72 hours of the election and the 5 days of the season count from here (K412 (5)).
            super::kingdom::account_nation_changed(&mut *tx, account.0, at).await?;
            // The deferred keys are checked here, inside the transaction, so a refusal is this
            // change's and not a later commit's.
            sqlx::query(CHECK_KEYS).execute(&mut *tx).await?;
            changed
        }
    })
}
