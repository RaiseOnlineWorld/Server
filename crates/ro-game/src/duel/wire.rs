//! The duel records the server writes (R-PROTO-6): each one a method of the [`Player`] it is sent to. The
//! order of the records is the instance's (`instance::duel`); the handlers of the client that dictate it
//! are in `docs/phase-7/re-duel.md`.

use glam::Vec3;
use ro_protocol::FString;
use ro_protocol::enums::{DualWinnerMode, PlayerContorllerMessage};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::{ObjectRef, Vector};
use ro_util::ItemId;

use super::DuelRefusal;
use crate::player::Player;
use crate::unit::PlayerId;

/// `State` of `ClinetPvPCommandModeStartUI`: what the stake window shows (`PvpDuel_C`, `Trade Decide UI`).
/// A plain byte (its parameter record names no enum), so the values are the client's five cases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum WindowState {
    /// The own stake is confirmed.
    OwnStake = 1,
    /// The other one's stake is confirmed.
    PartnerStake = 2,
    /// The own side is ready.
    OwnReady = 3,
    /// The other side is ready.
    PartnerReady = 4,
    /// Both stakes are confirmed: the two Ready buttons take the place of the confirm buttons.
    ReadyStep = 5,
}

/// `ItemId` of `ClinetCommandModePvpTradeOkey` while no item is staked (RE fbb9c637e,
/// `docs/phase-9/re-g11-market-loot-fishing-rpcs.md`: nothing staked is `0, 0`, a gold stake `0, gold`).
pub const NO_STAKE_ITEM: i32 = 0;

/// A duel record.
#[derive(Debug, Clone, PartialEq)]
pub enum DuelCall {
    /// `ClinetCommandModeIsAgree(TargetPlayer, PlayerName)`: the question.
    Asked(pc::ClinetCommandModeIsAgreeParams),
    /// `ClinetPvPCommandModeStartBeginUI(TargetPlayer)`: the stake window opens.
    Window(pc::ClinetPvPCommandModeStartBeginUiParams),
    /// `ClinetPvPCommandModeStartUI(State)`: a step of the window.
    State(pc::ClinetPvPCommandModeStartUiParams),
    /// `ClinetCommandModePvpTradeOkey(ItemId, TradeGold)`: the other one's confirmed stake, as the window
    /// shows it (`PvpDuel_C.DuelTargetPlayerInfo`).
    PartnerStake(pc::ClinetCommandModePvpTradeOkeyParams),
    /// `ClinetCommandModeCancel()`: the window closes.
    WindowClosed,
    /// `ClinetCommandModeStart(TargetPlayer, CombatLocation)`: the duel starts, the ring is drawn.
    Started(pc::ClinetCommandModeStartParams),
    /// `ClinetCommandStop()`: the duel is over, the ring fades.
    Stopped,
    /// `ClinetSendMessageType(TypeMessage, MessageClass)`: a refusal.
    Refused(pc::ClinetSendMessageTypeParams),
    /// `MulticatCommandModeStop(WinnerPlayer, LostPlayer, WinnerMode)` on the winner's pawn: the own pawn
    /// (`None`) or that of another player.
    Result(Option<PlayerId>, pawn::MulticatCommandModeStopParams),
}

impl DuelCall {
    /// The RPC's name, for logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Asked(_) => pc::ClinetCommandModeIsAgreeParams::NAME,
            Self::Window(_) => pc::ClinetPvPCommandModeStartBeginUiParams::NAME,
            Self::State(_) => pc::ClinetPvPCommandModeStartUiParams::NAME,
            Self::PartnerStake(_) => pc::ClinetCommandModePvpTradeOkeyParams::NAME,
            Self::WindowClosed => pc::ClinetCommandModeCancelParams::NAME,
            Self::Started(_) => pc::ClinetCommandModeStartParams::NAME,
            Self::Stopped => pc::ClinetCommandStopParams::NAME,
            Self::Refused(_) => pc::ClinetSendMessageTypeParams::NAME,
            Self::Result(..) => pawn::MulticatCommandModeStopParams::NAME,
        }
    }

    /// A step of the stake window.
    pub fn state(state: WindowState) -> Self {
        Self::State(pc::ClinetPvPCommandModeStartUiParams {
            // The enum is `repr(u8)`: the cast is its wire value.
            state: Some(state as u8),
        })
    }

    /// The other one's confirmed stake: the item number of its staked item ([`NO_STAKE_ITEM`] for none)
    /// and its gold.
    pub fn partner_stake(item: Option<ItemId>, gold: i64) -> Self {
        Self::PartnerStake(pc::ClinetCommandModePvpTradeOkeyParams {
            item_id: Some(item.map_or(NO_STAKE_ITEM, |item| item.0)),
            trade_gold: Some(gold),
        })
    }

    /// A refusal, with the client's own text for it.
    pub fn refused(why: DuelRefusal) -> Self {
        Self::Refused(pc::ClinetSendMessageTypeParams {
            type_message: Some(u8::from(PlayerContorllerMessage::DaulMode)),
            message_class: Some(u8::from(why)),
        })
    }

    /// The end told on the pawn of the winner; `lost` is `None` when the loser left the instance, its
    /// pawn gone with it (the client plays no effect for a player it cannot find).
    pub fn result(
        on: Option<PlayerId>,
        winner: ObjectRef,
        lost: Option<ObjectRef>,
        mode: DualWinnerMode,
    ) -> Self {
        Self::Result(
            on,
            pawn::MulticatCommandModeStopParams {
                winner_player: Some(winner),
                lost_player: lost,
                winner_mode: Some(mode),
            },
        )
    }

    /// The stake window against the player of `partner` (its pawn).
    pub fn window(partner: ObjectRef) -> Self {
        Self::Window(pc::ClinetPvPCommandModeStartBeginUiParams {
            target_player: Some(partner),
        })
    }

    /// The start against the player of `opponent` (its pawn) around `centre`.
    pub fn started(opponent: ObjectRef, centre: Vec3) -> Self {
        Self::Started(pc::ClinetCommandModeStartParams {
            target_player: Some(opponent),
            combat_location: Some(Vector {
                x: f64::from(centre.x),
                y: f64::from(centre.y),
                z: f64::from(centre.z),
            }),
        })
    }
}

impl Player {
    /// The question this player (its pawn `own`) puts to another one.
    pub fn duel_question(&self, own: ObjectRef) -> DuelCall {
        DuelCall::Asked(pc::ClinetCommandModeIsAgreeParams {
            target_player: Some(own),
            player_name: Some(FString::new(&self.name)),
        })
    }
}
