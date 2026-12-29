//! The inventory on the wire (plan Phase 3 Task 19): the records the player writes about its own
//! items (R-PROTO-6) and the inventory RPCs the server calls on the player's pawn ([`ItemCall`]).
//!
//! Every record is a projection of the canonical items (R-ARCH-4,
//! [`crate::player::Player::inventory`]): a filled slot is written by the player's slot projection
//! (a plain stack with serial 0, item_instance.md section 4), an empty one as the empty record the
//! official server sends (`ItemNum` 0, `SlotNumber` `tcp.inventory.empty_slot_number`, observed in
//! the five move answers of the official session 2026-12-12).
//!
//! Which record answers which request is in [`super::notice`]; the evidence (blockers.md R3-01, the
//! official session) and the guessed choices are listed there.

use ro_protocol::enums::ItemFlag;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::{InventorySlotInfo, ItemRuinSlot, RuinSlotDetails};
use ro_protocol::{FString, facts, tcp};
use ro_util::ItemId;

use super::request::TxnError;
use super::{Container, SlotChange, SlotRef};
use crate::player::{ItemSlot, Player, PlayerError, RuneSlot};

/// `SlotNumber` of an empty inventory record (`tcp.inventory.empty_slot_number`).
const EMPTY_SLOT_NUMBER: i32 =
    crate::zone::channel_info::fact_i32(facts::TCP_INVENTORY_EMPTY_SLOT_NUMBER);

/// `InventoryFullError.whyFull?` when no slot is free. The official text was never captured: our
/// own English text, `guessed` (`docs/phase-3/guessed-values.md`, Task 19 rows).
const FULL_NO_ROOM: &str = "Your inventory is full.";
/// `InventoryFullError.whyFull?` when the weight limit would be passed; `guessed` as above.
const FULL_OVERWEIGHT: &str = "You cannot carry more weight.";

/// An inventory RPC the server calls on the player's own pawn (`ModularPlayerCharacter_C`); the
/// UDP session writes it in the replicate phase of the tick that queued it
/// ([`crate::zone::udp_join::UdpSession::queue_item_call`]).
#[derive(Debug, Clone, PartialEq)]
pub enum ItemCall {
    /// `UpdateInventory(ItemsArray)`: the whole inventory.
    UpdateInventory(pawn::UpdateInventoryParams),
    /// `DestroyInventoryStackClinet(succes, slot)`.
    DestroyResult(pawn::DestroyInventoryStackClinetParams),
    /// `UpdateSortInventory(NewInventory)`: the inventory after a sort.
    SortResult(pawn::UpdateSortInventoryParams),
    /// `InventoryFullError(whyFull?)`.
    InventoryFull(pawn::InventoryFullErrorParams),
    /// `UseItemError(ItemNot)`.
    UseItemError(pawn::UseItemErrorParams),
    /// `UpdateInventoryNativeGiveItem(ChangeInventtiryList, ItemNum, Amount)`: items received.
    GiveItem(pawn::UpdateInventoryNativeGiveItemParams),
    /// `UpdateInventoryNativeRobItemClinet(slot, Amount, IsRemove)`: a stack lost pieces.
    RobItem(pawn::UpdateInventoryNativeRobItemClinetParams),
    /// `Client_ClearInventoryUser(pTarget)` on the controller's `SocialSystemComponent`, naming
    /// the player's own pawn.
    ClearInventoryUser,
    /// `ChangeGoldClinetSend(Type, newGold, CurrentGold)`: the gold changed (Task 23).
    ChangeGold(pawn::ChangeGoldClinetSendParams),
    /// `ClientReceiveLoot(NewItem, Picket)`: a slot that received an item (a purchase, Task 23; the
    /// loot of Task 30).
    ReceiveLoot(pawn::ClientReceiveLootParams),
    /// `LootError(Failed)`: a refused pick-up, with its text (K404 (2), P9-504).
    LootError(pawn::LootErrorParams),
    /// `PartyLootNotification(ItemId, Count, Name, slot)`: a party member took an item from the box the party
    /// shares (matrix-86 #50).
    PartyLoot(pawn::PartyLootNotificationParams),
    /// `BuyingError(ErrorLog)`: a refused purchase (Task 23).
    BuyingError(pawn::BuyingErrorParams),
    /// `SellingError(ErrorLog)`: a refused sale (Task 23).
    SellingError(pawn::SellingErrorParams),
    /// `NpcMesafeError()`: the player is too far from the NPC (Task 23).
    NpcDistanceError,
    /// `Client_GateTeleportCostError(finalCost)`: a gate's cost is not covered (Task 23).
    GateCostError(pawn::ClientGateTeleportCostErrorParams),
    /// `Client_GetFreeShop(isAvailable)` on the controller's `SocialSystemComponent` (Task 23).
    FreeShop(ro_protocol::rpcs::social_system_component_c::ClientGetFreeShopParams),
    /// `OpenLootContainer(Name, ItemsArray, Location, IsSpecial)`: a box's contents (Task 30).
    OpenLoot(Box<pawn::OpenLootContainerParams>),
    /// `DropItemSucces(slot)`: a box slot was taken (Task 30).
    LootTaken(pawn::DropItemSuccesParams),
    /// `ClinetBagProcess(…)`: a bag operation was carried out (Phase 4 Task 7).
    BagProcess(Box<pawn::ClinetBagProcessParams>),
    /// An upgrade record (Phase 4 Task 11b).
    Upgrade(Box<crate::upgrade::wire::UpgradeCall>),
    /// `SendClinetBankaIslem(…)`: a bank operation was carried out (Phase 4 Task 8).
    BankMoved(Box<pawn::SendClinetBankaIslemParams>),
    /// `GlobalMessageClinet(MessageLog, Color)` on the pawn: a server announcement in the chat window (K403
    /// (4), [`crate::gm::global_message`]).
    GlobalMessage(Box<pawn::GlobalMessageClinetParams>),
    /// `BankaToBankaMoveClinet(…)` or `ClientBankaToInventory(…)`: the move's own record beside
    /// [`Self::BankMoved`] (K403 (1), [`super::bank::BankMoveRecord`]).
    BankMoveRecord(super::bank::BankMoveRecord),
    /// `BankaGoldIslemClinet(Type, NewBankaGold, NewInvGold)`: the answer of a bank gold request
    /// (Phase 4 Task 8).
    BankGold(pawn::BankaGoldIslemClinetParams),
    /// `Client_ProtectionItemResult(…)` on the player's controller (Phase 4 Task 11c).
    Protection(pc::ClientProtectionItemResultParams),
    /// `Client_CrossExchangeResult(…)` on the controller's `SocialSystemComponent` (Phase 4 Task 11c).
    CrossExchange(social::ClientCrossExchangeResultParams),
    /// `Client_ExchangeItemRunResult(ResultCode, ExchangeItemGroup)` on the controller's
    /// `SocialSystemComponent`: the answer of a chest opening ([`crate::loot::chest`], K294).
    ChestResult(Box<social::ClientExchangeItemRunResultParams>),
    /// `Client_ClanNameChangeResult(iResultCode, NewClanName, UsedCouponSlot)` on the controller's
    /// `SocialSystemComponent`: a clan's new name paid with the rename item (matrix-86 row 65).
    ClanRenamed(Box<social::ClientClanNameChangeResultParams>),
    /// `ClientReciveAnimalsInfo(NewPlayerAnimals)`: the registered mounts and pets after a change of
    /// the list (Phase 4 Task 13, [`crate::animal`]).
    AnimalsInfo(pawn::ClientReciveAnimalsInfoParams),
    /// `ClientUpdateAnimal(isfind, Info)` on the player's controller: a new mount or pet (Phase 4 Task 13).
    AnimalAdded(pc::ClientUpdateAnimalParams),
    /// `ClinetSendWebShop(ID, WebShop, code)` on the player's controller: the answer to a web shop send
    /// (Phase 4 Task 28, [`crate::cash_shop::ShopSend`]).
    WebShopAnswer(pc::ClinetSendWebShopParams),
    /// A trade record (Phase 4 Task 10, [`crate::trade::wire`]).
    Trade(Box<crate::trade::wire::TradeCall>),
    /// A duel record (Phase 7 Task 19, [`crate::duel::wire`]).
    Duel(Box<crate::duel::wire::DuelCall>),
    /// A record of an event (Phase 7 Task 6, [`crate::event::notice`]).
    Event(Box<crate::event::notice::EventCall>),
    /// A stall record (Phase 6 Task 16a, [`crate::stall::wire`]).
    Stall(Box<crate::stall::wire::StallCall>),
    /// The mirror of a hide flag on the own or an observed pawn (Phase 4 Task 31,
    /// [`crate::appearance`]).
    Appearance(Box<crate::appearance::AppearanceCall>),
    /// `Client_CanAwakeLevelcHange(MaxAwakeLevel)` on the player's controller (Phase 4 Task 27,
    /// [`crate::awake`]).
    AwakeWindow(pc::ClientCanAwakeLevelcHangeParams),
    /// `ClinetRecvSkillOpen(NewSkillQuest)`: every opened quest skill, after one was opened (Phase 5 Task
    /// 16, [`crate::quest::skill`]).
    OpenedSkills(pawn::ClinetRecvSkillOpenParams),
    /// A quest record (Phase 5 Task 9a, [`crate::quest::wire`]).
    Quest(Box<crate::quest::wire::QuestCall>),
    /// The result of a character service on the controller's `SocialSystemComponent` (Phase 4 Task 34).
    CharacterService(Box<crate::character_service::records::ServiceCall>),
    /// `ClinetKostumRuneItem()` on the player's controller: a costume enhancement ended, done or
    /// refused (Phase 4 Task 35, [`super::service::costume_rune`]).
    CostumeRuneEnd,
    /// A profession record (Phase 4 Task 32, [`crate::craft::wire`]).
    Craft(Box<crate::craft::wire::CraftCall>),
    /// `SendClientActionPointsChange(NewiActionPoints)`: the Action Points after a web shop purchase
    /// (Phase 4 Task 28).
    ActionPoints(pawn::SendClientActionPointsChangeParams),
    /// A daily sign-in record on the controller's `SocialSystemComponent` (Phase 7 Task 27).
    SignIn(Box<crate::daily::sign_in::SignInCall>),
    /// `Client_GetBingoTicketData`: the bingo card and the result of its request (Phase 7 Task 29), on the
    /// controller's `SocialSystemComponent`.
    Bingo(Box<social::ClientGetBingoTicketDataParams>),
    /// A dungeon record on the pawn or the PlayerState (Phase 7 Task 10).
    Dungeon(Box<crate::event::dungeon::wire::DungeonCall>),
    /// `Client_ResetPointCallback(ePointType)`: the action points of a month ended (Phase 6 Task 18).
    PointReset(pawn::ClientResetPointCallbackParams),
    /// `Client_TeleportBlockStatusRep(bStatus)`: `TP Block` landed on the player or ended (P9-152).
    TeleportBlock(pawn::ClientTeleportBlockStatusRepParams),
}

impl ItemCall {
    /// The RPC's name, for logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::UpdateInventory(_) => pawn::UpdateInventoryParams::NAME,
            Self::DestroyResult(_) => pawn::DestroyInventoryStackClinetParams::NAME,
            Self::SortResult(_) => pawn::UpdateSortInventoryParams::NAME,
            Self::InventoryFull(_) => pawn::InventoryFullErrorParams::NAME,
            Self::UseItemError(_) => pawn::UseItemErrorParams::NAME,
            Self::GiveItem(_) => pawn::UpdateInventoryNativeGiveItemParams::NAME,
            Self::RobItem(_) => pawn::UpdateInventoryNativeRobItemClinetParams::NAME,
            Self::ClearInventoryUser => {
                ro_protocol::rpcs::social_system_component_c::ClientClearInventoryUserParams::NAME
            }
            Self::ChangeGold(_) => pawn::ChangeGoldClinetSendParams::NAME,
            Self::ReceiveLoot(_) => pawn::ClientReceiveLootParams::NAME,
            Self::LootError(_) => pawn::LootErrorParams::NAME,
            Self::PartyLoot(_) => pawn::PartyLootNotificationParams::NAME,
            Self::BuyingError(_) => pawn::BuyingErrorParams::NAME,
            Self::SellingError(_) => pawn::SellingErrorParams::NAME,
            Self::NpcDistanceError => pawn::NpcMesafeErrorParams::NAME,
            Self::GateCostError(_) => pawn::ClientGateTeleportCostErrorParams::NAME,
            Self::FreeShop(_) => {
                ro_protocol::rpcs::social_system_component_c::ClientGetFreeShopParams::NAME
            }
            Self::OpenLoot(_) => pawn::OpenLootContainerParams::NAME,
            Self::LootTaken(_) => pawn::DropItemSuccesParams::NAME,
            Self::BagProcess(_) => pawn::ClinetBagProcessParams::NAME,
            Self::Upgrade(call) => call.name(),
            Self::BankMoved(_) => pawn::SendClinetBankaIslemParams::NAME,
            Self::GlobalMessage(_) => pawn::GlobalMessageClinetParams::NAME,
            Self::BankMoveRecord(super::bank::BankMoveRecord::BankToBank(_)) => {
                pawn::BankaToBankaMoveClinetParams::NAME
            }
            Self::BankMoveRecord(super::bank::BankMoveRecord::BankAndBag(_)) => {
                pawn::ClientBankaToInventoryParams::NAME
            }
            Self::BankGold(_) => pawn::BankaGoldIslemClinetParams::NAME,
            Self::Protection(_) => pc::ClientProtectionItemResultParams::NAME,
            Self::CrossExchange(_) => social::ClientCrossExchangeResultParams::NAME,
            Self::ChestResult(_) => social::ClientExchangeItemRunResultParams::NAME,
            Self::ClanRenamed(_) => social::ClientClanNameChangeResultParams::NAME,
            Self::Bingo(_) => social::ClientGetBingoTicketDataParams::NAME,
            Self::AnimalsInfo(_) => pawn::ClientReciveAnimalsInfoParams::NAME,
            Self::AnimalAdded(_) => pc::ClientUpdateAnimalParams::NAME,
            Self::WebShopAnswer(_) => pc::ClinetSendWebShopParams::NAME,
            Self::Trade(call) => call.name(),
            Self::Duel(call) => call.name(),
            Self::Event(call) => call.name(),
            Self::Stall(call) => call.name(),
            Self::Appearance(call) => call.name(),
            Self::AwakeWindow(_) => pc::ClientCanAwakeLevelcHangeParams::NAME,
            Self::OpenedSkills(_) => pawn::ClinetRecvSkillOpenParams::NAME,
            Self::Quest(call) => call.name(),
            Self::CharacterService(call) => call.name(),
            Self::CostumeRuneEnd => pc::ClinetKostumRuneItemParams::NAME,
            Self::Craft(call) => call.name(),
            Self::ActionPoints(_) => pawn::SendClientActionPointsChangeParams::NAME,
            Self::SignIn(call) => call.name(),
            Self::Dungeon(call) => call.name(),
            Self::PointReset(_) => pawn::ClientResetPointCallbackParams::NAME,
            Self::TeleportBlock(_) => pawn::ClientTeleportBlockStatusRepParams::NAME,
        }
    }
}

/// The empty inventory record of the official server.
fn empty_record() -> ItemSlot {
    ItemSlot {
        slot_number: EMPTY_SLOT_NUMBER,
        ..ItemSlot::default()
    }
}

/// The empty slot as an `InventorySlotInfo`.
pub(crate) fn empty_slot_info() -> InventorySlotInfo {
    slot_info(&empty_record())
}

fn rune(rune: &RuneSlot) -> RuinSlotDetails {
    RuinSlotDetails {
        is_slot_empty: rune.is_empty,
        is_slot_open: rune.is_open,
        slot_type: rune.kind,
        slot_value: rune.value,
        limited_slot: rune.limited,
        ruin_flag: rune.flag,
        ruin_expiration_time: rune.expiration_time,
    }
}

/// The four rune sockets of an item as the UDP RPCs carry them.
pub fn runes_of(runes: &[RuneSlot; 4]) -> ItemRuinSlot {
    let [r1, r2, r3, r4] = runes;
    ItemRuinSlot {
        slot1: rune(r1),
        slot2: rune(r2),
        slot3: rune(r3),
        slot4: rune(r4),
    }
}

/// An `InventorySlotInfo` of the UDP RPCs from a slot record.
pub fn slot_info(slot: &ItemSlot) -> InventorySlotInfo {
    InventorySlotInfo {
        item_num: slot.item_num,
        amount: slot.amount,
        slot_number: slot.slot_number,
        duration: slot.duration,
        remaining_rental_time: slot.remaining_rental_time,
        expiration_time: slot.expiration_time,
        ruin: runes_of(&slot.runes),
        serial_num: slot.serial,
        b_flag: slot.flag,
    }
}

/// One rune of the 0x30/0x01 record: the value travels as one byte.
struct FlatRune {
    is_empty: bool,
    is_open: bool,
    kind: ro_protocol::enums::ERuinType,
    value: u8,
    limited: ro_protocol::enums::ERuinLimitedSlotType,
    flag: ro_protocol::enums::ERuinFlagType,
    expiration_time: i32,
}

/// The members of one `InventorySlotInfo` of the 0x30/0x01 record, in the types of its fields.
struct Flat {
    amount: i32,
    flag: ItemFlag,
    duration: i32,
    expiration_time: i32,
    item_num: i32,
    remaining_rental_time: i32,
    serial: i64,
    slot_number: i32,
    runes: [FlatRune; 4],
}

fn flat_rune(rune: &RuneSlot) -> Result<FlatRune, PlayerError> {
    Ok(FlatRune {
        is_empty: rune.is_empty,
        is_open: rune.is_open,
        kind: rune.kind,
        // catalog: tcp/opcodes/inventory.toml#0x30/0x01 `*_slot_value` is one byte on the wire.
        value: u8::try_from(rune.value).map_err(|_| PlayerError::OutOfRange("rune slot value"))?,
        limited: rune.limited,
        flag: rune.flag,
        expiration_time: rune.expiration_time,
    })
}

fn flat(slot: &ItemSlot) -> Result<Flat, PlayerError> {
    let [r1, r2, r3, r4] = &slot.runes;
    Ok(Flat {
        amount: slot.amount,
        flag: ItemFlag::try_from(slot.flag).map_err(|_| PlayerError::OutOfRange("item flag"))?,
        duration: slot.duration,
        expiration_time: slot.expiration_time,
        item_num: slot.item_num,
        remaining_rental_time: slot.remaining_rental_time,
        serial: slot.serial,
        slot_number: slot.slot_number,
        runes: [
            flat_rune(r1)?,
            flat_rune(r2)?,
            flat_rune(r3)?,
            flat_rune(r4)?,
        ],
    })
}

/// The wire index of an inventory slot.
fn index(at: SlotRef) -> i32 {
    i32::from(at.index())
}

impl Player {
    /// The record of the slot `at`: its item, or the empty record.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value of the item does not fit its field.
    pub fn slot_record(&self, at: SlotRef) -> Result<ItemSlot, PlayerError> {
        match self
            .inventory
            .entries(at.container())
            .find(|entry| entry.at == at)
        {
            Some(entry) => crate::player::wire_slot(entry, self.server_zone),
            None => Ok(empty_record()),
        }
    }

    /// s2c 0x30/0x01 `inventory_move_stack_result`: the slots `new` and `old` of a move as they are
    /// now (a move, a swap or a merge; the client overwrites both, `OnClientMoveInventoryStack`).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn move_result(
        &self,
        new: SlotRef,
        old: SlotRef,
    ) -> Result<tcp::InventoryMoveStackResult, PlayerError> {
        let n = flat(&self.slot_record(new)?)?;
        let o = flat(&self.slot_record(old)?)?;
        let [n1, n2, n3, n4] = n.runes;
        let [o1, o2, o3, o4] = o.runes;
        Ok(tcp::InventoryMoveStackResult {
            new_slot_index: index(new),
            old_slot_index: index(old),
            new_slot_amount: n.amount,
            new_slot_item_flag: n.flag,
            new_slot_duration: n.duration,
            new_slot_expiration_time: n.expiration_time,
            new_slot_item_num: n.item_num,
            new_slot_remaining_rental_time: n.remaining_rental_time,
            new_slot_serial_num: n.serial,
            new_slot_slot_number: n.slot_number,
            new_slot_ruin1_is_slot_empty: n1.is_empty,
            new_slot_ruin1_is_slot_open: n1.is_open,
            new_slot_ruin1_slot_type: n1.kind,
            new_slot_ruin1_slot_value: n1.value,
            new_slot_ruin1_limited_slot: n1.limited,
            new_slot_ruin1_ruin_flag: n1.flag,
            new_slot_ruin1_expiration_time: n1.expiration_time,
            new_slot_ruin2_is_slot_empty: n2.is_empty,
            new_slot_ruin2_is_slot_open: n2.is_open,
            new_slot_ruin2_slot_type: n2.kind,
            new_slot_ruin2_slot_value: n2.value,
            new_slot_ruin2_limited_slot: n2.limited,
            new_slot_ruin2_ruin_flag: n2.flag,
            new_slot_ruin2_expiration_time: n2.expiration_time,
            new_slot_ruin3_is_slot_empty: n3.is_empty,
            new_slot_ruin3_is_slot_open: n3.is_open,
            new_slot_ruin3_slot_type: n3.kind,
            new_slot_ruin3_slot_value: n3.value,
            new_slot_ruin3_limited_slot: n3.limited,
            new_slot_ruin3_ruin_flag: n3.flag,
            new_slot_ruin3_expiration_time: n3.expiration_time,
            new_slot_ruin4_is_slot_empty: n4.is_empty,
            new_slot_ruin4_is_slot_open: n4.is_open,
            new_slot_ruin4_slot_type: n4.kind,
            new_slot_ruin4_slot_value: n4.value,
            new_slot_ruin4_limited_slot: n4.limited,
            new_slot_ruin4_ruin_flag: n4.flag,
            new_slot_ruin4_expiration_time: n4.expiration_time,
            old_slot_amount: o.amount,
            old_slot_item_flag: o.flag,
            old_slot_duration: o.duration,
            old_slot_expiration_time: o.expiration_time,
            old_slot_item_num: o.item_num,
            old_slot_remaining_rental_time: o.remaining_rental_time,
            old_slot_serial_num: o.serial,
            old_slot_slot_number: o.slot_number,
            old_slot_ruin1_is_slot_empty: o1.is_empty,
            old_slot_ruin1_is_slot_open: o1.is_open,
            old_slot_ruin1_slot_type: o1.kind,
            old_slot_ruin1_slot_value: o1.value,
            old_slot_ruin1_limited_slot: o1.limited,
            old_slot_ruin1_ruin_flag: o1.flag,
            old_slot_ruin1_expiration_time: o1.expiration_time,
            old_slot_ruin2_is_slot_empty: o2.is_empty,
            old_slot_ruin2_is_slot_open: o2.is_open,
            old_slot_ruin2_slot_type: o2.kind,
            old_slot_ruin2_slot_value: o2.value,
            old_slot_ruin2_limited_slot: o2.limited,
            old_slot_ruin2_ruin_flag: o2.flag,
            old_slot_ruin2_expiration_time: o2.expiration_time,
            old_slot_ruin3_is_slot_empty: o3.is_empty,
            old_slot_ruin3_is_slot_open: o3.is_open,
            old_slot_ruin3_slot_type: o3.kind,
            old_slot_ruin3_slot_value: o3.value,
            old_slot_ruin3_limited_slot: o3.limited,
            old_slot_ruin3_ruin_flag: o3.flag,
            old_slot_ruin3_expiration_time: o3.expiration_time,
            old_slot_ruin4_is_slot_empty: o4.is_empty,
            old_slot_ruin4_is_slot_open: o4.is_open,
            old_slot_ruin4_slot_type: o4.kind,
            old_slot_ruin4_slot_value: o4.value,
            old_slot_ruin4_limited_slot: o4.limited,
            old_slot_ruin4_ruin_flag: o4.flag,
            old_slot_ruin4_expiration_time: o4.expiration_time,
        })
    }

    /// s2c 0x30/0x00 `inventory_refresh`: the client redraws its inventory (`OnRefresInventory`).
    pub fn inventory_refresh(&self) -> tcp::InventoryRefresh {
        tcp::InventoryRefresh {}
    }

    /// The filled inventory slots as `InventorySlotInfo`, by slot (empty slots have no element, as
    /// in 0x31: `inventory_slot.md` decision 3).
    fn inventory_infos(&self) -> Result<Vec<InventorySlotInfo>, PlayerError> {
        Ok(self
            .wire_items(Container::Inventory)?
            .iter()
            .map(slot_info)
            .collect())
    }

    /// `UpdateInventory(ItemsArray)`: the whole inventory.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value of an item does not fit its field.
    pub fn update_inventory(&self) -> Result<pawn::UpdateInventoryParams, PlayerError> {
        Ok(pawn::UpdateInventoryParams {
            items_array: Some(self.inventory_infos()?),
        })
    }

    /// `UpdateSortInventory(NewInventory)`: the inventory as it is now, after a sort.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value of an item does not fit its field.
    pub fn sort_result(&self) -> Result<pawn::UpdateSortInventoryParams, PlayerError> {
        Ok(pawn::UpdateSortInventoryParams {
            new_inventory: Some(self.inventory_infos()?),
        })
    }

    /// `DestroyInventoryStackClinet(succes, slot)` for the slot `at`.
    pub fn destroy_result(
        &self,
        at: SlotRef,
        success: bool,
    ) -> pawn::DestroyInventoryStackClinetParams {
        pawn::DestroyInventoryStackClinetParams {
            succes: success,
            slot: Some(index(at)),
        }
    }

    /// `UpdateInventoryNativeGiveItem(ChangeInventtiryList, ItemNum, Amount)`: the slots that
    /// received `amount` pieces of `item`, as they are now.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn item_given(
        &self,
        changes: &[SlotChange],
        item: ItemId,
        amount: u32,
    ) -> Result<pawn::UpdateInventoryNativeGiveItemParams, PlayerError> {
        let list = changes
            .iter()
            .filter(|change| change.at.container() == Container::Inventory)
            .map(|change| self.slot_record(change.at).map(|slot| slot_info(&slot)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(pawn::UpdateInventoryNativeGiveItemParams {
            change_inventtiry_list: Some(list),
            item_num: Some(item.0),
            amount: Some(i32::try_from(amount).map_err(|_| PlayerError::OutOfRange("amount"))?),
        })
    }

    /// `UpdateInventoryNativeRobItemClinet(slot, Amount, IsRemove)` for a stack that lost pieces:
    /// the amount left, and whether the slot is empty now (fpl 5.6).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when the amount does not fit its field.
    pub fn item_robbed(
        &self,
        change: &SlotChange,
    ) -> Result<pawn::UpdateInventoryNativeRobItemClinetParams, PlayerError> {
        let left = match change.item {
            None => 0,
            // The client writes the number into `Duration` for a kind that counts its uses there, into
            // `Amount` for every other (0x1457C4900; the official consume sends it so, 0x1457AF1B0).
            Some(item) if change.counts_uses => item.duration,
            Some(item) => {
                i32::try_from(item.amount).map_err(|_| PlayerError::OutOfRange("amount"))?
            }
        };
        Ok(pawn::UpdateInventoryNativeRobItemClinetParams {
            slot: Some(index(change.at)),
            amount: Some(left),
            is_remove: change.item.is_none(),
        })
    }
}

/// `UseItemError(ItemNot)`: `item_not` is set when the item is not there (`guessed` meaning, read
/// from the parameter name).
pub fn use_item_error(item_not: bool) -> pawn::UseItemErrorParams {
    pawn::UseItemErrorParams { item_not }
}

/// `InventoryFullError(whyFull?)` for a receive the planner refused, when the refusal is a full
/// inventory or the weight limit; `None` for every other refusal (Tasks 23, 30 and 32 answer those
/// with their own records).
pub fn inventory_full(error: TxnError) -> Option<pawn::InventoryFullErrorParams> {
    let text = match error {
        TxnError::NoRoom => FULL_NO_ROOM,
        TxnError::Overweight => FULL_OVERWEIGHT,
        _ => return None,
    };
    Some(pawn::InventoryFullErrorParams {
        why_full: Some(FString::new(text)),
    })
}
