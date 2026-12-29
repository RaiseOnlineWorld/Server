//! The daily sign-in (Phase 7 Task 27, K217, K250): a list of gifts per account, one a day, in order; each goes into the
//! bag of the character that takes it.
//!
//! **The rules** ([`judge`]): the next gift is the one after those received; it opens a full day after the
//! last claim, not at a reset hour, and the player takes it by a click in the window; nothing is given at
//! the login (the user's rule K303 (2), the official rule of the forum's Game Master, 3 Feb 2024;
//! `ro_db::SIGN_IN_GAP`). A missed day neither loses the place nor gives a second gift. After the last gift
//! of the list nothing more comes until the operator starts another event. The gifts of days 9 and 19 are a
//! pet for 3 days, those of days 10 and 20 a mount for 3 days (K302 (4); content 0320, `duration` 72).
//!
//! **One transaction** ([`plan_claim`]): the gift is an Exchange of the item core that carries the claim
//! ([`SignInGift`]); the database takes the account's place in the same transaction and refuses it
//! whole when the gift is not the next one or the last one is less than a day old (`ro_db::SignInClaim`). While it waits the
//! player is busy, so a second click finds no gift to plan. A full bag is refused before anything is
//! written: the gift and the day stay open. When the answer of the commit is lost the player is
//! disconnected and the next entry shows what the database holds (K145).
//!
//! **When the window opens** (RE 7-30, 7-31, K217 (1)): the client opens it at every
//! `Client_UpdateSequentialDetails`, so it is sent on a request, after a claim, and once by itself after
//! a fresh entry whose client did not ask ([`SignInPace`]): a client asks at its first entry only, not
//! when it enters again from the character list. The daily reset and a change of the zone send nothing.

use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};
use ro_content::{Content, SignInEvent, SignInReward};
use ro_db::{AccountSignIn, SignInClaim};
use ro_protocol::enums::{EGiveItemType, ESequentialRetCodeFromNodeServer as Code, SequentialFlag};
use ro_protocol::facts;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::{InventorySlotInfo, PlayerSequentialRewards, SequentialRewardData};
use ro_util::Gold;

use crate::game_day::{DAILY_RESET_MINUTE_UTC, game_day};
use crate::instance::InstancePlayer;
use crate::item::service::admitted;
use crate::item::wire::runes_of;
use crate::item::{
    Counterpart, EconomyReason, Exchange, ItemTxn, NewItem, Receive, TxnAction, TxnError, TxnId,
    TxnLimits, TxnRequest, plan,
};
use crate::player::RuneSlot;
use crate::server_zone::ServerZone;

/// Why a gift is received, for the economy log.
pub const REASON: EconomyReason = EconomyReason::ItemGain(EGiveItemType::DailySignInReward);

/// How long after a fresh entry the server waits for the client's own request before it sends the list
/// by itself (`guessed`).
pub const ENTRY_WAIT: Duration = Duration::from_secs(5);
/// The least time between two judged claims of a player (`guessed`): the second click of a double click
/// is told "too many requests".
pub const CLAIM_INTERVAL: Duration = Duration::from_millis(500);
/// The least time between two lists sent on request (`guessed`): the record has 2.5 kB, its request
/// none, so a flood is not answered call by call.
pub const DETAILS_INTERVAL: Duration = Duration::from_millis(500);

/// `SlotNumber` of a gift in the list, as captured: it lies in no slot.
const NO_SLOT: i32 = -1;
/// `LastDailyRewardTime` before the first gift, as captured; the window shows "-".
const NEVER: i64 = 0;

/// A sign-in call of the client on its controller's `SocialSystemComponent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInRpc {
    /// `Server_GetDailySignInRewardData()`.
    Details,
    /// `Server_GetDailySignInRewardItem(RewardID)`: the index of the gift from 0, not trusted.
    Claim {
        /// `RewardID`.
        reward: i32,
    },
}

/// The name of a sign-in call, before its parameters are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInRpcName {
    /// `Server_GetDailySignInRewardData`.
    Details,
    /// `Server_GetDailySignInRewardItem`.
    Claim,
}

/// The sign-in call `name` of `class`; `None` for every other call.
pub fn rpc_name(class: &str, name: &str) -> Option<SignInRpcName> {
    match (class, name) {
        (
            social::ServerGetDailySignInRewardDataParams::CLASS,
            social::ServerGetDailySignInRewardDataParams::NAME,
        ) => Some(SignInRpcName::Details),
        (
            social::ServerGetDailySignInRewardItemParams::CLASS,
            social::ServerGetDailySignInRewardItemParams::NAME,
        ) => Some(SignInRpcName::Claim),
        _ => None,
    }
}

/// A sign-in record of the server on the controller's `SocialSystemComponent`.
#[derive(Debug, Clone, PartialEq)]
pub enum SignInCall {
    /// `Client_UpdateSequentialDetails`: the list; the client opens its window.
    Details(social::ClientUpdateSequentialDetailsParams),
    /// `Client_GetDailySignInRewardItemResult`: the client writes a line, nothing more.
    Result(social::ClientGetDailySignInRewardItemResultParams),
}

impl SignInCall {
    /// The result record with `code`.
    pub fn result(code: Code) -> Self {
        Self::Result(social::ClientGetDailySignInRewardItemResultParams {
            result_code: Some(code),
        })
    }

    /// The RPC's name, for logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Details(_) => social::ClientUpdateSequentialDetailsParams::NAME,
            Self::Result(_) => social::ClientGetDailySignInRewardItemResultParams::NAME,
        }
    }
}

/// Why a gift is not given; nothing changed. Each has a code of the client's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SignInRefusal {
    /// No event runs.
    #[error("no sign-in event runs")]
    NoEvent,
    /// The index names no gift of the list, or one after the next: the window offers neither.
    #[error("the list offers no gift {0} now")]
    WrongIndex(i32),
    /// The next gift, on the day of the last one.
    #[error("the next gift opens after the daily reset")]
    TooEarly,
    /// The player may not act now, or another exchange of it waits.
    #[error("the player is busy")]
    Busy,
    /// The bag has no free slot or cannot carry the weight.
    #[error("the bag has no room")]
    NoRoom,
    /// The gift was received before.
    #[error("the gift was received before")]
    AlreadyTaken,
    /// Too soon after the last claim.
    #[error("too many requests")]
    TooOften,
    /// The item core or the database refused it.
    #[error("the gift could not be given")]
    Failed,
}

impl SignInRefusal {
    /// The code the client is told.
    pub fn code(self) -> Code {
        match self {
            Self::NoEvent => Code::SeqEventDisabled,
            Self::WrongIndex(_) => Code::SeqInvalidRewardIndex,
            Self::TooEarly => Code::SeqObtainTimeNotCompleted,
            Self::Busy => Code::SeqUserIsBusy,
            Self::NoRoom => Code::SeqNeedEmptySlotOrWeight,
            Self::AlreadyTaken => Code::SeqAlreadyObtainedItem,
            Self::TooOften => Code::SeqTakeRewardFlooding,
            Self::Failed => Code::SeqTakeRewardError,
        }
    }
}

/// The gift a transaction gives: the place it takes, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignInGift {
    /// The place and the day.
    pub claim: SignInClaim,
    /// The time of the claim.
    pub at: Timestamp,
}

/// The places of a player's account in the lists of the sign-in events, as the database holds them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SignIns {
    held: Vec<AccountSignIn>,
}

impl SignIns {
    /// The stored rows, one per event.
    pub fn from_stored(rows: &[AccountSignIn]) -> Self {
        Self {
            held: rows.to_vec(),
        }
    }

    /// The place in the list of `event`; `None` before its first gift.
    pub fn of(&self, event: i32) -> Option<&AccountSignIn> {
        self.held.iter().find(|held| held.event == event)
    }

    /// The database committed `gift`: memory takes the place too.
    pub(crate) fn take(&mut self, gift: &SignInGift) {
        let Some(row) = gift.claim.taken_from(self.of(gift.claim.event), gift.at) else {
            // One claim waits at a time, so memory cannot have moved meanwhile. If it did, the
            // database refuses the next claim, so nothing is given twice.
            tracing::error!(
                event = gift.claim.event,
                reward_index = gift.claim.reward_index,
                "a committed sign-in gift does not fit the place in memory"
            );
            return;
        };
        self.held.retain(|held| held.event != row.event);
        self.held.push(row);
    }
}

/// How many gifts of its event an account has received.
fn received(held: Option<&AccountSignIn>) -> usize {
    held.and_then(|held| usize::try_from(held.claimed_count).ok())
        .unwrap_or(0)
}

/// Whether the next gift is open at `now`: a full day after the last one (K303 (2)).
fn is_open(held: Option<&AccountSignIn>, now: Timestamp) -> bool {
    held.is_none_or(|held| held.is_next_open(now))
}

/// The gift `reward` (as sent) of `event`, if a character at `held` may take it at `now`. The claim keeps the
/// game day of `now` for the record.
///
/// # Errors
/// [`SignInRefusal`]: `WrongIndex`, `AlreadyTaken` or `TooEarly`.
pub fn judge<'a>(
    event: &'a SignInEvent,
    held: Option<&AccountSignIn>,
    reward: i32,
    now: Timestamp,
) -> Result<(SignInClaim, &'a SignInReward), SignInRefusal> {
    let wrong = SignInRefusal::WrongIndex(reward);
    let index = usize::try_from(reward).map_err(|_| wrong)?;
    let gift = event.rewards().get(index).ok_or(wrong)?;
    let next = received(held);
    if index < next {
        return Err(SignInRefusal::AlreadyTaken);
    }
    if index > next {
        return Err(wrong);
    }
    if !is_open(held, now) {
        return Err(SignInRefusal::TooEarly);
    }
    let claim = SignInClaim {
        event: event.id,
        reward_index: i16::try_from(index).map_err(|_| wrong)?,
        day: game_day(now, DAILY_RESET_MINUTE_UTC).0,
    };
    Ok((claim, gift))
}

/// The item a gift creates at `now`.
fn new_item(gift: &SignInReward, now: Timestamp) -> Result<NewItem, SignInRefusal> {
    let expires_at = gift
        .unused_expiry_minutes
        .map(|minutes| now.checked_add(SignedDuration::from_mins(i64::from(minutes))))
        .transpose()
        .map_err(|_| SignInRefusal::Failed)?;
    Ok(NewItem {
        expires_at,
        ..NewItem::plain(gift.item, gift.count, gift.duration)
    })
}

/// The transaction that gives `who` the gift `reward` (as sent) at `now` (read-only); `tick_at` is the
/// tick's time.
///
/// # Errors
/// [`SignInRefusal`], the first check that fails.
pub fn plan_claim(
    who: &InstancePlayer,
    reward: i32,
    content: &Content,
    gold_carry_cap: Gold,
    now: Timestamp,
    tick_at: Instant,
) -> Result<ItemTxn, SignInRefusal> {
    let player = &who.player;
    let event = content
        .sign_ins
        .running(now.as_second())
        .ok_or(SignInRefusal::NoEvent)?;
    let (claim, gift) = judge(event, player.sign_ins.of(event.id), reward, now)?;
    admitted(who, tick_at).map_err(|_| SignInRefusal::Busy)?;
    let request = TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action: TxnAction::Exchange(Exchange {
            receive: vec![Receive::New(new_item(gift, now)?)],
            give: Vec::new(),
            gold_delta: 0,
            reason: REASON,
            counterpart: Counterpart::None,
        }),
    };
    plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, gold_carry_cap),
        request,
    )
    .map(|txn| txn.with_sign_in(SignInGift { claim, at: now }))
    .map_err(|error| match error {
        TxnError::NoRoom | TxnError::Overweight => SignInRefusal::NoRoom,
        other => {
            tracing::error!(
                character_id = player.character.0,
                item_id = gift.item.0,
                error = %other,
                "sign-in gift refused by the item core"
            );
            SignInRefusal::Failed
        }
    })
}

/// `at` as `FDateTime` ticks of the server's wall clock (`zone`, UTC+3 officially): the official window shows
/// the last claim as "Obtained last : 02/02/2024 - 04:14:41 [UTC +3]" (the Game Master's answer post, forum
/// F 19233, 2024-02-03; P9-275), so the time travels as the local clock read as if it were UTC, as the item ends
/// do ([`crate::server_zone`]).
fn ticks(at: Timestamp, zone: ServerZone) -> i64 {
    zone.wire_ms(at.as_millisecond())
        .checked_mul(facts::UDP_DATE_TIME_TICKS_PER_MS)
        .and_then(|ticks| ticks.checked_add(facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS))
        .unwrap_or(NEVER)
}

/// The list of `event` as a character at `held` sees it at `now`, its last claim in the server's zone `zone`
/// (R-PROTO-6). For a character without a gift it equals the captured record bit for bit
/// (`tests/sign_in_golden.rs`).
pub fn details(
    event: &SignInEvent,
    held: Option<&AccountSignIn>,
    now: Timestamp,
    zone: ServerZone,
) -> social::ClientUpdateSequentialDetailsParams {
    let next = received(held);
    let status = |index: usize| match index.cmp(&next) {
        std::cmp::Ordering::Less => SequentialFlag::Completed,
        std::cmp::Ordering::Equal if is_open(held, now) => SequentialFlag::Obtaniable,
        _ => SequentialFlag::Locked,
    };
    let entry = |(index, gift): (usize, &SignInReward)| SequentialRewardData {
        reward_item: InventorySlotInfo {
            item_num: gift.item.0,
            amount: i32::try_from(gift.count).unwrap_or(i32::MAX),
            slot_number: NO_SLOT,
            duration: gift.duration,
            remaining_rental_time: 0,
            expiration_time: gift.unused_expiry_minutes.unwrap_or(0),
            ruin: runes_of(&[RuneSlot::default(); 4]),
            serial_num: 0,
            b_flag: 0,
        },
        status_flag: status(index),
        // The client reads neither (RE 7-30); both 0 as captured.
        obtain_time: 0,
        obtainable_time: 0,
    };
    social::ClientUpdateSequentialDetailsParams {
        sequential_reward_info: Some(PlayerSequentialRewards {
            // Not read by the client (RE 7-30); 0 as captured.
            transaction_code: 0,
            daily_reward_index: held.map_or(0, |held| i32::from(held.claimed_count)),
            last_daily_reward_time: held.map_or(NEVER, |held| ticks(held.last_claimed_at, zone)),
            event_hash: event.event_hash,
            reward_details: event.rewards().iter().enumerate().map(entry).collect(),
        }),
    }
}

/// Whether a claim may be judged now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimPace {
    /// It may.
    Judge,
    /// Too soon after the last one: the client is told once.
    TellTooOften,
    /// Too soon, and the client was told.
    Drop,
}

/// Whether the client's own request after a fresh entry is still awaited.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Awaited {
    /// No: it asked, was sent the list, or came from another zone.
    #[default]
    No,
    /// The character entered from the character list; its client is not in the world yet.
    Entering,
    /// The client has been in the world since then.
    Since(Instant),
}

/// The pace of a player's sign-in requests, and whether the server still owes it the window of its
/// entry. It lives with the player's stay in the instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SignInPace {
    claimed_at: Option<Instant>,
    /// The client was told "too many requests" since the last judged claim.
    told: bool,
    shown_at: Option<Instant>,
    awaited: Awaited,
}

impl SignInPace {
    /// The character entered from the character list, not from another zone or channel.
    pub fn entered_fresh(&mut self) {
        self.awaited = Awaited::Entering;
    }

    /// The client asks for the list at `now`: whether it is answered.
    pub fn may_show(&mut self, now: Instant) -> bool {
        self.awaited = Awaited::No;
        let due = self
            .shown_at
            .is_none_or(|last| now.saturating_duration_since(last) >= DETAILS_INTERVAL);
        if due {
            self.shown_at = Some(now);
        }
        due
    }

    /// The client claims a gift at `now`.
    pub fn claim(&mut self, now: Instant) -> ClaimPace {
        let due = self
            .claimed_at
            .is_none_or(|last| now.saturating_duration_since(last) >= CLAIM_INTERVAL);
        if due {
            self.claimed_at = Some(now);
            self.told = false;
            ClaimPace::Judge
        } else if std::mem::replace(&mut self.told, true) {
            ClaimPace::Drop
        } else {
            ClaimPace::TellTooOften
        }
    }

    /// Whether the server sends the list by itself at `now`: once, [`ENTRY_WAIT`] after the client of a
    /// fresh entry is `in_world`.
    pub fn is_due(&mut self, now: Instant, in_world: bool) -> bool {
        match self.awaited {
            Awaited::Entering if in_world => self.awaited = Awaited::Since(now),
            Awaited::Since(at) if now.saturating_duration_since(at) >= ENTRY_WAIT => {
                return self.may_show(now);
            }
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests;
