//! Repositories of accounts, characters and items: Postgres implementations (`query!`, K81) and
//! in-memory stubs with the same uniqueness rules (spec §11.4). The traits return `impl Future + Send` so the
//! repositories can be used from spawned tasks.

mod account;
pub mod account_email;
mod account_event;
mod account_hardware;
mod account_panel;
mod animal;
mod authority;
mod auto_loot;
mod bingo;
mod bonus_rate;
pub mod cash_shop;
pub mod castle_tax_history;
mod character;
pub mod character_export;
mod chat_report;
pub mod clan;
mod collection_race;
pub mod content_edit;
mod delete;
pub mod dungeon_entry;
pub mod economy_log;
pub mod event_ban;
pub mod event_broken_item;
pub mod event_reward;
pub mod event_room;
pub mod event_room_run;
pub mod event_run;
pub mod event_state;
pub mod friend;
mod game_server;
mod helper;
mod hunting_race;
mod identity;
pub mod item;
mod item_owner;
mod item_pg;
pub mod jail;
mod king_election;
mod king_title;
mod kingdom;
mod lucky_box;
mod lucky_draw;
pub mod market;
mod memory;
pub mod moderation;
pub mod pending_reward;
mod pieces;
pub mod points;
mod premium;
mod profession;
mod quest;
pub mod quest_log;
mod quest_reset;
mod quest_txn;
mod ranking;
pub mod recoverable_item;
mod saved_skill;
pub mod seal_reset;
mod service;
mod shop_box;
mod sign_in;
mod skill_unlock;
pub mod skillbar_profile;
mod social;
mod spin;
pub mod stat_preset;
pub mod support_ticket;
pub mod trade;

pub use account::{
    AccountAuthority, AccountRepo, AccountRow, CreateAccountError, PgAccountRepo, valid_login_name,
};
pub use account_event::{
    AccountEventKind, AccountEventRow, AccountEventSource, AddressPrefix, KickEntry, KickRow,
    KickToClear, LOGIN_KEEP_DAYS, NewAccountEvent, NewGmEvent, NewKick, NewPlayEvent,
    PgAccountEvents,
};
pub use account_hardware::{
    DOUBTFUL_ABOVE_ACCOUNTS, MACHINES_PER_ACCOUNT, PgAccountHardware, SeenMachine,
};
pub use account_panel::{
    GmTwoFactorError, GmTwoFactorOff, OrderState, PANEL_ORDERS_PER_PAGE, PanelAccount,
    PanelCharacter, PanelError, PanelGift, PanelOrder, PgAccountPanel, TwoFactor,
};
pub use animal::CharacterAnimal;
pub use authority::{AuthorityChange, AuthorityRefusal, GmAuthority};
pub use auto_loot::CharacterAutoLoot;
pub use bingo::{BingoCell, BingoWrite, NewBingoCard, StoredBingoCard};
pub use bonus_rate::{BonusPlace, BonusRateRepo};
pub use cash_shop::{
    CashLine, CashPurchase, CashShopError, GiftCandidate, GiftRecipient, GiftRefusal,
    ORDER_PAGE_LIMIT, PgCashShop, ShopGift, ShopOrderLine, ShopOrderRow, WAITING_GIFTS_LIMIT,
};
pub use castle_tax_history::{CastleTaxEntry, CastleTaxEntryKind};
pub use character::{
    Appearance, BANK_CONTAINER, CHARACTER_CONTAINERS, CLAN_BANK_CONTAINER, CharacterEntry,
    CharacterItem, CharacterProgress, CharacterRepo, CharacterRow, CharacterShortcut,
    CharacterSnapshot, CreateCharacterError, EQUIPMENT_CONTAINER, EquippedItemRow,
    FORBIDDEN_NEW_ITEM_FLAGS, ItemDuration, ItemRune, ItemRuneFlags, MARKET_CLAIM_CONTAINER,
    MARKET_ESCROW_CONTAINER, MORPH_ARRAY_LEN, NewCharacter, PgCharacterRepo,
    SERVER_CONTAINERS_FROM, SKILL_POINT_COLUMNS, SKILLBAR_BARS, SKILLBAR_SLOTS, SLOT_COUNT,
    StartGrant, StartItem, StartShortcut, StayExit, WAITING_PROCESS_ITEM_FLAG,
    valid_character_name,
};
pub use chat_report::{ChatReport, PgChatReports};
pub use clan::{ClanRepo, PgClanRepo};
pub use collection_race::{
    COUNTER_PARTY_SIZES, CollectionRaceRepo, CounterRow, RaceCompletion, RaceCounter, RaceRunRow,
    RacerRow, StoredRace,
};
pub use delete::PgCharacterDeletion;
pub use dungeon_entry::{DungeonCharges, DungeonEntryRepo, DungeonPrices, UsedEntries};
pub use economy_log::{
    EconomyLogEntry, EconomyLogRow, LogCounterpart, LoggedCurrency, PgEconomyLog, ReasonCode,
};
pub use event_ban::{EventBanRepo, EventLeaves, LeaveChange, LeavesOf};
pub use event_broken_item::{
    BrokenItem, BrokenItemPool, BrokenPoolWrite, POOL_ITEM_TAKEN, PoolRow, PooledItem,
};
pub use event_reward::{
    EventKey, EventPayment, EventRewardRepo, FinishRoom, Paid, RewardBasis, RoomFinish,
};
pub use event_room::{
    ChargeBook, ChargedEntry, EnterBatch, EnterError, EnteringCharacter, EntryCharge,
    EventRoomRepo, NoCharges, Release, ReleasedEntry,
};
pub use event_room_run::{
    EventRoomRunId, EventRoomRunRepo, NewRoomRun, OpenRoomRun, OpenRoomRunError, RoomEnd,
    RoomOpener,
};
pub use event_run::{
    EndReason, EventRunId, EventRunRepo, LatestStart, NewEventRun, OpenEventRun, OpenRunError,
    REGISTRATION_MODULES, REGISTRATION_RUN_MODE, RunStart,
};
pub use event_state::{
    CastleState, EventStateKey, EventStateRepo, OwnerChange, RunMemory, TaxDeposit, withdraw_tax,
};
pub use friend::{FriendChange, FriendRepo, FriendRow, PgFriendRepo};
pub use game_server::{
    ChangeOutcome, DEVELOPMENT_SERVER_ID, EndpointZone, GameServerChange, GameServerNetwork,
    GameServerRow, GameServerState, ListenerRow, ListenerService, NewGameServer, NewListener,
    PgGameServerRepo, ReplacedRows, ZoneEndpointRow,
};
pub use helper::{CharacterHelper, CharacterHelperSave, HelperCharge};
pub use hunting_race::{HuntScoreRow, HuntingRaceRepo};
pub use identity::{
    CharacterIdentity, IdentityChange, IdentityError, RaceMapping, ResetPoints, SkillTreeMapping,
};
pub use item::{
    AwakeChange, GoldChange, ItemDecrement, ItemOpRecord, ItemRepo, ItemRepoError, ItemTxnRecord,
    NewItemRow, PgItemRepo, Place, PricePoints, RewardWrite, ShopOrderDelivery, ShopOrderPurchase,
    ShopOrderWrite,
};
pub use king_election::{
    KingElectionRepo, PastKing, StoredCandidate, StoredElection, StoredElectionTimes, StoredVote,
};
pub use king_title::{KingNote, KingTitleHolder, KingTitleRepo};
pub use kingdom::{KingdomRepo, StoredKingEvent, StoredKingdom, TREASURY_AFTER_ELECTION};
pub use lucky_box::BoxLine;
pub use lucky_draw::{
    FinishRound, LuckyDrawRepo, LuckyResult, LuckyTicket, OpenRound, SoldTicket, StoredRound,
    TicketRow,
};
pub use market::{MarketRepo, PgMarketRepo};
pub use memory::{
    MemAccountRepo, MemCharacterRepo, MemClanRepo, MemFriendRepo, MemMarketRepo, TxnFault,
};
pub use pending_reward::{
    PendingReward, PendingRewardRepo, PgPendingRewardRepo, RewardContent, RewardItem,
    RewardLineRow, RewardSource,
};
pub use points::{CASH_REFUSED, POINTS_REFUSED, PointChange, PointDelta, PointPeriod};
pub use premium::{AccountPremium, AccountPremiumSave, PremiumKey};
pub use profession::CharacterProfession;
pub use quest::{
    OpenQuestRow, OwedCleared, OwedMark, OwedPoints, QUEST_COUNTERS, QuestChange, QuestCount,
    QuestJobError, QuestJobRecord, QuestRow, QuestSave, SaveReport,
};
pub use quest_log::{PgQuestLog, QUEST_LOG_PURGE_BATCH, QuestLogRow};
pub use quest_reset::{AccountQuestReset, DailyQuestReset, QuestResets};
pub use quest_txn::{QUEST_REFUSED, QuestCompletion, QuestWrite, WheelSpin};
pub use ranking::{RankingRepo, SeasonPlace, SeasonPrize, StoredScore, StoredSeason};
pub use recoverable_item::{
    KeptItem, RECOVERY_NOT_CLAIMABLE, RecoverableItem, RecoverableItems, RecoverableSource,
    RecoveryWrite,
};
pub use saved_skill::SavedSkill;
pub use seal_reset::SealReset;
pub use service::{NationMapExit, ServiceChange, StoredIdentity};
pub use shop_box::{OrderGiftError, OrderGiftRecord, ShopWallet};
pub use sign_in::{AccountSignIn, SignInClaim};
pub use skill_unlock::{
    SKILL_NOT_UNLOCKED, SKILL_UNLOCKED, SkillMove, SkillUnlock, SkillUnlockChange,
    SkillUnlockSource,
};
pub use social::SocialRepoError;
pub use spin::{PastSpin, SpinCount, SpinRepo};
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
