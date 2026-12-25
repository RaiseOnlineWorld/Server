//! The Clan Bank's window of one client (Phase 6 Task 12c): what the calls of client 17.0.0 ask of the clans'
//! owner, and what the client hears of it.
//!
//! | Call of the client | Asked of the owner | Answer |
//! |---|---|---|
//! | `Server_ClanBankaOpen` | [`ClanCommand::BankOpen`] | `Client_SendClanBankaList`; another member has it: `Client_ClanBankaInUse`; it does not open: `Client_ClanBankaClosedByServer` with the reason |
//! | `Server_ClanBankaIslem` | a deposit, a withdrawal or a move | `Client_SendClanBankaIslem` with both slots, then `Client_ClanBankaIslemResult`; refused: only the result with its code |
//! | `Server_ClanBankaGoldIslem` | [`ClanCommand::BankCoins`] | `Client_SendClanBankaGoldIslem` with both balances; refused: type 0 and the balances as they are |
//! | `Server_ClanBankaClose` | [`ClanCommand::BankClose`] | nothing |
//!
//! `Client_ClanBankaChanged` tells what differs from what the client was shown, when the server had to look again.
//!
//! **Serials, not only slots.** The client names slots. The desk remembers what it showed and sends the serial that
//! lay there, so a window that is older than the bank moves nothing. The official game server does the same: its
//! order to the portal carries `ExpectedItemNum` and `ExpectedSerialNum` (`ClanBankaPortalRequest`).
//!
//! **Why the bank closes** (`EClanBankaCloseReason`):
//!
//! | Reason | When |
//! |---|---|
//! | `LeftClan` | the holder left, was removed, or the clan ended; or it opens without a clan |
//! | `PremiumExpired` | Clan Premium ended during the session; or an empty bank is opened without it |
//! | `SessionExpired` | the time of the session is over |
//! | `Disabled` | the server shuts down |
//! | `LockLost` | an operation of a client whose session the owner does not know any more |
//! | `GradeTooLow` | an empty bank is opened below the grade |
//!
//! All of it is `guessed` but names, types and numbers, which are the client's own; no call was recorded.

use std::time::{Duration, Instant};

use ro_content::ItemTable;
use ro_db::CharacterItem;
use ro_protocol::enums::{
    EBankaServer as Operation, EClanBankaCloseReason as CloseReason, EClanBankaLogOpType as LogOp,
    EClanBankaPortalResult as Code,
};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::InventorySlotInfo;
use ro_protocol::{FString, facts};
use ro_util::{Gold, ItemId, ItemSerial};

use super::ClanCommand;
use super::wire::ClanCall;
use crate::item::wire::{empty_slot_info, slot_info};
use crate::item::{Container, Entry, Inventory, ItemInstance, SlotRef};
use crate::player::wire_slot;
use crate::server_zone::ServerZone;
use crate::social::SocialRefusal;
use crate::zone::channel_info::fact_u8;

/// `bType` of a refused gold request, as of the personal bank.
const REFUSED: u8 = fact_u8(facts::UDP_BANK_GOLD_REFUSED);
/// `bType` of coins that come out.
const WITHDRAW: u8 = fact_u8(facts::UDP_BANK_GOLD_WITHDRAW);
/// `bType` of coins that go in.
const DEPOSIT: u8 = fact_u8(facts::UDP_BANK_GOLD_DEPOSIT);
/// How long an operation may be under way (ours). A full queue drops an answer; without an end the player could do
/// nothing more at the bank.
const ANSWER_MAX: Duration = Duration::from_secs(30);

/// A call of the client about the Clan Bank; an absent parameter is 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BankRequest {
    /// `Server_ClanBankaOpen`.
    Open,
    /// `Server_ClanBankaClose`.
    Close,
    /// `Server_ClanBankaIslem`.
    Move {
        /// `Type`.
        operation: Operation,
        /// `BankSlotIndex`.
        bank_slot: i32,
        /// `TargetSlot`.
        target_slot: i32,
        /// `Amount`.
        amount: i32,
    },
    /// `Server_ClanBankaGoldIslem`.
    Coins {
        /// `bType`.
        kind: u8,
        /// `Amount`.
        amount: i64,
    },
}

/// Which request of a client's bank window the owner answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BankTopic {
    /// Its opening.
    Open,
    /// Another look at the bank it has open.
    Look,
    /// An operation: items or coins.
    Operation,
}

/// What lies in the bank.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BankContent {
    /// The filled slots.
    pub rows: Vec<CharacterItem>,
    /// The coins.
    pub coins: i64,
}

/// What the owner tells the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BankWord {
    /// The player has the bank open.
    Opened {
        /// What lies in it.
        content: BankContent,
        /// Whether its rank may take something out.
        can_withdraw: bool,
        /// Whether Clan Premium runs.
        has_premium: bool,
        /// How long it may use the bank.
        remaining_s: i32,
    },
    /// Somebody else has it open.
    InUse(String),
    /// The bank as it is, for one who looks again.
    Looked(BankContent),
    /// The operation was carried out; the bank after it.
    Done(BankContent),
    /// The request was refused.
    Refused(BankTopic, SocialRefusal),
    /// The server closed the bank.
    Closed(CloseReason),
}

/// What the player holds, for the answers.
#[derive(Clone, Copy)]
pub struct Hands<'a> {
    /// Its inventory.
    pub inventory: &'a Inventory,
    /// Its gold.
    pub gold: Gold,
    /// The items, for what stacks.
    pub items: &'a ItemTable,
    /// The server's local time, in which the slots name the end of a timed item.
    pub zone: ServerZone,
    /// A punishment closes the banks of the player (`PunishmentWarehouseBlock`, Phase 6 Task 19).
    pub blocked: bool,
}

/// What follows a request or a word.
#[derive(Debug, Default, PartialEq)]
pub struct Reply {
    /// For the client, in order.
    pub calls: Vec<ClanCall>,
    /// A line of the chat window beside a code that says too little (ours).
    pub line: Option<&'static str>,
    /// For the clans' owner.
    pub ask: Option<ClanCommand>,
    /// The number of the operation in the official player log.
    pub log: Option<LogOp>,
    /// The request was refused for the player's punishment: the client is told of the punishment.
    pub punished: bool,
}

/// The operation under way.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asked {
    Items {
        operation: Operation,
        bank_slot: i32,
        target_slot: i32,
        item: ItemId,
        /// The stacks of the bag before it.
        bag: Vec<(SlotRef, ItemSerial, u32)>,
    },
    Coins {
        kind: u8,
    },
}

/// The bank window of one client.
#[derive(Debug, Default)]
pub struct BankDesk {
    /// What its client was shown; `None` while it is closed.
    shown: Option<BankContent>,
    asked: Option<(Asked, Instant)>,
}

fn row_at(rows: &[CharacterItem], slot: i32) -> Option<&CharacterItem> {
    rows.iter().find(|row| row.slot_number == slot)
}

fn bag_slot(slot: i32) -> Option<SlotRef> {
    SlotRef::new(Container::Inventory, u16::try_from(slot).ok()?)
}

/// The stacks of the bag.
fn stacks(inventory: &Inventory) -> Vec<(SlotRef, ItemSerial, u32)> {
    let bag = inventory.iter(Container::Inventory);
    bag.map(|(at, item)| (at, item.serial, item.amount))
        .collect()
}

/// The slot `slot` of the bank as the client writes it.
fn bank_record(rows: &[CharacterItem], slot: i32, hands: Hands<'_>) -> InventorySlotInfo {
    let filled = row_at(rows, slot).and_then(|row| {
        let item = ItemInstance::from_stored(row).ok()?;
        // The personal bank has as many slots; only the number is taken from it.
        let at = SlotRef::new(Container::Bank, u16::try_from(slot).ok()?)?;
        let is_stack = hands
            .items
            .get(item.item)
            .is_some_and(ro_content::ItemDef::is_stack);
        let entry = Entry {
            at,
            item: &item,
            is_stack,
        };
        let record = wire_slot(entry, hands.zone);
        if let Err(error) = &record {
            tracing::error!(serial = row.serial, %error, "item of a Clan Bank not shown");
        }
        record.ok()
    });
    filled.map_or_else(empty_slot_info, |record| slot_info(&record))
}

fn bag_record(hands: Hands<'_>, slot: Option<SlotRef>) -> InventorySlotInfo {
    let mut bag = hands.inventory.entries(Container::Inventory);
    let entry = bag.find(|entry| Some(entry.at) == slot);
    let record = entry.and_then(|entry| wire_slot(entry, hands.zone).ok());
    record.map_or_else(empty_slot_info, |record| slot_info(&record))
}

/// The slots whose stacks differ between two contents.
fn changed_slots(before: &[CharacterItem], after: &[CharacterItem]) -> Vec<i32> {
    let mut slots: Vec<i32> = before
        .iter()
        .chain(after)
        .map(|row| row.slot_number)
        .collect();
    slots.sort_unstable();
    slots.dedup();
    slots.retain(|slot| row_at(before, *slot) != row_at(after, *slot));
    slots
}

/// The code of an operation the owner refused for `reason`.
fn code_of(reason: SocialRefusal) -> Code {
    use SocialRefusal as R;
    match reason {
        R::Invalid | R::BankSlotTaken => Code::InvalidSlot,
        R::NoBankItem => Code::ItemMismatch,
        R::NotEnoughItems => Code::NotEnoughItem,
        R::BankFull => Code::BankFull,
        R::NotEnoughGold | R::BankTooPoor => Code::NotEnoughGold,
        R::GoldCap => Code::GoldLimit,
        R::NoRoom => Code::InventoryFull,
        R::BankNotOpen | R::NoClan => Code::NotLockHolder,
        R::Database | R::Conflict(_) => Code::DbError,
        R::OutcomeUnknown | R::BeingChecked => Code::Timeout,
        R::Closing => Code::PortalOffline,
        R::NotYet => Code::Disabled,
        _ => Code::Rejected,
    }
}

/// The reason a bank that did not open is closed for; `None` when only the moment is wrong.
fn closed_for(reason: SocialRefusal) -> Option<CloseReason> {
    match reason {
        SocialRefusal::NoClan => Some(CloseReason::LeftClan),
        SocialRefusal::BankClosed => Some(CloseReason::PremiumExpired),
        SocialRefusal::GradeTooLow => Some(CloseReason::GradeTooLow),
        SocialRefusal::Closing => Some(CloseReason::Disabled),
        SocialRefusal::BankNotOpen => Some(CloseReason::LockLost),
        _ => None,
    }
}

fn result(operation: Operation, code: Code) -> ClanCall {
    ClanCall::BankResult(pawn::ClientClanBankaIslemResultParams {
        type_value: Some(operation),
        b_success: code == Code::Success,
        result: Some(code),
    })
}

fn closed(reason: CloseReason) -> ClanCall {
    ClanCall::BankClosed(pawn::ClientClanBankaClosedByServerParams {
        reason: Some(reason),
    })
}

fn coins(kind: u8, in_bank: i64, gold: Gold) -> ClanCall {
    ClanCall::BankCoins(pawn::ClientSendClanBankaGoldIslemParams {
        b_type: Some(kind),
        new_clan_banka_gold: Some(in_bank),
        new_inv_gold: Some(gold.0),
    })
}

/// The number in the official log of `asked` for an item that stacks or not. That "Stack" means an item that stacks
/// is `guessed` (the order to the portal carries `bStackable`).
fn log_of(asked: &Asked, items: &ItemTable) -> LogOp {
    match asked {
        Asked::Coins { kind: WITHDRAW } => LogOp::TakeGold,
        Asked::Coins { .. } => LogOp::PutGold,
        Asked::Items {
            operation, item, ..
        } => {
            let is_stack = items.get(*item).is_some_and(ro_content::ItemDef::is_stack);
            match (operation, is_stack) {
                (Operation::BankaToBanka, _) => LogOp::MoveItem,
                (Operation::BankaToInventory, true) => LogOp::TakeItemStack,
                (Operation::BankaToInventory, false) => LogOp::TakeItem,
                (Operation::InventoryToBanka, true) => LogOp::PutItemStack,
                (Operation::InventoryToBanka, false) => LogOp::PutItem,
            }
        }
    }
}

/// The number for one the rank does not allow; putting something in is never denied.
fn denied(asked: &Asked) -> Option<LogOp> {
    match asked {
        Asked::Coins { kind: WITHDRAW } => Some(LogOp::TakeGoldDenied),
        Asked::Items {
            operation: Operation::BankaToInventory,
            ..
        } => Some(LogOp::TakeItemDenied),
        Asked::Items {
            operation: Operation::BankaToBanka,
            ..
        } => Some(LogOp::MoveItemDenied),
        _ => None,
    }
}

impl BankDesk {
    /// Whether an operation is under way.
    pub fn is_asking(&self) -> bool {
        self.asked.is_some()
    }

    /// A call of the client at `now`. `is_free`: the player can act (alive, not trading, nothing else pending).
    pub fn request(
        &mut self,
        request: BankRequest,
        hands: Hands<'_>,
        is_free: bool,
        now: Instant,
    ) -> Reply {
        let ask = |command| Reply {
            ask: Some(command),
            ..Reply::default()
        };
        // `PunishmentWarehouseBlock` closes the Clan Bank as it closes the account's (`guessed`: the
        // official handler of the account's bank knows it); closing stays open.
        if hands.blocked && request != BankRequest::Close {
            return self.punished(request, hands);
        }
        match request {
            BankRequest::Close => {
                self.shown = None;
                ask(ClanCommand::BankClose)
            }
            BankRequest::Open if is_free => ask(ClanCommand::BankOpen),
            BankRequest::Open => Reply {
                line: Some(SocialRefusal::Busy.text()),
                ..Reply::default()
            },
            BankRequest::Move {
                operation,
                bank_slot,
                target_slot,
                amount,
            } => {
                let planned = self.is_ready(is_free).and_then(|shown| {
                    plan(
                        shown,
                        operation,
                        (bank_slot, target_slot),
                        amount,
                        hands.inventory,
                    )
                });
                match planned {
                    Ok((command, item)) => {
                        let asked = Asked::Items {
                            operation,
                            bank_slot,
                            target_slot,
                            item,
                            bag: stacks(hands.inventory),
                        };
                        self.asked = Some((asked, now));
                        ask(command)
                    }
                    Err(code) => self.not_asked(result(operation, code), code),
                }
            }
            BankRequest::Coins { kind, amount } => {
                let delta = match kind {
                    WITHDRAW => amount.checked_neg(),
                    DEPOSIT => Some(amount),
                    _ => None,
                };
                let delta = delta.filter(|_| amount > 0);
                let planned = self
                    .is_ready(is_free)
                    .map(|shown| shown.coins)
                    .and_then(|_| delta.ok_or(Code::Rejected));
                match planned {
                    Ok(delta) => {
                        self.asked = Some((Asked::Coins { kind }, now));
                        ask(ClanCommand::BankCoins(delta))
                    }
                    Err(code) => {
                        let held = self.shown.as_ref().map_or(0, |shown| shown.coins);
                        self.not_asked(coins(REFUSED, held, hands.gold), code)
                    }
                }
            }
        }
    }

    /// The answer to a call of a player whose punishment closes the bank: nothing to the owner; an operation
    /// is rejected, the coins stay as they are (`guessed`); the client hears of the punishment.
    fn punished(&self, request: BankRequest, hands: Hands<'_>) -> Reply {
        let calls = match request {
            BankRequest::Open | BankRequest::Close => Vec::new(),
            BankRequest::Move { operation, .. } => vec![result(operation, Code::Rejected)],
            BankRequest::Coins { .. } => {
                let held = self.shown.as_ref().map_or(0, |shown| shown.coins);
                vec![coins(REFUSED, held, hands.gold)]
            }
        };
        Reply {
            calls,
            punished: true,
            ..Reply::default()
        }
    }

    /// The content the client sees, when it may ask for an operation now.
    fn is_ready(&self, is_free: bool) -> Result<&BankContent, Code> {
        let shown = self.shown.as_ref().ok_or(Code::NotLockHolder)?;
        if self.asked.is_some() || !is_free {
            return Err(Code::Rejected);
        }
        Ok(shown)
    }

    /// The answer to a request that never went to the owner.
    fn not_asked(&self, call: ClanCall, code: Code) -> Reply {
        let mut calls = vec![call];
        if code == Code::NotLockHolder {
            calls.push(closed(CloseReason::LockLost));
        }
        Reply {
            calls,
            line: (code == Code::Rejected).then_some(SocialRefusal::Busy.text()),
            ..Reply::default()
        }
    }

    /// `word` of the owner. A [`BankWord::Done`] is given once the player holds what the operation left it.
    pub fn word(&mut self, word: BankWord, hands: Hands<'_>) -> Reply {
        match word {
            BankWord::Opened {
                content,
                can_withdraw,
                has_premium,
                remaining_s,
            } => {
                let slots = content.rows.iter().map(|row| row.slot_number);
                let list = pawn::ClientSendClanBankaListParams {
                    new_clan_banka_array: Some(
                        slots
                            .map(|slot| bank_record(&content.rows, slot, hands))
                            .collect(),
                    ),
                    new_clan_banka_gold: Some(content.coins),
                    b_can_withdraw: can_withdraw,
                    b_clan_premium: has_premium,
                    session_remaining_seconds: Some(remaining_s),
                };
                self.shown = Some(content);
                Reply {
                    calls: vec![ClanCall::BankList(Box::new(list))],
                    ..Reply::default()
                }
            }
            BankWord::InUse(name) => Reply {
                calls: vec![ClanCall::BankInUse(pawn::ClientClanBankaInUseParams {
                    lock_holder_name: Some(FString::new(&name)),
                })],
                ..Reply::default()
            },
            BankWord::Looked(content) => self.show_changes(content, hands),
            BankWord::Done(content) => self.done(content, hands),
            BankWord::Refused(topic, reason) => self.refused(topic, reason, hands),
            BankWord::Closed(reason) => {
                // A window that is closed already hears nothing.
                let was_open = self.shown.take().is_some();
                Reply {
                    calls: was_open.then(|| closed(reason)).into_iter().collect(),
                    ..Reply::default()
                }
            }
        }
    }

    fn show_changes(&mut self, content: BankContent, hands: Hands<'_>) -> Reply {
        let Some(shown) = &mut self.shown else {
            return Reply::default();
        };
        let slots = changed_slots(&shown.rows, &content.rows);
        if slots.is_empty() && shown.coins == content.coins {
            return Reply::default();
        }
        let changed = pawn::ClientClanBankaChangedParams {
            slots: Some(
                slots
                    .iter()
                    .map(|slot| bank_record(&content.rows, *slot, hands))
                    .collect(),
            ),
            slot_indexes: Some(slots),
            new_clan_banka_gold: Some(content.coins),
        };
        *shown = content;
        Reply {
            calls: vec![ClanCall::BankChanged(Box::new(changed))],
            ..Reply::default()
        }
    }

    fn done(&mut self, content: BankContent, hands: Hands<'_>) -> Reply {
        let Some((asked, _)) = self.asked.take() else {
            // Its answer was given up already.
            return self.show_changes(content, hands);
        };
        let log = Some(log_of(&asked, hands.items));
        let Some(shown) = &mut self.shown else {
            // The bank closed meanwhile; the bag was told with its transaction.
            return Reply {
                log,
                ..Reply::default()
            };
        };
        let calls = match asked {
            Asked::Coins { kind } => vec![coins(kind, content.coins, hands.gold)],
            Asked::Items {
                operation,
                bank_slot,
                target_slot,
                item,
                bag,
            } => {
                let of_item = |slot: &i32| {
                    row_at(&content.rows, *slot).is_some_and(|row| row.item_id == item.0)
                };
                // Where it went, which the owner or the bag chose.
                let (bank, target, target_item) = match operation {
                    Operation::InventoryToBanka => {
                        let slots = changed_slots(&shown.rows, &content.rows);
                        let bank = slots.into_iter().find(of_item).unwrap_or(bank_slot);
                        let at = bag_slot(target_slot);
                        (bank, target_slot, bag_record(hands, at))
                    }
                    Operation::BankaToInventory => {
                        let new = hands
                            .inventory
                            .iter(Container::Inventory)
                            .filter(|(_, held)| held.item == item)
                            .find(|(at, held)| !bag.contains(&(*at, held.serial, held.amount)))
                            .map(|(at, _)| at)
                            .or_else(|| bag_slot(target_slot));
                        let target = new.map_or(target_slot, |at| i32::from(at.index()));
                        (bank_slot, target, bag_record(hands, new))
                    }
                    Operation::BankaToBanka => (
                        bank_slot,
                        target_slot,
                        bank_record(&content.rows, target_slot, hands),
                    ),
                };
                let moved = pawn::ClientSendClanBankaIslemParams {
                    type_value: Some(operation),
                    bank_slot_index: Some(bank),
                    target_slot: Some(target),
                    bank_item: Some(bank_record(&content.rows, bank, hands)),
                    target_item: Some(target_item),
                };
                vec![
                    ClanCall::BankMoved(Box::new(moved)),
                    result(operation, Code::Success),
                ]
            }
        };
        *shown = content;
        Reply {
            calls,
            log,
            ..Reply::default()
        }
    }

    fn refused(&mut self, topic: BankTopic, reason: SocialRefusal, hands: Hands<'_>) -> Reply {
        let asked = match topic {
            BankTopic::Operation => self.asked.take().map(|(asked, _)| asked),
            BankTopic::Open | BankTopic::Look => None,
        };
        let code = code_of(reason);
        let held = self.shown.as_ref().map_or(0, |shown| shown.coins);
        let mut calls: Vec<ClanCall> = match &asked {
            Some(Asked::Items { operation, .. }) => vec![result(*operation, code)],
            Some(Asked::Coins { .. }) => vec![coins(REFUSED, held, hands.gold)],
            None => Vec::new(),
        };
        let is_coins = matches!(asked, Some(Asked::Coins { .. }));
        // An operation of an open bank does not close it for its premium or grade: only its deposits need them.
        let closes = match (topic, reason) {
            (BankTopic::Operation, SocialRefusal::BankClosed) => None,
            _ => closed_for(reason),
        };
        if let Some(close) = closes {
            self.shown = None;
            calls.push(closed(close));
        }
        let is_old = matches!(code, Code::ItemMismatch | Code::Timeout | Code::DbError);
        Reply {
            calls,
            line: (closes.is_none() && (asked.is_none() || is_coins || code == Code::Rejected))
                .then_some(reason.text()),
            // What the client sees may be wrong.
            ask: (is_old && self.shown.is_some()).then_some(ClanCommand::BankLook),
            log: asked
                .as_ref()
                .filter(|_| reason == SocialRefusal::NotAllowed)
                .and_then(denied),
            punished: false,
        }
    }

    /// Gives an operation up whose answer did not come.
    pub fn give_up(&mut self, hands: Hands<'_>, now: Instant) -> Option<Reply> {
        let (_, since) = self.asked.as_ref()?;
        (now.saturating_duration_since(*since) >= ANSWER_MAX)
            .then(|| self.refused(BankTopic::Operation, SocialRefusal::BeingChecked, hands))
    }
}

/// The command an operation of the client comes to, and the item it moves.
fn plan(
    shown: &BankContent,
    operation: Operation,
    (bank_slot, target_slot): (i32, i32),
    amount: i32,
    inventory: &Inventory,
) -> Result<(ClanCommand, ItemId), Code> {
    let pieces = u32::try_from(amount).ok().filter(|count| *count > 0);
    match operation {
        Operation::BankaToInventory => {
            let row = row_at(&shown.rows, bank_slot).ok_or(Code::EmptySlot)?;
            let command = ClanCommand::BankWithdraw {
                slot: bank_slot,
                serial: ItemSerial(row.serial),
                count: pieces.ok_or(Code::NotEnoughItem)?,
                into: bag_slot(target_slot),
            };
            Ok((command, ItemId(row.item_id)))
        }
        Operation::BankaToBanka => {
            if bank_slot == target_slot {
                return Err(Code::InvalidSlot);
            }
            // The two change places, whichever of them is filled.
            let from = row_at(&shown.rows, bank_slot).map(|row| (row, target_slot));
            let to = || row_at(&shown.rows, target_slot).map(|row| (row, bank_slot));
            let (row, to) = from.or_else(to).ok_or(Code::EmptySlot)?;
            let command = ClanCommand::BankMove {
                slot: row.slot_number,
                serial: ItemSerial(row.serial),
                to,
            };
            Ok((command, ItemId(row.item_id)))
        }
        Operation::InventoryToBanka => {
            let at = bag_slot(target_slot).ok_or(Code::InvalidSlot)?;
            let item = *inventory.get(at).ok_or(Code::EmptySlot)?;
            // A wished slot something else lies in is no reason to refuse, as at the personal bank.
            let is_usable = bank_slot >= 0
                && row_at(&shown.rows, bank_slot).is_none_or(|row| row.item_id == item.item.0);
            let command = ClanCommand::BankDeposit {
                item: Box::new(item),
                count: pieces.ok_or(Code::NotEnoughItem)?,
                slot: is_usable.then_some(bank_slot),
            };
            Ok((command, item.item))
        }
    }
}

#[cfg(test)]
#[path = "bank_desk/tests.rs"]
mod tests;
