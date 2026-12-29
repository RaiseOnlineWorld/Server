//! The bank of the account (plan Phase 4 Task 8; K57, K132 Q2; spec 11.4): c2s `ServerBankaIslem(NPC,
//! Type, BankSlotIndex, TargetSlot, Amount)` and its answer s2c `SendClinetBankaIslem`, and the gold
//! ([`gold`]). A port of the official `ServerBankaIslem_Impl` (`0x1457B6A70`, read with Ghidra
//! 2026-12-20; `docs/phase-4/re-bank.md`).
//!
//! **One holder.** The bank is the 160-slot container [`Container::Bank`]; its rows belong to the
//! account (`game.inventory_slot` container 5, `game.account.bank_money`); that the account's
//! characters share it is `guessed` (K57). It is loaded with the character that enters and lives in
//! its [`Player`] (K171): no request reads the database. Two characters of one account never hold it
//! at once: World keeps one character of an account in the game and loads the next one only after the
//! last one's final save was committed, behind its item transactions. Should that ever fail, the
//! account's row lock and the conditional writes of the repository let one of them win.
//!
//! **Lock first, apply after the commit** (spec 11.4): every operation is an Exchange, the swap inside
//! the bank too, so no client and no later entry ever sees a bank the database does not hold. While one
//! waits the player is busy and the next request is refused.
//!
//! | `Type` | Carried out | Refusals, in the official order |
//! |---|---|---|
//! | 0 `BankaToInventory` | `Amount` pieces of the bank slot; a single item into the wished slot or the first empty one, a stack onto the stack of its kind or into the first empty slot | `Amount` < 1 ignored; an index outside: `bank_index`, `bag_index`; `Amount` above the stack: `count`; `item_not_found`; the weight, or no slot takes it: `too_heavy`; the wished slot's pieces and `Amount` above the maximum: `max_limit`; `inventory_full` |
//! | 1 `BankaToBanka` | the two bank slots change places | the same slot twice or two empty ones ignored; an index outside: `bank_index` |
//! | 2 `InventoryToBanka` | `Amount` pieces of the inventory slot `TargetSlot` into the wished bank slot, onto a stack of the kind, or where `slots.rs` finds a place | `Amount` < 1 ignored; an index outside: `bank_index`; an empty slot or an unknown item: `item_not_found`; a flag or a time limit the bank does not take: `bad_slot`; `count`; `bank_full` |
//!
//! Before any operation: a dead, stunned, gathering or selling player and an NPC that is no banker of
//! the level are ignored; beyond `udp.bank.range_cm` the answer is `far_npc`, while an exchange waits
//! for its commit `busy`; a balance above the gold cap on either side blocks the bank, as officially. The official handler also knows
//! a switch for the whole bank, which this server has not, and the punishment `PunishmentWarehouseBlock`: the instance
//! answers a punished player's operations and gold with the client's line about the punishment alone (Phase 6 Task 19,
//! `instance::inventory`; that nothing else is answered is `guessed`).
//!
//! **Splitting** happens here and nowhere else (the user, K132 Q2, K186): an `Amount` below the stack
//! splits it, and the pieces join a stack of their kind when the slot search finds one. Stacks that
//! differ in anything but their pieces never merge.
//!
//! A carried-out operation is answered with both slots as they are now; a refusal with its text (s2c
//! 0x27/0x15, the carrier is `guessed` like the bags') or with nothing. An index outside its array is
//! a client violation as well (R-SEC-3, R-PROTO-7).
//!
//! **Pending used items** (G-P3-144, K176): every operation is an item transaction of the slots it
//! names, so the instance carries the used-item decrements of those slots first
//! ([`super::consumed`]).
//!
//! **A timed item whose time passes in the bank** (K191) is deleted by the sweep of every container
//! ([`super::expiry`]), which reads the bank of the character that is in the game;
//! [`TxnNotice::Expired`] tells the client ([`Player::bank_item_gone`]).

pub mod gold;
mod moves;
pub(super) mod plan;
mod slots;

use std::time::Instant;

use ro_content::Content;
use ro_protocol::enums::EBankaServer;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{TcpMessage, facts};

pub use gold::{GoldMove, gold_request};
pub(crate) use plan::after as balance_after;

use super::request::{TxnAction, TxnError, TxnLimits, TxnRequest};
use super::txn::TxnId;
use super::wire::slot_info;
use super::{Container, SlotRef, TxnNotice};
use crate::effect::Effect;
use crate::instance::{InstancePlayer, InstanceView};
use crate::npc_interaction::{InteractionRefusal, NpcActorRef, NpcFunction, PlacedNpc, gate};
use crate::player::{Player, PlayerError};
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};

/// `ServerBankaIslem` as sent, without its NPC; an absent parameter is 0 (the engine does not send a
/// zero).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BankRequest {
    /// `Type`.
    pub operation: EBankaServer,
    /// `BankSlotIndex`.
    pub bank_slot: i32,
    /// `TargetSlot`.
    pub target_slot: i32,
    /// `Amount`.
    pub amount: i32,
}

impl BankRequest {
    /// The request of the decoded parameters.
    pub fn of(params: &pawn::ServerBankaIslemParams) -> Self {
        Self {
            operation: params
                .banka_server
                .unwrap_or(EBankaServer::BankaToInventory),
            bank_slot: params.bank_slot_index.unwrap_or(0),
            target_slot: params.target_slot.unwrap_or(0),
            amount: params.amount.unwrap_or(0),
        }
    }
}

/// A carried-out bank operation, for its `SendClinetBankaIslem` ([`TxnNotice::Bank`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BankNotice {
    /// The operation.
    pub operation: EBankaServer,
    /// The bank slot (the first one of a swap).
    pub bank: SlotRef,
    /// The inventory slot, or the second bank slot of a swap.
    pub other: SlotRef,
}

/// The move's own record of a carried-out bank operation ([`Player::bank_move_record`]).
#[derive(Debug, Clone, PartialEq)]
pub enum BankMoveRecord {
    /// `BankaToBankaMoveClinet(DropBankaSlot, slot, DropSlotInfo, SlotInfo)`: two bank slots changed places.
    BankToBank(Box<pawn::BankaToBankaMoveClinetParams>),
    /// `ClientBankaToInventory(BankItem, BankSlotIndex, InventoryItem, InventorySlotIndex)`: pieces moved
    /// between the bank and the inventory.
    BankAndBag(Box<pawn::ClientBankaToInventoryParams>),
}

/// Why a bank request is not carried out (module table).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refusal {
    /// Nothing is answered; the reason is logged.
    Silent(&'static str),
    /// The text is sent (s2c 0x27/0x15).
    Text(&'static str),
    /// The text is sent and the request is a client violation (an index outside its array).
    Malformed(&'static str),
    /// Nothing is answered; a client violation: no bank window sends it.
    Unexpected(&'static str),
}

/// The checks of every bank request before its own (module documentation): the player may act, stands
/// at a banker of the level, and no balance is above the gold cap.
fn admitted(
    who: &InstancePlayer,
    npc: &NpcActorRef,
    view: &InstanceView<'_>,
    now: Instant,
) -> Result<PlacedNpc, Refusal> {
    let player = &who.player;
    let mechanics = &view.content().mechanics;
    if player.unit.is_frozen(now) {
        return Err(Refusal::Silent("the player is stunned"));
    }
    let banker =
        gate(who, npc, NpcFunction::Bank, view, mechanics).map_err(|refusal| match refusal {
            InteractionRefusal::UnknownNpc | InteractionRefusal::WrongFunction { .. } => {
                Refusal::Unexpected("a bank request at no banker of the level")
            }
            InteractionRefusal::Dead => Refusal::Silent("the player is dead"),
            InteractionRefusal::Busy if player.has_pending_txn() => {
                Refusal::Text(facts::UDP_BANK_TEXT_BUSY)
            }
            InteractionRefusal::Busy => Refusal::Silent("the player is busy"),
            InteractionRefusal::OutOfRange { .. } => Refusal::Text(facts::UDP_BANK_TEXT_FAR_NPC),
        })?;
    let cap = mechanics.gold_carry_cap();
    if player.gold.0 > cap.0 || player.bank_money.0 > cap.0 {
        return Err(Refusal::Silent("a gold balance above the cap"));
    }
    Ok(banker)
}

/// Into the bank of Exile Island nothing goes (the official notice 20149).
fn may_deposit(view: &InstanceView<'_>) -> Result<(), Refusal> {
    if view.def().zone == crate::jail::JAIL_ZONE {
        Err(Refusal::Text(crate::jail::BANK_OUT_ONLY))
    } else {
        Ok(())
    }
}

/// `ServerBankaIslem` of the player `who` (arena id `id`) at `now`: read-only, the instance applies the
/// effects (R-ARCH-2).
pub fn bank_request(
    who: &InstancePlayer,
    id: PlayerId,
    params: &pawn::ServerBankaIslemParams,
    view: &InstanceView<'_>,
    now: Instant,
) -> Vec<Effect> {
    let player = &who.player;
    let content = view.content();
    let request = BankRequest::of(params);
    let npc = NpcActorRef(params.npc.clone().unwrap_or_else(|| ObjectRef::new(0)));
    let limits = TxnLimits::for_player(player, content.mechanics.gold_carry_cap());
    let planned = admitted(who, &npc, view, now)
        .and_then(|banker| match request.operation {
            EBankaServer::BankaToInventory => {
                moves::withdraw(player, &request, banker.npc, &content.items, &limits)
            }
            EBankaServer::BankaToBanka => moves::rearrange(player, &request, banker.npc),
            EBankaServer::InventoryToBanka => {
                may_deposit(view)?;
                moves::deposit(player, &request, banker.npc, &content.items)
            }
        })
        .and_then(|(action, notice)| planned(player, id, content, action, TxnNotice::Bank(notice)));
    match planned {
        Ok(effect) => vec![effect],
        Err(refusal) => refused(player, id, &request, refusal),
    }
}

/// Plans `action`. A refusal of the balances is normal play (the planner checks them), so is a slot a
/// pending exchange holds; any other is a server-side mismatch of the checks before it: logged.
fn planned(
    player: &Player,
    id: PlayerId,
    content: &Content,
    action: TxnAction,
    notice: TxnNotice,
) -> Result<Effect, Refusal> {
    let limits = TxnLimits::for_player(player, content.mechanics.gold_carry_cap());
    let request = TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action,
    };
    let txn = super::plan(
        &player.inventory,
        player.gold,
        &content.items,
        &limits,
        request,
    )
    .map_err(|error| match error {
        TxnError::SlotLocked(_) => Refusal::Text(facts::UDP_BANK_TEXT_BUSY),
        TxnError::NotEnoughGold | TxnError::GoldCap => {
            Refusal::Silent("a balance does not allow the gold move")
        }
        error => {
            tracing::error!(
                character_id = player.character.0,
                %error,
                "bank operation refused by the item core"
            );
            Refusal::Silent("the planner refused the operation")
        }
    })?;
    Ok(Effect::ItemTxnNoticed {
        player: id,
        txn,
        notice,
    })
}

fn violation(
    player: &Player,
    kind: ViolationKind,
    severity: Severity,
    detail: &'static str,
) -> Effect {
    Effect::Violation(Violation {
        kind,
        severity,
        context: ViolationContext {
            character: Some(player.character),
            opcode: None,
            detail,
        },
    })
}

fn refused(player: &Player, id: PlayerId, request: &BankRequest, refusal: Refusal) -> Vec<Effect> {
    tracing::debug!(
        character_id = player.character.0,
        ?request,
        ?refusal,
        "bank operation refused"
    );
    let (text, violated) = match refusal {
        Refusal::Silent(_) => (None, None),
        Refusal::Unexpected(detail) => (
            None,
            Some((ViolationKind::UnexpectedMessage, Severity::Low, detail)),
        ),
        Refusal::Text(text) => (Some(text), None),
        Refusal::Malformed(text) => (
            Some(text),
            Some((
                ViolationKind::MalformedPacket,
                Severity::Medium,
                "bank request names a slot outside its container",
            )),
        ),
    };
    let violated =
        violated.map(|(kind, severity, detail)| violation(player, kind, severity, detail));
    let text = text.map(|text| Effect::SendTcp {
        unit: UnitRef::Player(id),
        msg: TcpMessage::WriteLogFromServer(player.bag_refusal(text)),
    });
    violated.into_iter().chain(text).collect()
}

impl Player {
    /// `SendClinetBankaIslem`: the operation and its two slots as they are now (the client writes them
    /// into the arrays the operation names).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn bank_result(
        &self,
        notice: &BankNotice,
    ) -> Result<pawn::SendClinetBankaIslemParams, PlayerError> {
        Ok(pawn::SendClinetBankaIslemParams {
            banka_server: Some(notice.operation),
            bank_slot_index: Some(i32::from(notice.bank.index())),
            target_slot: Some(i32::from(notice.other.index())),
            bank_item: Some(slot_info(&self.slot_record(notice.bank)?)),
            target_item: Some(slot_info(&self.slot_record(notice.other)?)),
        })
    }

    /// The move's own record beside `SendClinetBankaIslem` (K403 (1); matrix-86 #31 and #33,
    /// `docs/phase-9/re-matrix86-modularplayer-31-45.md`): `BankaToBankaMoveClinet` for two bank slots that
    /// changed places, `ClientBankaToInventory` for pieces between the bank and the inventory. Both write the
    /// same two slots as `SendClinetBankaIslem` into the client's arrays, so the second write changes nothing
    /// the first did not. The official bank handler (`ServerBankaIslem_Impl`) answers with
    /// `SendClinetBankaIslem` alone; that this server sends both is `guessed` (K403: a record hard to catch
    /// in a recording is sent where its trigger is sensible).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn bank_move_record(&self, notice: &BankNotice) -> Result<BankMoveRecord, PlayerError> {
        let bank_slot = i32::from(notice.bank.index());
        let other_slot = i32::from(notice.other.index());
        let bank_item = slot_info(&self.slot_record(notice.bank)?);
        let other_item = slot_info(&self.slot_record(notice.other)?);
        Ok(match notice.operation {
            EBankaServer::BankaToBanka => {
                BankMoveRecord::BankToBank(Box::new(pawn::BankaToBankaMoveClinetParams {
                    drop_banka_slot: Some(bank_slot),
                    slot: Some(other_slot),
                    drop_slot_info: Some(bank_item),
                    slot_info: Some(other_item),
                }))
            }
            _ => BankMoveRecord::BankAndBag(Box::new(pawn::ClientBankaToInventoryParams {
                bank_item: Some(bank_item),
                bank_slot_index: Some(bank_slot),
                inventory_item: Some(other_item),
                inventory_slot_index: Some(other_slot),
            })),
        })
    }

    /// `SendClinetBankaIslem` for a bank slot whose item ceased to exist: a swap of the slot with
    /// itself, the one record that writes an empty slot into the client's bank
    /// (`UpdateInventoryBanka` writes filled slots only, `docs/phase-4/re-bank.md`).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] for a slot of another container, or when a value does not fit.
    pub fn bank_item_gone(
        &self,
        at: SlotRef,
    ) -> Result<pawn::SendClinetBankaIslemParams, PlayerError> {
        if at.container() != Container::Bank {
            return Err(PlayerError::OutOfRange("BankSlotIndex"));
        }
        self.bank_result(&BankNotice {
            operation: EBankaServer::BankaToBanka,
            bank: at,
            other: at,
        })
    }
}
