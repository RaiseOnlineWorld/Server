use std::future::Future;
use std::sync::Arc;

use glam::{IVec3, Vec3};
use jiff::Timestamp;
use jiff::civil::Date;
use ro_util::{AccountId, CharacterId, Clock, SystemClock};
use sqlx::PgPool;

use super::economy_log::{self, EconomyLogEntry, ReasonCode};
use super::profession::CharacterProfession;
use super::quest::{QuestJobError, QuestJobRecord, SaveReport};
use super::saved_skill::SavedSkill;
use super::{timestamp, violated_constraint};
use crate::DbError;
use crate::password::PasswordHash;

/// Length of `game.character.morph_array` (`character_morph_array_check`; character.md decision 6).
pub const MORPH_ARRAY_LEN: usize = 123;
/// `skill_point0` (unspent) and `skill_point1` to `skill_point10` (one per tree).
pub const SKILL_POINT_COLUMNS: usize = 11;

/// The saved appearance (`DataBasePlayerSkinSavedStruct`); the race is the character's own. Types
/// follow the columns: the indices and sliders are `u8` in the SDK struct and checked 0 to 255 by the
/// table, the colours are packed signed integers as in HTTP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appearance {
    pub skin_color_index: i16,
    pub eye_index: i16,
    pub hair_index: i16,
    pub hair_color: i32,
    pub eye_color: i32,
    pub lip_edge_color: i32,
    pub lip_center_color: i32,
    pub eye_shadow_color: i32,
    pub eyelash_color: i32,
    /// 255 = none.
    pub head_tattoo_image_index: i16,
    pub tattoo_color: i32,
    pub mask_scalar: i16,
    pub fade_distance: i16,
    /// [`MORPH_ARRAY_LEN`] bytes, one `int8` slider per position.
    pub morph_array: Vec<u8>,
}

/// A character to insert. The slot is not part of it: creation takes the lowest free one. Everything
/// not named here takes the column default (level aside, which the caller states). `nation`, `race` and `class` are the raw enum values of the columns.
#[derive(Debug, Clone, PartialEq)]
pub struct NewCharacter {
    pub account: AccountId,
    pub name: String,
    pub nation: i32,
    pub race: i32,
    pub class: i32,
    pub level: i32,
    pub experience: i64,
    pub health: i32,
    pub mana: i32,
    pub strength: i32,
    pub stamina: i32,
    pub dexterity: i32,
    pub intelligence: i32,
    pub charisma: i32,
    pub stat_points: i32,
    pub skill_points: [i32; SKILL_POINT_COLUMNS],
    pub zone_id: i32,
    /// Stored as whole centimetres, truncated toward zero.
    pub position: Vec3,
    pub rotation_yaw: f32,
    pub appearance: Appearance,
    /// What the start template gives (`content.character_new_*`, K98 O-2, K101).
    pub start: StartGrant,
    /// Names of the columns whose value is `guessed` in the content (R-PROTO-10). Not stored: it only
    /// lets the creating code and its tests state which values are guesses.
    pub guessed_fields: Vec<&'static str>,
}

/// The start template of a new character, resolved for one nation and class
/// (`docs/data/tables/character_new_*.md`). Creation writes it in the same transaction as the character.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartGrant {
    /// Written on the new character (`game.character.gold`).
    pub gold: i64,
    /// Written on the new character.
    pub loyalty: i64,
    /// Written on the new character.
    pub loyalty_monthly: i64,
    /// Written on the new character.
    pub action_points: i32,
    /// Added to the account's bank only when this is the account's first character ever; deleted
    /// characters count (K101).
    pub bank_money: i64,
    /// Items made for the new character, each with its own serial.
    pub items: Vec<StartItem>,
    /// Shortcuts written to the new character's skill bar.
    pub shortcuts: Vec<StartShortcut>,
    /// The `game.economy_log` reason of the gift (P9-306, K284): `Some` writes one gold row for
    /// [`Self::gold`] and one item row per item of [`Self::items`] in the creation transaction, at the
    /// character's `created_at` and without a counterpart (the server gives it). The content's start
    /// template sets `ServerEconomyReason::NewCharacterGift`; `None` writes no row (characters made
    /// by tests of other things). Loyalty, Action Points and the account's bank money are no carried
    /// gold and no item, so they have no row.
    pub gift_reason: Option<ReasonCode>,
}

impl StartGrant {
    /// The economy log rows of the gift ([`Self::gift_reason`]): the gold first, then the items in
    /// grant order. Empty without a reason; no gold row for 0 gold (a log row never holds a 0).
    pub(crate) fn gift_log(&self) -> Vec<EconomyLogEntry> {
        let Some(reason) = self.gift_reason else {
            return Vec::new();
        };
        let gold = std::num::NonZeroI64::new(self.gold)
            .map(|delta| EconomyLogEntry::Gold { delta, reason });
        let items = self.items.iter().filter_map(move |item| {
            std::num::NonZeroI32::new(item.amount).map(|amount| EconomyLogEntry::Item {
                serial: item.serial,
                item_id: item.item_id,
                amount,
                reason,
            })
        });
        gold.into_iter().chain(items).collect()
    }
}

/// One item of a [`StartGrant`]: a new `game.item_instance` in a `game.inventory_slot` of the character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartItem {
    /// `item_instance.item_serial`: drawn by the caller from a CSPRNG (K58), 1 ..= `i64::MAX`.
    pub serial: i64,
    pub item_id: i32,
    /// `ELogTimingProcessSourceType`: 2 inventory, 3 equipment or 4 bag (never the account's bank).
    pub container: i16,
    pub slot_number: i32,
    pub amount: i32,
    pub duration: i32,
    /// `ItemFlag` value.
    pub item_flag: i16,
    /// The item expires this many hours after the creation; `None` = never.
    pub expiration_hours: Option<i32>,
}

/// One shortcut of a [`StartGrant`] (`game.character_skillbar`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartShortcut {
    pub bar: i16,
    pub slot: i16,
    pub magic_id: i32,
}

/// One rune socket of a stored item (`game.item_instance.rune<n>_*`, item_instance.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ItemRune {
    /// `is_rune<n>_slot_empty`.
    pub is_empty: bool,
    /// `is_rune<n>_slot_open`.
    pub is_open: bool,
    /// `rune<n>_type` (`ERuinType`).
    pub kind: i16,
    /// `rune<n>_value`.
    pub value: i32,
    /// `rune<n>_limited_slot` (`ERuinLimitedSlotType`).
    pub limited_slot: i16,
    /// `rune<n>_flag` (`ERuinFlagType`).
    pub flag: i16,
    /// `rune<n>_expires_at`; `None` = never.
    pub expires_at: Option<Timestamp>,
}

/// An item a character holds: a `game.item_instance` in a container of `game.inventory_slot`, the
/// character's own (inventory, equipment or bag) or its account's bank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterItem {
    /// `item_serial`.
    pub serial: i64,
    /// `item_id` (`content.item`).
    pub item_id: i32,
    /// `ELogTimingProcessSourceType`: 2 inventory, 3 equipment, 4 bag, 5 the account's bank.
    pub container: i16,
    /// Index inside the container.
    pub slot_number: i32,
    /// Stack count.
    pub amount: i32,
    /// What is left of the item's duration (unit unresolved, item_instance.md).
    pub duration: i32,
    /// `remaining_rental_time` as sent (meaning unresolved, `guessed` column).
    pub remaining_rental_time: i32,
    /// `None` = never expires.
    pub expires_at: Option<Timestamp>,
    /// `ItemFlag` value.
    pub item_flag: i16,
    /// `is_test_shop_item`: the open test shop gave the item (K59).
    pub is_test_shop_item: bool,
    /// The four rune sockets.
    pub runes: [ItemRune; 4],
}

/// `ItemFlag` 18 ITEM_FLAG_WAITINGPROCESS: an in-memory lock that is never stored; a stored one is
/// cleared at character load (item_instance.md section 4, K59).
pub const WAITING_PROCESS_ITEM_FLAG: i16 = 18;

/// `ELogTimingProcessSourceType` containers of a character and their sizes, as the
/// `inventory_slot_slot_number_check` of `game.inventory_slot` (K58): inventory, equipment, bag.
pub const CHARACTER_CONTAINERS: [(i16, i32); 3] = [(2, 32), (3, 40), (4, 100)];
/// The equipment container (`ELogTimingProcessSourceType::Equipment`).
pub const EQUIPMENT_CONTAINER: i16 = 3;
/// The bank (`ELogTimingProcessSourceType::Bank`) and its size: the one container whose slots belong
/// to the account, not to a character (`inventory_slot_owner_check`, K57).
pub const BANK_CONTAINER: (i16, i32) = (5, 160);
/// The containers from this number on are the server's own (catalog enum `ServerContainer`): no client
/// shows them, a character's load skips them and no item transaction may name them.
pub const SERVER_CONTAINERS_FROM: i16 = 100;
/// Goods on sale (`ServerContainer::MarketEscrow`) and the number of its slots; its slots belong to the
/// seller (Phase 6 Task 3).
pub const MARKET_ESCROW_CONTAINER: (i16, i32) = (100, 128);
/// The My Orders box (`ServerContainer::MarketClaim`) and the number of its slots; its slots belong to who
/// may take the goods (Phase 6 Task 3).
pub const MARKET_CLAIM_CONTAINER: (i16, i32) = (101, 256);
/// The Clan Bank (`ServerContainer::ClanBank`) and the most slots it can have; its slots belong to the clan
/// (Phase 6 Task 12c).
pub const CLAN_BANK_CONTAINER: (i16, i32) = (103, 256);

/// One worn item of a character list (`/characters` `items`, G-P1-30): the item and its equipment
/// slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EquippedItemRow {
    /// The character that wears it.
    pub character: CharacterId,
    /// `item_instance.item_id`.
    pub item_id: i32,
    /// `inventory_slot.slot_number` (an `EquipmentType` value).
    pub slot_number: i32,
}
/// Bars and slots of the skill bar (`character_skillbar_bar_check`, `character_skillbar_slot_check`).
pub const SKILLBAR_BARS: i16 = 8;
pub const SKILLBAR_SLOTS: i16 = 10;
/// `ItemFlag` values with persistence rules that a new item never carries (item_instance.md section 4):
/// 2 DUPLICATE, 18 WAITINGPROCESS, 19 NOSAVEITEM.
pub const FORBIDDEN_NEW_ITEM_FLAGS: [i16; 3] = [2, 18, 19];

/// A row of `game.character`.
#[derive(Debug, Clone, PartialEq)]
pub struct CharacterRow {
    pub id: CharacterId,
    pub account: AccountId,
    pub slot: i16,
    pub name: String,
    pub nation: i32,
    pub race: i32,
    pub class: i32,
    pub level: i32,
    pub experience: i64,
    pub health: i32,
    pub mana: i32,
    pub strength: i32,
    pub stamina: i32,
    pub dexterity: i32,
    pub intelligence: i32,
    pub charisma: i32,
    pub stat_points: i32,
    pub skill_points: [i32; SKILL_POINT_COLUMNS],
    pub awake_level: i32,
    pub action_points: i32,
    /// The game day the action points belong to; `None` = never written with a day.
    pub action_points_reset_day: Option<Date>,
    pub gold: i64,
    pub loyalty: i64,
    pub loyalty_monthly: i64,
    /// The season [`Self::loyalty_monthly`] belongs to (`game.ranking_period`); `None` = saved in none yet.
    pub loyalty_period: Option<i64>,
    pub verify_rank: i16,
    pub zone_id: i32,
    /// The channel of `zone_id` the character was last saved on (K127); `None` = never saved on a
    /// channel.
    pub channel: Option<u16>,
    /// The gate name of the resurrection point the character chose (K242 (4)); `None` = none chosen.
    pub resurrection_gate_name: Option<String>,
    /// Whole centimetres.
    pub position: IVec3,
    pub rotation_yaw: f32,
    pub appearance: Appearance,
    pub game_total_seconds: i32,
    pub logged_out_at: Option<Timestamp>,
    pub created_at: Timestamp,
    /// Nobody may look at the character's equipment (Phase 8 Task 35).
    pub hides_equipment_info: bool,
}

/// A character as it enters the game: its row, its items and the values of its account that the
/// player carries in the zone (the bank lives on the account, `game.account.bank_money`).
#[derive(Debug, Clone, PartialEq)]
pub struct CharacterEntry {
    pub row: CharacterRow,
    /// `game.account.bank_money` of the character's account.
    pub bank_money: i64,
    /// The account's item protection password (`game.account.seal_password_hash`, Phase 4 Task 11c);
    /// `None` until its first protection. Read in the same transaction.
    pub seal_password: Option<PasswordHash>,
    /// The account's premiums (`game.account_premium`, Phase 4 Task 14), by kind and server; ended
    /// ones included. Read in the same transaction.
    pub premiums: Vec<super::premium::AccountPremium>,
    /// The punishments of the account and the character (`game.character_punishment`, Phase 6 Task 19),
    /// ended ones included. Read in the same transaction.
    pub punishments: Vec<super::moderation::PunishmentRow>,
    /// The character's inventory, equipment and bag items and the items of its account's bank
    /// ([`BANK_CONTAINER`]), by container and slot (K101 start items in Phase 1). A stored [`WAITING_PROCESS_ITEM_FLAG`] is cleared to 0 at this load and logged at
    /// `warn` (K59).
    pub items: Vec<CharacterItem>,
    /// The character's skill bar (`game.character_skillbar`), ordered by bar, then slot. Empty slots
    /// have no row. Read in the same transaction as the rest of the entry.
    pub shortcuts: Vec<CharacterShortcut>,
    /// The character's saved buffs (`game.character_saved_skill`, Phase 3 Task 28), ordered by skill;
    /// ended ones included (the game drops them with its own clock). Read in the same transaction.
    pub saved_skills: Vec<SavedSkill>,
    /// The character's professions (`game.character_profession`, Phase 4 Task 32), ordered by
    /// profession; a profession without a row has no experience and no cooldown.
    pub professions: Vec<CharacterProfession>,
    /// The character's registered mounts and pets (`game.character_animal`, Phase 4 Task 13): the
    /// living ones, in the order they were registered (the ended ones are deleted by the load).
    pub animals: Vec<super::animal::CharacterAnimal>,
    /// The player helper's time (`game.character_helper`, Phase 4 Task 33); all zero without a row.
    pub helper: super::helper::CharacterHelper,
    /// The character's auto-loot filter (`game.character_auto_loot`, Phase 4 Task 35); `None`: it never
    /// set one.
    pub auto_loot: Option<super::auto_loot::CharacterAutoLoot>,
    /// Every quest row of the character (`game.quest_progress`, Phase 5 Task 8), by quest: those of quests
    /// the build no longer has included. A row that cannot be read fails the whole entry.
    pub quests: Vec<super::quest::QuestRow>,
    /// The last daily quest resets of the character and its account (Phase 5 Task 13).
    pub quest_resets: super::quest_reset::QuestResets,
    /// The quest skills the character has unlocked (`game.character_skill_quest`, Phase 5 Task 16), of every
    /// class and nation it ever had, by number. Rows that cannot be read fail the whole entry.
    pub unlocked_skills: Vec<super::skill_unlock::SkillUnlock>,
    /// The account's places in the daily sign-in lists (`game.account_sign_in`, Phase 7 Task 27),
    /// by event; empty before its first gift (K250).
    pub sign_ins: Vec<super::sign_in::AccountSignIn>,
    /// The account's bingo cards (`game.account_bingo_*`, Phase 7 Task 29), by event; empty before its first.
    pub bingo: Vec<super::bingo::StoredBingoCard>,
    /// The earliest next spin of the quest wheel (`game.player_event_timing`, Phase 5 Task 14); `None`
    /// before the first one.
    pub next_wheel_spin: Option<Timestamp>,
}

/// One stored skill bar entry (`game.character_skillbar`; Rise `SKILLSHOTCUT`: `bar` is `Colum`,
/// `slot` is `slot`, `magic_id` is `SkillNo`). The table checks bar 0..8 and slot 0..10.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharacterShortcut {
    pub bar: i16,
    pub slot: i16,
    pub magic_id: i32,
}

/// What a save writes: the volatile values of a character in the world.
///
/// Gold and items are not part of a save as values (spec 11.4, Phase 3 Task 15): only item
/// transactions write them ([`super::item::ItemRepo`]), relative to the stored value and in the
/// character's queue order. A save that carried an absolute balance or amount could write a stale
/// one over a committed exchange (it may be queued while the exchange is still pending in memory).
/// What a save does write of the items is relative or conditional, in the same queue order: the
/// pieces used in memory ([`Self::item_decrements`], K173 (1)) and the durations worn in memory
/// ([`Self::item_durations`], K171 (1)), and the rune flags of ended runes ([`Self::item_rune_flags`],
/// Phase 4 Task 27).
#[derive(Debug, Clone, PartialEq)]
pub struct CharacterSnapshot {
    pub id: CharacterId,
    pub zone_id: i32,
    /// The channel of `zone_id` the character is on (K127).
    pub channel: Option<u16>,
    /// Stored as whole centimetres, truncated toward zero (a NaN is stored as 0, an infinity
    /// saturates).
    pub position: Vec3,
    pub rotation_yaw: f32,
    pub level: i32,
    pub experience: i64,
    /// Whether the save writes [`Self::level`] and [`Self::experience`] (P9-481, plan Phase 7 rule 4). `false`
    /// while a price in experience waits for its commit and after its outcome was unknown: the price is taken
    /// from the stored value, which a save of the number from before it would undo.
    pub writes_level_and_experience: bool,
    pub health: i32,
    pub mana: i32,
    pub appearance: Appearance,
    pub game_total_seconds: i32,
    pub logged_out_at: Option<Timestamp>,
    /// The skill bar to store (Phase 2 Task 11, RPC 304): `Some` replaces every
    /// `game.character_skillbar` row of the character in the save's transaction (an empty list
    /// clears the bar; an empty slot has no row); `None` leaves the rows as they are.
    pub shortcuts: Option<Vec<CharacterShortcut>>,
    /// The saved buffs to store (Phase 3 Task 28, written by the final save): `Some` replaces every
    /// `game.character_saved_skill` row of the character in the save's transaction (an empty list
    /// clears them); `None` leaves the rows as they are.
    pub saved_skills: Option<Vec<SavedSkill>>,
    /// The professions to store (Phase 4 Task 32): `Some` replaces every
    /// `game.character_profession` row of the character in the save's transaction (experience and
    /// cooldown together, K207 (5)); `None` leaves the rows as they are.
    pub professions: Option<Vec<CharacterProfession>>,
    /// The progression to store (Phase 3 Task 27): `Some` writes the base stats and the free stat and
    /// skill points in the save's transaction; `None` leaves them as they
    /// are. Its awake level is never written (the awakening's transaction is the only writer, Phase 4
    /// Task 27 review C1): [`Self::experience`] is written only where the stored awake level is still
    /// this one, so a save built before an awakening never writes the old counter over it. In the same way the
    /// base stats, the points and [`Self::shortcuts`] are written only where the stored class is still
    /// this one: a change of the class writes them in its own transaction (Phase 4 Task 34, Task 20).
    pub progress: Option<CharacterProgress>,
    /// The durations of the character's items that changed in memory (K171 (1): durability wear
    /// is written with the save, never per hit): each is set in the save's transaction where the
    /// character still holds the item (a conditional update); an item it no longer holds is
    /// skipped and logged.
    pub item_durations: Vec<ItemDuration>,
    /// The pieces of consumables the character used in memory and that no item transaction
    /// carried yet (K173 (1): an arrow release, a potion's or food's use is never a job of its
    /// own), one entry per stack: each is taken from its stack in the save's transaction, relative
    /// to the stored amount, the row removed when none is left. A stack that is not at the
    /// expected place or holds fewer pieces is skipped and logged (memory and the database
    /// disagree; nothing is taken). Written after `item_durations`.
    pub item_decrements: Vec<super::item::ItemDecrement>,
    /// The rune flags of the character's items that changed in memory (Phase 4 Task 27: a timed rune
    /// whose time passed becomes `Reforgable`; K171 (1): written with the save, never per event): each
    /// item's four flags are set in the save's transaction where the character still holds the item
    /// (a conditional update, like [`Self::item_durations`]); an item it no longer holds is skipped
    /// and logged.
    pub item_rune_flags: Vec<ItemRuneFlags>,
    /// The account's premiums to store (Phase 4 Task 14): `Some` once they changed in this entry,
    /// and then in every later save of it, so a coalesced or dropped save loses nothing; `None`
    /// leaves the rows as they are.
    pub premiums: Option<super::premium::AccountPremiumSave>,
    /// The player helper's used time to store (Phase 4 Task 33): `Some` once it changed in this entry,
    /// and then in every later save of it, like [`Self::premiums`]. What was bought is not in it: only
    /// the item transactions write that.
    pub helper: Option<super::helper::CharacterHelperSave>,
    /// The auto-loot filter to store (Phase 4 Task 35): `Some` once the player set one in this entry,
    /// and then in every later save of it; `None` leaves the row as it is.
    pub auto_loot: Option<super::auto_loot::CharacterAutoLoot>,
    /// Whether nobody may look at the equipment (Phase 8 Task 35): `Some` once it changed in this entry,
    /// and then in every later save of it; `None` leaves it as it is.
    pub hides_equipment_info: Option<bool>,
    /// The battle points and action points earned or lost in memory that no save and no payment took yet
    /// (Phase 6 Task 12): added to the stored values, like [`Self::item_decrements`], so a donation or a
    /// refund written meanwhile stays. What a quest owes is not in it: the quest part pays that.
    pub points: Option<super::points::PointDelta>,
    /// The quest part (Phase 5 Task 8, [`super::quest`]): every accepted quest that changed and every
    /// owed value that was given, since the last save whose [`SaveReport`] came back.
    pub quests: super::quest::QuestSave,
    /// The waiting rewards whose experience or battle points are in this save's values
    /// (`game.pending_reward`, Phase 7 Task 7): marked delivered in the save's transaction, each once. Every
    /// later save of the entry names them again, so a coalesced or dropped save loses nothing. A battle
    /// point row stands here only when the save writes the battle points; experience is settled only where
    /// the save writes it too ([`Self::progress`]).
    pub settled_rewards: Vec<i64>,
}

/// One item duration a save writes ([`CharacterSnapshot::item_durations`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemDuration {
    /// `item_serial`.
    pub serial: i64,
    /// The duration the item has now, not negative.
    pub duration: i32,
}

/// The rune flags of one item a save writes ([`CharacterSnapshot::item_rune_flags`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemRuneFlags {
    /// `item_serial`.
    pub serial: i64,
    /// `rune1_flag` … `rune4_flag` (`ERuinFlagType`).
    pub flags: [i16; 4],
}

/// The progression values of a character a save writes (Phase 3 Task 27): what experience,
/// level-ups, point requests and resets change in the world. The battle points are not in it: they are
/// written as a difference ([`CharacterSnapshot::points`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharacterProgress {
    pub strength: i32,
    pub stamina: i32,
    pub dexterity: i32,
    pub intelligence: i32,
    pub charisma: i32,
    pub stat_points: i32,
    /// `skill_point0` (unspent) … `skill_point10`.
    pub skill_points: [i32; SKILL_POINT_COLUMNS],
    /// The awake level memory held when the save was built: not written, it guards the experience
    /// ([`CharacterSnapshot::progress`]).
    pub awake_level: i32,
    /// The class memory held when the save was built: not written, it guards the stats and the points
    /// ([`CharacterSnapshot::progress`]).
    pub class: i32,
}

#[derive(Debug, thiserror::Error)]
pub enum CreateCharacterError {
    /// A living character has this name, ignoring case (a deleted one does not count, K68).
    #[error("character name is taken")]
    NameTaken,
    /// The account has no free slot (all four are taken by living characters).
    #[error("no free character slot")]
    SlotTaken,
    /// The account belongs to another nation.
    #[error("the account belongs to another nation")]
    NationMismatch,
    /// Not 3 to 20 characters of `A-Z a-z 0-9 _` (K97).
    #[error("character name is not valid")]
    InvalidName,
    /// A value the table's CHECKs would refuse; names the field.
    #[error("value of `{0}` is out of range")]
    InvalidValue(&'static str),
    #[error("no such account")]
    AccountMissing,
    #[error(transparent)]
    Db(#[from] DbError),
}

/// The character name rule of K97 (the table's `character_name_check`): ASCII letters, digits and
/// underscore, 3 to 20 characters. This IS the rule, not a part of it.
pub fn valid_character_name(name: &str) -> bool {
    (MIN_NAME_LEN..=MAX_NAME_LEN).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

const MIN_NAME_LEN: usize = 3;
const MAX_NAME_LEN: usize = 20;
/// Number of character slots of an account (`character_slot_check`: 0 to 3).
pub const SLOT_COUNT: i16 = 4;
/// Largest value of the u8 columns (stats, indices, sliders).
const U8_MAX: i64 = 255;

fn in_u8(value: i64) -> bool {
    (0..=U8_MAX).contains(&value)
}

/// The checks the table's CHECK constraints make, in one place, so that the Postgres and the memory
/// repository refuse the same input the same way. Order: name, then the values in column order.
pub(crate) fn validate_new(new: &NewCharacter) -> Result<(), CreateCharacterError> {
    use CreateCharacterError::{InvalidName, InvalidValue};
    if !valid_character_name(&new.name) {
        return Err(InvalidName);
    }
    let non_negative: [(&'static str, i64); 5] = [
        ("experience", new.experience),
        ("health", i64::from(new.health)),
        ("mana", i64::from(new.mana)),
        ("stat_points", i64::from(new.stat_points)),
        ("level", i64::from(new.level)),
    ];
    if let Some((name, _)) = non_negative.iter().find(|(_, v)| *v < 0) {
        return Err(InvalidValue(name));
    }
    if new.skill_points.iter().any(|v| *v < 0) {
        return Err(InvalidValue("skill_points"));
    }
    let bytes: [(&'static str, i64); 11] = [
        ("strength", i64::from(new.strength)),
        ("stamina", i64::from(new.stamina)),
        ("dexterity", i64::from(new.dexterity)),
        ("intelligence", i64::from(new.intelligence)),
        ("charisma", i64::from(new.charisma)),
        (
            "skin_color_index",
            i64::from(new.appearance.skin_color_index),
        ),
        ("eye_index", i64::from(new.appearance.eye_index)),
        ("hair_index", i64::from(new.appearance.hair_index)),
        (
            "head_tattoo_image_index",
            i64::from(new.appearance.head_tattoo_image_index),
        ),
        ("mask_scalar", i64::from(new.appearance.mask_scalar)),
        ("fade_distance", i64::from(new.appearance.fade_distance)),
    ];
    if let Some((name, _)) = bytes.iter().find(|(_, v)| !in_u8(*v)) {
        return Err(InvalidValue(name));
    }
    if new.appearance.morph_array.len() != MORPH_ARRAY_LEN {
        return Err(InvalidValue("morph_array"));
    }
    validate_grant(&new.start)
}

/// The checks of the target tables' CHECKs and keys for a [`StartGrant`]: amounts not negative, every
/// item in a character container slot and with a positive serial, no slot, serial or shortcut twice.
fn validate_grant(start: &StartGrant) -> Result<(), CreateCharacterError> {
    use CreateCharacterError::InvalidValue;
    let amounts: [(&'static str, i64); 5] = [
        ("gold", start.gold),
        ("loyalty", start.loyalty),
        ("loyalty_monthly", start.loyalty_monthly),
        ("action_points", i64::from(start.action_points)),
        ("bank_money", start.bank_money),
    ];
    if let Some((name, _)) = amounts.iter().find(|(_, v)| *v < 0) {
        return Err(InvalidValue(name));
    }
    let mut places = std::collections::BTreeSet::new();
    let mut serials = std::collections::BTreeSet::new();
    for item in &start.items {
        let size = CHARACTER_CONTAINERS
            .iter()
            .find(|(container, _)| *container == item.container)
            .map(|(_, size)| *size)
            .ok_or(InvalidValue("container"))?;
        if !(0..size).contains(&item.slot_number)
            || !places.insert((item.container, item.slot_number))
        {
            return Err(InvalidValue("slot_number"));
        }
        if item.serial <= 0 || !serials.insert(item.serial) {
            return Err(InvalidValue("item_serial"));
        }
        if item.amount <= 0 {
            return Err(InvalidValue("amount"));
        }
        if item.duration < 0 {
            return Err(InvalidValue("duration"));
        }
        if item.expiration_hours.is_some_and(|h| h <= 0) {
            return Err(InvalidValue("expiration_hours"));
        }
        if FORBIDDEN_NEW_ITEM_FLAGS.contains(&item.item_flag) || item.item_flag < 0 {
            return Err(InvalidValue("item_flag"));
        }
    }
    let mut shortcuts = std::collections::BTreeSet::new();
    for shortcut in &start.shortcuts {
        if !(0..SKILLBAR_BARS).contains(&shortcut.bar)
            || !(0..SKILLBAR_SLOTS).contains(&shortcut.slot)
            || !shortcuts.insert((shortcut.bar, shortcut.slot))
        {
            return Err(InvalidValue("skillbar"));
        }
    }
    Ok(())
}

/// Where a stay detached from the stored character sent the player when it left through a zone transfer
/// ([`CharacterRepo::end_detached_stay`]): the destination, as the final save of an attached stay writes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StayExit {
    /// The destination zone.
    pub zone_id: i32,
    /// Its channel.
    pub channel: Option<u16>,
    /// The arrival spot; `None` keeps the stored one.
    pub position: Option<Vec3>,
}

pub trait CharacterRepo: Send + Sync {
    /// The living characters of an account, by slot.
    fn list(
        &self,
        account: AccountId,
    ) -> impl Future<Output = Result<Vec<CharacterRow>, DbError>> + Send;

    /// Creates a character. An account without a nation takes the character's nation.
    fn create(
        &self,
        new: &NewCharacter,
    ) -> impl Future<Output = Result<CharacterRow, CreateCharacterError>> + Send;

    /// The worn items of the living characters of an account (container 3 of
    /// `game.inventory_slot`), by character and slot (`/characters`, G-P1-30).
    fn equipped_items(
        &self,
        account: AccountId,
    ) -> impl Future<Output = Result<Vec<EquippedItemRow>, DbError>> + Send;

    /// `None` for an unknown or deleted character.
    fn load(
        &self,
        id: CharacterId,
    ) -> impl Future<Output = Result<Option<CharacterRow>, DbError>> + Send;

    /// The character with the account values a zone entry needs (the bank money); `None` for an
    /// unknown or deleted character.
    fn load_entry(
        &self,
        id: CharacterId,
    ) -> impl Future<Output = Result<Option<CharacterEntry>, DbError>> + Send;

    /// The punishments of `account` and, with a `character`, of that character (Phase 6 Task 19), ended ones
    /// included: read at a login, a selection and after a GM's change.
    fn punishments(
        &self,
        account: AccountId,
        character: Option<CharacterId>,
    ) -> impl Future<Output = Result<Vec<super::moderation::PunishmentRow>, DbError>> + Send;

    /// Writes `snapshot` in one transaction; what it wrote of the quests.
    fn save_snapshot(
        &self,
        snapshot: &CharacterSnapshot,
    ) -> impl Future<Output = Result<SaveReport, DbError>> + Send;

    /// Adds `points` to the living character `character` in one transaction, as a save adds its
    /// [`CharacterSnapshot::points`], and writes nothing else: what a stay detached from the stored character
    /// keeps (the points of a death match room: official guide F 20151, PN 11.0.4). An empty difference
    /// writes nothing. A repository that keeps no points refuses every one.
    fn add_points(
        &self,
        character: CharacterId,
        points: &super::points::PointDelta,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        let _ = (character, points);
        std::future::ready(Err(DbError::NoSuchRow("character")))
    }

    /// Ends a stay detached from the stored character: adds `points` as [`Self::add_points`] does and, when the stay
    /// left through a zone transfer, writes `exit` in the same transaction, for the login at the destination loads
    /// the stored row and finds its zone there (review r2-lifecycle-1). Nothing else of the stay is written. A
    /// repository that keeps no places writes the points only.
    fn end_detached_stay(
        &self,
        character: CharacterId,
        points: &super::points::PointDelta,
        exit: Option<&StayExit>,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        let _ = exit;
        self.add_points(character, points)
    }

    /// Runs a quest job in one transaction ([`super::quest`]); the same job may run twice. A repository
    /// that keeps no quests refuses every one.
    fn run_quest_job(
        &self,
        job: &QuestJobRecord,
    ) -> impl Future<Output = Result<(), QuestJobError>> + Send {
        let _ = job;
        std::future::ready(Err(QuestJobError::NoQuests))
    }

    /// A GM's change of the identity of characters (Phase 3 Task 32, K163,
    /// [`super::identity`]): one transaction; the identities written, in character order. A nation change ends
    /// the clan memberships of the account's characters (each identity names the clan it left) and is refused
    /// while one of them leads a clan (K306 (4)).
    fn change_identity(
        &self,
        change: &super::identity::IdentityChange,
    ) -> impl Future<
        Output = Result<Vec<super::identity::CharacterIdentity>, super::identity::IdentityError>,
    > + Send;

    /// The `world_route` claim of the character's instance (K123, guessed): the stored route when it
    /// was drawn for the character's current zone, otherwise `fresh`, which is stored with that zone
    /// and returned. `fresh` is 64 lower-case hexadecimal characters (`character_world_route_check`).
    /// `NoSuchRow("character")` for an unknown or deleted character.
    fn world_route(
        &self,
        id: CharacterId,
        fresh: &str,
    ) -> impl Future<Output = Result<String, DbError>> + Send;
}

/// Characters in Postgres. The times it writes or judges itself (a start item's end, the end of a mount
/// or pet entry) come from its injected clock, not the database's (R-ARCH-8, P9-326).
#[derive(Clone)]
pub struct PgCharacterRepo {
    pool: PgPool,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for PgCharacterRepo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PgCharacterRepo")
            .field("pool", &self.pool)
            .finish_non_exhaustive()
    }
}

impl PgCharacterRepo {
    /// The repository on the system clock; the server passes its own clock ([`Self::with_clock`]).
    pub fn new(pool: PgPool) -> Self {
        Self::with_clock(pool, Arc::new(SystemClock))
    }

    /// The repository on `clock`.
    pub fn with_clock(pool: PgPool, clock: Arc<dyn Clock>) -> Self {
        Self { pool, clock }
    }

    /// The time of the injected clock (as `memory.rs` reads it).
    fn now(&self) -> Timestamp {
        Timestamp::from_millisecond(self.clock.unix_millis()).unwrap_or(Timestamp::UNIX_EPOCH)
    }
}

/// All columns of a living character, as the queries return them.
struct RawCharacter {
    character_id: i64,
    account_id: i64,
    slot: i16,
    name: String,
    nation: i32,
    race: i32,
    class: i32,
    level: i32,
    experience: i64,
    health: i32,
    mana: i32,
    strength: i32,
    stamina: i32,
    dexterity: i32,
    intelligence: i32,
    charisma: i32,
    stat_points: i32,
    skill_points: Vec<i32>,
    awake_level: i32,
    action_points: i32,
    action_points_reset_day: Option<String>,
    gold: i64,
    loyalty: i64,
    loyalty_monthly: i64,
    loyalty_period_id: Option<i64>,
    verify_rank: i16,
    zone_id: i32,
    channel: Option<i16>,
    resurrection_gate_name: Option<String>,
    position_x: i32,
    position_y: i32,
    position_z: i32,
    rotation_yaw: f32,
    skin_color_index: i16,
    eye_index: i16,
    hair_index: i16,
    hair_color: i32,
    eye_color: i32,
    lip_edge_color: i32,
    lip_center_color: i32,
    eye_shadow_color: i32,
    eyelash_color: i32,
    head_tattoo_image_index: i16,
    tattoo_color: i32,
    mask_scalar: i16,
    fade_distance: i16,
    morph_array: Vec<u8>,
    game_total_seconds: i32,
    logged_out_micros: Option<i64>,
    created_micros: i64,
    hides_equipment_info: bool,
}

impl TryFrom<RawCharacter> for CharacterRow {
    type Error = DbError;

    fn try_from(r: RawCharacter) -> Result<Self, DbError> {
        let skill_points: [i32; SKILL_POINT_COLUMNS] = r
            .skill_points
            .try_into()
            .map_err(|_| DbError::StoredValue("skill_points"))?;
        Ok(Self {
            id: CharacterId(r.character_id),
            account: AccountId(r.account_id),
            slot: r.slot,
            name: r.name,
            nation: r.nation,
            race: r.race,
            class: r.class,
            level: r.level,
            experience: r.experience,
            health: r.health,
            mana: r.mana,
            strength: r.strength,
            stamina: r.stamina,
            dexterity: r.dexterity,
            intelligence: r.intelligence,
            charisma: r.charisma,
            stat_points: r.stat_points,
            skill_points,
            awake_level: r.awake_level,
            action_points: r.action_points,
            action_points_reset_day: r
                .action_points_reset_day
                .map(|day| day.parse())
                .transpose()
                .map_err(|_| DbError::StoredValue("action_points_reset_day"))?,
            gold: r.gold,
            loyalty: r.loyalty,
            loyalty_monthly: r.loyalty_monthly,
            loyalty_period: r.loyalty_period_id,
            verify_rank: r.verify_rank,
            zone_id: r.zone_id,
            channel: r
                .channel
                .map(u16::try_from)
                .transpose()
                .map_err(|_| DbError::StoredValue("channel"))?,
            resurrection_gate_name: r.resurrection_gate_name,
            position: IVec3::new(r.position_x, r.position_y, r.position_z),
            rotation_yaw: r.rotation_yaw,
            appearance: Appearance {
                skin_color_index: r.skin_color_index,
                eye_index: r.eye_index,
                hair_index: r.hair_index,
                hair_color: r.hair_color,
                eye_color: r.eye_color,
                lip_edge_color: r.lip_edge_color,
                lip_center_color: r.lip_center_color,
                eye_shadow_color: r.eye_shadow_color,
                eyelash_color: r.eyelash_color,
                head_tattoo_image_index: r.head_tattoo_image_index,
                tattoo_color: r.tattoo_color,
                mask_scalar: r.mask_scalar,
                fade_distance: r.fade_distance,
                morph_array: r.morph_array,
            },
            game_total_seconds: r.game_total_seconds,
            logged_out_at: r
                .logged_out_micros
                .map(|m| timestamp("logged_out_at", m))
                .transpose()?,
            created_at: timestamp("created_at", r.created_micros)?,
            hides_equipment_info: r.hides_equipment_info,
        })
    }
}

/// The living characters of an account, by slot.
async fn fetch_by_account(pool: &PgPool, account: i64) -> Result<Vec<CharacterRow>, DbError> {
    let rows = sqlx::query_as!(
        RawCharacter,
        r#"SELECT character_id, account_id, slot, name, nation, race, class, level, experience,
               health, mana, strength, stamina, dexterity, intelligence, charisma, stat_points,
               ARRAY[skill_point0, skill_point1, skill_point2, skill_point3, skill_point4,
                     skill_point5, skill_point6, skill_point7, skill_point8, skill_point9,
                     skill_point10] AS "skill_points!",
               awake_level, action_points,
               action_points_reset_day::text AS action_points_reset_day,
               gold, loyalty, loyalty_monthly, loyalty_period_id, verify_rank,
               zone_id, channel, resurrection_gate_name, position_x, position_y, position_z, rotation_yaw,
               skin_color_index, eye_index, hair_index, hair_color, eye_color, lip_edge_color,
               lip_center_color, eye_shadow_color, eyelash_color, head_tattoo_image_index,
               tattoo_color, mask_scalar, fade_distance, morph_array, game_total_seconds,
               (extract(epoch FROM logged_out_at) * 1000000)::bigint AS logged_out_micros,
               (extract(epoch FROM created_at) * 1000000)::bigint AS "created_micros!",
               hides_equipment_info
           FROM game.character
           WHERE deleted_at IS NULL AND account_id = $1
             AND NOT EXISTS (SELECT 1 FROM game.character_export e
                           WHERE e.character_id = character.character_id
                             AND e.imported_at IS NULL AND e.cancelled_at IS NULL)
           ORDER BY slot"#,
        account
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter().map(CharacterRow::try_from).collect()
}

/// One living character; `None` also for one on its way to another account (`character_export`): it is in no list
/// and cannot be entered.
async fn fetch_by_id<'e>(
    db: impl sqlx::PgExecutor<'e>,
    id: i64,
) -> Result<Option<CharacterRow>, DbError> {
    let row = sqlx::query_as!(
        RawCharacter,
        r#"SELECT character_id, account_id, slot, name, nation, race, class, level, experience,
               health, mana, strength, stamina, dexterity, intelligence, charisma, stat_points,
               ARRAY[skill_point0, skill_point1, skill_point2, skill_point3, skill_point4,
                     skill_point5, skill_point6, skill_point7, skill_point8, skill_point9,
                     skill_point10] AS "skill_points!",
               awake_level, action_points,
               action_points_reset_day::text AS action_points_reset_day,
               gold, loyalty, loyalty_monthly, loyalty_period_id, verify_rank,
               zone_id, channel, resurrection_gate_name, position_x, position_y, position_z, rotation_yaw,
               skin_color_index, eye_index, hair_index, hair_color, eye_color, lip_edge_color,
               lip_center_color, eye_shadow_color, eyelash_color, head_tattoo_image_index,
               tattoo_color, mask_scalar, fade_distance, morph_array, game_total_seconds,
               (extract(epoch FROM logged_out_at) * 1000000)::bigint AS logged_out_micros,
               (extract(epoch FROM created_at) * 1000000)::bigint AS "created_micros!",
               hides_equipment_info
           FROM game.character
           WHERE deleted_at IS NULL AND character_id = $1
             AND NOT EXISTS (SELECT 1 FROM game.character_export e
                           WHERE e.character_id = character.character_id
                             AND e.imported_at IS NULL AND e.cancelled_at IS NULL)"#,
        id
    )
    .fetch_optional(db)
    .await?;
    row.map(CharacterRow::try_from).transpose()
}

/// The start items of a new character created at `at`: one `item_instance` and its `inventory_slot` per
/// item (the deferred `item_instance_item_serial_fkey` holds at commit). An item with a lifetime ends
/// `expiration_hours` after `at`, the injected clock's time (P9-326).
async fn insert_start_items(
    tx: &mut sqlx::PgConnection,
    character: i64,
    items: &[StartItem],
    at: Timestamp,
) -> Result<(), CreateCharacterError> {
    if items.is_empty() {
        return Ok(());
    }
    let serials: Vec<i64> = items.iter().map(|i| i.serial).collect();
    let item_ids: Vec<i32> = items.iter().map(|i| i.item_id).collect();
    let amounts: Vec<i32> = items.iter().map(|i| i.amount).collect();
    let durations: Vec<i32> = items.iter().map(|i| i.duration).collect();
    let flags: Vec<i16> = items.iter().map(|i| i.item_flag).collect();
    // 0 = never expires (a stored lifetime is always above 0, `validate_grant`).
    let hours: Vec<i32> = items
        .iter()
        .map(|i| i.expiration_hours.unwrap_or(0))
        .collect();
    let containers: Vec<i16> = items.iter().map(|i| i.container).collect();
    let slots: Vec<i32> = items.iter().map(|i| i.slot_number).collect();
    sqlx::query!(
        r#"INSERT INTO game.item_instance (item_serial, item_id, amount, duration, item_flag, expires_at)
           SELECT s, i, a, d, f,
                  TIMESTAMPTZ 'epoch' + $7::int8 * INTERVAL '1 microsecond'
                      + make_interval(hours => NULLIF(h, 0))
           FROM unnest($1::int8[], $2::int4[], $3::int4[], $4::int4[], $5::int2[], $6::int4[])
               AS t(s, i, a, d, f, h)"#,
        &serials[..],
        &item_ids[..],
        &amounts[..],
        &durations[..],
        &flags[..],
        &hours[..],
        at.as_microsecond(),
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| match violated_constraint(&e) {
        // A serial drawn twice (K58: 2^63 values, practically never): refused like a bad value.
        Some("item_instance_pkey") => CreateCharacterError::InvalidValue("item_serial"),
        _ => CreateCharacterError::Db(e.into()),
    })?;
    sqlx::query!(
        r#"INSERT INTO game.inventory_slot (item_serial, container, character_id, slot_number)
           SELECT s, c, $1, n FROM unnest($2::int8[], $3::int2[], $4::int4[]) AS t(s, c, n)"#,
        character,
        &serials[..],
        &containers[..],
        &slots[..],
    )
    .execute(&mut *tx)
    .await
    .map_err(DbError::from)?;
    Ok(())
}

/// An item row as the item query returns it; timestamps as Unix microseconds.
struct RawItem {
    item_serial: i64,
    item_id: i32,
    container: i16,
    slot_number: i32,
    amount: i32,
    duration: i32,
    remaining_rental_time: i32,
    expires_micros: Option<i64>,
    item_flag: i16,
    is_test_shop_item: bool,
    is_rune1_slot_empty: bool,
    is_rune1_slot_open: bool,
    rune1_type: i16,
    rune1_value: i32,
    rune1_limited_slot: i16,
    rune1_flag: i16,
    rune1_expires_micros: Option<i64>,
    is_rune2_slot_empty: bool,
    is_rune2_slot_open: bool,
    rune2_type: i16,
    rune2_value: i32,
    rune2_limited_slot: i16,
    rune2_flag: i16,
    rune2_expires_micros: Option<i64>,
    is_rune3_slot_empty: bool,
    is_rune3_slot_open: bool,
    rune3_type: i16,
    rune3_value: i32,
    rune3_limited_slot: i16,
    rune3_flag: i16,
    rune3_expires_micros: Option<i64>,
    is_rune4_slot_empty: bool,
    is_rune4_slot_open: bool,
    rune4_type: i16,
    rune4_value: i32,
    rune4_limited_slot: i16,
    rune4_flag: i16,
    rune4_expires_micros: Option<i64>,
}

fn optional_timestamp(
    column: &'static str,
    micros: Option<i64>,
) -> Result<Option<Timestamp>, DbError> {
    micros.map(|m| timestamp(column, m)).transpose()
}

impl TryFrom<RawItem> for CharacterItem {
    type Error = DbError;

    fn try_from(r: RawItem) -> Result<Self, DbError> {
        let rune = |is_empty,
                    is_open,
                    kind,
                    value,
                    limited_slot,
                    flag,
                    expires|
         -> Result<ItemRune, DbError> {
            Ok(ItemRune {
                is_empty,
                is_open,
                kind,
                value,
                limited_slot,
                flag,
                expires_at: optional_timestamp("rune_expires_at", expires)?,
            })
        };
        Ok(Self {
            serial: r.item_serial,
            item_id: r.item_id,
            container: r.container,
            slot_number: r.slot_number,
            amount: r.amount,
            duration: r.duration,
            remaining_rental_time: r.remaining_rental_time,
            expires_at: optional_timestamp("expires_at", r.expires_micros)?,
            item_flag: r.item_flag,
            is_test_shop_item: r.is_test_shop_item,
            runes: [
                rune(
                    r.is_rune1_slot_empty,
                    r.is_rune1_slot_open,
                    r.rune1_type,
                    r.rune1_value,
                    r.rune1_limited_slot,
                    r.rune1_flag,
                    r.rune1_expires_micros,
                )?,
                rune(
                    r.is_rune2_slot_empty,
                    r.is_rune2_slot_open,
                    r.rune2_type,
                    r.rune2_value,
                    r.rune2_limited_slot,
                    r.rune2_flag,
                    r.rune2_expires_micros,
                )?,
                rune(
                    r.is_rune3_slot_empty,
                    r.is_rune3_slot_open,
                    r.rune3_type,
                    r.rune3_value,
                    r.rune3_limited_slot,
                    r.rune3_flag,
                    r.rune3_expires_micros,
                )?,
                rune(
                    r.is_rune4_slot_empty,
                    r.is_rune4_slot_open,
                    r.rune4_type,
                    r.rune4_value,
                    r.rune4_limited_slot,
                    r.rune4_flag,
                    r.rune4_expires_micros,
                )?,
            ],
        })
    }
}

/// The items of a character (inventory, equipment, bags; never what lies on sale or in the My Orders box,
/// [`SERVER_CONTAINERS_FROM`]) on the caller's transaction: a stored
/// [`WAITING_PROCESS_ITEM_FLAG`] is cleared first (K59), then the rows are read.
async fn fetch_items(
    tx: &mut sqlx::PgConnection,
    character: i64,
    account: i64,
) -> Result<Vec<CharacterItem>, DbError> {
    let cleared = sqlx::query!(
        r#"UPDATE game.item_instance i SET item_flag = 0
           FROM game.inventory_slot s
           WHERE s.item_serial = i.item_serial AND (s.character_id = $1 OR s.account_id = $3)
             AND s.container < $4 AND i.item_flag = $2
           RETURNING i.item_serial, i.item_id"#,
        character,
        WAITING_PROCESS_ITEM_FLAG,
        account,
        SERVER_CONTAINERS_FROM,
    )
    .fetch_all(&mut *tx)
    .await?;
    for row in &cleared {
        tracing::warn!(
            target: "db",
            character_id = character,
            item_serial = row.item_serial,
            item_id = row.item_id,
            "stored waiting-process item flag cleared at character load"
        );
    }
    let rows = sqlx::query_as!(
        RawItem,
        r#"SELECT i.item_serial, i.item_id, s.container, s.slot_number, i.amount, i.duration,
               i.remaining_rental_time,
               (extract(epoch FROM i.expires_at) * 1000000)::bigint AS expires_micros,
               i.item_flag, i.is_test_shop_item,
               i.is_rune1_slot_empty, i.is_rune1_slot_open, i.rune1_type, i.rune1_value,
               i.rune1_limited_slot, i.rune1_flag,
               (extract(epoch FROM i.rune1_expires_at) * 1000000)::bigint AS rune1_expires_micros,
               i.is_rune2_slot_empty, i.is_rune2_slot_open, i.rune2_type, i.rune2_value,
               i.rune2_limited_slot, i.rune2_flag,
               (extract(epoch FROM i.rune2_expires_at) * 1000000)::bigint AS rune2_expires_micros,
               i.is_rune3_slot_empty, i.is_rune3_slot_open, i.rune3_type, i.rune3_value,
               i.rune3_limited_slot, i.rune3_flag,
               (extract(epoch FROM i.rune3_expires_at) * 1000000)::bigint AS rune3_expires_micros,
               i.is_rune4_slot_empty, i.is_rune4_slot_open, i.rune4_type, i.rune4_value,
               i.rune4_limited_slot, i.rune4_flag,
               (extract(epoch FROM i.rune4_expires_at) * 1000000)::bigint AS rune4_expires_micros
           FROM game.inventory_slot s
           JOIN game.item_instance i ON i.item_serial = s.item_serial
           WHERE (s.character_id = $1 OR s.account_id = $2) AND s.container < $3
           ORDER BY s.container, s.slot_number"#,
        character,
        account,
        SERVER_CONTAINERS_FROM,
    )
    .fetch_all(&mut *tx)
    .await?;
    rows.into_iter().map(CharacterItem::try_from).collect()
}

/// The items in the server's own containers ([`SERVER_CONTAINERS_FROM`]), by serial: all of them, those of
/// the character `owner`, or the one with `serial`. The market reads them with its listings and claims
/// (Phase 6 Task 3).
pub(super) async fn fetch_server_items(
    conn: &mut sqlx::PgConnection,
    owner: Option<i64>,
    serial: Option<i64>,
    of_clans: bool,
) -> Result<Vec<CharacterItem>, DbError> {
    let rows = sqlx::query_as!(
        RawItem,
        r#"SELECT i.item_serial, i.item_id, s.container, s.slot_number, i.amount, i.duration,
               i.remaining_rental_time,
               (extract(epoch FROM i.expires_at) * 1000000)::bigint AS expires_micros,
               i.item_flag, i.is_test_shop_item,
               i.is_rune1_slot_empty, i.is_rune1_slot_open, i.rune1_type, i.rune1_value,
               i.rune1_limited_slot, i.rune1_flag,
               (extract(epoch FROM i.rune1_expires_at) * 1000000)::bigint AS rune1_expires_micros,
               i.is_rune2_slot_empty, i.is_rune2_slot_open, i.rune2_type, i.rune2_value,
               i.rune2_limited_slot, i.rune2_flag,
               (extract(epoch FROM i.rune2_expires_at) * 1000000)::bigint AS rune2_expires_micros,
               i.is_rune3_slot_empty, i.is_rune3_slot_open, i.rune3_type, i.rune3_value,
               i.rune3_limited_slot, i.rune3_flag,
               (extract(epoch FROM i.rune3_expires_at) * 1000000)::bigint AS rune3_expires_micros,
               i.is_rune4_slot_empty, i.is_rune4_slot_open, i.rune4_type, i.rune4_value,
               i.rune4_limited_slot, i.rune4_flag,
               (extract(epoch FROM i.rune4_expires_at) * 1000000)::bigint AS rune4_expires_micros
           FROM game.inventory_slot s
           JOIN game.item_instance i ON i.item_serial = s.item_serial
           WHERE s.container >= $1 AND ($2::int8 IS NULL OR s.character_id = $2)
             AND ($3::int8 IS NULL OR s.item_serial = $3)
             AND (s.clan_id IS NOT NULL) = $4::bool
           ORDER BY i.item_serial"#,
        SERVER_CONTAINERS_FROM,
        owner,
        serial,
        of_clans,
    )
    .fetch_all(conn)
    .await?;
    rows.into_iter().map(CharacterItem::try_from).collect()
}

/// Replaces the skill bar of a character (`game.character_skillbar`): every row goes, the given
/// ones are written (the table's CHECKs and the magic foreign key refuse a bad row, and the whole
/// save with it).
async fn replace_shortcuts(
    tx: &mut sqlx::PgConnection,
    character: i64,
    shortcuts: &[CharacterShortcut],
) -> Result<(), DbError> {
    sqlx::query!(
        "DELETE FROM game.character_skillbar WHERE character_id = $1",
        character
    )
    .execute(&mut *tx)
    .await?;
    if shortcuts.is_empty() {
        return Ok(());
    }
    let bars: Vec<i16> = shortcuts.iter().map(|s| s.bar).collect();
    let slots: Vec<i16> = shortcuts.iter().map(|s| s.slot).collect();
    let magic_ids: Vec<i32> = shortcuts.iter().map(|s| s.magic_id).collect();
    sqlx::query!(
        r#"INSERT INTO game.character_skillbar (character_id, bar, slot, magic_id)
           SELECT $1, b, s, m FROM unnest($2::int2[], $3::int2[], $4::int4[]) AS t(b, s, m)"#,
        character,
        &bars[..],
        &slots[..],
        &magic_ids[..],
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// The start shortcuts of a new character (`game.character_skillbar`).
async fn insert_start_shortcuts(
    tx: &mut sqlx::PgConnection,
    character: i64,
    shortcuts: &[StartShortcut],
) -> Result<(), DbError> {
    if shortcuts.is_empty() {
        return Ok(());
    }
    let bars: Vec<i16> = shortcuts.iter().map(|s| s.bar).collect();
    let slots: Vec<i16> = shortcuts.iter().map(|s| s.slot).collect();
    let magic_ids: Vec<i32> = shortcuts.iter().map(|s| s.magic_id).collect();
    sqlx::query!(
        r#"INSERT INTO game.character_skillbar (character_id, bar, slot, magic_id)
           SELECT $1, b, s, m FROM unnest($2::int2[], $3::int2[], $4::int4[]) AS t(b, s, m)"#,
        character,
        &bars[..],
        &slots[..],
        &magic_ids[..],
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

impl CharacterRepo for PgCharacterRepo {
    fn list(
        &self,
        account: AccountId,
    ) -> impl Future<Output = Result<Vec<CharacterRow>, DbError>> + Send {
        let pool = self.pool.clone();
        async move { fetch_by_account(&pool, account.0).await }
    }

    fn equipped_items(
        &self,
        account: AccountId,
    ) -> impl Future<Output = Result<Vec<EquippedItemRow>, DbError>> + Send {
        let pool = self.pool.clone();
        async move {
            let rows = sqlx::query!(
                r#"SELECT c.character_id, i.item_id, s.slot_number
                   FROM game.inventory_slot s
                   JOIN game.item_instance i ON i.item_serial = s.item_serial
                   JOIN game.character c ON c.character_id = s.character_id
                   WHERE c.account_id = $1 AND c.deleted_at IS NULL AND s.container = $2
             AND NOT EXISTS (SELECT 1 FROM game.character_export e
                           WHERE e.character_id = c.character_id
                             AND e.imported_at IS NULL AND e.cancelled_at IS NULL)
                   ORDER BY c.character_id, s.slot_number"#,
                account.0,
                EQUIPMENT_CONTAINER,
            )
            .fetch_all(&pool)
            .await?;
            Ok(rows
                .into_iter()
                .map(|r| EquippedItemRow {
                    character: CharacterId(r.character_id),
                    item_id: r.item_id,
                    slot_number: r.slot_number,
                })
                .collect())
        }
    }

    /// The steps of `docs/data/tables/character.md` (life cycle, creation), in one transaction: lock
    /// the account row, check the nation, take an advisory lock on the folded name, check the name,
    /// take the lowest free slot, set the account's nation if it has none, insert; then the start
    /// grant (K101): the account's bank money on its first character ever, the items, the gift's
    /// economy log rows ([`StartGrant::gift_log`], P9-306) and the skill bar. A request that would
    /// fail never reaches the insert, so it draws no identity value. The
    /// unique indexes stay as the backstop. The name check relies on READ COMMITTED (the server default, which nothing
    /// here changes): each statement then sees what the previous lock holder committed.
    fn create(
        &self,
        new: &NewCharacter,
    ) -> impl Future<Output = Result<CharacterRow, CreateCharacterError>> + Send {
        let pool = self.pool.clone();
        let new = new.clone();
        let created_at = self.now();
        async move {
            validate_new(&new)?;
            let position = new.position.as_ivec3();
            let a = &new.appearance;
            let mut tx = pool.begin().await.map_err(DbError::from)?;
            let account = sqlx::query!(
                "SELECT nation, bank_money FROM game.account WHERE account_id = $1 FOR UPDATE",
                new.account.0
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(DbError::from)?
            .ok_or(CreateCharacterError::AccountMissing)?;
            let nation = account.nation;
            if nation.is_some_and(|n| n != new.nation) {
                return Err(CreateCharacterError::NationMismatch);
            }
            // Two creations of one name on different accounts do not share an account lock.
            sqlx::query!(
                r#"SELECT pg_advisory_xact_lock(hashtextextended(lower($1::text COLLATE "C"), 0))"#,
                new.name
            )
            .execute(&mut *tx)
            .await
            .map_err(DbError::from)?;
            let taken = sqlx::query_scalar!(
                r#"SELECT EXISTS (SELECT 1 FROM game.character
                       WHERE deleted_at IS NULL
                         AND lower(name COLLATE "C") = lower($1::text COLLATE "C")) AS "taken!""#,
                new.name
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(DbError::from)?;
            if taken {
                return Err(CreateCharacterError::NameTaken);
            }
            // The lowest slot (0 to 3, `character_slot_check`) no living character of the account has.
            let slot = sqlx::query_scalar!(
                r#"SELECT s.slot::smallint AS "slot!"
                   FROM generate_series(0, 3) AS s(slot)
                   WHERE NOT EXISTS (SELECT 1 FROM game.character c
                       WHERE c.account_id = $1 AND c.deleted_at IS NULL AND c.slot = s.slot)
                   ORDER BY s.slot LIMIT 1"#,
                new.account.0
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(DbError::from)?
            .ok_or(CreateCharacterError::SlotTaken)?;
            // The account's first character ever (deleted ones count, K101) gets the account values of the
            // start template. The account lock above serialises this check with other creations.
            let first_character = sqlx::query_scalar!(
                r#"SELECT NOT EXISTS (SELECT 1 FROM game.character WHERE account_id = $1) AS "first!""#,
                new.account.0
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(DbError::from)?;
            let bank_money = if first_character {
                account
                    .bank_money
                    .checked_add(new.start.bank_money)
                    .ok_or(CreateCharacterError::InvalidValue("bank_money"))?
            } else {
                account.bank_money
            };
            if nation.is_none() {
                sqlx::query!(
                    "UPDATE game.account SET nation = $2 WHERE account_id = $1",
                    new.account.0,
                    new.nation
                )
                .execute(&mut *tx)
                .await
                .map_err(DbError::from)?;
            }
            let inserted = sqlx::query!(
                r#"INSERT INTO game.character (
                       account_id, slot, name, nation, race, class, level, experience, health, mana,
                       strength, stamina, dexterity, intelligence, charisma, stat_points,
                       skill_point0, skill_point1, skill_point2, skill_point3, skill_point4,
                       skill_point5, skill_point6, skill_point7, skill_point8, skill_point9,
                       skill_point10,
                       zone_id, position_x, position_y, position_z, rotation_yaw,
                       skin_color_index, eye_index, hair_index, hair_color, eye_color,
                       lip_edge_color, lip_center_color, eye_shadow_color, eyelash_color,
                       head_tattoo_image_index, tattoo_color, mask_scalar, fade_distance, morph_array,
                       gold, loyalty, loyalty_monthly, action_points)
                   VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                       ($17::int4[])[1], ($17::int4[])[2], ($17::int4[])[3], ($17::int4[])[4],
                       ($17::int4[])[5], ($17::int4[])[6], ($17::int4[])[7], ($17::int4[])[8],
                       ($17::int4[])[9], ($17::int4[])[10], ($17::int4[])[11],
                       $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, $28, $29, $30, $31, $32,
                       $33, $34, $35, $36, $37, $38, $39, $40)
                   RETURNING character_id,
                       (extract(epoch FROM created_at) * 1000000)::bigint AS "created_micros!""#,
                new.account.0,
                slot,
                new.name,
                new.nation,
                new.race,
                new.class,
                new.level,
                new.experience,
                new.health,
                new.mana,
                new.strength,
                new.stamina,
                new.dexterity,
                new.intelligence,
                new.charisma,
                new.stat_points,
                &new.skill_points[..],
                new.zone_id,
                position.x,
                position.y,
                position.z,
                new.rotation_yaw,
                a.skin_color_index,
                a.eye_index,
                a.hair_index,
                a.hair_color,
                a.eye_color,
                a.lip_edge_color,
                a.lip_center_color,
                a.eye_shadow_color,
                a.eyelash_color,
                a.head_tattoo_image_index,
                a.tattoo_color,
                a.mask_scalar,
                a.fade_distance,
                &a.morph_array[..],
                new.start.gold,
                new.start.loyalty,
                new.start.loyalty_monthly,
                new.start.action_points,
            )
            .fetch_one(&mut *tx)
            .await;
            let (id, created_micros) = match inserted {
                Ok(row) => (row.character_id, row.created_micros),
                Err(e) => {
                    return Err(match violated_constraint(&e) {
                        Some("character_name_key") => CreateCharacterError::NameTaken,
                        Some("character_account_id_slot_key") => CreateCharacterError::SlotTaken,
                        Some("character_name_check") => CreateCharacterError::InvalidName,
                        Some("character_account_id_nation_fkey") => {
                            CreateCharacterError::NationMismatch
                        }
                        _ => CreateCharacterError::Db(e.into()),
                    });
                }
            };
            if bank_money != account.bank_money {
                sqlx::query!(
                    "UPDATE game.account SET bank_money = $2 WHERE account_id = $1",
                    new.account.0,
                    bank_money
                )
                .execute(&mut *tx)
                .await
                .map_err(DbError::from)?;
            }
            insert_start_items(&mut tx, id, &new.start.items, created_at).await?;
            // The gift's log rows (P9-306): in this transaction, at the character's creation time.
            let gift = new.start.gift_log();
            if !gift.is_empty() {
                let created = timestamp("created_at", created_micros)?;
                for entry in &gift {
                    economy_log::insert(&mut tx, CharacterId(id), created, None, entry).await?;
                }
            }
            insert_start_shortcuts(&mut tx, id, &new.start.shortcuts).await?;
            tx.commit().await.map_err(DbError::from)?;
            fetch_by_id(&pool, id)
                .await?
                .ok_or(CreateCharacterError::Db(DbError::NoSuchRow("character")))
        }
    }

    fn load(
        &self,
        id: CharacterId,
    ) -> impl Future<Output = Result<Option<CharacterRow>, DbError>> + Send {
        let pool = self.pool.clone();
        async move { fetch_by_id(&pool, id.0).await }
    }

    /// One transaction (READ COMMITTED, the server default): the row first, then its account's bank
    /// money and protection password, then the clearing of a stored waiting-process flag (K59),
    /// the items, the skill bar and the other parts of the character (the last: its unlocked
    /// skills, K295). A deletion or a bank or item change committed by another session between two
    /// of these statements is therefore seen by the later ones of the same load, and the K59 clear
    /// commits only together with the load that reported it.
    fn load_entry(
        &self,
        id: CharacterId,
    ) -> impl Future<Output = Result<Option<CharacterEntry>, DbError>> + Send {
        let pool = self.pool.clone();
        let now = self.now();
        async move {
            let mut tx = pool.begin().await?;
            // No save commits between the reads below (Phase 5 Task 8): each one writes the character's
            // row first and waits here for the end of the load. Otherwise the load could read the old
            // experience and then owed values that are 0 already, and a quest's experience would be lost.
            // A lock instead of REPEATABLE READ: that cannot be set in the savepoint of a rollback test
            // (`test_support`).
            sqlx::query_scalar!(
                "SELECT character_id FROM game.character WHERE character_id = $1 FOR SHARE",
                id.0
            )
            .fetch_optional(&mut *tx)
            .await?;
            let Some(row) = fetch_by_id(&mut *tx, id.0).await? else {
                return Ok(None);
            };
            let account = sqlx::query!(
                "SELECT bank_money, seal_password_hash FROM game.account WHERE account_id = $1",
                row.account.0
            )
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(DbError::NoSuchRow("account"))?;
            let seal_password = account
                .seal_password_hash
                .map(PasswordHash::new)
                .transpose()
                .map_err(|_| DbError::StoredValue("seal_password_hash"))?;
            let premiums = super::premium::fetch(&mut tx, row.account.0).await?;
            let punishments = super::moderation::fetch(&mut tx, row.account, Some(id)).await?;
            let items = fetch_items(&mut tx, id.0, row.account.0).await?;
            let shortcuts = sqlx::query_as!(
                CharacterShortcut,
                "SELECT bar, slot, magic_id FROM game.character_skillbar                  WHERE character_id = $1 ORDER BY bar, slot",
                id.0
            )
            .fetch_all(&mut *tx)
            .await?;
            let saved_skills = super::saved_skill::fetch(&mut tx, id.0).await?;
            let professions = super::profession::fetch(&mut tx, id.0).await?;
            let animals = super::animal::fetch(&mut tx, id.0, now).await?;
            let helper = super::helper::fetch(&mut tx, id.0).await?;
            let auto_loot = super::auto_loot::fetch(&mut tx, id.0).await?;
            let quests = super::quest::fetch(&mut tx, id.0).await?;
            let quest_resets = super::quest_reset::fetch(&mut tx, id.0, row.account.0).await?;
            let unlocked_skills = super::skill_unlock::fetch(&mut tx, id.0).await?;
            let sign_ins = super::sign_in::fetch(&mut tx, row.account.0).await?;
            let bingo = super::bingo::fetch(&mut tx, row.account.0).await?;
            let next_wheel_spin = super::quest_txn::next_spin(&mut tx, id.0).await?;
            tx.commit().await?;
            Ok(Some(CharacterEntry {
                row,
                bank_money: account.bank_money,
                seal_password,
                premiums,
                punishments,
                items,
                shortcuts,
                saved_skills,
                professions,
                animals,
                helper,
                auto_loot,
                quests,
                quest_resets,
                unlocked_skills,
                sign_ins,
                bingo,
                next_wheel_spin,
            }))
        }
    }

    fn punishments(
        &self,
        account: AccountId,
        character: Option<CharacterId>,
    ) -> impl Future<Output = Result<Vec<super::moderation::PunishmentRow>, DbError>> + Send {
        let pool = self.pool.clone();
        async move {
            let mut conn = pool.acquire().await?;
            super::moderation::fetch(&mut conn, account, character).await
        }
    }

    fn run_quest_job(
        &self,
        job: &QuestJobRecord,
    ) -> impl Future<Output = Result<(), QuestJobError>> + Send {
        super::quest::run_job(self.pool.clone(), job.clone())
    }

    fn add_points(
        &self,
        character: CharacterId,
        points: &super::points::PointDelta,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        let pool = self.pool.clone();
        let points = *points;
        async move {
            let mut tx = pool.begin().await?;
            super::points::save(&mut tx, character, &points).await?;
            tx.commit().await.map_err(DbError::commit)?;
            Ok(())
        }
    }

    fn end_detached_stay(
        &self,
        character: CharacterId,
        points: &super::points::PointDelta,
        exit: Option<&StayExit>,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        let pool = self.pool.clone();
        let points = *points;
        let exit = exit.copied();
        async move {
            let mut tx = pool.begin().await?;
            super::points::save(&mut tx, character, &points).await?;
            if let Some(exit) = exit {
                let channel = exit
                    .channel
                    .map(i16::try_from)
                    .transpose()
                    .map_err(|_| DbError::StoredValue("channel"))?;
                let position = exit.position.map(|at| at.as_ivec3());
                sqlx::query!(
                    "UPDATE game.character
                     SET zone_id = $2, channel = $3, position_x = COALESCE($4, position_x),
                         position_y = COALESCE($5, position_y), position_z = COALESCE($6, position_z)
                     WHERE character_id = $1 AND deleted_at IS NULL",
                    character.0,
                    exit.zone_id,
                    channel,
                    position.map(|at| at.x),
                    position.map(|at| at.y),
                    position.map(|at| at.z),
                )
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await.map_err(DbError::commit)?;
            Ok(())
        }
    }

    fn save_snapshot(
        &self,
        snapshot: &CharacterSnapshot,
    ) -> impl Future<Output = Result<SaveReport, DbError>> + Send {
        let pool = self.pool.clone();
        let s = snapshot.clone();
        async move {
            let position = s.position.as_ivec3();
            let a = &s.appearance;
            let channel = s
                .channel
                .map(i16::try_from)
                .transpose()
                .map_err(|_| DbError::StoredValue("channel"))?;
            let mut tx = pool.begin().await?;
            let done = sqlx::query!(
                r#"UPDATE game.character SET
                       zone_id = $2, position_x = $3, position_y = $4, position_z = $5,
                       rotation_yaw = $6, level = CASE WHEN $30::bool THEN $7 ELSE level END,
                       experience = CASE WHEN $30 AND ($28::int4 IS NULL OR awake_level = $28)
                                         THEN $8 ELSE experience END,
                       health = $9, mana = $10,
                       game_total_seconds = $11,
                       logged_out_at = TIMESTAMPTZ 'epoch' + $12::bigint * INTERVAL '1 microsecond',
                       skin_color_index = $13, eye_index = $14, hair_index = $15, hair_color = $16,
                       eye_color = $17, lip_edge_color = $18, lip_center_color = $19,
                       eye_shadow_color = $20, eyelash_color = $21, head_tattoo_image_index = $22,
                       tattoo_color = $23, mask_scalar = $24, fade_distance = $25, morph_array = $26,
                       channel = $27,
                       hides_equipment_info = COALESCE($29, hides_equipment_info)
                   WHERE character_id = $1 AND deleted_at IS NULL"#,
                s.id.0,
                s.zone_id,
                position.x,
                position.y,
                position.z,
                s.rotation_yaw,
                s.level,
                s.experience,
                s.health,
                s.mana,
                s.game_total_seconds,
                s.logged_out_at.map(|t| t.as_microsecond()),
                a.skin_color_index,
                a.eye_index,
                a.hair_index,
                a.hair_color,
                a.eye_color,
                a.lip_edge_color,
                a.lip_center_color,
                a.eye_shadow_color,
                a.eyelash_color,
                a.head_tattoo_image_index,
                a.tattoo_color,
                a.mask_scalar,
                a.fade_distance,
                &a.morph_array[..],
                channel,
                s.progress.map(|p| p.awake_level),
                s.hides_equipment_info,
                s.writes_level_and_experience,
            )
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 0 {
                return Err(DbError::NoSuchRow("character"));
            }
            // Whether the stored class is still the save's: another one took its own bar and points.
            let mut keeps_class = true;
            if let Some(p) = &s.progress {
                let [s0, s1, s2, s3, s4, s5, s6, s7, s8, s9, s10] = p.skill_points;
                let written = sqlx::query!(
                    r#"UPDATE game.character SET
                           strength = $2, stamina = $3, dexterity = $4, intelligence = $5,
                           charisma = $6, stat_points = $7,
                           skill_point0 = $8, skill_point1 = $9, skill_point2 = $10,
                           skill_point3 = $11, skill_point4 = $12, skill_point5 = $13,
                           skill_point6 = $14, skill_point7 = $15, skill_point8 = $16,
                           skill_point9 = $17, skill_point10 = $18
                       WHERE character_id = $1 AND deleted_at IS NULL AND class = $19"#,
                    s.id.0,
                    p.strength,
                    p.stamina,
                    p.dexterity,
                    p.intelligence,
                    p.charisma,
                    p.stat_points,
                    s0,
                    s1,
                    s2,
                    s3,
                    s4,
                    s5,
                    s6,
                    s7,
                    s8,
                    s9,
                    s10,
                    p.class,
                )
                .execute(&mut *tx)
                .await?;
                keeps_class = written.rows_affected() > 0;
            }
            if let Some(points) = &s.points {
                super::points::save(&mut tx, s.id, points).await?;
            }
            if !s.settled_rewards.is_empty() {
                let awake = s.progress.map(|p| p.awake_level);
                super::pending_reward::settle(&mut tx, s.id.0, &s.settled_rewards, awake).await?;
            }
            if let Some(shortcuts) = s.shortcuts.as_ref().filter(|_| keeps_class) {
                replace_shortcuts(&mut tx, s.id.0, shortcuts).await?;
            }
            if let Some(saved) = &s.saved_skills {
                super::saved_skill::replace(&mut tx, s.id.0, saved).await?;
            }
            if let Some(professions) = &s.professions {
                super::profession::replace(&mut tx, s.id.0, professions).await?;
            }
            if let Some(premiums) = &s.premiums {
                super::premium::store(&mut tx, s.id.0, premiums).await?;
            }
            if let Some(helper) = &s.helper {
                super::helper::store(&mut tx, s.id.0, helper).await?;
            }
            if let Some(filter) = &s.auto_loot {
                super::auto_loot::store(&mut tx, s.id.0, filter).await?;
            }
            if !s.item_durations.is_empty() {
                let serials: Vec<i64> = s.item_durations.iter().map(|d| d.serial).collect();
                let durations: Vec<i32> = s.item_durations.iter().map(|d| d.duration).collect();
                let set = sqlx::query!(
                    r#"UPDATE game.item_instance AS i SET duration = d.duration
                       FROM unnest($2::int8[], $3::int4[]) AS d(serial, duration)
                       WHERE i.item_serial = d.serial
                         AND EXISTS (SELECT 1 FROM game.inventory_slot AS s
                                     WHERE s.item_serial = d.serial AND s.character_id = $1
                                       AND s.container < $4)"#,
                    s.id.0,
                    &serials[..],
                    &durations[..],
                    SERVER_CONTAINERS_FROM,
                )
                .execute(&mut *tx)
                .await?;
                let missed = u64::try_from(serials.len())
                    .unwrap_or(u64::MAX)
                    .saturating_sub(set.rows_affected());
                if missed > 0 {
                    tracing::warn!(
                        character_id = s.id.0,
                        missed,
                        "item durations of items the character no longer holds: skipped"
                    );
                }
            }
            if !s.item_rune_flags.is_empty() {
                set_rune_flags(&mut tx, s.id.0, &s.item_rune_flags).await?;
            }
            // K173 (1): the pieces used in memory, relative to the stored amounts; a decrement
            // that does not fit takes nothing and is skipped.
            let owners = super::item_owner::Owners::of_character(s.id.0);
            let mut skipped: u64 = 0;
            for d in &s.item_decrements {
                let taken = d.by > 0
                    && super::item_pg::take_pieces(&mut tx, owners, d.at, d.serial, d.by).await?;
                if !taken {
                    skipped = skipped.saturating_add(1);
                }
            }
            if skipped > 0 {
                tracing::warn!(
                    character_id = s.id.0,
                    skipped,
                    "item decrements that do not fit the stored stacks: skipped"
                );
            }
            let progress = s.progress.map(|p| p.awake_level);
            let report = super::quest::save(&mut tx, s.id.0, &s.quests, progress).await?;
            // A commit that failed in transport leaves open whether the save committed (K173 (1):
            // its decrements must not be written again); the database's own answer is definite.
            tx.commit().await.map_err(DbError::commit)?;
            Ok(report)
        }
    }

    fn change_identity(
        &self,
        change: &super::identity::IdentityChange,
    ) -> impl Future<
        Output = Result<Vec<super::identity::CharacterIdentity>, super::identity::IdentityError>,
    > + Send {
        super::identity::change_pg(&self.pool, change, self.now())
    }

    fn world_route(
        &self,
        id: CharacterId,
        fresh: &str,
    ) -> impl Future<Output = Result<String, DbError>> + Send {
        let pool = self.pool.clone();
        let fresh = fresh.to_owned();
        async move {
            // Two statements at READ COMMITTED: the update draws a route only for a new instance;
            // the read then sees the committed route, ours or that of a concurrent request.
            sqlx::query!(
                "UPDATE game.character SET world_route = $2, world_route_zone_id = zone_id
                 WHERE character_id = $1 AND deleted_at IS NULL
                   AND world_route_zone_id IS DISTINCT FROM zone_id",
                id.0,
                fresh
            )
            .execute(&pool)
            .await
            .map_err(|e| match violated_constraint(&e) {
                Some("character_world_route_check") => DbError::StoredValue("world_route"),
                _ => DbError::from(e),
            })?;
            sqlx::query_scalar!(
                "SELECT world_route FROM game.character
                 WHERE character_id = $1 AND deleted_at IS NULL",
                id.0
            )
            .fetch_optional(&pool)
            .await?
            .flatten()
            .ok_or(DbError::NoSuchRow("character"))
        }
    }
}

/// The save's rune flags (Phase 4 Task 27): set where the character still holds the item; an item it no
/// longer holds is skipped and logged.
async fn set_rune_flags(
    tx: &mut sqlx::PgConnection,
    character: i64,
    flags: &[ItemRuneFlags],
) -> Result<(), DbError> {
    let serials: Vec<i64> = flags.iter().map(|f| f.serial).collect();
    let column = |n: usize| -> Vec<i16> {
        flags
            .iter()
            .map(|f| f.flags.get(n).copied().unwrap_or(0))
            .collect()
    };
    let (first, second, third, fourth) = (column(0), column(1), column(2), column(3));
    let set = sqlx::query!(
        r#"UPDATE game.item_instance AS i
           SET rune1_flag = d.first, rune2_flag = d.second, rune3_flag = d.third,
               rune4_flag = d.fourth
           FROM unnest($2::int8[], $3::int2[], $4::int2[], $5::int2[], $6::int2[])
                AS d(serial, first, second, third, fourth)
           WHERE i.item_serial = d.serial
             AND EXISTS (SELECT 1 FROM game.inventory_slot AS s
                         WHERE s.item_serial = d.serial AND s.character_id = $1
                           AND s.container < $7)"#,
        character,
        &serials[..],
        &first[..],
        &second[..],
        &third[..],
        &fourth[..],
        SERVER_CONTAINERS_FROM,
    )
    .execute(&mut *tx)
    .await?;
    let missed = u64::try_from(serials.len())
        .unwrap_or(u64::MAX)
        .saturating_sub(set.rows_affected());
    if missed > 0 {
        tracing::warn!(
            character_id = character,
            missed,
            "rune flags of items the character no longer holds: skipped"
        );
    }
    Ok(())
}
