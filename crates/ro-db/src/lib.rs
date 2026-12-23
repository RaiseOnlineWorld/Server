//! Postgres access: pool, embedded migrations (one tracking table per schema) and server settings.

mod content;
mod error;
mod migrate;
mod password;
mod pool;
mod repo;
mod settings;
#[cfg(feature = "test-support")]
pub mod test_support;

pub use content::{IMPORTED_TABLES, content_build, stale_imports};
pub use error::{DbError, Failure};
pub use migrate::{BASELINE_VERSION, SchemaStatus, migrate_all, schema_versions_match};
#[cfg(feature = "test-support")]
pub use migrate::{MIGRATE_LOCK_KEY, apply_archived_chain, apply_archived_chain_partly};
pub use password::{PasswordError, PasswordHash, PasswordHasher};
pub use pool::{PoolSettings, connect, connect_with};
pub use repo::{
    AccountAuthority, AccountPremium, AccountPremiumSave, AccountRepo, AccountRow, Appearance,
    AwakeChange, BANK_CONTAINER, CHARACTER_CONTAINERS, CashLine, CashPurchase, CashShopError,
    ChangeOutcome, CharacterAnimal, CharacterAutoLoot, CharacterEntry, CharacterHelper,
    CharacterHelperSave, CharacterIdentity, CharacterItem, CharacterProfession, CharacterProgress,
    CharacterRepo, CharacterRow, CharacterShortcut, CharacterSnapshot, CreateAccountError,
    CreateCharacterError, DEVELOPMENT_SERVER_ID, EQUIPMENT_CONTAINER, EconomyLogEntry,
    EconomyLogRow, EndpointZone, EquippedItemRow, FORBIDDEN_NEW_ITEM_FLAGS, GameServerChange,
    GameServerNetwork, GameServerRow, GameServerState, GiftCandidate, GiftRecipient, GoldChange,
    HelperCharge, IdentityChange, IdentityError, ItemDecrement, ItemDuration, ItemOpRecord,
    ItemRepo, ItemRepoError, ItemRune, ItemRuneFlags, ItemTxnRecord, ListenerRow, ListenerService,
    LogCounterpart, LoggedCurrency, MORPH_ARRAY_LEN, MemAccountRepo, MemCharacterRepo,
    NewCharacter, NewGameServer, NewItemRow, NewListener, ORDER_PAGE_LIMIT, OrderGiftError,
    OrderGiftRecord, PgAccountRepo, PgCashShop, PgCharacterRepo, PgEconomyLog, PgGameServerRepo,
    PgItemRepo, Place, PremiumKey, RaceMapping, ReasonCode, ResetPoints, SKILL_POINT_COLUMNS,
    SKILLBAR_BARS, SKILLBAR_SLOTS, SLOT_COUNT, SavedSkill, ServiceChange, ShopGift,
    ShopOrderDelivery, ShopOrderPurchase, ShopOrderRow, ShopOrderWrite, ShopWallet,
    SkillTreeMapping, StartGrant, StartItem, StartShortcut, StoredIdentity, TradeRecord, TxnFault,
    WAITING_PROCESS_ITEM_FLAG, ZoneEndpointRow, valid_character_name, valid_login_name,
};
pub use settings::{MemServerSettings, PgServerSettings, ServerSettingsRepo, parse_bool};
pub use sqlx::PgPool;
