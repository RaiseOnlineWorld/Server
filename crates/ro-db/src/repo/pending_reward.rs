//! What a character was promised and does not hold yet (`game.pending_reward`,
//! `docs/data/tables/pending_reward.md`; Phase 7 Task 7).
//!
//! A row is written in the transaction of its claim ([`park`]) and marked delivered in the transaction that
//! gives it, which is one of two:
//! - an item, gold or action points: the item transaction of the player ([`deliver`]);
//! - experience and battle points: the character save that holds the granted values ([`settle`]), because the
//!   save writes them as absolute numbers.
//!
//! Both change only rows that are not delivered, so a second delivery finds none.

use jiff::Timestamp;
use ro_util::{CharacterId, ItemId};
use sqlx::{PgConnection, PgPool};

use crate::DbError;

/// What a reward is for (`source_kind`); with the number of the thing itself (`source_id`) the key that
/// makes it single-use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RewardSource {
    /// The end of a room (`event_room_run_id`).
    EventRoom,
    /// An occurrence of an event without rooms (`event_run_id`).
    EventRun,
    /// A prize of a lucky draw (`event_run_id`).
    LuckyDraw,
    /// What the tickets of a stopped lucky draw had cost (`event_run_id`).
    LuckyDrawRefund,
    /// A place in a ranking (`ranking_period_id`).
    Ranking,
    /// A row of a bingo card.
    Bingo,
    /// A completed collection race.
    CollectionRace,
    /// The key of an entry that was not used (`event_room_run_id`).
    EntryKey,
}

impl RewardSource {
    /// Every kind.
    pub const ALL: [Self; 8] = [
        Self::EventRoom,
        Self::EventRun,
        Self::LuckyDraw,
        Self::LuckyDrawRefund,
        Self::Ranking,
        Self::Bingo,
        Self::CollectionRace,
        Self::EntryKey,
    ];

    /// The stored text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EventRoom => "event_room",
            Self::EventRun => "event_run",
            Self::LuckyDraw => "lucky_draw",
            Self::LuckyDrawRefund => "lucky_draw_refund",
            Self::Ranking => "ranking",
            Self::Bingo => "bingo",
            Self::CollectionRace => "collection_race",
            Self::EntryKey => "entry_key",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == text)
    }
}

/// The item of a reward line: everything but its serial, which it gets when it is delivered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RewardItem {
    /// `content.item`.
    pub item: ItemId,
    /// Pieces, above 0; never more than one slot holds.
    pub count: i32,
    /// `duration` of the created item, not negative.
    pub duration: i32,
    /// `remaining_rental_time` of the created item.
    pub remaining_rental_time: i32,
    /// 0 = never, below 10,000,000 = minutes after the delivery, else Unix seconds.
    pub expiration_time: i32,
    /// `ItemFlag`: the binding stays with the item however long it waits.
    pub flag: i16,
}

/// What one line of a reward gives. Every amount is above 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewardContent {
    /// An item for one slot.
    Item(RewardItem),
    /// Gold.
    Gold(i64),
    /// Experience.
    Experience(i64),
    /// Battle points: the total and the season's.
    Loyalty(i64),
    /// Action points.
    ActionPoints(i32),
}

impl RewardContent {
    /// Whether a character save delivers it, not an item transaction (module documentation).
    pub const fn is_settled_by_a_save(&self) -> bool {
        matches!(self, Self::Experience(_) | Self::Loyalty(_))
    }
}

/// A numbered line of a reward, from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RewardLineRow {
    /// `line_number`.
    pub number: i16,
    /// What it gives.
    pub content: RewardContent,
}

/// A line that waits for its character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingReward {
    /// `pending_reward_id`.
    pub id: i64,
    /// What it is for.
    pub source: RewardSource,
    /// What it gives.
    pub content: RewardContent,
}

/// The stored columns of a line.
struct Row {
    item: Option<RewardItem>,
    gold: Option<i64>,
    experience: Option<i64>,
    loyalty: Option<i64>,
    action_points: Option<i64>,
}

impl Row {
    fn of(content: &RewardContent) -> Self {
        let mut row = Self {
            item: None,
            gold: None,
            experience: None,
            loyalty: None,
            action_points: None,
        };
        match *content {
            RewardContent::Item(item) => row.item = Some(item),
            RewardContent::Gold(gold) => row.gold = Some(gold),
            RewardContent::Experience(amount) => row.experience = Some(amount),
            RewardContent::Loyalty(amount) => row.loyalty = Some(amount),
            RewardContent::ActionPoints(amount) => row.action_points = Some(i64::from(amount)),
        }
        row
    }

    fn content(self) -> Option<RewardContent> {
        match self {
            Self {
                item: Some(item), ..
            } => Some(RewardContent::Item(item)),
            Self {
                gold: Some(gold), ..
            } => Some(RewardContent::Gold(gold)),
            Self {
                experience: Some(amount),
                ..
            } => Some(RewardContent::Experience(amount)),
            Self {
                loyalty: Some(amount),
                ..
            } => Some(RewardContent::Loyalty(amount)),
            Self {
                action_points: Some(amount),
                ..
            } => i32::try_from(amount).ok().map(RewardContent::ActionPoints),
            _ => None,
        }
    }
}

/// Writes the lines `lines` of one reward of `character` inside the caller's transaction. `false` = nothing
/// was written: the reward was written before, or the character was deleted.
///
/// The key is the character, the source and the line. Two callers with the same key wait for each other at the
/// first line, and the second one finds it taken.
///
/// # Errors
/// [`DbError`]; the caller's transaction must be rolled back then.
pub(crate) async fn park(
    tx: &mut PgConnection,
    character: CharacterId,
    source: RewardSource,
    source_id: i64,
    lines: &[RewardLineRow],
    at: Timestamp,
) -> Result<bool, DbError> {
    for (index, line) in lines.iter().enumerate() {
        let row = Row::of(&line.content);
        let done = sqlx::query!(
            "INSERT INTO game.pending_reward
                 (character_id, source_kind, source_id, line_number, item_id, item_count, item_duration,
                  remaining_rental_time, expiration_time, item_flag, gold, experience, loyalty,
                  action_points, created_at)
             SELECT character_id, $2::text, $3::int8, $4::int2, $5::int4, $6::int4, $7::int4, $8::int4,
                    $9::int4, $10::int2, $11::int8, $12::int8, $13::int8, $14::int8,
                    TIMESTAMPTZ 'epoch' + $15::int8 * INTERVAL '1 microsecond'
             FROM game.character WHERE character_id = $1 AND deleted_at IS NULL
             ON CONFLICT (character_id, source_kind, source_id, line_number) DO NOTHING",
            character.0,
            source.as_str(),
            source_id,
            line.number,
            row.item.map(|item| item.item.0),
            row.item.map(|item| item.count),
            row.item.map(|item| item.duration),
            row.item.map(|item| item.remaining_rental_time),
            row.item.map(|item| item.expiration_time),
            row.item.map(|item| item.flag),
            row.gold,
            row.experience,
            row.loyalty,
            row.action_points,
            at.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() == 1 {
            continue;
        }
        if index == 0 {
            return Ok(false);
        }
        // The first line was free and a later one is taken: another reward used this key. Half of it must
        // not stand.
        return Err(DbError::StoredValue("pending_reward.line_number"));
    }
    Ok(!lines.is_empty())
}

/// Holds the reward of the room `run` that was just written for `character`: it has until `until` to come back.
pub(super) async fn hold(
    tx: &mut PgConnection,
    character: CharacterId,
    run: i64,
    until: Timestamp,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE game.pending_reward
         SET held_until = TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond'
         WHERE character_id = $1 AND source_kind = $2 AND source_id = $3 AND delivered_at IS NULL",
        character.0,
        RewardSource::EventRoom.as_str(),
        run,
        until.as_microsecond(),
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// The character came back in time: its held reward of the room `run` is free. `false` = it had none.
pub(super) async fn free_held(
    tx: &mut PgConnection,
    character: CharacterId,
    run: i64,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE game.pending_reward SET held_until = NULL
         WHERE character_id = $1 AND source_kind = $2 AND source_id = $3 AND held_until IS NOT NULL",
        character.0,
        RewardSource::EventRoom.as_str(),
        run,
    )
    .execute(&mut *tx)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Every held reward is free: the server stopped, so nobody could come back.
pub(super) async fn free_all_held(tx: &mut PgConnection) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE game.pending_reward SET held_until = NULL WHERE held_until IS NOT NULL"
    )
    .execute(&mut *tx)
    .await?;
    Ok(done.rows_affected())
}

/// The character did not come back, or gave its place up: its held reward of the room `run` goes, with the
/// claim. Nothing happens to a reward that is free.
pub(super) async fn drop_held(
    tx: &mut PgConnection,
    character: CharacterId,
    run: i64,
) -> Result<(), sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM game.pending_reward
         WHERE character_id = $1 AND source_kind = $2 AND source_id = $3 AND held_until IS NOT NULL",
        character.0,
        RewardSource::EventRoom.as_str(),
        run,
    )
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() > 0 {
        sqlx::query!(
            "DELETE FROM game.character_event_reward
             WHERE character_id = $1 AND event_room_run_id = $2",
            character.0,
            run,
        )
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// Marks the rows `ids` of `character` delivered; `false` = at least one of them was delivered before or is
/// another character's, and the caller must roll back. `ids` names each row once.
pub(super) async fn deliver(
    tx: &mut PgConnection,
    character: i64,
    ids: &[i64],
    at: Timestamp,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE game.pending_reward
         SET delivered_at = GREATEST(created_at, TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond')
         WHERE character_id = $1 AND pending_reward_id = ANY($2::int8[]) AND delivered_at IS NULL
           AND held_until IS NULL",
        character,
        ids,
        at.as_microsecond(),
    )
    .execute(&mut *tx)
    .await?;
    Ok(usize::try_from(done.rows_affected()).is_ok_and(|rows| rows == ids.len()))
}

/// Marks the experience and battle point rows `ids` delivered: the caller's transaction writes values that
/// hold them. A row that was settled before stays as it is, so a save may name it again. `awake_level` is
/// the guard of the save's experience ([`super::CharacterSnapshot::progress`]): where the stored level is
/// another one the save wrote no experience, and no experience row is settled either.
pub(super) async fn settle(
    tx: &mut PgConnection,
    character: i64,
    ids: &[i64],
    awake_level: Option<i32>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE game.pending_reward AS p SET delivered_at = GREATEST(p.created_at, now())
         FROM game.character AS c
         WHERE p.character_id = $1 AND c.character_id = p.character_id
           AND p.pending_reward_id = ANY($2::int8[]) AND p.delivered_at IS NULL
           AND (p.loyalty IS NOT NULL
                OR (p.experience IS NOT NULL AND ($3::int4 IS NULL OR c.awake_level = $3::int4)))",
        character,
        ids,
        awake_level,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Reads what waits for a character: Postgres in the server, [`super::MemCharacterRepo`] in tests.
pub trait PendingRewardRepo: Send + Sync {
    /// The rows of `character` that are not delivered and come after the row `after` (0 = from the first), oldest
    /// first, at most `limit`.
    fn waiting(
        &self,
        character: CharacterId,
        after: i64,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<PendingReward>, DbError>> + Send;
}

/// `game.pending_reward` in Postgres.
#[derive(Debug, Clone)]
pub struct PgPendingRewardRepo {
    pool: PgPool,
}

impl PgPendingRewardRepo {
    /// The repository over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl PendingRewardRepo for PgPendingRewardRepo {
    async fn waiting(
        &self,
        character: CharacterId,
        after: i64,
        limit: u16,
    ) -> Result<Vec<PendingReward>, DbError> {
        let rows = sqlx::query!(
            "SELECT pending_reward_id, source_kind, item_id, item_count, item_duration,
                    remaining_rental_time, expiration_time, item_flag, gold, experience, loyalty,
                    action_points
             FROM game.pending_reward
             WHERE character_id = $1 AND delivered_at IS NULL AND held_until IS NULL
               AND pending_reward_id > $3
             ORDER BY pending_reward_id LIMIT $2",
            character.0,
            i64::from(limit),
            after,
        )
        .fetch_all(&self.pool)
        .await?;
        let mut waiting = Vec::with_capacity(rows.len());
        for row in rows {
            let item = match (
                row.item_id,
                row.item_count,
                row.item_duration,
                row.remaining_rental_time,
                row.expiration_time,
                row.item_flag,
            ) {
                (
                    Some(item),
                    Some(count),
                    Some(duration),
                    Some(remaining_rental_time),
                    Some(expiration_time),
                    Some(flag),
                ) => Some(RewardItem {
                    item: ItemId(item),
                    count,
                    duration,
                    remaining_rental_time,
                    expiration_time,
                    flag,
                }),
                _ => None,
            };
            let stored = Row {
                item,
                gold: row.gold,
                experience: row.experience,
                loyalty: row.loyalty,
                action_points: row.action_points,
            };
            let (Some(source), Some(content)) =
                (RewardSource::parse(&row.source_kind), stored.content())
            else {
                // One row nobody can read does not keep the others back.
                tracing::error!(
                    character_id = character.0,
                    pending_reward_id = row.pending_reward_id,
                    "a waiting reward cannot be read; it stays"
                );
                continue;
            };
            waiting.push(PendingReward {
                id: row.pending_reward_id,
                source,
                content,
            });
        }
        Ok(waiting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_reads_back_from_its_text() {
        let mut texts = std::collections::BTreeSet::new();
        for source in RewardSource::ALL {
            assert_eq!(RewardSource::parse(source.as_str()), Some(source));
            texts.insert(source.as_str());
        }
        assert_eq!(texts.len(), 8);
        assert_eq!(RewardSource::parse("mail"), None);
    }

    #[test]
    fn every_content_reads_back_from_its_columns() {
        let item = RewardItem {
            item: ItemId(385_054_000),
            count: 2,
            duration: 1,
            remaining_rental_time: 0,
            expiration_time: 1440,
            flag: 4,
        };
        for content in [
            RewardContent::Item(item),
            RewardContent::Gold(1),
            RewardContent::Experience(50_000_000),
            RewardContent::Loyalty(250),
            RewardContent::ActionPoints(100),
        ] {
            assert_eq!(Row::of(&content).content(), Some(content));
        }
    }

    #[test]
    fn only_what_a_save_writes_as_a_number_is_settled_by_it() {
        assert!(RewardContent::Experience(1).is_settled_by_a_save());
        assert!(RewardContent::Loyalty(1).is_settled_by_a_save());
        assert!(!RewardContent::Gold(1).is_settled_by_a_save());
        assert!(!RewardContent::ActionPoints(1).is_settled_by_a_save());
    }
}
