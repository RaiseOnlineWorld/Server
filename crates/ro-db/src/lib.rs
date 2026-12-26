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
/// The clan's records and rows (Phase 6).
pub use repo::clan;
/// The market's records and rows (Phase 6).
pub use repo::market;
/// Punishments (Phase 6).
pub use repo::moderation;
pub use repo::{
    AccountAuthority, AccountPremium, AccountPremiumSave, AccountQuestReset, AccountRepo,
    AccountRow, AccountSignIn, Appearance, AwakeChange, BANK_CONTAINER, BonusPlace, BonusRateRepo,
    CASH_REFUSED, CHARACTER_CONTAINERS, CLAN_BANK_CONTAINER, CashLine, CashPurchase, CashShopError,
    CastleState, ChangeOutcome, CharacterAnimal, CharacterAutoLoot, CharacterEntry,
    CharacterHelper, CharacterHelperSave, CharacterIdentity, CharacterItem, CharacterProfession,
    CharacterProgress, CharacterRepo, CharacterRow, CharacterShortcut, CharacterSnapshot,
    ChargeBook, ChargedEntry, ChatReport, ClanRepo, CreateAccountError, CreateCharacterError,
    DEVELOPMENT_SERVER_ID, DailyQuestReset, DungeonCharges, DungeonEntryRepo, DungeonPrices,
    EQUIPMENT_CONTAINER, EconomyLogEntry, EconomyLogRow, EndReason, EndpointZone, EnterBatch,
    EnterError, EnteringCharacter, EntryCharge, EquippedItemRow, EventBanRepo, EventKey,
    EventLeaves, EventPayment, EventRewardRepo, EventRoomRepo, EventRoomRunId, EventRoomRunRepo,
    EventRunId, EventRunRepo, EventStateKey, EventStateRepo, FORBIDDEN_NEW_ITEM_FLAGS, FinishRoom,
    FinishRound, FriendChange, FriendRepo, FriendRow, GameServerChange, GameServerNetwork,
    GameServerRow, GameServerState, GiftCandidate, GiftRecipient, GoldChange, HelperCharge,
    HuntScoreRow, HuntingRaceRepo, IdentityChange, IdentityError, ItemDecrement, ItemDuration,
    ItemOpRecord, ItemRepo, ItemRepoError, ItemRune, ItemRuneFlags, ItemTxnRecord,
    KingElectionRepo, KingNote, KingTitleHolder, KingTitleRepo, LatestStart, LeaveChange, LeavesOf,
    ListenerRow, ListenerService, LogCounterpart, LoggedCurrency, LuckyDrawRepo, LuckyResult,
    LuckyTicket, MARKET_CLAIM_CONTAINER, MARKET_ESCROW_CONTAINER, MORPH_ARRAY_LEN, MarketRepo,
    MemAccountRepo, MemCharacterRepo, MemClanRepo, MemFriendRepo, MemMarketRepo, NewCharacter,
    NewEventRun, NewGameServer, NewItemRow, NewListener, NewRoomRun, NoCharges, ORDER_PAGE_LIMIT,
    OpenEventRun, OpenQuestRow, OpenRoomRun, OpenRoomRunError, OpenRound, OpenRunError,
    OrderGiftError, OrderGiftRecord, OwedCleared, OwedMark, OwedPoints, OwnerChange,
    POINTS_REFUSED, Paid, PastKing, PastSpin, PendingReward, PendingRewardRepo, PgAccountRepo,
    PgCashShop, PgCharacterDeletion, PgCharacterRepo, PgChatReports, PgClanRepo, PgEconomyLog,
    PgFriendRepo, PgGameServerRepo, PgItemRepo, PgMarketRepo, PgPendingRewardRepo, Place,
    PointChange, PointDelta, PointPeriod, PremiumKey, QUEST_COUNTERS, QUEST_REFUSED, QuestChange,
    QuestCompletion, QuestCount, QuestJobError, QuestJobRecord, QuestResets, QuestRow, QuestSave,
    QuestWrite, RaceMapping, RankingRepo, ReasonCode, Release, ReleasedEntry, ResetPoints,
    RewardBasis, RewardContent, RewardItem, RewardLineRow, RewardSource, RewardWrite, RoomEnd,
    RoomFinish, RoomOpener, RunMemory, RunStart, SERVER_CONTAINERS_FROM, SKILL_NOT_UNLOCKED,
    SKILL_POINT_COLUMNS, SKILL_UNLOCKED, SKILLBAR_BARS, SKILLBAR_SLOTS, SLOT_COUNT, SaveReport,
    SavedSkill, SeasonPlace, ServiceChange, ShopGift, ShopOrderDelivery, ShopOrderPurchase,
    ShopOrderRow, ShopOrderWrite, ShopWallet, SignInClaim, SkillMove, SkillTreeMapping,
    SkillUnlock, SkillUnlockChange, SkillUnlockSource, SocialRepoError, SoldTicket, SpinCount,
    SpinRepo, StartGrant, StartItem, StartShortcut, StoredCandidate, StoredElection,
    StoredElectionTimes, StoredIdentity, StoredRound, StoredScore, StoredSeason, StoredVote,
    TaxDeposit, TicketRow, TradeRecord, TxnFault, UsedEntries, WAITING_PROCESS_ITEM_FLAG,
    WheelSpin, ZoneEndpointRow, valid_character_name, valid_login_name, withdraw_tax,
};
/// The bingo cards of the accounts (Phase 7 Task 29).
pub use repo::{BingoCell, BingoWrite, NewBingoCard, StoredBingoCard};
pub use settings::{MemServerSettings, PgServerSettings, ServerSettingsRepo, parse_bool};
pub use sqlx::PgPool;
