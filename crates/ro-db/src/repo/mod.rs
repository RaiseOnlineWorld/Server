//! Repositories of accounts, characters and items: Postgres implementations (`query!`, K81) and
//! in-memory stubs with the same uniqueness rules (spec §11.4). The traits return `impl Future + Send` so the
//! repositories can be used from spawned tasks.

mod account;
mod animal;
mod auto_loot;
pub mod cash_shop;
mod character;
pub mod economy_log;
mod game_server;
mod helper;
mod identity;
pub mod item;
mod item_owner;
mod item_pg;
mod memory;
mod premium;
mod profession;
mod quest;
mod quest_reset;
mod quest_txn;
mod saved_skill;
mod service;
mod shop_box;
mod skill_unlock;
pub mod trade;

pub use account::{
    AccountAuthority, AccountRepo, AccountRow, CreateAccountError, PgAccountRepo, valid_login_name,
};
pub use animal::CharacterAnimal;
pub use auto_loot::CharacterAutoLoot;
pub use cash_shop::{
    CashLine, CashPurchase, CashShopError, GiftCandidate, GiftRecipient, ORDER_PAGE_LIMIT,
    PgCashShop, ShopGift, ShopOrderRow,
};
pub use character::{
    Appearance, BANK_CONTAINER, CHARACTER_CONTAINERS, CharacterEntry, CharacterItem,
    CharacterProgress, CharacterRepo, CharacterRow, CharacterShortcut, CharacterSnapshot,
    CreateCharacterError, EQUIPMENT_CONTAINER, EquippedItemRow, FORBIDDEN_NEW_ITEM_FLAGS,
    ItemDuration, ItemRune, ItemRuneFlags, MORPH_ARRAY_LEN, NewCharacter, PgCharacterRepo,
    SKILL_POINT_COLUMNS, SKILLBAR_BARS, SKILLBAR_SLOTS, SLOT_COUNT, StartGrant, StartItem,
    StartShortcut, WAITING_PROCESS_ITEM_FLAG, valid_character_name,
};
pub use economy_log::{
    EconomyLogEntry, EconomyLogRow, LogCounterpart, LoggedCurrency, PgEconomyLog, ReasonCode,
};
pub use game_server::{
    ChangeOutcome, DEVELOPMENT_SERVER_ID, EndpointZone, GameServerChange, GameServerNetwork,
    GameServerRow, GameServerState, ListenerRow, ListenerService, NewGameServer, NewListener,
    PgGameServerRepo, ZoneEndpointRow,
};
pub use helper::{CharacterHelper, CharacterHelperSave, HelperCharge};
pub use identity::{
    CharacterIdentity, IdentityChange, IdentityError, RaceMapping, ResetPoints, SkillTreeMapping,
};
pub use item::{
    AwakeChange, GoldChange, ItemDecrement, ItemOpRecord, ItemRepo, ItemRepoError, ItemTxnRecord,
    NewItemRow, PgItemRepo, Place, ShopOrderDelivery, ShopOrderPurchase, ShopOrderWrite,
};
pub use memory::{MemAccountRepo, MemCharacterRepo, TxnFault};
pub use premium::{AccountPremium, AccountPremiumSave, PremiumKey};
pub use profession::CharacterProfession;
pub use quest::{
    OpenQuestRow, OwedCleared, OwedMark, OwedPoints, QUEST_COUNTERS, QuestChange, QuestCount,
    QuestJobError, QuestJobRecord, QuestRow, QuestSave, SaveReport,
};
pub use quest_reset::{AccountQuestReset, DailyQuestReset, QuestResets};
pub use quest_txn::{QUEST_REFUSED, QuestCompletion, QuestWrite, WheelSpin};
pub use saved_skill::SavedSkill;
pub use service::{ServiceChange, StoredIdentity};
pub use shop_box::{OrderGiftError, OrderGiftRecord, ShopWallet};
pub use skill_unlock::{
    SKILL_NOT_UNLOCKED, SKILL_UNLOCKED, SkillMove, SkillUnlock, SkillUnlockChange,
    SkillUnlockSource,
};
pub use trade::TradeRecord;

use crate::DbError;

/// Name of the violated constraint of a database error, if it is one.
pub(crate) fn violated_constraint(error: &sqlx::Error) -> Option<&str> {
    error.as_database_error().and_then(|e| e.constraint())
}

/// A `timestamptz` read as microseconds since the Unix epoch (`extract(epoch ...) * 1000000`).
pub(crate) fn timestamp(column: &'static str, micros: i64) -> Result<jiff::Timestamp, DbError> {
    jiff::Timestamp::from_microsecond(micros).map_err(|_| DbError::StoredValue(column))
}
