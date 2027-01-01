//! What a transaction tells its owner's client (plan Phase 3 Task 19): the reply of the request
//! that made it, or the push of a server-side change ([`TxnNotice`]). The instance writes the
//! notice's records in the apply pass that carries the transaction out or refuses it, so a reply
//! always shows the state the change left (K99: "in the same tick").
//!
//! | Notice | Carried out | Refused | Evidence |
//! |---|---|---|---|
//! | [`TxnNotice::Move`] (c2s 0x30) | s2c 0x30/0x01, both slots as they are now | s2c 0x30/0x00, the bare refresh | the pair c2s 0x30 → s2c 0x30/0x01 is observed for moves into an empty slot (official session 2026-12-12, five moves; the peer reproduces them, R3-01 RESOLVED); the answer to a swap or a merge is `guessed (client handler)` (the merge arithmetic is the client's own, R3-01); the refusal is `guessed`: the client moves nothing before the answer, so nothing has to be reverted and it accepts 0x30/0x00 or no answer; no code of the build calls `MoveItemFailed` (RE-24) |
//! | [`TxnNotice::Destroy`] | `DestroyInventoryStackClinet(true, slot)` | `DestroyInventoryStackClinet(false, slot)` | observed for a destroy (18 of 18, 2026-12-22); the refusal `guessed (client handler)`, R3-01 (2026-12-13) |
//! | [`TxnNotice::Sort`] | `UpdateSortInventory`, the whole inventory | the same, unchanged (the client's sorted view is replaced back) | carried out: `guessed (client handler)`, R3-01; refused: `guessed` |
//! | [`TxnNotice::Give`] (Tasks 23, 30, 32; Phase 4 Task 29) | `ClientReceiveLoot(slot, false)` per inventory slot it filled (the slot as it is now), then `UpdateInventoryNativeGiveItem` with the changed slots | nothing: the request's owner answers | the slot records: the record a purchase is delivered with (observed) and the one the client writes `InventoryArray` from; `UpdateInventoryNativeGiveItem` alone writes nothing: its body (`0x145506af0`) hands the list to the event `UpdateInventoryBluePrintGiveItem`, which no Blueprint of the client overrides, so its empty native body runs (cooked content, Task 29); the give record is kept as the record of a give, its order and its use `guessed` |
//! | [`TxnNotice::Rob`] (Task 23: a sale; Task 25: the item of a cast, a potion's among them) | `UpdateInventoryNativeRobItemClinet` per stack that lost pieces | nothing: the request's owner answers | observed (sales and potion casts of the official session) |
//! | [`TxnNotice::Clear`] (a full GM) | `Client_ClearInventoryUser(own pawn)`, then `UpdateInventory` | nothing | `guessed` |
//! | [`TxnNotice::Bought`] (Task 23: a purchase) | `ChangeGoldClinetSend(Type 1, cost, balance)`, then `ClientReceiveLoot(slot, false)` per inventory slot it filled | `BuyingError(112)` | carried out: observed (both purchases of the official session, `official-session-mining.md` §11); refused at its start or commit: `guessed` |
//! | [`TxnNotice::Sold`] (Task 23: a sale) | `UpdateInventoryNativeRobItemClinet` per stack that lost pieces, then `ChangeGoldClinetSend(Type 2, gain, balance)` | `SellingError(112)` | carried out: observed (the three sales of the official session); refused: `guessed` |
//! | [`TxnNotice::GateCost`] (Task 23: a gate's cost) | `ChangeGoldClinetSend(Type 1, cost, balance)` | `Client_GateTeleportCostError(cost)` | carried out: observed (every gate and zone change of the official session); refused: the client's refusal RPC, `guessed` |
//! | [`TxnNotice::Changed`] (any other change) | `UpdateInventoryNativeRobItemClinet` with `IsRemove` per inventory slot the change emptied, then `UpdateInventory`, the whole inventory | nothing | `guessed (client handler)`, R3-01 "give / refresh / loot / consume". `UpdateInventory` writes the filled slots only and clears none (`MMOMakeInverntoryPlayer`, Blueprint bytecode); the record with `IsRemove` clears its slot and redraws the inventory (body `0x1457C4900`, Ghidra) |
//! | [`TxnNotice::StallBought`] (goods bought at a stall, Phase 6 Task 16a) | `ChangeGoldClinetSend`, `ClinetPazarSatinAlNativeSuccesItem`, then the records of [`TxnNotice::Changed`] | nothing (the instance answers `ClinetPazarSatinAlNativeFailed`) | `guessed` |
//! | [`TxnNotice::StallSold`] (goods sold at the own stall) | `ChangeGoldClinetSend`; the instance shows what is left | nothing | `guessed` |
//! | [`TxnNotice::Payment`] (a payment to a social service, Phase 6 Task 4) | `ChangeGoldClinetSend` for the gold, the records of [`TxnNotice::Changed`] for items | nothing (the service answers) | `guessed`, as [`TxnNotice::Changed`] |
//! | [`TxnNotice::ClanRenamed`] (a clan's new name paid with the rename item; matrix-86 row 65) | the records of [`TxnNotice::Payment`], then `Client_ClanNameChangeResult(0, the name, the item's slot)` | nothing here: a refusal of the clans' owner is `Client_ClanNameChangeResult` 1 to 4 (`social::clan::wire::rename_error_code`, matrix-86 #65) | code 0 = done and the requester as receiver: RE 110952233; the order after the inventory records is `guessed` |
//! | [`TxnNotice::Equip`] (c2s 0x29/0x01, Task 22) | s2c 0x29/0x01 for each item the equip took off the other hand (the bag slot it went to and the freed hand, `ItemNum` 0; E2E-A m-1), then s2c 0x29/0x01: the inventory slot the item left and the equipment slot; the instance adds 0x12, the visuals and the stat pushes around them ([`crate::equipment`]) | nothing | observed: official session 2026-12-12 and D4-D (R3-02); the take-off's records: client RE (E2E-A Q3), their order `guessed` |
//! | [`TxnNotice::Unequip`] (c2s 0x29/0x00, Task 22) | s2c 0x29/0x03: the inventory slot the item went to; as above | nothing | observed, as above |
//! | [`TxnNotice::Durability`] (wear, restore; Task 22) | s2c 0x34/0x00 per changed slot | nothing | wear observed (193 of 193, `fsd` §8) |
//! | [`TxnNotice::PointReset`] (a reset's gold, Task 27) | `ChangeGoldClinetSend(Type 1, cost, balance)` | nothing (the reset answers with its own code) | `guessed`: no reset was captured |
//! | [`TxnNotice::Looted`] (a box entry picked up; Task 30) | an item: `ClientReceiveLoot(slot, true)` per inventory slot it filled; the gold: `ChangeGoldClinetSend(Type 3, amount, balance)`; then `DropItemSucces(box slot)` | nothing (`LootError`'s text is open, G-P3-35) | carried out: observed (the 21 pick-ups of the official session, `udp-loot.jsonl`); refused: `guessed` |
//! | [`TxnNotice::PartyGold`] (a member's share of a party's gold entry; Phase 6 Task 6) | `ChangeGoldClinetSend(Type 3, amount, balance)` | nothing: the share is lost | `guessed`: the record of a solo pick-up's gold; no party pick-up was captured |
//! | [`TxnNotice::Bag`] (`ServerBagProcess` operations 0..3, Phase 4 Task 7) | `ClinetBagProcess(Opr, SourceBagTab, SourceSlotIndex, TargetSlotIndex, SourceSlotInfo, TargetSlotInfo)`, the two slots as they are now | nothing (no refusal is answered with the record) | `ServerBagProcess_Impl` `0x1457B52A0` and `ClinetBagProcess_Implementation` `0x145780110` (Ghidra, `docs/phase-4/re-bags.md`); operations 2 and 3 observed (2026-12-22) |
//! | [`TxnNotice::Bank`] (`ServerBankaIslem`, Phase 4 Task 8) | `SendClinetBankaIslem(Type, BankSlotIndex, TargetSlot, BankItem, TargetItem)`, the two slots as they are now | nothing (no refusal is answered with the record) | `ServerBankaIslem_Impl` `0x1457B6A70` and `SendClinetBankaIslem_Implementation` `0x1457B1760` (Ghidra, `docs/phase-4/re-bank.md`); operations 0 and 2 observed (2026-12-22) |
//! | [`TxnNotice::BankGold`] (`BankaGoldIslemServer`, Phase 4 Task 8) | `BankaGoldIslemClinet(Type, NewBankaGold, NewInvGold)` | the same with `Type` 0 | `BankaGoldIslemServer_Impl` `0x14577B930` and `BankaGoldIslemClinet_Implementation` `0x14577B4B0`; not captured |
//! | [`TxnNotice::Protected`] (`Server_ProtectItem`, Phase 4 Task 11c) | `UpdateInventory`, then `Client_ProtectionItemResult(ItemNum, itemslot, OldItemFlag, NewItemFlag)`, and a chat line (s2c 0x27/0x15) | the result with the old flag twice, and a chat line | the window tells success from failure by the two flags (`docs/phase-4/RE-queue.md` Q-UP-7); it does not change the client's inventory, so the list comes first: `guessed` |
//! | [`TxnNotice::ChestOpened`] (`Server_ExchangeItemRun`, K294) | the records of [`TxnNotice::Changed`], then `Client_ExchangeItemRunResult(0, the won lot)` | `Client_ExchangeItemRunResult(1 busy, an empty group)` | the client's wheel waits for the result without a timeout (`docs/phase-4/re-fortune-teller-exchange.md`); the codes are RE8-14's, which of them a refused commit gets is `guessed` |
//! | [`TxnNotice::CrossExchanged`] (`Server_CrossExchange`, Phase 4 Task 11c) | `ChangeGoldClinetSend(Type 1, cost, balance)`, `UpdateInventory`, then `Client_CrossExchangeResult` with code 0 | the result with code 4 (busy) | the code 0 makes the window read the inventory again, so the list comes first (`docs/phase-4/re-item-services.md`); the order is `guessed` |
//! | [`TxnNotice::ShopDelivered`] (`ServerSendWebShop`, Phase 4 Task 28) | `ClientReceiveLoot` per slot that received a piece, then `ClinetSendWebShop` with code 0 | the chat line of a refused send | observed (official recording of 2026-12-22); the refused commit is unseen: `guessed` |
//! | [`TxnNotice::CostumeRune`] (`ServerKostumRuneItem`, Phase 4 Task 35) | `ChangeGoldClinetSend` for a cost, the records of [`TxnNotice::Changed`], `ClinetKostumRuneItem` and a chat line | `ClinetKostumRuneItem` and a chat line | the record empties the window (cooked `CosplayRune`); the line is ours |
//! | [`TxnNotice::Rune`] (c2s 0x40, Phase 5 Task 3) | `ChangeGoldClinetSend` for the fee, s2c 0x40/0x01 with the socket as it is now; when more than one socket or the binding changed, `ClientReceiveLoot(slot, false)` for the item | s2c 0x40/0x00 with "Please try again." | the client writes the socket and takes the piece of the stone itself (handler `0x1456419A0`), so the inventory list is not sent: with a stack of stones it could take a second piece off; the slot record beside it is `guessed` |
//! | [`TxnNotice::Combined`] (`ServerChangeItem_v2`), [`TxnNotice::Recovered`] (`Server_RecoverItem`; both Phase 4 Task 11c) | `ChangeGoldClinetSend` for a cost, the records of [`TxnNotice::Changed`], and a chat line | a chat line | `guessed`: no record of the client answers either request |
//! | [`TxnNotice::Gathered`] (Phase 5 Task 15b) | the records of [`TxnNotice::Give`]; then the experience | nothing: the node gets its turn back | as [`TxnNotice::Give`] |
//! | [`TxnNotice::Crafted`], [`TxnNotice::Dismantled`] (Phase 4 Task 32) | `ChangeGoldClinetSend` for the gold, the records of [`TxnNotice::Changed`]; then the craft's own records ([`crate::craft`]) or `Client_DismantleResult` | the same result with a code | the give and remove records are `guessed`: the give body is stripped |
//! | [`TxnNotice::Awakened`] (`Server_UpgradeAwakeLevel`, Phase 4 Task 27) | `ChangeGoldClinetSend` for the gold, the records of [`TxnNotice::Changed`], a chat line; then the instance's level records ([`crate::awake`]) and, when it took action points, `SendClientActionPointsChange` (G-P4-96) | a chat line | `guessed`: no awakening was captured (G-P4-70) |
//! | [`TxnNotice::SignIn`] (`Server_GetDailySignInRewardItem`, Phase 7 Task 27) | `ClientReceiveLoot(slot, false)` for the slot the gift went to; then the instance's result code 0 and the list ([`crate::daily::sign_in`]) | the result with code 109 | the result alone changes nothing in the client's window, so the list follows (RE 7-30); the order is `guessed`: no claim was captured |
//! | [`TxnNotice::Bingo`] (`Server_GetBingoTicketInformation`, `Server_RegisterBingoNumberCoupon`, `Server_BuyDrawTicketAfterBingo`; Phase 7 Task 29) | `ChangeGoldClinetSend` for a draw ticket's price, the records of [`TxnNotice::Changed`]; then the instance's `Client_GetBingoTicketData` with the card and the step's code ([`crate::daily::bingo`]) | the card as it stands with the failure's code | `guessed`: no register or purchase was captured |
//! | [`TxnNotice::Quest`] (`AcceptQuest` with items, `TurnInQuest`; Phase 5 Tasks 9b and 11) | `UpdateInventoryNativeRobItemClinet` per stack that lost pieces, `ClientReceiveLoot(slot, true)` per slot a reward filled (`false` for the item of an accept); then the instance's quest records, the gold among them | the instance's text | observed (11 quests of the official session of 2026-12-22, `docs/phase-5/re-turn-in-answers.md`) |
//! | [`TxnNotice::Expired`] (items whose time passed, K191) | per worn item s2c 0x29/0x01 with `skip_inventory_write` set and the emptied equipment slot (`ItemNum` 0), then the slot's empty visual 0x29/0x02 (owner and observers) and the stat pushes; per inventory slot `UpdateInventoryNativeRobItemClinet` with `IsRemove`; per bag slot `ClinetBagProcess` with operation 4 `BagItemRemove` and target -1; per bank slot `SendClinetBankaIslem(BankaToBanka, slot, slot, empty, empty)` | nothing (tried again a second later) | `guessed`: no expiry was captured. The bag record is the client's own case: `ClinetBagProcess_Implementation` `0x145780110` clears `BagsArray[SourceSlotIndex]` for operation 4 when the target is -1. The bank has no such case: a swap of the slot with itself is the one record that writes an empty slot into the client's bank (`docs/phase-4/re-bank.md`) |
//! | [`TxnNotice::Upgraded`] (an upgrade attempt; Phase 4 Task 11b) | the records of [`crate::upgrade::wire`] | the window's result with `UpgradeSteady` ("Blacksmith is not ready") | the shipped server half of `ServerUprageItemBp`, the native result handlers and the executor `0x1457BA9D0` (`docs/phase-4/re-upgrade.md`); `ShowAnvilFx` captured |
//! | [`TxnNotice::Repaired`] (a repair at an NPC; Task 22) | s2c 0x34/0x00 for the slot, then `ChangeGoldClinetSend(Type 1, cost, balance)` for a cost above 0 (the gold record of the shop's purchase) | nothing | `guessed`: no repair was captured |
//!
//! Every `guessed` row has a register row in `docs/phase-3/guessed-values.md` whose confirming
//! observation is the official session B or E2E-A. A change of the carried weight also pushes
//! s2c 0x12 (K99); that push is the instance's ([`crate::effect::Effect::InventoryChanged`]), and some
//! operations push it always ([`TxnNotice::always_tells_weight`]).

use ro_protocol::TcpMessage;
use ro_protocol::enums::{EItemDeleteOperationType, EquipmentType};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::{Gold, ItemId};

use super::service;
use super::service::combine::CombineRefusal;
use super::service::cross_exchange::CrossExchangeCode;
use super::service::protect::ProtectRefusal;
use super::service::recovery::RecoverRefusal;
use super::wire::ItemCall;
use super::{Container, ItemInstance, SlotChange, SlotRef};
use crate::cash_shop::{SendResult, ShopSend};
use crate::player::{Player, PlayerError};
use crate::shop::wire::GoldChangeKind;

mod records;
mod refused;

use records::{changed, delivered, gold_moved, line, paid, robbed};

/// What the owner of a transaction is told when it is carried out or refused (module table).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TxnNotice {
    /// A change no request names (a system's transaction): the whole inventory.
    Changed,
    /// The character's side of a payment to a social service ([`crate::social`], Phase 6 Task 4); the
    /// service itself tells a refusal.
    Payment {
        /// The signed change of gold.
        delta: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
    },
    /// c2s 0x30 `server_move_inventory_stack` from `old` to `new` (a move, a swap or a merge).
    Move {
        /// The target slot (`NewSlotIndex`).
        new: SlotRef,
        /// The source slot (`OldSlotIndex`).
        old: SlotRef,
    },
    /// `DestroyInventoryStack(slot)`: the item `item` at `at` is destroyed (D-1: a Rearrange, no
    /// economy row). Its trace line names the serial, the item, the amount and
    /// [`DESTROY_OPERATION`].
    Destroy {
        /// The slot.
        at: SlotRef,
        /// The item that was there when the request was planned.
        item: ItemInstance,
    },
    /// `InventorySortServer()`.
    Sort,
    /// Items received: `amount` pieces of `item` (a purchase, a drop, a GM give).
    Give {
        /// The item.
        item: ItemId,
        /// The pieces.
        amount: u32,
    },
    /// Items given to another side (a sale): every stack that lost pieces.
    Rob,
    /// `Server_ClearMyInventoryRequest` of a full GM: the inventory is emptied.
    Clear,
    /// A purchase from an NPC (Task 23): `cost` gold paid; the gold record never carries a value
    /// below 0 or above the carry cap `cap` (pre-flight m8).
    Bought {
        /// The price paid, the kingdom's tax included.
        cost: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
        /// The kingdom's tax in it and the buyer's nation, reported to its king's treasury once committed (WP-2.2).
        kingdom_tax: Option<(ro_content::Nation, Gold)>,
    },
    /// A sale to an NPC (Task 23): `gain` gold paid to the player.
    Sold {
        /// The price received.
        gain: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
    },
    /// A gate's cost (Task 23): `cost` gold paid with no other side (a Consume).
    GateCost {
        /// The gate's `TeleportCost`.
        cost: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
    },
    /// c2s 0x29/0x01: the item of the inventory slot `inventory` is worn in `slot` (a move, or a
    /// swap with the item worn there), after the items of `taken_off` left the other hand.
    Equip {
        /// The inventory slot the item left.
        inventory: SlotRef,
        /// The equipment slot.
        slot: EquipmentType,
        /// The equipment slots the equip emptied first and the inventory slots their items went
        /// to (a two-handed weapon and the other hand, E2E-A).
        taken_off: Vec<(EquipmentType, SlotRef)>,
    },
    /// c2s 0x29/0x00: the item worn in `slot` goes to the inventory slot `inventory`.
    Unequip {
        /// The equipment slot.
        slot: EquipmentType,
        /// The inventory slot it went to.
        inventory: SlotRef,
    },
    /// Durations changed (a wear, a restore, a repair): one s2c 0x34/0x00 per changed slot.
    Durability,
    /// A repair at an NPC (Task 22): the duration restored for `cost` gold (0 for a cheap item that
    /// misses little); the gold record never carries a value below 0 or above the carry cap `cap`.
    Repaired {
        /// The repair price paid.
        cost: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
    },
    /// A stat or skill point reset's cost (Task 27): `cost` gold paid with no other side (a
    /// Consume).
    PointReset {
        /// The reset's cost.
        cost: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
    },
    /// A GM's gold change (Phase 3 Task 32): `delta` gold given (above 0) or taken (below 0). No
    /// GM gold change was captured: a gain is announced as a pick-up's (`Type` 3) and a loss as a
    /// spending (`Type` 1), the two observed kinds of each direction (guessed, registered).
    GmGold {
        /// The change.
        delta: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
    },
    /// Items whose time had passed are gone ([`super::expiry`], K191).
    Expired {
        /// The equipment slots among them.
        worn: Vec<EquipmentType>,
    },
    /// A mount or pet item was used up for its entry (Phase 4 Task 13, [`crate::animal::register`]):
    /// the inventory slot it left is cleared on the client; the instance then sends the list.
    Registered(crate::animal::AnimalEntry),
    /// A bag operation of `ServerBagProcess` (Phase 4 Task 7, [`super::bag`]).
    Bag(super::bag::BagNotice),
    /// An upgrade attempt (Phase 4 Task 11b, [`crate::upgrade::wire`]).
    Upgraded(Box<crate::upgrade::UpgradeNotice>),
    /// A bank operation of `ServerBankaIslem` (Phase 4 Task 8, [`super::bank`]).
    Bank(super::bank::BankNotice),
    /// Gold moved between the hands and the bank (Phase 4 Task 8, [`super::bank::gold`]).
    BankGold(super::bank::GoldMove),
    /// An item was locked or unlocked ([`super::service::protect`], Phase 4 Task 11c).
    Protected(super::service::protect::ProtectNotice),
    /// A costume became another one ([`super::service::cross_exchange`], Phase 4 Task 11c).
    CrossExchanged {
        /// What was swapped, as the request named it.
        swap: super::service::cross_exchange::CrossExchangeNotice,
        /// `GoldCarryCap`.
        cap: Gold,
    },
    /// Items were combined ([`super::service::combine`], Phase 4 Task 11c): whether the new item came
    /// out.
    Combined {
        /// Whether it succeeded.
        succeeded: bool,
    },
    /// A costume got a coupon's bonus ([`super::service::costume_rune`], Phase 4 Task 35).
    CostumeRune {
        /// The gold paid.
        cost: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
    },
    /// An attempt with a rune stone, whether the rune took or not ([`super::rune`], Phase 5 Task 3).
    Rune(super::rune::RuneNotice),
    /// The awake level rose ([`crate::awake`], Phase 4 Task 27): the gold and the items it cost. The level
    /// records follow from the instance.
    Awakened {
        /// The gold paid.
        cost: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
        /// Whether it took action points: the instance then tells the new number (G-P4-96).
        took_points: bool,
    },
    /// A quest skill was opened ([`crate::quest::skill`], Phase 5 Task 16): its price, then the whole list.
    SkillOpened {
        /// The gold paid.
        cost: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
    },
    /// A quest was accepted with items or turned in ([`crate::quest`], Phase 5 Tasks 9b and 11): what moved.
    /// The quest records follow from the instance.
    Quest(Box<crate::quest::QuestNotice>),
    /// The price of a teleport to a quest slot ([`crate::quest::slot_teleport`], Phase 5 Task 18). The
    /// teleport follows from the instance.
    SlotTeleport(crate::quest::slot_teleport::SlotTrip),
    /// A Magic Puppet or a Power Up added its time to the player helper ([`crate::helper::item`], Phase 4
    /// Task 33). The status record follows from the instance.
    HelperCharged,
    /// A daily sign-in gift ([`crate::daily::sign_in`], Phase 7 Task 27). Its result and the list follow from
    /// the instance.
    SignIn,
    /// A step of the account's bingo card ([`crate::daily::bingo`], Phase 7 Task 29). The card follows from
    /// the instance.
    Bingo {
        /// The code the card is answered with.
        code: ro_protocol::enums::EBingoRetCodeFromNodeServer,
        /// The signed change of gold (a draw ticket's price).
        delta: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
    },
    /// A web shop order was sent into the game ([`crate::cash_shop`]): its pieces, then the answer to the
    /// page. An animal and the premiums follow from the instance.
    ShopDelivered(ShopSend),
    /// A character service or a premium coupon ([`crate::character_service`], Phase 4 Task 34): the item
    /// it used up. The rest follows from the instance.
    CharacterService(Box<crate::character_service::CharacterService>),
    /// A bound item became its free version ([`super::service::recovery`], Phase 4 Task 11c).
    Recovered {
        /// The gold paid.
        cost: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
    },
    /// A craft (Phase 4 Task 32, [`crate::craft::exchange`]); its own records follow from the instance.
    Crafted(Box<crate::craft::exchange::CraftNotice>),
    /// A turn at a gathering node (Phase 5 Task 15b, [`crate::gathering`]); the experience follows from the
    /// instance.
    Gathered(Box<crate::gathering::GatherNotice>),
    /// A dismantling (Phase 4 Task 32, [`crate::craft::dismantle`]).
    Dismantled(Box<crate::craft::dismantle::DismantleNotice>),
    /// A trade between two players (Phase 4 Task 10): `delta` gold changed hands (the partner's offer
    /// less the own one).
    Traded {
        /// The change of the player's gold.
        delta: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
    },
    /// A clan's new name paid with the rename item (matrix-86 row 65): the records of [`Self::Payment`], then the
    /// requester's result.
    ClanRenamed {
        /// The change of the player's gold (0: the item pays).
        delta: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
        /// The new name.
        name: String,
        /// The inventory slot the item was taken from.
        slot: u16,
    },
    /// Goods bought at a stall (Phase 6 Task 16a); the instance tells a refusal.
    StallBought {
        /// The price, below 0.
        delta: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
        /// The line in the list the buyer looks at.
        line: usize,
        /// Pieces.
        count: u32,
    },
    /// Goods sold at the own stall; the instance shows what is left.
    StallSold {
        /// The price.
        delta: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
    },
    /// A chest opened (`Server_ExchangeItemRun`, [`crate::loot::chest`]; K294): the records of
    /// [`TxnNotice::Changed`], then `Client_ExchangeItemRunResult` with the won lot; refused, the result
    /// with [`crate::loot::chest::ChestResult::BusyOrDead`] (the database refused it), so the client's
    /// wheel stops and shows its own text.
    ChestOpened {
        /// The chest item.
        chest: ro_util::ItemId,
        /// The lot it gives.
        won: Option<crate::loot::chest::WonLot>,
    },
    /// A box entry picked up (Task 30, `LootItem`): `gold` above 0 for the gold entry, 0 for an
    /// item; the claim is settled when the Exchange ends.
    Looted {
        /// The pick-up.
        claim: crate::loot::LootClaim,
        /// The gold credited (0 for an item).
        gold: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
    },
    /// A party member's share of a gold entry that a member picked up (Phase 6 Task 6,
    /// [`crate::party::share`]): the gold record only. The entry was taken at the pick-up, so neither a
    /// commit nor a refusal settles it; a refused share is lost (`guessed`).
    PartyGold {
        /// The gold credited: the member's share raised by its own bonuses.
        gold: Gold,
        /// `GoldCarryCap`.
        cap: Gold,
    },
}

/// The deletion kind a destroy is traced with (`EItemDeleteOperationType::DeleteOperationUserSelf`,
/// the player's own deletion; the client logs its deletions with the same enum,
/// `AddDeleteItemLogCPP`).
pub const DESTROY_OPERATION: EItemDeleteOperationType =
    EItemDeleteOperationType::DeleteOperationUserSelf;

/// The deletion kind a GM's clear is traced with: value 2, which the client enum names both
/// `DeleteOperationQuest` and `DeleteOperationGM` (the generated enum keeps the first name of a
/// shared value).
pub const CLEAR_OPERATION: EItemDeleteOperationType =
    EItemDeleteOperationType::DeleteOperationQuest;

/// `Client_ClanNameChangeResult.iResultCode` of a done rename (RE 110952233: 0 is the handler's success case).
pub const CLAN_RENAMED: i32 = 0;

/// The records a notice sends, in order.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Outgoing {
    /// Zone TCP messages for the owner's connection.
    pub tcp: Vec<TcpMessage>,
    /// RPCs on the owner's pawn.
    pub calls: Vec<ItemCall>,
}

impl TxnNotice {
    /// Whether the carried weight is told with s2c 0x12 also when the operation left it as it was: a bag
    /// operation, a bank operation and a destroy (38 of 38 in the official recording of 2026-12-22, some
    /// with the weight of before). A move inside the inventory tells none (2 of 2).
    pub fn always_tells_weight(&self) -> bool {
        matches!(self, Self::Bag(_) | Self::Bank(_) | Self::Destroy { .. })
    }

    /// The records once the transaction was carried out; `player` holds the state after it and
    /// `changes` are the slots it changed.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn applied(
        &self,
        player: &Player,
        changes: &[SlotChange],
    ) -> Result<Outgoing, PlayerError> {
        let mut out = Outgoing::default();
        match self {
            Self::Changed => changed(player, changes, &mut out)?,
            Self::Payment { delta, cap } => {
                gold_moved(player, *delta, *cap, &mut out)?;
                if !changes.is_empty() {
                    changed(player, changes, &mut out)?;
                }
            }
            Self::ClanRenamed {
                delta,
                cap,
                name,
                slot,
            } => {
                gold_moved(player, *delta, *cap, &mut out)?;
                if !changes.is_empty() {
                    changed(player, changes, &mut out)?;
                }
                out.calls.push(ItemCall::ClanRenamed(Box::new(
                    social::ClientClanNameChangeResultParams {
                        i_result_code: Some(CLAN_RENAMED),
                        new_clan_name: Some(ro_protocol::FString::new(name)),
                        used_coupon_slot: Some(i32::from(*slot)),
                    },
                )));
            }
            Self::ChestOpened { chest, won } => {
                changed(player, changes, &mut out)?;
                out.calls.push(ItemCall::ChestResult(Box::new(
                    crate::loot::chest::exchange_result(
                        crate::loot::chest::ChestResult::Success,
                        *chest,
                        won.as_ref(),
                    ),
                )));
            }
            Self::Move { new, old } => out.tcp.push(TcpMessage::InventoryMoveStackResult(
                player.move_result(*new, *old)?,
            )),
            Self::Destroy { at, .. } => out
                .calls
                .push(ItemCall::DestroyResult(player.destroy_result(*at, true))),
            Self::Sort => out.calls.push(ItemCall::SortResult(player.sort_result()?)),
            Self::Give { item, amount } => {
                delivered(player, changes, &mut out)?;
                out.calls.push(ItemCall::GiveItem(
                    player.item_given(changes, *item, *amount)?,
                ));
            }
            Self::Gathered(gathered) => {
                delivered(player, changes, &mut out)?;
                out.calls.push(ItemCall::GiveItem(player.item_given(
                    changes,
                    gathered.item,
                    gathered.count,
                )?));
            }
            Self::Rob | Self::Registered(_) => robbed(player, changes, &mut out)?,
            Self::Bought { cost, cap, .. } => {
                out.calls.push(ItemCall::ChangeGold(player.gold_change(
                    GoldChangeKind::Spent,
                    *cost,
                    *cap,
                )?));
                delivered(player, changes, &mut out)?;
            }
            Self::Sold { gain, cap } => {
                robbed(player, changes, &mut out)?;
                out.calls.push(ItemCall::ChangeGold(player.gold_change(
                    GoldChangeKind::Sale,
                    *gain,
                    *cap,
                )?));
            }
            Self::GateCost { cost, cap } | Self::PointReset { cost, cap } => out.calls.push(
                ItemCall::ChangeGold(player.gold_change(GoldChangeKind::Spent, *cost, *cap)?),
            ),
            Self::Clear => {
                out.calls.push(ItemCall::ClearInventoryUser);
                out.calls
                    .push(ItemCall::UpdateInventory(player.update_inventory()?));
            }
            // One 0x29/0x01 per take-off first, in the order of `taken_off`, then the equip's own
            // 0x29/0x01: `instance::equipment` writes them in this order with their visuals. A
            // take-off's record carries the bag slot the item went to and the freed hand (`ItemNum`
            // 0, `SlotNumber` the hand): 0x29/0x01 (`OnNativeEquipItemClinet`) is the only record
            // the client writes `EquipmentArray` from; 0x29/0x03 refreshes one bag slot and
            // 0x29/0x02 only the mesh (`MMOClient_Handle_0x29_EquipItem` @0x14563c680, E2E-A m-1).
            Self::Equip {
                inventory,
                slot,
                taken_off,
            } => {
                for (emptied, to) in taken_off {
                    out.tcp.push(TcpMessage::EquipItemResult(
                        player.equip_result(*to, *emptied)?,
                    ));
                }
                out.tcp.push(TcpMessage::EquipItemResult(
                    player.equip_result(*inventory, *slot)?,
                ));
            }
            Self::Unequip { inventory, .. } => out.tcp.push(TcpMessage::UnequipItemResult(
                player.unequip_result(*inventory)?,
            )),
            Self::Durability => {
                for change in changes {
                    out.tcp.push(TcpMessage::ItemDurabilityUpdateSelf(
                        player.durability_update(change.at)?,
                    ));
                }
            }
            Self::Looted { claim, gold, cap } => {
                if gold.0 > 0 {
                    out.calls.push(ItemCall::ChangeGold(player.gold_change(
                        GoldChangeKind::Loot,
                        *gold,
                        *cap,
                    )?));
                }
                for change in changes.iter().filter(|change| {
                    change.at.container() == Container::Inventory && change.item.is_some()
                }) {
                    out.calls
                        .push(ItemCall::ReceiveLoot(player.picked_up(change.at)?));
                }
                out.calls
                    .push(ItemCall::LootTaken(player.loot_taken(claim.slot)?));
            }
            Self::PartyGold { gold, cap } => {
                if gold.0 > 0 {
                    out.calls.push(ItemCall::ChangeGold(player.gold_change(
                        GoldChangeKind::Loot,
                        *gold,
                        *cap,
                    )?));
                }
            }
            Self::Traded { delta, cap } => {
                gold_moved(player, *delta, *cap, &mut out)?;
                out.calls
                    .push(ItemCall::Trade(Box::new(player.trade_ended(false)?)));
            }
            Self::StallBought {
                delta,
                cap,
                line,
                count,
            } => {
                gold_moved(player, *delta, *cap, &mut out)?;
                if let Some(call) = player.stall_bought(changes, *line, *count)? {
                    out.calls.push(ItemCall::Stall(Box::new(call)));
                }
                // What the client's native half does with a stack it had is not known: the bag as it is.
                changed(player, changes, &mut out)?;
            }
            Self::StallSold { delta, cap } => gold_moved(player, *delta, *cap, &mut out)?,
            Self::GmGold { delta, cap } => {
                let (kind, amount) = if delta.0 >= 0 {
                    (GoldChangeKind::Loot, *delta)
                } else {
                    (
                        GoldChangeKind::Spent,
                        Gold(
                            delta
                                .0
                                .checked_neg()
                                .ok_or(PlayerError::OutOfRange("newGold"))?,
                        ),
                    )
                };
                if amount.0 > 0 {
                    out.calls.push(ItemCall::ChangeGold(
                        player.gold_change(kind, amount, *cap)?,
                    ));
                }
            }
            Self::Expired { worn } => {
                for slot in worn {
                    out.tcp
                        .push(TcpMessage::EquipItemResult(player.worn_item_gone(*slot)?));
                }
                robbed(player, changes, &mut out)?;
                for change in changes {
                    match change.at.container() {
                        Container::Bag => out.calls.push(ItemCall::BagProcess(Box::new(
                            player.bag_item_gone(change.at)?,
                        ))),
                        Container::Bank => out.calls.push(ItemCall::BankMoved(Box::new(
                            player.bank_item_gone(change.at)?,
                        ))),
                        // Told above.
                        Container::Inventory | Container::Equipment => {}
                    }
                }
            }
            Self::Bag(bag) => out
                .calls
                .push(ItemCall::BagProcess(Box::new(player.bag_result(bag)?))),
            Self::Upgraded(upgrade) => out.calls = player.upgrade_settled(upgrade, changes)?,
            Self::Bank(bank) => {
                out.calls
                    .push(ItemCall::BankMoved(Box::new(player.bank_result(bank)?)));
                out.calls
                    .push(ItemCall::BankMoveRecord(player.bank_move_record(bank)?));
            }
            Self::BankGold(kind) => out
                .calls
                .push(ItemCall::BankGold(player.bank_gold_result(Some(*kind))?)),
            Self::Protected(notice) => {
                changed(player, changes, &mut out)?;
                out.calls
                    .push(ItemCall::Protection(player.protection_done(notice)));
                let text = service::protect::done_text(notice);
                out.tcp.push(line(player, text, true));
            }
            Self::CrossExchanged { swap, cap } => {
                paid(player, swap.cost, *cap, &mut out)?;
                changed(player, changes, &mut out)?;
                out.calls.push(ItemCall::CrossExchange(
                    swap.answer(CrossExchangeCode::Done),
                ));
            }
            Self::Combined { succeeded } => {
                changed(player, changes, &mut out)?;
                let text = service::combine::outcome_text(*succeeded);
                out.tcp.push(line(player, text, *succeeded));
            }
            Self::CostumeRune { cost, cap } => {
                paid(player, *cost, *cap, &mut out)?;
                changed(player, changes, &mut out)?;
                out.calls.push(ItemCall::CostumeRuneEnd);
                out.tcp
                    .push(line(player, service::costume_rune::DONE_TEXT, true));
            }
            Self::Rune(rune) => {
                paid(player, rune.cost, rune.cap, &mut out)?;
                out.tcp.push(TcpMessage::RuneSocketResultSuccess(
                    player.rune_changed(rune)?,
                ));
                if rune.whole_item {
                    out.calls
                        .push(ItemCall::ReceiveLoot(player.received_loot(rune.at)?));
                }
            }
            Self::Awakened { cost, cap, .. } => {
                paid(player, *cost, *cap, &mut out)?;
                changed(player, changes, &mut out)?;
                out.tcp.push(line(player, crate::awake::DONE_TEXT, true));
            }
            Self::SkillOpened { cost, cap } => {
                paid(player, *cost, *cap, &mut out)?;
                changed(player, changes, &mut out)?;
                out.calls
                    .push(ItemCall::OpenedSkills(player.opened_skills()));
                out.tcp
                    .push(line(player, crate::quest::skill::DONE_TEXT, true));
            }
            Self::SignIn => delivered(player, changes, &mut out)?,
            Self::Bingo { delta, cap, .. } => {
                gold_moved(player, *delta, *cap, &mut out)?;
                if !changes.is_empty() {
                    changed(player, changes, &mut out)?;
                }
            }
            Self::Quest(quest) => {
                let is_lost = |change: &&SlotChange| {
                    let taken = |item: ItemInstance| quest.taken.contains(&item.item);
                    change.item.is_none_or(taken)
                };
                robbed(player, changes.iter().filter(is_lost), &mut out)?;
                for change in changes.iter().filter(|change| {
                    change.at.container() == Container::Inventory && !is_lost(change)
                }) {
                    let record = if quest.is_turn_in {
                        player.picked_up(change.at)?
                    } else {
                        player.received_loot(change.at)?
                    };
                    out.calls.push(ItemCall::ReceiveLoot(record));
                }
            }
            Self::SlotTeleport(trip) => {
                paid(player, trip.price, trip.cap, &mut out)?;
                robbed(player, changes, &mut out)?;
            }
            // The official server tells the use with no text (recorded 2026-12-22).
            Self::HelperCharged => changed(player, changes, &mut out)?,
            Self::ShopDelivered(send) => {
                delivered(player, changes, &mut out)?;
                out.calls
                    .push(ItemCall::WebShopAnswer(send.answer(SendResult::Sent)));
            }
            Self::CharacterService(service) => {
                if let crate::character_service::CharacterService::BattlePoints {
                    cost, cap, ..
                } = **service
                {
                    paid(player, cost, cap, &mut out)?;
                }
                changed(player, changes, &mut out)?;
            }
            Self::Crafted(craft) => {
                paid(player, craft.cost, craft.cap, &mut out)?;
                changed(player, changes, &mut out)?;
            }
            Self::Dismantled(dismantled) => {
                paid(player, dismantled.cost, dismantled.cap, &mut out)?;
                changed(player, changes, &mut out)?;
                out.calls
                    .push(crate::instance::craft::dismantled(dismantled));
            }
            Self::Recovered { cost, cap } => {
                paid(player, *cost, *cap, &mut out)?;
                changed(player, changes, &mut out)?;
                out.tcp
                    .push(line(player, service::recovery::DONE_TEXT, true));
            }
            Self::Repaired { cost, cap } => {
                for change in changes {
                    out.tcp.push(TcpMessage::ItemDurabilityUpdateSelf(
                        player.durability_update(change.at)?,
                    ));
                }
                paid(player, *cost, *cap, &mut out)?;
            }
        }
        Ok(out)
    }
}
