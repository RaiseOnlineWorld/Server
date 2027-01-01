//! The clan repository (Phase 6 Task 3, used by Tasks 10 to 13; `docs/data/tables/clan.md`,
//! `clan_member.md`, `clan_application.md`, `clan_log.md`, `clan_building.md`, `clan_material.md`): one
//! change of a clan is one [`ClanRecord`], applied in one database transaction together with the character
//! side that pays for it or gives to it.
//!
//! **One owner.** The clan's balances are written here and nowhere else, always relative to the stored
//! value and never below 0, and every change of one writes its `game.clan_log` row in the same
//! transaction: the sum of a currency's rows is the balance.
//!
//! **Applied once.** A record written twice is refused the second time, because each names a state it
//! ends: a donation the member's donated total before it ([`ClanChange::Donate::donated_before`]), a
//! purchase the cape, level or premium before it, a kick the member. A record that takes items is
//! refused by its ops as well. After [`SocialRepoError::OutcomeUnknown`] a record is never tried again:
//! the caller reads the clan first ([`ClanRepo::read`]).
//!
//! **Lock order:** the account, the character, its items, then the clan (of two clans the lower number
//! first), then its rows. Every record of a clan waits for the one before it at the clan's row, so a
//! donation and a disband never both succeed.
//!
//! **Points** (battle points, action points, Rise Cash) move as differences ([`super::points`]), as the
//! character save writes them.

mod bank;
mod codes;
mod commit;
mod ending;
mod item_bank;
mod nation;
mod read;
mod record;

use std::future::Future;

use jiff::Timestamp;
use ro_util::{CharacterId, ClanId};
use sqlx::PgPool;

pub use codes::{Balances, ClanAuthority, ClanCurrency, ClanLogEvent};
pub(super) use commit::{drop_applications, leave};
pub use item_bank::{BankGate, BankItem};
pub use record::{
    ClanChange, ClanNation, ClanRecord, Founding, PointSide, Recruitment, RefundRule,
};

use super::character::CharacterItem;
use super::social::SocialRepoError;
use crate::DbError;

pub use refusal::{
    CANNOT_JOIN, KICK_UNCOVERED, NATION_NO_COUNTERPART, NATION_OTHER_CLAN, NATION_QUESTS,
    NATION_WORN,
};

/// Why a clan record was refused.
pub type ClanError = SocialRepoError;

/// A row of `game.clan`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanRow {
    /// `clan_id`.
    pub id: ClanId,
    /// Unique among the living clans, letters in any case.
    pub name: String,
    /// `Nation`.
    pub nation: i32,
    /// `EClanTypeFlag`.
    pub type_flag: i16,
    /// 0 to 6, from the level of the Main Hall.
    pub grade: i16,
    /// The notice of the day.
    pub notice: String,
    /// What the clan says about itself, and who may ask to join.
    pub recruitment: Recruitment,
    /// The number of the emblem.
    pub symbol: i32,
    /// The leader.
    pub leader: CharacterId,
    /// `content.clan_cape`.
    pub cape_id: Option<i16>,
    /// The clan that leads the alliance this one belongs to.
    pub alliance_parent: Option<ClanId>,
    /// When its last alliance ended.
    pub alliance_left_at: Option<Timestamp>,
    /// Its balances.
    pub balances: Balances,
    /// End of the Clan Premium.
    pub premium_ends_at: Option<Timestamp>,
    /// The free faction change of the premium was used.
    pub is_premium_nation_change_used: bool,
    /// When it was founded.
    pub created_at: Timestamp,
    /// When its name was changed last.
    pub name_changed_at: Option<Timestamp>,
    /// The bought name that does not show yet (K392).
    pub pending_name: Option<String>,
    /// When [`Self::pending_name`] becomes the name (K392).
    pub pending_name_at: Option<Timestamp>,
}

/// A row of `game.clan_member` with what the roster shows of an absent member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanMemberRow {
    /// The member.
    pub character: CharacterId,
    /// Its rank.
    pub authority: ClanAuthority,
    /// When it joined.
    pub joined_at: Timestamp,
    /// What it donated in this membership.
    pub donated: Balances,
    /// The character's name.
    pub name: String,
    /// `PlayerClass`.
    pub class: i32,
    /// Its stored level.
    pub level: i32,
    /// Its stored awake level.
    pub awake_level: i32,
    /// Its last logout.
    pub logged_out_at: Option<Timestamp>,
}

/// An open request to join (`game.clan_application`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClanApplicationRow {
    /// Its number.
    pub id: i64,
    /// Who asks.
    pub character: CharacterId,
    /// When.
    pub created_at: Timestamp,
}

/// A building of a clan (`game.clan_building`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClanBuildingRow {
    /// `content.clan_building_type`.
    pub building_id: i32,
    /// The finished level; 0 while the first is being built.
    pub level: i32,
    /// When the next level is finished; `None` = nothing is being built.
    pub upgrade_ends_at: Option<Timestamp>,
    /// Seconds the speed-ups took off the running construction.
    pub sped_up_seconds: i32,
    /// The whole time of the running construction as it started (P9-423); `None` without one, and for one
    /// started before the column was kept.
    pub upgrade_total_seconds: Option<i32>,
    /// How often its bonus was activated since the last repair.
    pub bonus_uses: i32,
    /// When the bonus that was activated last ends.
    pub bonus_ends_at: Option<Timestamp>,
    /// When it can be activated again.
    pub bonus_available_at: Option<Timestamp>,
}

/// A material of the Warehouse (`game.clan_material`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClanMaterialRow {
    /// `content.item`.
    pub item_id: i32,
    /// Pieces.
    pub amount: i64,
}

/// A living clan with everything that belongs to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanState {
    /// The clan.
    pub clan: ClanRow,
    /// Its members, by character.
    pub members: Vec<ClanMemberRow>,
    /// Its open applications, oldest first.
    pub applications: Vec<ClanApplicationRow>,
    /// Its buildings, by number.
    pub buildings: Vec<ClanBuildingRow>,
    /// The materials in its Warehouse, by item.
    pub materials: Vec<ClanMaterialRow>,
    /// The items in its Clan Bank, by slot (Phase 6 Task 12c).
    pub bank: Vec<CharacterItem>,
}

/// An entry of the clan's diary (`game.clan_log`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClanLogRow {
    /// Its number.
    pub id: i64,
    /// Who it is about.
    pub character: Option<CharacterId>,
    /// What happened.
    pub event: ClanLogEvent,
    /// The balance that changed.
    pub currency: Option<ClanCurrency>,
    /// The material that changed.
    pub item_id: Option<i32>,
    /// Signed change of the balance or the material.
    pub delta: Option<i64>,
    /// The balance or the pieces after it.
    pub balance_after: Option<i64>,
    /// When.
    pub happened_at: Timestamp,
}

/// What a committed record made that the caller cannot know before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClanCommitted {
    /// The number of a founded clan.
    pub founded: Option<ClanId>,
    /// What a removed member got back.
    pub refund: Option<Refund>,
    /// The number of an application.
    pub application: Option<i64>,
}

/// The refund of a removed member (K227 (1)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refund {
    /// What it got: the gold waits in its My Orders box, the rest is on the character and the account.
    pub paid: Balances,
    /// The character's stored `loyalty` after it.
    pub battle_points: i64,
    /// The character's stored `action_points` after it.
    pub action_points: i32,
}

/// Reads clans and applies their records.
pub trait ClanRepo: Send + Sync {
    /// Every living clan, by number, read in one snapshot.
    fn load_all(&self) -> impl Future<Output = Result<Vec<ClanState>, DbError>> + Send;

    /// One living clan; `None` when it is disbanded or was never there. It waits for a record of the clan
    /// that is still being written, also one whose connection broke at its commit, so it shows how that
    /// record ended.
    fn read(&self, id: ClanId) -> impl Future<Output = Result<Option<ClanState>, DbError>> + Send;

    /// The clan `member` is in, with the promise of [`Self::read`] for the records of the member: for a
    /// founding whose answer was lost, when nobody knows the number of the clan.
    fn clan_of(
        &self,
        member: CharacterId,
    ) -> impl Future<Output = Result<Option<ClanState>, DbError>> + Send;

    /// The newest `limit` entries of a clan's diary below the entry `before`, newest first.
    fn log(
        &self,
        id: ClanId,
        before: Option<i64>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<ClanLogRow>, DbError>> + Send;

    /// Applies `record` in one database transaction, or nothing of it (module documentation).
    fn commit(
        &self,
        record: &ClanRecord,
    ) -> impl Future<Output = Result<ClanCommitted, ClanError>> + Send;
}

/// Clans in Postgres.
#[derive(Debug, Clone)]
pub struct PgClanRepo {
    pool: PgPool,
}

impl PgClanRepo {
    /// A repository on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl ClanRepo for PgClanRepo {
    fn load_all(&self) -> impl Future<Output = Result<Vec<ClanState>, DbError>> + Send {
        read::clans(self.pool.clone(), None)
    }

    fn read(&self, id: ClanId) -> impl Future<Output = Result<Option<ClanState>, DbError>> + Send {
        read::decided(self.pool.clone(), id)
    }

    fn clan_of(
        &self,
        member: CharacterId,
    ) -> impl Future<Output = Result<Option<ClanState>, DbError>> + Send {
        read::of_member(self.pool.clone(), member)
    }

    fn log(
        &self,
        id: ClanId,
        before: Option<i64>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<ClanLogRow>, DbError>> + Send {
        read::log(self.pool.clone(), id, before, limit)
    }

    fn commit(
        &self,
        record: &ClanRecord,
    ) -> impl Future<Output = Result<ClanCommitted, ClanError>> + Send {
        commit::apply(self.pool.clone(), record.clone())
    }
}

/// The reasons a record is refused with: the same from Postgres and from memory.
pub(super) mod refusal {
    /// A record whose sides do not fit together.
    pub(in crate::repo) const NO_CHANGE: &str = "the record is no change of a clan";
    /// A clan that is not there, disbanded or not as the record expects.
    pub(in crate::repo) const NO_CLAN: &str = "no such clan";
    /// A member that is not there, of another rank or with another donated total.
    pub(in crate::repo) const NO_MEMBER: &str = "no such member of the clan";
    /// A character that has a clan.
    pub(in crate::repo) const HAS_CLAN: &str = "the character is in a clan";
    /// A character of the other nation, or a clan without a free place.
    pub const CANNOT_JOIN: &str = "the clan is full or of the other nation";
    /// A second application, or one that is gone.
    pub(in crate::repo) const NO_APPLICATION: &str = "the application exists already or is gone";
    /// A price the clan's balances do not cover.
    pub(in crate::repo) const BALANCE_REFUSED: &str = "a balance of the clan would fall below 0";
    /// One assistant too many.
    pub(in crate::repo) const ASSISTANTS: &str = "the clan has all its assistants";
    /// A clan with an ally, or a pair that may not be one.
    pub(in crate::repo) const ALLIANCE: &str = "the alliance does not allow it";
    /// A cape, building or premium that is another by now.
    pub(in crate::repo) const STALE: &str = "the clan's state is another by now";
    /// A Clan Bank that is not open to a deposit, or that is not empty at the end of the clan.
    pub(in crate::repo) const BANK: &str = "the Clan Bank is closed or not empty";
    /// A clan whose treasury holds gold is not disbanded: no gold is lost with a clan (K273 (4), P9-418).
    pub(in crate::repo) const TREASURY: &str = "the clan's treasury holds gold";
    /// Materials the Warehouse does not hold, or a kind it has no place for.
    pub(in crate::repo) const MATERIALS: &str = "the Warehouse lacks the materials or the place";
    /// A kick of a member that donated more of a currency than the clan holds now (official, F 17977 / F 17971;
    /// K411 (9), which supersedes K227 (1)).
    pub const KICK_UNCOVERED: &str = "the clan holds less than the member donated";
    /// A clan nation change: a character of a member account wears an item (official forum guide).
    pub const NATION_WORN: &str = "a character of a member account wears an item";
    /// A clan nation change: a character of a member account is in another clan (official forum guide).
    pub const NATION_OTHER_CLAN: &str = "a character of a member account is in another clan";
    /// A clan nation change: a character of a member account has an accepted quest (guessed, as the character's
    /// own nation change).
    pub const NATION_QUESTS: &str = "a character of a member account has an accepted quest";
    /// A clan nation change: a character of a member account has no counterpart in the other nation.
    pub const NATION_NO_COUNTERPART: &str =
        "a character of a member account has no counterpart in the other nation";
}
