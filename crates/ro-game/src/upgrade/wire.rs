//! The upgrade records the player writes about itself (R-PROTO-6; Phase 4 Task 11b): which answer a
//! window gets for a preview, a refusal and an outcome, and the anvil's effect for the observers.
//!
//! **The anvil.** The server half of `ServerUprageItemBp` is in the shipped Blueprint
//! (`docs/phase-4/RE.md` P4-RE-11): `Client_UpgradeResultCallback` first, for every code; then
//! - a failure: `ClinetUprageItemSonuc(false, slot, 0, laid in, no runes, 0)` and `ShowAnvilFx(0)`;
//! - a success: `ClinetUprageItemSonuc(true, slot, new item, laid in, runes, Type)` and
//!   `ShowAnvilFx(1)`; a preview: `ClinetUprageItemPreview(new item, runes)`;
//! - a refusal: `ClinetUprageError(code)`. The Blueprint sends it for the codes 2 to 6 and 10 to 13 and
//!   stays silent for 7, 8, 9 and 14; ours sends it for every refusal, so that a refused booster and an
//!   unreachable database are not a button that does nothing (registered). The client has a text for
//!   each of them.
//!
//! `ClinetUprageItemSonuc` changes the client's inventory itself: it writes the new item with its table
//! duration, or empties the slot, and takes one piece of everything laid in **but the shards**. So the
//! shards alone get an inventory record of their own here; one for the scroll would take it twice.
//!
//! **The accessories.** `Client_JewelryUpgradeResult` writes a result item into its slot and does nothing
//! for item 0, so everything taken, a destroyed accessory included, gets
//! `UpdateInventoryNativeRobItemClinet`, sent before the result: the window reads the inventory when the
//! result arrives. The second piece of a degrade (F 21292) fills a slot that was empty: it gets
//! `ClientReceiveLoot(slot, false)` with the whole item, before the result too (whether the official server
//! sends it so is open, RE-1.3).
//!
//! **Relics and Nyra.** `Client_RewindableUpgradeResult` writes its item into the slot for an upgrade
//! **whatever the code is**, so a refusal carries the unchanged item. The executor `0x1457BA9D0` also
//! sends the slot with `ClientReceiveLoot(slot, false)`.
//!
//! The gold record goes first (`ChangeGoldClinetSend`, as for every payment; not sent for a cost of 0).
//! A success that binds the item changes its flag, which none of the result records carries: the slot
//! follows with `ClientReceiveLoot(slot, false)`.

use ro_net_ue::NetGuid;
use ro_protocol::enums::{EGameUpgradeErrorCodes, EUpgradeRequestType};
use ro_protocol::facts;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::ItemRuinSlot;
use ro_protocol::ue::ObjectRef;
use ro_util::{Gold, ItemId};

use super::{Ask, fact};
use crate::item::wire::runes_of;
use crate::item::{Container, ItemCall, SlotChange, SlotRef};
use crate::player::{Player, PlayerError, RuneSlot};
use crate::progression::PawnTarget;
use crate::shop::wire::GoldChangeKind;

fact!(ANVIL_FX_FAIL: u8 = facts::UDP_UPGRADE_ANVIL_FX_FAIL);
fact!(ANVIL_FX_SUCCESS: u8 = facts::UDP_UPGRADE_ANVIL_FX_SUCCESS);
fact!(TYPE_COMMIT: u8 = facts::UDP_UPGRADE_TYPE_COMMIT);

/// The window that asked, with what its answer repeats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Window {
    /// The anvil: the slots laid in, as requested.
    Anvil {
        /// `SlotScrollArray`.
        laid: Vec<u8>,
        /// The slots the attempt takes shards from.
        shards: Vec<SlotRef>,
    },
    /// The accessory window.
    Accessory,
    /// The relic and Nyra window.
    Rewindable,
}

/// The answer of a preview.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    /// The item a success would give.
    pub success: ItemId,
    /// The item a failure would give (relics and Nyra).
    pub failure: Option<ItemId>,
    /// The runes the item keeps.
    pub runes: [RuneSlot; 4],
    /// The duration the result would have.
    pub duration: i32,
}

/// What the owner of an upgrade attempt is told when its Exchange commits or is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeNotice {
    /// The window that asked.
    pub window: Window,
    /// The slot of the item.
    pub at: SlotRef,
    /// The item before the attempt (for the announcement of a high upgrade, K309 (5)); `None` only
    /// when the slot was found empty.
    pub from: Option<ItemId>,
    /// The item a success gives (`None` when a success destroys it): the action points of an upgrade
    /// ([`crate::upgrade::action_points`]).
    pub success_item: Option<ItemId>,
    /// Whether the roll succeeded.
    pub succeeded: bool,
    /// The flag of the item changed (it is bound now).
    pub flag_changed: bool,
    /// The gold paid.
    pub cost: Gold,
    /// `GoldCarryCap`.
    pub cap: Gold,
    /// The anvil that plays the effect, if the request named one of the level.
    pub anvil: Option<NetGuid>,
}

/// An upgrade RPC queued on a player's UDP session.
#[derive(Debug, Clone, PartialEq)]
pub enum UpgradeCall {
    /// `Client_UpgradeResultCallback(NewItemNum, ResultCode, RuinDetails)`.
    Callback(pawn::ClientUpgradeResultCallbackParams),
    /// `ClinetUprageItemSonuc(succes, itemslot, NewItemId, ScrollSlotArray, RuinSlot,
    /// ReTypeUpgrade)`.
    AnvilResult(pawn::ClinetUprageItemSonucParams),
    /// `ClinetUprageItemPreview(NewItemId, RuinSlot)`.
    AnvilPreview(pawn::ClinetUprageItemPreviewParams),
    /// `ClinetUprageError(ErrorCode)`.
    AnvilError(pawn::ClinetUprageErrorParams),
    /// `ShowAnvilFx(Anvil, succes)` on the own or an observed pawn.
    AnvilFx(PawnTarget, pawn::ShowAnvilFxParams),
    /// `Client_JewelryUpgradeResult(Type, MainItemSlot, ResultCode, resultItemID,
    /// resultItemDuration)`.
    AccessoryResult(pawn::ClientJewelryUpgradeResultParams),
    /// `Client_RewindableUpgradeResult(Type, MainItemSlot, ResultCode, resultItemID,
    /// secondaryItemID)`.
    RewindableResult(pawn::ClientRewindableUpgradeResultParams),
    /// `Client_ResultUpgradeRequiredDatas(isSuccess, bIsAccessory, RequiredItemData)` on the
    /// controller's `SocialSystemComponent`.
    RequiredDatas(social::ClientResultUpgradeRequiredDatasParams),
}

impl UpgradeCall {
    /// The RPC's name, for logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Callback(_) => pawn::ClientUpgradeResultCallbackParams::NAME,
            Self::AnvilResult(_) => pawn::ClinetUprageItemSonucParams::NAME,
            Self::AnvilPreview(_) => pawn::ClinetUprageItemPreviewParams::NAME,
            Self::AnvilError(_) => pawn::ClinetUprageErrorParams::NAME,
            Self::AnvilFx(..) => pawn::ShowAnvilFxParams::NAME,
            Self::AccessoryResult(_) => pawn::ClientJewelryUpgradeResultParams::NAME,
            Self::RewindableResult(_) => pawn::ClientRewindableUpgradeResultParams::NAME,
            Self::RequiredDatas(_) => social::ClientResultUpgradeRequiredDatasParams::NAME,
        }
    }
}

/// The slot index as the one byte of the records; every inventory index fits.
fn slot_byte(at: SlotRef) -> Result<u8, PlayerError> {
    u8::try_from(at.index()).map_err(|_| PlayerError::OutOfRange("itemslot"))
}

/// The all-zero runes of an answer without an item.
fn no_runes() -> ItemRuinSlot {
    runes_of(&[RuneSlot::default(); 4])
}

/// The request type an answer repeats.
fn request_type(ask: Ask) -> EUpgradeRequestType {
    match ask {
        Ask::Preview => EUpgradeRequestType::PreviewNextItem,
        Ask::Commit => EUpgradeRequestType::UpgradeItem,
    }
}

fn callback(item: i32, code: EGameUpgradeErrorCodes, runes: ItemRuinSlot) -> ItemCall {
    call(UpgradeCall::Callback(
        pawn::ClientUpgradeResultCallbackParams {
            new_item_num: Some(item),
            result_code: Some(code),
            ruin_details: Some(runes),
        },
    ))
}

fn call(call: UpgradeCall) -> ItemCall {
    ItemCall::Upgrade(Box::new(call))
}

/// The effect of the anvil `anvil` on the pawn `on`.
pub fn anvil_effect(on: PawnTarget, anvil: NetGuid, succeeded: bool) -> ItemCall {
    call(UpgradeCall::AnvilFx(
        on,
        pawn::ShowAnvilFxParams {
            anvil: Some(ObjectRef::new(anvil.0)),
            succes: Some(if succeeded {
                ANVIL_FX_SUCCESS
            } else {
                ANVIL_FX_FAIL
            }),
        },
    ))
}

impl Player {
    /// The answer `preview` of `window` for the item in `at`.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn upgrade_previewed(
        &self,
        window: &Window,
        at: SlotRef,
        preview: &Preview,
    ) -> Result<Vec<ItemCall>, PlayerError> {
        let code = EGameUpgradeErrorCodes::UpgradeSucceeded;
        let slot = slot_byte(at)?;
        let kind = request_type(Ask::Preview);
        Ok(match window {
            Window::Anvil { .. } => vec![
                callback(preview.success.0, code, runes_of(&preview.runes)),
                call(UpgradeCall::AnvilPreview(
                    pawn::ClinetUprageItemPreviewParams {
                        new_item_id: Some(preview.success.0),
                        ruin_slot: Some(runes_of(&preview.runes)),
                    },
                )),
            ],
            Window::Accessory => vec![call(UpgradeCall::AccessoryResult(
                pawn::ClientJewelryUpgradeResultParams {
                    upgrade_request_type: Some(kind),
                    main_item_slot: Some(slot),
                    result_code: Some(code),
                    result_item_id: Some(preview.success.0),
                    result_item_duration: Some(preview.duration),
                },
            ))],
            Window::Rewindable => vec![call(UpgradeCall::RewindableResult(
                pawn::ClientRewindableUpgradeResultParams {
                    upgrade_request_type: Some(kind),
                    main_item_slot: Some(slot),
                    result_code: Some(code),
                    result_item_id: Some(preview.success.0),
                    secondary_item_id: Some(preview.failure.map_or(0, |item| item.0)),
                },
            ))],
        })
    }

    /// The answer of `window` for a refusal with `code`; `slot` and `ask` are the request's (no `ask`:
    /// the request named neither).
    pub fn upgrade_refused(
        &self,
        window: &Window,
        slot: u8,
        ask: Option<EUpgradeRequestType>,
        code: EGameUpgradeErrorCodes,
    ) -> Vec<ItemCall> {
        match window {
            Window::Anvil { .. } => vec![
                callback(0, code, no_runes()),
                call(UpgradeCall::AnvilError(pawn::ClinetUprageErrorParams {
                    error_code: Some(u8::from(code)),
                })),
            ],
            Window::Accessory => vec![call(UpgradeCall::AccessoryResult(
                pawn::ClientJewelryUpgradeResultParams {
                    upgrade_request_type: ask,
                    main_item_slot: Some(slot),
                    result_code: Some(code),
                    result_item_id: Some(0),
                    result_item_duration: Some(0),
                },
            ))],
            Window::Rewindable => {
                // The client writes this number into the slot: the item that is there now.
                let held = SlotRef::new(Container::Inventory, u16::from(slot))
                    .and_then(|at| self.inventory.get(at))
                    .map_or(0, |item| item.item.0);
                vec![call(UpgradeCall::RewindableResult(
                    pawn::ClientRewindableUpgradeResultParams {
                        upgrade_request_type: ask,
                        main_item_slot: Some(slot),
                        result_code: Some(code),
                        result_item_id: Some(held),
                        secondary_item_id: Some(0),
                    },
                ))]
            }
        }
    }

    /// The answer of an attempt the item core or the database refused: nothing changed.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when the slot does not fit its field.
    pub fn upgrade_not_ready(&self, notice: &UpgradeNotice) -> Result<Vec<ItemCall>, PlayerError> {
        Ok(self.upgrade_refused(
            &notice.window,
            slot_byte(notice.at)?,
            Some(request_type(Ask::Commit)),
            EGameUpgradeErrorCodes::UpgradeSteady,
        ))
    }

    /// The records of the committed attempt `notice`; the player holds the state after it, `changes` are
    /// its slots.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn upgrade_settled(
        &self,
        notice: &UpgradeNotice,
        changes: &[SlotChange],
    ) -> Result<Vec<ItemCall>, PlayerError> {
        let mut out = Vec::new();
        if notice.cost.0 > 0 {
            out.push(ItemCall::ChangeGold(self.gold_change(
                GoldChangeKind::Spent,
                notice.cost,
                notice.cap,
            )?));
        }
        let slot = slot_byte(notice.at)?;
        let item = self.inventory.get(notice.at);
        let number = item.map_or(0, |item| item.item.0);
        let code = if notice.succeeded {
            EGameUpgradeErrorCodes::UpgradeSucceeded
        } else {
            EGameUpgradeErrorCodes::UpgradeFailed
        };
        let kind = Some(request_type(Ask::Commit));
        // What the client's own handler of the window's result does not take.
        let told = |change: &&SlotChange| match &notice.window {
            Window::Anvil { shards, .. } => shards.contains(&change.at),
            Window::Accessory => change.at != notice.at || change.item.is_none(),
            Window::Rewindable => change.at != notice.at,
        };
        // The second piece of an accessory degrade: another slot that now holds the result item (the
        // shards and the second accessory laid in are never the result).
        let second_piece = |change: &SlotChange| {
            matches!(notice.window, Window::Accessory)
                && change.at != notice.at
                && number != 0
                && change
                    .item
                    .as_ref()
                    .is_some_and(|held| held.item.0 == number)
        };
        for change in changes.iter().filter(told) {
            out.push(if second_piece(change) {
                ItemCall::ReceiveLoot(self.received_loot(change.at)?)
            } else {
                ItemCall::RobItem(self.item_robbed(change)?)
            });
        }
        let refreshed = ItemCall::ReceiveLoot(self.received_loot(notice.at)?);
        match &notice.window {
            Window::Anvil { laid, .. } => {
                let runes = item.map_or_else(no_runes, |item| runes_of(&item.runes));
                out.push(callback(number, code, runes.clone()));
                out.push(call(UpgradeCall::AnvilResult(
                    pawn::ClinetUprageItemSonucParams {
                        succes: notice.succeeded,
                        itemslot: Some(slot),
                        new_item_id: Some(number),
                        scroll_slot_array: Some(laid.clone()),
                        ruin_slot: Some(runes),
                        re_type_upgrade: Some(if notice.succeeded { TYPE_COMMIT } else { 0 }),
                    },
                )));
                if notice.flag_changed {
                    out.push(refreshed);
                }
                out.extend(
                    notice
                        .anvil
                        .map(|anvil| anvil_effect(PawnTarget::Own, anvil, notice.succeeded)),
                );
            }
            Window::Accessory => {
                out.push(call(UpgradeCall::AccessoryResult(
                    pawn::ClientJewelryUpgradeResultParams {
                        upgrade_request_type: kind,
                        main_item_slot: Some(slot),
                        result_code: Some(code),
                        result_item_id: Some(number),
                        result_item_duration: Some(item.map_or(0, |item| item.duration)),
                    },
                )));
                if notice.flag_changed {
                    out.push(refreshed);
                }
            }
            Window::Rewindable => {
                out.push(refreshed);
                out.push(call(UpgradeCall::RewindableResult(
                    pawn::ClientRewindableUpgradeResultParams {
                        upgrade_request_type: kind,
                        main_item_slot: Some(slot),
                        result_code: Some(code),
                        result_item_id: Some(number),
                        secondary_item_id: Some(0),
                    },
                )));
            }
        }
        Ok(out)
    }
}
