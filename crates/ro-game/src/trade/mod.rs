//! Trade between two players ("Exchange", plan Phase 4 Task 10; `docs/phase-4/re-player-trade.md`).
//!
//! **The flow.** A player asks another one (`SendServerTradeTarget`); the other one is asked
//! (`TradeKabulPencere`) and accepts (`ServerTradeAgree`), after which both windows open
//! (`ExchangeAgreeTradeClinetSend`). Each one offers items of its inventory (`ServerTradeItem`, answered with
//! `ClinetTradeItemSuccesOwner` and `ClinetTradeItemSuccesTarget`) and gold (`ServerTradeGold`, answered with
//! `TradeRecvGoldChangeSuccesClinet`), then confirms (`ServerTradeDecide`, answered with
//! `ExchangeDecideClinetSend`). When both confirmed the same offers, one Exchange of both sides is written in
//! one database transaction, and both hear the result (`ClinetTradeItemlerVerildi`). A cancel of the open
//! window gives everything back (`ClinetTradeItemlerVerildi` with `IsBack`); a request that ends before the
//! window opened is told with `ExchangeCancelClinetSend(3)`.
//!
//! **Nothing is written before the final confirmation.** The offers live in memory ([`Offer`]): an offered
//! slot is held in the inventory (no move, use, sale, wear, bank, upgrade or protection touches it, and it
//! is not offered twice), the offered gold is held back from every other payment.
//!
//! **A confirmation names the offers it saw.** An offer only grows (the client has no request that takes
//! one back, `ServerTradeItem_Impl`). A change takes both confirmations back and opens both windows again
//! with the offers as they are; a confirmation counts only once the client has received every trade record
//! sent to it, so nobody confirms other offers than those shown ([`crate::zone::udp_join`]).
//!
//! **The event windows** (K398 (4)): the same machine opens the stake windows of the 1vs1 PvP, the clan
//! PvP and the party-versus fight ([`event`]).
//!
//! The parts: the offers ([`offer`]), the requests and their records ([`wire`]), the event windows
//! ([`event`]); the instance keeps the trades and runs them (`instance::trade`).

pub mod event;
pub mod offer;
pub mod wire;

use ro_protocol::enums::ETradeType;
use ro_protocol::ue::ObjectRef;

pub use offer::{Offer, OfferSlot, Refusal, may_not_be_traded};

/// A trade request of a client (the pawn's RPCs), its parameters decoded. An absent parameter is 0 (the
/// engine does not send a zero).
#[derive(Debug, Clone, PartialEq)]
pub enum TradeRpc {
    /// `SendServerTradeTarget(TradeTargetPlayer, TradeType)`: ask a player.
    Request {
        /// The pawn of the player asked.
        target: Option<ObjectRef>,
        /// The kind of trade: `Normal`, or the event windows `PvP`, `Clan` and `Party` (K398 (4),
        /// [`event`]).
        kind: ETradeType,
    },
    /// `ServerTradeAgree(TradeType)`: the player asked accepts.
    Agree {
        /// The kind of trade.
        kind: ETradeType,
    },
    /// `ServerTradeDecide(TradeType, PlayersCount)`: the player confirms the offers it sees.
    Decide {
        /// The kind of trade.
        kind: ETradeType,
    },
    /// `ServerTradeReady(TradeType)`: the Ready button of an event window (K398 (4), [`event`]).
    Ready {
        /// The kind of trade.
        kind: ETradeType,
    },
    /// `ServerTradeItem(slot, Count)`: `Count` pieces of the inventory slot `slot` are offered.
    Item {
        /// The inventory slot as sent.
        slot: i32,
        /// The pieces as sent.
        count: i32,
    },
    /// `ServerTradeGold(newExchangeGold)`: this much gold more is offered.
    Gold {
        /// The gold as sent.
        amount: u64,
    },
    /// `ServerTradeCancel()`: the window is closed.
    Cancel,
    /// `ServerTradeCancelWait()`: the question is turned down (or the asker gives up).
    CancelWait,
    /// `SendServerTradeBLock(isTradeBlock)`: the player's option that refuses every request.
    Block {
        /// Requests are refused.
        blocked: bool,
    },
}
