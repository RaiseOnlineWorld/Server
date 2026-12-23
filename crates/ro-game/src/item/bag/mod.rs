//! The bags (plan Phase 4 Task 7; G-P3-41, G-P3-42; spec §17 Phase 3 criterion 2, moved by K173
//! (2)): c2s `ServerBagProcess(Opr, SourceBagTab, SourceSlotIndex, TargetSlotIndex, Amount)` and its
//! answer s2c `ClinetBagProcess`. A port of the official `ServerBagProcess_Impl` (`0x1457B52A0`,
//! read with Ghidra 2026-12-19; `docs/phase-4/re-bags.md`), with one
//! rule of the user over it: a stack splits only at the bank.
//!
//! **The containers.** The bags are one 100-slot container ([`Container::Bag`], `BagsArray`,
//! `game.inventory_slot` container 4): the slot of tab `t` and slot `s` is `t * 25 + s`, tab 0 at
//! 0. Both indices of the request address the arrays directly: a bag side is that 0..99 index, an
//! inventory side the 0..31 index. A bag is an expansion item worn in an equipment slot: tab 0 and 1
//! are the two Bag Expansions of slots 19 and 20 (`COSP_BAG1`, `COSP_BAG2`), tab 2 the Material Bag
//! of slot 23 (`COSP_BAG3`, stackable items only), tab 3 the Crafted Bag of slot 36 (`COSP_BAG4`).
//!
//! | `Opr` | Carried out (one Rearrange through `item::txn`) | Refusals, in the official order |
//! |---|---|---|
//! | 0 `BagToBag` | [`TxnAction::Place`]: the two bag slots change places, whatever they hold (no tab or bag check, no merge, as official; K192) | an index outside the bags: ignored |
//! | 1 `BagtoToInv` | the whole stack of the bag slot into the empty inventory slot, or merged into the stack of its kind there; allowed out of a tab whose bag is gone | `Amount` < 1 ignored; an index outside: `index_not_correct`; an empty slot ignored; `item_not_found`; `Amount` above the stack: `amount_not_equal`; the weight, or no inventory slot takes it: `too_heavy`; onto an empty slot a stack the inventory holds already: `slot_error`; a filled target: `item_not_equal`, `only_empty_slot` (a single item) or `max_amount` |
//! | 2 `InvToBag` | the whole inventory stack into the empty bag slot of tab `SourceBagTab`, or merged into the stack of its kind there | the tab's bag missing or expired: ignored; `Amount` < 1 ignored; an index outside: `index_not_correct`; a target outside the tab or an empty or locked source: ignored; `item_not_found`; the material tab and an item that does not stack: `stackable_only`; `amount_not_equal`; onto an empty slot an item the tab holds already: `slot_error`; a filled target as operation 1 |
//! | 3 `BagItemInit` | [`TxnAction::Wear`]: the bag expansion of the inventory slot `SourceSlotIndex` into its equipment slot, expiring `Duration` hours later; a bag that has an expiry keeps it | an index outside: `invalid_item_slot`; not an expansion: `unknown_expansion`; its slots taken: `expansion_full` and the two others; an expired bag, or the equip fails: `bad_item` |
//! | 4 `BagItemRemove`, 5 `None` | nothing: the official handler has no branch for them | — |
//!
//! A request of a dead or busy player ([`Player::is_busy`]: gathering, a stall, a pending exchange;
//! the official handler returns at once while `m_bResHpType` is 3..=10) or with `SourceBagTab`
//! outside 0..=3 is ignored. A carried-out operation is answered with `ClinetBagProcess` naming the
//! two slots after it (the client writes them into its arrays, `ClinetBagProcess_Implementation`
//! `0x145780110`); a refusal gets no `ClinetBagProcess`: either nothing or the text named above,
//! sent as s2c 0x27/0x15 `write_log_from_server` (`ErrorMsg`, `Error`, no PvP reset, the `Item` log
//! group: the arguments the official handler passes with each text; the carrier is `guessed`,
//! `docs/phase-3/guessed-values.md`). An index outside its array is a client violation as well
//! (R-SEC-3), never trusted (R-PROTO-7).
//!
//! **Merging** (K186 as K192 amends it; official): between a bag and the inventory, in both
//! directions, a stack moved onto a stack of its kind joins it whole; a sum past the maximum is
//! refused with `max_amount` and moves nothing. Between two bag slots nothing merges. **What differs
//! never merges** ([`ItemInstance::stacks_with`]: flag, expiry, duration, rental time, runes,
//! test-shop mark): refused with `item_not_equal`. The official operation 2 compares the item, the flag and the expiry, its operation 1 the item alone, which
//! would let an expiring stack turn permanent (`guessed`, registered). A merge grows the target and
//! removes the source in one Rearrange: no new serial, no economy row.
//!
//! **No split** (the user, K132 Q2, K186: only at the bank): the official handler moves part of a
//! stack; here an `Amount` below the stack is refused with `amount_not_equal` (`guessed`,
//! registered).
//!
//! **A bag worn again** (`guessed`, registered): the official handler sets `now + Duration` hours on
//! every wear and `Duration` is never used up, so taking a bag off and wearing it again would renew
//! the rental without end. Until the official unequip is read, a bag that has an expiry keeps it and
//! an expired one is refused. A bag whose rental ends is deleted like every
//! expired item, without the contents of its tab ([`super::expiry`], K191).
//!
//! **Pending used items** (G-P3-144, K176): every operation is an item transaction of the slots it
//! names, so the instance carries the used-item decrements of both slots first
//! ([`super::consumed`]).
//!
//! **Item use from a bag** (G-P3-42): a cast's item is taken only from the inventory. The official
//! consume (`RobItemItemID`, `0x1457AECF0`, which `FlySkillConsume` and the cast landing call) scans
//! `InventoryArray` alone and no caller passes `BagsArray` (QB-1), so a potion in a bag is used by moving it to the inventory first; the c2s 0x19 gate and
//! landing read the inventory only ([`super::consume`]).

mod checks;
mod moves;
mod wear;

use jiff::Timestamp;
use ro_content::ItemTable;
use ro_protocol::enums::{
    ELogWindowTypeGroup, ENativeSystemMessageType, EPlayerStateMessageType, MmoBagInvOpr,
};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::WriteLogFromServer;
use ro_protocol::{TcpMessage, facts};

#[cfg(doc)]
use super::ItemInstance;
use super::request::{TxnAction, TxnError, TxnLimits, TxnRequest};
use super::txn::TxnId;
use super::wire::{ItemCall, slot_info};
use super::{Container, SlotRef, TxnNotice, plan};
use crate::effect::Effect;
use crate::player::{Player, PlayerError};
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use crate::zone::channel_info::fact_i32;

pub use checks::tab_open;
pub(in crate::item) use checks::{has_room, slot};

/// The highest bag tab (`udp.bag.last_tab`).
const LAST_TAB: i32 = fact_i32(facts::UDP_BAG_LAST_TAB);
/// `TargetSlotIndex` of a removal (`udp.bag.remove_target_slot`).
const NO_TARGET: i32 = fact_i32(facts::UDP_BAG_REMOVE_TARGET_SLOT);

/// `ServerBagProcess` as sent; an absent parameter is 0 (the engine does not send a zero).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BagRequest {
    /// The operation (`MMOBagInvOpr`).
    pub opr: MmoBagInvOpr,
    /// `SourceBagTab`.
    pub tab: i32,
    /// `SourceSlotIndex`.
    pub source: i32,
    /// `TargetSlotIndex`.
    pub target: i32,
    /// `Amount`.
    pub amount: i32,
}

impl BagRequest {
    /// The notice of this request carried out between `source_at` and `target_at`.
    fn notice(&self, source_at: SlotRef, target_at: SlotRef) -> BagNotice {
        BagNotice {
            opr: self.opr,
            tab: self.tab,
            source: self.source,
            target: self.target,
            source_at,
            target_at,
        }
    }

    /// The request of the decoded parameters.
    pub fn of(params: &pawn::ServerBagProcessParams) -> Self {
        Self {
            opr: params.opr.unwrap_or(MmoBagInvOpr::BagToBag),
            tab: params.source_bag_tab.unwrap_or(0),
            source: params.source_slot_index.unwrap_or(0),
            target: params.target_slot_index.unwrap_or(0),
            amount: params.amount.unwrap_or(0),
        }
    }
}

/// A carried-out bag operation, for its `ClinetBagProcess` ([`TxnNotice::Bag`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BagNotice {
    /// The operation.
    pub opr: MmoBagInvOpr,
    /// `SourceBagTab` as the request sent it.
    pub tab: i32,
    /// `SourceSlotIndex` as the request sent it.
    pub source: i32,
    /// `TargetSlotIndex` as answered: the request's, the equipment slot for operation 3.
    pub target: i32,
    /// The source slot.
    pub source_at: SlotRef,
    /// The target slot.
    pub target_at: SlotRef,
}

/// Why a bag request is not carried out (module table).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Refusal {
    /// Nothing is answered; `why` is logged.
    Silent(&'static str),
    /// The text is sent (s2c 0x27/0x15).
    Text(&'static str),
    /// The text is sent and the request is a client violation (an index outside its array).
    Malformed(&'static str),
}

/// What a bag request leads to.
pub(super) enum Outcome {
    /// One Rearrange.
    Txn(TxnAction, BagNotice),
    /// The answer at once, nothing changes (a swap of a slot with itself or of two empty slots).
    Unchanged(BagNotice),
}

/// `ServerBagProcess` of `player` (arena id `id`) at `now` (module documentation): read-only, the
/// instance applies the effects (R-ARCH-2).
pub fn bag_process(
    player: &Player,
    id: PlayerId,
    request: &BagRequest,
    items: &ItemTable,
    limits: &TxnLimits,
    now: Timestamp,
) -> Vec<Effect> {
    let outcome = if player.is_dead() || player.is_busy() {
        Err(Refusal::Silent("the player is dead or busy"))
    } else if !(0..=LAST_TAB).contains(&request.tab) {
        Err(Refusal::Silent("a bag tab outside the bags"))
    } else {
        match request.opr {
            MmoBagInvOpr::BagToBag => moves::bag_to_bag(player, request),
            MmoBagInvOpr::BagtoToInv => moves::bag_to_inventory(player, request, items, limits),
            MmoBagInvOpr::InvToBag => moves::inventory_to_bag(player, request, items, now),
            MmoBagInvOpr::BagItemInit => wear::wear_bag(player, request, now),
            MmoBagInvOpr::BagItemRemove | MmoBagInvOpr::None => Err(Refusal::Silent(
                "an operation the official handler has no branch for",
            )),
        }
    };
    match outcome {
        Ok(Outcome::Unchanged(notice)) => match player.bag_result(&notice) {
            Ok(params) => vec![Effect::SendItemRpc {
                player: id,
                call: ItemCall::BagProcess(Box::new(params)),
            }],
            Err(error) => {
                tracing::error!(character_id = player.character.0, %error, "bag answer not written");
                Vec::new()
            }
        },
        Ok(Outcome::Txn(action, notice)) => {
            planned(player, id, request, items, limits, action, notice)
        }
        Err(refusal) => refused(player, id, request, refusal),
    }
}

/// Plans the operation's Rearrange; a planner refusal of a slot a pending exchange holds is normal
/// play (the client cannot see the locks) and answered with nothing, any other is a server-side
/// mismatch of the checks above: logged, and for operation 3 the official `Bad Item #1`.
fn planned(
    player: &Player,
    id: PlayerId,
    request: &BagRequest,
    items: &ItemTable,
    limits: &TxnLimits,
    action: TxnAction,
    notice: BagNotice,
) -> Vec<Effect> {
    let planned = plan(
        &player.inventory,
        player.gold,
        items,
        limits,
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action,
        },
    );
    match planned {
        Ok(txn) => vec![Effect::ItemTxnNoticed {
            player: id,
            txn,
            notice: TxnNotice::Bag(notice),
        }],
        Err(TxnError::SlotLocked(_)) => refused(
            player,
            id,
            request,
            Refusal::Silent("a slot is locked by a pending exchange"),
        ),
        Err(error) => {
            tracing::debug!(character_id = player.character.0, %error, "bag operation not planned");
            let refusal = if request.opr == MmoBagInvOpr::BagItemInit {
                Refusal::Text(facts::UDP_BAG_TEXT_BAD_ITEM)
            } else {
                Refusal::Silent("the planner refused the operation")
            };
            refused(player, id, request, refusal)
        }
    }
}

fn refused(player: &Player, id: PlayerId, request: &BagRequest, refusal: Refusal) -> Vec<Effect> {
    tracing::debug!(
        character_id = player.character.0,
        operation = ?request.opr,
        tab = request.tab,
        source = request.source,
        target = request.target,
        amount = request.amount,
        ?refusal,
        "bag operation refused"
    );
    let mut out = Vec::new();
    let text = match refusal {
        Refusal::Silent(_) => return out,
        Refusal::Text(text) => text,
        Refusal::Malformed(text) => {
            out.push(Effect::Violation(Violation {
                kind: ViolationKind::MalformedPacket,
                severity: Severity::Medium,
                context: ViolationContext {
                    character: Some(player.character),
                    opcode: None,
                    detail: "bag request names a slot outside its container",
                },
            }));
            text
        }
    };
    out.push(Effect::SendTcp {
        unit: UnitRef::Player(id),
        msg: TcpMessage::WriteLogFromServer(player.bag_refusal(text)),
    });
    out
}

impl Player {
    /// `ClinetBagProcess`: the operation's four addressing values and its two slots as they are
    /// now (the client writes them into the arrays the operation names). An emptied slot has the number
    /// -1, but operation 3 names the inventory slot the bag left (both observed, official recording
    /// 2026-12-22: 14 of operation 2, 1 of operation 3).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn bag_result(
        &self,
        notice: &BagNotice,
    ) -> Result<pawn::ClinetBagProcessParams, PlayerError> {
        let mut source = slot_info(&self.slot_record(notice.source_at)?);
        if notice.opr == MmoBagInvOpr::BagItemInit {
            source.slot_number = notice.source;
        }
        Ok(pawn::ClinetBagProcessParams {
            opr: Some(notice.opr),
            source_bag_tab: Some(notice.tab),
            source_slot_index: Some(notice.source),
            target_slot_index: Some(notice.target),
            source_slot_info: Some(source),
            target_slot_info: Some(slot_info(&self.slot_record(notice.target_at)?)),
        })
    }

    /// `ClinetBagProcess` with operation 4 `BagItemRemove` for a bag slot whose item ceased to exist:
    /// the client clears that one slot and redraws its tab, only when the target is -1
    /// (`ClinetBagProcess_Implementation` `0x145780110`).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] for a slot of another container, or when a value does not fit.
    pub fn bag_item_gone(&self, at: SlotRef) -> Result<pawn::ClinetBagProcessParams, PlayerError> {
        if at.container() != Container::Bag {
            return Err(PlayerError::OutOfRange("SourceSlotIndex"));
        }
        let index = i32::from(at.index());
        let gone = slot_info(&self.slot_record(at)?);
        Ok(pawn::ClinetBagProcessParams {
            opr: Some(MmoBagInvOpr::BagItemRemove),
            source_bag_tab: index.checked_div(moves::TAB_SLOTS),
            source_slot_index: Some(index),
            target_slot_index: Some(NO_TARGET),
            source_slot_info: Some(gone.clone()),
            target_slot_info: Some(gone),
        })
    }

    /// s2c 0x27/0x15 `write_log_from_server` with a bag refusal's text (module documentation).
    pub fn bag_refusal(&self, text: &str) -> WriteLogFromServer {
        WriteLogFromServer {
            message_type: EPlayerStateMessageType::ErrorMsg,
            log_text: text.into(),
            system_message_type: u8::from(ENativeSystemMessageType::Error),
            reset_pvp: false,
            log_window_type_group: u8::from(ELogWindowTypeGroup::Item),
        }
    }
}

/// `RobBagExpansionSlots`: logged at `debug`, nothing changes. Its only caller found is the GM panel's
/// own page, a tool of phase 8 (K210 (5)).
pub fn bag_expansion(player: &Player, index: i32) {
    tracing::debug!(
        character_id = player.character.0,
        bag_index = index,
        "bag expansion removal not served: a GM tool of phase 8"
    );
}
