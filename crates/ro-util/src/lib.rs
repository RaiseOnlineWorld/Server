//! Small shared building blocks: the client build identifier, the injected clock, id newtypes, the
//! quest key, the credential newtypes and the rate limits.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod build;
pub mod clock;
pub mod credential;
pub mod ids;
pub mod quest_key;
pub mod rate;
#[cfg(feature = "stream")]
pub mod stream;

pub use build::{BuildIdError, ClientBuild};
pub use clock::{Clock, ManualClock, SystemClock};
pub use credential::{GuidHash, SessionKey};
pub use ids::{
    AccountId, CharacterId, ClanId, EventId, Exp, Gold, ItemId, ItemSerial, NpcId, QuestHash,
    QuestId, ZoneId,
};
pub use quest_key::{QUEST_ASSET_FOLDER, QuestKey, QuestKeyError};
pub use rate::{RateLimit, RateLimiter, RateVerdict, TokenBucket, TrafficBucket};
