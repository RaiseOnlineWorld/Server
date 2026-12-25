//! The records of the professions, written by the player (R-PROTO-6).

use jiff::Timestamp;
use ro_content::Content;
use ro_content::profession::ProfessionReward;
use ro_protocol::enums::{
    CraftSytemType, EObjectErrorMessageType, ERuinFlagType, ERuinLimitedSlotType, ERuinType,
    ItemFlag,
};
use ro_protocol::facts;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::{ExchangeRewardItemInfo, PlayerCraftInfo};
use ro_util::ItemId;

use crate::item::wire::runes_of;
use crate::player::{Player, RuneSlot};

/// `TimeDuration` of a profession without a cooldown.
const NO_COOLDOWN: i64 = 0;

/// A profession record on the player's `SocialSystemComponent`, or on its pawn ([`Self::ProcessSpeed`]).
#[derive(Debug, Clone, PartialEq)]
pub enum CraftCall {
    /// `Client_CraftingProcessStatusChange(bStatus)`.
    Status(social::ClientCraftingProcessStatusChangeParams),
    /// `Client_CraftExchangeResult(iResultCode, RewardItemArray)`.
    Result(social::ClientCraftExchangeResultParams),
    /// `Client_CraftSytemXp(CraftType, NewXp, currentXp)`.
    Experience(social::ClientCraftSytemXpParams),
    /// `Client_CraftTimeDurationChange(CraftType, TimeDuration)`.
    Cooldown(social::ClientCraftTimeDurationChangeParams),
    /// `Client_DismantleResult(iResultCode, RewardItem)`.
    Dismantled(social::ClientDismantleResultParams),
    /// `Client_PossesFishMessage(MessageFish)`.
    FishMessage(social::ClientPossesFishMessageParams),
    /// `Client_WacthFish(FishState, FishWacth)`.
    WatchFish(social::ClientWacthFishParams),
    /// `Client_ObjectEventLogMessage(errType)`.
    Gathering(social::ClientObjectEventLogMessageParams),
    /// `Client_CraftingProcessSpeedChange(speedValue)` on the pawn: the process speed of a craft.
    ProcessSpeed(pawn::ClientCraftingProcessSpeedChangeParams),
}

impl CraftCall {
    /// The RPC's name, for logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Status(_) => social::ClientCraftingProcessStatusChangeParams::NAME,
            Self::Result(_) => social::ClientCraftExchangeResultParams::NAME,
            Self::Experience(_) => social::ClientCraftSytemXpParams::NAME,
            Self::Cooldown(_) => social::ClientCraftTimeDurationChangeParams::NAME,
            Self::Dismantled(_) => social::ClientDismantleResultParams::NAME,
            Self::FishMessage(_) => social::ClientPossesFishMessageParams::NAME,
            Self::WatchFish(_) => social::ClientWacthFishParams::NAME,
            Self::Gathering(_) => social::ClientObjectEventLogMessageParams::NAME,
            Self::ProcessSpeed(_) => pawn::ClientCraftingProcessSpeedChangeParams::NAME,
        }
    }
}

/// `at` as `FDateTime` ticks of the clock `Client_UpdateServerTime` tells the client (UTC; the official
/// server sends UTC there and its local time here, `docs/phase-4/wire-times.md`).
fn ticks(at: Option<Timestamp>) -> i64 {
    at.and_then(|at| {
        at.as_millisecond()
            .checked_mul(facts::UDP_DATE_TIME_TICKS_PER_MS)?
            .checked_add(facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS)
    })
    .unwrap_or(NO_COOLDOWN)
}

/// The rune sockets of a reward as an item holds them.
pub(super) fn sockets(reward: &ProfessionReward) -> [RuneSlot; 4] {
    reward.runes.map(|rune| RuneSlot {
        is_empty: rune.is_empty,
        is_open: rune.is_open,
        kind: rune.kind,
        value: rune.value,
        limited: rune.limited,
        flag: rune.flag,
        expiration_time: rune.expiration_time,
    })
}

/// The record of no reward: every member zero.
fn no_reward() -> ExchangeRewardItemInfo {
    let empty = RuneSlot {
        is_empty: false,
        is_open: false,
        kind: ERuinType::Lock,
        value: 0,
        limited: ERuinLimitedSlotType::None,
        flag: ERuinFlagType::None,
        expiration_time: 0,
    };
    ExchangeRewardItemInfo {
        item_num: 0,
        amount: 0,
        duration: 0,
        remaining_rental_time: 0,
        expiration_time: 0,
        b_flag: u8::from(ItemFlag::ItemFlagNone),
        rune_details: runes_of(&[empty; 4]),
        droprate: 0,
    }
}

/// `Client_CraftExchangeResult` with `code` and the client's item rows of `given`.
pub fn craft_result(code: i32, given: &[ItemId], content: &Content) -> CraftCall {
    let rows = given
        .iter()
        .filter_map(|item| content.professions.reward_item(*item).cloned())
        .collect();
    CraftCall::Result(social::ClientCraftExchangeResultParams {
        i_result_code: Some(code),
        reward_item_array: Some(rows),
    })
}

/// `Client_DismantleResult` with `code` and the reward given.
pub fn dismantle_result(code: i32, reward: Option<&ProfessionReward>) -> CraftCall {
    let record = reward.map_or_else(no_reward, |reward| ExchangeRewardItemInfo {
        item_num: reward.item.map_or(0, |item| item.0),
        amount: i32::try_from(reward.amount).unwrap_or(i32::MAX),
        duration: reward.duration,
        remaining_rental_time: reward.remaining_rental_time,
        expiration_time: reward.expiration_time,
        b_flag: u8::from(reward.flag),
        rune_details: runes_of(&sockets(reward)),
        droprate: reward.drop_rate,
    });
    CraftCall::Dismantled(social::ClientDismantleResultParams {
        i_result_code: Some(code),
        reward_item: Some(record),
    })
}

/// `Client_ObjectEventLogMessage(errType)`: that a gathering began or ended, or why there is none
/// ([`crate::gathering`]).
pub fn gathering(code: EObjectErrorMessageType) -> CraftCall {
    CraftCall::Gathering(social::ClientObjectEventLogMessageParams {
        err_type: Some(code),
    })
}

/// `Client_CraftingProcessStatusChange`.
pub fn craft_status(is_crafting: bool) -> CraftCall {
    CraftCall::Status(social::ClientCraftingProcessStatusChangeParams {
        b_status: is_crafting,
    })
}

impl Player {
    /// `ClientReciveCraftInfo(NewCraftInfo)`: every profession with its experience and cooldown.
    pub fn craft_info(&self) -> pawn::ClientReciveCraftInfoParams {
        let rows = self
            .professions
            .iter()
            .map(|(c_type, row)| PlayerCraftInfo {
                c_type,
                c_xp: row.experience,
                time_duration: ticks(row.cooldown_ends_at),
            })
            .collect();
        pawn::ClientReciveCraftInfoParams {
            new_craft_info: Some(rows),
        }
    }

    /// `Client_CraftSytemXp`: the experience of `kind` after it changed by `change`.
    pub fn profession_experience(&self, kind: CraftSytemType, change: i64) -> CraftCall {
        CraftCall::Experience(social::ClientCraftSytemXpParams {
            craft_type: Some(kind),
            new_xp: Some(change),
            current_xp: Some(self.professions.get(kind).map_or(0, |row| row.experience)),
        })
    }

    /// `Client_CraftTimeDurationChange`: when the cooldown of `kind` ends.
    pub fn profession_cooldown(&self, kind: CraftSytemType) -> CraftCall {
        let ends_at = self
            .professions
            .get(kind)
            .and_then(|row| row.cooldown_ends_at);
        CraftCall::Cooldown(social::ClientCraftTimeDurationChangeParams {
            craft_type: Some(kind),
            time_duration: Some(ticks(ends_at)),
        })
    }
}
