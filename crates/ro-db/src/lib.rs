//! Postgres access: pool, embedded migrations (one tracking table per schema) and server settings.

mod content;
pub mod content_stamp;
mod error;
mod migrate;
mod password;
mod pool;
mod repo;
mod rights;
mod save_trial;
mod settings;
#[cfg(feature = "test-support")]
pub mod test_support;
/// The TOTP of the item lock's two-factor authentication (K412 (2)).
pub mod totp;

pub use content::{IMPORTED_TABLES, content_build, stale_imports};
pub use error::{DbError, Failure};
pub use migrate::{BASELINE_VERSION, SchemaStatus, migrate_all, schema_versions_match};
#[cfg(feature = "test-support")]
pub use migrate::{
    MIGRATE_LOCK_KEY, apply_all_but, apply_archived_chain, apply_archived_chain_partly,
};
pub use password::{PasswordError, PasswordHash, PasswordHasher};
pub use pool::{PoolSettings, connect, connect_with, is_reachable};
pub use repo::account_email;
pub use repo::character_export;
/// The clan's records and rows (Phase 6).
pub use repo::clan;
pub use repo::content_edit;
pub use repo::event_broken_item;
pub use repo::jail;
/// The market's records and rows (Phase 6).
pub use repo::market;
/// Punishments (Phase 6).
pub use repo::moderation;
pub use repo::recoverable_item;
pub use repo::seal_reset;
pub use repo::skillbar_profile;
pub use repo::stat_preset;
pub use repo::support_ticket;
pub use repo::{
    AccountAuthority, AccountEventKind, AccountEventRow, AccountEventSource, AccountPremium,
    AccountPremiumSave, AccountQuestReset, AccountRepo, AccountRow, AccountSignIn, AddressPrefix,
    Appearance, AuthorityChange, AuthorityRefusal, AwakeChange, BANK_CONTAINER, BonusPlace,
    BonusRateRepo, BoxLine, BrokenItem, BrokenItemPool, BrokenPoolWrite, CASH_REFUSED,
    CHARACTER_CONTAINERS, CLAN_BANK_CONTAINER, COUNTER_PARTY_SIZES, CashLine, CashPurchase,
    CashShopError, CastleState, CastleTaxEntry, CastleTaxEntryKind, ChangeOutcome, CharacterAnimal,
    CharacterAutoLoot, CharacterEntry, CharacterHelper, CharacterHelperSave, CharacterIdentity,
    CharacterItem, CharacterProfession, CharacterProgress, CharacterRepo, CharacterRow,
    CharacterShortcut, CharacterSnapshot, ChargeBook, ChargedEntry, ChatReport, ClanRepo,
    CollectionRaceRepo, CounterRow, CreateAccountError, CreateCharacterError,
    DEVELOPMENT_SERVER_ID, DOUBTFUL_ABOVE_ACCOUNTS, DailyQuestReset, DungeonCharges,
    DungeonEntryRepo, DungeonPrices, EQUIPMENT_CONTAINER, EconomyLogEntry, EconomyLogRow,
    EndReason, EndpointZone, EnterBatch, EnterError, EnteringCharacter, EntryCharge,
    EquippedItemRow, EventBanRepo, EventKey, EventLeaves, EventPayment, EventRewardRepo,
    EventRoomRepo, EventRoomRunId, EventRoomRunRepo, EventRunId, EventRunRepo, EventStateKey,
    EventStateRepo, FORBIDDEN_NEW_ITEM_FLAGS, FinishRoom, FinishRound, FriendChange, FriendRepo,
    FriendRow, GameServerChange, GameServerNetwork, GameServerRow, GameServerState, GiftCandidate,
    GiftRecipient, GiftRefusal, GmAuthority, GmTwoFactorError, GmTwoFactorOff, GoldChange,
    HelperCharge, HuntScoreRow, HuntingRaceRepo, IdentityChange, IdentityError, ItemDecrement,
    ItemDuration, ItemOpRecord, ItemRepo, ItemRepoError, ItemRune, ItemRuneFlags, ItemTxnRecord,
    KeptItem, KickRow, KingElectionRepo, KingNote, KingTitleHolder, KingTitleRepo, KingdomRepo,
    LOGIN_KEEP_DAYS, LatestStart, LeaveChange, LeavesOf, ListenerRow, ListenerService,
    LogCounterpart, LoggedCurrency, LuckyDrawRepo, LuckyResult, LuckyTicket, MACHINES_PER_ACCOUNT,
    MARKET_CLAIM_CONTAINER, MARKET_ESCROW_CONTAINER, MORPH_ARRAY_LEN, MarketRepo, MemAccountRepo,
    MemCharacterRepo, MemClanRepo, MemFriendRepo, MemMarketRepo, NationMapExit, NewAccountEvent,
    NewCharacter, NewEventRun, NewGameServer, NewGmEvent, NewItemRow, NewKick, NewListener,
    NewPlayEvent, NewRoomRun, NoCharges, ORDER_PAGE_LIMIT, OpenEventRun, OpenQuestRow, OpenRoomRun,
    OpenRoomRunError, OpenRound, OpenRunError, OrderGiftError, OrderGiftRecord, OrderState,
    OwedCleared, OwedMark, OwedPoints, OwnerChange, PANEL_ORDERS_PER_PAGE, POINTS_REFUSED,
    POOL_ITEM_TAKEN, Paid, PanelAccount, PanelCharacter, PanelError, PanelGift, PanelOrder,
    PastKing, PastSpin, PendingReward, PendingRewardRepo, PgAccountEvents, PgAccountHardware,
    PgAccountPanel, PgAccountRepo, PgCashShop, PgCharacterDeletion, PgCharacterRepo, PgChatReports,
    PgClanRepo, PgEconomyLog, PgFriendRepo, PgGameServerRepo, PgItemRepo, PgMarketRepo,
    PgPendingRewardRepo, Place, PointChange, PointDelta, PointPeriod, PoolRow, PooledItem,
    PremiumKey, PricePoints, QUEST_COUNTERS, QUEST_REFUSED, QuestChange, QuestCompletion,
    QuestCount, QuestJobError, QuestJobRecord, QuestResets, QuestRow, QuestSave, QuestWrite,
    RECOVERY_NOT_CLAIMABLE, REGISTRATION_MODULES, REGISTRATION_RUN_MODE, RaceCompletion,
    RaceCounter, RaceMapping, RaceRunRow, RacerRow, RankingRepo, ReasonCode, RecoverableItem,
    RecoverableItems, RecoverableSource, RecoveryWrite, Release, ReleasedEntry, ReplacedRows,
    ResetPoints, RewardBasis, RewardContent, RewardItem, RewardLineRow, RewardSource, RewardWrite,
    RoomEnd, RoomFinish, RoomOpener, RunMemory, RunStart, SERVER_CONTAINERS_FROM,
    SKILL_NOT_UNLOCKED, SKILL_POINT_COLUMNS, SKILL_UNLOCKED, SKILLBAR_BARS, SKILLBAR_SLOTS,
    SLOT_COUNT, SaveReport, SavedSkill, SealReset, SeasonPlace, SeasonPrize, SeenMachine,
    ServiceChange, ShopGift, ShopOrderDelivery, ShopOrderLine, ShopOrderPurchase, ShopOrderRow,
    ShopOrderWrite, ShopWallet, SignInClaim, SkillMove, SkillTreeMapping, SkillUnlock,
    SkillUnlockChange, SkillUnlockSource, SocialRepoError, SoldTicket, SpinCount, SpinRepo,
    StartGrant, StartItem, StartShortcut, StayExit, StoredCandidate, StoredElection,
    StoredElectionTimes, StoredIdentity, StoredKingEvent, StoredKingdom, StoredRace, StoredRound,
    StoredScore, StoredSeason, StoredVote, TREASURY_AFTER_ELECTION, TaxDeposit, TicketRow,
    TradeRecord, TwoFactor, TxnFault, UsedEntries, WAITING_GIFTS_LIMIT, WAITING_PROCESS_ITEM_FLAG,
    WheelSpin, ZoneEndpointRow, valid_character_name, valid_login_name, withdraw_tax,
};
/// The bingo cards of the accounts (Phase 7 Task 29).
pub use repo::{BingoCell, BingoWrite, NewBingoCard, StoredBingoCard};
pub use repo::{KickEntry, KickToClear};
pub use repo::{PgQuestLog, QUEST_LOG_PURGE_BATCH, QuestLogRow};
pub use rights::{Rights, RoleNames, apply_rights};
pub use save_trial::try_character_save;
pub use settings::{MemServerSettings, PgServerSettings, ServerSettingsRepo, parse_bool};
pub use sqlx::{PgConnection, PgPool};
