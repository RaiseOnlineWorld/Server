//! The inventory requests of a client (plan Phase 3 Task 19), decoded once where they arrive
//! (`zone::tcp_session::inbound`, `zone::udp_join`) and turned into effects here. Every handler
//! reads the player and plans (R-ARCH-2); the instance applies what it returns. Nothing the client
//! sends is trusted (R-PROTO-7): an index outside the inventory is a violation (R-SEC-3), a request
//! the planner refuses changes nothing and gets the request's refusal. A move, a destruction and a sort of a
//! dead player or a stall keeper get it too ([`Player::may_arrange_items`]).
//!
//! | Request | Effect | Answer |
//! |---|---|---|
//! | c2s 0x30 `server_move_inventory_stack(new, old)` | Rearrange `Move` (move or swap; the request carries no count, so it never splits); a merge onto a stack of its kind is refused with a violation (Low): Rise merges and splits stacks only at the bank (the user, 2026-12-15; `guessed`) | [`TxnNotice::Move`]; a refused move or merge s2c 0x30/0x00 (RE-24: the client moved nothing yet) |
//! | `DestroyInventoryStack(slot)` | Rearrange `Destroy` (D-1: no economy row), traced like `AddDeleteItemLogCPP` | [`TxnNotice::Destroy`]; a protected item is kept and a chat line says so (K193 (1)) |
//! | `InventorySortServer()` | Rearrange `Sort` ([`super::layout`]) | [`TxnNotice::Sort`]; a sorted inventory is answered at once |
//! | `InventoryYenileServer()` | none | `UpdateInventory` (the whole inventory), then s2c 0x30/0x00 (`guessed`) |
//! | `AddDeleteItemLogCPP(…)` | none: decoded and logged at `debug` | none |
//! | `Server_ClearMyInventoryRequest()` | a full GM: Rearrange `Clear`; anyone else: a violation | [`TxnNotice::Clear`] |
//! | `ServerBagProcess` | Rearrange `Place` or `Wear` ([`super::bag`], Phase 4 Task 7) | `ClinetBagProcess`, or a refusal text (s2c 0x27/0x15) or nothing |
//! | `Server_ProtectItem`, `Server_CrossExchange`, `ServerChangeItem_v2`, `Server_RecoverItem` | an Exchange each ([`super::service`], Phase 4 Task 11c) | there |
//! | `Server_CanAwakeLevelChange`, `Server_UpgradeAwakeLevel` | none, or an Exchange ([`crate::awake`], Phase 4 Task 27) | there |
//! | `NativeServerPlayerSkillQuest` | an Exchange ([`crate::quest::skill`], Phase 5 Task 16) | there |
//! | `ServerKostumRuneItem` | an Exchange ([`super::service::costume_rune`], Phase 4 Task 35) | there |
//! | `Server_UserItemShowWithRegion` | none ([`super::link`], Phase 4 Task 35) | s2c 0x27/0x29 to the channel's players |
//! | `Server_CraftingStart`, `Server_CraftingCancel`, `Server_RunCraftingExchange`, `Server_CraftingXPManupulation`, `Server_RunDismantle`, `Server_PossesFishSlot`, `Server_PossesObject` | none, or an Exchange ([`crate::craft`], Phase 4 Task 32) | there |
//! | `RobBagExpansionSlots` | none ([`super::bag`]: a GM tool of phase 8) | none |
//! | `ServerPlayerAnimalExchange(itemslot, ItemNum)` | an Exchange that uses one piece up and carries the entry ([`crate::animal`], Phase 4 Task 13) | [`TxnNotice::Registered`] (the records of [`TxnNotice::Rob`]), then the entry (`ClientUpdateAnimal`); a refusal: nothing |
//! | c2s 0x12 `stat_pair_weight_report` | none: compared with the server's weights, a mismatch logged at `debug`, never trusted | none |

use ro_content::ItemTable;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{EItemDeleteOperationType, EItemDeleteType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tcp::{ServerMoveInventoryStack, StatPairWeightReport};

use super::notice::TxnNotice;
use super::request::{TxnAction, TxnError, TxnLimits, TxnRequest};
use super::service::ServiceRpc;
use super::txn::{ItemOp, ItemTxn, TxnId};
use super::wire::ItemCall;
use super::{Container, ItemInstance, SlotRef, plan};
use crate::effect::Effect;
use crate::gm::is_full_gm;
use crate::player::Player;
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};

/// An inventory request of a client's UDP RPCs, its parameters checked for their types.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemRpc {
    /// `DestroyInventoryStack(slot)` (an absent parameter is 0, the engine's send rule).
    Destroy {
        /// The inventory slot as sent.
        slot: i32,
    },
    /// `InventorySortServer()`.
    Sort,
    /// `InventoryYenileServer()`.
    Refresh,
    /// `AddDeleteItemLogCPP(SlotIndex, ItemSlotInfo, ItemSlotInfoNew, DeleteType,
    /// DeleteOperationType)`: the client's own deletion log line.
    DeleteLog(Box<pawn::AddDeleteItemLogCppParams>),
    /// `ServerBagProcess(Opr, SourceBagTab, SourceSlotIndex, TargetSlotIndex, Amount)`.
    Bag(pawn::ServerBagProcessParams),
    /// `ServerBankaIslem(NPC, Type, BankSlotIndex, TargetSlot, Amount)` (Phase 4 Task 8,
    /// [`super::bank`]).
    Bank(pawn::ServerBankaIslemParams),
    /// `BankaGoldIslemServer(bType, newGold, pTargetNpc)` (Phase 4 Task 8, [`super::bank::gold`]).
    BankGold(pawn::BankaGoldIslemServerParams),
    /// A request of the item services (Phase 4 Task 11c, [`super::service`]).
    Service(ServiceRpc),
    /// `Server_UserItemShowWithRegion(…)` on the controller's `SocialSystemComponent` (Phase 4 Task 35,
    /// [`super::link`]).
    ShowItem(Box<social::ServerUserItemShowWithRegionParams>),
    /// `ReportPMChat(TargetUserName, LogTitle, LogBody)` on the same component (Phase 6 Task 19,
    /// [`crate::moderation::report`]).
    ReportChat(Box<social::ReportPmChatParams>),
    /// `Server_JoinChannelID(ChannelType, ChannelId)` on the same component (Phase 6 Task 5): a chat
    /// channel, not a zone channel. An absent parameter is 0.
    JoinChannel {
        /// The channel type as sent.
        kind: u8,
        /// The channel as sent.
        channel: i32,
    },
    /// `Server_ClearMyInventoryRequest()` on the controller's `SocialSystemComponent`.
    ClearMyInventory,
    /// `ServerSendWebShop(ID, WebShop, CrcWebShop)`: a waiting web shop order sent into the game
    /// (Phase 4 Task 28, [`crate::cash_shop`]).
    WebShop(pc::ServerSendWebShopParams),
    /// `ServerPlayerAnimalExchange(itemslot, ItemNum)` on the controller (Phase 4 Task 13,
    /// [`crate::animal`]): the registration of a mount or pet item. An absent parameter is 0.
    AnimalExchange {
        /// The inventory slot as sent.
        slot: u8,
        /// The item number as sent.
        item: i32,
    },
    /// `EquipItemRepair(equipSlotIndex, NPC)` (Phase 3 Task 22): served once the NPC passes the NPC
    /// interaction gate (`equipment::repair_request`).
    EquipRepair {
        /// The equipment slot as sent (`None`: the parameter was absent, slot 0).
        slot: Option<ro_protocol::enums::EquipmentType>,
        /// The NPC as the client names it (checked by the NPC interaction gate).
        npc: ro_protocol::ue::ObjectRef,
    },
    /// `InventoryRepair(SlotIndex, NPC)` (Phase 3 Task 22): as [`Self::EquipRepair`].
    InventoryRepair {
        /// The inventory slot as sent.
        slot: i32,
        /// The NPC as the client names it (checked by the NPC interaction gate).
        npc: ro_protocol::ue::ObjectRef,
    },
}

/// The pawn RPCs of [`ItemRpc`] by class and name, for the UDP session's call decoder: `Some`
/// with the variant's builder when `name` of `class` is one of them.
pub(crate) fn rpc_name(class: &str, name: &str) -> Option<ItemRpcName> {
    Some(match (class, name) {
        (pawn::DestroyInventoryStackParams::CLASS, pawn::DestroyInventoryStackParams::NAME) => {
            ItemRpcName::Destroy
        }
        (pawn::InventorySortServerParams::CLASS, pawn::InventorySortServerParams::NAME) => {
            ItemRpcName::Sort
        }
        (pawn::InventoryYenileServerParams::CLASS, pawn::InventoryYenileServerParams::NAME) => {
            ItemRpcName::Refresh
        }
        (pawn::AddDeleteItemLogCppParams::CLASS, pawn::AddDeleteItemLogCppParams::NAME) => {
            ItemRpcName::DeleteLog
        }
        (pawn::ServerBagProcessParams::CLASS, pawn::ServerBagProcessParams::NAME) => {
            ItemRpcName::Bag
        }
        (pawn::ServerBankaIslemParams::CLASS, pawn::ServerBankaIslemParams::NAME) => {
            ItemRpcName::Bank
        }
        (pawn::BankaGoldIslemServerParams::CLASS, pawn::BankaGoldIslemServerParams::NAME) => {
            ItemRpcName::BankGold
        }
        (pc::ServerProtectItemParams::CLASS, pc::ServerProtectItemParams::NAME) => {
            ItemRpcName::Protect
        }
        (pc::ServerRecoverItemParams::CLASS, pc::ServerRecoverItemParams::NAME) => {
            ItemRpcName::Recover
        }
        (social::ServerCrossExchangeParams::CLASS, social::ServerCrossExchangeParams::NAME) => {
            ItemRpcName::CrossExchange
        }
        (social::ServerCraftingStartParams::CLASS, social::ServerCraftingStartParams::NAME) => {
            ItemRpcName::CraftingStart
        }
        (social::ServerCraftingCancelParams::CLASS, social::ServerCraftingCancelParams::NAME) => {
            ItemRpcName::CraftingCancel
        }
        (
            social::ServerRunCraftingExchangeParams::CLASS,
            social::ServerRunCraftingExchangeParams::NAME,
        ) => ItemRpcName::CraftExchange,
        (
            social::ServerCraftingXpManupulationParams::CLASS,
            social::ServerCraftingXpManupulationParams::NAME,
        ) => ItemRpcName::CraftExperience,
        (social::ServerRunDismantleParams::CLASS, social::ServerRunDismantleParams::NAME) => {
            ItemRpcName::Dismantle
        }
        (social::ServerPossesFishSlotParams::CLASS, social::ServerPossesFishSlotParams::NAME) => {
            ItemRpcName::FishSlot
        }
        (social::ServerPossesObjectParams::CLASS, social::ServerPossesObjectParams::NAME) => {
            ItemRpcName::GatherObject
        }
        (pawn::ServerChangeItemV2Params::CLASS, pawn::ServerChangeItemV2Params::NAME) => {
            ItemRpcName::Combine
        }
        (pc::ServerKostumRuneItemParams::CLASS, pc::ServerKostumRuneItemParams::NAME) => {
            ItemRpcName::CostumeRune
        }
        (
            social::ServerUserItemShowWithRegionParams::CLASS,
            social::ServerUserItemShowWithRegionParams::NAME,
        ) => ItemRpcName::ShowItem,
        (social::ReportPmChatParams::CLASS, social::ReportPmChatParams::NAME) => {
            ItemRpcName::ReportChat
        }
        (social::ServerJoinChannelIdParams::CLASS, social::ServerJoinChannelIdParams::NAME) => {
            ItemRpcName::JoinChannel
        }
        (pc::ServerCanAwakeLevelChangeParams::CLASS, pc::ServerCanAwakeLevelChangeParams::NAME) => {
            ItemRpcName::AwakeWindow
        }
        (pc::ServerUpgradeAwakeLevelParams::CLASS, pc::ServerUpgradeAwakeLevelParams::NAME) => {
            ItemRpcName::AwakeUpgrade
        }
        (
            pc::NativeServerPlayerSkillQuestParams::CLASS,
            pc::NativeServerPlayerSkillQuestParams::NAME,
        ) => ItemRpcName::OpenSkill,
        (
            social::ServerCharacterNameChangeRequestParams::CLASS,
            social::ServerCharacterNameChangeRequestParams::NAME,
        ) => ItemRpcName::NameChange,
        (
            social::ServerCharacterNationChangeRequestParams::CLASS,
            social::ServerCharacterNationChangeRequestParams::NAME,
        ) => ItemRpcName::NationChange,
        (
            social::ServerCharacterRaceChangeRequestParams::CLASS,
            social::ServerCharacterRaceChangeRequestParams::NAME,
        ) => ItemRpcName::RaceChange,
        (social::JobChangeRequestParams::CLASS, social::JobChangeRequestParams::NAME) => {
            ItemRpcName::JobButton
        }
        (
            social::ServerCharacterJobChangeRequestParams::CLASS,
            social::ServerCharacterJobChangeRequestParams::NAME,
        ) => ItemRpcName::JobChange,
        (
            social::ServerCharacterSkillTransferRequestParams::CLASS,
            social::ServerCharacterSkillTransferRequestParams::NAME,
        ) => ItemRpcName::SkillTransfer,
        (social::ServerBuyBattlePointsParams::CLASS, social::ServerBuyBattlePointsParams::NAME) => {
            ItemRpcName::BattlePoints
        }
        (
            social::ServerReloadPremiumFromDbParams::CLASS,
            social::ServerReloadPremiumFromDbParams::NAME,
        ) => ItemRpcName::PremiumReload,
        (
            pc::ServerExchangePremiumCouponParams::CLASS,
            pc::ServerExchangePremiumCouponParams::NAME,
        ) => ItemRpcName::PremiumCoupon,
        (
            social::ServerClearMyInventoryRequestParams::CLASS,
            social::ServerClearMyInventoryRequestParams::NAME,
        ) => ItemRpcName::ClearMyInventory,
        (pawn::EquipItemRepairParams::CLASS, pawn::EquipItemRepairParams::NAME) => {
            ItemRpcName::EquipRepair
        }
        (pawn::InventoryRepairParams::CLASS, pawn::InventoryRepairParams::NAME) => {
            ItemRpcName::InventoryRepair
        }
        (pc::ServerSendWebShopParams::CLASS, pc::ServerSendWebShopParams::NAME) => {
            ItemRpcName::WebShop
        }
        (
            pc::ServerPlayerAnimalExchangeParams::CLASS,
            pc::ServerPlayerAnimalExchangeParams::NAME,
        ) => ItemRpcName::AnimalExchange,
        _ => return None,
    })
}

/// Which [`ItemRpc`] a call is, before its parameters are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ItemRpcName {
    Destroy,
    Sort,
    Refresh,
    DeleteLog,
    Bag,
    Bank,
    BankGold,
    Protect,
    Recover,
    CrossExchange,
    Combine,
    CostumeRune,
    ReportChat,
    ShowItem,
    JoinChannel,
    AwakeWindow,
    AwakeUpgrade,
    OpenSkill,
    NameChange,
    NationChange,
    RaceChange,
    JobButton,
    JobChange,
    SkillTransfer,
    BattlePoints,
    PremiumReload,
    PremiumCoupon,
    CraftingStart,
    CraftingCancel,
    CraftExchange,
    CraftExperience,
    Dismantle,
    FishSlot,
    GatherObject,
    ClearMyInventory,
    EquipRepair,
    InventoryRepair,
    WebShop,
    AnimalExchange,
}

/// The inventory slot of a wire index; `None` outside the inventory.
fn inventory_slot(index: i32) -> Option<SlotRef> {
    u16::try_from(index)
        .ok()
        .and_then(|index| SlotRef::new(Container::Inventory, index))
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

fn request(player: &Player, action: TxnAction) -> TxnRequest {
    TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action,
    }
}

/// A planner refusal of a client request. A slot a pending exchange holds is normal play (the
/// client cannot see the server's locks: a request pressed while its own purchase or sale is
/// pending), so it is answered without a violation; any other refusal is one a client that follows
/// its own view never sends, so it is recorded (R-SEC-3, Low: a stale view after a lag is possible).
fn refused(player: &Player, error: TxnError, detail: &'static str, out: &mut Vec<Effect>) {
    tracing::debug!(
        character_id = player.character.0,
        %error,
        "inventory request refused"
    );
    // The client offers to delete a protected item like any other (Q-UP-5).
    if matches!(error, TxnError::SlotLocked(_) | TxnError::Protected) {
        return;
    }
    out.push(violation(
        player,
        ViolationKind::UnexpectedMessage,
        Severity::Low,
        detail,
    ));
}

/// c2s 0x30: the move of the inventory slot `old_slot_index` to `new_slot_index`. A refused one is
/// answered with the bare refresh s2c 0x30/0x00 (Phase 4 Task 23, RE-24: the client waits for the
/// answer and has nothing to revert; that the official server answers at all is guessed).
pub fn move_request(
    player: &Player,
    id: PlayerId,
    request_msg: &ServerMoveInventoryStack,
    items: &ItemTable,
    limits: &TxnLimits,
) -> Vec<Effect> {
    let mut out = Vec::new();
    let failed = Effect::SendTcp {
        unit: UnitRef::Player(id),
        msg: TcpMessage::InventoryRefresh(player.inventory_refresh()),
    };
    if !player.may_arrange_items() {
        tracing::debug!(
            character_id = player.character.0,
            "inventory move of a dead player or a stall keeper refused"
        );
        out.push(failed);
        return out;
    }
    let (Some(new), Some(old)) = (
        inventory_slot(request_msg.new_slot_index),
        inventory_slot(request_msg.old_slot_index),
    ) else {
        out.push(Effect::Violation(Violation {
            kind: ViolationKind::MalformedPacket,
            severity: Severity::Medium,
            context: ViolationContext {
                character: Some(player.character),
                opcode: Some(ServerMoveInventoryStack::OPCODE),
                detail: "inventory move names a slot outside the inventory",
            },
        }));
        out.push(failed);
        return out;
    };
    match plan(
        &player.inventory,
        player.gold,
        items,
        limits,
        request(player, TxnAction::Move { from: old, to: new }),
    ) {
        // The user (2026-12-15, E2E-A): Rise merges and splits stacks only at the bank, on a
        // deposit or a withdrawal (`guessed`). The client changes nothing before the answer
        // (RE-24: the drop only sends c2s 0x30; `MoveInventoryStackFunc` has no caller), so the
        // refusal is answered like any refused move and recorded (R-SEC-3, Low).
        Ok(txn) if merges(&txn) => {
            tracing::debug!(
                character_id = player.character.0,
                "inventory merge refused: stacks merge only at the bank"
            );
            out.push(Effect::Violation(Violation {
                kind: ViolationKind::UnexpectedMessage,
                severity: Severity::Low,
                context: ViolationContext {
                    character: Some(player.character),
                    opcode: Some(ServerMoveInventoryStack::OPCODE),
                    detail: "inventory merge: stacks merge only at the bank",
                },
            }));
            out.push(failed);
        }
        Ok(txn) => out.push(Effect::ItemTxnNoticed {
            player: id,
            txn,
            notice: TxnNotice::Move { new, old },
        }),
        Err(error) => {
            refused(player, error, "inventory move refused", &mut out);
            out.push(failed);
        }
    }
    out
}

/// Whether the planned move `txn` merges stacks: anything but a plain move or a swap.
fn merges(txn: &ItemTxn) -> bool {
    txn.ops()
        .iter()
        .any(|op| !matches!(op, ItemOp::Move { .. } | ItemOp::Swap { .. }))
}

/// The chat line of a protected item that is to be deleted or opened (our own text, `guessed`).
pub(crate) const PROTECTED_TEXT: &str = "This item is protected. Remove the protection first.";

/// `DestroyInventoryStack(slot)`.
pub fn destroy_request(
    player: &Player,
    id: PlayerId,
    slot: i32,
    items: &ItemTable,
    limits: &TxnLimits,
) -> Vec<Effect> {
    let mut out = Vec::new();
    let Some(at) = inventory_slot(slot) else {
        out.push(violation(
            player,
            ViolationKind::MalformedPacket,
            Severity::Medium,
            "inventory destroy names a slot outside the inventory",
        ));
        return out;
    };
    let answer = |success| Effect::SendItemRpc {
        player: id,
        call: ItemCall::DestroyResult(player.destroy_result(at, success)),
    };
    if !player.may_arrange_items() {
        tracing::debug!(
            character_id = player.character.0,
            "inventory destroy of a dead player or a stall keeper refused"
        );
        out.push(answer(false));
        return out;
    }
    let item = player.inventory.get(at).copied();
    let planned = plan(
        &player.inventory,
        player.gold,
        items,
        limits,
        request(player, TxnAction::Destroy { at }),
    );
    match (planned, item) {
        (Ok(txn), Some(item)) => out.push(Effect::ItemTxnNoticed {
            player: id,
            txn: keep_thrown(txn, &item, items),
            notice: TxnNotice::Destroy { at, item },
        }),
        (Ok(_), None) => out.push(answer(false)),
        (Err(error), _) => {
            refused(player, error, "inventory destroy refused", &mut out);
            out.push(answer(false));
            if error == TxnError::Protected {
                out.push(Effect::SendTcp {
                    unit: UnitRef::Player(id),
                    msg: TcpMessage::WriteLogFromServer(player.bag_refusal(PROTECTED_TEXT)),
                });
            }
        }
    }
    out
}

/// The deletion `txn` of `item`, which also keeps the item for the item recovery in the same transaction
/// (K412 (1), [`crate::item_recovery::thrown`]); a stackable item is never kept (official forum F 31073).
fn keep_thrown(txn: ItemTxn, item: &ItemInstance, items: &ItemTable) -> ItemTxn {
    match items
        .get(item.item)
        .and_then(|def| crate::item_recovery::thrown(item, def))
    {
        Some(kept) => txn.with_recovery(ro_db::RecoveryWrite::Keep(vec![kept])),
        None => txn,
    }
}

/// `InventorySortServer()`.
pub fn sort_request(
    player: &Player,
    id: PlayerId,
    items: &ItemTable,
    limits: &TxnLimits,
) -> Vec<Effect> {
    let mut out = Vec::new();
    let unchanged = |player: &Player| match player.sort_result() {
        Ok(params) => Some(Effect::SendItemRpc {
            player: id,
            call: ItemCall::SortResult(params),
        }),
        Err(error) => {
            tracing::error!(character_id = player.character.0, %error, "sort answer not written");
            None
        }
    };
    if !player.may_arrange_items() {
        tracing::debug!(
            character_id = player.character.0,
            "inventory sort of a dead player or a stall keeper refused"
        );
        out.extend(unchanged(player));
        return out;
    }
    match plan(
        &player.inventory,
        player.gold,
        items,
        limits,
        request(
            player,
            TxnAction::Sort {
                container: Container::Inventory,
            },
        ),
    ) {
        // Sorted already: nothing to write, the answer shows the layout as it is.
        Ok(txn) if txn.ops().is_empty() => out.extend(unchanged(player)),
        Ok(txn) => out.push(Effect::ItemTxnNoticed {
            player: id,
            txn,
            notice: TxnNotice::Sort,
        }),
        Err(error) => {
            refused(player, error, "inventory sort refused", &mut out);
            out.extend(unchanged(player));
        }
    }
    out
}

/// `InventoryYenileServer()`: the whole inventory again, then the client's redraw.
pub fn refresh_request(player: &Player, id: PlayerId) -> Vec<Effect> {
    match player.update_inventory() {
        Ok(params) => vec![
            Effect::SendItemRpc {
                player: id,
                call: ItemCall::UpdateInventory(params),
            },
            Effect::SendTcp {
                unit: UnitRef::Player(id),
                msg: TcpMessage::InventoryRefresh(player.inventory_refresh()),
            },
        ],
        Err(error) => {
            tracing::error!(character_id = player.character.0, %error, "inventory refresh not written");
            Vec::new()
        }
    }
}

/// `Server_ClearMyInventoryRequest()`: a full GM's inventory is emptied (authority-gated: whether
/// the official server serves it for anyone else is open, R3-01; the GM panel's rule, K94 P4).
pub fn clear_request(
    player: &Player,
    id: PlayerId,
    items: &ItemTable,
    limits: &TxnLimits,
) -> Vec<Effect> {
    let mut out = Vec::new();
    if !is_full_gm(player.authority) {
        out.push(violation(
            player,
            ViolationKind::UnauthorizedGm,
            Severity::Medium,
            "inventory clear request of an account that is no full GM",
        ));
        return out;
    }
    match plan(
        &player.inventory,
        player.gold,
        items,
        limits,
        request(
            player,
            TxnAction::Clear {
                container: Container::Inventory,
            },
        ),
    ) {
        // Empty already: the same answer as a carried-out clear, with nothing to write.
        Ok(txn) if txn.ops().is_empty() => match player.update_inventory() {
            Ok(params) => out.extend([
                Effect::SendItemRpc {
                    player: id,
                    call: ItemCall::ClearInventoryUser,
                },
                Effect::SendItemRpc {
                    player: id,
                    call: ItemCall::UpdateInventory(params),
                },
            ]),
            Err(error) => tracing::error!(
                character_id = player.character.0,
                %error,
                "inventory clear answer not written"
            ),
        },
        Ok(txn) => out.push(Effect::ItemTxnNoticed {
            player: id,
            txn,
            notice: TxnNotice::Clear,
        }),
        Err(error) => refused(player, error, "inventory clear refused", &mut out),
    }
    out
}

/// `AddDeleteItemLogCPP`: the client reports a deletion it made; logged, never applied (the
/// server's own destroy is the record, D-1).
pub fn delete_log(player: &Player, log: &pawn::AddDeleteItemLogCppParams) {
    let before = log.item_slot_info.as_ref();
    tracing::debug!(
        character_id = player.character.0,
        slot = log.slot_index.unwrap_or(0),
        item_id = before.map_or(0, |slot| slot.item_num),
        amount = before.map_or(0, |slot| slot.amount),
        item_serial = before.map_or(0, |slot| slot.serial_num),
        delete_type = ?log.delete_type.unwrap_or(EItemDeleteType::Inv),
        delete_operation = ?log
            .delete_operation_type
            .unwrap_or(EItemDeleteOperationType::DeleteOperationNone),
        "client item deletion log (not applied)"
    );
}

/// c2s 0x12: the weights the client holds. Compared with the server's (K99) and never trusted: a
/// mismatch is logged at `debug`.
pub fn weight_report(player: &Player, report: &StatPairWeightReport) {
    let carried = i64::from(player.weight.carried);
    let maximum = i64::from(player.weight.maximum);
    let (client_carried, client_maximum) =
        (i64::from(report.item_weight), i64::from(report.max_weight));
    if (client_carried, client_maximum) != (carried, maximum) {
        tracing::debug!(
            character_id = player.character.0,
            client_carried,
            client_maximum,
            carried,
            maximum,
            "client weight report differs from the server's weights (not trusted)"
        );
    }
}
